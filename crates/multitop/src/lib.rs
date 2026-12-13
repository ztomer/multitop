// The one crate with no FFI: unsafe stays denied here (see the workspace
// Cargo.toml note and tools/check_unsafe_scope.py).
#![deny(unsafe_code)]

// macOS is Apple Silicon only. A compile error, not a runtime check, because
// Homebrew builds from source on the user's machine. The agent's x86-64 target
// is a different axis and is unaffected.
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
compile_error!("multitop requires Apple Silicon on macOS; Intel Macs are not supported");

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
pub mod history_store;
pub mod layout;
pub mod mcp;
pub mod modals;
pub mod mode;
pub mod notify;
pub mod ops;
pub mod owner_file;
pub mod pairing;
pub mod palette_store;
pub mod panel;
pub mod password_actions;
pub mod password_store;
pub mod passwords;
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
