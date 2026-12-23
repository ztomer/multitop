//! What the monitor task says about a host reaches the screen.

use super::frame;
use crate::config::Server;
use crate::fmt::error_line;

fn screen_after(line: String, cols: u16) -> String {
    let mut app = crate::app::App::new(vec![Server {
        name: None,
        host: "198.51.100.7".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: None,
        custom_command: None,
        mcp: None,
        origin: crate::config::Origin::Servers,
    }]);
    app.apply(frame(0, app.panels_epoch, line));
    let mut term =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(cols, 12)).expect("terminal");
    term.draw(|f| crate::ui::draw(f, &mut app)).expect("draw");
    term.backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

/// A host that cannot be reached says why, at every width the panel is drawn.
///
/// Every line the monitor task sends -- the connect error, `Connection to
/// <host> closed`, the version-mismatch and agent-replacement lines, the
/// connect progress notes -- is a one-line body, and `ui::draw` writes the
/// host banner over row 0. Sent as a one-row frame, the line was eaten whole:
/// driven in tmux against unreachable hosts, each panel showed
/// `connecting...` for ten seconds and then an empty box, at every width from
/// 160 to 45 columns.
#[test]
fn a_host_that_cannot_be_reached_says_why() {
    let _g = crate::password_store::lock_for_test();
    crate::password_store::enable_mock_store();
    crate::password_store::clear_mock_store();
    for cols in [160u16, 80, 45] {
        let screen = screen_after(error_line("Connection timed out"), cols);
        assert!(
            screen.contains("Connection timed out"),
            "{cols} columns: the reason never reached the screen:\n{screen}"
        );
    }
}

/// The screen as rows of text, the pane's border and padding trimmed, so a
/// sentence wrapped over several rows can be read back as one.
fn pane_text(screen: &str, cols: u16) -> String {
    let chars: Vec<char> = screen.chars().collect();
    chars
        .chunks(usize::from(cols))
        .map(|row| {
            row.iter()
                .collect::<String>()
                .trim_matches(|c: char| c.is_whitespace() || "\u{2502}\u{2503}".contains(c))
                .to_string()
        })
        .filter(|row| !row.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A reason wider than the pane wraps inside it rather than losing its end.
///
/// At 45 columns `ssh: connect to host ... Operation timed out` was cut at the
/// pane's right edge (MON.PANELERRWRAP, found by MON.RESIZECHECK), and the
/// part that fell off -- what actually went wrong -- is the part the user
/// needs.
#[test]
fn a_long_reason_wraps_inside_a_narrow_panel() {
    let _g = crate::password_store::lock_for_test();
    crate::password_store::enable_mock_store();
    crate::password_store::clear_mock_store();
    let reason = "ssh: connect to host 198.51.100.7 port 22: Operation timed out";
    let cols = 45u16;
    let screen = screen_after(error_line(reason), cols);
    let text = pane_text(&screen, cols);
    assert!(
        text.contains(reason),
        "{cols} columns: the reason was cut, not wrapped:\n{}",
        screen
            .chars()
            .collect::<Vec<_>>()
            .chunks(usize::from(cols))
            .map(|r| r.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    );
}
