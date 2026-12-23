//! The operator's verdict on how an upgrade ended, case by case.

use super::*;

fn host() -> Server {
    Server {
        host: "web-01".into(),
        ..Server::blank(crate::config::Origin::Servers)
    }
}

fn said(report: &Report) -> (String, bool) {
    let o = verdict(&host(), report);
    (o.note, o.success)
}

#[test]
fn a_stalled_session_is_lost_contact_not_a_failed_command() {
    let (note, ok) = said(&Report {
        stalled: true,
        exit: Some((0, false)),
        ..Report::default()
    });
    assert!(!ok);
    assert!(
        note.contains("lost contact with web-01 mid-upgrade"),
        "{note}"
    );
}

#[test]
fn a_host_with_no_agent_names_its_architecture() {
    let (note, ok) = said(&Report {
        need_agent: Some("riscv64".into()),
        ..Report::default()
    });
    assert!(!ok);
    assert!(
        note.contains("no agent could be installed on web-01 for riscv64"),
        "{note}"
    );
}

#[test]
fn no_exit_names_what_the_session_said_or_that_it_closed() {
    let (note, ok) = said(&Report {
        preamble: Some("bash: /etc/profile: syntax error".into()),
        ..Report::default()
    });
    assert!(!ok);
    assert!(
        note.contains("never reported finishing \u{2014} bash: /etc/profile"),
        "{note}"
    );
    let (note, _) = said(&Report::default());
    assert!(note.contains("the session to web-01 closed"), "{note}");
}

#[test]
fn an_exit_code_is_read_as_done_a_signal_or_a_failed_command() {
    let at = |code, signalled| {
        said(&Report {
            exit: Some((code, signalled)),
            ..Report::default()
        })
    };
    assert!(at(0, false).1, "0 is done");
    assert!(at(9, true).0.contains("killed by a signal (exit 9)"));
    assert!(at(137, false).0.contains("killed by signal 9 (exit 137)"));
    assert!(at(200, false)
        .0
        .contains("exited 200 \u{2014} host reachable"));
    assert!(!at(1, false).1);
}
