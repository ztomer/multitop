//! Read a terminal's reply to a query, as bytes, bounded.
//!
//! A terminal answers `OSC 11 ; ?` ("what is your background?") on the
//! process's own stdin. The first reader took it through crossterm's event
//! parser, which turns `ESC ]` into an Alt+`]` KEY and `ESC \` into Alt+`\`,
//! so the ESC that both terminators need never reached the collected string:
//! measured on 2026-10-10 against a pty that answered with either terminator,
//! the probe timed out every time and reported `Unknown`. Detection then fell
//! back to `COLORFGBG`, which most terminals do not set, and the light-terminal
//! adaptation it feeds ran on a guess.
//!
//! The reply is not a keystroke, so it is read as what it is: bytes, with
//! `poll(2)` bounding the wait -- a terminal that does not know the answer says
//! nothing at all, and a read without a bound hangs startup (the bug the
//! original probe shipped with). One byte per read, so nothing typed after the
//! reply is consumed here: it belongs to the event loop.

#[cfg(unix)]
use std::io;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

/// Read stdin until `done` says the bytes so far are a whole reply, or
/// `timeout` passes. `None` on timeout, end of input, or a read error.
///
/// Stdin must be a terminal in raw mode, or the reply waits for a newline the
/// terminal never sends.
#[cfg(unix)]
pub fn read_reply(timeout: Duration, done: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    read_reply_from(libc::STDIN_FILENO, timeout, done)
}

/// Windows (MON.WINDOWS, best effort, untested): no `poll(2)` on a console handle, so the
/// query is not read and the answer is `None`, the same as a terminal that never replies;
/// the caller's fallback (`COLORFGBG`, then the dark default) decides the background.
#[cfg(windows)]
pub fn read_reply(_timeout: Duration, _done: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    None
}

/// [`read_reply`] on any readable descriptor: stdin in the binary, a pipe in
/// the tests, which is how the bounded wait, the one-byte reads and each `None`
/// are exercised without a terminal.
#[cfg(unix)]
pub fn read_reply_from(
    fd: libc::c_int,
    timeout: Duration,
    done: impl Fn(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    let deadline = Instant::now() + timeout;
    let mut collected = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return None;
        }
        // Whole milliseconds rounded UP: truncated, a 49.9 ms remainder
        // polled 49 ms and the read gave up before its bound (seen as a red
        // `silence_times_out_within_its_bound` under coverage load), and a
        // sub-millisecond one polled 0 and spun.
        let ms = i32::try_from(remaining.as_micros().div_ceil(1000)).unwrap_or(i32::MAX);
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one live `pollfd`, and the count passed is one.
        let rc = unsafe { libc::poll(&raw mut pfd, 1, ms) };
        if rc < 0 {
            if io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            return None;
        }
        if rc == 0 {
            return None;
        }
        let mut byte = 0u8;
        // SAFETY: `byte` is a live local, valid for the one byte asked for.
        let n = unsafe { libc::read(fd, (&raw mut byte).cast(), 1) };
        if n <= 0 {
            return None;
        }
        collected.push(byte);
        if done(&collected) {
            return Some(collected);
        }
    }
}
