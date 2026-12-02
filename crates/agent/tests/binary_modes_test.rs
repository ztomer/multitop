// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! `run_agent` through the shipped binary: the answers it gives and leaves on
//! (`--version`, `--help`, an unknown flag) and the monitor mode a client
//! starts, which ends on its own when the client's end of stdin closes. Each
//! run ends through the process's own exit, never a kill.

use std::process::{Command, Output, Stdio};

/// The agent run to its own exit. Its stdin is a pipe closed at once: the
/// monitor watches only a pipe or a socket for its client leaving (a terminal
/// or /dev/null is never "gone"), so this is how a monitor run ends.
fn agent(args: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_multitop-agent"))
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
