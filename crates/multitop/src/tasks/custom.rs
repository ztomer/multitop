//! `[[panels]] command="nvidia-smi …"`: one command, run again and again on a
//! host via the Exec pty and drawn as a Fetch card.
//!
//! It used to start every 250 ms, over ssh for a remote host, and a command
//! that hung held the panel for ever with nothing said (MON.PANELINTERVAL).

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::Sender;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::exec_runner::{exec_within, ExecAction};
use crate::app::{App, Msg};
use crate::config::{CustomCommand, Server, SHORT_PANEL_INTERVAL};
use crate::fmt::error_line;
use crate::notices::{Level, Topic};
use crate::panel::Mode;
use crate::ssh::STOP_GRACE;

/// How long a run may take before it is ended, when its interval is shorter.
///
/// A longer interval is its own deadline: the run has until its next start.
const LEAST_DEADLINE: Duration = Duration::from_secs(30);

/// Keep one custom panel running, for as long as there is a panel to tell: a
/// run nobody reads is ended, and no other is started.
///
/// The live size rather than a snapshot, because this one repeats: a terminal
/// resized while the panel is up has to reach the *next* poll, and a size
/// captured at spawn would be the size the panel had when the session started.
/// The Ops poll is the same shape and takes the same receiver.
#[must_use]
pub fn spawn_custom(
    idx: usize,
    gen: u64,
    server: Server,
    custom: CustomCommand,
    pass: Option<String>,
    dims: Arc<watch::Receiver<(u16, u16)>>,
    tx: Sender<Msg>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let deadline = custom.every.max(LEAST_DEADLINE);
        let runs = paced(custom.every, |stopped| {
            // Read and drop the borrow before awaiting: holding a `watch::Ref`
            // across the await is what makes this future non-`Send`, and the
            // value is a `Copy` pair, so there is no reason to hold it.
            let size = *dims.borrow();
            let header = header(&custom, &server.host, stopped.as_deref());
            let (server, custom, pass, tx) = (&server, &custom, pass.as_deref(), &tx);
            async move {
                let action = ExecAction {
                    idx,
                    gen,
                    server,
                    command: &custom.line,
                    pass,
                    dims: size,
                    tx,
                    header: &header,
                    action_desc: "custom",
                };
                let stopped = exec_within(&action, deadline).await.err()?;
                let line = error_line(format!("\u{26A0} {stopped}"));
                let _ = tx
                    .send(Msg::AuxLine {
                        panel: idx,
                        gen,
                        line,
                    })
                    .await;
                Some(stopped)
            }
        });
        tokio::select! {
            () = runs => {}
            () = tx.closed() => {}
        }
    })
}

/// Start `run` at once and then once per `every`, never while the last run is
/// going: a run that takes longer than `every` puts the next start off.
///
/// `run` answers why it was stopped, if it was, and the next run is handed
/// that, so the panel goes on saying it. A run that was stopped is given
/// [`STOP_GRACE`], in which it ends or is killed, before the next start.
async fn paced<F, Fut>(every: Duration, mut run: F)
where
    F: FnMut(Option<String>) -> Fut,
    Fut: Future<Output = Option<String>>,
{
    let mut clock = tokio::time::interval(every);
    clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut stopped = None;
    loop {
        clock.tick().await;
        stopped = run(stopped).await;
        if stopped.is_some() {
            clock.reset_after(every.max(STOP_GRACE));
        }
    }
}

/// Show a user's own panel as a Fetch card, so it is there without `f`, and say
/// what its interval costs when that is under [`SHORT_PANEL_INTERVAL`]. The
/// interval stays as the user wrote it. Any other panel is left alone.
///
/// A notice, because every frame draws those: a line in the panel's body goes
/// off the top when the command prints more than the pane holds.
pub fn open_custom(app: &mut App, panel: usize) {
    let Some(p) = app.panels.get_mut(panel) else {
        return;
    };
    let Some(every) = p.server.custom_command.as_ref().map(|c| c.every) else {
        return;
    };
    p.mode = Mode::Fetch;
    if every < SHORT_PANEL_INTERVAL {
        let secs = every.as_secs_f64();
        let starts = 60.0 / secs;
        let text = format!(
            "config: interval_s = {secs} starts this command up to {starts:.0} times a minute."
        );
        app.say_of_host(panel, Topic::Interval, Level::Warning, text);
    }
}

/// The panel's first line: the command, the host, how often it runs, and why
/// the last run was stopped, if it was.
fn header(custom: &CustomCommand, host: &str, stopped: Option<&str>) -> String {
    let every = custom.every.as_secs_f64();
    let line = format!("{} on {host} · every {every} s", custom.line);
    match stopped {
        Some(stopped) => format!("{line} · \u{26A0} last run: {stopped}"),
        None => line,
    }
}

#[cfg(test)]
#[path = "custom_tests.rs"]
mod tests;
