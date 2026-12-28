//! The operating system's credential store: the login Keychain on macOS, the Secret Service on
//! Linux, the Credential Manager on Windows. The one door to it, for the vault's rollback anchor
//! and for multitop's own passwords.
//!
//! This is what `keyring` 4 is on these three systems, over the same `keyring-core` and the same
//! stores: one store for the process, made at the first use, and an entry named by a service and
//! an account. It stands here because keyring 4 holds the Linux store at the release that needs
//! zbus 5 (MON.ZBUSADVISORY). An entry's name is the store's, so what keyring wrote is found.

use std::sync::{Arc, LazyLock};

use keyring_core::{CredentialStore, Result};
pub use keyring_core::{Entry, Error};

static STORE: LazyLock<Result<Arc<CredentialStore>>> = LazyLock::new(open);

/// The credential `account` has under `service`. Naming it reads and writes nothing on macOS; on
/// Linux the first one opens the session with the Secret Service.
///
/// # Errors
///
/// `NoDefaultStore` when this machine's store cannot be opened, `Invalid` for an empty name.
pub fn entry(service: &str, account: &str) -> Result<Entry> {
    let store = STORE.as_ref().map_err(|_| Error::NoDefaultStore)?;
    Entry::new_in_store(store, service, account)
}

#[cfg(target_os = "macos")]
fn open() -> Result<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(target_os = "linux")]
fn open() -> Result<Arc<CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

#[cfg(windows)]
fn open() -> Result<Arc<CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use apple_native_keyring_store::keychain::{Cred, MacKeychainDomain};

    /// What a password is found by: the login Keychain, the service and the account, each as it is
    /// given. keyring 4 names an item the same way, so an existing one is the one that is read.
    /// The name only: nothing here asks the Keychain for the item.
    #[test]
    fn an_entry_names_the_login_keychains_item_by_service_and_account() {
        let entry = entry("multitop", "me@198.51.100.5:22").unwrap();
        let named = entry.as_any().downcast_ref::<Cred>().unwrap();
        let want = Cred {
            domain: MacKeychainDomain::User,
            service: "multitop".into(),
            account: "me@198.51.100.5:22".into(),
        };
        assert_eq!(named, &want);
    }

    #[test]
    fn a_name_that_would_match_any_item_is_refused() {
        assert!(matches!(entry("multitop", ""), Err(Error::Invalid(_, _))));
        assert!(matches!(entry("", "me"), Err(Error::Invalid(_, _))));
    }
}
