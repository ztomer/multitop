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
        self.se_wrapper_offered()
    }

    /// Whether the vault file carries a Secure Enclave wrapper worth a prompt:
    /// a header whose signature verifies (MON.VAULTBIOMETRICMSG), naming the
    /// key the rollback anchor pins and not older than it. Without the vault
    /// key that is all that can be known before the prompt; the unlock checks
    /// everything again.
    pub(super) fn se_wrapper_offered(&self) -> bool {
        self.read_verified().is_ok_and(|f| {
            f.header.has_wrapper(WrapperType::SecureEnclave) && self.admit_platform(&f).is_ok()
        })
    }

    /// Before a Secure Enclave or TPM2 is asked for the key: the anchor must
    /// already pin the key this header names, and the header must not be older
    /// than the anchor. A platform wrapper is sealed with a public key, so
    /// anyone who can write the file can seal a key of their own to this
    /// machine; only the password can pin a key (MON.VAULTANCHORKEY).
    ///
    /// # Errors
    /// `VaultError::Corrupted` for another key, `VaultError::RollbackDetected`
    /// for an older file, `VaultError::BiometricFailed` when nothing is pinned
    /// yet (the caller then asks for the password, which pins it).
    pub(super) fn admit_platform(&self, file: &format::VaultFile) -> Result<(), VaultError> {
        let Some(anchor) = self.anchor() else {
            return Ok(());
        };
        match crate::rollback::verdict_in(
            anchor,
            &self.config.vault_path,
            &super::seen(&file.header),
        )? {
            crate::rollback::Verdict::Pinned { .. } => Ok(()),
            _ => Err(VaultError::BiometricFailed),
        }
    }

    /// The tail every opening path shares once it holds a key: decrypt, then
    /// the rollback anchor (which a password unlock may pin and a platform
    /// unlock may not). One function, so the paths cannot drift apart.
    ///
    /// # Errors
    /// As [`Self::decrypt_and_load`] and `rollback::check_in`.
    pub(super) fn open_released(
        &self,
        vault_key: crypto::VaultKey,
        vault_file: &format::VaultFile,
        opener: crate::rollback::Opener,
    ) -> Result<UnlockedVault, VaultError> {
        let unlocked = self.decrypt_and_load(vault_key, vault_file)?;
        // After decrypt_and_load, so the key compared is one proven to derive
        // from the key that decrypted the vault, and a vault that does not
        // open never moves the anchor.
        if let Some(anchor) = self.anchor() {
            crate::rollback::check_in(
                anchor,
                &self.config.vault_path,
                &super::seen(&unlocked.header),
                opener,
            )?;
        }
        Ok(unlocked)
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
    /// `VaultError::Corrupted` if the vault's key is not the one this machine
    /// pinned, or `VaultError::RollbackDetected` if rollback is detected.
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

        // Decrypt, then the rollback anchor, BEFORE any re-wrap writes.
        let unlocked =
            self.open_released(vault_key, &vault_file, crate::rollback::Opener::Password)?;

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
            anchor: self.anchor.clone(),
        })
    }
}
