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

/// The loop on `rows`, the wall as `modes` says, and `selected` chosen: every
/// panel's tasks started, the settings and the state saved under `dir`.
struct Wall {
    app: App,
    tasks: Tasks,
    dims: Dims,
    tx: mpsc::Sender<Msg>,
    dir: tempfile::TempDir,
}

impl Wall {
    fn new(rows: Vec<Server>, modes: &[Mode], selected: usize) -> Self {
        let dir = tempfile::tempdir().expect("a temp dir");
        let mut app = App::new(rows);
        app.config_path = Some(dir.path().join("config.toml"));
        app.durability = crate::state::Durability::Skip(Arc::default());
        app.selected_panel = selected;
        for (panel, mode) in app.panels.iter_mut().zip(modes) {
            panel.mode = *mode;
        }
        let mut wall = Self {
            tasks: Tasks::new(app.panels.len()),
            app,
            dims: Arc::new(watch::channel((80, 24)).1),
            tx: mpsc::channel(64).0,
            dir,
        };
        start_panels(&mut wall.app, &mut wall.tasks, &wall.dims, &wall.tx);
        wall
    }

    /// Settings opened on `row`, `keys` typed there, and left again; then what
    /// the loop does when a key changed the list.
    fn settings(&mut self, row: usize, keys: &[KeyCode]) {
        let shown = std::mem::replace(&mut self.app.selected_panel, row);
        self.key(KeyCode::Char('e'));
        self.app.selected_panel = shown;
        let before = self.app.panels_epoch;
        for key in keys {
            self.key(*key);
        }
        self.key(KeyCode::Esc);
        assert!(self.app.password_manager.is_none(), "settings are closed");
        assert_ne!(self.app.panels_epoch, before, "the list was saved");
        self.tasks.retire_ops(&self.app.panels);
        self.tasks.fit_to(self.app.panels.len());
        start_panels(&mut self.app, &mut self.tasks, &self.dims, &self.tx);
    }

    fn key(&mut self, code: KeyCode) {
        let key = KeyEvent::new(code, KeyModifiers::NONE);
        let (dims, tx) = (&self.dims, &self.tx);
        crate::run::handle_key(key, &mut self.app, (80, 24), dims, tx, &mut self.tasks);
    }

    fn rows(&self) -> Vec<(&str, Mode)> {
        let panels = self.app.panels.iter();
        panels.map(|p| (p.server.host.as_str(), p.mode)).collect()
    }

    /// The saved state's view of `key`.
    fn saved(&self, key: &str) -> Option<String> {
        let state = crate::state::load_state(&self.dir.path().join("config.toml")).state;
        state.panels.get(key).cloned()
    }

    fn end(mut self) {
        self.tasks.abort_all(&mut self.app);
    }
}

/// A row as Settings writes it: a port, and a user.
fn row(name: &str) -> Server {
    Server {
        port: 22,
        user: "ann".to_string(),
        ..host(name)
    }
}

fn typed(text: &str) -> Vec<KeyCode> {
    text.chars().map(KeyCode::Char).collect()
}

/// The keys that empty a field of `old` and type `new` in it.
fn retyped(old: &str, new: &str) -> Vec<KeyCode> {
    let mut keys = vec![KeyCode::Backspace; old.len()];
    keys.extend(typed(new));
    keys
}

const REMOVE: [KeyCode; 2] = [KeyCode::Char('d'), KeyCode::Char('y')];

/// Every save of the server list put every panel back on Monitor
/// (MON.EDITKEEPSVIEW). A row that is still there keeps its view, with the
/// task behind it, and the selection stays on its row.
#[tokio::test]
async fn a_saved_list_keeps_the_view_and_the_selection_of_every_row_still_there() {
    let rows = ["gallery", "cellar", "attic"].map(row).to_vec();
    let mut wall = Wall::new(rows, &[Mode::Graphs, Mode::Docker, Mode::Fetch], 2);

    let mut add = vec![KeyCode::Char('a')];
    add.extend(typed("loft"));
    add.push(KeyCode::Enter);
    wall.settings(0, &add);
    assert_eq!(
        wall.rows(),
        [
            ("gallery", Mode::Graphs),
            ("cellar", Mode::Docker),
            ("attic", Mode::Fetch),
            ("loft", Mode::Monitor),
        ]
    );
    assert_eq!(held(&wall.tasks.monitors), [true; 4], "monitors");
    assert_eq!(held(&wall.tasks.aux), [false, true, true, false], "views");
    assert_eq!(wall.app.selected_panel, 2);
    for (slot, says) in [(1, "Docker loading"), (2, "Fetching system info")] {
        let body = wall.app.panels[slot].view.join(" ");
        assert!(body.contains(says), "slot {slot} says {body:?}");
    }

    wall.settings(0, &REMOVE);
    assert_eq!(
        wall.rows(),
        [
            ("cellar", Mode::Docker),
            ("attic", Mode::Fetch),
            ("loft", Mode::Monitor),
        ]
    );
    assert_eq!(held(&wall.tasks.aux), [true, true, false], "views");
    assert_eq!(wall.app.selected_panel, 1, "attic is still selected");

    // Another user on the same machine: the same place, looked at the same way.
    let mut rename = vec![KeyCode::Char('e'), KeyCode::Tab];
    rename.extend(retyped("ann", "bob"));
    rename.push(KeyCode::Enter);
    wall.settings(0, &rename);
    assert_eq!(wall.app.panels[0].server.user, "bob");
    assert_eq!(wall.rows()[0], ("cellar", Mode::Docker));
    assert!(wall.tasks.aux[0].is_some(), "its view has a task");
    wall.end();
}

/// The state file is written with the list, not at the next key that happens
/// to save: a quit in between brought back the old one.
#[tokio::test]
async fn the_state_file_says_what_the_saved_list_shows() {
    let rows = ["gallery", "cellar"].map(row).to_vec();
    let mut wall = Wall::new(rows, &[Mode::Monitor, Mode::Graphs], 1);
    wall.settings(0, &REMOVE);
    assert_eq!(wall.saved("ann@cellar:22").as_deref(), Some("graphs"));
    assert_eq!(wall.saved("ann@gallery:22"), None);
    wall.end();
}

/// Two rows with nothing to tell them apart: the one that was not removed
/// stays as it was.
#[tokio::test]
async fn removing_one_of_two_equal_rows_leaves_the_other_ones_view() {
    let rows = vec![row("gallery"), row("gallery")];
    let mut wall = Wall::new(rows, &[Mode::Graphs, Mode::Docker], 1);
    wall.settings(0, &REMOVE);
    assert_eq!(wall.rows(), [("gallery", Mode::Docker)]);
    assert_eq!(wall.app.selected_panel, 0);
    wall.end();
}

/// Another address is another machine. It opens as a new row does: in the view
/// the whole wall is in, or on Monitor when the rows differ.
#[tokio::test]
async fn a_new_machine_opens_in_the_view_the_wall_shares() {
    let mut edit = vec![KeyCode::Char('e')];
    edit.extend(retyped("cellar", "loft"));
    edit.push(KeyCode::Enter);
    for (other, opens) in [(Mode::Docker, Mode::Docker), (Mode::Graphs, Mode::Monitor)] {
        let rows = vec![row("gallery"), row("cellar"), custom("gpu")];
        let mut wall = Wall::new(rows, &[other, Mode::Docker], 1);
        wall.settings(1, &edit);
        assert_eq!(wall.rows()[1], ("loft", opens));
        assert_eq!(wall.tasks.aux[1].is_some(), opens == Mode::Docker);
        assert_eq!(wall.app.selected_panel, 1, "the edited row stays selected");
        wall.end();
    }
}

/// The run is stopped by the save, so its view has nothing to show: Monitor,
/// as after a restart.
#[tokio::test]
async fn a_panel_on_the_upgrade_view_opens_on_monitor() {
    let rows = ["gallery", "cellar"].map(row).to_vec();
    let mut wall = Wall::new(rows, &[Mode::Monitor, Mode::Upgrade], 0);
    wall.app.panels[1].upgrade_state = crate::panel::UpgradeState::STARTED;
    let (run, mut gone) = endless();
    wall.tasks.set_upgrade(1, run);
    wall.settings(0, &REMOVE);
    assert_eq!(wall.rows(), [("cellar", Mode::Monitor)]);
    assert!(!wall.app.upgrades_in_flight());
    tokio::task::yield_now().await;
    assert!(gone.try_recv().is_err(), "the run was stopped");
    wall.end();
}

/// The host shown alone is the one the user chose, wherever the edit moves it;
/// removed, it gives the wall back.
#[tokio::test]
async fn the_focused_host_stays_the_focused_host() {
    let rows = ["gallery", "cellar", "attic"].map(row).to_vec();
    let mut wall = Wall::new(rows, &[], 1);
    wall.app.toggle_focus();
    wall.settings(0, &REMOVE);
    assert_eq!(wall.app.focused_panel, Some(0));
    wall.settings(0, &REMOVE);
    assert_eq!(wall.app.focused_panel, None);
    assert_eq!(wall.rows(), [("attic", Mode::Monitor)]);
    wall.end();
}

/// An Ops panel polls again after an edit, and the poll of the slot's last
/// panel ends also where the new one has nothing to ask.
#[tokio::test]
async fn an_ops_panel_polls_again_and_the_old_poll_ends() {
    let asked = Server {
        mcp: Some("bin/mcp_host".to_string()),
        ..row("cellar")
    };
    let rows = vec![row("gallery"), asked, row("attic")];
    let mut wall = Wall::new(rows, &[Mode::Ops; 3], 0);
    assert_eq!(held(&wall.tasks.ops), [false, true, false]);
    let (poll, mut gone) = endless();
    wall.tasks.set_ops(1, poll);
    wall.settings(0, &REMOVE);
    assert_eq!(wall.rows(), [("cellar", Mode::Ops), ("attic", Mode::Ops)]);
    assert_eq!(held(&wall.tasks.ops), [true, false]);
    tokio::task::yield_now().await;
    assert!(gone.try_recv().is_err(), "the old poll still runs");
    wall.end();
}
