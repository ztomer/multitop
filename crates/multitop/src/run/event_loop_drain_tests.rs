//! `drain_messages`: what one select poll applies, and where it stops.

use super::drain_messages;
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
