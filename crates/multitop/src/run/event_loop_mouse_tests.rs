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

/// The wheel moves the open list of notices, not the pane behind it, and a
/// click there chooses no host. Under the panels, the notices are no pane.
#[test]
fn the_mouse_over_the_notices_reaches_no_pane() {
    use crate::app::Overlay;
    use crate::notices::{About, Level, Topic};
    let mut app = app();
    let size = Some((80, 24));
    app.say(About::App, Topic::StateSave, Level::Error, "not saved");
    let click = MouseEventKind::Down(MouseButton::Left);
    assert!(!handle_mouse(&mut app, at(click, 1, 22), size));
    assert!(handle_mouse(&mut app, at(click, 1, 21), size));
    assert_eq!(app.selected_panel, 1);

    app.overlay = Overlay::Notices { top: 0 };
    assert!(!handle_mouse(&mut app, at(click, 1, 1), size));
    assert_eq!(app.selected_panel, 1);
    for (kind, top) in [
        (MouseEventKind::ScrollDown, 3),
        (MouseEventKind::ScrollUp, 0),
    ] {
        assert!(handle_mouse(&mut app, at(kind, 1, 1), size));
        assert_eq!(app.overlay, Overlay::Notices { top });
    }
}
