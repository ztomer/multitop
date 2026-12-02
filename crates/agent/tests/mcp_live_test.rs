// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! `mcp_tools::Live`, the real machine behind the MCP tools: each probe runs
//! for real and reads the shape it promises. Nothing here changes the machine.

use multitop_agent::mcp_tools::{Live, System};

#[test]
fn ages_of_no_pids_is_empty_and_of_this_process_names_it() {
    let live = Live::default();
    assert_eq!(live.ages(&[]), "");
    let me = std::process::id();
    let out = live.ages(&[me]);
    assert!(
        out.split_whitespace().next() == Some(&me.to_string()),
        "ps names the pid it was asked for: {out:?}"
    );
}

#[test]
fn now_is_epoch_seconds() {
    // 2026-01-01T00:00:00Z: no clock this runs on reads earlier.
    assert!(Live::new().now() > 1_767_225_600);
}

#[test]
fn launchctl_list_is_there_exactly_where_launchd_is() {
    let listed = Live::new().launchctl_list();
    assert_eq!(listed.is_some(), cfg!(target_os = "macos"), "{listed:?}");
}

#[test]
fn no_home_means_no_agents() {
    multitop_testassert::assert_empty!(Live::with_home(None).agent_labels());
    let missing = std::env::temp_dir().join("multitop-no-such-home-for-mcp-live-test");
    multitop_testassert::assert_empty!(Live::with_home(Some(missing)).agent_labels());
}

#[cfg(target_os = "macos")]
#[test]
fn agent_labels_read_each_plist_label_in_name_order() {
    // The subject is plists on disk, so they are written; one folder, removed
    // with the guard.
    let home = tempfile::tempdir().unwrap();
    let agents = home.path().join("Library/LaunchAgents");
    std::fs::create_dir_all(&agents).unwrap();
    let plist = |label: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>{label}</dict></plist>\n"
        )
    };
    std::fs::write(
        agents.join("b.plist"),
        plist("<key>Label</key><string>dev.b</string>"),
    )
    .unwrap();
    std::fs::write(
        agents.join("a.plist"),
        plist("<key>Label</key><string>dev.a</string>"),
    )
    .unwrap();
    std::fs::write(agents.join("stub.plist"), plist("")).unwrap();
    std::fs::write(agents.join("notes.txt"), "not a plist").unwrap();
    let labels = Live::with_home(Some(home.path().to_path_buf())).agent_labels();
    assert_eq!(labels, ["dev.a", "dev.b"]);
}
