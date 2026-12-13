//! `state.toml` must survive an interrupted write.
//!
//! It used to be written with `fs::write`, which truncates before writing. An
//! interruption there does not just fail to save the new value, it destroys the
//! previous one -- and the file records `upgrade_started_at`, which exists so an
//! upgrade cut short by a power loss can be reported afterwards. That value is
//! written at the moment an upgrade starts, so a power cut during the write
//! erased exactly the record power-loss detection needs.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.

use multitop::state::{load_state, save_state, AppState, HostUpdate};
use std::collections::BTreeMap;

/// A fresh scratch config path; the `#[test]` callers unwrap (a helper is
/// outside clippy's test exemption).
fn scratch(tag: &str) -> std::io::Result<std::path::PathBuf> {
    let dir = std::env::temp_dir().join(format!("mt_state_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("config.toml"))
}

fn populated() -> AppState {
    let mut hosts = BTreeMap::new();
    hosts.insert(
        "ztomer@192.168.0.33:22".to_string(),
        HostUpdate {
            started_at: Some(1_722_000_000),
            finished_at: Some(1_722_000_600),
            success: true,
        },
    );
    AppState {
        last_update: Some(1_722_000_600),
        upgrade_started_at: Some(1_722_000_000),
        hosts,
        selected_host: None,
        filter_query: None,
        sort: None,
        views: std::collections::BTreeMap::default(),
        saved_filters: vec![],
    }
}

#[test]
fn a_save_leaves_no_temporary_file_behind() {
    let cfg = scratch("tmp").expect("a scratch dir");
    save_state(&cfg, &populated(), &multitop::state::Durability::Sync).unwrap();

    let leftovers: Vec<String> = std::fs::read_dir(cfg.parent().unwrap())
        .unwrap()
        .filter_map(std::result::Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".tmp"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "a scratch file was left beside the config: {leftovers:?}"
    );

    let _ = std::fs::remove_dir_all(cfg.parent().unwrap());
}

#[test]
fn a_leftover_temp_file_does_not_block_saving() {
    let cfg = scratch("stale").expect("a scratch dir");
    // Debris of the shape a killed process leaves.
    let stale = cfg.with_extension(format!("toml.{}.tmp", std::process::id()));
    std::fs::write(&stale, b"garbage from a killed run").unwrap();

    save_state(&cfg, &populated(), &multitop::state::Durability::Sync)
        .expect("a stale scratch file must not stop a save");
    assert_eq!(load_state(&cfg).state.last_update, Some(1_722_000_600));

    let _ = std::fs::remove_dir_all(cfg.parent().unwrap());
}

#[test]
fn a_second_save_replaces_the_first_without_an_empty_window() {
    let cfg = scratch("replace").expect("a scratch dir");
    save_state(&cfg, &populated(), &multitop::state::Durability::Sync).unwrap();

    let mut next = populated();
    next.last_update = Some(1_722_999_999);
    next.upgrade_started_at = None;
    save_state(&cfg, &next, &multitop::state::Durability::Sync).unwrap();

    let loaded = load_state(&cfg);
    assert_eq!(loaded.state.last_update, Some(1_722_999_999));
    assert_eq!(loaded.state.upgrade_started_at, None);
    assert_eq!(
        loaded.state.hosts.len(),
        1,
        "host records must survive a rewrite"
    );

    let _ = std::fs::remove_dir_all(cfg.parent().unwrap());
}

/// Each save must publish a *new* file, not overwrite the old one in place.
///
/// This is the test that actually distinguishes the fix, and it is deterministic
/// rather than a race. The three above pass against the old `fs::write` too --
/// they check tidiness and round-tripping, not atomicity. A concurrent-reader
/// test does not work either: the atomic path is slower, so the writer finishes
/// before a reader samples the window often enough to be reliable.
///
/// Inode identity settles it. `fs::write` truncates and fills the same file, so
/// the inode is unchanged and a reader can see the gap. A rename publishes a
/// different file over the name, which is what makes the swap atomic on POSIX,
/// and the inode necessarily changes.
#[cfg(unix)]
#[test]
fn each_save_publishes_a_new_file_rather_than_truncating_in_place() {
    use std::os::unix::fs::MetadataExt;

    let cfg = scratch("inode").expect("a scratch dir");
    let state_file = cfg.parent().unwrap().join("state.toml");

    save_state(&cfg, &populated(), &multitop::state::Durability::Sync).unwrap();
    let first = std::fs::metadata(&state_file).unwrap().ino();

    let mut next = populated();
    next.last_update = Some(1_722_999_999);
    save_state(&cfg, &next, &multitop::state::Durability::Sync).unwrap();
    let second = std::fs::metadata(&state_file).unwrap().ino();

    assert_ne!(
        first, second,
        "the state file was rewritten in place, so a reader can observe it empty \
         between the truncate and the fill"
    );
    assert_eq!(load_state(&cfg).state.last_update, Some(1_722_999_999));

    let _ = std::fs::remove_dir_all(cfg.parent().unwrap());
}

/// Views, the sort, the selected host and the saved filters come back as they
/// were saved: at most three saved filters, and a blank query is not kept.
#[test]
fn views_and_saved_filters_round_trip_and_only_three_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut views = BTreeMap::new();
    views.insert("web".to_string(), "graphs".to_string());
    views.insert("db".to_string(), "monitor".to_string());
    let state = AppState {
        selected_host: Some("web".into()),
        filter_query: Some("  ".into()),
        sort: Some("mem".into()),
        views: views.clone(),
        saved_filters: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        ..populated()
    };
    save_state(&path, &state, &multitop::state::Durability::Sync).unwrap();
    let back = load_state(&path).state;
    assert_eq!(back.views, views);
    assert_eq!(back.saved_filters, vec!["a", "b", "c"]);
    assert_eq!(back.filter_query, None, "a blank query is not written");
    assert_eq!(back.sort.as_deref(), Some("mem"));
    assert_eq!(back.selected_host.as_deref(), Some("web"));
}
