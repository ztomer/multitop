// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! The upgrade lock, on a real directory (the lock IS a directory, so the
//! subject is on disk): who may take it, who may break it, and the two ways it
//! fails that are not contention.

use multitop_agent::exec::lock::{acquire, Denied};
use std::fs;
use std::process::Stdio;

fn lock_in(dir: &tempfile::TempDir) -> std::path::PathBuf {
    dir.path().join("locks").join("upgrade.lock")
}

/// A pid no process holds: a child that has already been reaped.
fn dead_pid() -> u32 {
    let mut child = multitop_spawn::command("true")
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

#[test]
fn a_fresh_lock_is_taken_stamped_and_released() {
    let home = tempfile::tempdir().unwrap();
    let path = lock_in(&home);
    {
        let guard = acquire(&path).unwrap();
        assert_eq!(guard.path(), path.as_path());
        let pid = fs::read_to_string(path.join("pid")).unwrap();
        assert_eq!(pid, std::process::id().to_string());
        assert_eq!(
            acquire(&path).err(),
            Some(Denied::Held),
            "a live owner keeps it"
        );
    }
    assert!(!path.exists(), "the guard removes it");
}

#[test]
fn a_dead_owners_lock_is_broken_and_taken() {
    let home = tempfile::tempdir().unwrap();
    let path = lock_in(&home);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("pid"), dead_pid().to_string()).unwrap();
    let guard = acquire(&path).unwrap();
    assert_eq!(
        fs::read_to_string(guard.path().join("pid")).unwrap(),
        std::process::id().to_string()
    );
}

#[test]
fn pid_zero_is_no_owner() {
    let home = tempfile::tempdir().unwrap();
    let path = lock_in(&home);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("pid"), "0").unwrap();
    assert!(acquire(&path).is_ok());
}

#[test]
fn an_owner_this_user_may_not_signal_is_still_an_owner() {
    // pid 1 is root's: kill(1, 0) answers EPERM, which means alive.
    let home = tempfile::tempdir().unwrap();
    let path = lock_in(&home);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("pid"), "1").unwrap();
    assert_eq!(acquire(&path).err(), Some(Denied::Held));
}

#[test]
fn a_fresh_lock_with_no_readable_pid_is_timed_and_kept() {
    let home = tempfile::tempdir().unwrap();
    let path = lock_in(&home);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("pid"), "not a pid").unwrap();
    assert_eq!(acquire(&path).err(), Some(Denied::Held));
}

#[test]
fn a_plain_file_at_the_lock_path_is_debris_not_a_lock() {
    let home = tempfile::tempdir().unwrap();
    let path = lock_in(&home);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "old build").unwrap();
    let guard = acquire(&path).unwrap();
    assert!(guard.path().is_dir());
}

#[test]
fn a_parent_that_cannot_be_made_fails_and_says_where() {
    let home = tempfile::tempdir().unwrap();
    let blocker = home.path().join("locks");
    fs::write(&blocker, "a file where the directory goes").unwrap();
    match acquire(&lock_in(&home)) {
        Err(Denied::Failed(why)) => assert!(why.contains("locks"), "{why}"),
        other => panic!("not a failure: {other:?}"),
    }
}
