//! `multitop --serve` — headless HTTP companion reusing the `MTOP` pipeline.
//!
//! Reuses `b"MTOP"` decoder (`multitop_agent::proto::decode_packet`) as JSON,
//! no new wire. New auth surface: `Hello` already validates `proto_version`,
//! `Token` is `Authorization: Bearer <token>`, read from a `0600` file and
//! created there on first use (`crate::serve_token`); a non-loopback bind is TLS
//! only (`crate::serve_tls`). Same `ssh` + `agent` +
//! `history` as the TUI.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::SystemTime;

use axum::{
    extract::{Path as AxPath, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Json, Response},
    routing::get,
    Router,
};
use serde::Serialize;
use tokio::sync::RwLock;

use crate::config::Server;
use crate::health;
use crate::history::History;
use multitop_agent::proto::Payload;
use multitop_agent::render::Snapshot;

/// Shared live state, updated by the same per-host monitor tasks as the TUI.
///
/// Every key is a server's `host` exactly as the config has it, and nothing
/// else: the name an agent gives its machine is a figure of the snapshot, and
/// two machines can give the same one.
#[derive(Default, Clone)]
pub struct LiveState {
    /// The hosts whose agent's session stands now. A dead link that does not
    /// say so leaves with ssh's own keepalive, after 45 s.
    pub linked: HashSet<String>,
    pub snapshots: HashMap<String, Snapshot>,
    pub histories: HashMap<String, History>,
    pub errors: HashMap<String, String>,
}

pub type SharedState = Arc<RwLock<LiveState>>;

#[derive(Clone)]
pub struct AppState {
    pub live: SharedState,
    pub token: String,
    pub servers: Vec<Server>,
    pub config: crate::config::Config,
}

/// Authorize a request against the serve token.
///
/// The token is NOT an `Option`: this used to return `Ok(())` when it was `None`,
/// which made "no token configured" mean "no authentication" — a path the binary
/// never took, so it read as dead code while sitting there as an open door with a
/// test-shaped handle. `AppState::token` is a `String`, so a state without one
/// cannot be built and this cannot be reached unauthenticated. A request with no
/// `Authorization` header is refused. Called from one place, [`require_token`],
/// which exempts only [`PUBLIC_PATHS`].
fn check_auth(headers: &HeaderMap, token: &str) -> Result<(), StatusCode> {
    let Some(auth) = headers.get("authorization") else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    let Ok(val) = auth.to_str() else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    // Accept `Bearer <token>` or raw token for curl convenience.
    let got = val.strip_prefix("Bearer ").unwrap_or(val).trim();
    // Constant-time: `==` returns on the first differing byte, so a caller who can
    // time responses recovers the token one byte at a time.
    if crate::serve_token::matches(token, got) {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

/// The paths a request may reach WITHOUT the token, and the only ones. `/` is a
/// static page that names the API and carries no data.
///
/// This is an allowlist checked by a layer around the WHOLE router, fallback
/// included, rather than a `check_auth` call at the top of each handler (how it
/// was until A1). Per-handler auth fails open by omission: the next route added
/// without the call is served to anyone, and nothing goes red. Here a new route is
/// authenticated by being a route, and an unmatched path is refused before it can
/// answer 404 -- so an unauthenticated caller cannot map which routes exist either.
const PUBLIC_PATHS: [&str; 1] = ["/"];

/// The refusal, one body for every reason (no header, not UTF-8, wrong token). It
/// names nothing the caller sent: a 401 that echoed the presented header would put
/// the credential -- right or nearly right -- into whatever logs the response.
fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(serde_json::json!({"error":"unauthorized"})),
    )
        .into_response()
}

/// Default-deny: every request but [`PUBLIC_PATHS`] carries the token or is refused.
async fn require_token(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if PUBLIC_PATHS.contains(&req.uri().path()) || check_auth(req.headers(), &state.token).is_ok() {
        next.run(req).await
    } else {
        unauthorized()
    }
}

#[derive(Serialize)]
struct HostInfo {
    host: String,
    /// The machine's name from the config (`name = "gallery"`), when it has one.
    name: Option<String>,
    port: u16,
    user: String,
    has_snapshot: bool,
    /// 0-100, and ABSENT until the host has been read: a score for nothing
    /// measured would read as a perfect one.
    health: Option<u8>,
    /// Past a configured alert threshold, as `/api/health` counts it; `false`
    /// until the host has been read (`has_snapshot` says which).
    breaching: bool,
    /// Whether the link to its agent stands now. A host that was read and
    /// then lost keeps its last reading and is `false`. One whose first
    /// connection is still being made is `true` with no snapshot: nothing says
    /// it is down, and the phone would draw it as a fault.
    reachable: bool,
}

async fn index() -> Html<&'static str> {
    Html(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>multitop</title>
<style>body{font-family:monospace;background:#1a1b26;color:#c0caf5;padding:2rem}a{color:#7aa2f7}</style>
</head><body><h1>multitop --serve</h1>
<p>JSON: <a href="/api/hosts">/api/hosts</a> <a href="/api/health">/api/health</a> <a href="/api/overview">/api/overview</a></p>
<p>Per-host: <code>/api/snapshot/:host</code> <code>/api/history/:host</code></p>
<p>Every <code>/api</code> request needs <code>Authorization: Bearer &lt;token&gt;</code>.</p>
</body></html>"#,
    )
}

/// `/api/hosts` as read from one `live`.
fn hosts_of(state: &AppState, live: &LiveState) -> Vec<HostInfo> {
    state
        .servers
        .iter()
        .map(|s| {
            let snap = live.snapshots.get(&s.host);
            HostInfo {
                host: s.host.clone(),
                name: s.name.clone(),
                port: s.port,
                user: s.user.clone(),
                has_snapshot: snap.is_some(),
                health: snap.and_then(|sn| health::health(sn, &state.config)),
                breaching: snap.is_some_and(|sn| health::is_breaching(sn, &state.config)),
                reachable: live.linked.contains(&s.host)
                    || (snap.is_none() && !live.errors.contains_key(&s.host)),
            }
        })
        .collect()
}

/// `/api/health` as read from one `live`: the server's own count.
fn health_of(state: &AppState, live: &LiveState) -> serde_json::Value {
    let mut total = 0;
    let mut breaching = 0;
    let mut unread = 0;
    for s in &state.servers {
        total += 1;
        match live.snapshots.get(&s.host) {
            Some(sn) if health::is_breaching(sn, &state.config) => breaching += 1,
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
    })
}

async fn api_hosts(State(state): State<AppState>) -> impl IntoResponse {
    let hosts = hosts_of(&state, &*state.live.read().await);
    (StatusCode::OK, Json(serde_json::json!(hosts))).into_response()
}

async fn api_health(State(state): State<AppState>) -> impl IntoResponse {
    let health = health_of(&state, &*state.live.read().await);
    (StatusCode::OK, Json(health)).into_response()
}

/// `/api/health` and `/api/hosts` in one answer, both read under ONE lock of
/// `live` (MON.OVERVIEWONEREAD): two requests let a reading land between them,
/// and the phone showed a count that disagreed with its own rows.
async fn api_overview(State(state): State<AppState>) -> impl IntoResponse {
    let body = {
        let live = state.live.read().await;
        serde_json::json!({
            "health": health_of(&state, &live),
            "hosts": hosts_of(&state, &live),
        })
    };
    (StatusCode::OK, Json(body)).into_response()
}

/// The refusal of a name the config does not have. It never falls back to a
/// host whose name is like it: that answers with another machine's figures.
fn unknown_host(state: &AppState, host: &str) -> Option<Response> {
    if state.servers.iter().any(|s| s.host == host) {
        return None;
    }
    let body = Json(serde_json::json!({"error": "no such host"}));
    Some((StatusCode::NOT_FOUND, body).into_response())
}

async fn api_snapshot(
    State(state): State<AppState>,
    AxPath(host): AxPath<String>,
) -> impl IntoResponse {
    if let Some(refusal) = unknown_host(&state, &host) {
        return refusal;
    }
    let (resp, err_opt) = {
        let live = state.live.read().await;
        live.snapshots
            .get(&host)
            .map_or_else(
                || (None, live.errors.get(&host).cloned()),
                |snap| {
                    let v = serde_json::json!({
                        "host": snap.host,
                        "agent_version": snap.agent_version,
                        "cpu_pct": snap.cpu_pct,
                        "cpu_mhz": snap.cpu_mhz,
                        "cpu_temp": snap.cpu_temp,
                        "cores": snap.cores.iter().map(|(idx,cpu,temp)| serde_json::json!({"idx": idx, "cpu": cpu, "temp": temp})).collect::<Vec<_>>(),
                        "mem": {"total": snap.mem.total, "used": snap.mem.used, "pct": snap.mem.pct},
                        "disk": {"total": snap.disk.total, "used": snap.disk.used, "pct": snap.disk.pct},
                        "rx_rate": snap.rx_rate,
                        "tx_rate": snap.tx_rate,
                        "procs": snap.procs.iter().map(|p| serde_json::json!({"pid": p.pid, "name": p.name.as_str(), "cpu": p.cpu, "mem": p.mem})).collect::<Vec<_>>(),
                    });
                    (Some(v), None)
                },
            )
    };
    if let Some(v) = resp {
        return (StatusCode::OK, Json(v)).into_response();
    }
    if let Some(err) = err_opt {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"error": err})),
        )
            .into_response();
    }
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({"error": "no snapshot yet"})),
    )
        .into_response()
}

async fn api_history(
    State(state): State<AppState>,
    AxPath(host): AxPath<String>,
) -> impl IntoResponse {
    if let Some(refusal) = unknown_host(&state, &host) {
        return refusal;
    }
    let entry = state.live.read().await.histories.get(&host).cloned();
    if let Some(h) = entry {
        return (StatusCode::OK, Json(h.json(SystemTime::now()))).into_response();
    }
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({"error": "no history yet"})),
    )
        .into_response()
}

async fn api_mtop_raw(State(state): State<AppState>) -> impl IntoResponse {
    let snapshots: Vec<_> = {
        let live = state.live.read().await;
        live.snapshots.values().cloned().collect()
    };
    // Reuse MTOP decoder: re-encode latest snapshots as MTOP then decode as JSON is already done.
    // This endpoint just proves the raw path is reachable; it returns the JSON form of all payloads.
    let payloads: Vec<serde_json::Value> = snapshots
        .into_iter()
        .map(|snap| {
            let payload = Payload::Monitor(snap);
            let bytes = multitop_agent::proto::encode_packet(&payload);
            // Decode to prove b"MTOP" round-trip, then serialize
            if let Some(Payload::Monitor(decoded)) = multitop_agent::proto::decode_packet(&bytes) {
                serde_json::json!({"host": decoded.host, "cpu_pct": decoded.cpu_pct, "mem_pct": decoded.mem.pct})
            } else {
                serde_json::json!({"error": "decode failed"})
            }
        })
        .collect();
    (StatusCode::OK, Json(payloads)).into_response()
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/api/hosts", get(api_hosts))
        .route("/api/health", get(api_health))
        .route("/api/overview", get(api_overview))
        .route("/api/snapshot/{host}", get(api_snapshot))
        .route("/api/history/{host}", get(api_history))
        .route("/api/mtop", get(api_mtop_raw))
        // LAST, so it wraps every route above AND the fallback: an unmatched path
        // is authenticated before it is a 404.
        .layer(middleware::from_fn_with_state(state.clone(), require_token))
        .with_state(state)
}

/// One collector session's reading of the agent's packets: whether a Hello
/// came, whether the agent must be replaced, and whether a snapshot landed.
#[derive(Default)]
struct Collector {
    hello_seen: bool,
    mismatched: bool,
    delivered: bool,
}

impl Collector {
    /// Take one packet into `live`. Returns whether the session should stop
    /// reading: a second Hello, or an agent this build must replace.
    async fn take(&mut self, payload: Payload, live: &SharedState, host_key: &str) -> bool {
        let local_version = env!("CARGO_PKG_VERSION");
        if let Payload::Hello(hello) = &payload {
            if self.hello_seen {
                return true;
            }
            self.hello_seen = true;
            if !hello.is_valid() || hello.needs_replacement(local_version) {
                self.mismatched = true;
                return true;
            }
            live.write().await.linked.insert(host_key.to_string());
            return false;
        }
        let Payload::Monitor(snap) = payload else {
            return false;
        };
        // Old agents without Hello: the snapshot's version is the only signal.
        // With a Hello, the Hello already decided.
        if !self.hello_seen && !snap.agent_version.is_empty() && snap.agent_version != local_version
        {
            let dummy_hello = multitop_agent::proto::Hello {
                agent_version: snap.agent_version.clone(),
                proto_version: multitop_agent::proto::PROTO_VERSION,
                min_proto_version: multitop_agent::proto::PROTO_MIN_VERSION,
            };
            if dummy_hello.needs_replacement(local_version) {
                self.mismatched = true;
                return true;
            }
        }
        let mut w = live.write().await;
        w.histories
            .entry(host_key.to_string())
            .or_default()
            .record(&snap, SystemTime::now());
        w.snapshots.insert(host_key.to_string(), snap);
        w.linked.insert(host_key.to_string());
        w.errors.remove(host_key);
        self.delivered = true;
        false
    }

    /// Close the session: its link is gone, a session that delivered nothing
    /// leaves the error behind, and the reconnect wait is told how it went.
    async fn finish(
        self,
        errbuf: &[String],
        live: &SharedState,
        host_key: &str,
    ) -> crate::run::SessionOutcome {
        live.write().await.linked.remove(host_key);
        if self.mismatched {
            live.write().await.errors.insert(
                host_key.to_string(),
                "agent version mismatch \u{2014} rebuild with ./build.sh".into(),
            );
            crate::run::SessionOutcome::NoData
        } else if self.delivered {
            crate::run::SessionOutcome::Delivered
        } else {
            let detail = errbuf
                .last()
                .cloned()
                .unwrap_or_else(|| "Connection closed".into());
            live.write()
                .await
                .errors
                .insert(host_key.to_string(), detail);
            crate::run::SessionOutcome::NoData
        }
    }
}

/// Spawn one monitor task per server that updates `live` exactly like the TUI's
/// `spawn_monitor` but without any `ratatui` rendering. Reuses `ssh::spawn_agent`
/// + `stream::connect` + `Payload::Hello` validation + `History::record`.
pub fn spawn_collectors(servers: Vec<Server>, live: &SharedState, sort: multitop_agent::SortBy) {
    use crate::ssh::Mode;
    use crate::stream::{connect, next_packet};

    for server in servers {
        let live = live.clone();
        let host_key = server.host.clone();
        tokio::spawn(async move {
            let mut failures: usize = 0;
            loop {
                let notify = |_: String| {};
                let outcome = match connect(&server, Mode::Monitor, sort, notify).await {
                    Ok(mut stream) => {
                        let mut errbuf = Vec::new();
                        let mut session = Collector::default();
                        while let Ok(Some(payload)) = next_packet(&mut stream, &mut errbuf).await {
                            if session.take(payload, &live, &host_key).await {
                                break;
                            }
                        }
                        session.finish(&errbuf, &live, &host_key).await
                    }
                    Err(e) => {
                        let mut w = live.write().await;
                        w.errors.insert(host_key.clone(), e);
                        crate::run::SessionOutcome::NeverConnected
                    }
                };
                let wait = crate::run::reconnect_wait(outcome, &mut failures);
                tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
            }
        });
    }
}

/// Start the companion server: TLS under `tls` when it is given (every bind
/// other hosts can reach, [`crate::serve_tls::needs_tls`]), plain HTTP otherwise.
///
/// # Errors
/// Returns an error string if binding the TCP listener or serving requests fails.
pub async fn serve(
    addr: SocketAddr,
    state: AppState,
    tls: Option<Arc<rustls::ServerConfig>>,
) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("bind {addr}: {e}"))?;
    serve_on(listener, state, tls)
        .await
        .map_err(|e| format!("serve {addr}: {e}"))
}

/// [`serve`] over a listener already bound.
///
/// # Errors
/// When serving fails.
pub async fn serve_on(
    listener: tokio::net::TcpListener,
    state: AppState,
    tls: Option<Arc<rustls::ServerConfig>>,
) -> std::io::Result<()> {
    let app = router(state);
    match tls {
        Some(config) => axum::serve(crate::serve_tls::listener(listener, config)?, app).await,
        None => axum::serve(listener, app).await,
    }
}

#[cfg(test)]
#[path = "server_host_tests.rs"]
mod host_tests;
#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
