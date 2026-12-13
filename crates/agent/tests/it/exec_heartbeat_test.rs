//! The run's heartbeat: the frame that tells a client a slow run from a wedge.

use multitop_agent::exec::pump::ALIVE_EVERY;
use multitop_agent::exec::run::{run, Request};
use multitop_agent::exec::{ExecFrame, Stream};

/// `command` run with a heartbeat every `alive_every`, as frames.
fn exec_beating(command: &str, alive_every: std::time::Duration) -> Vec<ExecFrame> {
    // No run here boots the developer's dotfiles (MON.SPAWNLOGINSHELL).
    multitop_testassert::home::bare_home(env!("CARGO_TARGET_TMPDIR"));
    let mut buf = Vec::new();
    let req = Request {
        command,
        password: None,
        use_lock: false,
        cols: 80,
        rows: 24,
        host: "test-host",
        lock_path: None,
        alive_every,
    };
    run(&req, &mut buf);
    crate::exec_run_test::frames(&buf).expect("the stream decodes")
}

/// A long run says it is alive, so a client can tell a slow compile from a
/// wedge without a timeout that has no upper bound to be right about.
///
/// The interval is the test's own (50 ms against a 300 ms child), so the beat
/// is seen without a second-long run; the production interval is pinned by
/// `real_runs_beat_once_a_second`.
#[test]
fn a_long_run_emits_heartbeats() {
    let frames = exec_beating("sleep 0.3; echo done", std::time::Duration::from_millis(50));
    let beats = frames
        .iter()
        .filter(|f| matches!(f, ExecFrame::Alive { .. }))
        .count();
    assert!(beats >= 1, "no heartbeat in a run six intervals long");
    let out: Vec<u8> = frames
        .iter()
        .filter_map(|f| match f {
            ExecFrame::Out {
                stream: Stream::Stdout,
                bytes,
                ..
            } => Some(bytes.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(String::from_utf8_lossy(&out).contains("done"));
}

/// The interval every real run beats at: a client's "is it wedged?" patience
/// is set against it.
#[test]
fn real_runs_beat_once_a_second() {
    assert_eq!(ALIVE_EVERY, std::time::Duration::from_secs(1));
}
