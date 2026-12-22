//! A host's answer file is written when its answer changed, and what a
//! reader is told is always the last pass (MON.OPSWRITEONCHANGE).

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use super::cache::*;
use super::cache_tests::raw;

const KEY: &str = "ztomer@192.168.0.33:22";
const EVERY: Duration = Duration::from_secs(450);

fn cache(dir: &tempfile::TempDir) -> Cache {
    Cache::beside(&dir.path().join("config.toml"))
}

/// The answer file as another program finds it.
fn file(cache: &Cache) -> String {
    std::fs::read_to_string(cache.path(KEY).unwrap()).unwrap()
}

/// The answer, as text: `RawSnapshot` is not `PartialEq`.
fn text(answer: &RawSnapshot) -> String {
    serde_json::to_string(answer).unwrap()
}

/// An answer with pools and a big section, and the ages a pass moves.
fn full(at: i64, age: i64) -> RawSnapshot {
    let mut answer = raw(at);
    let events: Vec<Value> = (0..200)
        .map(|n| json!({"id": n, "text": "disk is nearly full"}))
        .collect();
    answer.alerts = Raw::Value(json!({ "events": events }));
    answer.health = Raw::Value(json!({"checks": [], "cadence_s": 900, "oldest_age_s": age}));
    answer.zfs = Raw::Value(json!({
        "pools": [{"name": "tank", "health": "ONLINE"}],
        "reading": {"age_s": age},
    }));
    answer
}

/// The files a pass wrote, with their sizes: every file is replaced by a
/// rename, so a written file is a file with a new inode.
#[cfg(unix)]
fn files(dir: &Path) -> std::collections::BTreeMap<u64, u64> {
    use std::os::unix::fs::MetadataExt;
    [dir.join("ops"), dir.join("ops/latest")]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .map(|e| e.unwrap().metadata().unwrap())
        .filter(std::fs::Metadata::is_file)
        .map(|m| (m.ino(), m.len()))
        .collect()
}

/// **TWO PASSES WITH THE SAME ANSWER WRITE THE ANSWER ONCE**, and the due
/// rule and the age line still go by the last pass.
#[test]
fn two_passes_with_the_same_answer_write_the_answer_once() {
    let dir = tempfile::tempdir().unwrap();
    let cache = cache(&dir);
    cache.write(KEY, &full(1_000, 5)).unwrap();
    let first = file(&cache);
    cache.write(KEY, &full(1_450, 5)).unwrap();
    assert_eq!(file(&cache), first, "the same answer was written again");

    let kept = cache.read(KEY).expect("the answer");
    assert_eq!(kept.at, 1_450, "the age line is of the last pass");
    assert!(!due(Some(&kept), 1_500, EVERY), "the host was just asked");
    assert!(due(Some(&kept), 1_900, EVERY));
    assert!(cache.fresh(KEY, 1_899, EVERY).is_some());
}

/// Ages and loads that moved are read back as the last pass gave them, not
/// as the answer file has them.
#[test]
fn a_figure_that_moved_is_read_with_the_time_it_was_taken() {
    let dir = tempfile::tempdir().unwrap();
    let cache = cache(&dir);
    cache.write(KEY, &full(1_000, 5)).unwrap();
    let first = file(&cache);
    for pass in 1..4 {
        let answer = full(1_000 + pass * 450, 5 + pass);
        cache.write(KEY, &answer).unwrap();
        assert_eq!(text(&cache.read(KEY).unwrap()), text(&answer));
    }
    assert_eq!(file(&cache), first, "ages alone rewrote the whole answer");
}

/// The routines client opens the answer file itself, for `at` and the pools:
/// it is compact, it has both, and changed pools are in it at once.
#[test]
fn the_answer_file_holds_the_pools_of_the_last_pass() {
    let dir = tempfile::tempdir().unwrap();
    let cache = cache(&dir);
    cache.write(KEY, &full(1_000, 5)).unwrap();
    assert!(!file(&cache).contains('\n'), "the file is not compact");

    let mut degraded = full(1_450, 6);
    degraded.zfs = Raw::Value(json!({
        "pools": [{"name": "tank", "health": "DEGRADED"}],
        "reading": {"age_s": 6},
    }));
    cache.write(KEY, &degraded).unwrap();
    let seen: Value = serde_json::from_str(&file(&cache)).unwrap();
    assert_eq!(seen["at"], 1_450);
    assert_eq!(seen["zfs"]["Value"]["pools"][0]["health"], "DEGRADED");
    // The older small file, if any, does not reach over the new answer.
    assert_eq!(text(&cache.read(KEY).unwrap()), text(&degraded));
}

/// Two processes write without a lock. What was measured against ANOTHER
/// answer file is not laid over this one: the file alone is the answer,
/// with its own time.
#[test]
fn what_moved_from_another_answer_file_counts_for_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let cache = cache(&dir);
    cache.write(KEY, &full(1_000, 5)).unwrap();
    cache.write(KEY, &full(1_450, 6)).unwrap();
    // The other writer's answer: the same second as the file it replaces,
    // and not the same bytes.
    let mut other = full(1_000, 9);
    other.facts = Raw::Absent("another answer".into());
    std::fs::write(cache.path(KEY).unwrap(), text(&other)).unwrap();
    assert_eq!(text(&cache.read(KEY).unwrap()), text(&other));
    // And the next pass is kept all the same.
    cache.write(KEY, &full(1_900, 7)).unwrap();
    assert_eq!(text(&cache.read(KEY).unwrap()), text(&full(1_900, 7)));
}

/// A small file that cannot be read costs its own pass, never the answer.
#[test]
fn a_broken_small_file_leaves_the_answer() {
    let dir = tempfile::tempdir().unwrap();
    let cache = cache(&dir);
    cache.write(KEY, &full(1_000, 5)).unwrap();
    cache.write(KEY, &full(1_450, 6)).unwrap();
    std::fs::write(cache.latest_path(KEY).unwrap(), "{not json").unwrap();
    assert_eq!(cache.read(KEY).unwrap().at, 1_000);
}

/// **THE COUNT.** Ten passes that move ages only: one file a pass, and the
/// bytes of one whole answer plus nine small ones.
#[cfg(unix)]
#[test]
fn ten_passes_write_one_file_each_and_one_whole_answer() {
    let dir = tempfile::tempdir().unwrap();
    let cache = cache(&dir);
    let (mut writes, mut bytes, mut before) = (0, 0, files(dir.path()));
    for pass in 0..10 {
        cache.write(KEY, &full(1_000 + pass * 450, pass)).unwrap();
        let after = files(dir.path());
        for (inode, size) in &after {
            if !before.contains_key(inode) {
                writes += 1;
                bytes += size;
            }
        }
        before = after;
    }
    let whole = u64::try_from(text(&full(1_000, 0)).len()).unwrap();
    assert_eq!(writes, 10, "one file a pass");
    assert!(
        bytes < whole * 2,
        "{bytes} bytes for ten passes of a {whole} byte answer"
    );
}
