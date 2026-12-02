use tokio::sync::mpsc;

use super::{apply_frame, read_child, read_frames, STALL_AFTER};
use crate::app::Msg;
use crate::tasks::painted::Painter;
use crate::tasks::verdict::Report;
use multitop_agent::exec::{ExecFrame, Stream};
use multitop_agent::proto::{encode_packet, Hello, Payload, HEADER_LEN};

/// A blank stderr line and ssh's own teardown chatter are dropped, whatever
/// read the remote's bytes arrived in (MON.COVMEASURED: the skip ran only when
/// a live upgrade's output happened to split there, so its line came and went
/// between coverage runs). The real line still reaches the panel.
#[tokio::test]
async fn a_blank_or_mux_noise_stderr_line_never_reaches_the_panel() {
    let (tx, mut rx) = mpsc::channel(16);
    let mut painter = Painter::new();
    let mut report = Report::default();
    let frame = ExecFrame::Out {
        stream: Stream::Stderr,
        seq: 0,
        bytes: b"\nreal problem\n\nShared connection to web-01 closed.\n".to_vec(),
    };
    let ended = apply_frame(0, 1, &frame, &mut painter, &tx, &mut report).await;
    assert!(!ended, "an output frame never ends the run");
    drop(tx);
    let mut lines = Vec::new();
    while let Some(msg) = rx.recv().await {
        match msg {
            Msg::AuxLine { line, .. } | Msg::AuxRepaint { line, .. } => lines.push(line),
            other => panic!("only lines were fed, got {other:?}"),
        }
    }
    assert_eq!(lines.len(), 1, "one real line, nothing else: {lines:?}");
    assert!(lines[0].contains("real problem"), "{lines:?}");
}

/// Every line `read_frames` sent, in order, once the channel is closed.
async fn drain_lines(mut rx: mpsc::Receiver<Msg>) -> Vec<String> {
    let mut lines = Vec::new();
    while let Some(msg) = rx.recv().await {
        if let Msg::AuxLine { line, .. } | Msg::AuxRepaint { line, .. } = msg {
            lines.push(line);
        }
    }
    lines
}

fn exec_packet(frame: ExecFrame) -> Vec<u8> {
    encode_packet(&Payload::Exec(frame))
}

/// Read `bytes` as the agent's stdout to the end.
async fn read_all(bytes: Vec<u8>) -> (Report, Vec<String>) {
    let (tx, rx) = mpsc::channel(64);
    let mut report = Report::default();
    read_frames(0, 1, std::io::Cursor::new(bytes), &tx, &mut report).await;
    drop(tx);
    (report, drain_lines(rx).await)
}

/// A login banner printed ahead of the framing is not framing: the read stops
/// and keeps what it saw, so the failure can name it.
#[tokio::test]
async fn a_banner_before_the_framing_stops_the_read_and_is_kept() {
    let (report, lines) = read_all(b"Welcome to web-01\n".to_vec()).await;
    assert_eq!(report.preamble.as_deref(), Some("Welcome"));
    assert_eq!(report.exit, None);
    assert!(lines.is_empty(), "{lines:?}");
}

/// A header whose body never arrives ends the read without an exit, and what
/// was painted before it still reaches the panel.
#[tokio::test]
async fn a_body_cut_short_ends_the_read_after_painting_what_came() {
    let mut bytes = exec_packet(ExecFrame::Out {
        stream: Stream::Stdout,
        seq: 0,
        bytes: b"half a line".to_vec(),
    });
    let mut cut = exec_packet(ExecFrame::Exit {
        code: 0,
        signalled: false,
    });
    cut.truncate(HEADER_LEN + 1);
    bytes.extend(cut);
    let (report, lines) = read_all(bytes).await;
    assert_eq!(report.exit, None, "the Exit frame never fully arrived");
    assert_eq!(
        lines.last().map(String::as_str),
        Some("half a line"),
        "the partial line is painted: {lines:?}"
    );
}

/// An older agent's Hello is recorded as the reason; frames after it are still
/// read, a non-exec payload is skipped, and the Exit frame ends the run.
#[tokio::test]
async fn an_older_agent_is_named_and_its_frames_still_read() {
    let mut old = Hello::new("0.0.1".to_string());
    old.agent_version = "0.0.1".to_string();
    let mut bytes = encode_packet(&Payload::Hello(old));
    bytes.extend(encode_packet(&Payload::Hello(Hello::new(
        env!("CARGO_PKG_VERSION").to_string(),
    ))));
    bytes.extend(encode_packet(&Payload::Docker {
        host: "web-01".to_string(),
        rows: Vec::new(),
    }));
    bytes.extend(exec_packet(ExecFrame::Out {
        stream: Stream::Stdout,
        seq: 0,
        bytes: b"done\n".to_vec(),
    }));
    bytes.extend(exec_packet(ExecFrame::Exit {
        code: 3,
        signalled: false,
    }));
    let (report, lines) = read_all(bytes).await;
    let preamble = report.preamble.unwrap_or_default();
    assert!(
        preamble.starts_with("agent version mismatch: remote 0.0.1"),
        "{preamble}"
    );
    assert_eq!(report.exit, Some((3, false)));
    assert_eq!(lines, vec!["done".to_string()]);
}

/// A stream that goes quiet for longer than [`STALL_AFTER`] is a dead
/// connection: the report says so and the panel is told why.
#[tokio::test(start_paused = true)]
async fn a_silent_agent_is_called_stalled_after_the_window() {
    let (tx, rx) = mpsc::channel(8);
    let mut report = Report::default();
    // The writer half stays alive, so the read neither ends nor errors.
    let (_writer, reader) = tokio::io::duplex(64);
    read_frames(0, 1, reader, &tx, &mut report).await;
    drop(tx);
    assert!(report.stalled);
    let lines = drain_lines(rx).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains(&format!(
            "no word from the agent for {}s",
            STALL_AFTER.as_secs()
        )),
        "{lines:?}"
    );
}

/// Read a run whose stdout and stderr carried `out` and `err`.
async fn read_pipes(out: Vec<u8>, err: &str) -> (Report, Vec<String>) {
    let (tx, rx) = mpsc::channel(64);
    let report = read_child(
        0,
        1,
        Some(std::io::Cursor::new(out)),
        Some(std::io::Cursor::new(err.as_bytes().to_vec())),
        &tx,
    )
    .await;
    drop(tx);
    (report, drain_lines(rx).await)
}

/// A host with no agent says so on stderr: the architecture is kept for the
/// install, and the missing Exit is not reported as a failure.
#[tokio::test]
async fn a_host_asking_for_an_agent_is_read_off_stderr() {
    let err = format!(
        "\nShared connection to web-01 closed.\n{} aarch64\n",
        crate::ssh::NEED_AGENT
    );
    let (report, lines) = read_pipes(Vec::new(), &err).await;
    assert_eq!(report.need_agent.as_deref(), Some("aarch64"));
    assert!(lines.is_empty(), "expected no lines: {lines:?}");
}

/// A stream that ended with no Exit is named by the last thing stderr said;
/// one that ended with an Exit is not reported at all.
#[tokio::test]
async fn a_run_that_died_is_named_by_its_last_stderr_line() {
    let (report, lines) = read_pipes(Vec::new(), "Permission denied (publickey).\n").await;
    assert_eq!(
        report.preamble.as_deref(),
        Some("Permission denied (publickey).")
    );
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("Permission denied"), "{lines:?}");

    let exit = exec_packet(ExecFrame::Exit {
        code: 0,
        signalled: false,
    });
    let (report, lines) = read_pipes(exit, "some chatter\n").await;
    assert_eq!(report.exit, Some((0, false)));
    assert!(
        lines.is_empty(),
        "a clean exit says nothing more: {lines:?}"
    );
}
