//! Docker view.
//!
//! Container stats come from the daemon socket rather than `docker stats
//! --no-stream`. The CLI form is slow by construction: it asks the daemon for
//! a *streaming* stats feed and waits for the second sample, which costs a
//! full second per invocation regardless of how fast the host is. Two
//! `one-shot` reads with a window we choose gets the same numbers in a
//! fraction of the time, and samples every container concurrently.
//!
//! The `docker` CLI remains as a fallback for hosts where the socket is not
//! readable by the login user.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::Value;

use crate::conv::unsigned;
use crate::fmt::{fmt_size, NOT_MEASURED, SIZE_MAX, SIZE_PAIR_W};

/// Window between the two CPU samples. Long enough for the counters to move,
/// short enough that pressing `d` feels instant.
const SAMPLE_WINDOW: Duration = Duration::from_millis(250);
const MAX_WORKERS: usize = 8;
/// Pinned so a newer daemon cannot change the response shape underneath us.
const API: &str = "/v1.41";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub status: String,
    pub image: String,
}

/// What was measured of one container; `None` is a figure that was not taken.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub cpu_pct: Option<f64>,
    pub mem_used: Option<u64>,
    /// `None` also for a container that has no limit.
    pub mem_limit: Option<u64>,
}

impl Stats {
    /// `used/limit`, the use alone without a limit, `--` without a use.
    #[must_use]
    pub fn mem_string(&self) -> String {
        match (self.mem_used, self.mem_limit) {
            (Some(used), Some(limit)) => format!("{}/{}", fmt_size(used), fmt_size(limit)),
            (Some(used), None) => fmt_size(used),
            (None, _) => NOT_MEASURED.to_string(),
        }
    }
}

pub use crate::docker_transport::*;

// ------------------------------------------------------------------ parsing

/// Extract the container list from `GET /containers/json`, or `None` when the
/// answer is not a list: that is a list not read, not a host with no containers.
#[must_use]
pub fn parse_container_list(json: &str) -> Option<Vec<Container>> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return None;
    };
    let containers = items
        .iter()
        .map(|c| Container {
            id: c["Id"].as_str().unwrap_or("").to_string(),
            // Names are API paths ("/web"); the CLI shows them without the slash.
            name: c["Names"][0]
                .as_str()
                .unwrap_or("")
                .trim_start_matches('/')
                .to_string(),
            status: c["Status"].as_str().unwrap_or("").to_string(),
            image: c["Image"].as_str().unwrap_or("").to_string(),
        })
        .filter(|c| !c.id.is_empty())
        .collect();
    Some(containers)
}

/// CPU/memory counters from one `/stats?one-shot=true` response, each `None`
/// when the response does not carry it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatSample {
    pub cpu_total: Option<u64>,
    pub system_total: Option<u64>,
    pub online_cpus: u64,
    pub mem_used: Option<u64>,
    pub mem_limit: Option<u64>,
}

#[must_use]
pub fn parse_stat_sample(json: &str) -> Option<StatSample> {
    let v: Value = serde_json::from_str(json).ok()?;
    let cpu = &v["cpu_stats"];
    let mem = &v["memory_stats"];

    // online_cpus is absent on older daemons; percpu_usage length is the
    // documented fallback, and 1 keeps the maths finite if both are missing.
    let online_cpus = cpu["online_cpus"]
        .as_u64()
        .or_else(|| {
            cpu["cpu_usage"]["percpu_usage"]
                .as_array()
                .map(|a| a.len() as u64)
        })
        .unwrap_or(1)
        .max(1);

    // Docker subtracts page cache to match what `docker stats` reports.
    let inactive = mem["stats"]["inactive_file"]
        .as_u64()
        .or_else(|| mem["stats"]["total_inactive_file"].as_u64())
        .unwrap_or(0);

    Some(StatSample {
        cpu_total: cpu["cpu_usage"]["total_usage"].as_u64(),
        system_total: cpu["system_cpu_usage"].as_u64(),
        online_cpus,
        mem_used: mem["usage"].as_u64().map(|u| u.saturating_sub(inactive)),
        // An unconstrained container reports a near-`u64::MAX` limit. That is
        // not a number worth printing, and it would overflow the memory column,
        // so treat it as "no limit" like the CLI does.
        mem_limit: mem["limit"]
            .as_u64()
            .filter(|limit| (1..SIZE_MAX).contains(limit)),
    })
}

/// CPU percentage between two samples, using Docker's own formula.
///
/// `None` when the window measured nothing: a counter is missing, one went back
/// (the container restarted), or the system's own did not move. A container
/// that used nothing while the system's moved is a real 0.
#[must_use]
pub fn cpu_pct_between(prev: &StatSample, curr: &StatSample) -> Option<f64> {
    let cpu_delta = curr.cpu_total?.checked_sub(prev.cpu_total?)?;
    let sys_delta = curr.system_total?.checked_sub(prev.system_total?)?;
    (sys_delta > 0)
        .then(|| unsigned(cpu_delta) / unsigned(sys_delta) * unsigned(curr.online_cpus) * 100.0)
}

// ---------------------------------------------------------------- collection

fn fetch_sample(endpoint: &DockerEndpoint, id: &str) -> Option<StatSample> {
    let body = http_get_on(
        endpoint,
        &format!("{API}/containers/{id}/stats?stream=false&one-shot=true"),
    )
    .ok()?;
    parse_stat_sample(&String::from_utf8_lossy(&body))
}

/// Sample every container over one shared window, `MAX_WORKERS` at a time.
fn collect_stats_via_socket(
    endpoint: &DockerEndpoint,
    containers: &[Container],
) -> HashMap<String, Stats> {
    let ids: Vec<&str> = containers.iter().map(|c| c.id.as_str()).collect();
    if ids.is_empty() {
        return HashMap::new();
    }

    let sample_all = |ids: &[&str]| -> Vec<Option<StatSample>> {
        let chunk = ids.len().div_ceil(MAX_WORKERS).max(1);
        std::thread::scope(|scope| {
            // Every worker is spawned BEFORE any is joined -- that is the
            // parallelism -- so the handles are gathered first, in a loop
            // that says so, and joined after.
            let mut handles = Vec::with_capacity(ids.len().div_ceil(chunk));
            for group in ids.chunks(chunk) {
                handles.push(scope.spawn(move || {
                    group
                        .iter()
                        .map(|id| fetch_sample(endpoint, id))
                        .collect::<Vec<_>>()
                }));
            }
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap_or_default())
                .collect()
        })
    };

    let first = sample_all(&ids);
    std::thread::sleep(SAMPLE_WINDOW);
    let second = sample_all(&ids);

    ids.iter()
        .zip(first)
        .zip(second)
        .filter_map(|((id, a), b)| {
            // The later sample alone still says what memory is in use.
            let b = b?;
            Some((
                id.to_string(),
                Stats {
                    cpu_pct: a.and_then(|a| cpu_pct_between(&a, &b)),
                    mem_used: b.mem_used,
                    mem_limit: b.mem_limit,
                },
            ))
        })
        .collect()
}

// -------------------------------------------------------------- CLI fallback

#[must_use]
pub fn parse_cli_ps(text: &str) -> Vec<Container> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 3 || f[0].is_empty() {
                return None;
            }
            Some(Container {
                name: f[0].to_string(),
                status: f[1].to_string(),
                image: f[2].to_string(),
                id: f.get(3).unwrap_or(&"").to_string(),
            })
        })
        .collect()
}

pub use crate::docker_cli::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    pub status: String,
    /// The image the container was started from. Collected on `Container` from
    /// the first version and dropped here, so it never reached the client --
    /// which is why `/` could not find a host by the image it is running.
    pub image: String,
    /// The CPU column as drawn: `--` when it was not measured.
    pub cpu: String,
    pub cpu_pct: Option<f64>,
    /// The memory column as drawn: `--` when it was not measured.
    pub mem: String,
    pub mem_bytes: Option<u64>,
}

/// Rows from the socket's container list and the stats sampled for it. A
/// container the stats pass could not read keeps its row, with `--` for both.
#[must_use]
pub fn rows_from_stats<S: std::hash::BuildHasher>(
    containers: Vec<Container>,
    stats: &HashMap<String, Stats, S>,
) -> Vec<Row> {
    containers
        .into_iter()
        .map(|c| {
            let s = stats.get(&c.id).copied().unwrap_or_default();
            Row {
                name: c.name,
                status: c.status,
                image: c.image,
                cpu: s
                    .cpu_pct
                    .map_or_else(|| NOT_MEASURED.into(), |pct| format!("{pct:.1}%")),
                cpu_pct: s.cpu_pct,
                mem: s.mem_string(),
                mem_bytes: s.mem_used,
            }
        })
        .collect()
}

/// Rows from the CLI fallback's two tables, joined on the container name.
///
/// The CLI reports memory as text it has already formatted, so `mem_bytes` is
/// not known here, and sorting by memory falls back to the CPU order.
#[must_use]
pub fn rows_from_cli<S: std::hash::BuildHasher>(
    ps: &str,
    stats: &HashMap<String, (String, String), S>,
) -> Vec<Row> {
    parse_cli_ps(ps)
        .into_iter()
        .map(|c| {
            let (cpu, mem) = stats
                .get(&c.name)
                .cloned()
                .unwrap_or_else(|| (NOT_MEASURED.into(), NOT_MEASURED.into()));
            Row {
                cpu_pct: cpu
                    .trim_end_matches('%')
                    .parse()
                    .ok()
                    .filter(|pct: &f64| pct.is_finite()),
                name: c.name,
                status: c.status,
                image: c.image,
                cpu,
                mem,
                mem_bytes: None,
            }
        })
        .collect()
}

/// Gather rows, preferring the socket and falling back to the CLI.
///
/// # Errors
///
/// Why the list could not be read, short enough for a terminal 40 columns wide.
pub fn collect() -> Result<Vec<Row>, String> {
    collect_from(
        &DockerEndpoint::discover().unwrap_or_else(|| DockerEndpoint::Unix(DEFAULT_SOCKET.into())),
        docker_cli,
    )
}

/// [`collect`] over a given daemon and `cli`, the `docker` command: its output
/// for the arguments, or `None` when it is not there or fails.
///
/// # Errors
///
/// The daemon's reason, when neither the daemon nor the command gave a list.
pub fn collect_from(
    endpoint: &DockerEndpoint,
    cli: impl Fn(&[&str]) -> Option<String>,
) -> Result<Vec<Row>, String> {
    let why = match http_get_on(endpoint, &format!("{API}/containers/json")) {
        Ok(body) => {
            if let Some(containers) = parse_container_list(&String::from_utf8_lossy(&body)) {
                let stats = collect_stats_via_socket(endpoint, &containers);
                return Ok(rows_from_stats(containers, &stats));
            }
            UNREADABLE.to_string()
        }
        Err(e) => unread_reason(&e),
    };

    let ps = cli(&[
        "ps",
        "--format",
        "{{.Names}}\t{{.Status}}\t{{.Image}}\t{{.ID}}",
    ])
    .ok_or(why)?;
    let stats = cli(&[
        "stats",
        "--no-stream",
        "--format",
        "{{.Name}}\t{{.CPUPerc}}\t{{.MemUsage}}",
    ])
    .map_or_default(|s| parse_cli_stats(&s));

    Ok(rows_from_cli(&ps, &stats))
}

// ----------------------------------------------------------------- rendering

pub(crate) const NAME_W: usize = 20;
pub(crate) const STATUS_W: usize = 16;
/// Wide enough for `999.9%` on a single core and `6400.0%` on a big host.
pub(crate) const CPU_W: usize = 7;
/// A `used/total` pair, sized from the formatter that produces it.
pub(crate) const MEM_W: usize = SIZE_PAIR_W;

#[must_use]
pub fn truncate(s: &str, width: usize) -> String {
    if s.chars().count() < width {
        return s.to_string();
    }
    let mut t: String = s.chars().take(width.saturating_sub(3)).collect();
    t.push_str("...");
    t
}

pub use crate::docker_render::{render, render_unread};
