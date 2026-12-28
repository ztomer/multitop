//! What `--serve` says of its hosts: a row for each, and their count.

use super::{AppState, LiveState};
use crate::health;
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct HostInfo {
    host: String,
    /// The machine's name from the config (`name = "gallery"`), when it has one.
    name: Option<String>,
    port: u16,
    user: String,
    has_snapshot: bool,
    /// 0-100, and ABSENT until the host has been read: a score for nothing
    /// measured would read as a perfect one.
    health: Option<u8>,
    /// Whether anything is in `over`, as `/api/health` counts it.
    breaching: bool,
    /// What is past its alert threshold now, the worst first. Empty while the
    /// link is down: the last reading says nothing of now, `reachable` does.
    over: Vec<health::Over>,
    /// Whether the link to its agent stands now. A host that was read and
    /// then lost keeps its last reading and is `false`. One whose first
    /// connection is still being made is `true` with no snapshot: nothing says
    /// it is down, and the phone would draw it as a fault.
    reachable: bool,
}

/// Whether nothing says a host's link is down: it stands, or its first
/// connection is still being made.
fn reachable(live: &LiveState, host: &str) -> bool {
    let waiting = !live.snapshots.contains_key(host) && !live.errors.contains_key(host);
    live.linked.contains(host) || waiting
}

/// What is over on a host now: of a reading whose link still stands only.
fn over_now(state: &AppState, live: &LiveState, host: &str) -> Vec<health::Over> {
    live.snapshots
        .get(host)
        .filter(|_| reachable(live, host))
        .map_or_else(Vec::new, |sn| health::over(sn, &state.config))
}

/// `/api/hosts` as read from one `live`.
pub(super) fn hosts_of(state: &AppState, live: &LiveState) -> Vec<HostInfo> {
    state
        .servers
        .iter()
        .map(|s| {
            let snap = live.snapshots.get(&s.host);
            let over = over_now(state, live, &s.host);
            HostInfo {
                host: s.host.clone(),
                name: s.name.clone(),
                port: s.port,
                user: s.user.clone(),
                has_snapshot: snap.is_some(),
                health: snap.and_then(|sn| health::health(sn, &state.config)),
                breaching: !over.is_empty(),
                over,
                reachable: reachable(live, &s.host),
            }
        })
        .collect()
}

/// `/api/health` as read from one `live`: the server's own count. `unread` is
/// every host with no reading of now, `unreachable` those of them whose link is
/// down.
pub(super) fn health_of(state: &AppState, live: &LiveState) -> serde_json::Value {
    let mut total = 0;
    let mut breaching = 0;
    let mut unread = 0;
    let mut unreachable = 0;
    for s in &state.servers {
        total += 1;
        if !reachable(live, &s.host) {
            unread += 1;
            unreachable += 1;
            continue;
        }
        match live.snapshots.get(&s.host) {
            Some(_) if !over_now(state, live, &s.host).is_empty() => breaching += 1,
            Some(sn) if health::health(sn, &state.config).is_some() => {}
            // Not read yet, or read with no figure in it: neither healthy nor
            // breaching, and said so.
            _ => unread += 1,
        }
    }
    serde_json::json!({
        "total": total,
        "breaching": breaching,
        "healthy": total - breaching - unread,
        "unread": unread,
        "unreachable": unreachable,
    })
}
