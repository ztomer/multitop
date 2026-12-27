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

/// How many samples a series keeps.
///
/// At a ~2 s refresh this is ~2.2 h (`4096 * 2 s`), so a zoomed-out `G` can
/// draw ~1 h. Kept per panel, one `f64` per sample per series: under 200 KiB
/// a host when full.
pub const SAMPLES: usize = 4096;

/// One measured quantity over time, oldest first.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Series {
    samples: VecDeque<f64>,
}

impl Series {
    pub fn push(&mut self, value: f64) {
        // A rate arithmetic produced from two counters can come out NaN or
        // negative across a counter reset. Neither is drawable, and letting
        // either into the series would poison the autoscale for every sample
        // after it, so it is clamped at the door rather than at each reader.
        let value = if value.is_finite() {
            value.max(0.0)
        } else {
            0.0
        };
        if self.samples.len() == SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(value);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// The newest `n` samples, oldest first. Fewer than `n` if that is all
    /// there is -- the caller draws what exists rather than padding with
    /// zeroes, which would read as an idle machine.
    #[must_use]
    pub fn tail(&self, n: usize) -> Vec<f64> {
        let skip = self.samples.len().saturating_sub(n);
        self.samples.iter().skip(skip).copied().collect()
    }

    #[must_use]
    pub fn latest(&self) -> Option<f64> {
        self.samples.back().copied()
    }
}

/// The three series a panel keeps.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct History {
    /// Busy percent across all cores, 0..=100.
    pub cpu: Series,
    /// Memory in use as a percent of total, 0..=100.
    pub mem: Series,
    /// Disk in use as a percent of total, 0..=100.
    pub disk: Series,
    /// Received bytes per second.
    pub rx: Series,
    /// Transmitted bytes per second.
    pub tx: Series,
    /// Core clock in MHz. Empty on a machine that publishes no reading.
    pub mhz: Series,
}

impl History {
    /// Take one sample from a Monitor snapshot.
    ///
    /// Called wherever the packet lands, not where the graph is drawn: a view
    /// the user is not looking at still fills its history, so switching to the
    /// graphs does not start from nothing.
    pub fn record(&mut self, snap: &multitop_agent::render::Snapshot) {
        // Only a figure that was measured. Pushing a zero for the others would
        // put a flat line on the graph that reads as an idle machine.
        //
        // `Usage` computes its own percent; recomputing it here would be a
        // second definition of "how full is memory" to keep in step by hand.
        for (series, figure) in [
            (&mut self.cpu, snap.cpu_pct),
            (&mut self.mem, snap.mem.pct),
            (&mut self.disk, snap.disk.pct),
            (&mut self.mhz, snap.cpu_mhz),
        ] {
            if let Some(value) = figure {
                series.push(value);
            }
        }
        self.rx.push(snap.rx_rate);
        self.tx.push(snap.tx_rate);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cpu.is_empty()
    }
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
