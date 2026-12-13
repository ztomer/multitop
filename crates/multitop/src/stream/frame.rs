//! Reading one framed packet from the agent's stdout while keeping what its
//! stderr says.

use super::prod::{framing_lost, interpret_packet, note};
use tokio::io::Lines;

/// How long to keep reading stderr after stdout has closed.
///
/// The child is already ending, so in practice this is over in microseconds.
/// It is bounded because a child that closes stdout and holds stderr open would
/// otherwise wedge the reader, and a close with no reason beats a frozen pane.
const STDERR_DRAIN_AFTER_EOF: std::time::Duration = std::time::Duration::from_millis(250);

/// Collect whatever stderr still has to say, now that stdout has closed.
///
/// The reason a session ended is on stderr, and stdout closing is what tells us
/// it ended. Racing the two in `select!` and returning on whichever arrived
/// first threw the reason away whenever EOF won -- which is a race, so it
/// depended on how loaded the machine was. `Permission denied (publickey)`,
/// `Host key verification failed` and `sudo: a password is required` all lost
/// it at least sometimes, and the operator was told only
/// `Connection to <host> closed` about a host whose problem was written down.
async fn drain_stderr<E>(stderr: &mut Lines<E>, errbuf: &mut Vec<String>)
where
    E: tokio::io::AsyncBufRead + Unpin,
{
    let _ = tokio::time::timeout(STDERR_DRAIN_AFTER_EOF, async {
        while let Ok(Some(line)) = stderr.next_line().await {
            if !line.trim().is_empty() {
                note(errbuf, line);
            }
        }
    })
    .await;
}

/// Read one framed packet from `stdout`, keeping what `stderr` says meanwhile.
///
/// Generic over the two pipes so a test can hand it in-memory ones and decide
/// exactly when each byte arrives; a `PacketStream` owns a live child, whose
/// timing no test controls.
pub(crate) async fn read_frame<R, E>(
    stdout: &mut R,
    stderr: &mut Lines<E>,
    pending: Option<[u8; 4]>,
    preamble: &mut Option<String>,
    errbuf: &mut Vec<String>,
) -> std::io::Result<Option<multitop_agent::proto::Payload>>
where
    R: tokio::io::AsyncRead + Unpin,
    E: tokio::io::AsyncBufRead + Unpin,
{
    use multitop_agent::proto;
    use tokio::io::AsyncReadExt;

    // The header's progress lives here, outside the `select!`. A `read_exact`
    // raced against stderr kept it inside its own future, and the stderr
    // branch winning dropped that future with whatever bytes it had already
    // taken: the rest of the stream was then read from the wrong offset
    // (MON.READPACKETCANCEL). `read` is cancel-safe -- a branch that loses
    // has read nothing -- so every byte it hands back is counted here.
    let mut header = [0u8; crate::consts::PACKET_HEADER_LEN];
    let mut filled = 0;
    if let Some(pending4) = pending {
        header[..4].copy_from_slice(&pending4);
        filled = 4;
    }
    while filled < header.len() {
        tokio::select! {
            res = stdout.read(&mut header[filled..]) => {
                match res? {
                    0 => {
                        drain_stderr(stderr, errbuf).await;
                        return Ok(None);
                    }
                    n => filled += n,
                }
            }
            Ok(Some(line)) = stderr.next_line() => {
                if !line.trim().is_empty() {
                    note(errbuf, line);
                }
            }
        }
    }

    if &header[..4] != proto::MAGIC {
        return Err(framing_lost(&header, preamble.take()));
    }
    let len = u16::from_le_bytes([header[6], header[7]]) as usize;
    let mut payload_bytes = vec![0u8; len];
    stdout.read_exact(&mut payload_bytes).await?;

    let mut full_packet = Vec::with_capacity(8 + len);
    full_packet.extend_from_slice(&header);
    full_packet.extend_from_slice(&payload_bytes);

    Ok(interpret_packet(&full_packet, header[5], len, errbuf))
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod frame_tests;
