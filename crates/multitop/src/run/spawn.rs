use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::sleep;

use crate::config::Server;
use crate::fmt::error_line;
use crate::ssh;
use crate::ssh::Mode;
use crate::stream;

use super::{reconnect_wait, SessionOutcome};
use multitop_agent::proto::Payload;
use multitop_agent::SortBy;

use crate::app::Msg;

/// One status line for a panel, stamped with the generation this task was
/// started for so a later panel list rejects it.
///
/// The line is a body, not a rendered frame: row 0 is the host banner's, which
/// `ui::draw` writes over whatever is there, so a one-row frame was eaten whole
/// and an unreachable host showed an empty box (MON.RESIZECHECK). Every line
/// this task sends goes through here, so the row is reserved in one place.
fn frame(idx: usize, epoch: u64, line: String) -> Msg {
    Msg::Frame {
        panel: idx,
        epoch,
        lines: vec![String::new(), line],
    }
}

/// Replace the agent on a host whose version did not match ours, and say what
/// happened -- either way.
///
/// A `Result` rather than an `Option` and a silent else, because there is
/// exactly one caller and it reports both arms through one send. Nothing here
/// can fail quietly: a mismatch that cannot be repaired repeats on every
/// reconnect for the rest of the session, so the reason it cannot be repaired
/// is the only thing that makes the loop legible.
async fn replace_agent(server: &Server) -> Result<String, String> {
    // A local panel does not run `ssh` at all -- it spawns the agent binary
    // directly -- so there is nothing to upload and nowhere to upload it. The
    // old code sent `ssh` at `localhost:0` and threw the failure away.
    if ssh::is_local(server) {
        return Err(
            "the local agent is a different version and cannot be replaced over SSH -- \
             a stale multitop-agent is ahead of this build on PATH, or beside it; \
             remove it or rebuild with ./build.sh"
                .to_string(),
        );
    }
    let Some(arch) = ssh::probe_remote_arch(server).await else {
        return Err(format!(
            "could not read the architecture of {} to replace its agent -- \
             the version mismatch will repeat on every reconnect until it is replaced by hand",
            server.host
        ));
    };
    let token = format!("{}", std::process::id());
    ssh::upload_agent(server, arch, &token).await?;
    Ok(format!("\u{2713} agent replaced on {}", server.host))
}

/// Ask the machine to open the vault with one touch, and report the outcome.
///
/// Its own function rather than a closure in the `u` arm, because a closure
/// inside a match arm is unreachable by anything but that arm: the failure path
/// -- which is the one every machine without a bound enclave key takes, and the
/// one that has to hand the user back to the master password -- could not be
/// tested at all.
///
/// `spawn_blocking`, for the same reason the password path uses it: the enclave
/// call holds the thread while the system prompt is on screen. On the executor
/// that would freeze every redraw, key and message until the user touched the
/// sensor -- including the `Esc` that gets them out of it.
#[must_use]
pub fn spawn_biometric_unlock(
    vault: Arc<multitop_vault::Vault>,
    epoch: u64,
    tx: tokio::sync::mpsc::Sender<Msg>,
) -> JoinHandle<()> {
    tokio::task::spawn_blocking(move || {
        let outcome = tokio::runtime::Handle::current().block_on(vault.unlock_biometric());
        let msg = match outcome {
            Ok((unlocked, _)) => Msg::VaultUnlocked {
                epoch,
                unlocked: Box::new(unlocked),
            },
            // Refused, cancelled, or no sensor: `VaultBiometricFailed` is what
            // puts the master password prompt up. Not distinguished, because
            // there is nothing different for the user to do about any of them.
            Err(multitop_vault::VaultError::BiometricFailed) => Msg::VaultBiometricFailed { epoch },
            // The vault file itself was refused -- tampered with, rolled back,
            // or not the vault this machine pinned (MON.VAULTBIOMETRICMSG). The
            // password prompt still comes up, carrying the reason, so it does
            // not read as a finger the sensor did not like.
            Err(e) => Msg::VaultUnlockFailed {
                epoch,
                error: e.to_string(),
            },
        };
        let _ = tx.blocking_send(msg);
    })
}

#[must_use]
pub fn spawn_monitor(
    idx: usize,
    gen: u64,
    epoch: u64,
    server: Server,
    dims_rx: Arc<watch::Receiver<(u16, u16)>>,
    sort: SortBy,
    tx: tokio::sync::mpsc::Sender<Msg>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut failures = 0usize;
        loop {
            let status_tx = tx.clone();
            let notify = move |text: String| {
                let _ = status_tx.try_send(frame(idx, epoch, text));
            };

            let outcome = match stream::connect(&server, Mode::Monitor, sort, notify).await {
                Ok(mut stream) => {
                    // Not `failures = 0` here. Connecting is not progress: the
                    // session has delivered nothing yet, and the failures this
                    // backoff exists for are exactly the ones that happen after
                    // the connection is accepted.
                    let mut delivered = false;
                    let mut errbuf = Vec::new();
                    let mut version_checked = false;
                    let mut hello_seen = false;
                    let mut mismatched = false;
                    // Its own receiver, so a resize between packets is news
                    // here (MON.GROWSIZELAG); `dims_rx` is only borrowed.
                    let mut resizes = (*dims_rx).clone();
                    loop {
                        if hello_seen || version_checked {
                            stream::await_output(&mut stream, &mut resizes, &mut errbuf).await;
                        }
                        let Ok(Some(payload)) = stream::next_packet(&mut stream, &mut errbuf).await
                        else {
                            break;
                        };
                        let verdict = handshake_verdict(
                            &payload,
                            &server.host,
                            &mut hello_seen,
                            &mut version_checked,
                        );
                        // The agent has spoken, so its stdin is its own: say
                        // the panel's size, and again whenever it changes.
                        let panel = *dims_rx.borrow();
                        stream.tell_size(panel).await;
                        match verdict {
                            Handshake::Proceed => {}
                            Handshake::Skip => continue,
                            Handshake::End { line, mismatch } => {
                                let _ = tx.send(frame(idx, epoch, line)).await;
                                mismatched = mismatch;
                                break;
                            }
                        }
                        let dims = *dims_rx.borrow();
                        delivered = true;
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

                    // Not when the break above was ours. The version-mismatch
                    // branch ends the session on purpose, and reporting that as
                    // `Connection to <host> closed` put a failure the host never
                    // had between "replacing..." and "agent replaced" -- the one
                    // line in the sequence that is not true.
                    if !mismatched {
                        let detail = errbuf
                            .last()
                            .cloned()
                            .unwrap_or_else(|| format!("Connection to {} closed", server.host));
                        let _ = tx.send(frame(idx, epoch, error_line(detail))).await;
                    }

                    if mismatched {
                        let line = replacement_line(&server).await;
                        let _ = tx.send(frame(idx, epoch, line)).await;
                    }
                    if delivered {
                        SessionOutcome::Delivered
                    } else {
                        SessionOutcome::NoData
                    }
                }
                Err(e) => {
                    let _ = tx.send(frame(idx, epoch, error_line(e))).await;
                    SessionOutcome::NeverConnected
                }
            };

            let wait = reconnect_wait(outcome, &mut failures);
            sleep(Duration::from_secs(wait)).await;
        }
    })
}

/// What a packet means for the session's handshake.
enum Handshake {
    /// An ordinary packet: deliver it.
    Proceed,
    /// The Hello, accepted: nothing to deliver.
    Skip,
    /// The session ends here with `line` on the panel; `mismatch` when it
    /// ended because the agent must be replaced (the caller then replaces it
    /// rather than reporting a closed connection).
    End { line: String, mismatch: bool },
}

/// The version handshake, foolproof: a Hello must be first and only once, must
/// be valid, and its agent must match this build; a Monitor packet that
/// arrives before any Hello (an old agent) is checked on its own version.
fn handshake_verdict(
    payload: &Payload,
    host: &str,
    hello_seen: &mut bool,
    version_checked: &mut bool,
) -> Handshake {
    let local_version = env!("CARGO_PKG_VERSION");
    match payload {
        Payload::Hello(hello) => {
            if *hello_seen {
                return Handshake::End {
                    line: error_line(format!(
                        "protocol violation: duplicate Hello from {} (proto {} min {})",
                        hello.agent_version, hello.proto_version, hello.min_proto_version
                    )),
                    mismatch: false,
                };
            }
            *hello_seen = true;
            if !hello.is_valid() {
                return Handshake::End {
                    line: error_line(format!(
                        "invalid Hello from {host}: {}",
                        hello.mismatch_reason(local_version)
                    )),
                    mismatch: true,
                };
            }
            if !*version_checked {
                *version_checked = true;
                if hello.needs_replacement(local_version) {
                    let reason = hello.mismatch_reason(local_version);
                    return Handshake::End {
                        line: format!("\u{2192} agent version mismatch: {reason}, replacing..."),
                        mismatch: true,
                    };
                }
            }
            Handshake::Skip
        }
        Payload::Monitor(snap) if !*version_checked => {
            *version_checked = true;
            if !snap.agent_version.is_empty() && snap.agent_version != local_version {
                return Handshake::End {
                    line: format!(
                        "\u{2192} agent version mismatch: remote {} vs local {}, replacing...",
                        snap.agent_version, local_version
                    ),
                    mismatch: true,
                };
            }
            Handshake::Proceed
        }
        _ => Handshake::Proceed,
    }
}

/// Replace the remote agent after a version mismatch, or say why not.
///
/// Circuit breaker: if the embedded agent is the same version as the remote,
/// re-uploading it will not fix the mismatch -- it will loop forever
/// uploading the same stale bytes. This is exactly what happened when 0.44.1
/// was built without rebuilding the musl agents, so the binary embedded
/// 0.44.0 while itself was 0.44.1. The remote arch is not known here, so both
/// embedded slots are checked against this build's version.
async fn replacement_line(server: &Server) -> String {
    let local = env!("CARGO_PKG_VERSION");
    let v_x86 = crate::ssh_opts::VERSION_X86_64;
    let v_arm = crate::ssh_opts::VERSION_AARCH64;
    let embedded_stale =
        (v_x86 != "missing" && v_x86 != local) || (v_arm != "missing" && v_arm != local);
    if embedded_stale {
        return error_line(format!(
            "embedded agent stale ({v_x86} vs local {local}) — rebuild with ./build.sh to update it; not re-uploading the same bytes"
        ));
    }
    match replace_agent(server).await {
        Ok(note) => note,
        Err(reason) => error_line(reason),
    }
}

#[cfg(test)]
mod replace_agent_tests {

    use super::replace_agent;
    use crate::config::Server;

    fn server(host: &str, port: u16) -> Server {
        Server {
            name: None,
            host: host.to_string(),
            port,
            user: "admin".to_string(),
            upgrade_cmd: None,
            custom_command: None,
            mcp: None,
            origin: crate::config::Origin::Servers,
        }
    }

    /// A local panel has no SSH session to replace an agent over, and saying
    /// nothing left the panel repeating "agent version mismatch ... replacing"
    /// once per backoff interval for the rest of the session with no hint that
    /// the replacement could never happen.
    ///
    /// This arm reaches no network, which is the whole reason it is the one
    /// under test: the other two need a host.
    #[tokio::test]
    async fn a_local_panel_says_why_it_cannot_replace_its_agent() {
        let reason = replace_agent(&server("localhost", 0))
            .await
            .expect_err("a local panel cannot be replaced over SSH");
        assert!(
            reason.contains("multitop-agent"),
            "the message must name the binary to remove: {reason}"
        );
        multitop_testassert::assert_not_empty!(
            reason,
            "and must exist at all -- silence is the defect"
        );
    }
}

#[cfg(test)]
mod handshake_tests {
    use super::{handshake_verdict, replacement_line, Handshake};
    use crate::config::Server;
    use multitop_agent::proto::{Hello, Payload};
    use multitop_agent::render::Snapshot;

    const HERE: &str = env!("CARGO_PKG_VERSION");

    fn hello(version: &str) -> Payload {
        Payload::Hello(Hello::new(version.to_string()))
    }

    fn monitor(version: &str) -> Payload {
        Payload::Monitor(Snapshot {
            agent_version: version.to_string(),
            ..Default::default()
        })
    }

    /// A verdict as (its name, End's mismatch flag, End's line), for comparing.
    fn read(h: &Handshake) -> (&'static str, Option<bool>, String) {
        match h {
            Handshake::Proceed => ("proceed", None, String::new()),
            Handshake::Skip => ("skip", None, String::new()),
            Handshake::End { line, mismatch } => ("end", Some(*mismatch), line.clone()),
        }
    }

    /// Run `payloads` through one session's handshake.
    fn session(payloads: &[Payload]) -> Vec<(&'static str, Option<bool>, String)> {
        let (mut hello_seen, mut checked) = (false, false);
        payloads
            .iter()
            .map(|p| read(&handshake_verdict(p, "web", &mut hello_seen, &mut checked)))
            .collect()
    }

    /// A current Hello is skipped, the packets after it delivered; a second
    /// Hello is a protocol violation, and not a reason to replace the agent.
    #[test]
    fn a_current_hello_passes_once_and_a_second_one_ends_the_session() {
        let v = session(&[hello(HERE), monitor("0.0.1"), hello(HERE)]);
        assert_eq!(v[0].0, "skip");
        assert_eq!(v[1].0, "proceed", "the Hello already decided the version");
        assert_eq!(v[2].0, "end");
        assert_eq!(v[2].1, Some(false));
        assert!(v[2].2.contains("duplicate Hello"), "{}", v[2].2);
    }

    /// An invalid Hello and an older agent's Hello both end the session with
    /// the agent to be replaced, each saying why.
    #[test]
    fn an_invalid_or_older_hello_ends_the_session_for_replacement() {
        let mut invalid = Hello::new(HERE.to_string());
        invalid.proto_version = 0;
        let v = session(&[Payload::Hello(invalid)]);
        assert_eq!((v[0].0, v[0].1), ("end", Some(true)));
        assert!(v[0].2.contains("invalid Hello from web"), "{}", v[0].2);
        let v = session(&[hello("0.0.1")]);
        assert_eq!((v[0].0, v[0].1), ("end", Some(true)));
        assert!(v[0].2.contains("agent version mismatch"), "{}", v[0].2);
    }

    /// With no Hello, the first snapshot's version decides: another version
    /// ends the session for replacement, this build's or none proceeds, and
    /// only the first is checked.
    #[test]
    fn without_a_hello_the_first_snapshot_decides() {
        let v = session(&[monitor("0.0.1")]);
        assert_eq!((v[0].0, v[0].1), ("end", Some(true)));
        assert!(v[0].2.contains("remote 0.0.1 vs local"), "{}", v[0].2);
        let v = session(&[monitor(HERE), monitor("0.0.1")]);
        assert_eq!((v[0].0, v[1].0), ("proceed", "proceed"));
        let v = session(&[monitor("")]);
        assert_eq!(v[0].0, "proceed");
    }

    /// A local panel's mismatch is never "replaced": the line says why it
    /// cannot be, whichever of the two reasons applies to this build.
    #[tokio::test]
    async fn a_local_mismatch_says_why_it_is_not_replaced() {
        let local = Server {
            host: "localhost".to_string(),
            port: 0,
            ..Server::blank(crate::config::Origin::Servers)
        };
        let line = replacement_line(&local).await;
        assert!(
            line.contains("embedded agent stale") || line.contains("cannot be replaced over SSH"),
            "{line}"
        );
    }
}

#[cfg(test)]
#[path = "spawn_tests.rs"]
mod frame_tests;
