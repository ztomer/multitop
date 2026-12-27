//! Views with a figure, or a whole container list, that could not be read, each
//! fed to the app as the packet an agent would send.

use super::{base, snapshot, App, Mode};
use multitop::app::Msg;
use multitop::history::INTERVAL;
use multitop_agent::docker::Row;
use multitop_agent::fmt::{fmt_size, NOT_MEASURED};
use multitop_agent::proc::Usage;
use multitop_agent::proto::Payload;
use std::time::SystemTime;

fn dims(term: (u16, u16), panels: usize) -> (u16, u16) {
    let (width, height) = term;
    multitop::ui::agent_dims(ratatui::layout::Size { width, height }, panels)
}

/// Two hosts in `mode`, each after `payload` of its name arrived.
fn receive(term: (u16, u16), mode: Mode, payload: impl Fn(String) -> Payload) -> App {
    let mut app = base(2, term);
    let dims = dims(term, app.panels.len());
    for panel in 0..app.panels.len() {
        app.panels[panel].mode = mode;
        app.apply(Msg::Packet {
            panel,
            gen: app.panels[panel].gen,
            epoch: app.panels_epoch,
            payload: payload(app.panels[panel].server.host.clone()),
            dims,
        });
    }
    app
}

/// Four containers, one whose stats were not answered.
pub fn docker(term: (u16, u16)) -> App {
    receive(term, Mode::Docker, |host| Payload::Docker {
        host,
        rows: [
            ("postgres-16", "Up 6 days", Some(41.2), Some(2355)),
            ("redis", "Up 6 days", Some(0.0), Some(88)),
            ("backup", "Up 2 seconds", None, None),
            ("nginx-proxy", "Up 2 hours", Some(0.4), Some(32)),
        ]
        .map(
            |(name, status, cpu, mib): (&str, &str, Option<f64>, Option<u64>)| Row {
                name: name.into(),
                status: status.into(),
                image: name.into(),
                cpu: cpu.map_or_else(|| NOT_MEASURED.into(), |pct| format!("{pct:.1}%")),
                cpu_pct: cpu,
                mem: mib.map_or_else(
                    || NOT_MEASURED.into(),
                    |mib| format!("{}/8.0GiB", fmt_size(mib << 20)),
                ),
                mem_bytes: mib.map(|mib| mib << 20),
            },
        )
        .into(),
    })
}

pub fn docker_list(term: (u16, u16)) -> App {
    receive(term, Mode::Docker, |host| Payload::DockerUnread {
        host,
        why: "docker timed out".into(),
    })
}

/// A host whose memory was not read, with one core that was not either.
pub fn stats(term: (u16, u16)) -> App {
    receive(term, Mode::Monitor, |host| {
        let mut snap = snapshot(&host, 23.0);
        snap.mem = Usage::default();
        snap.cores[2].1 = None;
        Payload::Monitor(snap)
    })
}

/// A processor with one sensor for all its cores, as every Mac is.
pub fn package_temperature(term: (u16, u16)) -> App {
    receive(term, Mode::Monitor, |host| {
        let mut snap = snapshot(&host, 23.0);
        for core in &mut snap.cores {
            core.2 = None;
        }
        snap.cpu_temp = Some(64.0);
        Payload::Monitor(snap)
    })
}

/// A busy host, forty seconds without a link, and then an idle one whose
/// memory was not read for a while. The second host is still not back.
pub fn gap(term: (u16, u16), mode: Mode) -> App {
    let mut app = base(2, term);
    let second = |n: u32| SystemTime::UNIX_EPOCH + INTERVAL * n;
    app.clock = || SystemTime::UNIX_EPOCH + INTERVAL * 99;
    for n in (0..40).chain(60..100) {
        let wave = f64::from(n % 14);
        let mut snap = snapshot("h", if n < 40 { wave.mul_add(4.0, 38.0) } else { 0.0 });
        if n >= 60 {
            (snap.rx_rate, snap.tx_rate) = (0.0, 0.0);
            snap.mem = Usage::new(100, 12);
        } else if n > 25 {
            snap.disk = Usage::new(100, 95);
        }
        if (80..90).contains(&n) {
            snap.mem = Usage::default();
        }
        app.panels[0].history.record(&snap, second(n));
        if n < 80 {
            app.panels[1].history.record(&snap, second(n));
        }
    }
    let dims = dims(term, app.panels.len());
    match mode {
        Mode::Alerts => app.toggle_alerts(dims),
        _ => app.toggle_graphs(dims),
    };
    app
}
