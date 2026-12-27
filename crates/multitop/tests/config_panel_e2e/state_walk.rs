//! The distinct-state walk behind the key sweep in `render_and_sweep`.
//!
//! Split out because it is machinery: how a state is copied, compared and
//! expanded. What the sweep claims lives with the sweep.

use super::*;

/// Everything a later press or draw can depend on, as one comparable value.
///
/// Two states with equal keys draw the same frame and answer every key the
/// same way, so the walk expands only one of them. The key is deliberately
/// wider than the draw: the frame itself (every cell's symbol and style, and
/// the cursor), every field of the app, its panels and the password manager,
/// the config file the app has written, and what the credential store holds.
/// Left out: `panels_epoch`, which only matches background answers to the list
/// they were asked about, and the sweep delivers none; and `palette_view`,
/// which is derived from `theme_idx`.
type StateKey = (String, String);

/// The rendered frame as text: each cell's symbol, with a style marker wherever
/// the style changes. A string, not the `Buffer`, because hashing a `Buffer`
/// hashes every cell field by field and that alone was most of the walk.
fn frame_text(buf: &ratatui::buffer::Buffer) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(buf.content().len() * 2);
    let mut style = None;
    for cell in buf.content() {
        let here = (cell.style(), cell.diff_option);
        if style != Some(here) {
            write!(out, "\u{1}{here:?}\u{2}").unwrap();
            style = Some(here);
        }
        out.push_str(cell.symbol());
    }
    out
}

impl Harness {
    fn state_key(&mut self) -> StateKey {
        use ratatui::backend::Backend;
        let cursor = self.terminal.backend_mut().get_cursor_position().unwrap();
        let held = |v: &Vec<Option<tokio::task::JoinHandle<()>>>| v.iter().flatten().count();
        let tasks = (
            held(&self.tasks.aux),
            held(&self.tasks.upgrades),
            held(&self.tasks.ops),
        );
        let a = &self.app;
        // config.toml, and state.toml and the vault the app keeps beside it.
        let files = a
            .config_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(files_under);
        let stored = self.store_snapshot();
        let state = format!(
            "{cursor:?}|{tasks:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{files:?}|{stored:?}",
            a.panels,
            a.selected_panel,
            a.mode,
            a.theme_idx,
            a.background,
            a.filter_query,
            a.banner_style,
            a.password_manager,
            a.vault.is_some(),
            a.vault_state,
            a.vault_password_input,
            a.vault_epoch,
            a.vault_bind_biometric,
            a.host_updates,
            a.quit,
            a.overlay,
            a.command_input,
            a.graph_zoom,
            a.focused_panel,
            (a.alert_cpu, a.alert_mem, a.alert_disk),
            a.alert_targets,
            a.saved_filters,
            a.kill_confirm,
            a.status_note,
            a.upgrade_history_lines,
            a.sort,
            a.last_update,
            a.upgrade_started_at,
            self.servers,
        );
        (frame_text(self.terminal.backend().buffer()), state)
    }
}

/// The credentials the mock store holds for the accounts a sweep can touch.
type StoreSnapshot = Vec<(Server, Option<String>)>;

impl Harness {
    /// A fresh harness driven from the open panel through `keys`.
    fn replay(keys: &[KeyCode]) -> Self {
        password_store::clear_mock_store();
        let mut h = Self::new(&["host-a", "host-b"]);
        h.press(KeyCode::Char('e'));
        for &key in keys {
            h.sweep_press(key);
        }
        h
    }

    /// A press as the sweep makes it.
    fn sweep_press(&mut self, key: KeyCode) {
        self.press(key);
        // Answering the vault-creation prompt runs Argon2id at 64 MiB. It is
        // covered on its own above; here it would multiply that by every
        // state of the sweep, so the offer is
        // declined the moment it appears. Declining is a real key path.
        if self.app.vault_creating() {
            self.app.cancel_vault_creation();
            self.draw();
        }
    }

    fn store_snapshot(&self) -> StoreSnapshot {
        self.app
            .panels
            .iter()
            .map(|p| p.server.clone())
            .chain(["host-a", "host-b", "sweep-import"].map(server))
            .map(|s| {
                let held = password_store::load(&s).unwrap();
                (s, held)
            })
            .collect()
    }

    /// A copy of this state, or `None` when it holds something that cannot be
    /// copied (an unlocked vault, a running task) and must be replayed instead.
    fn fork(&self) -> Option<Self> {
        use multitop::app::VaultState;
        let held = |v: &Vec<Option<tokio::task::JoinHandle<()>>>| v.iter().any(Option::is_some);
        if held(&self.tasks.aux)
            || held(&self.tasks.upgrades)
            || held(&self.tasks.ops)
            || self.tasks.dims.is_some()
        {
            return None;
        }
        let a = &self.app;
        let vault_state = match &a.vault_state {
            VaultState::Locked => VaultState::Locked,
            VaultState::Unlocking { awaiting_biometric } => VaultState::Unlocking {
                awaiting_biometric: *awaiting_biometric,
            },
            VaultState::PasswordPrompt { error } => VaultState::PasswordPrompt {
                error: error.clone(),
            },
            VaultState::Creating { error, in_flight } => VaultState::Creating {
                error: error.clone(),
                in_flight: *in_flight,
            },
            VaultState::Unlocked { .. } => return None,
        };
        // The app writes config.toml, state.toml and the vault side by side,
        // so the copy gets the whole directory.
        let dir = tempfile::tempdir().unwrap();
        let config_path = a.config_path.as_ref().map(|old| {
            for (rel, bytes) in old.parent().map_or_default(files_under) {
                let new = dir.path().join(rel);
                std::fs::create_dir_all(new.parent().unwrap()).unwrap();
                std::fs::write(new, bytes).unwrap();
            }
            dir.path().join(old.file_name().unwrap())
        });
        let app = App {
            panels: a.panels.clone(),
            selected_panel: a.selected_panel,
            mode: a.mode,
            sort: a.sort,
            theme_idx: a.theme_idx,
            background: a.background,
            palette_view: Arc::clone(&a.palette_view),
            config_path,
            filter_query: a.filter_query.clone(),
            upgrade_history_lines: a.upgrade_history_lines,
            banner_style: a.banner_style,
            password_manager: a.password_manager.clone(),
            last_update: a.last_update,
            upgrade_started_at: a.upgrade_started_at,
            vault: a.vault.clone(),
            vault_state,
            vault_password_input: a.vault_password_input.clone(),
            vault_epoch: a.vault_epoch,
            vault_bind_biometric: a.vault_bind_biometric,
            host_updates: a.host_updates.clone(),
            quit: a.quit,
            panels_epoch: a.panels_epoch,
            overlay: a.overlay,
            focused_panel: a.focused_panel,
            command_input: a.command_input.clone(),
            graph_zoom: a.graph_zoom,
            clock: a.clock,
            history_dims: a.history_dims,
            alert_cpu: a.alert_cpu,
            alert_mem: a.alert_mem,
            alert_disk: a.alert_disk,
            alert_targets: a.alert_targets.clone(),
            saved_filters: a.saved_filters.clone(),
            kill_confirm: a.kill_confirm.clone(),
            status_note: a.status_note.clone(),
            clipboard: a.clipboard.clone(),
            durability: a.durability.clone(),
        };
        let (tx, rx) = mpsc::channel::<Msg>(256);
        let terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        Some(Self {
            app,
            servers: self.servers.clone(),
            tasks: Tasks::new(self.servers.len()),
            tx,
            rx,
            dims_rx: Arc::clone(&self.dims_rx),
            terminal,
            known_epoch: self.known_epoch,
            skipped: Arc::clone(&self.skipped),
            _dir: dir,
        })
    }
}

/// Every file under `root`, by path relative to it, in a stable order.
fn files_under(root: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                out.push((rel, std::fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn restore_store(snapshot: &StoreSnapshot) {
    password_store::clear_mock_store();
    for (s, held) in snapshot {
        if let Some(pw) = held {
            password_store::save(s, pw).unwrap();
        }
    }
}

/// A state reached and waiting to be expanded.
struct Node {
    keys: Vec<KeyCode>,
    harness: Harness,
    store: StoreSnapshot,
}

/// Expand every distinct state `depth_limit` presses deep by every key in
/// `sweep_keys`, drawing each child.
/// Returns how many distinct states there were.
pub(super) fn walk_distinct_states(sweep_keys: &[KeyCode], depth_limit: usize) -> usize {
    let mut seen = std::collections::HashSet::new();
    let mut root = Harness::replay(&[]);
    seen.insert(root.state_key());
    let store = root.store_snapshot();
    let mut frontier = vec![Node {
        keys: Vec::new(),
        harness: root,
        store,
    }];
    for depth in 0..depth_limit {
        let mut next = Vec::new();
        for node in &frontier {
            for &key in sweep_keys {
                let mut keys = node.keys.clone();
                keys.push(key);
                let mut child = if let Some(mut child) = node.harness.fork() {
                    restore_store(&node.store);
                    child.sweep_press(key);
                    child
                } else {
                    Harness::replay(&keys)
                };
                if seen.insert(child.state_key()) && depth + 1 < depth_limit {
                    let store = child.store_snapshot();
                    next.push(Node {
                        keys,
                        harness: child,
                        store,
                    });
                }
            }
        }
        frontier = next;
    }
    seen.len()
}
