//! What each panel remembers about the numbers it has already been shown.
//!
//! Every Monitor packet already carries CPU percent, memory usage and the two
//! network rates, and it arrives whatever view the panel is in. So the history
//! the graph view draws costs nothing on the wire and needs no change to the
//! agent -- which matters more than it sounds, because the agent is a binary
//! uploaded to every monitored host, and a protocol change means version skew
//! to handle on hosts nobody has re-uploaded to yet.
//!
//! It lives in memory only (MON.HISTORYSAVE): a restart starts an empty graph.
//! That is honest and it heals itself: the graph says how many samples it has
//! until they fill it. A panel rebuilt while the app runs is handed its old
//! history by `App::replace_panels`.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How many samples a panel keeps: a COUNT of samples taken, not an age.
///
/// At one sample per [`INTERVAL`] this is 2.3 h of an unbroken link. A gap
/// takes none of them, so after one the oldest sample can be days old. Under
/// 500 KiB a host when full.
pub const SAMPLES: usize = 4096;

/// How often an agent sends a sample, and so the time one column stands for.
pub const INTERVAL: Duration = Duration::from_secs(2);
const _: () = assert!(multitop_agent::DEFAULT_INTERVAL.to_bits() == 2.0f64.to_bits());

/// Every figure of one Monitor packet, and when it arrived. A figure that was
/// not taken is `None`, and keeps its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// The wall clock, because a monotonic one stands still while a Mac sleeps
    /// and would close up exactly the gap the lid made.
    pub at: SystemTime,
    /// Busy percent across all cores, 0..=100.
    pub cpu: Option<f64>,
    /// Memory in use as a percent of total, 0..=100.
    pub mem: Option<f64>,
    /// Disk in use as a percent of total, 0..=100.
    pub disk: Option<f64>,
    /// Received bytes per second.
    pub rx: Option<f64>,
    /// Transmitted bytes per second.
    pub tx: Option<f64>,
    /// Core clock in MHz. `None` on a machine that publishes no reading.
    pub mhz: Option<f64>,
}

/// What a panel remembers: its samples, oldest first.
///
/// One list and not one per figure, so no figure can fall out of step with the
/// others or with the time they share.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    samples: VecDeque<Sample>,
}

/// How many whole intervals after `from` went by without a sample before `to`.
///
/// A sample a little late is no gap, and neither is a clock that was set back.
fn missed(from: SystemTime, to: SystemTime) -> usize {
    let apart = to.duration_since(from).unwrap_or_default();
    let steps = apart.as_millis() / INTERVAL.as_millis();
    usize::try_from(steps)
        .unwrap_or(usize::MAX)
        .saturating_sub(1)
}

impl History {
    /// Take one sample from a Monitor snapshot that arrived `at`.
    ///
    /// Called wherever the packet lands, not where the graph is drawn: a view
    /// the user is not looking at still fills its history, so switching to the
    /// graphs does not start from nothing.
    pub fn record(&mut self, snap: &multitop_agent::render::Snapshot, at: SystemTime) {
        // Two counters subtracted can come out NaN or negative across a
        // counter reset. That is no reading, and one of them in the history
        // would poison the autoscale for every sample after it.
        let reading = |value: Option<f64>| value.filter(|v| v.is_finite() && *v >= 0.0);
        if self.samples.len() == SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample {
            at,
            cpu: reading(snap.cpu_pct),
            // `Usage` computes its own percent; recomputing it here would be a
            // second definition of "how full is memory" to keep in step by hand.
            mem: reading(snap.mem.pct),
            disk: reading(snap.disk.pct),
            rx: reading(Some(snap.rx_rate)),
            tx: reading(Some(snap.tx_rate)),
            mhz: reading(snap.cpu_mhz),
        });
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// The last `n` columns of a graph drawn at `now`, oldest first: one for
    /// each sample, and an empty one for each [`INTERVAL`] that passed without
    /// one, up to `now` itself.
    ///
    /// Fewer than `n` if that is all there is: the time before the first
    /// sample is not a gap, nobody was watching yet.
    #[must_use]
    pub fn columns(&self, n: usize, now: SystemTime) -> Vec<Option<Sample>> {
        let mut columns = Vec::with_capacity(n.min(SAMPLES));
        let mut later = now;
        for sample in self.samples.iter().rev() {
            let empty = missed(sample.at, later).min(n - columns.len());
            columns.extend(std::iter::repeat_n(None, empty));
            if columns.len() == n {
                break;
            }
            columns.push(Some(*sample));
            later = sample.at;
        }
        columns.reverse();
        columns
    }

    /// `/api/history` as read at `now`: `at` (Unix milliseconds) and the six
    /// series in step with it, `null` where a figure was not taken. A lost link
    /// is one row of nulls at the first sample that did not come, so a reader
    /// that joins its points by index or by time breaks the line there too.
    #[must_use]
    pub fn json(&self, now: SystemTime) -> serde_json::Value {
        let mut at: Vec<u64> = Vec::new();
        let mut rows: Vec<Option<&Sample>> = Vec::new();
        for (i, sample) in self.samples.iter().enumerate() {
            at.push(unix_ms(sample.at));
            rows.push(Some(sample));
            let next = self.samples.get(i + 1).map_or(now, |next| next.at);
            if missed(sample.at, next) > 0 {
                at.push(unix_ms(sample.at + INTERVAL));
                rows.push(None);
            }
        }
        let series = |figure: fn(&Sample) -> Option<f64>| {
            let samples: Vec<_> = rows.iter().map(|row| row.and_then(figure)).collect();
            serde_json::json!({ "samples": samples })
        };
        serde_json::json!({
            "at": at,
            "cpu": series(|s| s.cpu),
            "mem": series(|s| s.mem),
            "disk": series(|s| s.disk),
            "rx": series(|s| s.rx),
            "tx": series(|s| s.tx),
            "mhz": series(|s| s.mhz),
        })
    }
}

fn unix_ms(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Delete `~/.cache/multitop/history`, where versions up to 0.71.0 rewrote every
/// host's history at each sample. Nothing reads it any more.
///
/// The binary's `main` calls it once per start. Under the keychain mock it does
/// nothing: a test that starts the binary must not reach the user's cache.
///
/// # Errors
///
/// The folder is there and could not be deleted.
pub fn delete_saved(mocked: bool, home: Option<OsString>) -> std::io::Result<()> {
    let Some(home) = home.filter(|_| !mocked) else {
        return Ok(());
    };
    match std::fs::remove_dir_all(PathBuf::from(home).join(".cache/multitop/history")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
