use crate::config::{
    Config, ConfigError, CustomCommand, Origin, Server, DEFAULT_PORT,
    DEFAULT_UPGRADE_HISTORY_LINES, MAX_PANEL_INTERVAL, MIN_UPGRADE_HISTORY_LINES, PANEL_INTERVAL,
};
use std::path::Path;
use std::time::Duration;

const MAX_ALERT_PCT: u8 = 100;

/// Read and parse the configuration at `path`.
///
/// # Errors
/// Returns `ConfigError` if the file cannot be read or does not parse.
pub fn load(path: &Path) -> Result<Config, ConfigError> {
    let text = std::fs::read_to_string(path)
        .map_err(|_| ConfigError(format!("Configuration file missing: {}", path.display())))?;
    parse(&text)
}

/// Parse configuration text.
///
/// # Errors
/// Returns `ConfigError` naming the offending key, or the index of the server
/// entry that is wrong — "invalid config" with three hosts in the file is not
/// something an operator can act on.
pub fn parse(text: &str) -> Result<Config, ConfigError> {
    let value: toml::Value = match toml::from_str(text) {
        Ok(v) => v,
        Err(e) => return Err(ConfigError(format!("Could not parse configuration: {e}"))),
    };

    let theme = value
        .get("theme")
        .and_then(|v| v.as_str())
        .map(String::from);

    let servers = match value.get("servers") {
        None => {
            return Err(ConfigError(
                "No 'servers' entries found in configuration".to_string(),
            ))
        }
        Some(toml::Value::Array(a)) => a,
        Some(_) => {
            return Err(ConfigError(
                "'servers' must be a list of tables, got a non-list value".to_string(),
            ))
        }
    };
    if servers.is_empty() {
        return Err(ConfigError(
            "No 'servers' entries found in configuration".to_string(),
        ));
    }

    let (mut out, plaintext) = parse_servers(servers)?;

    // `[[panels]] command="nvidia-smi …"` — treated as
    // additional servers whose panel runs the command every `interval_s` via Exec
    // and is rendered as a Fetch card (`crates/multitop/src/render_payload.rs:20`).
    if let Some(toml::Value::Array(panels)) = value.get("panels") {
        for (idx, entry) in panels.iter().enumerate() {
            let Some(table) = entry.as_table() else {
                return Err(ConfigError(format!(
                    "Panel entry at index {idx} is not a table"
                )));
            };
            let host = match table.get("host").and_then(|v| v.as_str()) {
                Some(h) if !h.is_empty() => h.to_string(),
                _ => continue,
            };
            let (host, user, port) = endpoint(table, host, "Panel", idx)?;
            let command = custom_command(table, "Panel", idx)?;
            let server = Server {
                host,
                port,
                user,
                custom_command: command,
                ..Server::blank(Origin::Panels)
            };
            out.push(server);
        }
    }

    let requested = value
        .get("upgrade_history_lines")
        .or_else(|| value.get("history_lines"))
        .and_then(toml::Value::as_integer)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(DEFAULT_UPGRADE_HISTORY_LINES);
    let upgrade_history_lines = requested.max(MIN_UPGRADE_HISTORY_LINES);
    let history_lines_raised_from = (upgrade_history_lines != requested).then_some(requested);

    let banner_style = value
        .get("banner_style")
        .and_then(toml::Value::as_str)
        .map_or_else(crate::layout::BannerStyle::default, |s| {
            crate::layout::BannerStyle::parse(s)
        });

    let alert_cpu = alert_pct(&value, "alert_cpu");
    let alert_mem = alert_pct(&value, "alert_mem");
    let alert_disk = alert_pct(&value, "alert_disk");

    let alert_targets = alert_targets(&value);

    Ok(Config {
        servers: out,
        theme,
        upgrade_history_lines,
        history_lines_raised_from,
        banner_style,
        plaintext_passwords: plaintext,
        alert_cpu,
        alert_mem,
        alert_disk,
        alerts: alert_targets,
    })
}

/// # Errors
/// Returns `ConfigError` if the host contains whitespace, which would split
/// one `ssh` argument into two.
pub fn validate_host(host: &str) -> Result<(), ConfigError> {
    if host.chars().any(char::is_whitespace) {
        Err(ConfigError(
            "Host name must not contain whitespace.".to_string(),
        ))
    } else {
        Ok(())
    }
}

/// # Errors
/// Returns `ConfigError` if the user contains whitespace, for the same reason
/// as [`validate_host`].
pub fn validate_user(user: &str) -> Result<(), ConfigError> {
    if user.chars().any(char::is_whitespace) {
        Err(ConfigError(
            "User name must not contain whitespace.".to_string(),
        ))
    } else {
        Ok(())
    }
}

/// A plaintext `sudo_password` found beside its server in the file, kept
/// aside so it can be moved into the vault.
type PlaintextSecret = (Server, String);

/// What `[[servers]]` yields: the servers, and the plaintext passwords any
/// of them carried.
type ParsedServers = (Vec<Server>, Vec<PlaintextSecret>);

/// The `[[servers]]` entries.
fn parse_servers(servers: &[toml::Value]) -> Result<ParsedServers, ConfigError> {
    let mut out = Vec::with_capacity(servers.len());
    let mut plaintext = Vec::new();
    for (idx, entry) in servers.iter().enumerate() {
        let Some(table) = entry.as_table() else {
            return Err(ConfigError(format!(
                "Server entry at index {idx} is not a table"
            )));
        };
        let host = match table.get("host").and_then(|v| v.as_str()) {
            Some(h) if !h.is_empty() => h.to_string(),
            _ => {
                return Err(ConfigError(format!(
                    "Server entry at index {idx} missing 'host' field"
                )))
            }
        };
        let (host, user, port) = endpoint(table, host, "Server", idx)?;

        let upgrade_cmd = table
            .get("upgrade_cmd")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .filter(|s| !s.trim().is_empty());

        let custom_command = custom_command(table, "Server", idx)?;

        let mcp = table
            .get("mcp")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .filter(|s| !s.trim().is_empty());

        let name = table
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .filter(|s| !s.trim().is_empty());

        let server = Server {
            host,
            name,
            port,
            user,
            upgrade_cmd,
            custom_command,
            mcp,
            origin: Origin::Servers,
        };

        if let Some(secret) = table
            .get("sudo_password")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            plaintext.push((server.clone(), secret.to_string()));
        }

        out.push(server);
    }
    Ok((out, plaintext))
}

/// The command a table's panel runs and how often (`interval_s`), or `None`
/// when it names no command. A short interval is kept as written, and the
/// panel says what it costs.
fn custom_command(
    table: &toml::Table,
    what: &str,
    idx: usize,
) -> Result<Option<CustomCommand>, ConfigError> {
    let every = match table.get("interval_s") {
        None => PANEL_INTERVAL,
        Some(v) => v
            .as_float()
            .or_else(|| v.as_integer()?.to_string().parse().ok())
            .and_then(|secs| Duration::try_from_secs_f64(secs).ok())
            .filter(|every| !every.is_zero() && *every <= MAX_PANEL_INTERVAL)
            .ok_or_else(|| {
                ConfigError(format!(
                    "{what} entry at index {idx} has an invalid 'interval_s': \
                     a number of seconds over 0 and up to {}",
                    MAX_PANEL_INTERVAL.as_secs()
                ))
            })?,
    };
    let line = table
        .get("command")
        .or_else(|| table.get("custom_command"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty());
    Ok(line.map(|line| CustomCommand {
        line: line.to_string(),
        every,
    }))
}

/// The validated `host`, `user` and `port` of a `[[servers]]` or `[[panels]]`
/// table; `what` names the table kind in errors, with its index.
fn endpoint(
    table: &toml::Table,
    host: String,
    what: &str,
    idx: usize,
) -> Result<(String, String, u16), ConfigError> {
    validate_host(&host)?;
    let user = table
        .get("user")
        .and_then(|v| v.as_str())
        .map_or_else(String::new, String::from);
    validate_user(&user)?;
    let port = match table.get("port") {
        None => DEFAULT_PORT,
        Some(v) => match v.as_integer().and_then(|p| u16::try_from(p).ok()) {
            Some(p) if p > 0 => p,
            _ => {
                return Err(ConfigError(format!(
                    "{what} entry at index {idx} has an invalid 'port'"
                )))
            }
        },
    };
    Ok((host, user, port))
}

/// An alert threshold in percent; absent when missing, negative or over
/// `MAX_ALERT_PCT`.
fn alert_pct(value: &toml::Value, key: &str) -> Option<u8> {
    value
        .get(key)
        .and_then(toml::Value::as_integer)
        .and_then(|v| u8::try_from(v).ok())
        .filter(|&v| v <= MAX_ALERT_PCT)
}

/// One alert target from its table: a webhook, a desktop flag, or nothing
/// when it names neither.
fn alert_target(tbl: &toml::Table) -> Option<crate::config::AlertTarget> {
    let webhook = tbl
        .get("webhook")
        .and_then(toml::Value::as_str)
        .map(String::from);
    let desktop = tbl
        .get("desktop")
        .and_then(toml::Value::as_bool)
        .unwrap_or(false);
    (webhook.is_some() || desktop).then_some(crate::config::AlertTarget { webhook, desktop })
}

/// `[[alerts]]` (an array of targets) or `[alerts]` (one target).
fn alert_targets(value: &toml::Value) -> Vec<crate::config::AlertTarget> {
    match value.get("alerts") {
        Some(toml::Value::Array(arr)) => arr
            .iter()
            .filter_map(|entry| entry.as_table().and_then(alert_target))
            .collect(),
        Some(toml::Value::Table(tbl)) => alert_target(tbl).into_iter().collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_alerts_array_of_tables() {
        let toml_str = r#"
[[servers]]
host = "prod-01"

[[alerts]]
webhook = "https://hooks.example.com/my-topic"
desktop = true

[[alerts]]
webhook = "https://hooks.slack.com/services/xyz"
"#;
        let res = parse(toml_str);
        assert!(res.is_ok());
        let Ok(cfg) = res else { return };
        assert_eq!(cfg.servers.len(), 1);
        assert_eq!(cfg.alerts.len(), 2);
        assert_eq!(
            cfg.alerts[0].webhook.as_deref(),
            Some("https://hooks.example.com/my-topic")
        );
        assert!(cfg.alerts[0].desktop);
        assert_eq!(
            cfg.alerts[1].webhook.as_deref(),
            Some("https://hooks.slack.com/services/xyz")
        );
        assert!(!cfg.alerts[1].desktop);
    }

    #[test]
    fn parse_alerts_single_table() {
        let toml_str = r#"
[[servers]]
host = "prod-02"

[alerts]
desktop = true
"#;
        let res = parse(toml_str);
        assert!(res.is_ok());
        let Ok(cfg) = res else { return };
        assert_eq!(cfg.alerts.len(), 1);
        assert!(cfg.alerts[0].webhook.is_none());
        assert!(cfg.alerts[0].desktop);
    }

    #[test]
    fn alert_thresholds_outside_0_to_100_are_dropped() {
        let cfg = parse(
            r#"
alert_cpu = 70
alert_mem = 101
alert_disk = -1

[[servers]]
host = "prod-01"
"#,
        )
        .unwrap();
        assert_eq!(
            (cfg.alert_cpu, cfg.alert_mem, cfg.alert_disk),
            (Some(70), None, None)
        );
    }

    #[test]
    fn panels_are_servers_that_run_a_command() {
        let cfg = parse(
            r#"
[[servers]]
host = "prod-01"

[[panels]]
host = "gpu-01"
user = "ops"
port = 2222
command = "nvidia-smi"

[[panels]]
host = ""
command = "skipped: no host"

[[panels]]
host = "gpu-02"
command = "   "
"#,
        )
        .unwrap();
        let hosts: Vec<_> = cfg.servers.iter().map(|s| s.host.as_str()).collect();
        assert_eq!(hosts, ["prod-01", "gpu-01", "gpu-02"]);
        let gpu = &cfg.servers[1];
        assert_eq!((gpu.user.as_str(), gpu.port), ("ops", 2222));
        let gpu = gpu.custom_command.as_ref().unwrap();
        assert_eq!(gpu.line, "nvidia-smi");
        assert_eq!(gpu.every, PANEL_INTERVAL, "the default");
        assert_eq!(
            cfg.servers[2].custom_command, None,
            "a blank command is none"
        );
    }

    /// The interval is the user's, short ones too: nothing rounds it up. One
    /// that is no interval is refused with its name.
    #[test]
    fn a_panels_interval_is_kept_as_written() {
        let every = |interval: &str| {
            parse(&format!(
                "[[servers]]\nhost = \"a\"\n[[panels]]\nhost = \"b\"\ncommand = \"c\"\ninterval_s = {interval}\n"
            ))
            .map(|cfg| cfg.servers[1].custom_command.as_ref().unwrap().every)
        };
        assert_eq!(every("0.25").unwrap(), Duration::from_millis(250));
        assert_eq!(every("1").unwrap(), Duration::from_secs(1));
        assert_eq!(every("300").unwrap(), Duration::from_secs(300));
        for bad in ["0", "-1", "nan", "inf", "1e-12", "86401", "\"2\""] {
            let why = every(bad).unwrap_err().0;
            assert!(why.contains("interval_s"), "{bad}: {why}");
        }
    }

    #[test]
    fn a_malformed_panel_is_refused() {
        let base = "[[servers]]\nhost = \"prod-01\"\n";
        let not_table = parse(&format!("panels = [1]\n{base}")).unwrap_err();
        assert!(
            not_table
                .0
                .contains("Panel entry at index 0 is not a table"),
            "{not_table:?}"
        );
        let bad_port = parse(&format!("{base}[[panels]]\nhost = \"gpu\"\nport = 0\n")).unwrap_err();
        assert!(
            bad_port
                .0
                .contains("Panel entry at index 0 has an invalid 'port'"),
            "{bad_port:?}"
        );
    }
}
