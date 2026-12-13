//! Tests for the vault API.

use crate::api::*;
use crate::crypto::Argon2Params;
use crate::{VaultConfig, VaultError};
use secrecy::ExposeSecret;
use secrecy::SecretString;
use tempfile::TempDir;

fn fast_vault_config(path: std::path::PathBuf) -> VaultConfig {
    VaultConfig {
        vault_path: path,
        argon2_params: Some(Argon2Params {
            t: 1,
            m_kib: 32768,
            p: 1,
        }),
        // Tests never touch the real login keychain.
        use_os_keychain: false,
    }
}

#[tokio::test]
async fn test_vault_init_unlock() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    let password = "test-sudo-password-123";
    vault.initialize(password).unwrap();
    assert!(vault.exists());

    let mut unlocked = vault.unlock_with_password(password).unwrap();

    unlocked
        .set_password("server1:22".into(), &SecretString::from("pass123"))
        .unwrap();
    assert_eq!(
        unlocked.get_password("server1:22").unwrap().expose_secret(),
        "pass123"
    );

    unlocked.lock();
    let unlocked2 = vault.unlock_with_password(password).unwrap();
    assert_eq!(
        unlocked2
            .get_password("server1:22")
            .unwrap()
            .expose_secret(),
        "pass123"
    );
}

#[tokio::test]
async fn test_vault_change_password() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    let old_pass = "old-password";
    let new_pass = "new-password-456";

    vault.initialize(old_pass).unwrap();
    vault.change_password(old_pass, new_pass).unwrap();

    assert!(vault.unlock_with_password(old_pass).is_err());

    let unlocked = vault.unlock_with_password(new_pass).unwrap();
    assert!(unlocked.get_password("server1:22").is_none());
}

/// Owner ruling 1011: a wrong password is answered at once, every time.
///
/// There is no backoff and no hard stop. Ten wrong passwords in a row each get
/// the plain wrong-password answer, and the right one then unlocks. The vault
/// is built with `Vault::new`, the production constructor and its real clock,
/// so a delay anywhere on the path shows up as a refusal here.
#[tokio::test]
async fn ten_wrong_passwords_are_each_answered_at_once_and_the_right_one_unlocks() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let vault = Vault::new(fast_vault_config(path));
    let password = "correct-password";
    vault.initialize(password).unwrap();

    for attempt in 1..=10 {
        match vault.unlock_with_password("wrong") {
            Err(VaultError::DecryptionFailed) => {}
            Err(other) => panic!("wrong attempt {attempt} was refused, not answered: {other}"),
            Ok(_) => panic!("wrong attempt {attempt} unlocked the vault"),
        }
    }
    let unlocked = vault.unlock_with_password(password).unwrap();
    assert!(unlocked.get_password("test").is_none());
}

#[tokio::test]
async fn test_vault_exists_and_path() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path.clone());
    let vault = Vault::new(config);

    assert!(!vault.exists());
    assert_eq!(vault.path(), &path);

    vault.initialize("password").unwrap();
    assert!(vault.exists());
}

#[tokio::test]
async fn test_vault_initialize_already_exists() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("password").unwrap();
    let result = vault.initialize("password");
    assert!(result.is_err());
    assert!(matches!(result, Err(VaultError::AlreadyExists(_))));
}

#[tokio::test]
async fn test_vault_unlock_wrong_password() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("correct-password").unwrap();
    let result = vault.unlock_with_password("wrong-password");
    assert!(result.is_err());
}

#[tokio::test]
async fn test_vault_unlock_biometric_fallback() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("password").unwrap();

    // Biometric will fail, should fall back to password prompt
    // Since we can't mock stdin, this will fail with IO error
    let result = vault.unlock_biometric().await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_vault_unlock_biometric_no_fallback() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("password").unwrap();

    // Biometric will fail, no fallback
    let result = vault.unlock_biometric().await;
    assert!(result.is_err());
    assert!(matches!(result, Err(VaultError::BiometricFailed)));
}

/// `Vault` must not grow a second home for an unlocked vault.
///
/// It had one: an `Option<UnlockedVault>` cache that nothing ever wrote to.
/// `get_unlocked` therefore always missed and always did a fresh biometric
/// unlock despite its name, and `Vault::lock` -- documented as "clear
/// memory" -- took from a field that was permanently `None`, so it was a
/// no-op that read as a security control. Its test asserted nothing and
/// passed; `get_unlocked`'s asserted the miss.
///
/// The unlocked vault belongs to the caller (multitop holds it in
/// `VaultState::Unlocked`). Two owners of one key, with independent
/// lifetimes, is the state this asserts cannot come back.
#[test]
fn the_vault_holds_no_second_copy_of_an_unlocked_one() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let vault = Vault::new(fast_vault_config(path));
    // Every field, spelled out: a cache added here would have to be added
    // to this list too, which is the point at which someone asks why.
    // `anchor` is the rollback anchor's store handle, not vault state.
    let Vault {
        config: _,
        anchor: _,
    } = vault;
}

#[tokio::test]
async fn test_vault_delete() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("password").unwrap();
    assert!(vault.exists());

    vault.delete().unwrap();
    assert!(!vault.exists());
}

#[tokio::test]
async fn test_vault_delete_nonexistent() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("nonexistent.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    // Should not error
    vault.delete().unwrap();
}

#[tokio::test]
async fn test_unlocked_vault_remove_password() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("password").unwrap();
    let mut unlocked = vault.unlock_with_password("password").unwrap();

    unlocked
        .set_password("server1:22".into(), &SecretString::from("pass1"))
        .unwrap();
    assert!(unlocked.get_password("server1:22").is_some());

    let removed = unlocked.remove_password("server1:22").unwrap();
    assert!(removed);
    assert!(unlocked.get_password("server1:22").is_none());
}

#[tokio::test]
async fn test_unlocked_vault_remove_nonexistent_password() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("password").unwrap();
    let mut unlocked = vault.unlock_with_password("password").unwrap();

    let removed = unlocked.remove_password("nonexistent").unwrap();
    assert!(!removed);
}

#[tokio::test]
async fn test_unlocked_vault_hosts() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("password").unwrap();
    let mut unlocked = vault.unlock_with_password("password").unwrap();

    assert_eq!(unlocked.hosts(), [] as [String; 0]);

    unlocked
        .set_password("server1:22".into(), &SecretString::from("pass1"))
        .unwrap();
    unlocked
        .set_password("server2:22".into(), &SecretString::from("pass2"))
        .unwrap();

    let mut hosts = unlocked.hosts();
    hosts.sort();
    assert_eq!(hosts, vec!["server1:22", "server2:22"]);
}

#[tokio::test]
async fn test_unlocked_vault_persists_after_save() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("password").unwrap();

    {
        let mut unlocked = vault.unlock_with_password("password").unwrap();
        unlocked
            .set_password("server1:22".into(), &SecretString::from("pass1"))
            .unwrap();
    }

    // Unlock again and check password persisted
    let unlocked = vault.unlock_with_password("password").unwrap();
    assert_eq!(
        unlocked.get_password("server1:22").unwrap().expose_secret(),
        "pass1"
    );
}

#[tokio::test]
async fn test_vault_multiple_servers() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Vault::new(config);

    vault.initialize("password").unwrap();
    let mut unlocked = vault.unlock_with_password("password").unwrap();

    // Add multiple server passwords
    for i in 0..10 {
        let host = format!("server{i}:22");
        let pass = format!("pass{i}");
        unlocked
            .set_password(host, &SecretString::from(pass.as_str()))
            .unwrap();
    }

    // Verify all passwords
    for i in 0..10 {
        let host = format!("server{i}:22");
        let pass = format!("pass{i}");
        assert_eq!(unlocked.get_password(&host).unwrap().expose_secret(), pass);
    }

    assert_eq!(unlocked.hosts().len(), 10);
}

#[tokio::test]
async fn test_vault_concurrent_access() {
    use std::sync::Arc;

    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let config = fast_vault_config(path);
    let vault = Arc::new(Vault::new(config));

    vault.initialize("password").unwrap();

    let mut handles = vec![];
    for i in 0..5 {
        let vault = vault.clone();
        handles.push(tokio::spawn(async move {
            let mut unlocked = vault.unlock_with_password("password").unwrap();
            let host = format!("server{i}:22");
            let pass = format!("pass{i}");
            unlocked
                .set_password(host, &SecretString::from(pass.as_str()))
                .unwrap();
        }));
    }

    for handle in handles {
        handle.await.unwrap();
    }

    // Verify all passwords were saved (last writer wins for each host)
    let unlocked = vault.unlock_with_password("password").unwrap();
    assert_eq!(unlocked.hosts().len(), 5);
}

// `decrypt_and_load` past a correct key and a valid signature: what decrypts
// must still parse as vault contents and carry the header's canary, or the
// vault is refused.
fn reencrypted(plaintext: &[u8]) -> (Vault, crate::crypto::VaultKey, crate::VaultFile, TempDir) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test_vault.bin");
    let vault = Vault::new(fast_vault_config(path.clone()));
    vault.initialize("pw-canary").unwrap();
    let mut file = crate::read_vault_file(&path).unwrap();
    let wrapper = file
        .header
        .get_wrapper(crate::crypto::WrapperType::Argon2id)
        .unwrap();
    let unwrap = || {
        crate::crypto::unwrap_argon2id(
            &wrapper.data,
            "pw-canary",
            &file.header.salt,
            &file.header.argon2_params,
        )
        .unwrap()
    };
    let (key, sealing_key) = (unwrap(), unwrap());
    let (ciphertext, nonce) = crate::crypto::encrypt_vault(&sealing_key, plaintext).unwrap();
    file.header.nonce = nonce;
    file.ciphertext = ciphertext;
    // Re-signed as a save would: `decrypt_and_load` checks the signature itself
    // (MON.VAULTUNLOCKPK), and these tests are about what lies past it.
    file.header.signature =
        crate::crypto::sign_vault(&sealing_key, &file.header.signed_data(&file.ciphertext));
    (vault, key, file, dir)
}

#[test]
fn contents_that_do_not_parse_are_a_serialization_error() {
    let (vault, key, file, _dir) = reencrypted(b"not json");
    let err = vault.decrypt_and_load(key, &file).err().unwrap();
    assert!(matches!(err, VaultError::Serialization(_)), "{err:?}");
}

#[test]
fn contents_with_another_canary_are_refused_as_corrupted() {
    let mut contents = crate::VaultContents::default();
    contents.set_canary("not-the-header-canary".into());
    let (vault, key, file, _dir) = reencrypted(&serde_json::to_vec(&contents).unwrap());
    let err = vault.decrypt_and_load(key, &file).err().unwrap();
    assert!(
        matches!(&err, VaultError::Corrupted(m) if m.contains("canary")),
        "{err:?}"
    );
}
