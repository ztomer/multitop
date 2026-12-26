//! `config.example.toml`: a copy of it monitors nobody until its reader names a
//! server, and what it shows works once uncommented.

use super::{parse, Origin, EXAMPLE_CONFIG};

/// The example with the comment marks taken off the lines `wanted` names;
/// its prose stays commented.
fn example_with(wanted: impl Fn(&str) -> bool) -> String {
    EXAMPLE_CONFIG
        .lines()
        .map(|l| l.strip_prefix("# ").filter(|s| wanted(s)).unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A setting or a table's head, as against a line of prose.
fn is_toml(line: &str) -> bool {
    line.starts_with("[[")
        || line
            .split_once(" = ")
            .is_some_and(|(key, _)| key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
}

#[test]
fn the_example_names_one_server_and_leaves_it_commented_out() {
    assert!(
        !EXAMPLE_CONFIG.lines().any(is_toml),
        "a copy of the example must monitor nobody"
    );
    let servers = EXAMPLE_CONFIG.matches("# [[servers]]").count();
    assert_eq!(servers, 1);
    let mut head = false;
    let text: Vec<&str> = EXAMPLE_CONFIG
        .lines()
        .map(|l| {
            head |= l == "# [[servers]]";
            head &= l.strip_prefix("# ").is_some_and(is_toml);
            if head {
                &l[2..]
            } else {
                l
            }
        })
        .collect();
    let cfg = parse(&text.join("\n")).unwrap();
    assert_eq!(cfg.servers.len(), 1);
    assert_eq!(cfg.servers[0].port, 22);
    assert_eq!(cfg.servers[0].host, "198.51.100.5");
}

#[test]
fn every_setting_of_the_example_takes_effect_once_uncommented() {
    let cfg = parse(&example_with(is_toml)).unwrap();
    assert_eq!(
        (cfg.alert_cpu, cfg.alert_mem, cfg.alert_disk),
        (Some(80), Some(85), Some(90)),
        "a setting under [[servers]] belongs to the server and does nothing"
    );
    assert_eq!(cfg.servers.len(), 2, "the server and the command panel");
    assert_eq!(cfg.servers[0].name.as_deref(), Some("gallery"));
    assert!(cfg.servers[0].upgrade_cmd.is_some() && cfg.servers[0].mcp.is_some());
    assert_eq!(cfg.servers[1].origin, Origin::Panels);
}
