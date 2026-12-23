//! No test signals or journals a real process, whatever host it names
//! (MON.TESTREALKILL).
//!
//! This file deliberately goes through none of the shared test helpers: the
//! guard has to hold for a test that never called them, and for a remote
//! server as much as a local one. The host is under `.invalid`, so a guard
//! that stopped holding would send its `ssh` nowhere.

use multitop::app::{ExecKind, Msg};
use multitop::config::Server;
use multitop::tasks::{ProcessAction, ProcessRunner, RealProcessRunner};

fn remote() -> Server {
    Server {
        name: None,
        host: "planted.invalid".to_string(),
        port: 22,
        user: "admin".to_string(),
        upgrade_cmd: None,
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    }
}

/// Inside a runtime, as the event loop is: a guard that stopped holding must
/// fail on the missing panic, not on `tokio::spawn` finding no reactor.
fn start_real(kind: ExecKind) {
    let (tx, _rx) = tokio::sync::mpsc::channel::<Msg>(8);
    let action = ProcessAction {
        idx: 0,
        gen: 1,
        server: remote(),
        pid: 999_999,
        name: "planted".to_string(),
        pass: None,
        dims: (80, 24),
    };
    let handle = RealProcessRunner.start(kind, action, tx);
    handle.abort();
}

#[tokio::test]
#[should_panic(expected = "a test sent a real Kill")]
async fn a_real_kill_on_a_remote_host_fails_the_test() {
    start_real(ExecKind::Kill);
}

#[tokio::test]
#[should_panic(expected = "a test sent a real Journal")]
async fn a_real_journal_on_a_remote_host_fails_the_test() {
    start_real(ExecKind::Journal);
}

#[tokio::test]
#[should_panic(expected = "a test sent a real Renice")]
async fn a_real_renice_on_a_remote_host_fails_the_test() {
    start_real(ExecKind::Renice);
}
