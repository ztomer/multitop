// Configuration types and constants.

use std::path::PathBuf;
use std::time::Duration;

pub const EXAMPLE_CONFIG: &str = include_str!("../../../../config.example.toml");
pub const DEFAULT_PORT: u16 = 22;
pub const DEFAULT_UPGRADE_HISTORY_LINES: usize = 5000;
pub const MIN_UPGRADE_HISTORY_LINES: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// How often a custom panel's command starts when the config does not say.
pub const PANEL_INTERVAL: Duration = Duration::from_secs(2);
/// The interval under which a custom panel says what its own costs.
pub const SHORT_PANEL_INTERVAL: Duration = Duration::from_secs(2);
/// The longest `interval_s`: a day. A panel that starts less often is a typo.
pub const MAX_PANEL_INTERVAL: Duration = Duration::from_hours(24);

/// What a custom panel runs, and how often it starts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomCommand {
    pub line: String,
    /// `interval_s`, exactly as the config has it.
    pub every: Duration,
}

/// Where a row came from: a table of the configuration file, or the arguments.
///
/// No default: a row that does not say is one the writer has to guess about,
/// and it guessed `[[servers]]` for every custom panel the user had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// `[[servers]]`, or a row that goes there once it is saved.
    Servers,
    /// `[[panels]]`: the user's own, never written by multitop.
    Panels,
    /// `--local`, `--local-only` or `--remote`: this run's only, never written.
    CommandLine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    /// The machine's name, as the operator knows it: `gallery` for `host-a`.
    ///
    /// The address alone does not say which box this is, and a card that
    /// carries a ROLE's name ("storage") announces the wrong owner once the
    /// machine runs more than one root. The name is
    /// the machine's own; the stacks keep their role names.
    pub name: Option<String>,
    pub port: u16,
    pub user: String,
    pub upgrade_cmd: Option<String>,
    /// `[[panels]] command="nvidia-smi …"` — when present
    /// the panel runs this command on the host again and again via the `Exec`
    /// pty and is rendered as a `Fetch` card.
    pub custom_command: Option<CustomCommand>,
    /// `mcp = "cd <repo> && bin/mcp_host --root ."`: the command, run over
    /// this host's ssh session, that starts its `mcp_host` for the Ops
    /// view. `ssh` passes it as one argument, so the
    /// remote side runs `$SHELL -c <command>`: the user's shell, but neither
    /// interactive nor a login shell, so `~/.profile` and `~/.zprofile` are
    /// never read and the PATH entries they add are absent. Measured on host-a
    /// (2026-09-30): `zsh -l` carries `~/.local/bin`, the form above does
    /// not. Absent: the host has none, and the view says so.
    pub mcp: Option<String>,
    /// Where this row was read from. A custom command does not tell: a
    /// `[[servers]]` entry may have one, and a `[[panels]]` entry may not.
    pub origin: Origin,
}

impl Server {
    /// A row of `origin` with nothing filled in, for struct update.
    #[must_use]
    pub const fn blank(origin: Origin) -> Self {
        Self {
            host: String::new(),
            name: None,
            port: 0,
            user: String::new(),
            upgrade_cmd: None,
            custom_command: None,
            mcp: None,
            origin,
        }
    }

    /// Where a new `[[servers]]` row goes in a list: before the first
    /// `[[panels]]` one, which is where the next start puts it.
    #[must_use]
    pub fn end_of_servers(list: &[Self]) -> usize {
        list.iter()
            .position(|s| s.origin == Origin::Panels)
            .unwrap_or(list.len())
    }

    /// Whether a saved password is looked up for this row. Passwords are saved
    /// by account, so a custom panel on a server's account would be given the
    /// server's, and its command would be handed it.
    #[must_use]
    pub const fn takes_saved_password(&self) -> bool {
        !matches!(self.origin, Origin::Panels) || self.custom_command.is_none()
    }

    /// SSH destination, `user@host` when a user is configured.
    #[must_use]
    pub fn target(&self) -> std::borrow::Cow<'_, str> {
        if self.user.is_empty() {
            std::borrow::Cow::Borrowed(&self.host)
        } else {
            std::borrow::Cow::Owned(format!("{}@{}", self.user, self.host))
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlertTarget {
    pub webhook: Option<String>,
    pub desktop: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub servers: Vec<Server>,
    pub theme: Option<String>,
    pub upgrade_history_lines: usize,
    pub history_lines_raised_from: Option<usize>,
    pub banner_style: crate::layout::BannerStyle,
    pub plaintext_passwords: Vec<(Server, String)>,
    pub alert_cpu: Option<u8>,
    pub alert_mem: Option<u8>,
    pub alert_disk: Option<u8>,
    pub alerts: Vec<AlertTarget>,
}

pub fn default_config_path() -> PathBuf {
    home_var()
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
        .join(".config/multitop/config.toml")
}

/// The user's home directory from the environment: `HOME`, and on Windows, which does not set
/// it, `USERPROFILE` (MON.WINDOWS, best effort, untested). Every `~` this program resolves
/// reads it here, so the two platforms cannot disagree about where `~` is.
#[must_use]
pub fn home_var() -> Option<std::ffi::OsString> {
    #[cfg(windows)]
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    #[cfg(unix)]
    let home = std::env::var_os("HOME");
    home
}
