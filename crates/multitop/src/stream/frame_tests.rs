//! The frame reader against in-memory pipes, polled by hand so the order in
//! which bytes arrive on stdout and stderr is exact and nothing waits on a clock.

use super::read_frame;
use multitop_agent::proto::{encode_packet, Payload};
use std::future::Future;
use std::pin::Pin;
use std::task::Poll;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Poll `fut` exactly once, so the test decides what has arrived by then.
async fn poll_once<F: Future + Unpin>(fut: &mut F) -> Poll<F::Output> {
    std::future::poll_fn(|cx| Poll::Ready(Pin::new(&mut *fut).poll(cx))).await
}

/// A stderr line that lands between two halves of a packet header must not
/// cost the half already read (MON.READPACKETCANCEL). The header read used
/// to be a `read_exact` raced against stderr in a `select!`; `read_exact`
/// is not cancel-safe, so the stderr branch winning dropped the bytes it
/// had taken, and every packet after was read from the wrong offset. The
/// pipes are in memory and the reader is polled by hand, so the interleave
/// is exact and nothing waits on a clock.
#[tokio::test]
async fn a_stderr_line_between_two_halves_of_a_header_loses_nothing() {
    let packet = encode_packet(&Payload::Monitor(multitop_agent::render::Snapshot {
        host: "split-01".into(),
        ..Default::default()
    }));
    let (mut out_w, out_r) = tokio::io::duplex(4096);
    let (mut err_w, err_r) = tokio::io::duplex(4096);
    let mut stdout = BufReader::new(out_r);
    let mut stderr = BufReader::new(err_r).lines();
    let (mut preamble, mut errbuf) = (None, Vec::new());
    let mut fut = Box::pin(read_frame(
        &mut stdout,
        &mut stderr,
        None,
        &mut preamble,
        &mut errbuf,
    ));

    out_w.write_all(&packet[..3]).await.expect("first half");
    assert!(
        poll_once(&mut fut).await.is_pending(),
        "half a header is not a packet"
    );
    err_w.write_all(b"\nnoise\n").await.expect("stderr");
    assert!(
        poll_once(&mut fut).await.is_pending(),
        "a stderr line is not a packet"
    );
    out_w.write_all(&packet[3..]).await.expect("the rest");
    let Poll::Ready(read) = poll_once(&mut fut).await else {
        panic!("the whole packet has arrived, yet the reader still waits");
    };
    drop(fut);
    let Some(Payload::Monitor(snap)) = read.expect("the packet must read intact") else {
        panic!("expected a monitor packet");
    };
    assert_eq!(snap.host, "split-01");
    assert_eq!(errbuf, ["noise"]);
}

/// What stderr says after stdout has closed is still kept -- the reason a
/// session ended is written there -- and a blank line is not kept. Polled by
/// hand like the test above: stdout's end is seen first, then stderr speaks
/// and closes.
#[tokio::test]
async fn stderr_after_stdout_closes_is_kept_without_its_blank_lines() {
    let (out_w, out_r) = tokio::io::duplex(64);
    let (mut err_w, err_r) = tokio::io::duplex(64);
    drop(out_w);
    let mut stdout = BufReader::new(out_r);
    let mut stderr = BufReader::new(err_r).lines();
    let (mut preamble, mut errbuf) = (None, Vec::new());
    let mut fut = Box::pin(read_frame(
        &mut stdout,
        &mut stderr,
        None,
        &mut preamble,
        &mut errbuf,
    ));

    assert!(
        poll_once(&mut fut).await.is_pending(),
        "stderr is still open, so its last words may be coming"
    );
    err_w.write_all(b"\nlast words\n").await.expect("stderr");
    drop(err_w);
    let Poll::Ready(read) = poll_once(&mut fut).await else {
        panic!("both pipes have closed, yet the reader still waits");
    };
    drop(fut);
    assert!(read.expect("a close is not an error").is_none());
    assert_eq!(errbuf, ["last words"]);
}
