use super::*;

#[test]
fn state_save_and_load_roundtrip() {
    let temp_dir = std::env::temp_dir().join("multitop_test_state");
    let _ = std::fs::create_dir_all(&temp_dir);
    let config_path = temp_dir.join("config.toml");

    let state = AppState {
        last_update: Some(1_722_000_000),
        upgrade_started_at: None,
        hosts: BTreeMap::new(),
        selected_host: None,
        filter_query: None,
        sort: None,
        views: BTreeMap::new(),
        selected_panel: None,
        panels: BTreeMap::new(),
        saved_filters: Vec::new(),
    };

    save_state(&config_path, &state, &crate::state::Durability::Sync).unwrap();
    let loaded = load_state(&config_path);

    assert_eq!(loaded.state, state);
    assert_eq!(loaded.notice, None, "a clean load says nothing");

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn per_host_records_roundtrip() {
    let temp_dir = std::env::temp_dir().join("multitop_test_state_hosts");
    let _ = std::fs::create_dir_all(&temp_dir);
    let config_path = temp_dir.join("config.toml");

    let mut hosts = BTreeMap::new();
    hosts.insert(
        "admin@web-01:22".to_string(),
        HostUpdate {
            started_at: Some(1_722_000_000),
            finished_at: Some(1_722_000_072),
            success: true,
        },
    );
    // An interrupted run: started, never finished.
    hosts.insert(
        "admin@db-02:22".to_string(),
        HostUpdate {
            started_at: Some(1_722_000_000),
            finished_at: None,
            success: false,
        },
    );

    let state = AppState {
        last_update: Some(1_722_000_072),
        upgrade_started_at: None,
        hosts,
        selected_host: None,
        filter_query: None,
        sort: None,
        views: BTreeMap::new(),
        selected_panel: None,
        panels: BTreeMap::new(),
        saved_filters: Vec::new(),
    };
    save_state(&config_path, &state, &crate::state::Durability::Sync).unwrap();
    let loaded = load_state(&config_path);

    assert_eq!(loaded.state, state);
    assert_eq!(loaded.notice, None, "a clean load says nothing");
    assert_eq!(loaded.state.hosts["admin@web-01:22"].outcome(), Outcome::Ok);
    assert_eq!(
        loaded.state.hosts["admin@web-01:22"].duration_secs(),
        Some(72)
    );
    assert_eq!(
        loaded.state.hosts["admin@db-02:22"].outcome(),
        Outcome::Interrupted
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
}

/// A state.toml written before per-host records existed must still load.
#[test]
fn legacy_state_file_without_hosts_still_loads() {
    let temp_dir = std::env::temp_dir().join("multitop_test_state_legacy");
    let _ = std::fs::create_dir_all(&temp_dir);
    let config_path = temp_dir.join("config.toml");
    std::fs::write(
        state_file_path(&config_path),
        "last_update = 1722000000\nupgrade_started_at = 1723000000\n",
    )
    .unwrap();

    let loaded = load_state(&config_path);
    assert_eq!(loaded.state.last_update, Some(1_722_000_000));
    assert_eq!(loaded.state.upgrade_started_at, Some(1_723_000_000));
    multitop_testassert::assert_empty!(loaded.state.hosts);

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn outcome_classifies_every_combination() {
    assert_eq!(HostUpdate::default().outcome(), Outcome::Never);
    assert_eq!(
        HostUpdate {
            started_at: Some(1),
            finished_at: None,
            success: false
        }
        .outcome(),
        Outcome::Interrupted
    );
    assert_eq!(
        HostUpdate {
            started_at: Some(1),
            finished_at: Some(2),
            success: true
        }
        .outcome(),
        Outcome::Ok
    );
    assert_eq!(
        HostUpdate {
            started_at: Some(1),
            finished_at: Some(2),
            success: false
        }
        .outcome(),
        Outcome::Failed
    );
}

#[test]
fn upgrade_started_at_roundtrip() {
    let temp_dir = std::env::temp_dir().join("multitop_test_started");
    let _ = std::fs::create_dir_all(&temp_dir);
    let config_path = temp_dir.join("config.toml");

    let state = AppState {
        last_update: None,
        upgrade_started_at: Some(1_723_000_000),
        hosts: BTreeMap::new(),
        selected_host: None,
        filter_query: None,
        sort: None,
        views: BTreeMap::new(),
        selected_panel: None,
        panels: BTreeMap::new(),
        saved_filters: Vec::new(),
    };

    save_state(&config_path, &state, &crate::state::Durability::Sync).unwrap();
    let loaded = load_state(&config_path);

    assert_eq!(loaded.state, state);
    assert_eq!(loaded.notice, None, "a clean load says nothing");

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn layout_state_roundtrip() {
    let temp_dir = std::env::temp_dir().join("multitop_test_layout");
    let _ = std::fs::create_dir_all(&temp_dir);
    let config_path = temp_dir.join("config.toml");

    let mut views = BTreeMap::new();
    views.insert("ztomer@198.51.100.5:22".to_string(), "docker".to_string());
    views.insert("ztomer@198.51.100.8:22".to_string(), "fetch".to_string());

    let state = AppState {
        last_update: None,
        upgrade_started_at: None,
        hosts: BTreeMap::new(),
        selected_host: Some("ztomer@198.51.100.5:22".to_string()),
        filter_query: Some("gallery".to_string()),
        sort: Some("mem".to_string()),
        views,
        selected_panel: Some("ztomer@198.51.100.5:22#bf9cf968".to_string()),
        panels: BTreeMap::from([(
            "ztomer@198.51.100.5:22#bf9cf968".to_string(),
            "graphs".to_string(),
        )]),
        saved_filters: Vec::new(),
    };

    save_state(&config_path, &state, &crate::state::Durability::Sync).unwrap();
    let loaded = load_state(&config_path);

    assert_eq!(loaded.state, state);
    assert_eq!(
        loaded.state.selected_host.as_deref(),
        Some("ztomer@198.51.100.5:22")
    );
    assert_eq!(loaded.state.filter_query.as_deref(), Some("gallery"));
    assert_eq!(loaded.state.sort.as_deref(), Some("mem"));
    assert_eq!(loaded.state.views.len(), 2);
    assert_eq!(loaded.state.views["ztomer@198.51.100.5:22"], "docker");

    let _ = std::fs::remove_dir_all(&temp_dir);
}

/// The production value fsyncs the file before the rename and the directory
/// after it; `Skip` makes neither and counts both (MON.TESTFSYNC).
#[test]
fn production_durability_syncs_file_and_directory_and_skip_syncs_neither() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let synced = || SYNCED.with(std::cell::Cell::get);

    let before = synced();
    write_atomic(&path, "a = 1\n", &Durability::default()).unwrap();
    assert_eq!(synced() - before, 2, "the file and its directory");
    assert!(matches!(Durability::default(), Durability::Sync));

    let skipped = Arc::new(AtomicUsize::new(0));
    let before = synced();
    write_atomic(&path, "a = 2\n", &Durability::Skip(Arc::clone(&skipped))).unwrap();
    assert_eq!(synced() - before, 0, "Skip made an fsync");
    assert_eq!(skipped.load(Ordering::Relaxed), 2);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a = 2\n");
}

/// A directory that cannot be opened is skipped, best effort, never an error.
#[test]
fn a_directory_that_cannot_be_opened_is_not_synced() {
    let dir = tempfile::tempdir().unwrap();
    let synced = || SYNCED.with(std::cell::Cell::get);
    let before = synced();
    Durability::Sync.sync_dir(&dir.path().join("gone"));
    assert_eq!(synced() - before, 0, "a missing directory was synced");
}
