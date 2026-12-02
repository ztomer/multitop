//! The OS credential store, as an [`AnchorStore`].
//!
//! The vault keeps two records outside its own file, so that restoring or
//! deleting that file cannot reset them: the rollback anchor (`rollback.rs`)
//! and the rate limiter's attempt count (`lockout/state.rs`). Both decide what
//! to read and write through [`AnchorStore`], and are tested over the
//! in-memory store; this file is the one place either reaches the real
//! keychain. It is excluded from the coverage floor (`tools/coverage_check.sh`)
//! because running it writes real items and puts an authorization dialog in
//! front of whoever is at the keyboard -- the same reason multitop's
//! `password_store.rs` is.

use crate::rollback::{AnchorRead, AnchorStore};

/// One keychain service; each record kind has its own.
pub struct KeychainAnchor {
    service: &'static str,
}

impl KeychainAnchor {
    /// Where the rollback counter lives.
    pub const ROLLBACK: Self = Self {
        service: "multitop-vault-rollback",
    };
    /// Where the rate limiter's state lives.
    pub const LOCKOUT: Self = Self {
        service: "multitop-vault-lockout",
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
