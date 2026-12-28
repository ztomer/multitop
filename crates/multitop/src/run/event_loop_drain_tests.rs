//! `drain_messages`: what one select poll applies, and where it stops.

use super::{drain_messages, refit_to_notices, AgentDims, Size};
use crate::app::App;
use crate::app::Msg;
use crate::config::Server;
use crate::run::Tasks;

fn status(app: &App, text: &str) -> Msg {
    Msg::Status {
        panel: 0,
        gen: app.panels[0].gen,
        text: text.to_string(),
    }
}

/// Every queued message up to the budget is applied in the one poll, and the
/// rest wait for the next, so a flooding producer cannot starve key events.
#[test]
fn a_poll_drains_up_to_its_budget_and_leaves_the_rest() {
    let mut app = App::new(vec![Server {
        host: "a".to_string(),
        ..Server::blank(crate::config::Origin::Servers)
    }]);
    let dir = tempfile::tempdir().expect("temp dir");
    let diag = crate::diag::Diag::new(dir.path().to_path_buf());
    let tasks = Tasks::new(1);
    let budget = crate::consts::MSG_DRAIN_BUDGET;
    let (tx, mut rx) = tokio::sync::mpsc::channel(budget + 8);
    for i in 0..budget + 3 {
        tx.try_send(status(&app, &format!("queued {i}")))
            .expect("room in the channel");
    }
    let first = status(&app, "first");

    assert!(drain_messages(&mut app, first, &mut rx, &diag, &tasks));
    assert_eq!(
        rx.len(),
        3,
        "the budget's worth applied, the rest left queued"
    );
}

/// A notice that a message brought takes its rows from the panels at once, and
/// one that takes none asks for nothing. Without a size there is nothing to fit.
#[test]
fn a_notice_from_a_message_refits_the_panels() {
    use crate::notices::{About, Level, Topic};
    let mut app = App::new(vec![Server {
        host: "a".to_string(),
        ..Server::blank(crate::config::Origin::Servers)
    }]);
    let started = |size: std::io::Result<Size>, app: &App| {
        let (tx, _rx) = tokio::sync::watch::channel((0, 0));
        let at = super::grid(app, size.as_ref().copied().unwrap_or_default());
        AgentDims::new(tx, &size, at)
    };
    let mut known = started(Ok(Size::new(80, 24)), &app);
    let mut unknown = started(Err(std::io::Error::other("no ioctl")), &app);
    assert!(!refit_to_notices(&mut known, &mut app));
    let before = known.current();

    app.say(About::App, Topic::Banner, Level::Warning, "wide");
    assert!(!refit_to_notices(&mut unknown, &mut app));
    assert!(refit_to_notices(&mut known, &mut app));
    assert_eq!(known.current(), (before.0, before.1 - 1));
    assert!(!refit_to_notices(&mut known, &mut app));
}
