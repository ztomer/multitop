//! Views with a figure, or a whole container list, that could not be read, each
//! fed to the app as the packet an agent would send.

use super::{base, snapshot, App, Mode};
use multitop::app::Msg;
use multitop_agent::docker::Row;
use multitop_agent::fmt::{fmt_size, NOT_MEASURED};
use multitop_agent::proc::Usage;
use multitop_agent::proto::Payload;

/// Two hosts in `mode`, each after `payload` of its name arrived.
fn receive(term: (u16, u16), mode: Mode, payload: impl Fn(String) -> Payload) -> App {
    let mut app = base(2, term);
    let dims = multitop::ui::agent_dims(
        ratatui::layout::Size {
            width: term.0,
            height: term.1,
        },
        app.panels.len(),
    );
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
