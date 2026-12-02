//! Who carries out a confirmed process action: the seam between the key that
//! confirms a kill and the signal the kill sends.
//!
//! The confirmation is the part a key test is about; the signal is not. Before
//! this seam the two were one call, so `k_confirms_kill_and_starts_aux_task`
//! sent a real `kill -9 9999` through this build's local agent on every run,
//! and a mutation of the key table started a real journal follow for pid 7
//! (MON.TESTREALKILL). Now the confirm keys hand the action to the
//! [`ProcessRunner`] that `Tasks` holds: the event loop's is [`RealProcessRunner`],
//! a test's is a fake that records what it was asked to do.
//!
//! A seam a test can forget is not enough, so the real runner also refuses
//! outright once the process has said it is a test suite
//! ([`forbid_real_process_actions`], latched by the suite's local-server
//! helper, and always on in this crate's own unit tests). A test that reaches
//! the real runner fails on the spot rather than signalling a process.

use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::mpsc::Sender;
use tokio::task::JoinHandle;

use crate::app::{ExecKind, Msg};

use super::kill::{spawn_action, ProcessAction};

/// Carries out a confirmed kill, journal follow or renice.
pub trait ProcessRunner: Send + Sync {
    /// Start `kind` against `action`'s process; the handle is the panel's aux
    /// task, superseded and aborted like any other.
    fn start(&self, kind: ExecKind, action: ProcessAction, tx: Sender<Msg>) -> JoinHandle<()>;
}

/// The runner that sends the signal: `kill -9`, `journalctl -f`, `renice`
/// through the exec pty of the panel's host.
pub struct RealProcessRunner;

impl ProcessRunner for RealProcessRunner {
    /// # Panics
    ///
    /// In a process that called [`forbid_real_process_actions`], or in this
    /// crate's unit tests: a test never signals or journals a real process.
    fn start(&self, kind: ExecKind, action: ProcessAction, tx: Sender<Msg>) -> JoinHandle<()> {
        assert!(
            !real_actions_forbidden(),
            "a test sent a real {kind:?} to pid {} ({}) on {}: hand Tasks a fake ProcessRunner",
            action.pid,
            action.name,
            action.server.host,
        );
        spawn_action(kind, action, tx)
    }
}

static REAL_ACTIONS_FORBIDDEN: AtomicBool = AtomicBool::new(false);

/// Make every later [`RealProcessRunner::start`] in this process panic.
///
/// For a test suite, and only for one: there is no way back, because a suite
/// that turned the guard off for one test would have turned it off for every
/// test running beside it.
pub fn forbid_real_process_actions() {
    REAL_ACTIONS_FORBIDDEN.store(true, Ordering::SeqCst);
}

fn real_actions_forbidden() -> bool {
    cfg!(test) || REAL_ACTIONS_FORBIDDEN.load(Ordering::SeqCst)
}
