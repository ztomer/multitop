//! One-shot `kill -9 <pid>` via the Exec pty.
//!
//! Reuses the same `MTOP` framing as upgrade, but with `use_lock:false` and
//! no `STARTED` state: a kill is a momentary action, not a session-long log.
//! Mirrors `tasks/upgrade.rs` for agent install retry and stall handling.

use tokio::sync::mpsc::Sender;
use tokio::task::JoinHandle;

use crate::app::Msg;
use crate::config::Server;

use super::exec_runner::{generic_exec, ExecAction};

/// What a process action needs to know, as one value.
///
/// `kill`, `journal` and `renice` are the same action against the same process:
/// three spawners that each carried the same seven scalars, and adding the
/// eighth -- the pane size -- put them over the arity clippy enforces. A
/// suppression would have hidden the fact that the three had grown a field
/// together, which is the thing worth seeing. Grouped instead.
///
/// The size is in here for the reason it is in [`ExecAction::dims`]: it is the
/// window the child's output is drawn into, and these three draw into a pane.
pub struct ProcessAction {
    pub idx: usize,
    pub gen: u64,
    pub server: Server,
    pub pid: u32,
    pub name: String,
    pub pass: Option<String>,
    pub dims: (u16, u16),
}

/// `kill -9` the process, on the panel that listed it.
///
/// `success: false` on all three, unchanged from before the group existed: a
/// kill, a journal follow and a renice are actions whose outcome nobody reads a
/// boolean for, and the note carries what did happen.
#[must_use]
fn spawn_kill(action: ProcessAction, tx: Sender<Msg>) -> JoinHandle<()> {
    let ProcessAction { idx, gen, .. } = &action;
    let (idx, gen) = (*idx, *gen);
    tokio::spawn(async move {
        let outcome = run_kill(action, &tx).await;
        let _ = tx
            .send(Msg::AuxDone {
                panel: idx,
                gen,
                note: Some(outcome),
                success: false,
            })
            .await;
    })
}

/// Follow one unit's journal, in this panel.
#[must_use]
fn spawn_journal(action: ProcessAction, tx: Sender<Msg>) -> JoinHandle<()> {
    let ProcessAction { idx, gen, .. } = &action;
    let (idx, gen) = (*idx, *gen);
    tokio::spawn(async move {
        let outcome = run_journal(action, &tx).await;
        let _ = tx
            .send(Msg::AuxDone {
                panel: idx,
                gen,
                note: Some(outcome),
                success: false,
            })
            .await;
    })
}

/// Start the confirmed per-process action `kind`, in this panel.
///
/// Reached only through [`super::RealProcessRunner`], which refuses in a test.
#[must_use]
pub(super) fn spawn_action(
    kind: crate::app::ExecKind,
    action: ProcessAction,
    tx: Sender<Msg>,
) -> JoinHandle<()> {
    match kind {
        crate::app::ExecKind::Kill => spawn_kill(action, tx),
        crate::app::ExecKind::Journal => spawn_journal(action, tx),
        crate::app::ExecKind::Renice => spawn_renice(action, tx),
    }
}

/// Renice the process, in this panel.
#[must_use]
fn spawn_renice(action: ProcessAction, tx: Sender<Msg>) -> JoinHandle<()> {
    let ProcessAction { idx, gen, .. } = &action;
    let (idx, gen) = (*idx, *gen);
    tokio::spawn(async move {
        let outcome = run_renice(action, &tx).await;
        let _ = tx
            .send(Msg::AuxDone {
                panel: idx,
                gen,
                note: Some(outcome),
                success: false,
            })
            .await;
    })
}

#[must_use]
pub fn spawn_tail(
    idx: usize,
    gen: u64,
    server: Server,
    pass: Option<String>,
    dims: (u16, u16),
    tx: Sender<Msg>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let outcome = run_tail(idx, gen, &server, pass.as_deref(), dims, &tx).await;
        let _ = tx
            .send(Msg::AuxDone {
                panel: idx,
                gen,
                note: Some(outcome),
                success: false,
            })
            .await;
    })
}

async fn run_kill(action: ProcessAction, tx: &Sender<Msg>) -> String {
    let ProcessAction {
        idx,
        gen,
        server,
        pid,
        name,
        pass,
        dims,
    } = &action;
    let command = format!("kill -9 {pid}");
    let header = format!("Kill {pid}:{name} on {}", server.host);
    let desc = format!("kill {pid}:{name}");
    generic_exec(&ExecAction {
        idx: *idx,
        gen: *gen,
        server,
        command: &command,
        pass: pass.as_deref(),
        dims: *dims,
        tx,
        header: &header,
        action_desc: &desc,
    })
    .await
}

async fn run_journal(action: ProcessAction, tx: &Sender<Msg>) -> String {
    let ProcessAction {
        idx,
        gen,
        server,
        pid,
        name,
        pass,
        dims,
    } = &action;
    let command = format!(
        "journalctl --no-pager -n 200 -f -u {name}.service 2>/dev/null || journalctl --no-pager -n 200 -f --pid={pid} 2>/dev/null || tail -F /proc/{pid}/fd/1 2>/dev/null || tail -n 200 -F /var/log/syslog"
    );
    let header = format!("Journal {pid}:{name} on {}", server.host);
    let desc = format!("journal {pid}:{name}");
    generic_exec(&ExecAction {
        idx: *idx,
        gen: *gen,
        server,
        command: &command,
        pass: pass.as_deref(),
        dims: *dims,
        tx,
        header: &header,
        action_desc: &desc,
    })
    .await
}

async fn run_renice(action: ProcessAction, tx: &Sender<Msg>) -> String {
    let ProcessAction {
        idx,
        gen,
        server,
        pid,
        name,
        pass,
        dims,
    } = &action;
    let command = format!("renice -n 10 -p {pid}");
    let header = format!("Renice {pid}:{name} on {}", server.host);
    let desc = format!("renice {pid}:{name}");
    generic_exec(&ExecAction {
        idx: *idx,
        gen: *gen,
        server,
        command: &command,
        pass: pass.as_deref(),
        dims: *dims,
        tx,
        header: &header,
        action_desc: &desc,
    })
    .await
}

async fn run_tail(
    idx: usize,
    gen: u64,
    server: &Server,
    pass: Option<&str>,
    dims: (u16, u16),
    tx: &Sender<Msg>,
) -> String {
    let command = "tail -n 200 -F /var/log/syslog 2>/dev/null || tail -n 200 -F /var/log/messages 2>/dev/null || journalctl --no-pager -n 200 -f 2>/dev/null";
    let header = format!("Tail syslog on {}", server.host);
    generic_exec(&ExecAction {
        idx,
        gen,
        server,
        command,
        pass,
        dims,
        tx,
        header: &header,
        action_desc: "tail",
    })
    .await
}
