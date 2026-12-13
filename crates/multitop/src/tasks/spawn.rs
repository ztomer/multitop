use crate::app::Msg;
use crate::config::Server;
use crate::fmt::error_line;
use crate::ssh;
use crate::stream::{connect, next_packet, PacketStream};
use multitop_agent::SortBy;
use tokio::sync::mpsc::Sender;
use tokio::task::JoinHandle;

/// One-shot: renders the Fetch view for a panel.
#[must_use]
pub fn spawn_fetch(
    idx: usize,
    gen: u64,
    epoch: u64,
    server: Server,
    dims: (u16, u16),
    sort: SortBy,
    tx: Sender<Msg>,
) -> JoinHandle<()> {
    let view = OneShot {
        idx,
        gen,
        epoch,
        dims,
    };
    tokio::spawn(view.run(server, ssh::Mode::Fetch, sort, tx))
}

/// One-shot: renders the Docker view for a panel.
#[must_use]
pub fn spawn_docker(
    idx: usize,
    gen: u64,
    epoch: u64,
    server: Server,
    dims: (u16, u16),
    sort: SortBy,
    tx: Sender<Msg>,
) -> JoinHandle<()> {
    let view = OneShot {
        idx,
        gen,
        epoch,
        dims,
    };
    tokio::spawn(view.run(server, ssh::Mode::Docker, sort, tx))
}

/// The panel a one-shot view answers to, and the size it was asked at.
#[derive(Clone, Copy)]
struct OneShot {
    idx: usize,
    gen: u64,
    epoch: u64,
    dims: (u16, u16),
}

impl OneShot {
    /// Connect in `mode`, deliver every packet after the Hello, and end with
    /// what the stream said on the way out. Fetch and Docker were two copies
    /// of this differing in one word and in Docker's `AuxBegin`.
    async fn run(self, server: Server, mode: ssh::Mode, sort: SortBy, tx: Sender<Msg>) {
        let Self { idx, gen, .. } = self;
        let status_tx = tx.clone();
        let notify = move |text: String| {
            let _ = status_tx.try_send(Msg::Status {
                panel: idx,
                gen,
                text,
            });
        };
        let mut stream = match connect(&server, mode, sort, notify).await {
            Ok(s) => s,
            Err(e) => {
                let _ = tx
                    .send(Msg::Status {
                        panel: idx,
                        gen,
                        text: error_line(e),
                    })
                    .await;
                return;
            }
        };
        let word = if mode == ssh::Mode::Docker {
            let _ = tx
                .send(Msg::AuxBegin {
                    panel: idx,
                    gen,
                    header: None,
                })
                .await;
            "docker"
        } else {
            "fetch"
        };
        self.forward(&mut stream, word, &tx).await;
    }

    /// Deliver every packet after the Hello, naming an agent too old for
    /// this client, then what the stream said on the way out.
    async fn forward(&self, stream: &mut PacketStream, word: &str, tx: &Sender<Msg>) {
        let Self {
            idx,
            gen,
            epoch,
            dims,
        } = *self;
        let mut errbuf = Vec::new();
        let local_version = env!("CARGO_PKG_VERSION");

        while let Ok(Some(payload)) = next_packet(stream, &mut errbuf).await {
            if let multitop_agent::proto::Payload::Hello(hello) = &payload {
                if hello.needs_replacement(local_version) {
                    let _ = tx
                        .send(Msg::AuxLine {
                            panel: idx,
                            gen,
                            line: error_line(format!(
                                "agent version mismatch: remote {} vs local {} \u{2014} {word} will be retried after replacement",
                                hello.agent_version, local_version
                            )),
                        })
                        .await;
                }
                continue;
            }
            if tx
                .send(Msg::Packet {
                    panel: idx,
                    gen,
                    epoch,
                    payload,
                    dims,
                })
                .await
                .is_err()
            {
                return;
            }
        }
        for line in errbuf {
            let _ = tx
                .send(Msg::AuxLine {
                    panel: idx,
                    gen,
                    line: error_line(line),
                })
                .await;
        }
    }
}

/// Poll `server`'s `mcp_host`, started by its `mcp` `command`, for the Ops
/// view: the ssh session opens here, everything after it is `ops_poll`.
#[must_use]
pub fn spawn_ops(
    panel: usize,
    gen: u64,
    server: Server,
    source: crate::ops::Source,
    dims: std::sync::Arc<tokio::sync::watch::Receiver<(u16, u16)>>,
    tx: Sender<Msg>,
    cache: crate::ops::cache::Cache,
) -> JoinHandle<()> {
    use super::ops_poll::{now_epoch, poll, Target, OPS_CHECK, OPS_POLL, OPS_TIMEOUT};
    let to = Target {
        panel,
        gen,
        tx,
        dims,
        key: crate::ops::cache::host_key(&server),
        cache,
    };
    // The tool list is kept between sessions, keyed to the server's
    // advertised version and to the tools it says it does not offer
    // (servers ROADMAP E61): a reopened session does not pull the whole
    // catalogue off the host again.
    let store = to.cache.catalogue_store(&to.key);
    let connect = move || {
        let (server, source) = (server.clone(), source.clone());
        let store = store.clone();
        async move {
            crate::mcp::spawn::open(&server, &source, OPS_TIMEOUT, &store)
                .await
                .map_err(|e| e.to_string())
        }
    };
    tokio::spawn(poll(to, connect, OPS_POLL, OPS_CHECK, now_epoch))
}

#[cfg(test)]
mod tests {
    use super::{OneShot, PacketStream};
    use crate::app::Msg;
    use multitop_agent::proto::{encode_packet, Hello, Payload};
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

    /// The stand-in agent: `cat`, whose stdout is the bytes fed to it and
    /// then the end. Killed and reaped however the test ends.
    struct Agent(PacketStream);

    impl Agent {
        async fn cat(bytes: &[u8]) -> Self {
            let mut child = multitop_spawn::tokio_command("cat")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .expect("cat");
            let mut stdin = child.stdin.take().expect("stdin");
            stdin.write_all(bytes).await.expect("feed");
            drop(stdin);
            Self(PacketStream {
                stdout: BufReader::new(child.stdout.take().expect("stdout")),
                stderr: BufReader::new(child.stderr.take().expect("stderr")).lines(),
                child: crate::ssh::ExecChild::closing_stdin(child),
                pending_header: None,
                preamble: None,
                told: None,
            })
        }
    }

    impl Drop for Agent {
        fn drop(&mut self) {
            let _ = self.0.child.start_kill();
            let _ = self.0.child.try_wait();
        }
    }

    /// An agent older than this client is named once, in the view's own word,
    /// and what it sends after its Hello is still delivered; this build's
    /// agent is not named at all.
    #[tokio::test]
    async fn an_older_agent_is_named_in_the_views_word_and_still_delivers() {
        for (version, word, named) in [
            ("0.0.1", "docker", true),
            (env!("CARGO_PKG_VERSION"), "fetch", false),
        ] {
            let mut bytes = encode_packet(&Payload::Hello(Hello::new(version.to_string())));
            bytes.extend(encode_packet(&Payload::Docker {
                host: "web-01".to_string(),
                rows: Vec::new(),
            }));
            let mut agent = Agent::cat(&bytes).await;
            let (tx, mut rx) = tokio::sync::mpsc::channel(16);
            let view = OneShot {
                idx: 0,
                gen: 3,
                epoch: 1,
                dims: (80, 24),
            };
            view.forward(&mut agent.0, word, &tx).await;
            drop(tx);
            let _ = agent.0.child.wait().await;
            let mut lines = Vec::new();
            let mut packets = 0;
            while let Some(msg) = rx.recv().await {
                match msg {
                    Msg::AuxLine { line, gen: 3, .. } => lines.push(line),
                    Msg::Packet { gen: 3, .. } => packets += 1,
                    _ => {}
                }
            }
            let mismatch: Vec<_> = lines.iter().filter(|l| l.contains("mismatch")).collect();
            assert_eq!(mismatch.len(), usize::from(named), "{version}: {lines:?}");
            if named {
                assert!(
                    mismatch[0].contains("remote 0.0.1") && mismatch[0].contains(word),
                    "{lines:?}"
                );
            }
            assert_eq!(packets, 1, "{version}: the packet after the Hello");
        }
    }

    /// A stream cut off inside a packet ends the view with a line saying
    /// so, rather than with a panel that silently stops.
    #[tokio::test]
    async fn a_stream_cut_inside_a_packet_says_so() {
        let mut bytes = encode_packet(&Payload::Hello(Hello::new(
            env!("CARGO_PKG_VERSION").to_string(),
        )));
        let whole = encode_packet(&Payload::Docker {
            host: "web-01".to_string(),
            rows: Vec::new(),
        });
        bytes.extend(&whole[..whole.len() - 2]);
        let mut agent = Agent::cat(&bytes).await;
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let view = OneShot {
            idx: 0,
            gen: 3,
            epoch: 1,
            dims: (80, 24),
        };
        view.forward(&mut agent.0, "fetch", &tx).await;
        drop(tx);
        let _ = agent.0.child.wait().await;
        let mut lines = Vec::new();
        while let Some(msg) = rx.recv().await {
            match msg {
                Msg::AuxLine { line, .. } => lines.push(line),
                Msg::Packet { .. } => panic!("half a packet was delivered"),
                _ => {}
            }
        }
        assert_eq!(lines.len(), 1, "one line names the cut: {lines:?}");
    }
}
