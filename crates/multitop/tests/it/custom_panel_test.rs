//! A `[[panels]]` command, run for real on this machine through this build's
//! agent: what the panel holds while it runs, and after one that hung.

use std::sync::Arc;
use std::time::Duration;

use multitop::app::{App, Msg};
use multitop::config::{CustomCommand, Server};
use multitop::tasks::{open_custom, spawn_custom};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::common;

/// A custom panel over `line`, running. The size sender keeps the live pane.
struct Running {
    app: App,
    rx: mpsc::Receiver<Msg>,
    size: watch::Sender<(u16, u16)>,
    task: JoinHandle<()>,
}

impl Running {
    fn start(line: &str, every: Duration) -> Self {
        let custom = CustomCommand {
            line: line.to_string(),
            every,
        };
        let server = Server {
            custom_command: Some(custom.clone()),
            ..common::local_server("127.0.0.1")
        };
        let mut app = App::new(vec![server.clone()]);
        open_custom(&mut app.panels[0]);
        let (size, dims) = watch::channel((203, 51));
        let (tx, rx) = mpsc::channel(64);
        let gen = app.panels[0].gen;
        let task = spawn_custom(0, gen, server, custom, None, Arc::new(dims), tx);
        Self {
            app,
            rx,
            size,
            task,
        }
    }

    /// Give the panel what it is sent until its text holds `wanted`; the text.
    /// Three more runs without it is an answer too.
    async fn until(&mut self, wanted: &str) -> String {
        let mut runs = 0;
        let mut text = String::new();
        while runs < 4 {
            let msg = self.rx.recv().await.expect("the panel's task ended");
            runs += usize::from(matches!(msg, Msg::AuxBegin { .. }));
            self.app.apply(msg);
            text = self.app.panels[0].view.join("\n");
            if text.contains(wanted) {
                return text;
            }
        }
        panic!("no {wanted:?} in the panel, which holds: {text}");
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The panel shows its command, host and pace, then what the command printed;
/// the next run is drawn for the size the pane has by then, and a run that
/// ended by itself is not called stopped.
#[tokio::test]
async fn a_custom_panel_shows_each_run_at_the_panes_size() {
    let mut panel = Running::start("stty size", Duration::from_millis(10));
    let first = panel.until("51 203").await;
    assert!(
        first.contains("stty size on 127.0.0.1 · every 0.01 s"),
        "{first}"
    );
    panel.size.send((120, 40)).unwrap();
    let later = panel.until("40 120").await;
    assert!(!later.contains("51 203"), "the last run's text: {later}");
    assert!(!later.contains("last run"), "{later}");
}

/// **A HUNG COMMAND IS ENDED AND THE PANEL SAYS SO**: under what it printed,
/// and in the first line of the run after it. The clock is stopped once the
/// command is up, so the deadline comes without a wait.
#[tokio::test]
async fn a_hung_custom_command_is_stopped_and_the_panel_says_why() {
    // `cat` reads the run's terminal for ever and ends when that goes. The
    // sum tells its output from the command line in the header.
    let mut panel = Running::start("echo up-$((40+2)); exec cat", Duration::from_secs(2));
    let up = panel.until("up-42").await;
    assert!(!up.contains("stopped"), "{up}");
    tokio::time::pause();
    let stopped = panel.until("no end in 30 s, stopped").await;
    assert!(stopped.contains("up-42"), "its output stays: {stopped}");
    let next = panel.until("last run: no end in 30 s, stopped").await;
    assert!(next.contains("every 2 s"), "{next}");
}

/// With the panel gone its command goes too, and is not started again.
#[tokio::test]
async fn a_custom_command_ends_with_its_panel() {
    let mut panel = Running::start("echo up-$((40+2)); exec cat", Duration::from_secs(2));
    panel.until("up-42").await;
    tokio::time::pause();
    panel.rx.close();
    tokio::time::timeout(Duration::from_secs(600), &mut panel.task)
        .await
        .expect("still running with nobody to tell")
        .unwrap();
}
