//! The name a panel has in `state.toml`.
//!
//! An account is not enough: a server and the user's own panels can be on one
//! account, and each has a view of its own (MON.PANELKEY).

use std::collections::BTreeMap;

use crate::panel::Panel;
use crate::password_store::account;

/// FNV-1a's 32-bit start value and prime.
const FNV_START: u32 = 0x811c_9dc5;
const FNV_PRIME: u32 = 0x0100_0193;

/// FNV-1a. The result is written to disk, so it must be the same in every
/// build: the standard library's hasher does not promise that.
fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(FNV_START, |hash, byte| {
        (hash ^ u32::from(*byte)).wrapping_mul(FNV_PRIME)
    })
}

/// One key for each panel, in order, no two the same.
///
/// A server's is its account, `user@host:port`. The user's own panel adds a
/// hash of its command, never the command, which can hold a private host or a
/// key. Rows that are still the same are counted from the second one: `#2`.
#[must_use]
pub fn panel_keys(panels: &[Panel]) -> Vec<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    panels
        .iter()
        .map(|panel| {
            let account = account(&panel.server);
            let key = match &panel.server.custom_command {
                Some(custom) => format!("{account}#{:08x}", fnv1a(custom.line.as_bytes())),
                None => account,
            };
            let count = seen.entry(key.clone()).or_default();
            *count += 1;
            if *count == 1 {
                key
            } else {
                format!("{key}#{count}")
            }
        })
        .collect()
}

/// The server row an account names, for the names older versions wrote: they
/// could not tell the user's own panel on that account from the server.
#[must_use]
pub fn server_on(panels: &[Panel], name: &str) -> Option<usize> {
    panels
        .iter()
        .position(|p| p.server.custom_command.is_none() && account(&p.server) == name)
}

#[cfg(test)]
mod tests {
    use super::{fnv1a, panel_keys};
    use crate::config::{CustomCommand, Origin, Server, PANEL_INTERVAL};
    use crate::panel::Panel;

    /// FNV's own published values: a changed hash loses every saved view.
    #[test]
    fn the_hash_is_fnv_1a() {
        assert_eq!(fnv1a(b""), 0x811c_9dc5);
        assert_eq!(fnv1a(b"a"), 0xe40c_292c);
        assert_eq!(fnv1a(b"foobar"), 0xbf9c_f968);
    }

    #[test]
    fn every_panel_has_a_key_of_its_own() {
        let row = |command: Option<&str>| {
            Panel::new(Server {
                host: "box.example".into(),
                user: "ann".into(),
                port: 22,
                custom_command: command.map(|line| CustomCommand {
                    line: line.into(),
                    every: PANEL_INTERVAL,
                }),
                ..Server::blank(Origin::Servers)
            })
        };
        let panels = [
            row(None),
            row(Some("foobar")),
            row(Some("a")),
            row(Some("foobar")),
            row(None),
            row(Some("foobar")),
        ];
        assert_eq!(
            panel_keys(&panels),
            [
                "ann@box.example:22",
                "ann@box.example:22#bf9cf968",
                "ann@box.example:22#e40c292c",
                "ann@box.example:22#bf9cf968#2",
                "ann@box.example:22#2",
                "ann@box.example:22#bf9cf968#3",
            ]
        );
    }
}
