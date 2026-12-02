// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! `tty_reply` on a pipe: the bounded wait, the byte-at-a-time read that leaves
//! what follows the reply unread, and every way it gives up.

use multitop_agent::tty_reply::{read_reply, read_reply_from};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

const BEL: u8 = 0x07;

fn ends_in_bel(bytes: &[u8]) -> bool {
    bytes.last() == Some(&BEL)
}

#[test]
fn a_whole_reply_comes_back_and_what_follows_it_stays_unread() {
    let (mut rx, mut tx) = std::io::pipe().unwrap();
    tx.write_all(b"\x1b]11;rgb:ffff/ffff/ffff\x07typed")
        .unwrap();
    let got = read_reply_from(rx.as_raw_fd(), Duration::from_secs(5), ends_in_bel);
    assert_eq!(got.as_deref(), Some(&b"\x1b]11;rgb:ffff/ffff/ffff\x07"[..]));
    drop(tx);
    let mut rest = Vec::new();
    rx.read_to_end(&mut rest).unwrap();
    assert_eq!(
        rest, b"typed",
        "keystrokes after the reply belong to the event loop"
    );
}

#[test]
fn silence_times_out_within_its_bound() {
    let (rx, _tx) = std::io::pipe().unwrap();
    let start = Instant::now();
    assert_eq!(
        read_reply_from(rx.as_raw_fd(), Duration::from_millis(50), ends_in_bel),
        None
    );
    assert!(
        start.elapsed() >= Duration::from_millis(50),
        "it waited the bound"
    );
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "and not without one"
    );
}

#[test]
fn a_part_reply_then_silence_times_out() {
    let (rx, mut tx) = std::io::pipe().unwrap();
    tx.write_all(b"\x1b]11;rgb:00").unwrap();
    assert_eq!(
        read_reply_from(rx.as_raw_fd(), Duration::from_millis(50), ends_in_bel),
        None
    );
}

#[test]
fn end_of_input_before_the_reply_is_none() {
    let (rx, mut tx) = std::io::pipe().unwrap();
    tx.write_all(b"\x1b]11").unwrap();
    drop(tx);
    assert_eq!(
        read_reply_from(rx.as_raw_fd(), Duration::from_secs(5), ends_in_bel),
        None
    );
}

#[test]
fn a_zero_timeout_reads_nothing() {
    let (rx, mut tx) = std::io::pipe().unwrap();
    tx.write_all(&[BEL]).unwrap();
    assert_eq!(
        read_reply_from(rx.as_raw_fd(), Duration::ZERO, ends_in_bel),
        None
    );
}

#[test]
fn a_descriptor_that_cannot_be_read_is_none() {
    // A write end: poll reports it, the read fails.
    let (_rx, tx) = std::io::pipe().unwrap();
    assert_eq!(
        read_reply_from(tx.as_raw_fd(), Duration::from_millis(200), ends_in_bel),
        None
    );
}

#[test]
fn read_reply_with_no_time_left_gives_up_before_touching_stdin() {
    // The binary's entry point: stdin here is the test runner's, which no
    // test may read, and a zero bound returns before the first poll.
    assert_eq!(read_reply(Duration::ZERO, ends_in_bel), None);
}
