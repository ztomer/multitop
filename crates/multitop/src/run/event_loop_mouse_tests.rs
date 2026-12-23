//! `handle_mouse`: which events repaint and which are ignored.

use super::handle_mouse;
use crate::app::App;
use crate::config::Server;
use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

fn at(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn app() -> App {
    let server = |h: &str| Server {
        host: h.to_string(),
        ..Server::blank(crate::config::Origin::Servers)
    };
    App::new(vec![server("a"), server("b")])
}

/// Motion, a right click, an unknown size and a point on no pane change
/// nothing; the wheel over a pane is a change.
#[test]
fn only_a_click_or_the_wheel_over_a_pane_changes_the_screen() {
    let mut app = app();
    let size = Some((80, 24));
    assert!(!handle_mouse(
        &mut app,
        at(MouseEventKind::Moved, 1, 1),
        size
    ));
    assert!(!handle_mouse(
        &mut app,
        at(MouseEventKind::Down(MouseButton::Right), 1, 1),
        size
    ));
    assert!(!handle_mouse(
        &mut app,
        at(MouseEventKind::ScrollUp, 1, 1),
        None
    ));
    assert!(!handle_mouse(
        &mut app,
        at(MouseEventKind::ScrollUp, 500, 500),
        size
    ));
    assert!(handle_mouse(
        &mut app,
        at(MouseEventKind::ScrollDown, 1, 1),
        size
    ));
    assert!(handle_mouse(
        &mut app,
        at(MouseEventKind::ScrollUp, 1, 1),
        size
    ));
}
