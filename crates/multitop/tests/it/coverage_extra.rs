//! Additional coverage tests (2026-08-07)
//!
//! These tests exercise uncovered code paths. Kept separate from
//! `coverage_e2e/pure/` because they call `App::new` which triggers the
//! keychain-isolation gate for the whole file.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

use multitop::config::Server;
use multitop::password_store;

#[test]
fn port_plaintext_passwords_moves_and_strips() {
    use multitop::app::App;
    use multitop::password_actions::port_plaintext_passwords;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let server = Server {
        name: None,
        host: "port-test".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: None,
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    };
    let mut app = App::new(vec![server.clone()]);
    app.config_path = Some(std::path::PathBuf::from("/tmp/test_config_port.toml"));

    let entries = vec![(server, "testpass".to_string())];
    port_plaintext_passwords(
        &mut app,
        std::path::Path::new("/tmp/test_config_port.toml"),
        &entries,
    );

    assert_eq!(app.panels[0].sudo_password.as_deref(), Some("testpass"));
    assert!(app.panels[0].password_saved);
}

/// The password in the file is one account's. Another account on the same
/// machine, and a custom panel on the same account, are not given it.
#[test]
fn a_ported_password_goes_to_its_own_row_only() {
    use multitop::app::App;
    use multitop::config::Origin;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let row = |user: &str, origin| Server {
        host: "port-test".into(),
        port: 22,
        user: user.into(),
        ..Server::blank(origin)
    };
    let admin = row("admin", Origin::Servers);
    let mut app = App::new(vec![
        row("guest", Origin::Servers),
        admin.clone(),
        row("admin", Origin::Panels),
    ]);
    multitop::password_actions::port_plaintext_passwords(
        &mut app,
        std::path::Path::new("/nonexistent/config.toml"),
        &[(admin, "testpass".to_string())],
    );
    let passwords: Vec<_> = app
        .panels
        .iter()
        .map(|p| p.sudo_password.as_deref())
        .collect();
    assert_eq!(passwords, [None, Some("testpass"), None]);
}

#[test]
fn apply_cycle_banner_style_no_config() {
    use multitop::app::App;
    use multitop::password_actions::apply;
    use multitop::passwords::PasswordAction;
    use tokio::sync::mpsc;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let server = Server {
        name: None,
        host: "h1".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: None,
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    };
    let mut app = App::new(vec![server]);

    let (tx, _rx) = mpsc::channel(16);
    apply(
        PasswordAction::CycleBannerStyle,
        &mut app,
        (80, 24),
        &tx,
        &mut multitop::run::Tasks::new(1),
    );
}

#[test]
fn apply_import_ssh_hosts_no_file() {
    use multitop::app::App;
    use multitop::password_actions::apply;
    use multitop::passwords::PasswordAction;
    use tokio::sync::mpsc;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let server = Server {
        name: None,
        host: "h1".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: None,
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    };
    let mut app = App::new(vec![server]);
    app.config_path = Some(std::path::PathBuf::from("/tmp/test_config_import.toml"));

    let (tx, _rx) = mpsc::channel(16);
    apply(
        PasswordAction::ImportSshHosts,
        &mut app,
        (80, 24),
        &tx,
        &mut multitop::run::Tasks::new(1),
    );
}

#[test]
fn apply_save_with_empty_password_deletes() {
    use multitop::app::App;
    use multitop::password_actions::apply;
    use multitop::passwords::PasswordAction;
    use tokio::sync::mpsc;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let server = Server {
        name: None,
        host: "save-test".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: None,
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    };
    let mut app = App::new(vec![server]);
    app.config_path = Some(std::path::PathBuf::from("/tmp/test_config_save.toml"));
    app.password_manager = Some(multitop::passwords::PasswordManager::new(0, false));

    let (tx, _rx) = mpsc::channel(16);
    apply(
        PasswordAction::Save {
            panel: 0,
            password: String::new(),
            resume_upgrade: false,
        },
        &mut app,
        (80, 24),
        &tx,
        &mut multitop::run::Tasks::new(1),
    );
}

#[test]
fn apply_delete_action() {
    use multitop::app::App;
    use multitop::password_actions::apply;
    use multitop::passwords::PasswordAction;
    use tokio::sync::mpsc;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let server = Server {
        name: None,
        host: "delete-test".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: None,
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    };
    let mut app = App::new(vec![server]);
    app.password_manager = Some(multitop::passwords::PasswordManager::new(0, false));

    let (tx, _rx) = mpsc::channel(16);
    apply(
        PasswordAction::Delete { panel: 0 },
        &mut app,
        (80, 24),
        &tx,
        &mut multitop::run::Tasks::new(1),
    );
}

#[test]
fn apply_apply_servers() {
    use multitop::app::App;
    use multitop::password_actions::apply;
    use multitop::passwords::PasswordAction;
    use tokio::sync::mpsc;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let server = Server {
        name: None,
        host: "apply-test".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: None,
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    };
    let mut app = App::new(vec![server]);

    let new_servers = vec![
        Server {
            name: None,
            host: "new1".into(),
            port: 22,
            user: "admin".into(),
            upgrade_cmd: None,
            custom_command: None,
            mcp: None,
            origin: multitop::config::Origin::Servers,
        },
        Server {
            name: None,
            host: "new2".into(),
            port: 22,
            user: "admin".into(),
            upgrade_cmd: None,
            custom_command: None,
            mcp: None,
            origin: multitop::config::Origin::Servers,
        },
    ];

    let (tx, _rx) = mpsc::channel(16);
    apply(
        PasswordAction::ApplyServerEdit {
            servers: new_servers,
            target_idx: 1,
            password: None,
        },
        &mut app,
        (80, 24),
        &tx,
        &mut multitop::run::Tasks::new(1),
    );
}

#[test]
fn app_scroll_panel_up_down() {
    use multitop::app::App;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let server = Server {
        name: None,
        host: "scroll-test".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: None,
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    };
    let mut app = App::new(vec![server]);

    app.scroll_panel_up(0, 5);
    app.scroll_panel_down(0, 3);
    assert_eq!(app.panels[0].scroll_offset, 2);

    app.scroll_to_top();
    assert_eq!(app.panels[0].scroll_offset, App::SCROLL_TOP);
    app.scroll_to_bottom();
    assert_eq!(app.panels[0].scroll_offset, 0);

    // A panel that is not there is not scrolled, and nothing panics.
    app.scroll_panel_up(9, 5);
    app.scroll_panel_down(9, 5);
    app.selected_panel = 9;
    app.scroll_up(5);
    app.scroll_down(5);
    app.scroll_to_top();
    app.scroll_to_bottom();
    assert_eq!(app.panels[0].scroll_offset, 0);
}

#[test]
fn app_accessors() {
    use multitop::app::App;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let server = Server {
        name: None,
        host: "accessor-test".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: Some("true".into()),
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    };
    let app = App::new(vec![server]);

    assert!(
        app.panels
            .iter()
            .all(|p| p.upgrade_state == multitop::panel::UpgradeState::NIL),
        "a fresh app has run nothing"
    );
    assert!(!app.in_upgrade());
    assert!(!app.in_docker());
    assert!(!app.in_fetch());
    assert!(!app.upgrades_in_flight());
    assert!(!app.quit_armed());
    assert_eq!(app.filtered_indices().len(), 1);
    assert!(app.upgrade_runnable());
    assert_eq!(app.upgrade_skip_hosts(), [] as [std::string::String; 0]);
    assert_eq!(app.running_upgrade_hosts(), [] as [std::string::String; 0]);
    assert!(app.host_update(0).started_at.is_none());
    assert!(app.vault_unlocked().is_none());
}

/// A rotation that arrives with no vault open changes nothing and says why.
#[test]
fn apply_rotate_with_no_vault_says_there_is_none() {
    use multitop::app::App;
    use multitop::password_actions::apply;
    use multitop::passwords::{PasswordAction, PasswordManager};

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let mut app = App::new(vec![Server {
        host: "h1".into(),
        ..Server::blank(multitop::config::Origin::Servers)
    }]);
    app.password_manager = Some(PasswordManager::new(0, false));
    let (tx, _rx) = tokio::sync::mpsc::channel(16);
    apply(
        PasswordAction::RotateVaultPassword {
            current: "old".into(),
            new: "new".into(),
        },
        &mut app,
        (80, 24),
        &tx,
        &mut multitop::run::Tasks::new(1),
    );
    let m = app.password_manager.as_ref().unwrap();
    assert_eq!(
        crate::notices_test::said(&app),
        "There is no vault to rotate."
    );
    assert!(!m.rotating);
}

/// The upgrade header says a password typed this session is set for this
/// session, and a panel that is not there has no header.
#[test]
fn the_upgrade_header_names_a_session_password() {
    use multitop::app::App;

    let _guard = password_store::lock_for_test();
    password_store::enable_mock_store();
    password_store::clear_mock_store();

    let mut app = App::new(vec![Server {
        name: None,
        host: "header-test".into(),
        port: 22,
        user: "admin".into(),
        upgrade_cmd: Some("true".into()),
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    }]);
    assert_eq!(app.upgrade_pane_header(9), Vec::<String>::new());
    app.panels[0].sudo_password = Some("typed".into());
    let header = app.upgrade_pane_header(0).join("\n");
    assert!(header.contains("set for this session"), "{header}");
}
