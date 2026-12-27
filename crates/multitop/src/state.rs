//! Persistent runtime state stored in `state.toml` next to the configuration file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Whether a write waits for the disk before it returns (MON.TESTFSYNC).
///
/// The config and state files are written on a keystroke, and a real one has
/// to survive a power cut: `Sync` flushes the file before the rename and the
/// directory after it. A test-owned root under a temporary directory has no
/// crash to survive, and those two fsyncs were most of the key handling's
/// time in the config-panel sweep (7.98 s, `i` alone 4.6 s, MON.TAUDSWEEP).
/// So the choice is a value the caller holds -- `App::durability`, set by the
/// harness that owns the root -- never an environment check in the write path.
#[derive(Debug, Clone, Default)]
pub enum Durability {
    /// fsync the file and its directory: every path the binary writes.
    #[default]
    Sync,
    /// Skip both fsyncs and count each one skipped, so the holder can see the
    /// writes went through the seam.
    Skip(Arc<AtomicUsize>),
}

thread_local! {
    /// The fsyncs `Durability::Sync` made on this thread, for the test that
    /// pins the production value to its two syncs.
    pub(crate) static SYNCED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Durability {
    /// fsync `file` (or count the skip).
    fn sync(&self, file: &std::fs::File) -> std::io::Result<()> {
        match self {
            Self::Sync => {
                SYNCED.with(|n| n.set(n.get() + 1));
                file.sync_all()
            }
            Self::Skip(skipped) => {
                skipped.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
        }
    }

    /// fsync the directory `dir`, best effort (or count the skip).
    fn sync_dir(&self, dir: &Path) {
        match self {
            Self::Sync => {
                if let Ok(handle) = std::fs::File::open(dir) {
                    let _ = self.sync(&handle);
                }
            }
            Self::Skip(skipped) => {
                skipped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// What happened the last time an upgrade ran on one host.
///
/// `finished_at` being `None` while `started_at` is set means the run never
/// reported back — the app was killed, or the connection dropped mid-upgrade.
/// That is worth telling the user about before they run it again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HostUpdate {
    pub started_at: Option<u64>,
    pub finished_at: Option<u64>,
    pub success: bool,
}

/// How a host's last upgrade ended, for display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Never,
    Ok,
    Failed,
    Interrupted,
}

impl HostUpdate {
    #[must_use]
    pub const fn outcome(&self) -> Outcome {
        match (self.started_at, self.finished_at) {
            (None, None) => Outcome::Never,
            (Some(_), None) => Outcome::Interrupted,
            _ if self.success => Outcome::Ok,
            _ => Outcome::Failed,
        }
    }

    /// Wall-clock duration of the last completed run.
    #[must_use]
    pub const fn duration_secs(&self) -> Option<u64> {
        match (self.started_at, self.finished_at) {
            (Some(s), Some(f)) if f >= s => Some(f - s),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppState {
    pub last_update: Option<u64>,
    pub upgrade_started_at: Option<u64>,
    /// Per-host history, keyed by `user@host:port` (see
    /// `password_store::account`). Keyed by stable identity rather than panel
    /// index so records survive reordering or adding servers.
    pub hosts: BTreeMap<String, HostUpdate>,
    /// Last selected panel, by its key (see `panel_keys`).
    pub selected_panel: Option<String>,
    /// Each panel's view (`monitor`/`docker`/`fetch`/`graphs`/`upgrade`), by its key.
    pub panels: BTreeMap<String, String>,
    /// The account of the last selected panel: the name before `selected_panel`,
    /// written for one release more. Read when that one is absent.
    pub selected_host: Option<String>,
    /// Last filter query.
    pub filter_query: Option<String>,
    /// Last sort mode (`cpu` or `mem`).
    pub sort: Option<String>,
    /// Each server's view, by `user@host:port`: the name before `panels`, written
    /// for one release more. Read when that one is absent.
    pub views: BTreeMap<String, String>,
    /// Saved filter queries, up to 3, via Ctrl-S.
    pub saved_filters: Vec<String>,
}

#[must_use]
pub fn state_file_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("state.toml")
}

fn get_opt_u64(val: &toml::Value, key: &str) -> Option<u64> {
    val.as_table()
        .and_then(|t| t.get(key))
        .and_then(toml::Value::as_integer)
        .and_then(|n| u64::try_from(n).ok())
}

fn get_opt_string(val: &toml::Value, key: &str) -> Option<String> {
    val.as_table()
        .and_then(|t| t.get(key))
        .and_then(toml::Value::as_str)
        .map(ToString::to_string)
}

/// The table `key`, of names to texts; an entry that is no text is left out.
fn get_strings(val: &toml::Value, key: &str) -> BTreeMap<String, String> {
    val.as_table()
        .and_then(|t| t.get(key))
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect()
}

/// The state that was loaded, and anything the user has to be told about it.
///
/// A bare `AppState` could not distinguish "there is no history yet" from
/// "the history could not be read", and those are opposite facts. See
/// [`load_state`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StateLoad {
    pub state: AppState,
    /// Set when the file existed and could not be used. `None` on a clean load
    /// and on a first run.
    pub notice: Option<String>,
}

/// Read `state.toml`, and say so when it could not be read.
///
/// Returning `AppState::default()` for a corrupt or unreadable file made it
/// indistinguishable from a first run -- and the *next* `persist_state` then
/// wrote a fresh file straight over it, so the history was not merely ignored,
/// it was destroyed. [`write_atomic`] exists precisely so an interrupted write
/// cannot lose `upgrade_started_at`; the loader threw it away anyway on any
/// parse error. The writer was careful and the reader was not, which is where
/// this whole round keeps finding things.
///
/// An unreadable file is now moved aside rather than overwritten, so the next
/// write cannot destroy it and a human can still look at it.
///
/// Every notice leads with what happened and puts a path last: a panel draws
/// it on one row, and a path in front pushed the words off the end of that row
/// wherever the config lives deep enough (MON.PREPUSHRED).
#[must_use]
pub fn load_state(config_path: &Path) -> StateLoad {
    let path = state_file_path(config_path);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        // No file is the ordinary first run, and says nothing. Any other read
        // failure -- a permission change, an I/O error -- is not "no history
        // ever", and was reported as exactly that.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return StateLoad::default(),
        Err(e) => {
            return StateLoad {
                state: AppState::default(),
                notice: Some(format!(
                    "The state file could not be read ({e}); upgrade history is unavailable \
                     this session: {}",
                    path.display()
                )),
            }
        }
    };
    let val = match toml::from_str::<toml::Value>(&text) {
        Ok(val) => val,
        Err(e) => {
            let kept = path.with_extension("toml.unreadable");
            let moved = std::fs::rename(&path, &kept).is_ok();
            return StateLoad {
                state: AppState::default(),
                notice: Some(if moved {
                    format!(
                        "The state file could not be parsed ({e}); a fresh one was started and \
                         the old one kept as {}",
                        kept.display()
                    )
                } else {
                    format!(
                        "The state file could not be parsed ({e}) and could not be moved aside; \
                         upgrade history is unavailable and will be overwritten: {}",
                        path.display()
                    )
                }),
            };
        }
    };
    let last_update = get_opt_u64(&val, "last_update");
    let upgrade_started_at = get_opt_u64(&val, "upgrade_started_at");

    // A state.toml written before per-host records existed simply has no
    // [hosts] table; it must still load rather than resetting the file.
    let mut hosts = BTreeMap::new();
    if let Some(table) = val
        .as_table()
        .and_then(|t| t.get("hosts"))
        .and_then(toml::Value::as_table)
    {
        for (key, entry) in table {
            hosts.insert(
                key.clone(),
                HostUpdate {
                    started_at: get_opt_u64(entry, "started_at"),
                    finished_at: get_opt_u64(entry, "finished_at"),
                    success: entry
                        .as_table()
                        .and_then(|t| t.get("success"))
                        .and_then(toml::Value::as_bool)
                        .unwrap_or(false),
                },
            );
        }
    }

    let selected_host = get_opt_string(&val, "selected_host");
    let filter_query = get_opt_string(&val, "filter_query");
    let sort = get_opt_string(&val, "sort");
    let selected_panel = get_opt_string(&val, "selected_panel");
    let panels = get_strings(&val, "panels");
    let views = get_strings(&val, "views");

    let saved_filters = val
        .as_table()
        .and_then(|t| t.get("saved_filters"))
        .and_then(toml::Value::as_array)
        .map_or_default(|arr| {
            arr.iter()
                .filter_map(toml::Value::as_str)
                .map(ToString::to_string)
                .take(3)
                .collect::<Vec<_>>()
        });

    StateLoad {
        state: AppState {
            last_update,
            upgrade_started_at,
            hosts,
            selected_panel,
            panels,
            selected_host,
            filter_query,
            sort,
            views,
            saved_filters,
        },
        notice: None,
    }
}

fn insert_opt_u64(table: &mut toml::Table, key: &str, val: Option<u64>) {
    if let Some(v) = val {
        table.insert(
            key.to_string(),
            // TOML integers are i64; a value past that saturates rather than
            // aborting the state write.
            toml::Value::Integer(i64::try_from(v).unwrap_or(i64::MAX)),
        );
    }
}

fn insert_strings(table: &mut toml::Table, key: &str, entries: &BTreeMap<String, String>) {
    if !entries.is_empty() {
        let entries = entries
            .iter()
            .map(|(k, v)| (k.clone(), toml::Value::String(v.clone())))
            .collect();
        table.insert(key.to_string(), toml::Value::Table(entries));
    }
}

/// Save the application state to a TOML file.
///
/// # Errors
///
/// Returns an error if the file cannot be written.
pub fn save_state(
    config_path: &Path,
    state: &AppState,
    durability: &Durability,
) -> Result<(), String> {
    let path = state_file_path(config_path);
    let mut table = toml::Table::new();
    insert_opt_u64(&mut table, "last_update", state.last_update);
    insert_opt_u64(&mut table, "upgrade_started_at", state.upgrade_started_at);

    if !state.hosts.is_empty() {
        let mut hosts = toml::Table::new();
        for (key, rec) in &state.hosts {
            let mut entry = toml::Table::new();
            insert_opt_u64(&mut entry, "started_at", rec.started_at);
            insert_opt_u64(&mut entry, "finished_at", rec.finished_at);
            entry.insert("success".to_string(), toml::Value::Boolean(rec.success));
            hosts.insert(key.clone(), toml::Value::Table(entry));
        }
        table.insert("hosts".to_string(), toml::Value::Table(hosts));
    }
    if let Some(s) = &state.selected_panel {
        table.insert("selected_panel".to_string(), toml::Value::String(s.clone()));
    }
    if let Some(s) = &state.selected_host {
        table.insert("selected_host".to_string(), toml::Value::String(s.clone()));
    }
    if let Some(s) = &state.filter_query {
        if !s.trim().is_empty() {
            table.insert("filter_query".to_string(), toml::Value::String(s.clone()));
        }
    }
    if let Some(s) = &state.sort {
        table.insert("sort".to_string(), toml::Value::String(s.clone()));
    }
    insert_strings(&mut table, "panels", &state.panels);
    insert_strings(&mut table, "views", &state.views);
    if !state.saved_filters.is_empty() {
        let arr = state
            .saved_filters
            .iter()
            .take(3)
            .map(|s| toml::Value::String(s.clone()))
            .collect::<Vec<_>>();
        table.insert("saved_filters".to_string(), toml::Value::Array(arr));
    }

    let content = toml::to_string(&table).map_err(|e| e.to_string())?;
    write_atomic(&path, &content, durability)
}

/// Write via a temporary file and a rename, so the destination is only ever the
/// old contents or the new ones.
///
/// Shared with `config`, which had the same hazard and none of the protection:
/// `config.toml` is written on a *keystroke* -- the theme and banner toggles --
/// and it is the file the user maintains by hand. A truncating write that is
/// interrupted there costs them the whole server list, which is strictly worse
/// than losing the state file this was originally built for.
///
/// `fs::write` truncates before it writes, so an interruption does not merely
/// fail to record the new value -- it destroys the previous one. That matters
/// here more than most places: `upgrade_started_at` exists so an upgrade cut
/// short by a power loss can be reported afterwards, and it is written at the
/// moment the upgrade starts. Losing power during that write left an empty file,
/// which loads as "no state at all", so the record that power-loss detection
/// depends on was itself the thing power loss erased.
///
/// The temporary name carries the pid so two instances cannot write the same
/// scratch file, and it is removed on every failure path -- a leftover would
/// otherwise accumulate beside the config forever.
pub(crate) fn write_atomic(
    path: &Path,
    content: &str,
    durability: &Durability,
) -> Result<(), String> {
    use std::io::Write as _;

    let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(content.as_bytes())?;
        // Flush the contents before the rename publishes them; a rename of a
        // file whose data has not reached the disk can still surface as empty
        // after a crash.
        durability.sync(&file)?;
        drop(file);
        std::fs::rename(&tmp, path)?;
        // Persist the rename itself, for the same reason.
        if let Some(parent) = path.parent() {
            durability.sync_dir(parent);
        }
        Ok(())
    })();

    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "state_unreadable_state_tests.rs"]
mod unreadable_state_tests;
