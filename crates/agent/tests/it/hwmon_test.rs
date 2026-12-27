//! Which figure of a made `/sys` is taken for the processor's temperature, and
//! how it travels.

use multitop_agent::hwmon::{Sensors, Temps};
use multitop_agent::proto::{decode_packet, encode_packet, Payload};
use multitop_agent::render::Snapshot;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

/// A `/sys` with `files`, each a path under it and what it holds.
fn sys(files: &[(&str, &str)]) -> TempDir {
    let root = tempfile::tempdir().expect("a directory of its own");
    for (path, body) in files {
        write(root.path(), path, body);
    }
    root
}

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().expect("a parent")).expect("made");
    fs::write(path, format!("{body}\n")).expect("written");
}

/// Four logical CPUs: two cores, numbered 0 and 4, of two threads each.
fn topology(root: &Path, package: &str, first_cpu: usize) {
    for (cpu, core) in [(0, "0"), (1, "4"), (2, "0"), (3, "4")] {
        let cpu = format!("devices/system/cpu/cpu{}/topology", first_cpu + cpu);
        write(root, &format!("{cpu}/physical_package_id"), package);
        write(root, &format!("{cpu}/core_id"), core);
    }
}

fn read(root: &TempDir) -> Temps {
    let mut temps = Temps::default();
    Sensors::find(root.path()).read(&mut temps);
    temps
}

fn cores(temps: &Temps) -> Vec<(usize, f64)> {
    let mut cores: Vec<_> = temps.cores.iter().map(|(cpu, t)| (*cpu, *t)).collect();
    cores.sort_by_key(|(cpu, _)| *cpu);
    cores
}

const DISK_FIRST: [(&str, &str); 5] = [
    ("class/hwmon/hwmon0/name", "nvme"),
    ("class/hwmon/hwmon0/temp1_label", "Composite"),
    ("class/hwmon/hwmon0/temp1_input", "31850"),
    ("class/hwmon/hwmon1/name", "drivetemp"),
    ("class/hwmon/hwmon1/temp1_input", "29000"),
];

#[test]
fn a_core_has_its_own_sensors_figure_and_never_a_disks() {
    let root = sys(&DISK_FIRST);
    topology(root.path(), "0", 0);
    assert_eq!(read(&root), Temps::default(), "only disks");

    for (file, body) in [
        ("name", "coretemp"),
        ("temp1_label", "Package id 0"),
        ("temp1_input", "61000"),
        ("temp2_label", "Core 0"),
        ("temp2_input", "55000"),
        ("temp6_label", "Core 4"),
        ("temp6_input", "58000"),
        // A sensor of a core that no CPU is, and one that is no sensor.
        ("temp9_label", "Core 7"),
        ("temp9_input", "99000"),
        ("temp1_max", "100000"),
    ] {
        write(root.path(), &format!("class/hwmon/hwmon2/{file}"), body);
    }
    let temps = read(&root);
    let threads = [(0, 55.0), (1, 58.0), (2, 55.0), (3, 58.0)];
    assert_eq!(
        cores(&temps),
        threads,
        "each thread of a core has the core's"
    );
    assert_eq!(temps.package, Some(61.0));
    assert_eq!((temps.core(1), temps.core(4)), (Some(58.0), None));
}

#[test]
fn two_packages_keep_their_cores_apart_and_the_hottest_is_the_figure() {
    let root = sys(&[]);
    topology(root.path(), "0", 0);
    topology(root.path(), "1", 4);
    for (device, package, core0) in [("hwmon0", "1", "70000"), ("hwmon1", "0", "40000")] {
        for (file, body) in [
            ("name", "coretemp"),
            ("temp1_label", &format!("Package id {package}")),
            ("temp1_input", core0),
            ("temp2_label", "Core 0"),
            ("temp2_input", core0),
        ] {
            write(root.path(), &format!("class/hwmon/{device}/{file}"), body);
        }
    }
    let temps = read(&root);
    let want = [(0, 40.0), (2, 40.0), (4, 70.0), (6, 70.0)];
    assert_eq!(cores(&temps), want);
    assert_eq!(temps.package, Some(70.0));
}

/// Without a package sensor the device behind this one has the number. With
/// neither, whose cores these are is not known.
#[test]
fn a_processor_with_no_package_sensor_is_known_by_its_device() {
    let root = sys(&[
        ("class/hwmon/hwmon0/name", "coretemp"),
        ("class/hwmon/hwmon0/temp2_label", "Core 0"),
        ("class/hwmon/hwmon0/temp2_input", "47000"),
        ("devices/platform/coretemp.1/driver", ""),
    ]);
    topology(root.path(), "1", 0);
    assert_eq!(read(&root), Temps::default());
    std::os::unix::fs::symlink(
        "../../../devices/platform/coretemp.1",
        root.path().join("class/hwmon/hwmon0/device"),
    )
    .expect("linked");
    let temps = read(&root);
    assert_eq!(cores(&temps), [(0, 47.0), (2, 47.0)]);
    assert_eq!(temps.package, None);
}

#[test]
fn a_sensor_for_the_whole_package_is_no_cores_figure() {
    let device = |name, sensors: &[(&'static str, &'static str)]| {
        let root = sys(&DISK_FIRST);
        topology(root.path(), "0", 0);
        write(root.path(), "class/hwmon/hwmon2/name", name);
        for (i, (label, input)) in sensors.iter().enumerate() {
            let sensor = format!("class/hwmon/hwmon2/temp{}", i + 1);
            write(root.path(), &format!("{sensor}_input"), input);
            if !label.is_empty() {
                write(root.path(), &format!("{sensor}_label"), label);
            }
        }
        let temps = read(&root);
        assert_eq!(cores(&temps), [], "{name}");
        temps.package
    };
    // `Tctl` is offset on the models that have a `Tdie`; a chiplet is a part.
    let zen = [("Tctl", "75000"), ("Tdie", "65000"), ("Tccd1", "68000")];
    assert_eq!(device("k10temp", &zen), Some(65.0));
    assert_eq!(device("zenpower", &zen[..1]), Some(75.0));
    assert_eq!(device("k10temp", &[("", "44000")]), Some(44.0));
    assert_eq!(device("k10temp", &[("Tccd1", "68000")]), None);
    assert_eq!(device("cpu_thermal", &[("", "48300")]), Some(48.3));
    // A driver nobody named here: not measured, whatever its number says.
    assert_eq!(device("it8720", &[("CPU", "50000")]), None);
    // Nor is what no processor can have.
    assert_eq!(device("cpu_thermal", &[("", "-5000")]), None);
    assert_eq!(device("cpu_thermal", &[("", "255000")]), None);
    assert_eq!(device("cpu_thermal", &[("", "n/a")]), None);
}

#[test]
fn a_thermal_zone_is_the_processors_only_by_its_type() {
    let root = sys(&[
        ("class/thermal/thermal_zone0/type", "acpitz"),
        ("class/thermal/thermal_zone0/temp", "27800"),
        ("class/thermal/thermal_zone1/type", "iwlwifi_1"),
        ("class/thermal/thermal_zone1/temp", "39000"),
    ]);
    assert_eq!(read(&root), Temps::default());
    write(
        root.path(),
        "class/thermal/thermal_zone2/type",
        "x86_pkg_temp",
    );
    write(root.path(), "class/thermal/thermal_zone2/temp", "52000");
    let temps = read(&root);
    assert_eq!((cores(&temps), temps.package), (vec![], Some(52.0)));
}

/// What is read replaces what was: a sensor that stopped answering leaves no
/// old figure behind.
#[test]
fn a_sensor_that_stops_answering_is_not_measured() {
    let root = sys(&[
        ("class/hwmon/hwmon0/name", "cpu_thermal"),
        ("class/hwmon/hwmon0/temp1_input", "48000"),
    ]);
    let sensors = Sensors::find(root.path());
    let mut temps = Temps::default();
    temps.cores.insert(3, 40.0);
    sensors.read(&mut temps);
    assert_eq!((cores(&temps), temps.package), (vec![], Some(48.0)));
    fs::remove_file(root.path().join("class/hwmon/hwmon0/temp1_input")).expect("gone");
    sensors.read(&mut temps);
    assert_eq!(temps, Temps::default());
}

/// The processor's own temperature came with version 7, at the end. An older
/// agent's packet has none, and its version is read all the same: that is how
/// a stale agent is noticed and replaced.
#[test]
fn the_package_temperature_travels_from_version_7() {
    let sent = |temp| {
        let snap = Snapshot {
            cpu_temp: temp,
            agent_version: "9.9.9".into(),
            proc_names: vec!["init".into()],
            ..Snapshot::default()
        };
        encode_packet(&Payload::Monitor(snap))
    };
    let got = |packet: &[u8]| match decode_packet(packet) {
        Some(Payload::Monitor(got)) => got,
        other => panic!("not a snapshot: {other:?}"),
    };
    assert_eq!(got(&sent(Some(61.5))).cpu_temp, Some(61.5));
    assert_eq!(got(&sent(None)).cpu_temp, None);

    let mut packet = sent(Some(61.5));
    let end = packet.len();
    for raw in [f32::NAN, f32::INFINITY, -4.0] {
        packet[end - 4..].copy_from_slice(&raw.to_le_bytes());
        assert_eq!(got(&packet).cpu_temp, None, "{raw}");
    }

    let mut old = sent(Some(61.5));
    old.truncate(end - 4);
    old[4] = 6;
    let body = u16::try_from(old.len() - 8).unwrap();
    old[6..8].copy_from_slice(&body.to_le_bytes());
    let old = got(&old);
    assert_eq!(old.cpu_temp, None);
    assert_eq!(old.agent_version, "9.9.9");
    assert_eq!(old.proc_names.len(), 1);
}
