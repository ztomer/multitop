//! The query operators of `/`: `unhealthy`, `ip:`, `image:`, `cpu>`/`mem<`
//! comparisons and `/regex/`. What each view searches is
//! `tests/it/filter_scope_test.rs`; these are the forms a query can take.

use crate::config::Server;
use crate::panel::{Mode, Panel};
use multitop_agent::docker::Row as DockerRow;
use multitop_agent::fetch::FetchSnapshot;
use multitop_agent::proc::{Proc, Usage};
use multitop_agent::proto::Payload;
use multitop_agent::render::Snapshot;

/// One panel holding a stats snapshot, two containers, a Fetch card and an
/// upgrade line, sitting in `mode`.
fn loaded_panel(host: &str, mode: Mode) -> Panel {
    let mut p = Panel::new(Server {
        host: host.to_string(),
        user: "deploy".to_string(),
        ..Server::blank(crate::config::Origin::Servers)
    });
    p.mode = mode;
    p.last_monitor = Some(Payload::Monitor(Snapshot {
        host: "reported-name".into(),
        cpu_pct: Some(10.0),
        mem: Usage::new(100, 40),
        disk: Usage::new(100, 10),
        procs: ["postgres", "nginx", "sshd"]
            .iter()
            .zip(1..)
            .map(|(name, pid)| Proc {
                pid,
                name: (*name).into(),
                cpu: 1.0,
                mem: 1024,
            })
            .collect(),
        ..Default::default()
    }));
    p.last_docker = Some(Payload::Docker {
        host: "docker-host".into(),
        rows: [
            ("billing-api", "registry.example.com/team/billing:2.1"),
            ("redis", "redis:7-alpine"),
        ]
        .iter()
        .map(|(name, image)| DockerRow {
            name: (*name).to_string(),
            status: "Up 3 hours".to_string(),
            image: (*image).to_string(),
            cpu: "1.0%".to_string(),
            cpu_pct: Some(1.0),
            mem: "-".to_string(),
            mem_bytes: Some(0),
        })
        .collect(),
    });
    p.last_fetch = Some(FetchSnapshot {
        user_host: "deploy@web-01".into(),
        os: "Ubuntu 24.04.1 LTS".into(),
        host_model: "PowerEdge R650".into(),
        ..FetchSnapshot::default()
    });
    p.last_upgrade.push("Setting up libssl3:amd64".to_string());
    p
}

fn with_cpu_mem(cpu: f64, mem_pct: u64) -> Panel {
    let mut p = loaded_panel("192.0.2.5", Mode::Monitor);
    if let Some(Payload::Monitor(snap)) = &mut p.last_monitor {
        snap.cpu_pct = Some(cpu);
        snap.mem = Usage::new(100, mem_pct);
    }
    p
}

#[test]
fn unhealthy_matches_a_host_over_a_default_alert_threshold_only() {
    assert!(!with_cpu_mem(10.0, 40).matches_filter("unhealthy"));
    assert!(
        with_cpu_mem(95.0, 40).matches_filter("unhealthy"),
        "cpu 95 >= 80"
    );
    assert!(
        with_cpu_mem(10.0, 90).matches_filter("UNHEALTHY"),
        "mem 90 >= 85"
    );
    let mut blind = with_cpu_mem(95.0, 40);
    blind.last_monitor = None;
    assert!(
        !blind.matches_filter("unhealthy"),
        "no snapshot, no verdict"
    );
}

#[test]
fn ip_matches_the_configured_host_address() {
    let p = with_cpu_mem(10.0, 40);
    assert!(p.matches_filter("ip:192.0.2"));
    assert!(!p.matches_filter("ip:198.51"));
    assert!(
        !p.matches_filter("ip:"),
        "an empty address is not a wildcard"
    );
}

#[test]
fn image_matches_a_container_image() {
    let p = loaded_panel("web-01", Mode::Monitor);
    assert!(p.matches_filter("image:redis"));
    assert!(p.matches_filter("image: registry.example.com"));
    assert!(!p.matches_filter("image:mysql"));
    let mut bare = loaded_panel("web-01", Mode::Monitor);
    bare.last_docker = None;
    assert!(!bare.matches_filter("image:redis"));
}

#[test]
fn a_figure_not_read_matches_no_comparison() {
    let mut p = with_cpu_mem(10.0, 40);
    if let Some(Payload::Monitor(snap)) = &mut p.last_monitor {
        snap.cpu_pct = None;
        snap.mem = Usage::default();
    }
    for q in ["cpu<50", "cpu<=0", "cpu>=0", "mem<50", "mem<=0", "mem>=0"] {
        assert!(!p.matches_filter(q), "{q}");
    }
}

#[test]
fn cpu_and_mem_comparisons_read_the_snapshot() {
    let p = with_cpu_mem(50.0, 40);
    for (q, want) in [
        ("cpu>49", true),
        ("cpu>50", false),
        ("cpu>=50", true),
        ("cpu>=51", false),
        ("cpu<51", true),
        ("cpu<50", false),
        ("cpu<=50", true),
        ("cpu<=49", false),
        ("mem>39", true),
        ("mem>40", false),
        ("mem>=40", true),
        ("mem<41", true),
        ("mem<40", false),
        ("mem<=40", true),
        ("cpu>abc", false),
    ] {
        assert_eq!(p.matches_filter(q), want, "{q}");
    }
    let mut blind = with_cpu_mem(50.0, 40);
    blind.last_monitor = None;
    assert!(!blind.matches_filter("cpu>1"));
}

#[test]
fn a_slashed_query_is_a_regex_over_what_the_view_shows() {
    let monitor = loaded_panel("web-01", Mode::Monitor);
    assert!(monitor.matches_filter("/^web-\\d+$/"), "host");
    assert!(monitor.matches_filter("/^post.res$/"), "a process");
    assert!(
        !monitor.matches_filter("/^billing/"),
        "docker is not on screen"
    );
    assert!(loaded_panel("web-01", Mode::Docker).matches_filter("/^billing-a.i$/"));
    assert!(loaded_panel("web-01", Mode::Fetch).matches_filter("/r6[0-9]0/"));
    assert!(loaded_panel("web-01", Mode::Upgrade).matches_filter("/libssl\\d/"));
    assert!(!loaded_panel("web-01", Mode::Ops).matches_filter("/^nothing-here$/"));
    // Not a regex: falls back to the plain substring match.
    assert!(!monitor.matches_filter("/[/"));
}

#[test]
fn a_regex_ignores_case_without_changing_its_escapes() {
    let fetch = loaded_panel("web-01", Mode::Fetch);
    // The card prints "PowerEdge R650"; `/` is case-blind everywhere else.
    assert!(fetch.matches_filter("/PowerEdge/"));
    assert!(fetch.matches_filter("/poweredge r\\d+/"));
    // `\D` is "not a digit"; lowercasing the pattern turned it into `\d`.
    assert!(!loaded_panel("web-01", Mode::Ops).matches_filter("/^web-\\D/"));
    assert!(loaded_panel("web-ab", Mode::Ops).matches_filter("/^web-\\D/"));
}
