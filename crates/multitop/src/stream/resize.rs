//! Saying a resized panel to an agent that is between two packets.

use super::prod::{note, PacketStream};
use tokio::sync::watch;

/// Wait until the agent has written something, telling it every new panel
/// size meanwhile.
///
/// The size used to be said only when a packet arrived, so a panel grown
/// between two packets was sampled for its old size until the agent's next
/// frame and drawn short of rows for 2.5-3.5 s (MON.GROWSIZELAG). Waiting on
/// `fill_buf` rather than on the packet reader keeps the reader whole: a
/// buffered read is safe to abandon when the size changes, a half-read
/// packet is not. Stderr is read meanwhile, as the packet reader reads it,
/// so a chatty agent cannot fill its pipe and stall. Only for an agent that
/// has spoken -- before its Hello the stdin is the bootstrap `sh`'s.
pub async fn await_output(
    stream: &mut PacketStream,
    dims: &mut watch::Receiver<(u16, u16)>,
    errbuf: &mut Vec<String>,
) {
    use tokio::io::AsyncBufReadExt;
    loop {
        let resized = tokio::select! {
            biased;
            changed = dims.changed() => changed.is_ok(),
            Ok(Some(line)) = stream.stderr.next_line() => {
                if !line.trim().is_empty() {
                    note(errbuf, line);
                }
                continue;
            }
            _ = stream.stdout.fill_buf() => return,
        };
        if !resized {
            // The panel is gone; its packets still end the session.
            let _ = stream.stdout.fill_buf().await;
            return;
        }
        let size = *dims.borrow_and_update();
        stream.tell_size(size).await;
    }
}
