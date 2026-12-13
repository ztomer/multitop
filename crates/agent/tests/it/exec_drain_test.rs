//! Output still queued when the child is reaped reaches the client.
//!
//! The pump reaps the child between reads; whatever the child wrote and the
//! pump had not read yet is drained after that (`drain_post_exit`), never
//! dropped. Against a real shell whether anything is still queued at the reap
//! is a race, so the run-level tests reached the drain only on some runs and
//! the agent's line count moved between runs of one tree (MON.COVMEASURED).
//! Here the child has already exited and both streams hold more than one read,
//! so the first reap finds output waiting, every time.

use std::io::Write;
use std::os::fd::IntoRawFd;
use std::process::Stdio;
use std::time::{Duration, Instant};

use multitop_agent::exec::pty::Child;
use multitop_agent::exec::pump::pump;
use multitop_agent::exec::run::{Request, Watched};
use multitop_agent::exec::{ExecFrame, Stream};
use multitop_agent::proto::{decode_packet, Payload};

/// More than the pump's one 8 KiB read, and under a pipe's 16 KiB, so it is
/// written before the pump starts without blocking the writer.
const QUEUED: usize = 12 * 1024;

/// Whether `pid` has exited and waits to be reaped: `ps` says `Z`.
fn is_zombie(pid: u32) -> bool {
    multitop_spawn::command("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|o| o.stdout.trim_ascii_start().starts_with(b"Z"))
}

/// Reaps the child on every way out of the test, a panic included. `wait`, never
/// `kill`: `true` ends on its own, and once the pump has reaped it its pid is
/// free for the system to hand to someone else.
struct ReapOnDrop(std::process::Child);

impl Drop for ReapOnDrop {
    fn drop(&mut self) {
        let _ = self.0.wait();
    }
}

/// Every byte the pump sent on `want`, from the frames it wrote.
fn stream_bytes(bytes: &[u8], want: Stream) -> usize {
    let mut total = 0;
    let mut pos = 0;
    while pos + 8 <= bytes.len() {
        let end = pos + 8 + usize::from(u16::from_le_bytes([bytes[pos + 6], bytes[pos + 7]]));
        assert!(end <= bytes.len(), "a frame ran past the end of the stream");
        match decode_packet(&bytes[pos..end]) {
            Some(Payload::Exec(ExecFrame::Out { stream, bytes, .. })) if stream == want => {
                total += bytes.len();
            }
            other => assert!(
                matches!(other, Some(Payload::Exec(_))),
                "not an exec frame: {other:?}"
            ),
        }
        pos = end;
    }
    assert_eq!(pos, bytes.len(), "trailing bytes that are not a frame");
    total
}

#[test]
fn stderr_still_queued_when_the_child_is_reaped_is_delivered_whole() {
    let (master, mut master_w) = std::io::pipe().expect("stdout pipe");
    let (errpipe, mut errpipe_w) = std::io::pipe().expect("stderr pipe");
    // stdout: under one read and still open, as a pty held by a background
    // job is, so the drain meets a quiet stdout beside a busy stderr. stderr:
    // more than one read, then closed.
    master_w
        .write_all(&[b'o'; QUEUED / 3])
        .expect("queue stdout");
    errpipe_w.write_all(&[b'e'; QUEUED]).expect("queue stderr");
    drop(errpipe_w);

    // Exited before the pump starts, and not reaped: the pump's first wait
    // finds it gone while both pipes still hold a read's worth and more.
    let mut exited = ReapOnDrop(
        multitop_spawn::command("true")
            .stdin(Stdio::null())
            .spawn()
            .expect("spawn true"),
    );
    let pid = exited.0.id();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_zombie(pid) {
        assert!(Instant::now() < deadline, "`true` (pid {pid}) never exited");
        std::thread::sleep(Duration::from_millis(10));
    }

    let mut child = Child {
        master: master.into_raw_fd(),
        errpipe: errpipe.into_raw_fd(),
        pid: i32::try_from(pid).expect("a pid fits pid_t"),
    };
    let req = Request {
        command: "true",
        password: None,
        use_lock: false,
        cols: 80,
        rows: 24,
        host: "drain-test",
        lock_path: None,
        alive_every: multitop_agent::exec::pump::ALIVE_EVERY,
    };
    let mut sent = Vec::new();
    let mut seq = 0;
    let (reaped, _) = pump(&req, &mut Watched::new(&mut sent), &mut seq, &mut child);
    drop(master_w);

    assert!(reaped.is_some(), "the pump reaped the exited child");
    assert!(
        exited.0.wait().is_err(),
        "the pump, not std, reaped the child: nothing is left to wait for"
    );
    assert_eq!(
        stream_bytes(&sent, Stream::Stderr),
        QUEUED,
        "stderr queued at the reap was dropped, not drained"
    );
    assert_eq!(
        (child.master, child.errpipe),
        (-1, -1),
        "both streams closed once the child was gone"
    );
}
