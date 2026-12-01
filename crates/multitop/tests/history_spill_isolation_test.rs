//! No test reaches the user's own history cache, whatever its environment
//! (MON.TESTREALCACHE).
//!
//! `Panel::new` loads `~/.cache/multitop/history/<host>.zst` and every Monitor
//! packet saves it. The library used to decide whether to touch that directory
//! from the keychain mock alone, which only `.gatesrc` turns on for integration
//! tests: a bare `cargo test` read the owner's history into its panels and
//! wrote test hosts into it (a mutation check left `never-written-host.zst`
//! there, 2026-12-01). The spill is now off in the library until the binary's
//! `main` turns it on, so a test process cannot reach it.
//!
//! The parent re-runs this test binary with `HOME` pointed at a planted
//! directory and the mock variable removed, running only the ignored `child`,
//! and checks the planted cache is byte-for-byte what it planted.

use multitop::history::History;
use multitop::panel::Panel;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

const PLANTED_HOST: &str = "spill-probe";
const SAVED_HOST: &str = "spill-probe-saved";

fn planted_history() -> History {
    let mut h = History::default();
    for v in [10.0, 20.0, 30.0] {
        h.cpu.push(v);
    }
    h
}

/// Every file under `dir` with its bytes.
fn snapshot(dir: &Path) -> std::io::Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d)? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let bytes = std::fs::read(&path)?;
                out.insert(path, bytes);
            }
        }
    }
    Ok(out)
}

#[test]
fn a_test_with_no_gatesrc_leaves_the_home_history_cache_untouched() {
    let home = tempfile::tempdir().expect("tempdir");
    let cache = home.path().join(".cache/multitop/history");
    std::fs::create_dir_all(&cache).expect("plant the cache");
    let planted = serde_json::to_vec(&planted_history()).expect("json");
    std::fs::write(cache.join(format!("{PLANTED_HOST}.zst")), planted).expect("plant");
    let before = snapshot(home.path()).expect("read the planted home");

    let out = Command::new(std::env::current_exe().expect("this test binary"))
        .args([
            "child",
            "--exact",
            "--ignored",
            "--test-threads=1",
            "--nocapture",
        ])
        .env("HOME", home.path())
        .env_remove("MULTITOP_MOCK_KEYCHAIN")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("re-run this test binary");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.status.success() && said.contains("1 passed"),
        "the child must run and pass:\n{said}"
    );
    assert_eq!(
        snapshot(home.path()).expect("read the planted home again"),
        before,
        "a test process changed the history cache under HOME"
    );
}

/// Run only by the parent above, in a process with the planted `HOME` and no
/// keychain mock: the one environment the old guard left open.
#[test]
#[ignore = "run by a_test_with_no_gatesrc_leaves_the_home_history_cache_untouched in its own process"]
fn child() {
    assert!(
        std::env::var_os("MULTITOP_MOCK_KEYCHAIN").is_none(),
        "the child runs with the mock variable removed"
    );
    // Save first, so a save that reaches the disk is seen even when the load
    // below also fails.
    multitop::history_store::save(SAVED_HOST, &planted_history());
    let panel = Panel::new(common::local_server(PLANTED_HOST));
    assert_eq!(
        panel.history,
        History::default(),
        "a test's panel loaded the planted history from HOME"
    );
}
