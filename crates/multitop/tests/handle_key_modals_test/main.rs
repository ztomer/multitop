//! Key dispatch while a modal owns the screen.
//!
//! Every one of these is a case where the wrong key doing the wrong thing has
//! a real cost: a stray `Enter` that kills a running dpkg on N hosts, a key
//! swallowed while a biometric prompt hangs so the app can only be killed, a
//! password field that silently eats what was typed into it.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

#[path = "../common/mod.rs"]
mod common;

use std::sync::{Arc, Mutex};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use multitop::app::{App, Confirm, ExecKind, Msg, VaultState};
use multitop::config::Server;
use multitop::panel::UpgradeState;
use multitop::password_store;
use multitop::run::{handle_key, Tasks};
use multitop::tasks::{ProcessAction, ProcessRunner};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

fn test_server(host: &str) -> Server {
    Server {
        user: "admin".to_string(),
        upgrade_cmd: Some("true".to_string()),
        ..common::local_server(host)
    }
}

async fn isolate() -> tokio::sync::MutexGuard<'static, ()> {
    let guard = password_store::lock_for_test_async().await;
    password_store::enable_mock_store();
    password_store::clear_mock_store();
    guard
}

/// A confirmed process action, as the fake runner saw it: what, which pid,
/// which process name.
type Started = (ExecKind, u32, String);

/// The runner a key test hands `Tasks`: it records the action and signals
/// nothing (MON.TESTREALKILL). The real one panics in this suite.
struct RecordingRunner(Arc<Mutex<Vec<Started>>>);

impl ProcessRunner for RecordingRunner {
    fn start(
        &self,
        kind: ExecKind,
        action: ProcessAction,
        _tx: mpsc::Sender<Msg>,
    ) -> JoinHandle<()> {
        self.0.lock().unwrap().push((kind, action.pid, action.name));
        tokio::spawn(async {})
    }
}

/// Everything `handle_key` needs besides the app, and nothing that reaches the
/// network: the channel is drained by the test, not by a task, and a confirmed
/// kill, journal or renice goes to a recorder rather than a process.
struct Keys {
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    dims_rx: Arc<watch::Receiver<(u16, u16)>>,
    tasks: Tasks,
    started: Arc<Mutex<Vec<Started>>>,
}

impl Keys {
    fn new(panels: usize) -> Self {
        let (tx, rx) = mpsc::channel::<Msg>(64);
        let (dims_tx, dims_rx) = watch::channel((80, 24));
        // Kept alive so the receiver stays valid for the whole test.
        std::mem::forget(dims_tx);
        let started = Arc::new(Mutex::new(Vec::new()));
        Self {
            tx,
            rx,
            dims_rx: Arc::new(dims_rx),
            tasks: Tasks::new(panels)
                .with_process_runner(Arc::new(RecordingRunner(Arc::clone(&started)))),
            started,
        }
    }

    /// The process actions confirmed so far, in order.
    fn started(&self) -> Vec<Started> {
        self.started.lock().unwrap().clone()
    }

    fn press(&mut self, app: &mut App, code: KeyCode) {
        self.press_with(app, code, KeyModifiers::NONE);
    }

    fn press_with(&mut self, app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
        handle_key(
            KeyEvent::new_with_kind(code, modifiers, KeyEventKind::Press),
            app,
            (80, 24),
            &self.dims_rx,
            &self.tx,
            &mut self.tasks,
        );
    }

    fn release(&mut self, app: &mut App, code: KeyCode) {
        handle_key(
            KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Release),
            app,
            (80, 24),
            &self.dims_rx,
            &self.tx,
            &mut self.tasks,
        );
    }

    fn type_str(&mut self, app: &mut App, s: &str) {
        for c in s.chars() {
            self.press(app, KeyCode::Char(c));
        }
    }
}

fn app_with_config(dir: &tempfile::TempDir, hosts: &[&str]) -> App {
    let mut app = App::new(hosts.iter().map(|h| test_server(h)).collect());
    app.config_path = Some(dir.path().join("config.toml"));
    app
}

// ---------------------------------------------------------------- key releases
mod filters_and_overlays;
mod palette_and_modals;
mod process_confirm;
mod quit_and_upgrade_confirm;
mod sort_and_paging;
mod vault_prompts;
