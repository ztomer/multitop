//! Which task each panel's slot holds after a restart: a custom panel its
//! command, any other panel its monitor, and nothing of the slot's last panel.
//!
//! Nothing here runs a command: a task is judged by its slot and its id before
//! the runtime gets to poll it, and every new one is stopped first.

use std::sync::Arc;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{Id, JoinHandle};

use super::start_panels;
use crate::app::{App, Mode, Msg};
use crate::config::{CustomCommand, Server};
use crate::run::Tasks;

type Dims = Arc<watch::Receiver<(u16, u16)>>;

fn host(name: &str) -> Server {
    Server {
        host: name.to_string(),
        ..Server::blank(crate::config::Origin::Servers)
    }
}

fn custom(name: &str) -> Server {
    Server {
        custom_command: Some(CustomCommand {
            line: "nvidia-smi".to_string(),
            every: Duration::from_secs(5),
        }),
        ..host(name)
    }
}

/// The loop as it starts: two hosts, a custom panel, a host.
fn started() -> (App, Tasks, Dims, mpsc::Sender<Msg>) {
    let mut app = App::new(vec![host("a"), host("b"), custom("gpu"), host("c")]);
    let mut tasks = Tasks::new(app.panels.len());
    let dims: Dims = Arc::new(watch::channel((80, 24)).1);
    let tx = mpsc::channel(8).0;
    start_panels(&mut app, &mut tasks, &dims, &tx);
    (app, tasks, dims, tx)
}

/// Every slot of `kind`: the id of the task it holds.
fn ids(kind: &[Option<JoinHandle<()>>]) -> Vec<Option<Id>> {
    kind.iter()
        .map(|h| h.as_ref().map(JoinHandle::id))
        .collect()
}

fn held(kind: &[Option<JoinHandle<()>>]) -> Vec<bool> {
    kind.iter().map(Option::is_some).collect()
}

/// A task that runs until it is stopped, and the receiver that hears it end.
fn endless() -> (JoinHandle<()>, oneshot::Receiver<()>) {
    let (alive, ended) = oneshot::channel();
    let task = tokio::spawn(async move {
        let _alive = alive;
        std::future::pending::<()>().await;
    });
    (task, ended)
}

/// Deleting `b` moves the custom panel into its slot and `c` into the custom
/// panel's. Each slot runs what its new panel needs and nothing of the old one.
#[tokio::test]
async fn an_edited_list_starts_each_panel_as_the_first_start_does() {
    let (mut app, mut tasks, dims, tx) = started();
    assert_eq!(held(&tasks.monitors), [true, true, false, true]);
    assert_eq!(held(&tasks.aux), [false, false, true, false]);
    // What each slot held, as tasks that say when they end.
    let mut ended = Vec::new();
    for slot in 0..4 {
        let (monitor, gone) = endless();
        if let Some(first) = tasks.monitors[slot].replace(monitor) {
            first.abort();
        }
        ended.push(("monitor", slot, gone));
        let (aux, gone) = endless();
        tasks.set_aux(slot, aux);
        ended.push(("aux", slot, gone));
    }

    app.replace_panels(vec![host("a"), custom("gpu"), host("c")]);
    start_panels(&mut app, &mut tasks, &dims, &tx);

    assert_eq!(held(&tasks.monitors), [true, false, true], "monitors");
    assert_eq!(held(&tasks.aux), [false, true, false], "custom commands");
    assert_eq!(app.panels[1].mode, Mode::Fetch, "the card is on screen");
    tasks.abort_all(&mut app);
    tokio::task::yield_now().await;
    for (kind, slot, mut gone) in ended {
        assert_eq!(
            gone.try_recv(),
            Err(oneshot::error::TryRecvError::Closed),
            "the old {kind} task of slot {slot} still runs"
        );
    }
}

/// A sort is a question for the agents: the custom panel's command goes on
/// undisturbed, and so does a view another panel has open.
#[tokio::test]
async fn a_sort_change_restarts_the_monitors_and_no_custom_panel() {
    let (mut app, mut tasks, dims, tx) = started();
    let (fetch, _gone) = endless();
    tasks.set_aux(0, fetch);
    let (monitors, aux) = (ids(&tasks.monitors), ids(&tasks.aux));

    let key = KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE);
    crate::run::handle_key(key, &mut app, (80, 24), &dims, &tx, &mut tasks);

    assert_eq!(app.sort, multitop_agent::SortBy::Mem);
    assert_eq!(held(&tasks.monitors), [true, true, false, true], "monitors");
    for slot in [0, 1, 3] {
        assert_ne!(ids(&tasks.monitors)[slot], monitors[slot], "slot {slot}");
    }
    assert_eq!(ids(&tasks.aux), aux, "a view was started again");
    assert_eq!(tasks.agent_restarts(), 1);
    tasks.abort_all(&mut app);
}
