//! `[[panels]]` entries are rows of the Settings list and stay entries of
//! their own table.
//!
//! Every write of the server list put them under `[[servers]]` as well, so one
//! edit left the user's file with each custom panel twice: once as the panel
//! they wrote and once as a server they never added (MON.SAVEPANELSASSERVERS).

use super::*;

const SERVERS: &str = r#"# My machines. Keep these notes.
theme = "Kare"

# The media box. Reboots on Sundays.
[[servers]]
host = "media"
name = "attic"
port = 22
user = "admin"
upgrade_cmd = "up"
mcp = "bin/mcp_host"
command = "uptime"
interval_s = 60
"#;

const SECOND_SERVER: &str = r#"
# Spare box.
[[servers]]
host = "spare"
port = 22
user = "admin"
"#;

const PANELS: &str = r#"
# The card, every five seconds.
[[panels]]
host = "gpu-01"
command = "nvidia-smi"   # not dmon
interval_s = 5

# No command: a second account on the media box.
[[panels]]
user = "guest"
host = "media"
"#;

impl Harness {
    fn file(&self) -> String {
        std::fs::read_to_string(self.config_path()).unwrap()
    }

    /// The file after a write: `[[panels]]` as the user wrote it, `servers`
    /// entries under `[[servers]]`, and a reload that shows what is on screen.
    fn assert_panels_untouched(&self, servers: &[&str]) {
        let file = self.file();
        assert!(file.ends_with(PANELS), "[[panels]] was rewritten:\n{file}");
        let table: toml::Table = toml::from_str(&file).unwrap();
        let hosts: Vec<&str> = table["servers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["host"].as_str().unwrap())
            .collect();
        assert_eq!(hosts, servers, "[[servers]] in:\n{file}");
        assert!(file.contains("Keep these notes"), "{file}");
        let shown: Vec<Server> = self.app.panels.iter().map(|p| p.server.clone()).collect();
        assert_eq!(
            multitop::config::parse(&file).unwrap().servers,
            shown,
            "a restart would show another list than the screen does"
        );
    }
}

#[tokio::test]
async fn editing_a_server_leaves_the_custom_panels_as_written() {
    let _guard = setup().await;
    let mut h = Harness::on_config(&format!("{SERVERS}{PANELS}"));
    h.press(KeyCode::Char('e'));
    h.press(KeyCode::Enter);
    h.press(KeyCode::Tab);
    h.type_str("2");
    h.press(KeyCode::Enter);
    h.assert_panels_untouched(&["media"]);
    let edited = &h.app.panels[0].server;
    assert_eq!(edited.user, "admin2");
    assert_eq!(
        edited.name.as_deref(),
        Some("attic"),
        "the editor does not show the name, so it cannot have been cleared there"
    );
    assert!(h.file().contains("Reboots on Sundays"), "{}", h.file());
}

#[tokio::test]
async fn adding_a_server_leaves_the_custom_panels_as_written() {
    let _guard = setup().await;
    let mut h = Harness::on_config(&format!("{SERVERS}{PANELS}"));
    h.press(KeyCode::Char('e'));
    h.press(KeyCode::Char('a'));
    h.type_str("new-box");
    for _ in 0..4 {
        h.press(KeyCode::Tab);
    }
    h.type_str("its-own");
    h.press(KeyCode::Enter);
    h.assert_panels_untouched(&["media", "new-box"]);
    assert_eq!(h.app.panels[1].sudo_password.as_deref(), Some("its-own"));
    assert_eq!(h.app.panels[2].server.host, "gpu-01");
    assert_eq!(h.app.panels[2].sudo_password, None);
}

#[tokio::test]
async fn deleting_a_server_leaves_the_custom_panels_as_written() {
    let _guard = setup().await;
    let mut h = Harness::on_config(&format!("{SERVERS}{SECOND_SERVER}{PANELS}"));
    h.press(KeyCode::Char('e'));
    h.press(KeyCode::Down);
    h.press(KeyCode::Char('d'));
    h.press(KeyCode::Char('y'));
    h.assert_panels_untouched(&["media"]);
}

#[tokio::test]
async fn importing_ssh_hosts_leaves_the_custom_panels_as_written() {
    let _guard = setup().await;
    let mut h = Harness::on_config(&format!("{SERVERS}{PANELS}"));
    h.press(KeyCode::Char('e'));
    h.press(KeyCode::Char('i'));
    assert!(h.notice().contains("Imported 1 host"), "{}", h.notice());
    h.assert_panels_untouched(&["media", "192.0.2.1"]);
}

/// A file with no `[[servers]]` does not load, so the last one stays, however
/// many custom panels are listed below it.
#[tokio::test]
async fn the_last_server_stays_whatever_panels_there_are() {
    let _guard = setup().await;
    let text = format!("{SERVERS}{PANELS}");
    let mut h = Harness::on_config(&text);
    h.press(KeyCode::Char('e'));
    h.press(KeyCode::Char('d'));
    assert!(
        h.notice().contains("last remaining server"),
        "{}",
        h.notice()
    );
    h.press(KeyCode::Char('y'));
    assert_eq!(h.file(), text);
}

/// Edit and delete on a `[[panels]]` row change nothing and say where the row
/// comes from, in full at 80 columns.
#[tokio::test]
async fn a_custom_panel_row_says_where_it_is_edited() {
    let _guard = setup().await;
    let text = format!("{SERVERS}{SECOND_SERVER}{PANELS}");
    for key in [KeyCode::Enter, KeyCode::Char('e'), KeyCode::Char('d')] {
        let mut h = Harness::on_config(&text);
        h.press(KeyCode::Char('e'));
        h.press(KeyCode::Down);
        h.press(KeyCode::Down);
        h.press(key);
        assert_eq!(
            h.notice(),
            "gpu-01 is a [[panels]] entry: edit it in the config file, then restart."
        );
        let screen = h.screen();
        assert!(screen.contains(&h.notice()), "{screen}");
        assert!(!screen.contains("Editing server"), "{key:?}:\n{screen}");
        h.press(KeyCode::Char('y'));
        assert_eq!(h.file(), text, "{key:?} then y");
        assert_eq!(h.app.panels.len(), 4);
    }
}

/// A custom panel on a server's own account runs a command of its own: the
/// password typed for the server is not handed to it when the list changes.
#[tokio::test]
async fn a_custom_panel_does_not_take_its_servers_password() {
    let _guard = setup().await;
    let panel = "\n[[panels]]\nhost = \"media\"\nuser = \"admin\"\ncommand = \"df\"\n";
    let mut h = Harness::on_config(&format!("{SERVERS}{SECOND_SERVER}{panel}"));
    h.app.panels[0].sudo_password = Some("for-the-server".to_string());
    h.press(KeyCode::Char('e'));
    h.press(KeyCode::Down);
    h.press(KeyCode::Char('d'));
    h.press(KeyCode::Char('y'));
    let passwords: Vec<_> = h
        .app
        .panels
        .iter()
        .map(|p| p.sudo_password.as_deref())
        .collect();
    assert_eq!(passwords, [Some("for-the-server"), None]);
}

/// Passwords are saved by account, so the lookup for a custom panel on a
/// server's account finds the server's. The panel does not ask.
#[tokio::test]
async fn a_custom_panel_does_not_look_up_its_servers_password() {
    let _guard = setup().await;
    let panel = "\n[[panels]]\nhost = \"media\"\nuser = \"admin\"\ncommand = \"df\"\n";
    let mut h = Harness::on_config(&format!("{SERVERS}{panel}"));
    let asked: Vec<usize> = h
        .app
        .enter_upgrade_view()
        .into_iter()
        .map(|(i, _)| i)
        .collect();
    assert_eq!(asked, [0]);
}
