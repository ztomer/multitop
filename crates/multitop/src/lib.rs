// The one crate with no FFI: unsafe stays denied here (see the workspace
// Cargo.toml note and tools/check_unsafe_scope.py).
#![deny(unsafe_code)]

// Which targets build at all: macOS Apple silicon, Linux 64-bit, Windows x86_64 (best effort,
// MON.WINDOWS); every other one is a compile error raised in `platform`. The agent's own
// cross-built targets are a different axis and are unaffected.

pub mod ansi;
pub mod app;
pub mod background;
pub mod clipboard;
pub mod clock;
pub mod config;
pub mod config_ui;
pub mod consts;
pub mod diag;
pub mod fetch_render;
pub mod filter;
pub mod fmt;
pub mod graphs;
pub mod headless;
pub mod health;
pub mod history;
pub mod layout;
pub mod mcp;
pub mod modals;
pub mod mode;
pub mod notices;
pub mod notify;
pub mod ops;
pub mod owner_file;
pub mod pairing;
pub mod palette_store;
pub mod panel;
pub mod panel_keys;
pub mod password_actions;
pub mod password_store;
pub mod passwords;
pub mod platform;
pub mod prose;
pub mod refit;
pub mod render_payload;
pub mod run;
pub mod serve_start;
pub mod serve_tls;
pub mod serve_token;
pub mod server;
pub mod ssh;
pub mod ssh_opts;
pub mod state;
pub mod stream;
pub mod tasks;
pub mod types;
pub mod ui;
pub mod upgrade_run;
pub mod upgrade_view;
pub mod vault;
