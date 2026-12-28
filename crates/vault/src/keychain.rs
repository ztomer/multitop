//! The OS credential store, as an [`AnchorStore`].
//!
//! The vault keeps one record outside its own file, so that restoring or
//! deleting that file cannot reset it: the rollback anchor (`rollback.rs`). It
//! decides what to read and write through [`AnchorStore`], and is tested over
//! the in-memory store; this file is the one place it reaches the real
//! keychain. It is excluded from the coverage floor (`tools/coverage_check.sh`)
//! because running it writes real items and puts an authorization dialog in
//! front of whoever is at the keyboard -- the same reason multitop's
//! `password_store.rs` is.

use crate::credential_store::{self, Entry, Error};
use crate::rollback::{AnchorRead, AnchorStore};

/// One keychain service per record kind.
pub struct KeychainAnchor {
    service: &'static str,
    /// The way to the store: a test's is one in memory.
    entry: fn(&str, &str) -> Result<Entry, Error>,
}

impl KeychainAnchor {
    /// Where the rollback counter lives.
    pub const ROLLBACK: Self = Self {
        service: "multitop-vault-rollback",
        entry: credential_store::entry,
    };
}

impl AnchorStore for KeychainAnchor {
    fn read(&self, account: &str) -> AnchorRead {
        let Ok(entry) = (self.entry)(self.service, account) else {
            return AnchorRead::Unavailable;
        };
        match entry.get_password() {
            Ok(v) => AnchorRead::Value(v),
            Err(Error::NoEntry) => AnchorRead::Absent,
            Err(_) => AnchorRead::Unavailable,
        }
    }

    fn write(&self, account: &str, value: &str) {
        if let Ok(entry) = (self.entry)(self.service, account) {
            let _ = entry.set_password(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, LazyLock};

    use keyring_core::{mock, CredentialStore};

    use super::*;

    static STAND_IN: LazyLock<Arc<CredentialStore>> = LazyLock::new(|| mock::Store::new().unwrap());

    fn stand_in(service: &str, account: &str) -> Result<Entry, Error> {
        Entry::new_in_store(&STAND_IN, service, account)
    }

    fn no_store(_: &str, _: &str) -> Result<Entry, Error> {
        Err(Error::NoDefaultStore)
    }

    fn anchor(entry: fn(&str, &str) -> Result<Entry, Error>) -> KeychainAnchor {
        KeychainAnchor {
            entry,
            ..KeychainAnchor::ROLLBACK
        }
    }

    /// The record an earlier release wrote, by its service and account, is the one that is read.
    #[test]
    fn a_record_that_is_there_is_found_by_its_name() {
        let kept = stand_in("multitop-vault-rollback", "kept").unwrap();
        kept.set_password("41").unwrap();
        let anchor = anchor(stand_in);
        assert_eq!(anchor.read("kept"), AnchorRead::Value("41".into()));
        anchor.write("kept", "42");
        assert_eq!(kept.get_password().unwrap(), "42");
        assert_eq!(anchor.read("other"), AnchorRead::Absent);
    }

    /// A store that cannot be asked is never "no record": that would read as a first run.
    #[test]
    fn a_store_that_does_not_answer_is_unavailable() {
        let entry = stand_in("multitop-vault-rollback", "refused").unwrap();
        let credential: &mock::Cred = entry.as_any().downcast_ref().unwrap();
        credential.set_error(Error::NoStorageAccess("locked".into()));
        assert_eq!(anchor(stand_in).read("refused"), AnchorRead::Unavailable);
        let none = anchor(no_store);
        none.write("kept", "43");
        assert_eq!(none.read("kept"), AnchorRead::Unavailable);
    }
}
