//! Letting go of an agent lets it finish exiting (MON.AGENTPROFRAW).

use super::ExecChild;
use std::process::Stdio;
use tokio::io::AsyncReadExt;

/// The planted case: a child whose exit path is a write it cannot finish
/// until the owner reads, the shape of an agent writing its coverage profile
/// as it exits. On stdin's end it writes 256 KiB, more than a pipe holds, and
/// then its last line -- so whenever it is dropped, it is mid-write. Killed
/// on drop (`kill_on_drop`, what the agent's owners did), the last line never
/// comes; stopped by its stdin, it does.
#[tokio::test]
async fn a_dropped_agent_finishes_the_write_it_was_exiting_with() {
    let mut child = multitop_spawn::tokio_command("sh")
        .args([
            "-c",
            "cat >/dev/null; head -c 262144 /dev/zero; echo; echo finished",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("sh");
    let mut stdout = child.stdout.take().expect("stdout");
    drop(ExecChild::closing_stdin(child));

    let mut out = Vec::new();
    stdout.read_to_end(&mut out).await.expect("read");
    let tail = String::from_utf8_lossy(&out[out.len().saturating_sub(16)..]).to_string();
    assert!(
        tail.ends_with("finished\n"),
        "the exit path was cut off after {} bytes: {tail:?}",
        out.len()
    );
}
