//! Owner ruling 1011: every vault stores RFC 9106's second recommended
//! Argon2id option, and a vault written at other parameters is re-wrapped at
//! it on the next password unlock, crash-safely.

use crate::api::Vault;
use crate::crypto::{Argon2Params, WrapperType};
use crate::format::read_vault_file;
use crate::VaultConfig;
use tempfile::TempDir;

/// RFC 9106 section 4, second recommended option, spelled out rather than
/// read from the crate, so a change to the constant fails here.
const RFC9106_SECOND: (u8, u32, u8) = (3, 65_536, 4);

const PASSWORD: &str = "correct horse";

/// The production configuration: no parameter override, no OS keychain.
fn standard(path: std::path::PathBuf) -> VaultConfig {
    VaultConfig {
        vault_path: path,
        argon2_params: None,
        use_os_keychain: false,
    }
}

/// A vault as the old `auto_detect` wrote it on a machine with 512 MiB free:
/// 128 MiB, eight passes. Above the new default, inside the bounds.
fn written_at_old_parameters(dir: &TempDir) -> std::path::PathBuf {
    let path = dir.path().join("vault.bin");
    let old = Vault::new(VaultConfig {
        argon2_params: Some(Argon2Params::from_config(8, 128, 4)),
        ..standard(path.clone())
    });
    old.initialize(PASSWORD).unwrap();
    path
}

fn stored(path: &std::path::Path) -> (u8, u32, u8) {
    let p = read_vault_file(path).unwrap().header.argon2_params;
    (p.t, p.m_kib, p.p)
}

#[test]
fn the_default_parameters_are_rfc_9106_second_option() {
    let d = Argon2Params::default();
    assert_eq!((d.t, d.m_kib, d.p), RFC9106_SECOND);
}

#[test]
fn a_new_vault_stores_rfc_9106_parameters_in_its_header() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("vault.bin");
    Vault::new(standard(path.clone()))
        .initialize(PASSWORD)
        .unwrap();
    assert_eq!(stored(&path), RFC9106_SECOND);
}

#[test]
fn a_vault_at_old_parameters_opens_and_is_rewrapped_on_the_next_unlock() {
    let dir = TempDir::new().unwrap();
    let path = written_at_old_parameters(&dir);
    assert_eq!(stored(&path), (8, 131_072, 4));
    let before = read_vault_file(&path).unwrap();

    let vault = Vault::new(standard(path.clone()));
    let mut unlocked = vault.unlock_with_password(PASSWORD).unwrap();
    assert_eq!(stored(&path), RFC9106_SECOND, "not re-wrapped");

    // Only the password wrapper changed: the same contents, under the same
    // key and the same counter, behind a fresh salt.
    let after = read_vault_file(&path).unwrap();
    assert_eq!(after.ciphertext, before.ciphertext);
    assert_eq!(after.header.nonce, before.header.nonce);
    assert_eq!(after.header.counter, before.header.counter);
    assert_eq!(after.header.ed25519_pk, before.header.ed25519_pk);
    assert_ne!(after.header.salt, before.header.salt);
    assert!(after.header.has_wrapper(WrapperType::Argon2id));

    // The handle carries the new header, so a save keeps the new parameters.
    unlocked
        .set_password("host:22".into(), &secrecy::SecretString::from("pw"))
        .unwrap();
    drop(unlocked);
    assert_eq!(
        stored(&path),
        RFC9106_SECOND,
        "a save wrote the old header back"
    );
    assert!(vault.unlock_with_password(PASSWORD).is_ok());
    assert!(vault.unlock_with_password("wrong").is_err());
}

#[test]
fn a_crash_between_write_and_rename_leaves_a_vault_that_opens() {
    let dir = TempDir::new().unwrap();
    let path = written_at_old_parameters(&dir);
    let bytes_before = std::fs::read(&path).unwrap();
    let debris = dir.path().join("debris");

    // The new file is written, fsynced and checked; then the process "dies"
    // before the rename. What a real death leaves behind is kept as debris.
    let vault = Vault::new(standard(path.clone()));
    let crash = |tmp: &std::path::Path| {
        assert_eq!(
            stored(tmp),
            RFC9106_SECOND,
            "the checked file is the new one"
        );
        std::fs::copy(tmp, &debris).unwrap();
        Err(crate::VaultError::Other(
            "injected crash before rename".into(),
        ))
    };
    let unlocked = vault.unlock_with_password_then(PASSWORD, &crash).unwrap();
    assert_eq!(
        (
            unlocked.header.argon2_params.t,
            unlocked.header.argon2_params.m_kib
        ),
        (8, 131_072),
        "the handle claims a re-wrap that never landed"
    );
    drop(unlocked);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        bytes_before,
        "the old vault was touched"
    );

    // A killed writer leaves its temp file behind; the vault still opens at
    // its old parameters, and that unlock finishes the migration.
    std::fs::rename(&debris, path.with_extension("bin.tmp")).unwrap();
    assert!(vault.unlock_with_password(PASSWORD).is_ok());
    assert_eq!(stored(&path), RFC9106_SECOND);
    assert!(vault.unlock_with_password(PASSWORD).is_ok());
}

#[test]
fn a_vault_saved_over_during_the_rewrap_is_left_as_saved() {
    let dir = TempDir::new().unwrap();
    let path = written_at_old_parameters(&dir);
    let original = std::fs::read(&path).unwrap();

    // A newer save of the same vault, made through a handle that pins the old
    // parameters, then set aside so the unlock below opens the original.
    let pinned = Vault::new(VaultConfig {
        argon2_params: Some(Argon2Params::from_config(8, 128, 4)),
        ..standard(path.clone())
    });
    pinned
        .unlock_with_password(PASSWORD)
        .unwrap()
        .set_password("host:22".into(), &secrecy::SecretString::from("pw"))
        .unwrap();
    let newer = std::fs::read(&path).unwrap();
    std::fs::write(&path, &original).unwrap();

    // That save lands while this unlock derives and checks the new wrapper.
    let saved_meanwhile = |_: &std::path::Path| {
        std::fs::write(&path, &newer).unwrap();
        Ok(())
    };
    let vault = Vault::new(standard(path.clone()));
    assert!(vault
        .unlock_with_password_then(PASSWORD, &saved_meanwhile)
        .is_ok());
    assert_eq!(
        std::fs::read(&path).unwrap(),
        newer,
        "the re-wrap overwrote a newer save"
    );
}

#[test]
fn a_temp_file_damaged_before_the_rename_is_refused_and_the_old_vault_kept() {
    let dir = TempDir::new().unwrap();
    let path = written_at_old_parameters(&dir);
    let bytes_before = std::fs::read(&path).unwrap();
    let damage = |tmp: &std::path::Path| {
        let mut b = std::fs::read(tmp).unwrap();
        let last = b.len() - 1;
        b[last] ^= 1;
        std::fs::write(tmp, b).unwrap();
        Ok(())
    };
    let vault = Vault::new(standard(path.clone()));
    assert!(vault.unlock_with_password_then(PASSWORD, &damage).is_ok());
    assert_eq!(std::fs::read(&path).unwrap(), bytes_before);
}

#[cfg(unix)]
#[test]
fn a_symlinked_vault_is_opened_but_not_rewrapped() {
    let dir = TempDir::new().unwrap();
    let real = written_at_old_parameters(&dir);
    let link = dir.path().join("link.bin");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let vault = Vault::new(standard(link.clone()));
    assert!(vault.unlock_with_password(PASSWORD).is_ok());
    assert!(std::fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(stored(&real), (8, 131_072, 4));
}

#[test]
fn a_header_signed_by_another_key_is_never_resigned_by_the_vault_key() {
    // The header's signature is checked against the key the header names, so
    // a forger can re-sign it under a key of their own. Re-wrapping it would
    // put the vault key's signature on their header.
    let dir = TempDir::new().unwrap();
    let path = written_at_old_parameters(&dir);
    let mut f = read_vault_file(&path).unwrap();
    let forger = crate::crypto::VaultKey::new();
    f.header.ed25519_pk = crate::crypto::Ed25519PublicKey(forger.derive_verifying_key().to_bytes());
    f.header.signature = crate::crypto::sign_vault(&forger, &f.header.signed_data(&f.ciphertext));
    let tampered = [f.header.to_bytes(), f.ciphertext.clone()].concat();
    std::fs::write(&path, &tampered).unwrap();

    let vault = Vault::new(standard(path.clone()));
    let _ = vault.unlock_with_password(PASSWORD);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        tampered,
        "the forged header was re-signed"
    );
}
