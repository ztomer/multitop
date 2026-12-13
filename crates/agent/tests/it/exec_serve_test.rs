// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! `multitop-agent exec` through the shipped binary: the request that never
//! comes still ends in a failure the client can read, and the pty's window is
//! the request's, else the positional arguments', else the defaults.

use std::io::Write;
use std::process::Stdio;

use multitop_agent::consts::{DEFAULT_PTY_COLS, DEFAULT_PTY_ROWS};
use multitop_agent::exec::ExecFrame;
use multitop_agent::proto::{encode_packet, Payload};

/// Everything the agent printed for `request` (none: stdin closes unwritten).
fn exec(args: &[&str], request: Option<(&str, u16, u16)>) -> String {
    // spawn-ok(SP3 subject=exec): exec mode's pty and its stdin request are the subject; a pty window exists only for a real child
    let mut agent = multitop_spawn::command(env!("CARGO_BIN_EXE_multitop-agent"))
        .env(
            "HOME",
            multitop_testassert::home::bare_home(env!("CARGO_TARGET_TMPDIR")),
        )
        .arg("exec")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    {
        let mut stdin = agent.stdin.take().unwrap();
        if let Some((command, cols, rows)) = request {
            let packet = encode_packet(&Payload::Exec(ExecFrame::Request {
                command: command.to_string(),
                password: None,
                use_lock: false,
                cols,
                rows,
            }));
            stdin.write_all(&packet).unwrap();
        }
    }
    let out = agent.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn no_request_ends_in_a_failure_the_client_can_read() {
    let out = exec(&[], None);
    assert!(out.contains("no readable exec request on stdin"), "{out:?}");
}

#[test]
fn the_requests_window_wins() {
    let out = exec(&["host", "100", "30"], Some(("stty size", 90, 20)));
    assert!(out.contains("20 90"), "{out:?}");
}

#[test]
fn a_request_naming_no_window_takes_the_positional_one() {
    let out = exec(&["host", "100", "30"], Some(("stty size", 0, 0)));
    assert!(out.contains("30 100"), "{out:?}");
}

#[test]
fn with_neither_the_window_is_the_default() {
    // The parser's own default is already the pty's; a zero is how a caller
    // says "none".
    let out = exec(&["host", "0", "0"], Some(("stty size", 0, 0)));
    let want = format!("{DEFAULT_PTY_ROWS} {DEFAULT_PTY_COLS}");
    assert!(out.contains(&want), "{want} in {out:?}");
}

#[test]
fn a_positional_window_past_u16_is_held_at_its_largest() {
    let out = exec(&["host", "70000", "30"], Some(("stty size", 0, 0)));
    assert!(out.contains(&format!("30 {}", u16::MAX)), "{out:?}");
}

/// Everything the agent printed for raw stdin bytes, with `home` as `$HOME`.
fn exec_raw(input: &[u8], home: Option<&std::path::Path>) -> String {
    // spawn-ok(SP3 subject=exec_raw): exec mode's raw stdin parse and $HOME are read by the started process; the contract test of its input
    let mut cmd = multitop_spawn::command(env!("CARGO_BIN_EXE_multitop-agent"));
    cmd.env(
        "HOME",
        multitop_testassert::home::bare_home(env!("CARGO_TARGET_TMPDIR")),
    );
    cmd.arg("exec")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(home) = home {
        cmd.env("HOME", home);
    }
    let mut agent = cmd.spawn().unwrap();
    agent.stdin.take().unwrap().write_all(input).unwrap();
    let out = agent.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn request(command: &str, use_lock: bool) -> Vec<u8> {
    encode_packet(&Payload::Exec(ExecFrame::Request {
        command: command.to_string(),
        password: None,
        use_lock,
        cols: 80,
        rows: 24,
    }))
}

#[test]
fn a_packet_that_is_not_a_request_is_no_request() {
    let hello = encode_packet(&Payload::Hello(multitop_agent::proto::Hello::new(
        "0.43.0".into(),
    )));
    let out = exec_raw(&hello, None);
    assert!(out.contains("no readable exec request on stdin"), "{out:?}");
}

#[test]
fn a_command_with_a_nul_byte_is_refused_not_cut() {
    let out = exec_raw(&request("echo a\0b", false), None);
    assert!(out.contains("contains a NUL byte"), "{out:?}");
}

#[test]
fn a_lock_that_cannot_be_made_is_a_failure_not_contention() {
    // $HOME is a file: no lock directory can be made under it.
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home-is-a-file");
    std::fs::write(&home, "").unwrap();
    let out = exec_raw(&request("echo ran", true), Some(&home));
    assert!(out.contains("could not take the upgrade lock"), "{out:?}");
    assert!(!out.contains("ran\r\n"), "the command never ran: {out:?}");
}
