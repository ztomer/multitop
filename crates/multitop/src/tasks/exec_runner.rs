//! Shared exec pty reader and agent installer for process actions.

use std::future::Future;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::ChildStderr;
use tokio::sync::mpsc::Sender;

use multitop_agent::exec::{ExecFrame, MarkerKind, Stream};
use multitop_agent::proto::{decode_packet, Payload, HEADER_LEN, MAGIC};

use crate::app::Msg;
use crate::config::Server;
use crate::fmt::{error_line, status_line};
use crate::ssh;
use crate::tasks::painted::{painted_msg, Painted, Painter};

pub const STALL_AFTER: Duration = Duration::from_secs(30);

pub struct ExecAction<'a> {
    pub idx: usize,
    pub gen: u64,
    pub server: &'a Server,
    pub command: &'a str,
    pub pass: Option<&'a str>,
    /// The pane this run is drawn into, as `(cols, rows)`.
    ///
    /// Required rather than defaulted, because a default is how this was a
    /// constant: every one of these calls passed `cols: 80, rows: 24` into a
    /// field whose own comment says it exists "to stop `apt` deciding it has 80
    /// columns on a 200-column panel" -- so the field was there, it was filled
    /// in with the very number it exists to prevent, and a live 199-column pane
    /// answered `stty size` with `24 80`. `journalctl -f` and `tail -F` were
    /// formatting for a screen nobody was looking at.
    ///
    /// Making it a parameter is the fix; a helper that clamped a missing value
    /// would put the constant back one layer down.
    pub dims: (u16, u16),
    pub tx: &'a Sender<Msg>,
    pub header: &'a str,
    pub action_desc: &'a str,
}

/// Run the action for as long as it takes, and say how it ended.
pub async fn generic_exec(action: &ExecAction<'_>) -> String {
    match exec_within(action, Duration::MAX).await {
        Ok(note) | Err(note) => note,
    }
}

/// `run`, or why it was stopped: it is dropped at `deadline`, which ends the
/// agent it owns ([`ssh::ExecChild`]).
pub async fn within<T>(deadline: Duration, run: impl Future<Output = T>) -> Result<T, String> {
    tokio::time::timeout(deadline, run)
        .await
        .map_err(|_| format!("no end in {} s, stopped", deadline.as_secs()))
}

/// Run the action and say how it ended; `Err` when its command was still
/// going at `deadline` and was stopped. Installing the agent has no deadline:
/// a slow link must not start it over for ever.
///
/// # Errors
///
/// The command was stopped, and the text says after how long.
pub async fn exec_within(action: &ExecAction<'_>, deadline: Duration) -> Result<String, String> {
    let _ = action
        .tx
        .send(Msg::AuxBegin {
            panel: action.idx,
            gen: action.gen,
            header: Some(status_line(action.header.to_string())),
        })
        .await;
    let mut last_err = String::new();
    for attempt in 0..2 {
        match within(deadline, attempt_once(action)).await? {
            Ok(note) => return Ok(note),
            Err(need_agent) => {
                if let Some(arch) = need_agent {
                    if attempt == 0
                        && install_agent(action.idx, action.gen, action.server, &arch, action.tx)
                            .await
                            == Ok(())
                    {
                        continue;
                    }
                }
                last_err = format!(
                    "{} failed: no agent on {}",
                    action.action_desc, action.server.host
                );
                break;
            }
        }
    }
    if last_err.is_empty() {
        last_err = format!("{} failed on {}", action.action_desc, action.server.host);
    }
    Ok(last_err)
}

pub async fn install_agent(
    idx: usize,
    gen: u64,
    server: &Server,
    arch_str: &str,
    tx: &Sender<Msg>,
) -> Result<(), ()> {
    let Some(arch) = ssh::Arch::from_uname(arch_str) else {
        return Err(());
    };
    let _ = tx
        .send(Msg::AuxLine {
            panel: idx,
            gen,
            line: status_line(format!("\u{2192} installing the agent on {}", server.host)),
        })
        .await;
    let token = format!("{}-{gen}", std::process::id());
    match ssh::upload_agent(server, arch, &token).await {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = tx
                .send(Msg::AuxLine {
                    panel: idx,
                    gen,
                    line: error_line(format!("\u{26A0} {e}")),
                })
                .await;
            Err(())
        }
    }
}

pub async fn attempt_once(action: &ExecAction<'_>) -> Result<String, Option<String>> {
    let credential = action
        .pass
        .filter(|_| !crate::password_store::is_mock_enabled());
    let request = ExecFrame::Request {
        command: action.command.to_string(),
        password: credential.map(str::to_string),
        use_lock: false,
        cols: action.dims.0,
        rows: action.dims.1,
    };
    let mut child = match ssh::spawn_exec(action.server, &request).await {
        Ok(c) => c,
        Err(e) => {
            let _ = action
                .tx
                .send(Msg::AuxLine {
                    panel: action.idx,
                    gen: action.gen,
                    line: error_line(crate::stream::spawn_failure(action.server, &e)),
                })
                .await;
            return Ok(format!("failed: {e}"));
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (stalled, exit_code) = if let Some(stdout) = stdout {
        drain_stdout(stdout, action).await
    } else {
        (false, None)
    };

    let report_need_agent = if let Some(stderr) = stderr {
        read_need_agent(stderr).await
    } else {
        None
    };

    let _ = child.wait().await;
    if let Some(need) = report_need_agent {
        return Err(Some(need));
    }
    if stalled {
        return Ok(format!("{} stalled", action.action_desc));
    }
    match exit_code {
        Some(0) => Ok(format!("{} succeeded", action.action_desc)),
        Some(code) => Ok(format!("{} exited {code}", action.action_desc)),
        None => Ok(format!("{} finished", action.action_desc)),
    }
}

async fn drain_stdout(
    stdout: impl tokio::io::AsyncRead + Unpin,
    action: &ExecAction<'_>,
) -> (bool, Option<i32>) {
    let mut reader = BufReader::new(stdout);
    let mut header = [0u8; HEADER_LEN];
    let mut painter = Painter::new();
    let mut stalled = false;
    let mut exit_code = None;

    loop {
        let read = tokio::time::timeout(STALL_AFTER, reader.read_exact(&mut header)).await;
        let Ok(read) = read else {
            stalled = true;
            let _ = action
                .tx
                .send(Msg::AuxLine {
                    panel: action.idx,
                    gen: action.gen,
                    line: error_line(format!(
                        "no word from the agent for {}s \u{2014} the connection is gone",
                        STALL_AFTER.as_secs()
                    )),
                })
                .await;
            break;
        };
        if read.is_err() || &header[..4] != MAGIC {
            break;
        }
        let len = u16::from_le_bytes([header[HEADER_LEN - 2], header[HEADER_LEN - 1]]) as usize;
        let mut body = vec![0u8; len];
        if reader.read_exact(&mut body).await.is_err() {
            break;
        }
        let mut packet = header.to_vec();
        packet.append(&mut body);
        if let Some(Payload::Hello(hello)) = decode_packet(&packet) {
            let local = env!("CARGO_PKG_VERSION");
            if hello.needs_replacement(local) {
                let _ = action
                    .tx
                    .send(Msg::AuxLine {
                        panel: action.idx,
                        gen: action.gen,
                        line: error_line(format!(
                            "agent version mismatch: remote {} vs local {local}",
                            hello.agent_version
                        )),
                    })
                    .await;
            }
            continue;
        }
        let Some(Payload::Exec(frame)) = decode_packet(&packet) else {
            continue;
        };
        if let Some(code) = handle_exec_frame(frame, &mut painter, action).await {
            exit_code = Some(code);
            break;
        }
    }
    for painted in painter.finish() {
        let _ = action
            .tx
            .send(painted_msg(
                action.idx,
                action.gen,
                painted,
                std::convert::identity,
            ))
            .await;
    }
    (stalled, exit_code)
}

/// Paint one stream's bytes with the run's shared cursor and send what lands.
///
/// Stdout goes plain, stderr red; placement (append vs overwrite) is the
/// painter's call either way. Blank stderr paints are dropped, as before --
/// a colour wrapper around nothing is a row of nothing -- while blank stdout
/// lines still append: a blank line between two paragraphs is output.
async fn send_painted(
    action: &ExecAction<'_>,
    painter: &mut Painter,
    bytes: &[u8],
    style: impl Fn(String) -> String,
    drop_empty: bool,
) {
    for painted in painter.feed_bytes(bytes) {
        if let Painted::Line(paint) = &painted {
            if drop_empty
                && paint.text.trim().is_empty()
                && paint.back == 0
                && paint.erase_below == 0
            {
                continue;
            }
        }
        let _ = action
            .tx
            .send(painted_msg(action.idx, action.gen, painted, &style))
            .await;
    }
}

async fn handle_exec_frame(
    frame: ExecFrame,
    painter: &mut Painter,
    action: &ExecAction<'_>,
) -> Option<i32> {
    match frame {
        ExecFrame::Out {
            stream: Stream::Stdout,
            bytes,
            ..
        } => {
            send_painted(action, painter, &bytes, std::convert::identity, false).await;
            None
        }
        ExecFrame::Out {
            stream: Stream::Stderr,
            bytes,
            ..
        } => {
            // Through the same painter, not around it: `\r` progress on
            // stderr rewrites one line exactly like stdout does, and a
            // per-chunk `AuxLine` would append a copy per tick. One cursor
            // serves both streams -- the remote pty has only one -- so the
            // painter is shared, and only the styling differs.
            send_painted(action, painter, &bytes, error_line, true).await;
            None
        }
        ExecFrame::Marker(MarkerKind::SudoFailed) => {
            let _ = action
                .tx
                .send(Msg::AuxLine {
                    panel: action.idx,
                    gen: action.gen,
                    line: error_line("sudo: password rejected".to_string()),
                })
                .await;
            None
        }
        ExecFrame::Exit { code, .. } => Some(code),
        _ => None,
    }
}

/// Read the exec channel's stderr, which carries only what `ssh` and the
/// bootstrap have to say: `Permission denied`, `===NEEDAGENT=== <arch>`, and
/// `ssh`'s own multiplexing chatter.
///
/// The chatter used to be treated as a real line here, and the rule was "any
/// non-empty line means the agent is not missing" -- so the two lines OpenSSH
/// writes when something that is not a socket sits at the `ControlPath`
/// discarded a genuine `NEEDAGENT` and the panel reported a missing agent that
/// was not missing. One shared rule now (`crate::ssh::is_mux_noise`), the same
/// one the upgrade reader and the monitor stream ask.
async fn read_need_agent(stderr: ChildStderr) -> Option<String> {
    let mut lines = BufReader::new(stderr).lines();
    let mut report_need_agent = None;
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(arch) = ssh::parse_need_agent(&line) {
            report_need_agent = Some(arch.to_string());
            continue;
        }
        if !line.trim().is_empty() && !ssh::is_mux_noise(line.trim()) {
            report_need_agent = None;
        }
    }
    report_need_agent
}

#[cfg(test)]
#[path = "exec_runner_tests.rs"]
mod send_painted_tests;
