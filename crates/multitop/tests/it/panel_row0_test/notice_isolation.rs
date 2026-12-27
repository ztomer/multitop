use super::*;
use multitop::notices::{Level, Topic};

/// A notice is drawn wherever the user is, not where they were when it arrived.
///
/// A pane was once chosen for it when it was written, from the view of that
/// moment, and the Upgrade view drew none: pressing `u` erased every startup
/// notice.
///
/// Asserted across every view a key can reach, rather than at the one site.

#[test]
fn a_notice_survives_every_view_switch() {
    const NOTICE: &str = "config: upgrade_history_lines = 0 would leave the Upgrade \
                          pane with nothing to show; using 50 instead.";
    let _keychain = isolate_keychain();
    let mut app = multitop::app::App::new(vec![multitop::config::Server {
        name: None,
        host: "web-01".to_string(),
        port: 22,
        user: "admin".to_string(),
        upgrade_cmd: Some("apt upgrade".to_string()),
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    }]);
    app.say_of_host(0, Topic::HistoryLines, Level::Warning, NOTICE.to_string());

    // The notice's own distinguishing tail: the head of it survived the bug,
    // because the bug was about which pane is drawn, not about truncation.
    for view in ["monitor", "upgrade", "fetch", "docker", "back to monitor"] {
        match view {
            "upgrade" => {
                let _ = app.enter_upgrade_view();
            }
            "fetch" => drop(app.toggle_fetch((80, 24))),
            "docker" => drop(app.toggle_docker((80, 24))),
            "back to monitor" => drop(app.switch_stats()),
            _ => {}
        }
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(70, 14)).unwrap();
        term.draw(|f| multitop::ui::draw(f, &mut app)).unwrap();
        let buf = term.backend().buffer();
        let cols = buf.area.width as usize;
        let rows: Vec<String> = buf
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect::<Vec<_>>()
            .chunks(cols)
            .map(<[&str]>::concat)
            .collect();
        assert!(
            rows.iter().any(|r| r.contains("using 50 instead")),
            "the {view} view dropped a notice the user has to act on:\n{}",
            rows.join("\n")
        );
    }
}

/// Notices must never take the pane away from what they are about.
///
/// A pane's cost is in wrapped rows, and at forty columns one notice is four of
/// them: four notices were sixteen rows in a pane of eleven, and not one row of
/// the machine was on screen. Half the pane at most, and what is held back is
/// counted, under the sign of the most serious.
#[test]
fn notices_never_take_the_pane_from_the_host() {
    let _keychain = isolate_keychain();
    for rows in [12, 31] {
        let mut app = one_host();
        four_errors(&mut app);
        app.panels[0].show_frame(vec![
            String::new(),
            " cpu   12%  mem  41%".to_string(),
            " load  0.4 0.3 0.2".to_string(),
            " disk  61% of 500G".to_string(),
            " up    31 days".to_string(),
        ]);
        let screen = screen(&mut app, 40, rows);
        for figure in ["cpu", "load", "disk", "up "] {
            assert!(screen.contains(figure), "{figure} at {rows}:\n{screen}");
        }
        assert!(
            screen.contains("\u{2717} notice 3"),
            "the newest:\n{screen}"
        );
        let held = if rows == 12 {
            "3 more notices"
        } else {
            "1 more notice"
        };
        assert!(
            screen.contains(&format!("\u{2717} {held}  [N] read")),
            "{screen}"
        );
        assert!(!screen.contains("notice 0"), "held and shown:\n{screen}");
    }
}

/// The log is what the Upgrade pane is for, and what its pane holds back is in
/// the list behind `N`.
#[test]
fn a_held_notice_is_counted_over_a_live_log_and_read_in_the_list() {
    let _keychain = isolate_keychain();
    let mut app = one_host();
    four_errors(&mut app);
    app.enter_upgrade_view();
    for i in 0..30 {
        app.panels[0].last_upgrade.push(format!("log line {i}"));
    }
    let at_rest = screen(&mut app, 40, 31);
    assert!(at_rest.contains("1 more notice"), "{at_rest}");
    assert!(!at_rest.contains("notice 0"), "{at_rest}");
    assert!(at_rest.matches("log line").count() >= 8, "{at_rest}");

    app.overlay = multitop::app::Overlay::Notices { top: 0 };
    let list = screen(&mut app, 40, 31);
    for n in 0..4 {
        assert!(list.contains(&format!("notice {n}")), "{n}:\n{list}");
    }
}

fn one_host() -> multitop::app::App {
    multitop::app::App::new(vec![multitop::config::Server {
        host: "web-01".to_string(),
        user: "admin".to_string(),
        upgrade_cmd: Some("apt upgrade".to_string()),
        ..multitop::config::Server::blank(multitop::config::Origin::Servers)
    }])
}

/// Four errors on four matters, each four rows at forty columns.
fn four_errors(app: &mut multitop::app::App) {
    let topics = [
        Topic::StateLoad,
        Topic::StateSave,
        Topic::VaultSeed,
        Topic::Import,
    ];
    for (n, topic) in topics.into_iter().enumerate() {
        let text = format!(
            "notice {n}: could not save upgrade state (Permission denied (os error 13)) \
             -- an interrupted run will not be detectable after a restart."
        );
        app.say_of_host(0, topic, Level::Error, text);
    }
}

fn screen(app: &mut multitop::app::App, cols: u16, rows: u16) -> String {
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(cols, rows)).unwrap();
    term.draw(|f| multitop::ui::draw(f, app)).unwrap();
    let cells = term.backend().buffer().content();
    let symbols: Vec<&str> = cells.iter().map(ratatui::buffer::Cell::symbol).collect();
    let rows: Vec<String> = symbols
        .chunks(usize::from(cols))
        .map(<[&str]>::concat)
        .collect();
    rows.join("\n")
}
