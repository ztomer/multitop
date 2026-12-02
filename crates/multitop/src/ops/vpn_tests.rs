//! The tunnel section: the single-tunnel answer an older server gives, a
//! section that did not arrive, and what `/` finds in a machine's sections.

use serde_json::json;

use super::machine_tests::{egress_answer, frame, snapshot};
use super::*;

/// `/` finds a machine by what its sections show: the tunnel, its verdict
/// and the instance declaring it, each mount, each declared instance.
#[test]
fn the_machines_sections_are_searchable() {
    let s = snapshot();
    let terms = s.terms();
    for want in [
        "solver-vpn",
        "confirmed",
        "solver",
        "/pool0",
        "storage-server",
    ] {
        assert!(terms.contains(&want), "{want} not in {terms:?}");
    }
}

/// A server not yet reworked for the machine model answers one tunnel under
/// the shorter names: it is read, with no instance, and an answer with no
/// tunnel at all reads as none rather than as a blank row.
#[test]
fn the_single_tunnel_answer_is_one_tunnel_with_no_instance() {
    let mut old = egress_answer();
    old.as_object_mut().unwrap().remove("tunnels");
    let e = parse_egress(&old).unwrap();
    assert_eq!(e.tunnels.len(), 1, "{:?}", e.tunnels);
    let t = &e.tunnels[0];
    assert_eq!(
        (
            t.instance.as_deref(),
            t.container.as_str(),
            t.country.as_deref()
        ),
        (None, "solver-vpn", Some("CH"))
    );
    assert_eq!(t.leak.as_str(), "confirmed");
    let none = parse_egress(&json!({"egress": "CH"})).unwrap();
    assert_eq!(none.tunnels.len(), 0, "{:?}", none.tunnels);
    let unknown = parse_egress(&json!({"tunnel": "vpn", "leak": "maybe"}));
    assert!(
        unknown.is_err(),
        "an unknown verdict is refused: {unknown:?}"
    );
}

/// A tunnel section that did not arrive says how, in the warning tone; one
/// that arrived empty says there is no tunnel, in the server's words when it
/// gave some; and the tunnel is drawn even when the containers that would
/// name its stack did not arrive.
#[test]
fn a_tunnel_section_that_is_not_a_tunnel_says_what_it_is() {
    let mut s = snapshot();
    s.vpn = Part::Failed("refused".into());
    assert!(frame(&s)
        .iter()
        .any(|l| l.contains("vpn") && l.ends_with("failed: refused")));
    s.vpn = Part::Unknown("no answer".into());
    assert!(frame(&s)
        .iter()
        .any(|l| l.contains("vpn") && l.ends_with("unknown: no answer")));
    s.vpn = Part::Ready(parse_egress(&json!({})).unwrap());
    assert!(frame(&s)
        .iter()
        .any(|l| l.contains("vpn") && l.ends_with("no tunnel on this machine")));
    s.vpn = Part::Ready(parse_egress(&json!({"egress": "direct, by design"})).unwrap());
    assert!(frame(&s)
        .iter()
        .any(|l| l.contains("vpn") && l.ends_with("direct, by design")));
    s.vpn = Part::Ready(parse_egress(&egress_answer()).unwrap());
    s.containers = Part::Unknown("no answer".into());
    let f = frame(&s);
    assert!(
        f.iter()
            .any(|l| l.contains("vpn") && l.contains("1 tunnel")),
        "{f:?}"
    );
}

/// A tunnel whose verdict is a disagreement or unverifiable is unsettled,
/// not a fault and not fine; the card's units say whole gigabytes under a
/// terabyte and above ten gigabytes of memory; a load that is no number is
/// no load.
#[test]
fn the_cards_words_for_a_verdict_a_size_and_a_load() {
    for leak in [Leak::Disagreement, Leak::Unverified] {
        let t = Tunnel {
            instance: None,
            container: "vpn".into(),
            country: None,
            leak,
        };
        assert!(matches!(t.severity(), Severity::Unsettled), "{leak:?}");
    }
    assert_eq!(amount(512 * 1024 * 1024 * 1024), "512 GB");
    assert_eq!(memory_amount(32 * 1024 * 1024), "32 GB");
    assert_eq!(load_milli(f64::NAN), 0);
    assert_eq!(load_milli(-1.0), 0);
}
