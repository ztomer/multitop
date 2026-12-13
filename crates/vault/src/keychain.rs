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

use crate::rollback::{AnchorRead, AnchorStore};

/// One keychain service per record kind.
pub struct KeychainAnchor {
    service: &'static str,
}

impl KeychainAnchor {
    /// Where the rollback counter lives.
    pub const ROLLBACK: Self = Self {
        service: "multitop-vault-rollback",
    };
}

impl AnchorStore for KeychainAnchor {
    fn read(&self, account: &str) -> AnchorRead {
        let Ok(entry) = keyring::Entry::new(self.service, account) else {
            return AnchorRead::Unavailable;
        };
        match entry.get_password() {
            Ok(v) => AnchorRead::Value(v),
            Err(keyring::Error::NoEntry) => AnchorRead::Absent,
            Err(_) => AnchorRead::Unavailable,
        }
    }

    fn write(&self, account: &str, value: &str) {
        if let Ok(entry) = keyring::Entry::new(self.service, account) {
            let _ = entry.set_password(value);
        }
    }
}
