//! Saved filters (Ctrl-S, Ctrl-1..3), the help overlay over the palette, the
//! graph zoom in the alert view, and the theme key writing the config.

use super::*;
use multitop::app::Overlay;

fn ctrl(k: &mut Keys, app: &mut App, c: char) {
    k.press_with(app, KeyCode::Char(c), KeyModifiers::CONTROL);
}

/// Ctrl-S while typing keeps the query in the newest slot: at most three, the
/// oldest dropped, a repeat or a blank never saved; Ctrl-1..3 recalls one.
#[tokio::test]
async fn ctrl_s_keeps_three_queries_and_ctrl_digit_recalls_them() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha", "beta"]);
    let mut k = Keys::new(2);

    k.press(&mut app, KeyCode::Char('/'));
    ctrl(&mut k, &mut app, 's');
    assert!(
        app.saved_filters.is_empty(),
        "a blank query is not saved: {:?}",
        app.saved_filters
    );
    for q in ["al", "be", "al"] {
        app.filter_query.clear();
        k.type_str(&mut app, q);
        ctrl(&mut k, &mut app, 's');
    }
    assert_eq!(
        app.saved_filters,
        vec!["al", "be"],
        "a repeat is not saved twice"
    );
    k.press(&mut app, KeyCode::Enter);
    assert!(!app.is_filtering());

    // Outside the prompt, Ctrl-S saves the applied query, rotating the oldest out.
    for q in ["gamma", "delta"] {
        app.filter_query = q.to_string();
        ctrl(&mut k, &mut app, 's');
    }
    assert_eq!(app.saved_filters, vec!["be", "gamma", "delta"]);
    app.filter_query = "   ".to_string();
    ctrl(&mut k, &mut app, 's');
    assert_eq!(
        app.saved_filters.len(),
        3,
        "a blank applied query is not saved"
    );

    ctrl(&mut k, &mut app, '2');
    assert_eq!(app.filter_query, "gamma");
    app.saved_filters.truncate(1);
    ctrl(&mut k, &mut app, '3');
    assert_eq!(app.filter_query, "gamma", "an empty slot recalls nothing");
}

/// Help opened over the palette goes back to the palette when closed, and
/// swallows every other key meanwhile; a key the palette has no use for is
/// swallowed by the palette.
#[tokio::test]
async fn help_over_the_palette_returns_to_it() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    let mut k = Keys::new(1);

    k.press(&mut app, KeyCode::Char(':'));
    assert!(app.overlay.is_palette());
    k.press(&mut app, KeyCode::Tab);
    assert!(app.overlay.is_palette(), "Tab is swallowed by the palette");
    k.press(&mut app, KeyCode::Char('?'));
    assert_eq!(app.overlay, Overlay::Help { palette_open: true });
    k.press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.overlay, Overlay::Help { palette_open: true });
    assert!(app.kill_confirm.is_none(), "help swallowed the key");
    k.press(&mut app, KeyCode::Char('q'));
    assert!(
        app.overlay.is_palette(),
        "closing help goes back to the palette"
    );
    k.press(&mut app, KeyCode::Esc);
    assert_eq!(app.overlay, Overlay::None);

    k.press(&mut app, KeyCode::Char('?'));
    assert_eq!(
        app.overlay,
        Overlay::Help {
            palette_open: false
        }
    );
    k.press(&mut app, KeyCode::Esc);
    assert_eq!(app.overlay, Overlay::None);
}

/// `+`/`-` zoom the graphs only in a graph or alert view, clamped to 1..=16;
/// `H` twice stays in the alert view.
#[tokio::test]
async fn the_zoom_keys_move_only_in_the_alert_view_and_stop_at_the_ends() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    let mut k = Keys::new(1);
    let start = app.graph_zoom;

    k.press(&mut app, KeyCode::Char('+'));
    assert_eq!(app.graph_zoom, start, "no zoom outside the graphs");

    k.press(&mut app, KeyCode::Char('H'));
    k.press(&mut app, KeyCode::Char('H'));
    assert!(app.in_alerts());
    for _ in 0..20 {
        k.press(&mut app, KeyCode::Char('='));
    }
    assert_eq!(app.graph_zoom, 16);
    for _ in 0..20 {
        k.press(&mut app, KeyCode::Char('_'));
    }
    assert_eq!(app.graph_zoom, 1);
    k.press(&mut app, KeyCode::Char('+'));
    assert_eq!(app.graph_zoom, 2);
}

/// `t` cycles the theme and writes its name into the config file.
#[tokio::test]
async fn the_theme_key_writes_the_theme_into_the_config() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    std::fs::write(dir.path().join("config.toml"), "").unwrap();
    let mut k = Keys::new(1);
    let before = app.current_theme().name;
    k.press(&mut app, KeyCode::Char('t'));
    let after = app.current_theme().name;
    assert_ne!(before, after);
    let written = std::fs::read_to_string(dir.path().join("config.toml")).unwrap();
    assert!(written.contains(after), "{written}");
}

fn palette(k: &mut Keys, app: &mut App, words: &str) {
    k.press(app, KeyCode::Char(':'));
    k.type_str(app, words);
    k.press(app, KeyCode::Enter);
    assert!(!app.overlay.is_palette(), "Enter closes the palette");
}

/// The palette words the key tests above do not reach: a sort that is already
/// the sort, the theme written into the config, `upgrade`, `add server`,
/// `vault unlock` with no vault set up, and a word it does not know.
#[tokio::test]
async fn the_palette_words_act_like_their_keys() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    std::fs::write(dir.path().join("config.toml"), "").unwrap();
    let mut k = Keys::new(1);

    palette(&mut k, &mut app, "sort cpu");
    assert_eq!(app.sort, multitop_agent::SortBy::Cpu);

    palette(&mut k, &mut app, "Theme");
    let theme = app.current_theme().name;
    let written = std::fs::read_to_string(dir.path().join("config.toml")).unwrap();
    assert!(written.contains(theme), "{written}");

    palette(&mut k, &mut app, "no such word");
    assert_eq!(
        app.current_theme().name,
        theme,
        "an unknown word does nothing"
    );
    assert!(
        app.filter_query.is_empty(),
        "expected no filter: {:?}",
        app.filter_query
    );

    palette(&mut k, &mut app, "upgrade");
    assert!(
        app.panels
            .iter()
            .all(|p| p.mode == multitop::panel::Mode::Upgrade),
        "the upgrade view is up"
    );

    palette(&mut k, &mut app, "vault unlock");
    assert!(
        !app.show_upgrade_modal(),
        "no vault to unlock: the word names the vault, not the upgrade"
    );

    palette(&mut k, &mut app, "ops");
    assert!(
        app.panels
            .iter()
            .all(|p| p.mode == multitop::panel::Mode::Ops),
        "the ops view is up"
    );

    palette(&mut k, &mut app, "add server");
    assert!(
        app.password_manager.is_some(),
        "add server opens the host manager"
    );
}

/// With no vault, `vault unlock` says there is none and names how one is set
/// up, as a status. It used to open the upgrade confirmation, which has
/// nothing to do with a vault (MON.VAULTUNLOCKMODAL). The `u` key keeps its
/// own fallback to that modal, because `u` means upgrade.
#[tokio::test]
async fn palette_vault_unlock_without_a_vault_says_how_to_set_one_up() {
    let _g = isolate().await;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    assert!(app.vault.is_none(), "the fixture has no vault");
    let mut k = Keys::new(1);

    palette(&mut k, &mut app, "vault unlock");

    assert!(
        !app.show_upgrade_modal(),
        "vault unlock with no vault opened the upgrade modal"
    );
    assert!(
        app.panels[0]
            .notes
            .iter()
            .any(|n| n.contains("No vault to unlock") && n.contains("add server")),
        "no no-vault status naming the setup action: {:?}",
        app.panels[0].notes
    );
}

/// A vault the palette word finds open says so, as a status (the opening
/// state is the unit test in `run/palette.rs`: the keys never reach it). It
/// fell through to the upgrade confirmation (MON.VAULTUNLOCKOPEN), as the
/// no-vault case once did. The `u` key keeps its fallback to that modal.
const OPEN_VAULT_MASTER: &str = "correct horse battery staple";

#[tokio::test]
async fn palette_vault_unlock_on_an_open_vault_says_so() {
    let _g = isolate().await;
    // Unlocked: a real vault, made under the mock store's cheap Argon2.
    let dir = tempfile::tempdir().unwrap();
    let vault =
        multitop_vault::Vault::new(multitop::vault::config_for(dir.path().join("vault.bin")));
    vault.initialize(OPEN_VAULT_MASTER).unwrap();
    let unlocked = vault.unlock_with_password(OPEN_VAULT_MASTER).unwrap();
    let mut app = app_with_config(&dir, &["alpha"]);
    app.vault = Some(Arc::new(vault));
    app.vault_state = VaultState::Unlocked {
        vault: Box::new(unlocked),
        awaiting_biometric: false,
    };
    let mut k = Keys::new(1);
    palette(&mut k, &mut app, "vault unlock");
    assert!(
        !app.show_upgrade_modal(),
        "vault unlock on an unlocked vault opened the upgrade modal"
    );
    assert!(
        app.panels[0]
            .notes
            .iter()
            .any(|n| n.contains("already unlocked")),
        "no already-unlocked status: {:?}",
        app.panels[0].notes
    );
}
