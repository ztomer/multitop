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

use crate::{VaultConfig, VaultError};

pub use unlocked::{UnlockResult, UnlockedVault};

/// Vault manager
pub struct Vault {
    config: VaultConfig,
}

impl Vault {
    /// Create new vault manager
    #[must_use]
    pub const fn new(config: VaultConfig) -> Self {
        Self { config }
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
