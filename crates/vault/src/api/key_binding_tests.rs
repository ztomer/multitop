//! MON.VAULTUNLOCKPK: a vault opens only if its header is signed by the key
//! the vault key derives, never by whatever key the header names.
//!
//! The signature is first checked against `header.ed25519_pk`, the key the
//! header carries. Anyone who can write the file can put their own key there
//! and re-sign a header of their choosing -- a raised rollback counter over an
//! old ciphertext, say -- and that first check passes. Every opening path ends
//! in `decrypt_and_load`, which holds the vault key, so the binding is checked
//! there: password, Secure Enclave and TPM2 alike.

use crate::api::Vault;
use crate::crypto::{
    self, Argon2Params, Ed25519PublicKey, Ed25519Signature, VaultKey, WrapperType,
};
use crate::format::{read_vault_file, VaultFile};
use crate::{VaultConfig, VaultError};
use tempfile::TempDir;

const PASSWORD: &str = "correct horse";

fn planted(dir: &TempDir) -> (Vault, std::path::PathBuf) {
    let path = dir.path().join("vault.bin");
    let vault = Vault::new(VaultConfig {
        vault_path: path.clone(),
        argon2_params: Some(Argon2Params::from_config(1, 32, 1)),
        use_os_keychain: false,
    });
    vault.initialize(PASSWORD).unwrap();
    (vault, path)
}

/// Rewrite the vault at `path` with its counter raised by ten, naming `pk` and
/// signed by `sign`. Returns what was written.
fn forge(
    path: &std::path::Path,
    pk: [u8; 32],
    sign: &dyn Fn(&[u8]) -> Ed25519Signature,
) -> VaultFile {
    let mut f = read_vault_file(path).unwrap();
    f.header.counter += 10;
    f.header.ed25519_pk = Ed25519PublicKey(pk);
    f.header.signature = sign(&f.header.signed_data(&f.ciphertext));
    std::fs::write(path, [f.header.to_bytes(), f.ciphertext.clone()].concat()).unwrap();
    // The plant passes the check against the header's own key, which is all
    // unlock did before: without this the test could go red for another reason.
    crypto::verify_vault_signature(
        &f.header.ed25519_pk,
        &f.header.signed_data(&f.ciphertext),
        &f.header.signature,
    )
    .expect("the forged header verifies under the key it names");
    f
}

fn re_signed_by_another_key(path: &std::path::Path) -> VaultFile {
    let forger = VaultKey::new();
    forge(path, forger.derive_verifying_key().to_bytes(), &|data| {
        crypto::sign_vault(&forger, data)
    })
}

fn names_the_key_mismatch(err: &VaultError) -> bool {
    matches!(err, VaultError::Corrupted(m) if m.contains("signing key is not the vault key's"))
}

fn the_vault_key(vault: &Vault) -> VaultKey {
    let f = read_vault_file(&vault.config.vault_path).unwrap();
    let w = f.header.get_wrapper(WrapperType::Argon2id).unwrap();
    crypto::unwrap_argon2id(&w.data, PASSWORD, &f.header.salt, &f.header.argon2_params).unwrap()
}

#[test]
fn a_header_re_signed_by_another_key_with_a_higher_counter_does_not_open() {
    let dir = TempDir::new().unwrap();
    let (vault, path) = planted(&dir);
    re_signed_by_another_key(&path);
    let err = vault
        .unlock_with_password(PASSWORD)
        .expect_err("the forged header opened");
    assert!(names_the_key_mismatch(&err), "{err:?}");
}

#[test]
fn a_small_order_header_key_with_a_trivial_signature_does_not_open() {
    // The identity point as the key, and R = identity, S = 0 as the signature:
    // non-strict Ed25519 verification accepts it over any message.
    let dir = TempDir::new().unwrap();
    let (vault, path) = planted(&dir);
    let mut identity = [0u8; 32];
    identity[0] = 1;
    forge(&path, identity, &|_| {
        let mut sig = [0u8; 64];
        sig[0] = 1;
        Ed25519Signature(sig)
    });
    let err = vault
        .unlock_with_password(PASSWORD)
        .expect_err("the forged header opened");
    assert!(names_the_key_mismatch(&err), "{err:?}");
}

#[test]
fn the_funnel_every_unlock_path_ends_in_refuses_a_foreign_header_key() {
    // The Secure Enclave and TPM2 paths hand their released key to
    // `decrypt_and_load`; neither can run in a unit test, the funnel can.
    let dir = TempDir::new().unwrap();
    let (vault, path) = planted(&dir);
    let key = the_vault_key(&vault);
    let forged = re_signed_by_another_key(&path);
    let err = vault
        .decrypt_and_load(key, &forged)
        .expect_err("the funnel opened it");
    assert!(names_the_key_mismatch(&err), "{err:?}");
}

#[test]
fn the_funnel_checks_the_signature_itself_rather_than_trusting_its_caller() {
    // The vault's own key in the header, and a counter changed after signing.
    let dir = TempDir::new().unwrap();
    let (vault, path) = planted(&dir);
    let key = the_vault_key(&vault);
    let mut f = read_vault_file(&path).unwrap();
    f.header.counter += 10;
    let err = vault
        .decrypt_and_load(key, &f)
        .expect_err("an unsigned counter opened");
    assert!(
        matches!(&err, VaultError::Corrupted(m) if m.contains("signature")),
        "{err:?}"
    );
}

#[test]
fn an_untampered_vault_still_opens_through_the_funnel() {
    let dir = TempDir::new().unwrap();
    let (vault, path) = planted(&dir);
    let key = the_vault_key(&vault);
    let f = read_vault_file(&path).unwrap();
    assert!(vault.decrypt_and_load(key, &f).is_ok());
    assert!(vault.unlock_with_password(PASSWORD).is_ok());
}
