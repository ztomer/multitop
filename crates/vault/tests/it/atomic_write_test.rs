//! A half-written temp file must never become permanent damage.
//!
//! `atomic_write_vault` creates `vault.bin.tmp` with `create_new`, which refuses
//! to overwrite an existing one. That is the right choice against two concurrent
//! writers, but on its own it turns any leftover temp file into a permanent
//! failure: every later save returns `AlreadyExists`, so the vault quietly stops
//! being able to store anything and nothing points at the cause. A process
//! killed between creating the temp file and the rename leaves exactly that --
//! and so does a panic, because the release profile aborts and runs no
//! destructors.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.

use multitop_vault::crypto::Argon2Params;
use multitop_vault::VaultError;
use multitop_vault::{Vault, VaultConfig};

/// A vault initialised under `dir`; a helper is outside clippy's test
/// exemption, so it reports and the `#[test]` caller unwraps.
fn vault_at(dir: &std::path::Path) -> Result<(Vault, std::path::PathBuf), VaultError> {
    let vault_path = dir.join("vault.bin");
    let vault = Vault::new(VaultConfig {
        vault_path: vault_path.clone(),
        argon2_params: Some(Argon2Params {
            t: 1,
            m_kib: 32_768,
            p: 1,
        }),
        use_os_keychain: false,
    });
    vault.initialize("master-pw")?;
    Ok((vault, vault_path))
}

#[test]
fn a_stale_temp_file_does_not_block_saving_forever() {
    let dir = std::env::temp_dir().join(format!("mt_atomic_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (vault, vault_path) = vault_at(&dir).expect("a fresh vault");

    // Debris from a writer that was killed before it could rename.
    let tmp = vault_path.with_extension("bin.tmp");
    std::fs::write(&tmp, b"leftover from a killed process").unwrap();

    let mut unlocked = vault.unlock_with_password("master-pw").unwrap();
    unlocked
        .set_password(
            "ztomer@host:22".to_string(),
            &secrecy::SecretString::from("sudo-pw".to_string()),
        )
        .expect("a leftover temp file must not make the vault unable to save");

    // And the value really landed.
    let reopened = vault.unlock_with_password("master-pw").unwrap();
    let got = reopened.get_password("ztomer@host:22").unwrap();
    assert_eq!(secrecy::ExposeSecret::expose_secret(&got), "sudo-pw");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_successful_save_leaves_no_temp_file_behind() {
    let dir = std::env::temp_dir().join(format!("mt_atomic2_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (vault, vault_path) = vault_at(&dir).expect("a fresh vault");

    let mut unlocked = vault.unlock_with_password("master-pw").unwrap();
    unlocked
        .set_password(
            "a@b:22".to_string(),
            &secrecy::SecretString::from("x".to_string()),
        )
        .unwrap();

    assert!(
        !vault_path.with_extension("bin.tmp").exists(),
        "the temp file must be gone once it has been renamed into place"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Every writer takes `vault.bin.lock` first and holds it to the end, so no
/// other writer can be between creating its temp file and locking it while
/// this one reclaims or renames (Neon's design read, MON.VAULTKDFSTD). The temp
/// file's own lock is per inode and the paths are reused, which left a window
/// in which one writer could delete or rename another's live temp file.
#[test]
fn a_writer_holding_the_vault_lock_keeps_every_other_writer_out() {
    use fs2::FileExt;
    let dir = tempfile::tempdir().unwrap();
    let (vault, vault_path) = vault_at(dir.path()).expect("a fresh vault");
    let before = std::fs::read(&vault_path).unwrap();

    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(vault_path.with_extension("bin.lock"))
        .unwrap();
    held.lock_exclusive().unwrap();

    let mut unlocked = vault.unlock_with_password("master-pw").unwrap();
    let refused = unlocked.set_password(
        "a@b:22".to_string(),
        &secrecy::SecretString::from("x".to_string()),
    );
    assert!(
        matches!(&refused, Err(VaultError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock),
        "a save went ahead while another writer held the vault lock: {refused:?}"
    );
    assert_eq!(std::fs::read(&vault_path).unwrap(), before);
    assert!(!vault_path.with_extension("bin.tmp").exists());

    held.unlock().unwrap();
    assert!(unlocked
        .set_password(
            "a@b:22".to_string(),
            &secrecy::SecretString::from("x".to_string())
        )
        .is_ok());
}
