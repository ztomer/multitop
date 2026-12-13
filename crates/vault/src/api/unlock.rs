//! Opening a vault: the biometric path, the password path, and the decryption
//! both of them end in.

use crate::crypto::{self, WrapperType};
use crate::format;
use crate::{VaultContents, VaultError};
use zeroize::Zeroize;

use super::{UnlockedVault, Vault};

impl Vault {
    /// Whether this vault can be opened with one touch on this machine.
    ///
    /// Three things have to be true at once, and any of them can be false on a
    /// machine that has a working Touch ID sensor:
    ///
    /// - the platform offers biometrics at all (Linux does not, yet -- see the
    ///   TPM2 note in the roadmap: `fprintd` can verify a finger but cannot
    ///   release a key, so it cannot unlock anything);
    /// - the vault carries a wrapper bound to *this* machine's enclave key,
    ///   which a vault created elsewhere or before the key was rebound does
    ///   not;
    /// - the config permits the OS keychain, which a test vault does not.
    ///
    /// Anything less and the caller asks for the master password instead. One
    /// prompt either way, never both -- which is the whole point: this is
    /// asked *before* a prompt goes up, so the user is never shown a biometric
    /// wait that was always going to fall through to typing.
    ///
    /// Reading the header rather than remembering the answer: the vault file
    /// can be replaced under a running program, and a cached "yes" would put up
    /// a Touch ID prompt for a wrapper that is no longer there.
    #[must_use]
    pub fn biometric_available(&self) -> bool {
        if !self.config.use_os_keychain || !crate::secure_enclave::is_available() {
            return false;
        }
        format::read_vault_file(&self.config.vault_path)
            .is_ok_and(|f| f.header.has_wrapper(WrapperType::SecureEnclave))
    }

    /// Unlock vault with password
    ///
    /// # Errors
    /// Returns `VaultError::Corrupted` if signature verification fails or the
    /// header names a signing key other than the vault key's,
    /// `VaultError::DecryptionFailed` if the password does not unwrap the key,
    /// `VaultError::Argon2Error` if hashing fails,
    /// `VaultError::DecryptionFailed` if decryption fails,
    /// `VaultError::Serialization` if contents cannot be parsed,
    /// `VaultError::Corrupted` if canary verification fails,
    /// or `VaultError::RollbackDetected` if rollback is detected.
    pub fn unlock_with_password(&self, password: &str) -> Result<UnlockedVault, VaultError> {
        self.unlock_with_password_then(password, &|_| Ok(()))
    }

    /// [`Self::unlock_with_password`], with `before_rename` run at the point a
    /// re-wrap would rename its new file over the vault (see `rewrap.rs`).
    pub(super) fn unlock_with_password_then(
        &self,
        password: &str,
        before_rename: super::rewrap::BeforeRename<'_>,
    ) -> Result<UnlockedVault, VaultError> {
        let vault_file = format::read_vault_file(&self.config.vault_path)?;

        // Verify signature
        crypto::verify_vault_signature(
            &vault_file.header.ed25519_pk,
            &vault_file.header.signed_data(&vault_file.ciphertext),
            &vault_file.header.signature,
        )
        .map_err(|_| VaultError::Corrupted("signature verification failed".into()))?;

        // A wrong password is answered at once, every time (owner ruling
        // 1011). The Argon2id cost below is the only price of a guess.
        // Find Argon2id wrapper
        let argon2id_wrapper = vault_file
            .header
            .get_wrapper(WrapperType::Argon2id)
            .ok_or_else(|| VaultError::Corrupted("no Argon2id wrapper found".into()))?;

        let params = &vault_file.header.argon2_params;
        let vault_key = crypto::unwrap_argon2id(
            &argon2id_wrapper.data,
            password,
            &vault_file.header.salt,
            params,
        )?;

        let unlocked = self.decrypt_and_load(vault_key, &vault_file)?;

        // Check rollback: ensure counter hasn't regressed.
        crate::rollback::check_counter(
            &self.config.vault_path,
            unlocked.header.counter,
            unlocked.header.created_timestamp_ms,
            self.config.use_os_keychain,
        )?;

        // A vault written at other Argon2id parameters is re-wrapped at the
        // standard ones now, while the password is at hand (owner ruling 1011).
        let unlocked = if self.wants_rewrap(&vault_file.header) {
            self.rewrap(unlocked, &vault_file, password, before_rename)
        } else {
            unlocked
        };

        // Repairing an orphaned Secure Enclave wrapper needs exactly the
        // authorisation just presented -- the master password -- so it happens
        // here rather than waiting for a prompt that does not exist. The repair
        // itself lives with the rest of the enclave code.
        #[cfg(target_os = "macos")]
        let unlocked = self.rebind_enclave_wrapper(unlocked);

        Ok(unlocked)
    }

    /// Decrypt vault contents with key: the funnel every opening path (password,
    /// Secure Enclave, TPM2, and the re-wrap's check of its own file) ends in.
    ///
    /// The header is first bound to `vault_key` (MON.VAULTUNLOCKPK). The
    /// callers check the signature against the key the header names, before
    /// any key is at hand; anyone who can write the file can name their own
    /// key and re-sign a header of their choosing, a raised rollback counter
    /// over an old ciphertext say. Here the key is at hand, so the header must
    /// name the key `vault_key` derives and be signed by it, before anything
    /// decrypts and before the caller's rollback check can trust its counter.
    ///
    /// # Errors
    /// Returns `VaultError::Corrupted` if the header names another signing key
    /// or its signature does not verify under the vault key's,
    /// `VaultError::DecryptionFailed` if decryption fails,
    /// `VaultError::Serialization` if contents cannot be parsed,
    /// or `VaultError::Corrupted` if canary verification fails.
    pub(super) fn decrypt_and_load(
        &self,
        vault_key: crypto::VaultKey,
        vault_file: &format::VaultFile,
    ) -> Result<UnlockedVault, VaultError> {
        let own = crypto::Ed25519PublicKey(vault_key.derive_verifying_key().to_bytes());
        if vault_file.header.ed25519_pk != own {
            return Err(VaultError::Corrupted(
                "header signing key is not the vault key's".into(),
            ));
        }
        crypto::verify_vault_signature(
            &own,
            &vault_file.header.signed_data(&vault_file.ciphertext),
            &vault_file.header.signature,
        )
        .map_err(|_| VaultError::Corrupted("signature verification failed".into()))?;

        let mut plaintext =
            crypto::decrypt_vault(&vault_key, &vault_file.header.nonce, &vault_file.ciphertext)?;

        let contents: VaultContents = serde_json::from_slice(&plaintext).map_err(|e| {
            plaintext.zeroize();
            VaultError::Serialization(e.to_string())
        })?;

        // Zeroize the plaintext after parsing
        plaintext.zeroize();

        // Verify canary
        if !contents.verify_canary(&vault_file.header.canary) {
            return Err(VaultError::Corrupted(
                "canary mismatch - wrong password or corrupted".into(),
            ));
        }

        let header = vault_file.header.clone();
        let file_path = self.config.vault_path.clone();

        // Lock vault key in memory to prevent swapping (best-effort)
        let key_lock = match crate::mlock::LockedMemory::new(vault_key.as_bytes()) {
            Ok(lock) => lock,
            Err(_e) => {
                // Best-effort only, and silent: see the note above about stderr
                // and the TUI. The vault works without the memory lock.
                crate::mlock::LockedMemory::noop()
            }
        };

        Ok(UnlockedVault {
            vault_key,
            _key_lock: key_lock,
            contents,
            header,
            file_path,
            use_os_keychain: self.config.use_os_keychain,
        })
    }
}
