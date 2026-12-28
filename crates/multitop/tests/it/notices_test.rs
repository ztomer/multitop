//! What the app has to say is said once, where it belongs, and nothing of it is
//! lost before somebody read it (MON.READINGS).

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use multitop::app::{App, Msg, Overlay, VaultState};
use multitop::config::{Origin, Server};
use multitop::notices::{About, Level, Topic};
use multitop::passwords::PasswordManager;
use multitop_agent::proto::Payload;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use tokio::sync::{mpsc, watch};

/// Divert the credential store before a handler can touch it.
fn isolate_keychain() -> tokio::sync::MutexGuard<'static, ()> {
    let guard = multitop::password_store::lock_for_test();
    multitop::password_store::enable_mock_store();
    multitop::password_store::clear_mock_store();
    guard
}

const NOT_SAVED: &str = "could not save upgrade state (Permission denied) -- an interrupted run \
                         will not be detectable after a restart.";

/// All that the app has said and nobody has ended, whatever it is about.
pub fn said(app: &App) -> String {
    let texts: Vec<&str> = app.notices.all().iter().map(|n| n.text.as_str()).collect();
    texts.join("\n")
}

fn app(hosts: &[&str]) -> App {
    let rows = hosts.iter().map(|host| Server {
        host: (*host).to_string(),
        user: "ann".into(),
        port: 22,
        ..Server::blank(Origin::Servers)
    });
    App::new(rows.collect())
}

fn screen(app: &mut App, cols: u16, rows: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(cols, rows)).unwrap();
    term.draw(|f| multitop::ui::draw(f, app)).unwrap();
    let cells = term.backend().buffer().content();
    let symbols: Vec<&str> = cells.iter().map(ratatui::buffer::Cell::symbol).collect();
    let rows = symbols.chunks(usize::from(cols)).map(<[&str]>::concat);
    rows.collect::<Vec<_>>().join("\n")
}

/// The same words with the line breaks and borders taken out.
fn prose(screen: &str) -> String {
    let words = screen.split(|c: char| c.is_whitespace() || c == '\u{2502}');
    words
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn press(app: &mut App, keys: &[KeyCode]) {
    let (tx, _rx) = mpsc::channel::<Msg>(16);
    let dims = Arc::new(watch::channel((80, 24)).1);
    let mut tasks = multitop::run::Tasks::new(app.panels.len());
    for key in keys {
        let key = KeyEvent::new(*key, KeyModifiers::NONE);
        multitop::run::handle_key(key, app, (80, 24), &dims, &tx, &mut tasks);
    }
}

/// Five matters of one host, the first the least serious.
fn five(app: &mut App) {
    let matters = [
        (Topic::Interval, Level::Information),
        (Topic::StateLoad, Level::Warning),
        (Topic::StateSave, Level::Error),
        (Topic::VaultSeed, Level::Error),
        (Topic::Import, Level::Error),
    ];
    for (n, (topic, level)) in matters.into_iter().enumerate() {
        let text = format!("notice {n} has a few more words than fit a row of forty.");
        app.say_of_host(0, topic, level, text);
    }
}

/// A panel kept four and dropped the oldest, which nobody had seen. All five
/// stay until the list has shown them to their end.
#[test]
fn five_notices_to_one_host_are_all_there_until_they_are_read() {
    let _keychain = isolate_keychain();
    let mut app = app(&["alpha", "beta"]);
    five(&mut app);
    assert_eq!(app.host_notices(0).len(), 5);
    let of_beta = app.host_notices(1);
    assert!(of_beta.is_empty(), "expected none about beta: {of_beta:?}");

    press(&mut app, &[KeyCode::Char('n')]);
    let first = screen(&mut app, 40, 12);
    assert!(first.contains("notice 4"), "the newest error:\n{first}");
    assert!(!first.contains("notice 0"), "{first}");
    assert!(first.contains("more rows"), "{first}");
    // Closed here, only what was on the screen to its end is done.
    let mut closed = first.clone();
    press(&mut app, &[KeyCode::Esc]);
    assert_eq!(app.overlay, Overlay::None);
    let left = said(&app);
    for n in 0..5 {
        let gone = !left.contains(&format!("notice {n}"));
        assert!(
            !gone || first.contains(&format!("notice {n}")),
            "{n}:\n{first}"
        );
    }
    assert!(
        left.contains("notice 0") && !left.contains("notice 4"),
        "{left}"
    );

    press(&mut app, &[KeyCode::Char('N')]);
    while !left.lines().all(|text| closed.contains(&text[..8])) {
        closed.push_str(&screen(&mut app, 40, 12));
        press(&mut app, &[KeyCode::PageDown]);
    }
    let end = screen(&mut app, 40, 12);
    assert!(!end.contains("more row"), "{end}");
    press(&mut app, &[KeyCode::Char('q')]);
    assert_eq!(said(&app), "", "all were read");
    press(&mut app, &[KeyCode::Char('n')]);
    let empty = screen(&mut app, 40, 12);
    assert!(empty.contains("Nothing to read."), "{empty}");
}

/// The list says what each is about, how serious it is, and when it was said.
#[test]
fn the_list_names_the_subject_the_level_and_the_time() {
    let _keychain = isolate_keychain();
    let mut app = app(&["alpha"]);
    app.clock = || std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    app.say(About::App, Topic::StateSave, Level::Error, NOT_SAVED);
    five(&mut app);
    app.clock = || std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000 + 7 * 60);
    app.say(About::Settings, Topic::Banner, Level::Information, "wide");
    press(&mut app, &[KeyCode::Char('n')]);
    let list = screen(&mut app, 100, 40);
    for line in [
        "error \u{b7} app \u{b7} 7 min ago",
        "warning \u{b7} ann@alpha:22 \u{b7} 7 min ago",
        "information \u{b7} settings \u{b7} just now",
    ] {
        assert!(list.contains(line), "{line}:\n{list}");
    }
    // Every movement stays inside what there is.
    let keys = [
        KeyCode::End,
        KeyCode::Up,
        KeyCode::Char('k'),
        KeyCode::Down,
        KeyCode::Char('j'),
        KeyCode::PageUp,
        KeyCode::Home,
        KeyCode::Char('x'),
    ];
    for key in keys {
        press(&mut app, &[key]);
        assert_eq!(screen(&mut app, 100, 40), list, "{key:?}");
    }
}

/// The list was full: it says so, where the notices would have been.
#[test]
fn the_list_says_how_many_it_had_to_drop() {
    let _keychain = isolate_keychain();
    let mut app = app(&["alpha"]);
    for n in 0..66 {
        let topic = Topic::SavedPassword(format!("ann@host-{n}:22"));
        app.say(About::App, topic, Level::Information, format!("notice {n}"));
    }
    app.say_of_host(7, Topic::Interval, Level::Error, "of no host".into());
    assert_eq!(app.notices.all().len(), 64);
    press(&mut app, &[KeyCode::Char('n'), KeyCode::End]);
    let end = screen(&mut app, 80, 24);
    assert!(end.contains("notice 2 "), "the oldest there is:\n{end}");
    assert!(end.contains("2 older notices dropped unread"), "{end}");
}

/// It was a line in every panel: with three hosts, three times.
#[test]
fn a_notice_about_the_app_is_drawn_once_whatever_is_on_screen() {
    let _keychain = isolate_keychain();
    let mut app = app(&["alpha", "beta", "gamma"]);
    app.say(About::App, Topic::StateSave, Level::Error, NOT_SAVED);
    app.panels[1].last_upgrade.push("a line of the log".into());
    for (what, keys) in [
        ("stats", vec![]),
        ("graphs", vec![KeyCode::Char('g')]),
        ("upgrade", vec![KeyCode::Char('u')]),
        ("one host", vec![KeyCode::Char('z')]),
    ] {
        press(&mut app, &keys);
        let screen = screen(&mut app, 120, 35);
        let count = prose(&screen).matches(NOT_SAVED).count();
        assert_eq!(count, 1, "{what}:\n{screen}");
        assert!(
            screen.contains("\u{2717} could not save"),
            "{what}:\n{screen}"
        );
        assert!(screen.contains("[N] read"), "{what}:\n{screen}");
    }
    app.focused_panel = None;
    app.filter_query = "nobody".into();
    let none = screen(&mut app, 80, 24);
    assert_eq!(prose(&none).matches(NOT_SAVED).count(), 1, "{none}");
    assert!(none.contains("No host matches"), "{none}");
}

/// A frame for every host: three figure rows, and processes down to the last row.
fn feed(app: &mut App, dims: (u16, u16)) {
    let snap = multitop_agent::render::Snapshot {
        cpu_pct: Some(23.0),
        mem: multitop_agent::proc::Usage::new(32 << 20, 21 << 20),
        disk: multitop_agent::proc::Usage::new(500 << 20, 377 << 20),
        procs: (0..9)
            .map(|pid| multitop_agent::proc::Proc {
                pid,
                name: "postgres".into(),
                cpu: 5.0,
                mem: 80_000_000,
            })
            .collect(),
        ..Default::default()
    };
    for panel in 0..app.panels.len() {
        let (gen, epoch) = (app.panels[panel].gen, app.panels_epoch);
        let payload = Payload::Monitor(snap.clone());
        app.apply(Msg::Packet {
            panel,
            gen,
            epoch,
            payload,
            dims,
        });
    }
}

/// Two hosts at 40x12: a pane is five rows. The notices of the app and of a host
/// leave each its processor row, and say how many they are.
#[test]
fn notices_leave_a_low_pane_its_figures_and_are_counted() {
    let _keychain = isolate_keychain();
    let mut app = app(&["alpha", "beta"]);
    app.say(About::App, Topic::StateSave, Level::Error, NOT_SAVED);
    five(&mut app);
    let size = ratatui::layout::Size::new(40, 12);
    assert_eq!(multitop::ui::strip_rows(&app, size), 1);
    feed(&mut app, (40, 5));
    let low = screen(&mut app, 40, 12);
    let rows: Vec<&str> = low.lines().collect();
    assert_eq!(low.matches("CPU").count(), 2, "one for each host:\n{low}");
    assert!(low.contains("\u{2717} 5 notices  [N] read"), "{low}");
    assert!(rows[10].contains("\u{2717} 1 notice  [N] read"), "{low}");

    // Too low even for that row: the count takes the keys' place.
    let tiny = screen(&mut app, 40, 4);
    assert!(tiny.lines().last().unwrap().contains("6 notices"), "{tiny}");
    // The keys come back while they ask something.
    press(&mut app, &[KeyCode::Char('/')]);
    let asking = screen(&mut app, 40, 4);
    assert!(asking.contains("Filter:"), "{asking}");
}

/// A host's notices take rows of its own pane, and its frame is rendered for
/// the rest: they pushed the processor and the memory off the top.
#[test]
fn a_hosts_notices_shorten_its_frame_and_no_other() {
    let _keychain = isolate_keychain();
    let mut app = app(&["alpha", "beta"]);
    feed(&mut app, (78, 11));
    let before = app.panels[1].view.clone();
    five(&mut app);
    feed(&mut app, (78, 11));
    assert_eq!(app.panels[1].view, before, "beta has said nothing");
    let screen = screen(&mut app, 80, 24);
    for figure in ["CPU [", "MEM [", "DSK ["] {
        assert_eq!(screen.matches(figure).count(), 2, "{figure}:\n{screen}");
    }
    assert_eq!(screen.matches("notice 4").count(), 1, "{screen}");
}

/// A filter hides a host and not that something was said about it.
#[test]
fn the_notices_of_a_hidden_host_are_counted_under_the_panels() {
    let _keychain = isolate_keychain();
    let mut app = app(&["alpha", "beta"]);
    five(&mut app);
    app.filter_query = "beta".into();
    let screen = screen(&mut app, 80, 24);
    assert!(screen.contains("\u{2717} 5 notices  [N] read"), "{screen}");
}

/// Two results of one key were glued into one text, a warning before a failure.
#[test]
fn two_results_on_the_settings_screen_are_two_and_the_failure_is_first() {
    let _keychain = isolate_keychain();
    let mut app = app(&["alpha", "beta"]);
    app.password_manager = Some(PasswordManager::new(0, false));
    let account = Topic::SavedPassword("ann@alpha:22".into());
    let saved = "Server configuration saved.";
    let failed = "Password kept for this session; save failed: locked";
    app.say(
        About::Settings,
        Topic::ServerList,
        Level::Information,
        saved,
    );
    app.say(About::Settings, account.clone(), Level::Error, failed);

    // A prompt over them: they are not read.
    app.vault_state = VaultState::Creating {
        error: None,
        in_flight: false,
    };
    screen(&mut app, 80, 24);
    app.vault_state = VaultState::Locked;
    app.notices.end_read();
    assert_eq!(app.notices.all().len(), 2);

    for (cols, rows) in [(80, 24), (40, 12)] {
        let shown = screen(&mut app, cols, rows);
        let at = |text: &str| {
            shown
                .find(text)
                .unwrap_or_else(|| panic!("{text}:\n{shown}"))
        };
        assert!(
            at("\u{2717} Password kept") < at("\u{b7} Server config"),
            "{shown}"
        );
    }
    // The next key's result takes the place of the ones read.
    press(&mut app, &[KeyCode::Char('b')]);
    assert_eq!(app.notices.all().len(), 1, "{}", said(&app));

    // What the screen had no room to show is still said when it has closed.
    app.say(About::Settings, account, Level::Error, failed);
    screen(&mut app, 24, 5);
    press(&mut app, &[KeyCode::Esc]);
    assert!(app.password_manager.is_none());
    let main = screen(&mut app, 80, 24);
    assert!(main.contains("Password kept for this session"), "{main}");
    press(&mut app, &[KeyCode::Char('e')]);
    screen(&mut app, 80, 24);
    press(&mut app, &[KeyCode::Esc]);
    assert_eq!(said(&app), "", "read there, and the screen has closed");
}

/// Ten hosts, and the answer to the last key was under the bottom edge.
#[test]
fn a_low_settings_screen_keeps_the_question_and_the_row_it_is_about() {
    let _keychain = isolate_keychain();
    let hosts: Vec<String> = (10..20).map(|n| format!("host-{n}")).collect();
    let names: Vec<&str> = hosts.iter().map(String::as_str).collect();
    let mut app = app(&names);
    app.password_manager = Some(PasswordManager::new(8, false));
    press(&mut app, &[KeyCode::Char('d')]);
    let asked = screen(&mut app, 40, 12);
    assert!(
        prose(&asked).contains("[y] confirm [Esc] cancel"),
        "{asked}"
    );
    assert!(asked.contains("> host-18"), "{asked}");
    assert!(asked.contains("Server"), "{asked}");
}

/// The next write that works ends the report of the one that did not.
#[test]
fn a_state_that_could_be_saved_after_all_ends_the_error() {
    let _keychain = isolate_keychain();
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"a file").unwrap();
    let mut app = app(&["alpha", "beta"]);
    app.config_path = Some(blocker.join("config.toml"));
    press(&mut app, &[KeyCode::Char('2')]);
    assert!(said(&app).contains("could not save upgrade state"));
    app.config_path = Some(dir.path().join("config.toml"));
    press(&mut app, &[KeyCode::Char('1')]);
    assert_eq!(said(&app), "");
}

/// A notice is about a row of the list: it stays with it, and goes with it.
#[test]
fn a_hosts_notice_goes_where_its_row_goes() {
    let _keychain = isolate_keychain();
    let mut app = app(&["alpha", "beta"]);
    five(&mut app);
    let mut rows = app.servers();
    rows.swap(0, 1);
    app.replace_panels(rows.clone());
    assert_eq!(
        (app.host_notices(0).len(), app.host_notices(1).len()),
        (0, 5)
    );
    rows[1].user = "bob".into();
    app.replace_panels(rows.clone());
    assert_eq!(app.host_notices(1).len(), 5);
    rows.pop();
    app.replace_panels(rows);
    assert_eq!(said(&app), "");
}
