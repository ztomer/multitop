//! The local-agent path, which does **not** use `ssh` at all.
//!
//! `spawn_local_agent` execs the agent binary directly; that is the whole
//! distinction. These tests were `#[ignore]`d as "requires ssh binary in
//! PATH" -- and `ssh` is present on every machine that has ever run them, so
//! the stated precondition was satisfied while the tests still failed. What
//! they actually need is an agent the test binary can reach, and they now
//! name one: this build's `multitop`, through `MULTITOP_AGENT_EXE` (see
//! `common`). Un-ignored 2026-09-20; while ignored they had rotted past the
//! `Hello` frame the stream now opens with.
//!
//! The "requires ssh" label was the same mistake the seventh review pass fixed
//! in `stream.rs`, where a local panel's missing agent binary was reported as
//! "ssh command not found" -- surviving here, in the metadata of the tests
//! that exercise that very path.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

use crate::common;

use multitop::ssh::{spawn_local_agent, Mode};
use multitop_agent::proto::{decode_packet, Payload};
use multitop_agent::SortBy;
use tokio::io::AsyncReadExt;
use tokio::io::BufReader;

/// The palette these tests draw with: a view over a theme's own stated
/// background, so the escapes are that theme's own and an assertion naming a
/// colour is asserting what the theme says.
fn pal() -> multitop_agent::palette_view::PaletteView {
    multitop_agent::palette_view::PaletteView::for_theme(&multitop_agent::color::KARE)
}

/// One framed packet off the agent's stdout, length-driven like the client.
///
/// A helper is outside clippy's test exemption, so it reports rather than
/// panics; the `#[test]` caller unwraps with the reason.
async fn read_packet<R: tokio::io::AsyncRead + Unpin>(reader: &mut R) -> Result<Payload, String> {
    let mut header = [0u8; 8];
    reader
        .read_exact(&mut header)
        .await
        .map_err(|e| format!("read header: {e}"))?;
    if &header[..4] != multitop_agent::proto::MAGIC {
        return Err(format!("bad magic: {:?}", &header[..4]));
    }

    let payload_len = u16::from_le_bytes([header[6], header[7]]) as usize;
    if payload_len == 0 {
        return Err("empty payload".to_string());
    }

    let mut full = header.to_vec();
    full.resize(8 + payload_len, 0);
    reader
        .read_exact(&mut full[8..])
        .await
        .map_err(|e| format!("read payload: {e}"))?;
    decode_packet(&full).ok_or_else(|| "packet did not decode".to_string())
}

/// The stream opens with `Hello` -- the agent's version, so a mismatch is
/// reported before a snapshot is ever drawn -- and the snapshots follow.
#[tokio::test]
async fn local_agent_streams_binary_packets() {
    common::use_this_builds_agent();
    let mut child = spawn_local_agent(Mode::Monitor, SortBy::Cpu)
        .expect("spawn this build's multitop as its own agent");
    let stdout = child.stdout.take().expect("stdout piped");
    let mut reader = BufReader::new(stdout);

    match read_packet(&mut reader).await.expect("first packet") {
        Payload::Hello(hello) => assert_eq!(
            hello.agent_version,
            multitop_agent::consts::AGENT_VERSION,
            "this build's own binary is the agent, so the versions cannot differ"
        ),
        other => panic!("expected the Hello frame first, got {other:?}"),
    }
    match read_packet(&mut reader).await.expect("second packet") {
        Payload::Monitor(snap) => assert_ne!(snap.host, ""),
        other => panic!("expected a Monitor snapshot after Hello, got {other:?}"),
    }

    // The client hangs up by closing the agent's stdin, and the agent ends on
    // its own at its next tick. Ended so rather than SIGKILLed, it also writes
    // its coverage profile: killed, its monitor-mode tick counted only when
    // some other agent happened to exit in time (MON.COVMEASURED).
    drop(child.stdin.take());
    let status = tokio::time::timeout(std::time::Duration::from_secs(30), child.wait())
        .await
        .expect("the agent ends within a tick or two of its stdin closing")
        .expect("wait for the agent");
    assert!(
        status.success(),
        "the agent ended with {status} once its stdin closed"
    );
}

#[tokio::test]
async fn connect_local_server_succeeds_and_streams_snapshots() {
    use multitop::stream::{connect, next_packet};

    let server = common::local_server("localhost");

    let mut stream = connect(&server, Mode::Monitor, SortBy::Cpu, |_| {})
        .await
        .expect("connect to the local server -- NotFound here means multitop-agent is not built");

    let mut errbuf = Vec::new();
    let hello = next_packet(&mut stream, &mut errbuf)
        .await
        .expect("read packet")
        .expect("payload present");
    assert!(
        matches!(hello, Payload::Hello(_)),
        "the stream opens with Hello, got {hello:?}"
    );
    let payload = next_packet(&mut stream, &mut errbuf)
        .await
        .expect("read packet")
        .expect("payload present");

    if let Payload::Monitor(snap) = payload {
        multitop_testassert::assert_not_empty!(
            snap.host,
            "local snapshot host should not be empty"
        );
        let rendered = multitop_agent::render::render(
            &snap,
            80,
            24,
            multitop_agent::render::bar_len_for(80),
            &pal(),
        );
        assert!(
            rendered.iter().any(|l| l.contains("CPU")),
            "frame should contain CPU metric header"
        );
        assert!(
            rendered.iter().any(|l| l.contains("MEM")),
            "frame should contain MEM metric header"
        );
        assert!(
            rendered.iter().any(|l| l.contains("DSK")),
            "frame should contain DSK metric header"
        );
    } else {
        panic!("expected Monitor payload from local server");
    }
}

/// Every message a one-shot view task sent, once it has finished.
async fn drain(mut rx: tokio::sync::mpsc::Receiver<multitop::app::Msg>) -> Vec<multitop::app::Msg> {
    let mut got = Vec::new();
    let read = tokio::time::timeout(std::time::Duration::from_secs(60), async {
        while let Some(msg) = rx.recv().await {
            got.push(msg);
        }
    })
    .await;
    assert!(
        read.is_ok(),
        "the one-shot task never finished: {} messages",
        got.len()
    );
    got
}

/// The fetch view against this machine: the agent's Hello is consumed, not
/// delivered, and the fetch answer reaches the panel as a packet stamped with
/// the panel, generation and epoch it was asked for.
#[tokio::test]
async fn the_fetch_view_delivers_this_machines_answer() {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let task = multitop::tasks::spawn_fetch(
        2,
        7,
        3,
        common::local_server("localhost"),
        (80, 24),
        SortBy::Cpu,
        tx,
    );
    let got = drain(rx).await;
    task.await.expect("the fetch task ends cleanly");
    let packets: Vec<_> = got
        .iter()
        .filter_map(|m| match m {
            multitop::app::Msg::Packet {
                panel,
                gen,
                epoch,
                payload,
                ..
            } => Some((*panel, *gen, *epoch, payload)),
            _ => None,
        })
        .collect();
    assert!(
        packets
            .iter()
            .any(|(p, g, e, payload)| (*p, *g, *e) == (2, 7, 3)
                && matches!(payload, Payload::Fetch(_))),
        "no fetch answer among {} messages",
        got.len()
    );
    assert!(
        !packets
            .iter()
            .any(|(.., payload)| matches!(payload, Payload::Hello(_))),
        "the Hello is the handshake, not a packet for the panel"
    );
}

/// `--serve`'s collector against this machine: its snapshot lands in the
/// shared state under the configured host, with a history, and no error.
#[tokio::test]
async fn the_serve_collector_fills_the_shared_state_from_a_local_agent() {
    let live: multitop::server::SharedState = std::sync::Arc::default();
    multitop::server::spawn_collectors(vec![common::local_server("localhost")], &live, SortBy::Cpu);
    let landed = tokio::time::timeout(std::time::Duration::from_secs(60), async {
        loop {
            if live.read().await.snapshots.contains_key("localhost") {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(
        landed.is_ok(),
        "no snapshot: {:?}",
        live.read().await.errors
    );
    let w = live.read().await;
    assert!(w.histories.contains_key("localhost"));
    assert!(!w.errors.contains_key("localhost"), "{:?}", w.errors);
}
