//! The rollback anchor: the one record the vault keeps outside its own file.
//!
//! It holds the counter, the timestamp and (MON.VAULTANCHORKEY) the header key
//! of the last vault this machine opened or wrote at a path, so that putting an
//! older file back, or a whole vault built under someone else's key, is refused
//! even though each of those files carries a valid signature of its own.

use sha2::{Digest, Sha256};
use std::path::Path;

/// The keychain account for a vault: SHA-256 over its absolute path, taken
/// lexically. Not `canonicalize`: that follows a symlink, so anyone who could
/// write the directory could point `vault.bin` at a file of theirs and be
/// checked against an account that holds nothing (the anchor would be absent,
/// and an absent anchor adopts whatever it is shown). On a path with no
/// symlinks the two agree, so an anchor written before this change still
/// names the same account.
pub(crate) fn account(vault_path: &Path) -> String {
    let absolute = std::path::absolute(vault_path).unwrap_or_else(|_| vault_path.to_path_buf());
    let hash = Sha256::digest(absolute.to_string_lossy().as_bytes());
    hex::encode(hash)
}

/// What an opened (or just written) vault says about itself: what the anchor
/// is compared against and, when it moves, what it is set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub counter: u32,
    pub created_ts: u64,
    /// The header's Ed25519 key, which every opening path has proven is the
    /// one the vault key derives before the anchor is consulted.
    pub key: [u8; 32],
}

impl Seen {
    fn encode(&self) -> String {
        format!(
            "{}:{}:{}",
            self.counter,
            self.created_ts,
            hex::encode(self.key)
        )
    }
}

/// A parsed anchor. `key` is `None` for one written before MON.VAULTANCHORKEY
/// ("counter:ts"), which the next password unlock upgrades.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stored {
    pub counter: u32,
    pub created_ts: u64,
    pub key: Option<[u8; 32]>,
}

/// The refusal when the vault's key is not the pinned one. A distinct text,
/// so a caller (and a test) can tell a substituted vault from a damaged one.
pub const NOT_THE_PINNED_KEY: &str = "the vault's key is not the one this machine pinned";

/// The next `created_ts` for a vault last stamped `previous`: now, but always
/// later than `previous`, so a clock that stepped back can never make a newer
/// file look older than the one it replaced (or older than the anchor).
#[must_use]
pub fn next_ts(previous: u64) -> u64 {
    crate::crypto::now_ms().max(previous.saturating_add(1))
}

/// What reading the anchor produced.
///
/// `Absent` and `Unavailable` must stay distinct. An absent anchor is a first
/// unlock and should be written; an unavailable one is a transient read failure,
/// and writing then could overwrite a good anchor with a lower counter, which
/// would weaken detection rather than degrade it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorRead {
    Value(String),
    Absent,
    Unavailable,
}

/// Where the rollback anchor is kept.
///
/// The anchor only works if it lives somewhere that restoring an old vault file
/// does not also restore, which is why production uses the OS credential store.
/// This trait exists so the comparison logic can be tested at all: the
/// keychain-backed store cannot run in the suite -- it would write real items
/// and put an authorization dialog in front of whoever is at the keyboard -- so
/// before this, every branch of rollback detection was unreachable from any
/// test, in a security control.
pub trait AnchorStore {
    fn read(&self, account: &str) -> AnchorRead;
    fn write(&self, account: &str, value: &str);
}

/// The store a `Vault` and its handles share: the keychain in production,
/// `None` where the configuration forbids it, a [`MemoryAnchor`] in tests.
pub type AnchorHandle = std::sync::Arc<dyn AnchorStore + Send + Sync>;

pub use crate::keychain::KeychainAnchor;

/// An in-memory anchor, for tests only.
///
/// Not a security boundary and never used in production: it exists so the
/// detection logic below can be exercised without touching the real keychain.
#[derive(Default)]
pub struct MemoryAnchor(std::sync::Mutex<std::collections::HashMap<String, String>>);

impl MemoryAnchor {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl AnchorStore for MemoryAnchor {
    fn read(&self, account: &str) -> AnchorRead {
        self.0.lock().map_or(AnchorRead::Unavailable, |g| {
            g.get(account)
                .map_or(AnchorRead::Absent, |v| AnchorRead::Value(v.clone()))
        })
    }

    fn write(&self, account: &str, value: &str) {
        if let Ok(mut g) = self.0.lock() {
            g.insert(account.to_string(), value.to_string());
        }
    }
}

/// An anchor that is never readable and never writable, for tests that need to
/// assert the unavailable path.
pub struct UnavailableAnchor;

impl AnchorStore for UnavailableAnchor {
    fn read(&self, _account: &str) -> AnchorRead {
        AnchorRead::Unavailable
    }
    fn write(&self, _account: &str, _value: &str) {}
}

/// Write the anchor: after a save, a re-wrap or a vault's creation.
///
/// # Accepted limitation
///
/// A failed write is swallowed. The anchor can then only fall BEHIND the
/// vault, never ahead of it, so a legitimate vault is never refused for it;
/// and the next unlock of the newer file writes it again ([`check_in`]
/// ratchets a pinned anchor forward). Failing the save outright would block
/// the user from writing their own vault over a transient keychain error.
pub fn store_in(store: &dyn AnchorStore, vault_path: &Path, seen: &Seen) {
    store.write(&account(vault_path), &seen.encode());
}

/// How the anchor stands against a vault, read only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The anchor pins this vault's key and the vault has not gone back;
    /// `current` when the anchor already holds exactly these values.
    Pinned { current: bool },
    /// An anchor from before keys were pinned, and the vault has not gone back.
    Legacy,
    /// No anchor: the first unlock of this path on this machine.
    Absent,
    /// The store could not be read, or holds something unparseable.
    Unknown,
}

/// Compare `seen` against the anchor for `vault_path`. Writes nothing.
///
/// # Errors
/// `VaultError::Corrupted` ([`NOT_THE_PINNED_KEY`]) if the anchor pins another
/// key; `VaultError::RollbackDetected` if the counter or timestamp went back.
pub fn verdict_in(
    store: &dyn AnchorStore,
    vault_path: &Path,
    seen: &Seen,
) -> Result<Verdict, crate::VaultError> {
    let value = match store.read(&account(vault_path)) {
        AnchorRead::Value(v) => v,
        AnchorRead::Absent => return Ok(Verdict::Absent),
        AnchorRead::Unavailable => return Ok(Verdict::Unknown),
    };
    // An unparseable anchor skips the check rather than half doing it: the
    // inline parser that used to live here turned "abc:123" into counter 0.
    let Some(stored) = parse_anchor(&value) else {
        return Ok(Verdict::Unknown);
    };
    if stored.key.is_some_and(|k| k != seen.key) {
        return Err(crate::VaultError::Corrupted(NOT_THE_PINNED_KEY.into()));
    }
    // Also checks created_ts, which catches a file whose counter did not move:
    // a re-wrap's predecessor, or a different vault that happens to be high.
    if seen.counter < stored.counter || seen.created_ts < stored.created_ts {
        return Err(crate::VaultError::RollbackDetected {
            expected: stored.counter,
            actual: seen.counter,
        });
    }
    Ok(if stored.key.is_some() {
        Verdict::Pinned {
            current: seen.counter == stored.counter && seen.created_ts == stored.created_ts,
        }
    } else {
        Verdict::Legacy
    })
}

/// Which kind of unlock is asking. Only the password proves the owner: a
/// Secure Enclave or TPM2 wrapper is sealed with a PUBLIC key, so anyone who
/// can write the file can seal a key of their own to this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opener {
    Password,
    Platform,
}

/// Check an opened vault against its anchor and move the anchor up to it.
///
/// A password unlock may pin: an absent or pre-key anchor is set to this
/// vault, its key included. A platform unlock may not: it is admitted only by
/// an anchor that already pins this key ([`VaultError::BiometricFailed`]
/// otherwise, so the caller asks for the password once). Either way a pinned
/// anchor that has fallen behind (a swallowed write) is ratcheted forward.
///
/// # Errors
/// As [`verdict_in`], plus `VaultError::BiometricFailed` for a platform unlock
/// the anchor does not pin.
///
/// [`VaultError::BiometricFailed`]: crate::VaultError::BiometricFailed
pub fn check_in(
    store: &dyn AnchorStore,
    vault_path: &Path,
    seen: &Seen,
    opener: Opener,
) -> Result<(), crate::VaultError> {
    match (verdict_in(store, vault_path, seen)?, opener) {
        (Verdict::Pinned { current: true }, _) | (Verdict::Unknown, Opener::Password) => Ok(()),
        (Verdict::Pinned { current: false }, _)
        | (Verdict::Legacy | Verdict::Absent, Opener::Password) => {
            store_in(store, vault_path, seen);
            Ok(())
        }
        (Verdict::Legacy | Verdict::Absent | Verdict::Unknown, Opener::Platform) => {
            Err(crate::VaultError::BiometricFailed)
        }
    }
}

/// Parse an anchor: "counter:ts" (before keys were pinned) or
/// "counter:ts:key" with the key as 64 lowercase hex digits.
#[must_use]
pub fn parse_anchor(stored: &str) -> Option<Stored> {
    let parts: Vec<&str> = stored.split(':').collect();
    let (counter, created_ts, key) = match parts.as_slice() {
        [c, t] => (c, t, None),
        [c, t, k] => (c, t, Some(parse_key(k)?)),
        _ => return None,
    };
    Some(Stored {
        counter: counter.parse().ok()?,
        created_ts: created_ts.parse().ok()?,
        key,
    })
}

/// The header key as stored: 32 bytes, two lowercase hex digits each.
const KEY_HEX_LEN: usize = 2 * 32;

fn parse_key(text: &str) -> Option<[u8; 32]> {
    if text.len() != KEY_HEX_LEN || text.bytes().any(|b| b.is_ascii_uppercase()) {
        return None;
    }
    hex::decode(text).ok()?.try_into().ok()
}

#[cfg(test)]
#[path = "rollback_tests.rs"]
mod tests;
