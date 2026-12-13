//! The rollback anchor's detection logic, over the in-memory store.
use super::*;

/// The counter and timestamp an anchor holds, either form.
fn parse_stored_counter(stored: &str) -> Option<(u32, u64)> {
    parse_anchor(stored).map(|s| (s.counter, s.created_ts))
}

impl MemoryAnchor {
    fn value_for(&self, vault_path: &Path) -> AnchorRead {
        self.read(&account(vault_path))
    }

    fn plant(&self, vault_path: &Path, value: &str) {
        self.write(&account(vault_path), value);
    }
}

#[test]
fn test_account_deterministic() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("vault.bin");
    std::fs::write(&path, b"test").unwrap();

    let acc1 = account(&path);
    let acc2 = account(&path);
    assert_eq!(acc1, acc2);
    // Should be a 64-char hex string (SHA256)
    assert_eq!(acc1.len(), 64);
    assert!(acc1.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn test_parse_stored_counter_valid() {
    let result = parse_stored_counter("42:1234567890");
    assert_eq!(result, Some((42, 1_234_567_890)));
}

#[test]
fn test_parse_stored_counter_invalid_format() {
    assert_eq!(parse_stored_counter("invalid"), None);
    assert_eq!(parse_stored_counter("42"), None);
    assert_eq!(parse_stored_counter("42:123:456"), None);
}

#[test]
fn test_parse_stored_counter_invalid_numbers() {
    assert_eq!(parse_stored_counter("abc:123"), None);
    assert_eq!(parse_stored_counter("42:xyz"), None);
}

#[test]
fn test_parse_stored_counter_zero() {
    let result = parse_stored_counter("0:0");
    assert_eq!(result, Some((0, 0)));
}

// -----------------------------------------------------------------------
// Detection logic, over the in-memory store (the keychain cannot run in
// the suite).
// -----------------------------------------------------------------------

const KEY: [u8; 32] = [0xAB; 32];
const OTHER: [u8; 32] = [9; 32];

fn vault_file() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("vault.bin");
    std::fs::write(&path, b"test").unwrap();
    (dir, path)
}

const fn seen(counter: u32, created_ts: u64, key: [u8; 32]) -> Seen {
    Seen {
        counter,
        created_ts,
        key,
    }
}

fn check(store: &MemoryAnchor, path: &Path, s: Seen) -> Result<(), crate::VaultError> {
    check_in(store, path, &s, Opener::Password)
}

#[test]
fn a_regressed_counter_is_refused() {
    let (_d, path) = vault_file();
    let store = MemoryAnchor::new();
    store_in(&store, &path, &seen(10, 1_000, KEY));

    let err = check(&store, &path, seen(5, 1_000, KEY)).unwrap_err();
    assert!(
        matches!(
            err,
            crate::VaultError::RollbackDetected {
                expected: 10,
                actual: 5
            }
        ),
        "restoring an older vault must be refused, got {err:?}"
    );
}

#[test]
fn a_regressed_timestamp_is_refused_even_when_the_counter_is_not() {
    let (_d, path) = vault_file();
    let store = MemoryAnchor::new();
    store_in(&store, &path, &seen(10, 9_000, KEY));

    assert!(check(&store, &path, seen(11, 1_000, KEY)).is_err());
    // The re-wrap's case: the same counter, an older stamp.
    assert!(check(&store, &path, seen(10, 8_999, KEY)).is_err());
}

#[test]
fn the_same_or_a_newer_vault_is_accepted() {
    let (_d, path) = vault_file();
    let store = MemoryAnchor::new();
    store_in(&store, &path, &seen(10, 1_000, KEY));

    assert!(check(&store, &path, seen(10, 1_000, KEY)).is_ok(), "same");
    assert!(check(&store, &path, seen(11, 1_001, KEY)).is_ok(), "newer");
}

#[test]
fn a_vault_under_another_key_is_refused_however_high_its_counter() {
    let (_d, path) = vault_file();
    let store = MemoryAnchor::new();
    store_in(&store, &path, &seen(10, 1_000, KEY));

    for opener in [Opener::Password, Opener::Platform] {
        let err = check_in(&store, &path, &seen(1_000, 9_000, OTHER), opener).unwrap_err();
        assert!(
            matches!(&err, crate::VaultError::Corrupted(m) if m == NOT_THE_PINNED_KEY),
            "{opener:?}: {err:?}"
        );
    }
    assert_eq!(
        store.value_for(&path),
        AnchorRead::Value(seen(10, 1_000, KEY).encode()),
        "a refused vault must not move the anchor"
    );
}

#[test]
fn the_first_password_unlock_pins_the_vault_and_its_key() {
    let (_d, path) = vault_file();
    let store = MemoryAnchor::new();

    assert!(check(&store, &path, seen(7, 500, KEY)).is_ok());
    assert_eq!(
        parse_anchor(&match store.value_for(&path) {
            AnchorRead::Value(v) => v,
            other => panic!("{other:?}"),
        }),
        Some(Stored {
            counter: 7,
            created_ts: 500,
            key: Some(KEY)
        })
    );
    // Having adopted 7 under KEY, going backwards or another key is refused.
    assert!(check(&store, &path, seen(6, 500, KEY)).is_err());
    assert!(check(&store, &path, seen(8, 600, OTHER)).is_err());
}

#[test]
fn a_legacy_anchor_is_upgraded_by_a_password_unlock_and_still_detects_rollback() {
    let (_d, path) = vault_file();
    let store = MemoryAnchor::new();
    store.plant(&path, "85:1000");

    // Today's anchor still refuses an older file, and does not upgrade then.
    assert!(check(&store, &path, seen(84, 1_000, KEY)).is_err());
    assert_eq!(store.value_for(&path), AnchorRead::Value("85:1000".into()));

    assert!(check(&store, &path, seen(85, 1_000, KEY)).is_ok());
    assert_eq!(
        store.value_for(&path),
        AnchorRead::Value(seen(85, 1_000, KEY).encode())
    );
    assert!(check(&store, &path, seen(90, 2_000, OTHER)).is_err());
}

#[test]
fn a_platform_unlock_never_pins_and_needs_a_pinned_anchor() {
    let (_d, path) = vault_file();
    let store = MemoryAnchor::new();
    let platform = |store: &MemoryAnchor, s| check_in(store, &path, &s, Opener::Platform);

    // Absent and legacy: refused as a biometric failure, nothing written.
    assert!(matches!(
        platform(&store, seen(1, 1, KEY)),
        Err(crate::VaultError::BiometricFailed)
    ));
    assert_eq!(store.value_for(&path), AnchorRead::Absent);
    store.plant(&path, "1:1");
    assert!(matches!(
        platform(&store, seen(1, 1, KEY)),
        Err(crate::VaultError::BiometricFailed)
    ));
    assert_eq!(store.value_for(&path), AnchorRead::Value("1:1".into()));

    // Pinned: admitted, and a fallen-behind anchor is ratcheted forward.
    store_in(&store, &path, &seen(1, 1, KEY));
    assert!(platform(&store, seen(3, 5, KEY)).is_ok());
    assert_eq!(
        store.value_for(&path),
        AnchorRead::Value(seen(3, 5, KEY).encode())
    );
}

#[test]
fn an_unreadable_anchor_admits_a_password_unlock_but_not_a_platform_one() {
    let (_d, path) = vault_file();
    let s = seen(1, 1, KEY);
    assert!(check_in(&UnavailableAnchor, &path, &s, Opener::Password).is_ok());
    assert!(matches!(
        check_in(&UnavailableAnchor, &path, &s, Opener::Platform),
        Err(crate::VaultError::BiometricFailed)
    ));
}

#[test]
fn a_corrupt_anchor_skips_the_check_rather_than_half_doing_it() {
    let (_d, path) = vault_file();
    let store = MemoryAnchor::new();
    store.plant(&path, "abc:123");

    // The old inline parser turned "abc" into 0 and compared against it.
    assert!(
        check(&store, &path, seen(5, 0, KEY)).is_ok(),
        "an unparseable anchor must skip the check, not compare against zero"
    );
    assert_eq!(store.value_for(&path), AnchorRead::Value("abc:123".into()));
}

#[test]
fn an_unavailable_anchor_skips_the_check_and_writes_nothing() {
    let (_d, path) = vault_file();
    assert!(check_in(
        &UnavailableAnchor,
        &path,
        &seen(1, 1, KEY),
        Opener::Password
    )
    .is_ok());

    // And a transient read failure must not clobber a good anchor: the
    // memory store still holds the higher counter afterwards.
    let store = MemoryAnchor::new();
    store_in(&store, &path, &seen(10, 1_000, KEY));
    let _ = check_in(
        &UnavailableAnchor,
        &path,
        &seen(1, 1, KEY),
        Opener::Password,
    );
    assert_eq!(
        store.value_for(&path),
        AnchorRead::Value(seen(10, 1_000, KEY).encode())
    );
}

#[test]
fn an_anchor_parses_in_both_forms_and_refuses_a_malformed_key() {
    let key = hex::encode(KEY);
    assert_eq!(
        parse_anchor(&format!("3:4:{key}")),
        Some(Stored {
            counter: 3,
            created_ts: 4,
            key: Some(KEY)
        })
    );
    assert_eq!(parse_anchor("3:4").map(|s| s.key), Some(None));
    for bad in [
        format!("3:4:{}", key.to_uppercase()),
        format!("3:4:{}", &key[..62]),
        format!("3:4:{key}00"),
        format!("3:4:{}zz", &key[..62]),
        format!("3:4:{key}:5"),
        "3:4:".to_string(),
    ] {
        assert_eq!(parse_anchor(&bad), None, "{bad}");
    }
}

#[test]
fn the_account_follows_the_path_given_not_a_symlink_at_it() {
    let dir = tempfile::TempDir::new().unwrap();
    let real = dir.path().join("vault.bin");
    let elsewhere = dir.path().join(".planted");
    std::fs::write(&real, b"a").unwrap();
    std::fs::write(&elsewhere, b"b").unwrap();
    let before = account(&real);
    std::fs::remove_file(&real).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &real).unwrap();
    assert_eq!(account(&real), before, "a symlink moved the anchor");
}

#[test]
fn next_ts_is_later_than_the_last_even_when_the_clock_is_behind() {
    let ahead = crate::crypto::now_ms() + 60_000;
    assert_eq!(next_ts(ahead), ahead + 1);
    assert_eq!(next_ts(u64::MAX), u64::MAX);
    assert!(next_ts(0) > 1);
}

#[test]
fn test_rollback_error_display() {
    let err = crate::VaultError::RollbackDetected {
        expected: 10,
        actual: 5,
    };
    let msg = err.to_string();
    assert!(msg.contains("10"));
    assert!(msg.contains('5'));
}
