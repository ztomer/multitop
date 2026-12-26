//! Configuration: load, save, validate, parse.

mod load;
mod save;
mod ssh;
mod types;

pub use load::{load, parse, validate_host, validate_user};
pub use save::{save_banner_style, save_servers, save_theme, strip_plaintext_passwords};
pub use ssh::{merge_ssh_hosts, parse_ssh_config, ssh_config_path};
pub use types::home_var;
pub use types::{
    default_config_path, AlertTarget, Config, ConfigError, CustomCommand, Origin, Server,
    DEFAULT_PORT, DEFAULT_UPGRADE_HISTORY_LINES, EXAMPLE_CONFIG, MAX_PANEL_INTERVAL,
    MIN_UPGRADE_HISTORY_LINES, PANEL_INTERVAL, SHORT_PANEL_INTERVAL,
};

#[cfg(test)]
mod example_tests;
