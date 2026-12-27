//! The `App` as it starts: what the config file and the state file each
//! contribute, the vault probe and the theme named on the command line.
//! Split from `event_loop.rs` for the line cap.

use crate::app::App;
use crate::config::Server;
use crate::notices::{About, Level, Topic};
use crate::panel_keys::server_on;

/// What the config file contributes at startup: the history cap, the banner
/// style, the alert thresholds -- and the plaintext passwords it must not
/// keep. Passwords are loaded on-demand via `Panel::ensure_sudo_password()`
/// when the user initiates an upgrade, not here, so an app launch never
/// raises an OS keychain dialog.
fn apply_config(app: &mut App, config_path: &std::path::Path) {
    if let Ok(cfg) = crate::config::load(config_path) {
        app.upgrade_history_lines = cfg.upgrade_history_lines;
        app.banner_style = cfg.banner_style;
        // The ring was created at the default capacity; the config's value is
        // what the streaming log must honour.
        for p in &mut app.panels {
            p.last_upgrade.set_cap(cfg.upgrade_history_lines);
        }
        // A value below the floor was raised rather than obeyed, because
        // obeying it would have made the Upgrade pane silently swallow every
        // line -- including the warnings that name a lock file to remove. Said
        // out loud: the file still asks for something it will not get, and only
        // the user can put that right.
        if let Some(asked) = cfg.history_lines_raised_from {
            let text = format!(
                "config: upgrade_history_lines = {asked} would leave the Upgrade pane \
             with nothing to show; using {} instead.",
                cfg.upgrade_history_lines
            );
            app.say(About::App, Topic::HistoryLines, Level::Warning, text);
        }
        // A sudo password in config.toml is plaintext on disk and was never
        // even read. Move any we find into the OS credential store and delete
        // them from the file, once, so the unsupported mechanism cannot linger.
        if !cfg.plaintext_passwords.is_empty() {
            crate::password_actions::port_plaintext_passwords(
                app,
                config_path,
                &cfg.plaintext_passwords,
            );
        }
        app.alert_cpu = cfg.alert_cpu;
        app.alert_mem = cfg.alert_mem;
        app.alert_disk = cfg.alert_disk;
        app.alert_targets = cfg.alerts;
    }
}

/// What the state file restores: the last update, the filter, the sort, the
/// selected panel, each panel's view, the saved filters -- and a notice when
/// the file could not be read, because that is not a first run.
fn restore_state(app: &mut App, config_path: &std::path::Path) {
    let loaded = crate::state::load_state(config_path);
    app.last_update = loaded.state.last_update;
    app.host_updates = loaded.state.hosts;
    app.upgrade_started_at = loaded.state.upgrade_started_at;
    if let Some(q) = loaded.state.filter_query {
        app.filter_query = q;
    }
    if let Some(s) = loaded.state.sort {
        match s.as_str() {
            "mem" | "memory" => app.sort = multitop_agent::SortBy::Mem,
            "cpu" => app.sort = multitop_agent::SortBy::Cpu,
            _ => {}
        }
    }
    // The panels' own keys first; a file that has none was written by an older
    // version, and its accounts mean the servers.
    let keys = crate::panel_keys::panel_keys(&app.panels);
    let keyed = |key: &str| keys.iter().position(|k| k == key);
    let selected = match (&loaded.state.selected_panel, &loaded.state.selected_host) {
        (Some(key), _) => keyed(key),
        (None, Some(host)) => server_on(&app.panels, host),
        (None, None) => None,
    };
    if let Some(idx) = selected {
        app.selected_panel = idx;
    }
    let old_file = loaded.state.panels.is_empty();
    let views = if old_file {
        loaded.state.views
    } else {
        loaded.state.panels
    };
    for (name, view_str) in views {
        let idx = if old_file {
            server_on(&app.panels, &name)
        } else {
            keyed(&name)
        };
        if let (Some(idx), Ok(mode)) = (idx, view_str.parse::<crate::panel::Mode>()) {
            // Stored task-backed views restart as Monitor (see for_startup).
            app.panels[idx].mode = mode.for_startup();
        }
    }
    app.saved_filters = loaded.state.saved_filters;
    // A state file that could not be read is not a first run, and saying
    // nothing made the two identical on screen while the next write destroyed
    // the evidence.
    if let Some(notice) = loaded.notice {
        app.say(About::App, Topic::StateLoad, Level::Error, notice);
    }
}

/// The index of the theme named `name`, case-insensitively.
fn theme_index(name: &str) -> Option<usize> {
    multitop_agent::color::THEMES
        .iter()
        .position(|t| t.name.eq_ignore_ascii_case(name))
}

/// The `App` as it starts: the config's contribution, the state file's, the
/// vault probe and the theme named on the command line.
pub(super) fn boot_app(
    servers: &[Server],
    config_path: &std::path::Path,
    initial_theme: Option<&str>,
    clipboard: crate::clipboard::Clipboard,
) -> App {
    let mut app = boot_app_with(
        servers,
        config_path,
        initial_theme,
        crate::background::detect(),
    );
    app.clipboard = clipboard;
    app
}

/// The boot path, with the background supplied.
///
/// The seam exists because the wiring is the part that breaks: for one commit
/// this detected a background, stored it, and then rendered with the view built
/// in `App::new` — before detection ran, against a default. Every module's own
/// test passed. A test that calls `rebuild_palette_view` itself cannot see that,
/// because it IS the rebuild, so the only way to test the connection is to drive
/// the function that makes it and let the background in from outside.
pub(super) fn boot_app_with(
    servers: &[Server],
    config_path: &std::path::Path,
    initial_theme: Option<&str>,
    background: crate::background::Background,
) -> App {
    let mut app = App::new(servers.to_vec());
    app.config_path = Some(config_path.to_path_buf());
    apply_config(&mut app, config_path);
    restore_state(&mut app, config_path);
    app.vault = crate::vault::create_vault(config_path).map(std::sync::Arc::new);
    if let Some(idx) = initial_theme.and_then(theme_index) {
        app.theme_idx = idx;
    }
    // Last, so it runs against a fully built App: the probe is a real terminal
    // read, and doing it after the theme is settled means the value is stored
    // once against the theme that will actually be used. The alternative --
    // querying per frame -- would put a terminal round trip in the render path
    // for an answer that cannot change while the process runs.
    // Detect, then REBUILD. The view was built in `App::new` against a default
    // background, so setting the detected one is not enough -- without this the
    // app detects the background correctly and then renders as though it had
    // not, and no test noticed, because nothing asserted the two were connected.
    app.background = background;
    app.rebuild_palette_view();
    app
}

#[cfg(test)]
mod tests {
    //! The boot path, driven end to end, because that is the only way to see the
    //! wiring.
    //!
    //! A test that calls `rebuild_palette_view` itself proves the function works
    //! and cannot prove anything calls it — and for one commit the app detected a
    //! background, stored it, and then rendered with a view built before the
    //! detection, while every one of those tests stayed green. The assertion
    //! here goes through `boot_app_with`, which is the function that has to make
    //! the connection, so removing the rebuild fails this test.

    use super::boot_app_with;
    use crate::background::Background;
    use crate::config::Server;
    use multitop_agent::adapt::MIN_TEXT_CONTRAST;
    use multitop_agent::surface::Rgb;

    /// A near-white terminal: the case the whole feature exists for.
    const LIGHT: Rgb = Rgb::new(252, 252, 250);

    fn config_in(dir: &std::path::Path) -> std::path::PathBuf {
        let path = dir.join("config.toml");
        std::fs::write(&path, "").expect("write an empty config");
        path
    }

    fn server(host: &str) -> Server {
        Server {
            name: None,
            host: host.to_string(),
            port: 0,
            user: "a".to_string(),
            upgrade_cmd: Some("true".to_string()),
            custom_command: None,
            mcp: None,
            origin: crate::config::Origin::Servers,
        }
    }

    #[test]
    fn the_boot_path_adapts_the_palette_to_the_background_it_detected() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let app = boot_app_with(
            &[server("alpha")],
            &config_in(dir.path()),
            None,
            Background::Reported(LIGHT),
        );
        // Read the app's OWN view. A freshly built one would prove the module,
        // not the wiring.
        let drawn = app.current_theme();
        for (name, escape) in [
            ("primary", drawn.primary()),
            ("secondary", drawn.secondary()),
            ("muted", drawn.muted()),
            ("text", drawn.text()),
            ("meter_low", drawn.meter_low()),
            ("meter_mid", drawn.meter_mid()),
            ("meter_high", drawn.meter_high()),
        ] {
            let colour = Rgb::from_ansi(escape)
                .unwrap_or_else(|| panic!("{name} is not a colour: {escape:?}"));
            assert!(
                colour.contrast_ratio(LIGHT) >= MIN_TEXT_CONTRAST,
                "after boot on a light terminal, {name} is {:.2}:1: {escape:?}",
                colour.contrast_ratio(LIGHT)
            );
        }
    }

    #[test]
    fn boot_stores_the_background_it_was_given() {
        // The other half of the same connection, and the half that is easy to
        // believe without checking: a stored background nobody reads is the
        // silent version of the bug above.
        let dir = tempfile::tempdir().expect("a temp dir");
        let app = boot_app_with(
            &[server("alpha")],
            &config_in(dir.path()),
            None,
            Background::Reported(LIGHT),
        );
        assert_eq!(app.background, Background::Reported(LIGHT));
    }
}

#[cfg(test)]
mod restore_tests {
    use super::restore_state;
    use crate::app::App;
    use crate::config::{CustomCommand, Origin, Server, PANEL_INTERVAL};
    use crate::panel::Mode;
    use crate::password_store::account;
    use crate::state::{save_state, AppState};

    /// What the last session left -- the query, a sort spelled `memory`, the
    /// selected host and each host's view -- comes back on the hosts it names:
    /// a task-backed view as Monitor, a view name it does not know ignored.
    #[test]
    fn the_last_sessions_state_comes_back_on_the_hosts_it_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let server = |h: &str| Server {
            host: h.to_string(),
            ..Server::blank(crate::config::Origin::Servers)
        };
        let (a, b, c) = (server("a"), server("b"), server("c"));
        let mut state = AppState {
            filter_query: Some("db".into()),
            sort: Some("memory".into()),
            selected_host: Some(account(&b)),
            saved_filters: vec!["web".into()],
            ..AppState::default()
        };
        state.views.insert(account(&a), "graphs".into());
        state.views.insert(account(&b), "docker".into());
        state.views.insert(account(&c), "no-such-view".into());
        state
            .views
            .insert("gone@nowhere:22".into(), "graphs".into());
        save_state(&path, &state, &crate::state::Durability::Sync).unwrap();

        let mut app = App::new(vec![a, b, c]);
        app.panels[2].mode = Mode::Graphs;
        restore_state(&mut app, &path);
        assert_eq!(app.filter_query, "db");
        assert_eq!(app.sort, multitop_agent::SortBy::Mem);
        assert_eq!(app.selected_panel, 1);
        assert_eq!(app.saved_filters, vec!["web"]);
        let modes: Vec<_> = app.panels.iter().map(|p| p.mode).collect();
        assert_eq!(modes, vec![Mode::Graphs, Mode::Monitor, Mode::Graphs]);

        state.sort = Some("cpu".into());
        save_state(&path, &state, &crate::state::Durability::Sync).unwrap();
        restore_state(&mut app, &path);
        assert_eq!(app.sort, multitop_agent::SortBy::Cpu);
        state.sort = Some("bogus".into());
        save_state(&path, &state, &crate::state::Durability::Sync).unwrap();
        restore_state(&mut app, &path);
        assert_eq!(
            app.sort,
            multitop_agent::SortBy::Cpu,
            "an unknown sort keeps the last"
        );
    }

    /// `ann` on `box.example`: the account every row below is on.
    fn server_row() -> Server {
        Server {
            host: "box.example".into(),
            user: "ann".into(),
            port: 22,
            ..Server::blank(Origin::Servers)
        }
    }

    /// The user's own panel, running `line` on that account.
    fn own_row(line: &str) -> Server {
        Server {
            custom_command: Some(CustomCommand {
                line: line.into(),
                every: PANEL_INTERVAL,
            }),
            origin: Origin::Panels,
            ..server_row()
        }
    }

    /// The program left with `modes` and `selected`, then started again.
    fn restarted(
        rows: &[Server],
        modes: &[Mode],
        selected: usize,
        config_path: &std::path::Path,
    ) -> App {
        let mut app = App::new(rows.to_vec());
        app.config_path = Some(config_path.to_path_buf());
        for (panel, mode) in app.panels.iter_mut().zip(modes) {
            panel.mode = *mode;
        }
        app.selected_panel = selected;
        app.persist_state();
        started(rows, config_path)
    }

    fn started(rows: &[Server], config_path: &std::path::Path) -> App {
        let mut app = App::new(rows.to_vec());
        restore_state(&mut app, config_path);
        app
    }

    fn modes(app: &App) -> Vec<Mode> {
        app.panels.iter().map(|p| p.mode).collect()
    }

    /// A server and an own panel on its account shared one saved name: the
    /// panel's view was written over the server's, and a selected panel came
    /// back as the server (MON.PANELKEY).
    #[test]
    fn a_server_and_an_own_panel_on_one_account_each_come_back_as_they_were() {
        let dir = tempfile::tempdir().unwrap();
        let rows = [server_row(), own_row("sensors")];
        let app = restarted(
            &rows,
            &[Mode::Graphs, Mode::Fetch],
            1,
            &dir.path().join("config.toml"),
        );
        assert_eq!(app.panels[0].mode, Mode::Graphs, "the server's view");
        assert_eq!(app.selected_panel, 1, "the own panel was selected");
    }

    #[test]
    fn two_own_panels_with_one_command_each_keep_their_place() {
        let dir = tempfile::tempdir().unwrap();
        let rows = [own_row("sensors"), own_row("sensors")];
        let app = restarted(
            &rows,
            &[Mode::Graphs, Mode::Monitor],
            1,
            &dir.path().join("config.toml"),
        );
        assert_eq!(modes(&app), [Mode::Graphs, Mode::Monitor]);
        assert_eq!(app.selected_panel, 1);
    }

    /// A file of an older version names accounts only. They mean the server,
    /// also when an own panel on the account stands before it.
    #[test]
    fn the_names_of_an_older_version_go_to_the_server_row() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            crate::state::state_file_path(&path),
            "selected_host = \"ann@box.example:22\"\n\n[views]\n\"ann@box.example:22\" = \"graphs\"\n",
        )
        .unwrap();
        let app = started(&[own_row("sensors"), server_row()], &path);
        assert_eq!(modes(&app), [Mode::Monitor, Mode::Graphs]);
        assert_eq!(app.selected_panel, 1);
    }

    /// The version before this one reads `views` and `selected_host`, so both
    /// are still written, with the server's own view. The command stays out of
    /// the file: it can hold a private host or a key.
    #[test]
    fn the_file_still_says_the_servers_view_under_the_old_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        restarted(
            &[server_row(), own_row("probe --key s3cret")],
            &[Mode::Graphs, Mode::Fetch],
            0,
            &path,
        );
        let text = std::fs::read_to_string(crate::state::state_file_path(&path)).unwrap();
        let file: toml::Table = text.parse().unwrap();
        assert_eq!(
            file["views"].as_table().unwrap()["ann@box.example:22"].as_str(),
            Some("graphs")
        );
        assert_eq!(file["selected_host"].as_str(), Some("ann@box.example:22"));
        assert!(!text.contains("s3cret"), "{text}");
    }
}
