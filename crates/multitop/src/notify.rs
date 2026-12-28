//! Alert and upgrade notification dispatch (Phase 4 — Notify).
//!
//! Dispatches notifications to webhooks (e.g. Slack/Discord webhooks)
//! and local desktop notifications (macOS Notification Center / Linux notify-send)
//! without introducing heavy HTTP client dependencies or blocking the TUI event loop.

use crate::config::{AlertTarget, Server};

/// Format human-readable title and body for an upgrade completion.
#[must_use]
pub fn format_upgrade_notification(
    server: &Server,
    success: bool,
    duration_secs: Option<u64>,
) -> (String, String) {
    let outcome = if success { "succeeded" } else { "failed" };
    let title = format!("multitop: upgrade {outcome} on {}", server.host);
    let dur_str = duration_secs.map_or_else(String::new, |d| {
        format!(" in {}", crate::upgrade_view::fmt_duration(d))
    });
    let body = format!("Host {} upgrade {outcome}{dur_str}.", server.host);
    (title, body)
}

/// Format human-readable title and body for a resource metric breach.
#[must_use]
pub fn format_breach_notification(
    server: &Server,
    metric: &str,
    value: u8,
    threshold: u8,
) -> (String, String) {
    let title = format!("multitop: alert on {}", server.host);
    let body = format!(
        "Host {} {} breached threshold: {}% > {}%",
        server.host, metric, value, threshold
    );
    (title, body)
}

/// Asynchronously dispatch upgrade notifications to all configured targets,
/// fire and forget: the TUI never waits on a notification.
pub fn dispatch_upgrade_notification(
    server: &Server,
    success: bool,
    duration_secs: Option<u64>,
    targets: &[AlertTarget],
) {
    drop(spawn_upgrade_notification(
        server,
        success,
        duration_secs,
        targets,
    ));
}

/// [`dispatch_upgrade_notification`], keeping the spawned task.
///
/// Returns the spawned task, or `None` when there is no target or no tokio
/// runtime to run it on. The task runs whether or not the handle is kept: a
/// test awaits it so the dispatch has
/// finished before the test's runtime shuts down (MON.COVMEASURED: left to the
/// scheduler, whether it finished in time decided the line count).
#[must_use = "the task runs detached either way; keep the handle only to await it"]
pub fn spawn_upgrade_notification(
    server: &Server,
    success: bool,
    duration_secs: Option<u64>,
    targets: &[AlertTarget],
) -> Option<tokio::task::JoinHandle<()>> {
    if targets.is_empty() {
        return None;
    }
    let (title, body) = format_upgrade_notification(server, success, duration_secs);
    let targets = targets.to_vec();
    let runtime = tokio::runtime::Handle::try_current().ok()?;
    Some(runtime.spawn(async move {
        dispatch_all(&title, &body, &targets).await;
    }))
}

/// A percentage as the whole `u8` a threshold is compared against.
///
/// Rounded, and clamped to 0..=100: a metric cannot exceed the scale it is
/// on, and a negative or NaN reading is no breach.
#[must_use]
pub fn pct_u8(pct: f64) -> u8 {
    let whole = multitop_agent::conv::whole_i64(pct.round()).clamp(0, 100);
    u8::try_from(whole).unwrap_or(100)
}

/// The figure and the alert line it reaches, when there is an alert for it:
/// never for a figure that was not measured, whatever the line.
#[must_use]
pub fn reached(line: Option<u8>, pct: Option<f64>) -> Option<(u8, u8)> {
    let (line, value) = (line?, pct?);
    crate::health::at_least(pct, f64::from(line)).then(|| (pct_u8(value), line))
}

/// Asynchronously dispatch metric breach notifications to all configured
/// targets, fire and forget: the TUI never waits on a notification.
pub fn dispatch_breach_notification(
    server: &Server,
    metric: &str,
    value: u8,
    threshold: u8,
    targets: &[AlertTarget],
) {
    drop(spawn_breach_notification(
        server, metric, value, threshold, targets,
    ));
}

/// [`dispatch_breach_notification`], keeping the spawned task.
///
/// Returns the spawned task, or `None` when there is no target or no tokio
/// runtime to run it on. The task runs whether or not the handle is kept: a
/// test awaits it so the dispatch has
/// finished before the test's runtime shuts down (MON.COVMEASURED: left to the
/// scheduler, whether it finished in time decided the line count).
#[must_use = "the task runs detached either way; keep the handle only to await it"]
pub fn spawn_breach_notification(
    server: &Server,
    metric: &str,
    value: u8,
    threshold: u8,
    targets: &[AlertTarget],
) -> Option<tokio::task::JoinHandle<()>> {
    if targets.is_empty() {
        return None;
    }
    let (title, body) = format_breach_notification(server, metric, value, threshold);
    let targets = targets.to_vec();
    let runtime = tokio::runtime::Handle::try_current().ok()?;
    Some(runtime.spawn(async move {
        dispatch_all(&title, &body, &targets).await;
    }))
}

async fn dispatch_all(title: &str, body: &str, targets: &[AlertTarget]) {
    for target in targets {
        if let Some(url) = target.webhook.as_deref() {
            let _ = post_webhook(url, title, body).await;
        }
        if target.desktop {
            let _ = send_desktop_notification(title, body).await;
        }
    }
}

async fn post_webhook(url: &str, title: &str, body: &str) -> std::io::Result<()> {
    // Uses curl for universal zero-dependency, non-blocking webhook delivery
    // (native on macOS and all Linux distributions).
    let mut cmd = multitop_spawn::tokio_command("curl");
    cmd.arg("-s")
        .arg("-X")
        .arg("POST")
        .arg("-H")
        .arg(format!("Title: {title}"))
        .arg("-d")
        .arg(body)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    let _ = cmd.status().await;
    Ok(())
}

async fn send_desktop_notification(title: &str, body: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            body.replace('"', "\\\""),
            title.replace('"', "\\\"")
        );
        let mut cmd = multitop_spawn::tokio_command("osascript");
        cmd.arg("-e").arg(script);
        let _ = cmd.status().await;
    }

    #[cfg(not(target_os = "macos"))]
    {
        let mut cmd = multitop_spawn::tokio_command("notify-send");
        cmd.arg(title).arg(body);
        let _ = cmd.status().await;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_upgrade_success() {
        let server = Server {
            host: "db-prod".into(),
            ..crate::config::Server::blank(crate::config::Origin::Servers)
        };
        let (title, body) = format_upgrade_notification(&server, true, Some(75));
        assert_eq!(title, "multitop: upgrade succeeded on db-prod");
        assert_eq!(body, "Host db-prod upgrade succeeded in 1m 15s.");
    }

    #[test]
    fn format_upgrade_failure() {
        let server = Server {
            host: "web-01".into(),
            ..crate::config::Server::blank(crate::config::Origin::Servers)
        };
        let (title, body) = format_upgrade_notification(&server, false, None);
        assert_eq!(title, "multitop: upgrade failed on web-01");
        assert_eq!(body, "Host web-01 upgrade failed.");
    }

    #[test]
    fn a_figure_not_measured_reaches_no_alert_line() {
        assert_eq!(reached(Some(80), Some(92.4)), Some((92, 80)));
        assert_eq!(reached(Some(80), Some(80.0)), Some((80, 80)));
        assert_eq!(reached(Some(80), Some(79.0)), None);
        // Judged as the rest of the app judges it, not by the rounded figure.
        assert_eq!(reached(Some(80), Some(79.6)), None);
        assert_eq!(reached(None, Some(100.0)), None);
        // A line at 0 is reached by every reading, and this is none.
        assert_eq!(reached(Some(0), None), None);
    }

    #[test]
    fn format_breach() {
        let server = Server {
            host: "worker-02".into(),
            ..crate::config::Server::blank(crate::config::Origin::Servers)
        };
        let (title, body) = format_breach_notification(&server, "CPU", 92, 80);
        assert_eq!(title, "multitop: alert on worker-02");
        assert_eq!(body, "Host worker-02 CPU breached threshold: 92% > 80%");
    }

    #[tokio::test]
    async fn dispatch_empty_targets_noop() {
        let server = Server {
            host: "dummy".into(),
            ..crate::config::Server::blank(crate::config::Origin::Servers)
        };
        dispatch_upgrade_notification(&server, true, None, &[]);
        dispatch_breach_notification(&server, "MEM", 95, 85, &[]);
        assert!(spawn_upgrade_notification(&server, true, None, &[]).is_none());
        assert!(spawn_breach_notification(&server, "MEM", 95, 85, &[]).is_none());
    }

    #[tokio::test]
    async fn dispatch_with_targets() {
        let server = Server {
            host: "srv-alert".into(),
            ..crate::config::Server::blank(crate::config::Origin::Servers)
        };
        let targets = vec![
            AlertTarget {
                webhook: Some("http://127.0.0.1:9/nowhere".into()),
                desktop: false,
            },
            AlertTarget {
                webhook: None,
                desktop: true,
            },
        ];
        // Awaited, so the dispatch has run to its end before the runtime stops.
        let upgrade = spawn_upgrade_notification(&server, false, Some(10), &targets);
        let breach = spawn_breach_notification(&server, "DISK", 99, 90, &targets);
        for task in [upgrade, breach] {
            task.expect("a target and a runtime: the dispatch is spawned")
                .await
                .expect("the dispatch task ran to its end");
        }
    }
}
