//! Paths of the agent no other test reached on every run (MON.AGENTCOVMARGIN).
//!
//! `pty::wait` is the reason this file exists. `exec::run` reaches it only when
//! the pump ends on the child's end-of-stream before a non-blocking `waitpid`
//! has seen the child exit -- a race between the child closing its pty and the
//! kernel marking it a zombie. So it ran in some coverage runs and not others,
//! and the agent crate's count moved by its nine lines between two runs of the
//! same tree. It is called directly here, so it runs every time.

#![cfg(test)]

use std::ffi::CString;
use std::io::Read;
use std::os::fd::AsRawFd;

use multitop_agent::adapt::adapt;
use multitop_agent::docker_transport::DockerEndpoint;
use multitop_agent::exec::{pty, script, MarkerKind, PW_READY_SENTINEL};
use multitop_agent::mcp_tools::{Live, System};
use multitop_agent::surface::Rgb;

#[test]
fn wait_reaps_the_child_and_says_when_there_is_none() {
    let argv: Vec<CString> = ["/bin/sh", "-c", "exit 3"]
        .iter()
        .map(|a| CString::new(*a).unwrap())
        .collect();
    // A zero size takes the agent's default window, as `serve` asks for one.
    let mut child = pty::spawn(&argv, 0, 0).unwrap();
    // Waited on before the pty is closed: closing the master first hangs up
    // the child's terminal, and a child that has not exited yet dies of SIGHUP.
    let ended = pty::wait(child.pid);
    child.close();
    assert_eq!((ended.code, ended.signalled), (3, false));
    // Reaped already: there is no child to wait for, and that is not a success.
    let again = pty::wait(child.pid);
    assert_eq!((again.code, again.signalled), (-1, false));
}

/// A NUL byte in the command cannot be quoted into any shell word; `wrap`
/// refuses it rather than emitting it (MT.SHLEX).
#[test]
fn a_command_with_a_nul_byte_is_refused_by_wrap() {
    assert_eq!(script::wrap("echo a\0b", false), None);
    assert_eq!(script::wrap("echo a\0b", true), None);
}

#[test]
fn a_password_run_waits_for_the_password_before_the_command() {
    let plain = script::wrap("true", false).unwrap();
    let with = script::wrap("true", true).unwrap();
    assert!(!plain.contains(PW_READY_SENTINEL));
    let ready = with.find(PW_READY_SENTINEL).unwrap();
    let body = with.find(&plain).unwrap();
    assert!(
        ready < body,
        "the command runs before the password is asked for"
    );
}

#[test]
fn every_marker_survives_its_byte() {
    for k in [
        MarkerKind::PwReady,
        MarkerKind::SudoFailed,
        MarkerKind::LockHeld,
        MarkerKind::Started,
        MarkerKind::Done,
    ] {
        assert_eq!(MarkerKind::from_u8(k.as_u8()), Some(k));
    }
    assert_eq!(MarkerKind::from_u8(5), None);
}

#[test]
fn an_adapted_palette_lists_every_role() {
    let theme = &multitop_agent::color::THEMES[0];
    let adapted = adapt(theme, Rgb::new(0, 0, 0), 1.0).unwrap();
    let roles = adapted.roles();
    let bg = Rgb::new(0, 0, 0);
    let worst = roles
        .iter()
        .map(|c| c.contrast_ratio(bg))
        .fold(f32::INFINITY, f32::min);
    assert!((adapted.worst_contrast(bg) - worst).abs() < f32::EPSILON);
}

#[test]
fn containers_at_a_dead_endpoint_name_the_endpoint() {
    let dead = DockerEndpoint::Unix("/nonexistent/multitop-test/docker.sock".into());
    let err = Live::new().containers(&dead).unwrap_err();
    assert!(
        err.contains("unix:///nonexistent/multitop-test/docker.sock"),
        "{err}"
    );
}

#[test]
fn an_mcp_server_clones_onto_the_same_system() {
    let server = multitop_agent::mcp::Server::new(Live::new());
    let _twin = server.clone();
}

#[test]
fn the_exec_mode_has_its_word() {
    assert_eq!(multitop_agent::Mode::Exec.word(), "exec");
}

#[test]
fn write_fd_writes_every_byte_or_says_why_not() {
    let (mut reader, writer) = std::io::pipe().unwrap();
    pty::write_fd(writer.as_raw_fd(), b"hunter2\n").unwrap();
    drop(writer);
    let mut got = Vec::new();
    reader.read_to_end(&mut got).unwrap();
    assert_eq!(got, b"hunter2\n");
    let err = pty::write_fd(-1, b"x").unwrap_err();
    assert_eq!(err.raw_os_error(), Some(libc::EBADF));
}
