//! High-level Vault API.
//!
//! Split by what a caller is doing: [`init`] creates one, [`unlock`] opens one,
//! [`password`] changes what opens it, [`unlocked`] is the handle you get back,
//! and [`biometric`] is the rule deciding whether an enclave wrapper is stale.

mod biometric;
mod enclave;
mod init;
mod password;
mod rewrap;
mod unlock;
mod unlocked;

#[cfg(test)]
#[path = "anchor_key_tests.rs"]
mod anchor_key_tests;
#[cfg(test)]
#[path = "api_tests.rs"]
mod api_tests;
#[cfg(test)]
#[path = "kdf_migration_tests.rs"]
mod kdf_migration_tests;
#[cfg(test)]
#[path = "key_binding_tests.rs"]
mod key_binding_tests;
#[cfg(test)]
#[path = "keychain_policy_tests.rs"]
mod keychain_policy_tests;

use crate::rollback::{AnchorHandle, Seen};
use crate::{VaultConfig, VaultError};

pub use unlocked::{UnlockResult, UnlockedVault};

/// Vault manager
pub struct Vault {
    config: VaultConfig,
    /// The rollback anchor (`rollback.rs`): the OS keychain when the
    /// configuration allows it, none otherwise. One handle, shared with every
    /// `UnlockedVault` this opens, so a check and the save after it cannot
    /// consult different stores.
    anchor: Option<AnchorHandle>,
}

impl Vault {
    /// Create new vault manager
    #[must_use]
    pub fn new(config: VaultConfig) -> Self {
        let anchor = config.use_os_keychain.then(|| -> AnchorHandle {
            std::sync::Arc::new(crate::rollback::KeychainAnchor::ROLLBACK)
        });
        Self { config, anchor }
    }

    fn anchor(&self) -> Option<&dyn crate::rollback::AnchorStore> {
        self.anchor
            .as_deref()
            .map(|a| a as &dyn crate::rollback::AnchorStore)
    }

    /// Delete vault file
    ///
    /// # Errors
    /// Returns `VaultError::Io` if the vault file cannot be deleted.
    pub fn delete(&self) -> Result<(), VaultError> {
        if self.exists() {
            std::fs::remove_file(&self.config.vault_path).map_err(VaultError::Io)?;
        }
        Ok(())
    }
}

/// What the anchor is compared against for a header.
pub(crate) const fn seen(header: &crate::format::VaultHeader) -> Seen {
    Seen {
        counter: header.counter,
        created_ts: header.created_timestamp_ms,
        key: header.ed25519_pk.0,
    }
}
