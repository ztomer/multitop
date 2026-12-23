use crate::config::{Origin, Server, DEFAULT_PORT};
use crate::state::Durability;
use std::path::Path;

/// Remove every `sudo_password` key from the config, returning how many went.
///
/// # Errors
/// Returns the write failure as a string if the rewritten file cannot be saved.
pub fn strip_plaintext_passwords(path: &Path, durability: &Durability) -> Result<usize, String> {
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut doc = content
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| error.to_string())?;

    let mut removed = 0;
    if let Some(servers) = doc
        .get_mut("servers")
        .and_then(toml_edit::Item::as_array_of_tables_mut)
    {
        for table in servers.iter_mut() {
            if table.remove("sudo_password").is_some() {
                removed += 1;
            }
        }
    }
    if removed > 0 {
        crate::state::write_atomic(path, &doc.to_string(), durability)?;
    }
    Ok(removed)
}

pub fn save_theme(path: &Path, theme_name: &str, durability: &Durability) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    // `toml_edit`, not `toml`, for the reason `save_banner_style` below spells
    // out -- and this function is where that reason came from without being
    // applied. Parsing to `toml::Table` and re-serialising rebuilds the file
    // from its values; comments and blank lines are not values, so a single
    // press of `t` reduced a hand-maintained config to a bare key list.
    //
    // The fix landed on the toggle immediately below this one and not on this
    // one, which is the shape this round has found more than any other: an
    // instance cured while its sibling, doing the identical job on the identical
    // file, kept the defect.
    let Ok(mut doc) = content.parse::<toml_edit::DocumentMut>() else {
        return;
    };
    doc["theme"] = toml_edit::value(theme_name);
    let _ = crate::state::write_atomic(path, &doc.to_string(), durability);
}

pub fn save_banner_style(path: &Path, style: crate::layout::BannerStyle, durability: &Durability) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(mut doc) = content.parse::<toml_edit::DocumentMut>() else {
        return;
    };
    doc["banner_style"] = toml_edit::value(style.as_str());
    let _ = crate::state::write_atomic(path, &doc.to_string(), durability);
}

/// Bring the file's `[[servers]]` from `shown`, the rows on screen before an
/// edit, to `servers`, the rows after it, and keep everything else it holds.
///
/// An entry that no `shown` row accounts for stays as it is, in its place: the
/// program left it out of the list (a second local host, one this build cannot
/// sample) or somebody added it since, and nobody deleted it. `[[panels]]` and
/// command-line rows may be in both lists; neither is written.
///
/// # Errors
/// Returns a string if `servers` has no `[[servers]]` row (a file without one
/// does not load), if the config directory cannot be created, or if the file
/// cannot be read as TOML or written.
pub fn save_servers(
    path: &Path,
    shown: &[Server],
    servers: &[Server],
    durability: &Durability,
) -> Result<(), String> {
    let written = |list: &[Server]| -> Vec<Server> {
        let ours = list.iter().filter(|s| s.origin == Origin::Servers);
        ours.cloned().collect()
    };
    let (shown, servers) = (written(shown), written(servers));
    if servers.is_empty() {
        return Err("the list has no [[servers]] row to save".to_string());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let content = match std::fs::read_to_string(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(error.to_string());
        }
        read => read.unwrap_or_default(),
    };
    let mut doc = if content.trim().is_empty() {
        toml_edit::DocumentMut::new()
    } else {
        content
            .parse::<toml_edit::DocumentMut>()
            .map_err(|error| error.to_string())?
    };

    // Reuse the existing table for a server that is still present, so the
    // comment above it survives. Rebuilding every entry from scratch -- which is
    // what serialising a parsed value does -- threw away the whole file's
    // comments and blank lines every time a server was added or edited.
    // `servers = [{ host = "..." }]` loads too, so it is read here as well.
    let existing: Vec<toml_edit::Table> = match doc.get("servers").cloned() {
        None => Vec::new(),
        Some(item) => item
            .into_array_of_tables()
            .map_err(|_| "'servers' is not a list of tables".to_string())?
            .into_iter()
            .collect(),
    };

    // The tables on screen that no row of `servers` has been given yet.
    let mut free = vec![false; existing.len()];
    for row in &shown {
        if let Some(i) = (0..existing.len()).find(|&i| !free[i] && is_row(&existing[i], row)) {
            free[i] = true;
        }
    }
    let mut unshown = (0..existing.len())
        .filter(|&i| !free[i])
        .collect::<Vec<_>>()
        .into_iter()
        .peekable();

    // Each existing table is handed out at most once: full-identity matching
    // alone would still hand one table to two genuinely identical entries.
    let mut given: Vec<Option<usize>> = Vec::with_capacity(servers.len());
    for row in &servers {
        let found = (0..existing.len()).find(|&i| free[i] && is_row(&existing[i], row));
        if let Some(i) = found {
            free[i] = false;
        }
        given.push(found);
    }

    let mut out = toml_edit::ArrayOfTables::new();
    for (server, found) in servers.iter().zip(given) {
        // A row whose identity the user has just edited matches nothing. Give it
        // the first table no other row has, in order, so the comment above it
        // survives the edit. A row that was *added* leaves none -- every table
        // on screen went to its own row -- so it correctly gets a fresh
        // table rather than inheriting a stranger's keys.
        let found = found.or_else(|| (0..existing.len()).find(|&i| free[i]));
        while let Some(i) = unshown.next_if(|&i| found.is_none_or(|at| i < at)) {
            out.push(existing[i].clone());
        }
        let mut table = found.map_or_else(toml_edit::Table::new, |i| {
            free[i] = false;
            existing[i].clone()
        });
        table["host"] = toml_edit::value(server.host.clone());
        table["port"] = toml_edit::value(i64::from(server.port));
        table["user"] = toml_edit::value(server.user.clone());
        match &server.name {
            Some(name) => table["name"] = toml_edit::value(name.clone()),
            None => {
                table.remove("name");
            }
        }
        match &server.upgrade_cmd {
            Some(command) => table["upgrade_cmd"] = toml_edit::value(command.clone()),
            None => {
                table.remove("upgrade_cmd");
            }
        }
        out.push(table);
    }
    for i in unshown {
        out.push(existing[i].clone());
    }
    doc["servers"] = toml_edit::Item::ArrayOfTables(out);
    crate::state::write_atomic(path, &doc.to_string(), durability)
}

/// Whether `table` is the entry `row` was read from: host, port and user, each
/// with the default the loader gives it.
///
/// The match was on `host` alone. Two entries on one machine with different
/// users or ports are different things, and this project is explicit about
/// that everywhere else: `replace_panels` carries credentials across an edit
/// keyed on the full identity precisely because handing the first entry's
/// password to the rest would send one account's sudo password to another's
/// session. The writer kept the host-only match, so on every save both
/// entries cloned the *first* matching table -- one silently acquired the
/// other's hand-written keys and the other's were destroyed.
fn is_row(table: &toml_edit::Table, row: &Server) -> bool {
    let text = |key| table.get(key).and_then(toml_edit::Item::as_str);
    let port = table
        .get("port")
        .map_or(Some(i64::from(DEFAULT_PORT)), toml_edit::Item::as_integer);
    text("host") == Some(row.host.as_str())
        && port == Some(i64::from(row.port))
        && text("user").unwrap_or_default() == row.user
}
