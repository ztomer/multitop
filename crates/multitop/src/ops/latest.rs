//! What moved since a host's answer file was written, kept beside it in a
//! small file (MON.OPSWRITEONCHANGE).
//!
//! The answer file used to be written whole at every pass, 169 KB for four
//! hosts, though a pass mostly moves ages, loads and the time it was taken.
//! So the answer file is written only when the answer changed, and what moved
//! goes to `latest/<the same name>` with the time, as a JSON Patch (RFC 6902).
//! A read puts the two together: a figure is never drawn under a time that
//! is not its own.
//!
//! **THE TWO FILES ARE HELD TOGETHER BY A DIGEST.** Two processes write here
//! without a lock (the agent and an open window). The small file names the
//! exact bytes it was measured against, so over any other answer file it
//! counts for nothing, and the answer file alone is still a true answer with
//! its own time.

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The directory, inside the cache directory, that holds these files.
///
/// A directory for the reason the tool lists have one: the routines client
/// takes a file of the cache directory named for a host for its answer.
pub const DIR: &str = "latest";

/// What of an answer is no longer what the answer file says.
#[derive(Debug, Serialize, Deserialize)]
pub struct Latest {
    /// The digest of the answer file this was measured against.
    base: String,
    /// When this answer was gathered, epoch seconds.
    pub at: i64,
    /// The steps from the answer file to this answer.
    moved: json_patch::Patch,
}

impl Latest {
    /// What to keep of `new` beside `base`, the text of the answer file.
    ///
    /// `None` when the answer file itself has to be written: there is none
    /// that can be read, the pools changed (the routines client reads them
    /// from that file), or the small file would hold most of the answer.
    #[must_use]
    pub fn beside(base: &str, at: i64, new: &Value) -> Option<Self> {
        let old: Value = serde_json::from_str(base).ok()?;
        if pools(&old) != pools(new) {
            return None;
        }
        let latest = Self {
            base: digest(base),
            at,
            moved: json_patch::diff(&old, new),
        };
        let small = serde_json::to_string(&latest).ok()?.len() * 2 < new.to_string().len();
        small.then_some(latest)
    }

    /// The answer: the answer file's text with these steps taken, or `None`
    /// when they were measured against another file.
    #[must_use]
    pub fn over(&self, base: &str) -> Option<Value> {
        if self.base != digest(base) {
            return None;
        }
        let mut whole: Value = serde_json::from_str(base).ok()?;
        json_patch::patch(&mut whole, &self.moved).ok()?;
        Some(whole)
    }
}

/// The pools' answer without the age of the reading, which moves by itself.
fn pools(answer: &Value) -> Option<Value> {
    let mut zfs = answer.get("zfs")?.clone();
    if let Some(age) = zfs.pointer_mut("/Value/reading/age_s") {
        *age = Value::Null;
    }
    Some(zfs)
}

/// The digest of an answer file's text.
fn digest(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(Sha256::digest(text.as_bytes()))
}
