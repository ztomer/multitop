//! A figure that was not taken, and a container list that could not be read: on
//! the wire and in the Docker view.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

use multitop_agent::color::{strip_ansi, ANSI};
use multitop_agent::docker::{render, render_unread, Row};
use multitop_agent::fmt::NOT_MEASURED;
use multitop_agent::palette_view::PaletteView;
use multitop_agent::proc::Usage;
use multitop_agent::proto::{decode_packet, encode_packet, Payload};
use multitop_agent::render::Snapshot;
use multitop_agent::SortBy;

fn pal() -> PaletteView {
    PaletteView::for_theme(&ANSI)
}

fn row(name: &str, cpu: f64) -> Row {
    Row {
        name: name.into(),
        status: "Up".into(),
        image: "nginx:latest".into(),
        cpu: format!("{cpu:.1}%"),
        cpu_pct: Some(cpu),
        mem: "1.0MiB/1.0GiB".into(),
        mem_bytes: Some(1024 * 1024),
    }
}

/// A row whose figures were not taken.
fn row_not_measured(name: &str) -> Row {
    Row {
        cpu: NOT_MEASURED.into(),
        cpu_pct: None,
        mem: NOT_MEASURED.into(),
        mem_bytes: None,
        ..row(name, 0.0)
    }
}

/// `payload` as sent by an agent whose protocol is `version`.
fn sent_by(version: u8, payload: &Payload) -> Option<Payload> {
    let mut packet = encode_packet(payload);
    packet[4] = version;
    decode_packet(&packet)
}

#[test]
fn a_list_not_read_says_why_and_never_no_containers() {
    let out = render_unread("h", 38, "docker timed out", &pal());
    assert_eq!(out.len(), 2);
    assert!(out[0].contains('\u{ff48}'), "the host header stays");
    let line = strip_ansi(&out[1]);
    assert_eq!(line, " Containers not read: docker timed out");
    assert!(line.chars().count() <= 38, "a pane of a 40 column terminal");
}

/// A row whose figures were not taken, above two whose were.
fn unread_among_read() -> Vec<Row> {
    vec![
        row_not_measured("ghost"),
        row("idle", 0.0),
        row("busy", 9.0),
    ]
}

#[test]
fn a_row_not_measured_sorts_behind_a_measured_zero() {
    for sort in [SortBy::Cpu, SortBy::Mem] {
        let out = render("h", 80, 0, &unread_among_read(), &pal(), sort);
        let at = |name: &str| out.iter().position(|l| l.contains(name)).unwrap();
        assert!(at("ghost") > at("idle"), "{sort:?}: {out:?}");
        assert!(at("ghost") > at("busy"), "{sort:?}: {out:?}");
    }
}

#[test]
fn a_figure_not_measured_takes_the_muted_colour() {
    let view = pal();
    let out = render("h", 80, 0, &unread_among_read(), &view, SortBy::Cpu);
    let line = out.iter().find(|l| l.contains("ghost")).unwrap();
    let muted = format!("{}{NOT_MEASURED} ", view.muted());
    assert_eq!(line.matches(&muted).count(), 2, "CPU and MEM: {line:?}");
}

#[test]
fn a_figure_not_measured_is_still_none_on_the_other_side() {
    let snap = Snapshot {
        cpu_pct: None,
        cores: vec![(0, None, Some(48.0)), (1, Some(0.0), None)],
        mem: Usage::default(),
        disk: Usage::new(100, 10),
        ..Snapshot::default()
    };
    let Payload::Monitor(got) = decode_packet(&encode_packet(&Payload::Monitor(snap))).unwrap()
    else {
        panic!("wrong payload kind");
    };
    assert_eq!(got.cpu_pct, None);
    assert_eq!(got.cores, vec![(0, None, Some(48.0)), (1, Some(0.0), None)]);
    assert_eq!(got.mem.pct, None);
    assert_eq!(got.disk.pct, Some(10.0));

    let docker = Payload::Docker {
        host: "h".into(),
        rows: vec![row_not_measured("web"), row("idle", 0.0)],
    };
    assert_eq!(decode_packet(&encode_packet(&docker)), Some(docker));
}

/// The percent stands behind the header and the two empty strings.
#[test]
fn a_percent_that_is_no_number_is_not_a_reading() {
    for raw in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5] {
        let mut packet = encode_packet(&Payload::Monitor(Snapshot::default()));
        packet[12..16].copy_from_slice(&raw.to_le_bytes());
        let Payload::Monitor(got) = decode_packet(&packet).unwrap() else {
            panic!("wrong payload kind");
        };
        assert_eq!(got.cpu_pct, None, "{raw}");
    }
}

fn unread() -> Payload {
    Payload::DockerUnread {
        host: "web-01".into(),
        why: "access denied".into(),
    }
}

#[test]
fn a_list_not_read_travels_with_its_reason() {
    assert_eq!(decode_packet(&encode_packet(&unread())), Some(unread()));
}

#[test]
fn a_reason_is_read_only_from_the_version_that_sends_one() {
    let empty = Payload::Docker {
        host: "web-01".into(),
        rows: vec![],
    };
    assert_eq!(sent_by(5, &unread()), Some(empty.clone()));
    assert_eq!(sent_by(6, &unread()), Some(unread()));

    // An empty reason is a list that was read: what a later version writes
    // when it has a field to put behind the reason.
    let read = Payload::DockerUnread {
        host: "web-01".into(),
        why: String::new(),
    };
    assert_eq!(decode_packet(&encode_packet(&read)), Some(empty.clone()));

    // Bytes behind the declared length belong to the next packet.
    let mut two = encode_packet(&empty);
    two.extend(encode_packet(&unread()));
    assert_eq!(decode_packet(&two), Some(empty));
}

#[test]
fn a_version_5_docker_packet_still_decodes() {
    let docker = Payload::Docker {
        host: "web-01".into(),
        rows: vec![row("web", 12.5)],
    };
    assert_eq!(sent_by(5, &docker), Some(docker));
}
