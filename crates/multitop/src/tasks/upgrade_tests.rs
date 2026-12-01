use tokio::sync::mpsc;

use super::apply_frame;
use crate::app::Msg;
use crate::tasks::painted::Painter;
use crate::tasks::verdict::Report;
use multitop_agent::exec::{ExecFrame, Stream};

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
