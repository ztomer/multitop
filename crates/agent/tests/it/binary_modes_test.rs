// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! `run_agent` through the shipped binary: the answers it gives and leaves on
//! (`--version`, `--help`, an unknown flag) and the monitor mode a client
//! starts, which ends on its own when the client's end of stdin closes. Each
//! run ends through the process's own exit, never a kill.

use std::process::{Output, Stdio};

/// The agent run to its own exit. Its stdin is a pipe closed at once, the
/// client's pipe as a client leaving makes it: the monitor reads every stdin
/// but a terminal's for its client leaving, so this is how a monitor run ends.
fn agent(args: &[&str]) -> Output {
    // spawn-ok(SP3 subject=agent): the shipped binary's exit codes and its end on a closed stdin are the subject; no in-process run has a process exit
    let mut child = multitop_spawn::command(env!("CARGO_BIN_EXE_multitop-agent"))
        .args(args)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn version_names_the_agent_and_its_version() {
    let out = agent(&["--version"]);
    assert!(out.status.success());
    assert_eq!(
        text(&out.stdout),
        format!("multitop-agent {}\n", multitop_agent::consts::AGENT_VERSION)
    );
    assert_eq!(agent(&["-V"]).stdout, out.stdout);
}

#[test]
fn every_spelling_of_help_prints_the_usage() {
    let usage = multitop_agent::usage();
    for flag in ["--help", "-h", "help"] {
        let out = agent(&[flag]);
        assert!(out.status.success(), "{flag}");
        assert_eq!(text(&out.stdout), usage, "{flag}");
    }
}

#[test]
fn an_unknown_flag_says_so_and_prints_the_usage() {
    let out = agent(&["--no-such-flag"]);
    assert_eq!(text(&out.stdout), multitop_agent::usage());
    assert!(
        text(&out.stderr).contains("unrecognised option"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn monitor_mode_draws_and_leaves_when_its_stdin_closes() {
    // stdin is closed from the start, so the first tick is the last.
    let out = agent(&[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(!out.stdout.is_empty(), "a frame was drawn before it left");
    assert!(
        !text(&out.stdout).contains("\x1b[?25l"),
        "not a terminal: the cursor is left alone"
    );
}

/// The agent in monitor mode with `stdin` as given, run to its own exit or
/// to `bound`, whichever comes first: `Some(stdout)` when it left by itself,
/// `None` when it was still sampling at the bound (and is then killed, so a
/// red run fails rather than hangs). stdout is drained on its own thread so
/// a full pipe never stalls the child.
fn monitor_with_stdin(stdin: Stdio, bound: std::time::Duration) -> Option<Vec<u8>> {
    use std::io::Read;
    // spawn-ok(SP3 subject=monitor_with_stdin): monitor mode ending on its client's stdin closing is a process boundary; the contract test of that ending
    let mut child = multitop_spawn::command(env!("CARGO_BIN_EXE_multitop-agent"))
        .env("NO_COLOR", "1")
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let drain = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let deadline = std::time::Instant::now() + bound;
    while std::time::Instant::now() < deadline {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "{status}");
            return Some(drain.join().unwrap());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

#[test]
fn monitor_mode_with_stdin_at_dev_null_leaves_within_its_bound() {
    // /dev/null is what a harness, a LaunchAgent and `nohup` hand over: no
    // client can ever speak on it, and its EOF comes at once, so the first
    // tick is the last -- exactly as for a client's pipe closed at once.
    let bound = std::time::Duration::from_secs(20);
    let out = monitor_with_stdin(Stdio::null(), bound)
        .expect("monitor mode with stdin at /dev/null was still running at its 20 s bound");
    assert!(!out.is_empty(), "a frame was drawn before it left");
}

#[test]
fn monitor_mode_with_stdin_a_file_reads_it_and_leaves_at_its_end() {
    // A regular file is read like the client's pipe -- its lines are the
    // client's words -- and its end is the client leaving.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stdin");
    std::fs::write(&path, multitop_agent::stdin_watch::size_line(100, 30)).unwrap();
    let file = std::fs::File::open(&path).unwrap();
    let bound = std::time::Duration::from_secs(20);
    let out = monitor_with_stdin(Stdio::from(file), bound)
        .expect("monitor mode with stdin a file was still running at its 20 s bound");
    assert!(!out.is_empty(), "a frame was drawn before it left");
}
