//! History spill to `~/.cache/multitop/history/<host>.zst` — `1h/1d` via `zstd`.
//!
//! `History` is currently RAM-only: a rebuilt panel starts with an empty
//! `G` view. Spilling the ring to disk lets `G` draw `1d` not `200` ticks
//! without new agent fields — the `Monitor` packets already feed `History`.
//!
//! The spill is OFF in the library until the binary's `main` calls
//! [`enable_spill`] (MON.TESTREALCACHE). Until 2026-12-01 the library decided
//! from the keychain mock alone, which only `.gatesrc` turns on for an
//! integration test, so a bare `cargo test` loaded the owner's history into
//! its panels and saved test hosts into the owner's cache. Now no process
//! but the binary can reach the directory, whatever its environment.
//!
//! `load` and `save` are one line each: `path_in(spill_dir(), host)` (no
//! path until enabled, while the keychain mock is on, or without `$HOME`),
//! then `read_from` / `write_to`. The directory, the codec and the file round
//! trip are tested through their own functions rather than through whichever
//! test process happened to run with the mock off (MON.COVMEASURED: that moved
//! 20 lines of this file between a bare coverage run and the gate's run).

use crate::history::History;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The spill directory, decided once by [`enable_spill`]. Unset in every
/// process the binary's `main` did not start, so a test cannot reach the
/// user's cache however it is run.
static SPILL: OnceLock<Option<PathBuf>> = OnceLock::new();

/// `~/.cache/multitop/history`, or `None` while the keychain mock is on.
///
/// Tests divert the credential store to an in-memory mock; history should
/// not leak between tests via the real filesystem either. A test that
/// rebuilds a panel must start from an empty history, otherwise the next
/// sample is the 6th, not the 4th, and the assertion on `tail(8)` fails
/// with 5 stale `30.0` samples from a previous run's `alpha.zst`.
fn dir_for(mocked: bool, home: Option<OsString>) -> Option<PathBuf> {
    if mocked {
        return None;
    }
    Some(PathBuf::from(home?).join(".cache/multitop/history"))
}

/// `user@host:port` as a filename: everything but `[A-Za-z0-9_-]` becomes `_`.
fn file_name(host: &str) -> String {
    let safe: String = host
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{safe}.zst")
}

/// Turn the spill on for this process: `~/.cache/multitop/history`, or none
/// while the keychain mock is on or without `$HOME`. The binary's `main`
/// calls it; the first call decides, so a later one cannot move the directory.
pub fn enable_spill() {
    SPILL.get_or_init(|| {
        dir_for(
            crate::password_store::is_mock_enabled(),
            crate::config::home_var(),
        )
    });
}

/// The spill directory for this process: none until [`enable_spill`].
fn spill_dir() -> Option<PathBuf> {
    SPILL.get().cloned().flatten()
}

/// `host`'s file in `dir`.
fn path_in(dir: Option<PathBuf>, host: &str) -> Option<PathBuf> {
    Some(dir?.join(file_name(host)))
}

/// Load history for `host` if it exists on disk.
#[must_use]
pub fn load(host: &str) -> Option<History> {
    read_from(path_in(spill_dir(), host))
}

/// Save `history` for `host` (best-effort, no error surface).
pub fn save(host: &str, history: &History) {
    write_to(path_in(spill_dir(), host), history);
}

/// The history stored at `path`, or `None` when there is no path, no file, or
/// no history in it.
fn read_from(path: Option<PathBuf>) -> Option<History> {
    decode(std::fs::read(path?).ok()?)
}

/// zstd or plain JSON for backwards compat.
fn decode(bytes: Vec<u8>) -> Option<History> {
    let decoded = if bytes.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        // zstd magic
        zstd::decode_all(&bytes[..]).ok()?
    } else {
        bytes
    };
    serde_json::from_slice(&decoded).ok()
}

fn encode(history: &History) -> Option<Vec<u8>> {
    let json = serde_json::to_vec(history).ok()?;
    // zstd level 3 is the default in `zstd` crate when no level given — small
    // and fast, good for a few KiB per host.
    zstd::encode_all(json.as_slice(), 3).ok()
}

/// Write `history` to `path` through a temp file and a rename, so a reader
/// never sees half a file (best-effort, no error surface).
fn write_to(path: Option<PathBuf>, history: &History) {
    let Some(path) = path else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Some(compressed) = encode(history) else {
        return;
    };
    let tmp = path.with_extension(format!("zst.{}.tmp", std::process::id()));
    if std::fs::write(&tmp, compressed).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
        let _ = std::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> History {
        let mut h = History::default();
        for v in [10.0, 20.0, 30.0] {
            h.cpu.push(v);
            h.mem.push(v + 1.0);
        }
        h
    }

    #[test]
    fn a_host_becomes_a_safe_file_name_under_the_home_cache() {
        assert_eq!(file_name("ops-1_a"), "ops-1_a.zst");
        assert_eq!(file_name("me@web.example:2222"), "me_web_example_2222.zst");
        assert_eq!(
            dir_for(false, Some("/home/me".into())),
            Some(PathBuf::from("/home/me/.cache/multitop/history"))
        );
        assert_eq!(dir_for(false, None), None, "no HOME, no spill");
        assert_eq!(
            path_in(Some("/h".into()), "me@web:22"),
            Some(PathBuf::from("/h/me_web_22.zst"))
        );
        assert_eq!(path_in(None, "me@web:22"), None);
        assert_eq!(
            dir_for(true, Some("/home/me".into())),
            None,
            "the mock keeps it off disk"
        );
    }

    #[test]
    fn the_codec_round_trips_and_still_reads_plain_json() {
        let h = sample();
        let packed = encode(&h).expect("a history encodes");
        assert!(
            packed.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]),
            "zstd on disk"
        );
        assert_eq!(decode(packed), Some(h.clone()));
        let legacy = serde_json::to_vec(&h).expect("json");
        assert_eq!(decode(legacy), Some(h));
    }

    #[test]
    fn unreadable_bytes_load_as_no_history() {
        assert_eq!(decode(b"not json".to_vec()), None);
        assert_eq!(
            decode(vec![0x28, 0xB5, 0x2F, 0xFD, 0, 0]),
            None,
            "a torn zstd frame"
        );
    }

    #[test]
    fn a_saved_history_reads_back_and_leaves_no_temp_file() {
        // The one test here whose subject is the file itself.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("nested/host.zst");
        assert_eq!(read_from(Some(path.clone())), None, "nothing there yet");
        assert_eq!(read_from(None), None, "no path, no history");
        write_to(None, &sample());
        write_to(Some(path.clone()), &sample());
        assert_eq!(read_from(Some(path.clone())), Some(sample()));
        let names: Vec<_> = std::fs::read_dir(path.parent().expect("parent"))
            .expect("dir")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("host.zst")]);
    }

    #[test]
    fn under_the_mock_load_and_save_touch_nothing() {
        // `cfg(test)` turns the mock on, so even enabled the spill has no
        // directory, and neither call reaches the real cache.
        assert!(crate::password_store::is_mock_enabled());
        enable_spill();
        assert_eq!(spill_dir(), None);
        assert_eq!(load("never-written-host"), None);
        save("never-written-host", &sample());
        assert_eq!(load("never-written-host"), None);
    }
}
