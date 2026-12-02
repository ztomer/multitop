// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! `multitop-agent exec` through the shipped binary: the request that never
//! comes still ends in a failure the client can read, and the pty's window is
//! the request's, else the positional arguments', else the defaults.

use std::io::Write;
use std::process::{Command, Stdio};

use multitop_agent::consts::{DEFAULT_PTY_COLS, DEFAULT_PTY_ROWS};
use multitop_agent::exec::ExecFrame;
use multitop_agent::proto::{encode_packet, Payload};

/// Everything the agent printed for `request` (none: stdin closes unwritten).
fn exec(args: &[&str], request: Option<(&str, u16, u16)>) -> String {
    let mut agent = Command::new(env!("CARGO_BIN_EXE_multitop-agent"))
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
