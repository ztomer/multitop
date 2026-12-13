//! MON.VAULTANCHORKEY: the rollback anchor pins the vault's key, and a re-wrap
//! moves it; MON.VAULTBIOMETRICMSG: the biometric path reports a refused
//! vault file as what it is, and offers Touch ID only on a verified header.
//!
//! Every vault here is opened over an in-memory anchor (`with_anchor` below)
//! with `use_os_keychain` false, so the anchor's whole behaviour runs and
//! nothing touches the real keychain or Secure Enclave. The enclave itself
//! cannot run in the suite: a key "released by the platform store" is handed
//! to `open_released`, the tail the Secure Enclave and TPM2 paths call with
//! whatever the store gives back.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::api::Vault;
use crate::crypto::{self, Argon2Params, VaultKey, Wrapper, WrapperType};
use crate::format::{read_vault_file, VaultFile};
use crate::rollback::{self, AnchorRead, AnchorStore, MemoryAnchor, Opener, NOT_THE_PINNED_KEY};
use crate::{VaultConfig, VaultError};
use tempfile::TempDir;

const PASSWORD: &str = "correct horse";
const ATTACKER: &str = "the attacker's own";

fn config(path: &Path, params: Option<Argon2Params>) -> VaultConfig {
    VaultConfig {
        vault_path: path.to_path_buf(),
        argon2_params: params,
        use_os_keychain: false,
    }
}

/// A vault over an in-memory anchor: the rollback anchor's whole behaviour,
/// with `use_os_keychain` still false so nothing real is touched.
fn with_anchor(config: VaultConfig, anchor: Arc<MemoryAnchor>) -> Vault {
    Vault {
        config,
        anchor: Some(anchor),
    }
}

/// A vault with no anchor at all: what `Vault::new` gives with the keychain
/// off, which is how today's vaults (and the attacker's) are written here.
const fn unanchored(config: VaultConfig) -> Vault {
    Vault {
        config,
        anchor: None,
    }
}

fn value_for(anchor: &MemoryAnchor, path: &Path) -> AnchorRead {
    anchor.read(&rollback::account(path))
}

fn plant(anchor: &MemoryAnchor, path: &Path, value: &str) {
    anchor.write(&rollback::account(path), value);
}

fn cheap(path: &Path) -> VaultConfig {
    config(path, Some(Argon2Params::from_config(1, 32, 1)))
}

/// A vault at `dir/vault.bin`, created over `anchor` (which pins it).
fn pinned(dir: &TempDir, anchor: &Arc<MemoryAnchor>) -> (Vault, PathBuf) {
    let path = dir.path().join("vault.bin");
    let vault = with_anchor(cheap(&path), Arc::clone(anchor));
    vault.initialize(PASSWORD).unwrap();
    (vault, path)
}

fn key_of(file: &VaultFile, password: &str) -> VaultKey {
    let w = file.header.get_wrapper(WrapperType::Argon2id).unwrap();
    crypto::unwrap_argon2id(
        &w.data,
        password,
        &file.header.salt,
        &file.header.argon2_params,
    )
    .unwrap()
}

fn write(path: &Path, f: &VaultFile) {
    std::fs::write(path, [f.header.to_bytes(), f.ciphertext.clone()].concat()).unwrap();
}

fn resign(f: &mut VaultFile, key: &VaultKey) {
    f.header.signature = crypto::sign_vault(key, &f.header.signed_data(&f.ciphertext));
}

/// A wrapper standing for a key sealed to this machine's Secure Enclave or
/// TPM2. Sealing needs only the platform's PUBLIC key, so anyone can make one.
fn platform_wrapper() -> Wrapper {
    Wrapper::new(WrapperType::SecureEnclave, vec![0xA5; 97]).unwrap()
}

/// A whole vault built under the attacker's own key, its counter far above
/// the owner's, carrying a platform wrapper for that key: what the attacker
/// writes over the owner's file. Returns the file and the attacker's key.
fn attackers_vault(dir: &TempDir) -> (VaultFile, VaultKey) {
    let path = dir.path().join("forged.bin");
    unanchored(cheap(&path)).initialize(ATTACKER).unwrap();
    let mut f = read_vault_file(&path).unwrap();
    let key = key_of(&f, ATTACKER);
    f.header.counter += 1_000;
    f.header.created_timestamp_ms += 1_000_000;
    f.header.add_wrapper(platform_wrapper()).unwrap();
    resign(&mut f, &key);
    (f, key)
}

fn is_not_the_pinned_key(r: &Result<impl std::fmt::Debug, VaultError>) -> bool {
    matches!(r, Err(VaultError::Corrupted(m)) if m == NOT_THE_PINNED_KEY)
}

fn anchor_value(anchor: &MemoryAnchor, path: &Path) -> String {
    match value_for(anchor, path) {
        AnchorRead::Value(v) => v,
        other => panic!("no anchor: {other:?}"),
    }
}

#[tokio::test]
async fn a_vault_sealed_under_another_key_does_not_open_on_the_pinned_key() {
    let dir = TempDir::new().unwrap();
    let anchor = Arc::new(MemoryAnchor::new());
    let (vault, path) = pinned(&dir, &anchor);
    drop(vault.unlock_with_password(PASSWORD).unwrap());
    let genuine = std::fs::read(&path).unwrap();
    let pin = anchor_value(&anchor, &path);

    let (forged, attackers_key) = attackers_vault(&dir);
    write(&path, &forged);

    // The platform path refuses it before the store is asked for a key.
    assert!(is_not_the_pinned_key(&vault.admit_platform(&forged)));
    // The biometric unlock says why rather than reporting a failed touch
    // (MON.VAULTBIOMETRICMSG), and Touch ID is not offered on it.
    let biometric = vault.unlock_biometric().await;
    assert!(is_not_the_pinned_key(&biometric), "{biometric:?}");
    assert!(
        !vault.se_wrapper_offered(),
        "Touch ID offered on the forgery"
    );
    // What the Secure Enclave / TPM2 path does with the key the platform
    // store releases for that wrapper: refused on the pin.
    let released = vault.open_released(attackers_key, &forged, Opener::Platform);
    assert!(is_not_the_pinned_key(&released), "{released:?}");
    // And the password path, with the attacker's own password.
    let typed = vault.unlock_with_password(ATTACKER);
    assert!(is_not_the_pinned_key(&typed), "{typed:?}");

    assert_eq!(
        anchor_value(&anchor, &path),
        pin,
        "a refusal moved the anchor"
    );
    std::fs::write(&path, genuine).unwrap();
    assert!(
        vault.unlock_with_password(PASSWORD).is_ok(),
        "the owner's vault"
    );
}

#[test]
fn the_pre_rewrap_file_put_back_after_a_rewrap_is_refused_as_a_rollback() {
    let dir = TempDir::new().unwrap();
    let anchor = Arc::new(MemoryAnchor::new());
    let (_old, path) = pinned(&dir, &anchor);
    let before = std::fs::read(&path).unwrap();

    // Production configuration: no parameter override, so it re-wraps.
    let vault = with_anchor(config(&path, None), Arc::clone(&anchor));
    drop(vault.unlock_with_password(PASSWORD).unwrap());
    let after = read_vault_file(&path).unwrap();
    assert_eq!(after.header.argon2_params, Argon2Params::RFC9106_SECOND);

    std::fs::write(&path, &before).unwrap();
    let replayed = vault.unlock_with_password(PASSWORD);
    assert!(
        matches!(replayed, Err(VaultError::RollbackDetected { .. })),
        "{replayed:?}"
    );
    write(&path, &after);
    assert!(
        vault.unlock_with_password(PASSWORD).is_ok(),
        "the re-wrapped vault"
    );
}

/// The migration: a vault at today's on-disk format with today's anchor
/// ("counter:ts", no key) still opens with the password, and that unlock pins
/// its key; until then the platform path is not offered.
#[test]
fn a_vault_with_todays_anchor_opens_and_its_next_password_unlock_pins_its_key() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("vault.bin");
    unanchored(cheap(&path)).initialize(PASSWORD).unwrap();
    let mut f = read_vault_file(&path).unwrap();
    f.header.add_wrapper(platform_wrapper()).unwrap();
    let key = key_of(&f, PASSWORD);
    resign(&mut f, &key);
    write(&path, &f);
    let anchor = Arc::new(MemoryAnchor::new());
    let legacy = format!("{}:{}", f.header.counter, f.header.created_timestamp_ms);
    plant(&anchor, &path, &legacy);
    let vault = with_anchor(cheap(&path), Arc::clone(&anchor));

    assert!(
        !vault.se_wrapper_offered(),
        "offered before the key is pinned"
    );
    assert!(matches!(
        vault.admit_platform(&f),
        Err(VaultError::BiometricFailed)
    ));
    assert_eq!(anchor_value(&anchor, &path), legacy);

    let mut unlocked = vault.unlock_with_password(PASSWORD).unwrap();
    let stored = rollback::parse_anchor(&anchor_value(&anchor, &path)).unwrap();
    assert_eq!(stored.key, Some(f.header.ed25519_pk.0), "not pinned");
    assert!(vault.admit_platform(&f).is_ok(), "not admitted once pinned");
    assert!(vault.se_wrapper_offered(), "not offered once pinned");

    // A save keeps the key in the anchor.
    unlocked
        .set_password("host:22".into(), &secrecy::SecretString::from("pw"))
        .unwrap();
    drop(unlocked);
    let saved = rollback::parse_anchor(&anchor_value(&anchor, &path)).unwrap();
    assert_eq!(saved.counter, f.header.counter + 1);
    assert_eq!(saved.key, Some(f.header.ed25519_pk.0));

    let (forged, _) = attackers_vault(&dir);
    write(&path, &forged);
    assert!(is_not_the_pinned_key(&vault.unlock_with_password(ATTACKER)));
}

#[test]
fn a_vault_created_again_at_the_same_path_is_pinned_afresh() {
    let dir = TempDir::new().unwrap();
    let anchor = Arc::new(MemoryAnchor::new());
    let (vault, _path) = pinned(&dir, &anchor);
    {
        let mut u = vault.unlock_with_password(PASSWORD).unwrap();
        u.set_password("h".into(), &secrecy::SecretString::from("p"))
            .unwrap();
    }
    vault.delete().unwrap();
    vault.initialize("a new password").unwrap();
    assert!(vault.unlock_with_password("a new password").is_ok());
}

#[tokio::test]
async fn a_tampered_vault_reports_the_tamper_through_biometric_unlock() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("vault.bin");
    let vault = unanchored(cheap(&path));
    vault.initialize(PASSWORD).unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::write(&path, bytes).unwrap();

    let r = vault.unlock_biometric().await;
    assert!(matches!(r, Err(VaultError::Corrupted(_))), "{r:?}");
}

#[tokio::test]
async fn a_rolled_back_vault_reports_the_rollback_through_biometric_unlock() {
    let dir = TempDir::new().unwrap();
    let anchor = Arc::new(MemoryAnchor::new());
    let (vault, path) = pinned(&dir, &anchor);
    let older = std::fs::read(&path).unwrap();
    {
        let mut u = vault.unlock_with_password(PASSWORD).unwrap();
        u.set_password("h".into(), &secrecy::SecretString::from("p"))
            .unwrap();
    }
    std::fs::write(&path, older).unwrap();

    let r = vault.unlock_biometric().await;
    assert!(
        matches!(r, Err(VaultError::RollbackDetected { .. })),
        "{r:?}"
    );
}

#[test]
fn only_a_refusal_of_the_file_is_reported_as_itself() {
    use super::biometric::reported;
    for kept in [
        VaultError::Corrupted("x".into()),
        VaultError::RollbackDetected {
            expected: 2,
            actual: 1,
        },
        VaultError::InvalidFormat("x".into()),
        VaultError::UnsupportedVersion(9),
    ] {
        let shown = format!("{kept:?}");
        assert_eq!(format!("{:?}", reported(kept)), shown);
    }
    for hidden in [
        VaultError::BiometricFailed,
        VaultError::SecureEnclaveError("cancelled".into()),
        VaultError::Tpm2Error("x".into()),
    ] {
        assert!(matches!(reported(hidden), VaultError::BiometricFailed));
    }
}

#[test]
fn biometric_is_offered_only_on_a_signed_wrapper_under_the_pinned_key() {
    let dir = TempDir::new().unwrap();
    let anchor = Arc::new(MemoryAnchor::new());
    let (vault, path) = pinned(&dir, &anchor);
    let mut f = read_vault_file(&path).unwrap();
    let key = key_of(&f, PASSWORD);
    f.header.add_wrapper(platform_wrapper()).unwrap();

    // Added without re-signing: the signature no longer verifies.
    write(&path, &f);
    assert!(!vault.se_wrapper_offered(), "unsigned wrapper offered");

    // Re-signed by the vault key: offered.
    resign(&mut f, &key);
    write(&path, &f);
    assert!(vault.se_wrapper_offered(), "signed wrapper not offered");

    // Re-signed by another key, naming it: refused on the pin.
    let other = VaultKey::new();
    f.header.ed25519_pk = crypto::Ed25519PublicKey(other.derive_verifying_key().to_bytes());
    resign(&mut f, &other);
    write(&path, &f);
    assert!(!vault.se_wrapper_offered(), "another key's wrapper offered");
}
