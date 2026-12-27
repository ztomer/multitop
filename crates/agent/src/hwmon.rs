//! A Linux processor's own temperature sensors, found in `/sys`.
//!
//! `/sys/class/hwmon` holds every sensor of the machine -- a disk's, a network
//! card's, the board's -- and numbers them in the order their drivers came up.
//! So a device is taken by its driver's name and a core by its sensor's label.
//! What no label names is not measured: a number that belongs to something
//! else is worse than none.
//!
//! Built on every platform, because it is only files: `sys_temps` is what
//! reads the real ones.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What was measured this tick, in degrees C.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Temps {
    /// By logical CPU, and only where a sensor names its core.
    pub cores: HashMap<usize, f64>,
    /// The whole processor's: the hottest package, where there are several.
    pub package: Option<f64>,
}

impl Temps {
    /// The figure of the core that logical CPU `cpu` runs on, and none where
    /// no sensor names it: never another core's.
    #[must_use]
    pub fn core(&self, cpu: usize) -> Option<f64> {
        self.cores.get(&cpu).copied()
    }
}

/// Which figure a sensor gives.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Package,
    /// The logical CPUs of one core: two where it runs two threads.
    Core(Vec<usize>),
}

/// The sensors of the processor under one `/sys`, found once and read often.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sensors(Vec<(Part, PathBuf)>);

fn text(path: impl AsRef<Path>) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.trim().to_string())
}

fn number(path: impl AsRef<Path>) -> Option<usize> {
    text(path)?.parse().ok()
}

/// The entries of `dir` whose name starts with `prefix`, in a fixed order.
fn entries(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

/// A device's readings: each `temp*_input` with its label, if it has one.
fn inputs(device: &Path) -> Vec<(Option<String>, PathBuf)> {
    entries(device, "temp")
        .into_iter()
        .filter_map(|input| {
            let name = input.file_name()?.to_str()?;
            let stem = name.strip_suffix("_input")?;
            let label = text(device.join(format!("{stem}_label")));
            Some((label, input))
        })
        .collect()
}

/// The logical CPUs that are core `id` of processor package `package`.
fn cpus_of(sys: &Path, package: usize, id: usize) -> Vec<usize> {
    entries(&sys.join("devices/system/cpu"), "cpu")
        .into_iter()
        .filter_map(|cpu| {
            let index = cpu.file_name()?.to_str()?.strip_prefix("cpu")?;
            let index: usize = index.parse().ok()?;
            let topology = cpu.join("topology");
            let its_own = number(topology.join("physical_package_id"))? == package
                && number(topology.join("core_id"))? == id;
            its_own.then_some(index)
        })
        .collect()
}

/// Intel's driver: one device a package, a sensor for it and one a core.
fn coretemp(sys: &Path, device: &Path, out: &mut Vec<(Part, PathBuf)>) {
    let inputs = inputs(device);
    let after = |label: &Option<String>, word: &str| -> Option<usize> {
        label.as_deref()?.strip_prefix(word)?.trim().parse().ok()
    };
    // A processor too old for a package sensor still has its number in the
    // name of the device behind this one, `coretemp.1`.
    let package = inputs
        .iter()
        .find_map(|(label, _)| after(label, "Package id"))
        .or_else(|| {
            let behind = std::fs::read_link(device.join("device")).ok()?;
            behind.extension()?.to_str()?.parse().ok()
        });
    for (label, input) in inputs {
        if after(&label, "Package id").is_some() {
            out.push((Part::Package, input));
        } else if let (Some(package), Some(id)) = (package, after(&label, "Core")) {
            let cpus = cpus_of(sys, package, id);
            if !cpus.is_empty() {
                out.push((Part::Core(cpus), input));
            }
        }
    }
}

/// AMD's two drivers measure the whole package, and name no core. `Tctl` is
/// what the fan is steered by, on some models a fixed step above `Tdie`; the
/// models before Zen have that one sensor and no label.
fn amd(device: &Path) -> Option<PathBuf> {
    let mut inputs = inputs(device);
    let rank = |label: &Option<String>| match label.as_deref() {
        Some("Tdie") => 0,
        Some("Tctl") => 1,
        None => 2,
        Some(_) => 3,
    };
    inputs.sort_by_key(|(label, _)| rank(label));
    let (label, input) = inputs.into_iter().next()?;
    (rank(&label) < 3).then_some(input)
}

impl Sensors {
    /// The processor's sensors under `sys`, which is `/sys` but for a test.
    #[must_use]
    pub fn find(sys: &Path) -> Self {
        let mut found = Vec::new();
        for device in entries(&sys.join("class/hwmon"), "hwmon") {
            match text(device.join("name")).as_deref() {
                Some("coretemp") => coretemp(sys, &device, &mut found),
                Some("k10temp" | "zenpower") => {
                    found.extend(amd(&device).map(|input| (Part::Package, input)));
                }
                // The one zone, or one a cluster, of an ARM board's processor.
                Some("cpu_thermal") => {
                    let zones = inputs(&device).into_iter();
                    found.extend(zones.map(|(_, input)| (Part::Package, input)));
                }
                _ => {}
            }
        }
        if !found.iter().any(|(part, _)| *part == Part::Package) {
            for zone in entries(&sys.join("class/thermal"), "thermal_zone") {
                let kind = text(zone.join("type"));
                if let Some("x86_pkg_temp" | "cpu-thermal" | "cpu_thermal") = kind.as_deref() {
                    found.push((Part::Package, zone.join("temp")));
                }
            }
        }
        Self(found)
    }

    /// Read them all into `temps`, a buffer the monitor keeps: this runs every
    /// tick, and a warm tick does no heap work.
    pub fn read(&self, temps: &mut Temps) {
        temps.cores.clear();
        temps.package = None;
        for (part, path) in &self.0 {
            let mut buf = [0u8; crate::consts::HWMON_READING_BUF];
            let n = crate::proc::read_proc_bytes(path, &mut buf);
            let reading = std::str::from_utf8(&buf[..n]).ok();
            let Some(millidegrees) = reading.and_then(|r| r.trim().parse::<f64>().ok()) else {
                continue;
            };
            let degrees = millidegrees / crate::consts::HWMON_MILLIDEGREES;
            if !(0.0..=150.0).contains(&degrees) {
                continue;
            }
            match part {
                Part::Package => {
                    temps.package = Some(temps.package.map_or(degrees, |t| t.max(degrees)));
                }
                Part::Core(cpus) => temps.cores.extend(cpus.iter().map(|cpu| (*cpu, degrees))),
            }
        }
    }
}
