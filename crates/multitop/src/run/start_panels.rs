//! Which task a panel's slot holds: a custom panel its command, any other its
//! monitor stream.
//!
//! One place decides it, for the first start and for every edited list. The
//! restart had a copy that knew only monitors, so after any edit of the server
//! list, and at every change of the sort, a custom panel got an agent as well
//! (MON.SAVEPANELSASSERVERS).

use std::sync::Arc;

use tokio::sync::mpsc::Sender;
use tokio::sync::watch;

use super::spawn::spawn_monitor;
use super::tasks::Tasks;
use crate::app::{App, Mode, Msg};

/// Start every panel of the list, stopping whatever its slot held before.
///
/// Iterates panels, not servers, so `panel.gen` is always available and the
/// task list stays aligned with the panel list.
pub(super) fn start_panels(
    app: &mut App,
    tasks: &mut Tasks,
    dims_rx: &Arc<watch::Receiver<(u16, u16)>>,
    tx: &Sender<Msg>,
) {
    // Every later view task reads the live pane size through this.
    tasks.dims = Some(Arc::clone(dims_rx));
    // Sized from the panel list here rather than trusted to have been sized
    // elsewhere: the two are the same list, and only one of them cannot go
    // stale.
    tasks.fit_to(app.panels.len());
    for i in 0..app.panels.len() {
        start_panel(i, app, tasks, dims_rx, tx);
    }
    // A view that an edited list kept needs its task again as well.
    let dims = *dims_rx.borrow();
    let cmds = app.reopen_views(dims);
    super::commands::execute_cmds(cmds, app, dims, tx, tasks);
    for i in 0..app.panels.len() {
        crate::tasks::open_custom(app, i);
    }
}

/// Start one panel in a slot that held another: its old monitor and its old
/// view both end first. A slot past the end was the only one that lost its
/// view, so a custom panel that moved up left its command running behind it.
fn start_panel(
    i: usize,
    app: &App,
    tasks: &mut Tasks,
    dims_rx: &Arc<watch::Receiver<(u16, u16)>>,
    tx: &Sender<Msg>,
) {
    tasks.stop_slot(i);
    let panel = &app.panels[i];
    if let Some(cmd) = panel.server.custom_command.clone() {
        // Runs every `interval_s` via the Exec pty, drawn as a Fetch card
        // (`open_custom`). It has no use for a monitor stream.
        let task = crate::tasks::spawn_custom(
            i,
            panel.gen,
            panel.server.clone(),
            cmd,
            panel.sudo_password.clone(),
            dims_rx.clone(),
            tx.clone(),
        );
        tasks.set_aux(i, task);
    } else {
        start_monitor(i, app, tasks, dims_rx, tx);
    }
}

fn start_monitor(
    i: usize,
    app: &App,
    tasks: &mut Tasks,
    dims_rx: &Arc<watch::Receiver<(u16, u16)>>,
    tx: &Sender<Msg>,
) {
    let panel = &app.panels[i];
    let task = spawn_monitor(
        i,
        panel.gen,
        app.panels_epoch,
        panel.server.clone(),
        dims_rx.clone(),
        app.sort,
        tx.clone(),
    );
    tasks.set_monitor(i, task);
}

/// Start every agent again with the new sort. The panels are the same ones, so
/// a view that is open stays, and a custom panel, which has no agent and no
/// order, is left alone.
pub(super) fn resort_agents(
    app: &App,
    dims_rx: &Arc<watch::Receiver<(u16, u16)>>,
    tx: &Sender<Msg>,
    tasks: &mut Tasks,
) {
    tasks.note_agent_restart();
    let dims = *dims_rx.borrow();
    for (i, panel) in app.panels.iter().enumerate() {
        if panel.server.custom_command.is_none() {
            start_monitor(i, app, tasks, dims_rx, tx);
        }
        if panel.mode == Mode::Docker {
            let task = crate::tasks::spawn_docker(
                i,
                panel.gen,
                app.panels_epoch,
                panel.server.clone(),
                dims,
                app.sort,
                tx.clone(),
            );
            tasks.set_aux(i, task);
        }
    }
}

#[cfg(test)]
#[path = "start_panels_tests.rs"]
mod tests;
