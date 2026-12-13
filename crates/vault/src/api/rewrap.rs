//! Re-wrapping an open vault at the standard Argon2id parameters.
//!
//! Owner ruling 1011: a vault written at other parameters (the old per-machine
//! pick ran to 1 GiB and ten passes) is re-wrapped at
//! [`Argon2Params::RFC9106_SECOND`] on its next password unlock. Only the
//! password wrapper changes: a fresh salt, the new parameters, the same vault
//! key wrapped under the same password, re-signed. The ciphertext, its nonce,
//! the rollback counter and every other wrapper are carried byte for byte, so
//! no keychain write happens and a handle opened from the old file elsewhere
//! still saves a valid vault.
//!
//! Crash safety is [`format::atomic_write_vault_checked`]'s: the new file is
//! written and fsynced beside the old one, checked, and only then renamed over
//! it. Dying anywhere before the rename leaves the old vault in place, which
//! opens; dying after it leaves the new one, which was checked on disk before
//! the rename. The check, in order: the bytes on disk are exactly the intended
//! ones; they parse, carry the target parameters and a valid signature; the
//! password unwraps the same vault key at those parameters; the contents
//! decrypt with their canary; and, last before the rename, the vault on disk
//! is still the one that was opened.
//!
//! It is best effort. Any refusal leaves the vault as it was and the unlock
//! still succeeds; the next password unlock tries again. A biometric unlock
//! cannot re-wrap (it holds no password) and leaves the parameters alone.

use std::path::Path;

use crate::crypto::{self, Argon2Params, WrapperType};
use crate::format::{self, VaultFile, VaultHeader};
use crate::VaultError;

use super::{UnlockedVault, Vault};

/// What runs on the checked temp file just before the rename. Production
/// passes one that does nothing; a test passes a failure there to stand in for
/// a crash between the write and the rename.
pub(super) type BeforeRename<'a> = &'a dyn Fn(&Path) -> Result<(), VaultError>;

impl Vault {
    /// Whether an unlocked vault should be re-wrapped: the configuration does
    /// not pin parameters (production never does; tests pin cheap ones and
    /// are never re-wrapped), and the header carries other ones.
    pub(super) fn wants_rewrap(&self, header: &VaultHeader) -> bool {
        self.config.argon2_params.is_none() && header.argon2_params != Argon2Params::RFC9106_SECOND
    }

    /// Re-wrap `unlocked` (opened from `opened` with `password`) at the
    /// standard parameters, best effort: the handle comes back carrying the new
    /// header if the new file landed, the old one otherwise.
    pub(super) fn rewrap(
        &self,
        mut unlocked: UnlockedVault,
        opened: &VaultFile,
        password: &str,
        before_rename: BeforeRename<'_>,
    ) -> UnlockedVault {
        if let Ok(header) = self.try_rewrap(&unlocked.vault_key, opened, password, before_rename) {
            unlocked.header = header;
        }
        unlocked
    }

    fn try_rewrap(
        &self,
        key: &crypto::VaultKey,
        opened: &VaultFile,
        password: &str,
        before_rename: BeforeRename<'_>,
    ) -> Result<VaultHeader, VaultError> {
        let path = &self.config.vault_path;
        // A rename over a symlink replaces the link, not what it points at.
        if std::fs::symlink_metadata(path)
            .map_err(VaultError::Io)?
            .file_type()
            .is_symlink()
        {
            return Err(VaultError::Other(
                "a symlinked vault is not re-wrapped".into(),
            ));
        }
        // The header's signature was checked against the key the header itself
        // names. Re-signing under the real key must not vouch for a header
        // whose key is someone else's.
        if opened.header.ed25519_pk.0 != key.derive_verifying_key().to_bytes() {
            return Err(VaultError::Corrupted(
                "header signing key is not the vault key's".into(),
            ));
        }
        let target = Argon2Params::RFC9106_SECOND;
        target.validate()?;

        let mut header = opened.header.clone();
        let salt = crypto::generate_salt();
        let wrapped = crypto::wrap_argon2id(key, password, &salt, &target)?;
        header.salt = salt;
        header.argon2_params = target;
        header.replace_wrapper(crypto::Wrapper::new(WrapperType::Argon2id, wrapped)?)?;
        header.signature = crypto::sign_vault(key, &header.signed_data(&opened.ciphertext));

        let mut intended = header.to_bytes();
        intended.extend_from_slice(&opened.ciphertext);
        format::atomic_write_vault_checked(path, &header, &opened.ciphertext, |tmp| {
            self.check_rewrapped(tmp, &intended, key, password)?;
            before_rename(tmp)?;
            still_the_opened_vault(path, opened)
        })?;
        Ok(header)
    }

    /// The written temp file opens with `password` to `key` at the target
    /// parameters, and is exactly the bytes intended.
    fn check_rewrapped(
        &self,
        tmp: &Path,
        intended: &[u8],
        key: &crypto::VaultKey,
        password: &str,
    ) -> Result<(), VaultError> {
        if std::fs::read(tmp).map_err(VaultError::Io)? != intended {
            return Err(VaultError::Corrupted(
                "re-wrapped file differs from what was written".into(),
            ));
        }
        let file = format::read_vault_file(tmp)?;
        if file.header.argon2_params != Argon2Params::RFC9106_SECOND {
            return Err(VaultError::Corrupted(
                "re-wrapped file has other parameters".into(),
            ));
        }
        crypto::verify_vault_signature(
            &file.header.ed25519_pk,
            &file.header.signed_data(&file.ciphertext),
            &file.header.signature,
        )
        .map_err(|_| VaultError::Corrupted("re-wrapped file signature".into()))?;
        let wrapper = file
            .header
            .get_wrapper(WrapperType::Argon2id)
            .ok_or_else(|| {
                VaultError::Corrupted("re-wrapped file has no Argon2id wrapper".into())
            })?;
        let unwrapped = crypto::unwrap_argon2id(
            &wrapper.data,
            password,
            &file.header.salt,
            &file.header.argon2_params,
        )?;
        // Compared by the public key each derives: equal keys, equal outputs,
        // and no secret bytes compared.
        if unwrapped.derive_verifying_key() != key.derive_verifying_key() {
            return Err(VaultError::Corrupted(
                "re-wrapped file holds another key".into(),
            ));
        }
        // Decrypts and checks the canary; the handle is dropped at once.
        self.decrypt_and_load(unwrapped, &file).map(drop)
    }
}

/// The vault on disk is still the file that was opened: nothing saved over
/// it while the new wrapper was being derived.
fn still_the_opened_vault(path: &Path, opened: &VaultFile) -> Result<(), VaultError> {
    let now = format::read_vault_file(path)?;
    if now.header.signature == opened.header.signature && now.ciphertext == opened.ciphertext {
        Ok(())
    } else {
        Err(VaultError::Other(
            "the vault changed while it was being re-wrapped".into(),
        ))
    }
}
