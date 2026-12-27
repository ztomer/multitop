//! What Settings writes when hosts came from the command line: never those
//! hosts, and never over the file's own `[[servers]]` (MON.SAVECLIHOSTS).
//!
//! From the arguments to the bytes of the file: the rows are the ones
//! `resolve_servers` returns, and the keys go through the real handler.

use super::*;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use multitop::app::{App, Msg};
use multitop::password_store;
use multitop::run::{handle_key, Tasks};
use std::sync::Arc;
use tokio::sync::{mpsc, watch};

const FILE: &str = r#"# My machines. Keep these notes.
theme = "Kare"

# The media box. Reboots on Sundays.
[[servers]]
host = "media"
port = 22
user = "admin"

# Spare box.
[[servers]]
host = "spare"
port = 2222
user = "admin"
"#;

const REFUSED: &str = "Given on the command line: only passwords can be changed here.";

/// Three entries, of which the second is not shown: `@` is the first's host,
/// `%` the second's.
const PARTLY_SHOWN: &str = r#"# My machines. Keep these notes.
theme = "Kare"

# The media box. Reboots on Sundays.
[[servers]]
host = "@"
user = "admin"

# This desk. Not always worth a panel.
[[servers]]
host = "%" # by its address
user = "me"
room = "attic"

# Spare box.
[[servers]]
host = "spare"
port = 2222
user = "admin"
"#;

struct Started {
    app: App,
    tasks: Tasks,
    tx: mpsc::Sender<Msg>,
    dims: Arc<watch::Receiver<(u16, u16)>>,
    dir: tempfile::TempDir,
    // Held to the end: the credential store is the process's.
    _store: tokio::sync::MutexGuard<'static, ()>,
}

impl Started {
    /// multitop started with `args` beside a configuration file of `FILE`,
    /// with Settings open.
    async fn with(args: &[&str]) -> Self {
        Self::on(FILE, args, true).await
    }

    /// The same beside `file`. `sampled` is false for a build whose agent
    /// cannot sample its own machine, which leaves local rows out.
    async fn on(file: &str, args: &[&str], sampled: bool) -> Self {
        let store = password_store::lock_for_test_async().await;
        password_store::enable_mock_store();
        password_store::clear_mock_store();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, file).unwrap();
        std::fs::write(dir.path().join("ssh_config"), "Host new-1\n  User admin\n").unwrap();
        std::env::set_var("MULTITOP_SSH_CONFIG", dir.path().join("ssh_config"));

        let Startup::Run(opts) = parse_cli(args.iter().map(ToString::to_string)) else {
            panic!("{args:?} did not start");
        };
        let (servers, _) = resolve_servers(&opts, &path).unwrap();
        let servers = ssh::keep_samplable(servers, sampled, &mut std::io::sink());
        let tasks = Tasks::new(servers.len());
        let mut app = App::new(servers);
        app.config_path = Some(path);
        app.durability = multitop::state::Durability::Skip(Arc::default());
        let mut started = Self {
            app,
            tasks,
            tx: mpsc::channel(64).0,
            dims: Arc::new(watch::channel((80, 24)).1),
            dir,
            _store: store,
        };
        started.press(&[KeyCode::Char('e')]);
        started
    }

    fn press(&mut self, keys: &[KeyCode]) {
        for &code in keys {
            handle_key(
                KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Press),
                &mut self.app,
                (80, 24),
                &self.dims,
                &self.tx,
                &mut self.tasks,
            );
        }
    }

    fn file(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("config.toml")).unwrap()
    }

    /// What the Settings screen answers.
    fn notice(&self) -> String {
        let texts: Vec<&str> = self
            .app
            .notices
            .all()
            .iter()
            .map(|n| n.text.as_str())
            .collect();
        texts.join("\n")
    }

    /// The hosts a restart without arguments shows, the notes still there.
    fn reloaded(&self) -> Vec<String> {
        let file = self.file();
        assert!(file.contains("Keep these notes"), "{file}");
        let config = config::parse(&file).unwrap_or_else(|e| panic!("{}:\n{file}", e.0));
        config.servers.into_iter().map(|s| s.host).collect()
    }
}

const E: KeyCode = KeyCode::Char('e');
const D: KeyCode = KeyCode::Char('d');
const Y: KeyCode = KeyCode::Char('y');
const DOWN: KeyCode = KeyCode::Down;
const ENTER: KeyCode = KeyCode::Enter;

#[tokio::test]
async fn beside_the_local_row_the_files_servers_are_still_edited() {
    let a = [KeyCode::Char('a'), KeyCode::Char('x'), ENTER];
    let cases: [(&str, &[KeyCode], &[&str]); 4] = [
        ("add", &a, &["media", "spare", "x"]),
        (
            "edit",
            &[DOWN, E, KeyCode::Char('2'), ENTER],
            &["media2", "spare"],
        ),
        ("delete", &[DOWN, D, Y], &["spare"]),
        (
            "import",
            &[KeyCode::Char('i')],
            &["media", "spare", "new-1"],
        ),
    ];
    for (what, keys, hosts) in cases {
        let mut m = Started::with(&["--local"]).await;
        m.press(keys);
        assert_eq!(m.reloaded(), hosts, "{what}: {}", m.notice());
        assert_eq!(m.app.panels[0].server.host, "localhost", "{what}");
    }
    let mut m = Started::with(&["--local"]).await;
    m.press(&[DOWN, E, ENTER]);
    assert!(m.notice().contains("saved"), "{}", m.notice());
    assert_eq!(m.file(), FILE, "a save that changed nothing");
}

#[tokio::test]
async fn the_local_row_is_not_deleted_in_settings() {
    let mut m = Started::with(&["--local"]).await;
    m.press(&[D]);
    assert_eq!(m.notice(), REFUSED);
    m.press(&[Y]);
    assert_eq!(m.file(), FILE);
    assert_eq!(m.app.panels.len(), 3);
}

/// Edit reaches the password and nothing else: no other key of the form moves
/// off it, and neither the row nor the file changes.
#[tokio::test]
async fn a_host_from_the_command_line_can_be_given_a_password() {
    for args in [
        &["--local"][..],
        &["--remote", "one,two"],
        &["--local-only"],
    ] {
        for open in [ENTER, E] {
            let mut m = Started::with(args).await;
            let before = m.app.servers();
            let typed = [
                KeyCode::Tab,
                KeyCode::Char('p'),
                KeyCode::Up,
                KeyCode::Char('w'),
            ];
            m.press(&[open]);
            m.press(&typed);
            m.press(&[DOWN, ENTER]);
            assert_eq!(m.app.servers(), before, "{args:?}");
            assert_eq!(m.file(), FILE, "{args:?}");
            let saved = password_store::load(&before[0]).unwrap();
            assert_eq!(saved.as_deref(), Some("pw"), "{args:?}: {}", m.notice());

            // The offer to create a vault, declined. Then emptied, it is taken
            // back, as for any other host.
            m.press(&[KeyCode::Esc]);
            m.press(&[open, KeyCode::Backspace, KeyCode::Backspace, ENTER]);
            assert_eq!(password_store::load(&before[0]).unwrap(), None, "{args:?}");
            assert_eq!(m.file(), FILE, "{args:?}");
        }
    }
}

/// An entry the program left out of the list is not one the user deleted: it
/// stays, with its notes and its place (MON.SAVEDROPSROWS).
#[tokio::test]
async fn a_save_keeps_the_entries_that_are_not_shown() {
    let a = [KeyCode::Char('a'), KeyCode::Char('x'), ENTER];
    // A second local entry, and one this build's agent cannot sample.
    for (first, hidden, sampled) in [
        ("localhost", "127.0.0.1", true),
        ("media", "localhost", false),
    ] {
        let file = PARTLY_SHOWN.replace('@', first).replace('%', hidden);
        let kept =
            &file[file.find("# This desk").unwrap()..file.find("# Spare box").unwrap()].trim_end();
        let edited = format!("{first}2");
        let cases: [(&str, &[KeyCode], &[&str]); 6] = [
            ("save", &[E, ENTER], &[first, hidden, "spare"]),
            ("add", &a, &[first, hidden, "spare", "x"]),
            (
                "edit",
                &[E, KeyCode::Char('2'), ENTER],
                &[&edited, hidden, "spare"],
            ),
            ("delete", &[D, Y], &[hidden, "spare"]),
            ("delete last", &[DOWN, D, Y], &[first, hidden]),
            (
                "import",
                &[KeyCode::Char('i')],
                &[first, hidden, "spare", "new-1"],
            ),
        ];
        for (what, keys, hosts) in cases {
            let mut m = Started::on(&file, &[], sampled).await;
            assert_eq!(m.app.panels.len(), 2, "{what}");
            m.press(keys);
            assert_eq!(
                m.reloaded(),
                hosts,
                "{what} beside {hidden}: {}",
                m.notice()
            );
            assert!(
                m.file().contains(kept),
                "{what} beside {hidden}:\n{}",
                m.file()
            );
        }
    }
}

/// The file's servers were never read, so there is nothing right to write.
#[tokio::test]
async fn a_list_from_the_command_line_is_not_saved_over_the_files() {
    let starts: [&[&str]; 3] = [
        &["--remote", "one,two"],
        &["--local", "--remote", "one"],
        &["--local-only"],
    ];
    for args in starts {
        for key in ['a', 'd', 'i'] {
            let mut m = Started::with(args).await;
            let shown = m.app.panels.len();
            m.press(&[KeyCode::Char(key)]);
            let said = m.notice();
            m.press(&[KeyCode::Char('x'), Y, ENTER]);
            assert_eq!(m.file(), FILE, "{args:?} {key:?}");
            assert_eq!(said, REFUSED, "{args:?} {key:?}");
            assert_eq!(m.app.panels.len(), shown, "{args:?} {key:?}");
        }
    }
}
