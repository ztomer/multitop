//! Health score and alert checks per host.

use crate::config::Config;
use multitop_agent::proc::DISK_MOUNT;
use multitop_agent::render::Snapshot;

/// 0-100 health, where 100 is perfect.
///
/// `CPU>80` `MEM>85` `DSK>90` are the defaults from `config.example.toml` and
/// from `crates/agent/src/consts.rs` `CPU_HIGH_PCT` etc. A host with no
/// thresholds configured is a host the operator has not asked to watch, so it
/// scores 100 and never appears in `/ unhealthy`.
///
/// Only what was measured counts. A figure that was not taken neither costs
/// points nor breaches, and a host with none of the three has no score.
pub const MAX_HEALTH: u8 = 100;
pub const HEALTH_RED_BELOW: u8 = 50;
pub const HEALTH_YELLOW_BELOW: u8 = 80;
const CRITICAL_PCT: f64 = 95.0;
const WARNING_FACTOR: f64 = 0.75;
const CPU_ALERT_PENALTY: i16 = 30;
const MEM_ALERT_PENALTY: i16 = 30;
const DISK_ALERT_PENALTY: i16 = 20;
const CRITICAL_EXTRA_PENALTY: i16 = 10;
const NEAR_ALERT_PENALTY: i16 = 10;
const VAULT_PENALTY: i16 = 15;
const NET_PENALTY: i16 = 10;
/// 50 MiB/s combined is a saturated link on many hosts.
const NET_HIGH_BYTES_PER_SEC: f64 = 50.0 * 1024.0 * 1024.0;

#[must_use]
pub fn health(snap: &Snapshot, cfg: &Config) -> Option<u8> {
    health_with_vault(snap, cfg, false)
}

/// Same as `health` but penalises a locked vault and a saturated link. `None`
/// when neither processor, memory nor disk was read.
///
/// `vault_locked` is the client-side signal "passwords exist but `vault` is
/// `Locked`": the host is operable but upgrades will prompt. `NET` is `rx+tx`.
/// Failed systemd units and pending upgrades are not yet in `Snapshot`; they
/// will subtract here once the agent ships them, same shape as `VAULT_PENALTY`.
#[must_use]
pub fn health_with_vault(snap: &Snapshot, cfg: &Config, vault_locked: bool) -> Option<u8> {
    let (cpu, mem, disk) = (snap.cpu_pct, snap.mem.pct, snap.disk.pct);
    cpu.or(mem).or(disk)?;
    let limits = Limits::of(cfg);
    let (cpu_alert, mem_alert, disk_alert) = (limits.cpu, limits.mem, limits.disk);

    let mut score: i16 = i16::from(MAX_HEALTH);

    // CPU busy percent across all cores.
    if at_least(cpu, f64::from(cpu_alert)) {
        score -= CPU_ALERT_PENALTY;
        if at_least(cpu, CRITICAL_PCT) {
            score -= CRITICAL_EXTRA_PENALTY;
        }
    } else if at_least(cpu, f64::from(cpu_alert).mul_add(WARNING_FACTOR, 0.0)) {
        score -= NEAR_ALERT_PENALTY;
    }

    // Memory percent.
    if at_least(mem, f64::from(mem_alert)) {
        score -= MEM_ALERT_PENALTY;
        if at_least(mem, CRITICAL_PCT) {
            score -= CRITICAL_EXTRA_PENALTY;
        }
    } else if at_least(mem, f64::from(mem_alert).mul_add(WARNING_FACTOR, 0.0)) {
        score -= NEAR_ALERT_PENALTY;
    }

    // Disk percent.
    if at_least(disk, f64::from(disk_alert)) {
        score -= DISK_ALERT_PENALTY;
        if at_least(disk, CRITICAL_PCT) {
            score -= CRITICAL_EXTRA_PENALTY;
        }
    }

    if vault_locked {
        score -= VAULT_PENALTY;
    }
    if snap.rx_rate + snap.tx_rate >= NET_HIGH_BYTES_PER_SEC {
        score -= NET_PENALTY;
    }

    Some(u8::try_from(score.clamp(0, i16::from(MAX_HEALTH))).unwrap_or(0))
}

/// Whether a figure was measured and reaches `line`.
pub(crate) fn at_least(pct: Option<f64>, line: f64) -> bool {
    pct.is_some_and(|pct| pct >= line)
}

/// The percent at which each figure is over: the config's, else the defaults.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    cpu: u8,
    mem: u8,
    disk: u8,
}

/// One figure that is over its limit.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Over {
    /// What it is, in the word a person reads.
    pub what: &'static str,
    /// Where a disk is mounted; nothing else has one.
    pub mount: Option<&'static str>,
    pub pct: f64,
    pub limit: u8,
}

impl Over {
    /// How much of the room above its limit is taken, 0 to 1: a disk at 98 of
    /// 90 is worse than a processor at 85 of 80.
    fn severity(&self) -> f64 {
        let room = f64::from(100_u8.saturating_sub(self.limit)).max(1.0);
        (self.pct - f64::from(self.limit)) / room
    }
}

impl Limits {
    pub(crate) fn new(cpu: Option<u8>, mem: Option<u8>, disk: Option<u8>) -> Self {
        Self {
            cpu: cpu.unwrap_or(80),
            mem: mem.unwrap_or(85),
            disk: disk.unwrap_or(90),
        }
    }

    fn of(cfg: &Config) -> Self {
        Self::new(cfg.alert_cpu, cfg.alert_mem, cfg.alert_disk)
    }

    /// Which of the three figures are over, the worst first. The one judge of
    /// it: the terminal, its history of alerts, the API and the phone ask here.
    pub(crate) fn over(self, cpu: Option<f64>, mem: Option<f64>, disk: Option<f64>) -> Vec<Over> {
        let mut over: Vec<Over> = [
            ("processor", None, cpu, self.cpu),
            ("memory", None, mem, self.mem),
            ("disk", Some(DISK_MOUNT), disk, self.disk),
        ]
        .into_iter()
        .filter_map(|(what, mount, pct, limit)| {
            let pct = pct.filter(|pct| at_least(Some(*pct), f64::from(limit)))?;
            Some(Over {
                what,
                mount,
                pct,
                limit,
            })
        })
        .collect();
        over.sort_by(|a, b| b.severity().total_cmp(&a.severity()));
        over
    }
}

/// What of a snapshot is over its limit now, the worst first. A figure that was
/// not measured is never in it.
#[must_use]
pub fn over(snap: &Snapshot, cfg: &Config) -> Vec<Over> {
    Limits::of(cfg).over(snap.cpu_pct, snap.mem.pct, snap.disk.pct)
}

/// Whether a snapshot breaches any configured threshold.
#[must_use]
pub fn is_breaching(snap: &Snapshot, cfg: &Config) -> bool {
    !over(snap, cfg).is_empty()
}

#[must_use]
pub fn is_breaching_with_vault(snap: &Snapshot, cfg: &Config, vault_locked: bool) -> bool {
    vault_locked || is_breaching(snap, cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use multitop_agent::{proc::Usage, render::Snapshot};

    fn snap(cpu: f64, mem_pct: u64, disk_pct: u64) -> Snapshot {
        Snapshot {
            host: "test".into(),
            agent_version: "0.44.2".into(),
            cpu_pct: Some(cpu),
            cpu_mhz: None,
            cpu_temp: None,
            proc_names: vec![],
            cores: vec![],
            temp_unit: multitop_agent::render::TempUnit::C,
            mem: Usage::new(100, mem_pct),
            disk: Usage::new(100, disk_pct),
            rx_rate: 0.0,
            tx_rate: 0.0,
            procs: vec![],
        }
    }

    fn cfg() -> Config {
        Config {
            servers: vec![],
            theme: None,
            upgrade_history_lines: 5000,
            history_lines_raised_from: None,
            banner_style: crate::layout::BannerStyle::default(),
            plaintext_passwords: vec![],
            alert_cpu: Some(80),
            alert_mem: Some(85),
            alert_disk: Some(90),
            alerts: vec![],
        }
    }

    #[test]
    fn healthy_when_below_thresholds() {
        assert_eq!(health(&snap(10.0, 10, 10), &cfg()), Some(100));
    }

    #[test]
    fn breaching_when_any_over() {
        assert!(is_breaching(&snap(85.0, 10, 10), &cfg()));
        assert!(is_breaching(&snap(10.0, 90, 10), &cfg()));
        assert!(is_breaching(&snap(10.0, 10, 95), &cfg()));
        assert!(!is_breaching(&snap(10.0, 10, 10), &cfg()));
    }

    #[test]
    fn what_is_over_is_named_with_its_limit_the_worst_first() {
        let names =
            |s: &Snapshot, c: &Config| -> Vec<&str> { over(s, c).iter().map(|o| o.what).collect() };
        assert_eq!(over(&snap(79.9, 84, 89), &cfg()), []);
        let at_the_line = names(&snap(80.0, 85, 90), &cfg());
        assert_eq!(at_the_line, ["processor", "memory", "disk"]);
        // 98 of 90 has taken more of the room left than 85 of 80.
        let s = snap(85.0, 10, 98);
        let disk = Over {
            what: "disk",
            mount: Some("/"),
            pct: 98.0,
            limit: 90,
        };
        assert_eq!(over(&s, &cfg())[0], disk);
        assert_eq!(names(&s, &cfg()), ["disk", "processor"]);
        // The config's own line, one with no room above it too.
        let own = Config {
            alert_cpu: Some(100),
            alert_mem: Some(5),
            ..cfg()
        };
        assert_eq!(names(&snap(100.0, 50, 10), &own), ["memory", "processor"]);
        assert_eq!(names(&snap(99.9, 4, 10), &own), Vec::<&str>::new());
    }

    #[test]
    fn a_figure_that_was_not_measured_is_never_over() {
        let mut s = snap(99.0, 99, 99);
        s.mem = Usage::default();
        let what: Vec<_> = over(&s, &cfg()).iter().map(|o| o.what).collect();
        assert_eq!(what, ["processor", "disk"]);
        s.cpu_pct = None;
        s.disk = Usage::default();
        assert_eq!(over(&s, &cfg()), []);
    }

    #[test]
    fn health_drops_on_breach() {
        assert!(health(&snap(85.0, 10, 10), &cfg()).unwrap() < MAX_HEALTH);
        assert!(health(&snap(95.0, 95, 95), &cfg()).unwrap() < HEALTH_RED_BELOW);
    }

    #[test]
    fn a_host_with_nothing_measured_has_no_score_and_is_not_breaching() {
        let mut s = Snapshot::default();
        assert_eq!(health(&s, &cfg()), None);
        assert_eq!(health_with_vault(&s, &cfg(), true), None);
        assert!(!is_breaching(&s, &cfg()));
        // A line at 0 is over for every reading, and this is none.
        let zero = Config {
            alert_cpu: Some(0),
            alert_mem: Some(0),
            alert_disk: Some(0),
            ..cfg()
        };
        assert!(!is_breaching(&s, &zero));
        // One figure is enough for a score, which counts only that one.
        s.disk = Usage::new(100, 95);
        assert_eq!(health(&s, &cfg()), Some(70));
        assert!(is_breaching(&s, &cfg()));
    }

    #[test]
    fn near_the_alert_line_costs_ten_for_cpu_and_for_memory() {
        // 75% of the alert line is the warning band: cpu 80 -> from 60, mem 85
        // -> from 63.75. Driven here with fixed numbers, never a live host's.
        assert_eq!(health(&snap(60.0, 10, 10), &cfg()), Some(90));
        assert_eq!(health(&snap(59.9, 10, 10), &cfg()), Some(100));
        assert_eq!(health(&snap(10.0, 64, 10), &cfg()), Some(90));
        assert_eq!(health(&snap(10.0, 63, 10), &cfg()), Some(100));
        assert!(!is_breaching(&snap(60.0, 64, 10), &cfg()));
    }

    #[test]
    fn vault_locked_costs_health_and_counts_as_unhealthy() {
        let s = snap(10.0, 10, 10);
        assert_eq!(health(&s, &cfg()), Some(100));
        assert_eq!(health_with_vault(&s, &cfg(), true), Some(85));
        assert!(!is_breaching(&s, &cfg()));
        assert!(is_breaching_with_vault(&s, &cfg(), true));
    }

    #[test]
    fn net_traffic_penalises_health() {
        let mut s = snap(10.0, 10, 10);
        s.rx_rate = 30.0 * 1024.0 * 1024.0;
        s.tx_rate = 30.0 * 1024.0 * 1024.0;
        assert!(health_with_vault(&s, &cfg(), false).unwrap() < 100);
        assert!(!is_breaching_with_vault(&s, &cfg(), false));
    }
}
