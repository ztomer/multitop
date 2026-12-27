//! `vault biometric`: binding Touch ID or the TPM to an existing vault
//! through the master password prompt (MON.NOCALLERFNS).

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use multitop::app::{App, Msg, VaultState};
use multitop::config::Server;
use multitop::password_store;
use multitop::run::{handle_key, Tasks};
use tokio::sync::{mpsc, watch};

const MASTER: &str = "correct horse battery staple";

fn test_server(host: &str) -> Server {
    Server {
        name: None,
        host: host.to_string(),
        port: 22,
        user: "admin".to_string(),
        upgrade_cmd: Some("true".to_string()),
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    }
}

/// The mock credential store also selects the cheap Argon2id parameters, so a
/// vault here costs milliseconds rather than the production 64 MiB.
async fn isolate() -> tokio::sync::MutexGuard<'static, ()> {
    let guard = password_store::lock_for_test_async().await;
    password_store::enable_mock_store();
    password_store::clear_mock_store();
    guard
}

/// Create a vault on disk and hand back its path plus a handle to it.
fn make_vault(
    dir: &tempfile::TempDir,
) -> Result<(std::path::PathBuf, Arc<multitop_vault::Vault>), multitop_vault::VaultError> {
    let config_path = dir.path().join("config.toml");
    let vault_path = dir.path().join("vault.bin");
    let vault = multitop_vault::Vault::new(multitop::vault::config_for(vault_path));
    vault.initialize(MASTER)?;
    Ok((config_path, Arc::new(vault)))
}

fn press(app: &mut App, code: KeyCode, tx: &mpsc::Sender<Msg>, tasks: &mut Tasks) {
    let (dims_tx, dims_rx) = watch::channel((80u16, 24u16));
    std::mem::forget(dims_tx);
    handle_key(
        KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Press),
        app,
        (80, 24),
        &Arc::new(dims_rx),
        tx,
        tasks,
    );
}

fn type_str(app: &mut App, s: &str, tx: &mpsc::Sender<Msg>, tasks: &mut Tasks) {
    for c in s.chars() {
        press(app, KeyCode::Char(c), tx, tasks);
    }
}

// ------------------------------------------------------- biometric binding

/// `Vault::rebind_biometric` is the only way a password-only vault gains a
/// Touch ID or TPM wrapper; before MON.NOCALLERFNS nothing called it. The
/// palette command reaches it: the master password prompt goes up, and Enter
/// runs the bind before the unlock. The mock store keeps the OS keychain off,
/// so the bind refuses here -- which is what proves it ran, since the plain
/// unlock of the same password succeeds.
#[tokio::test]
async fn the_biometric_palette_command_binds_with_the_master_password() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let (config_path, vault) = make_vault(&dir).expect("a vault on disk");

    let mut app = App::new(vec![test_server("alpha")]);
    app.config_path = Some(config_path);
    app.vault = Some(vault);

    let (tx, mut rx) = mpsc::channel::<Msg>(16);
    let mut tasks = Tasks::new(1);
    press(&mut app, KeyCode::Char(':'), &tx, &mut tasks);
    type_str(&mut app, "vault biometric", &tx, &mut tasks);
    press(&mut app, KeyCode::Enter, &tx, &mut tasks);
    assert!(
        app.show_vault_password_prompt() && app.vault_binding_biometric(),
        "the command did not ask for the master password to bind with"
    );

    type_str(&mut app, MASTER, &tx, &mut tasks);
    press(&mut app, KeyCode::Enter, &tx, &mut tasks);
    let msg = tokio::time::timeout(std::time::Duration::from_secs(60), rx.recv())
        .await
        .expect("the bind must report back")
        .expect("a message must arrive");
    let Msg::VaultUnlockFailed { ref error, .. } = msg else {
        panic!("the bind did not run: expected its refusal, got {msg:?}");
    };
    assert!(
        error.contains("Biometric unlock not enabled"),
        "the refusal does not say what failed: {error}"
    );
    assert!(app.apply(msg));
    assert!(
        app.show_vault_password_prompt() && app.vault_binding_biometric(),
        "a refused bind must leave the prompt up to retry or Esc"
    );

    press(&mut app, KeyCode::Esc, &tx, &mut tasks);
    assert!(
        !app.vault_binding_biometric(),
        "Esc left the bind armed for the next ordinary unlock"
    );
}

/// The unlock that follows a successful bind says the bind happened.
#[tokio::test]
async fn an_unlock_after_a_bind_says_biometric_unlock_is_on() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let (config_path, vault) = make_vault(&dir).expect("a vault on disk");
    let unlocked = vault.unlock_with_password(MASTER).expect("unlock");

    let mut app = App::new(vec![test_server("alpha")]);
    app.config_path = Some(config_path);
    app.vault = Some(vault);
    assert!(app.begin_biometric_bind(), "a locked vault can be bound");
    let epoch = app.set_vault_unlocking();
    assert!(app.apply(Msg::VaultUnlocked {
        epoch,
        unlocked: Box::new(unlocked),
    }));
    assert!(!app.vault_binding_biometric());
    assert!(
        crate::notices_test::said(&app).contains("Biometric unlock enabled"),
        "the bind was not reported: {}",
        crate::notices_test::said(&app)
    );
}

/// With no vault there is nothing to bind: the command says so rather than
/// doing nothing.
#[tokio::test]
async fn the_biometric_command_without_a_vault_says_why() {
    let _g = isolate().await;
    let mut app = App::new(vec![test_server("alpha")]);
    assert!(!app.begin_biometric_bind());
    assert!(
        crate::notices_test::said(&app).contains("No vault"),
        "{}",
        crate::notices_test::said(&app)
    );
}

/// A bind left armed must not make the next ordinary unlock claim it bound.
#[tokio::test]
async fn an_ordinary_unlock_after_a_bind_is_not_reported_as_a_bind() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let (config_path, vault) = make_vault(&dir).expect("a vault on disk");

    let mut app = App::new(vec![test_server("alpha")]);
    app.config_path = Some(config_path);
    app.vault = Some(vault);
    assert!(app.begin_biometric_bind());
    app.vault_state = VaultState::Locked;
    assert!(app.begin_password_unlock());
    assert!(
        !app.vault_binding_biometric(),
        "an ordinary unlock prompt inherited the bind"
    );
}

/// A vault mid-unlock is not taken over by a bind; the command says why.
#[tokio::test]
async fn the_biometric_command_on_a_busy_vault_says_why() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let (config_path, vault) = make_vault(&dir).expect("a vault on disk");

    let mut app = App::new(vec![test_server("alpha")]);
    app.config_path = Some(config_path);
    app.vault = Some(vault);
    app.set_vault_unlocking();
    assert!(!app.begin_biometric_bind());
    assert!(
        app.vault_verifying(),
        "the bind took over an unlock in flight"
    );
    assert!(
        crate::notices_test::said(&app).contains("busy"),
        "{}",
        crate::notices_test::said(&app)
    );
}

/// The prompt says what the password is for: binding, not only opening.
#[tokio::test]
async fn the_bind_prompt_is_titled_for_the_bind() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let (config_path, vault) = make_vault(&dir).expect("a vault on disk");

    let mut app = App::new(vec![test_server("alpha")]);
    app.config_path = Some(config_path);
    app.vault = Some(vault);
    let drawn = |app: &mut App| -> String {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).expect("terminal");
        terminal
            .draw(|f| multitop::ui::draw(f, app))
            .expect("the frame must draw");
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    };
    assert!(app.begin_password_unlock());
    assert!(drawn(&mut app).contains("Vault Password"));
    app.vault_state = VaultState::Locked;
    assert!(app.begin_biometric_bind());
    let screen = drawn(&mut app);
    assert!(screen.contains("Enable Biometric Unlock"), "{screen}");
}

fn screen_of(app: &mut App) -> String {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 24)).expect("terminal");
    terminal
        .draw(|f| multitop::ui::draw(f, app))
        .expect("the frame must draw");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

/// With no panel open the note had no one to go to, so a user running the
/// command from the palette saw nothing (MON.VAULTNOTENOPANEL): it is shown
/// on screen instead, and the next palette command takes it down.
#[tokio::test]
async fn a_vault_note_with_no_panel_open_is_shown_on_screen() {
    let _g = isolate().await;
    let mut app = App::new(Vec::new());
    assert_eq!(app.panels.len(), 0, "the case is: no panel open");
    let (tx, _rx) = mpsc::channel::<Msg>(16);
    let mut tasks = Tasks::new(1);
    press(&mut app, KeyCode::Char(':'), &tx, &mut tasks);
    type_str(&mut app, "vault biometric", &tx, &mut tasks);
    press(&mut app, KeyCode::Enter, &tx, &mut tasks);
    let screen = screen_of(&mut app);
    assert!(
        screen.contains("No vault to bind biometric unlock to"),
        "{screen}"
    );
    press(&mut app, KeyCode::Char(':'), &tx, &mut tasks);
    type_str(&mut app, "theme", &tx, &mut tasks);
    press(&mut app, KeyCode::Enter, &tx, &mut tasks);
    assert!(
        screen_of(&mut app).contains("No vault"),
        "another command ended a notice nobody has read"
    );
    press(&mut app, KeyCode::Char('n'), &tx, &mut tasks);
    screen_of(&mut app);
    press(&mut app, KeyCode::Esc, &tx, &mut tasks);
    assert!(!screen_of(&mut app).contains("No vault"), "it was read");
}

/// Panels open but a filter hiding every one of them is the same screen as no
/// panel at all: the empty view. A vault note appended to the hidden panels
/// reached no one there either (MON.VAULTNOTESNOPANEL2).
#[tokio::test]
async fn a_vault_note_with_every_panel_filtered_out_is_shown_on_screen() {
    let _g = isolate().await;
    let mut app = App::new(vec![multitop::config::Server {
        host: "alpha".into(),
        ..multitop::config::Server::blank(multitop::config::Origin::Servers)
    }]);
    app.filter_query = "no-such-host".into();
    let shown = app.filtered_indices();
    assert!(shown.is_empty(), "the case is none shown: {shown:?}");
    let (tx, _rx) = mpsc::channel::<Msg>(16);
    let mut tasks = Tasks::new(1);
    press(&mut app, KeyCode::Char(':'), &tx, &mut tasks);
    type_str(&mut app, "vault biometric", &tx, &mut tasks);
    press(&mut app, KeyCode::Enter, &tx, &mut tasks);
    let screen = screen_of(&mut app);
    assert!(
        screen.contains("No vault to bind biometric unlock to"),
        "{screen}"
    );
}
