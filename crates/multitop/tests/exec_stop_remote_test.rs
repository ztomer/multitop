//! A remote run's agent tears itself down when the client stops (M.REMOTESTOP).
//!
//! On a remote host the client's `SIGTERM` (M.KILLDROP) reaches `ssh`, never
//! the agent: the agent is `ssh`'s remote child and hears nothing. It stops
//! only because its write to the closed channel fails, which the agent latches
//! (`Watched`, 0615a25) and the pump reads as "end the run". The local stop
//! test cannot see that path -- there the agent is signalled directly and its
//! own handler does the work -- so this one puts a relay between the two.
//!
//! The relay is `ssh`'s shape: the agent runs as a child that the client never
//! signals, its stdout runs through a pipe the relay holds, and the relay dying
//! closes that pipe.
//!
//! The binary is the one that points the agent seam (`MULTITOP_AGENT_EXE`)
//! somewhere other than this build's `multitop`, so the monitor-session test
//! that needs a fake agent lives here too; [`SEAM`] keeps the two apart.

// A test crate, said where clippy reads it (see child_isolation_test.rs).
#![cfg(test)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use multitop::app::Msg;
use multitop::ssh;
use tokio::io::AsyncReadExt;

/// Held by each test for as long as its value of the process-wide agent seam
/// must stand.
static SEAM: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// `(pid, ppid)` of every process whose command line contains `needle`.
fn holders(needle: &str) -> Vec<(i32, i32)> {
    let out = multitop_spawn::command("ps")
        .args(["-axo", "pid=,ppid=,command="])
        .output()
        .expect("ps runs");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains(needle) && !l.contains("ps -axo"))
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?))
        })
        .collect()
}

/// The owner reaps, pass or fail.
struct ReapOnDrop(String);

impl Drop for ReapOnDrop {
    fn drop(&mut self) {
        for (pid, _) in holders(&self.0) {
            let _ = multitop_spawn::command("kill")
                .args(["-9", &pid.to_string()])
                .status();
        }
    }
}

/// Install the relay as `<dir>/multitop-agent` (the name `local_agent_command`
/// runs as-is) and name it through the seam. It runs the real agent as the
/// first stage of a pipeline: a `SIGTERM` to the relay's pid ends the relay
/// alone, and the agent's next write meets a pipe whose reader is `cat`, which
/// ends on the client's closed stdout in turn -- as `sshd` closes the channel.
fn install_relay(dir: &Path) {
    let relay = dir.join("multitop-agent");
    let script = format!(
        "#!/bin/sh\n\"{}\" --agent \"$@\" | cat\n",
        // spawn-ok(SP3 subject=install_relay): the relay's SIGTERM ending a pipeline as sshd does is the subject; only real processes carry the signal and the pipe
        env!("CARGO_BIN_EXE_multitop")
    );
    std::fs::write(&relay, script).expect("write relay");
    std::fs::set_permissions(&relay, std::fs::Permissions::from_mode(0o755)).expect("chmod relay");
    std::env::set_var("MULTITOP_AGENT_EXE", &relay);
}

#[tokio::test]
async fn a_remote_agent_ends_its_run_when_the_client_stops_the_relay() {
    let _seam = SEAM.lock().await;
    // The server comes from the seam every test uses; the relay then replaces
    // the agent it names, so this test alone runs behind the relay.
    let server = common::local_server("localhost");
    let dir = tempfile::tempdir().expect("tempdir");
    install_relay(dir.path());

    let token = format!("remote-stop-{}", std::process::id());
    let _reap = ReapOnDrop(token.clone());
    // Ignores the hangup and SIGTERM, as a tool busy in a trap would, and
    // keeps writing: the writes are what meet the closed channel. Bounded by
    // its own clock, so a leak this test fails to reap still ends in a minute.
    let ready = format!("ready-{token}");
    let request = multitop_agent::exec::ExecFrame::Request {
        command: format!(
            "trap '' HUP TERM; echo {ready}; end=$(( $(date +%s) + 60 )); \
             while [ $(date +%s) -lt $end ]; do echo {token}; sleep 0.05; done"
        ),
        password: None,
        use_lock: false,
        cols: 80,
        rows: 24,
    };
    let mut child = ssh::spawn_exec(&server, &request).await.expect("spawn");
    let mut stdout = child.stdout.take().expect("stdout");
    let mut seen = Vec::new();
    let mut buf = [0u8; 4096];
    let started = Instant::now();
    while !seen.windows(ready.len()).any(|w| w == ready.as_bytes()) {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "calibration: the command never started"
        );
        let n = tokio::time::timeout(Duration::from_secs(30), stdout.read(&mut buf))
            .await
            .expect("agent output in time")
            .expect("agent output");
        assert!(n > 0, "calibration: the agent ended before the command ran");
        seen.extend_from_slice(&buf[..n]);
    }
    // The relay is what the client holds: the agent is a different process,
    // one the client's stop never names.
    let before = holders(&token);
    assert!(
        !before.is_empty(),
        "calibration: the command is not running, saw {before:?}"
    );

    // The client's stop: SIGTERM to the relay (the ssh), then the pipes close.
    drop(child);
    drop(stdout);

    // The agent's own grace for the command's session is 2 s; the client's
    // stop grace covers it. Past that bound the agent has not torn down.
    let deadline = Instant::now() + ssh::STOP_GRACE + Duration::from_secs(5);
    let mut left = holders(&token);
    while !left.is_empty() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
        left = holders(&token);
    }
    assert!(
        left.is_empty(),
        "the remote agent's run outlived the client's stop by {:?}: {left:?}",
        ssh::STOP_GRACE + Duration::from_secs(5)
    );
}

/// A monitor session that ends before its first packet says so, under the
/// banner row (MON.RESIZECHECK).
///
/// The line went out as a one-row frame and the host banner, drawn over row 0,
/// ate it: an unreachable host showed an empty box. This drives the real
/// `spawn_monitor` against an agent that answers with the framing magic and
/// then closes, which is the session `Connection to <host> closed` reports.
#[tokio::test]
async fn a_session_that_closes_before_any_packet_says_why_under_the_banner() {
    let _seam = SEAM.lock().await;
    let _g = multitop::password_store::lock_for_test_async().await;
    multitop::password_store::enable_mock_store();
    multitop::password_store::clear_mock_store();
    let server = common::local_server("localhost");
    // The resolver runs `<dir>/multitop-agent` as-is. The fake opens the
    // stream with the magic, so `connect` accepts it, says why on stderr,
    // and closes before a header is complete.
    let dir = tempfile::tempdir().expect("tempdir");
    let agent = dir.path().join("multitop-agent");
    std::fs::write(
        &agent,
        "#!/bin/sh\nprintf MTOP\necho 'agent gave up: no procfs' >&2\n",
    )
    .expect("write fake agent");
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    // A session that closes after the handshake is the subject; only a real child closes its pipes
    std::env::set_var("MULTITOP_AGENT_EXE", &agent);

    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let (_dims_tx, dims_rx) = tokio::sync::watch::channel((80u16, 24u16));
    let task = multitop::run::spawn::spawn_monitor(
        0,
        1,
        7,
        server,
        std::sync::Arc::new(dims_rx),
        multitop_agent::SortBy::Cpu,
        tx,
    );
    let lines = loop {
        if let Msg::Frame { lines, epoch, .. } =
            rx.recv().await.expect("the task reports before it sleeps")
        {
            assert_eq!(epoch, 7, "stamped with its epoch");
            break lines;
        }
    };
    task.abort();

    assert_eq!(
        lines.len(),
        2,
        "row 0 for the banner, then the reason: {lines:?}"
    );
    assert!(lines[0].is_empty(), "row 0 is the banner's: {lines:?}");
    let reason = multitop_agent::color::strip_ansi(&lines[1]);
    assert!(
        reason.contains("agent gave up: no procfs"),
        "the agent's last stderr line, not a bare close: {reason}"
    );
}
