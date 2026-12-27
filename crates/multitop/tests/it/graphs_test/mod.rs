//! The `G` view: what a panel remembers, and how it draws it.
//!
//! Braille is easy to get subtly wrong -- the dot bits are not in the order the
//! pattern suggests, and the fourth row of each column is bolted on at the top
//! of the byte. Every glyph asserted below was worked out from the Unicode dot
//! numbering by hand, not read back off this implementation.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use multitop::app::{App, Msg};
use multitop::config::Server;
use multitop::graphs::{braille_rows, dots_for, render_graphs};
use multitop::history::{delete_saved, History, INTERVAL, SAMPLES};
use multitop::panel::Mode;
use multitop::password_store;
use multitop::run::{handle_key, Tasks};
use multitop_agent::proc::{Proc, Usage};
use multitop_agent::proto::Payload;
use multitop_agent::render::Snapshot;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::{mpsc, watch};

fn test_server(host: &str) -> Server {
    Server {
        name: None,
        host: host.to_string(),
        port: 22,
        user: "admin".to_string(),
        upgrade_cmd: Some("true".to_string()),
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    }
}

async fn isolate() -> tokio::sync::MutexGuard<'static, ()> {
    let guard = password_store::lock_for_test_async().await;
    password_store::enable_mock_store();
    password_store::clear_mock_store();
    guard
}

fn snapshot(cpu: f64, mem_used: u64, rx: f64, tx: f64) -> Snapshot {
    Snapshot {
        host: "web-01".into(),
        agent_version: "9.9.9".into(),
        cpu_pct: Some(cpu),
        cpu_mhz: Some(3600.0),
        proc_names: Vec::new(),
        cores: vec![(0, Some(cpu), None)],
        mem: Usage::new(100, mem_used),
        disk: Usage::new(100, 10),
        rx_rate: rx,
        tx_rate: tx,
        procs: vec![Proc {
            pid: 1,
            name: "init".into(),
            cpu: 1.0,
            mem: 1024,
        }],
        ..Default::default()
    }
}

/// When the sample `n` intervals after the first of a test arrives.
fn at(n: usize) -> SystemTime {
    let first = SystemTime::UNIX_EPOCH + Duration::from_hours(500_000);
    first + INTERVAL * u32::try_from(n).expect("a small count")
}

// ------------------------------------------------------------------- history
mod history_and_render;
mod samples;
mod view_interaction;

/// The palette these tests render with: a view over Kare's own stated
/// background, so the escapes are the theme's own. Every assertion naming a
/// colour is therefore asserting what Kare says.
#[must_use]
pub fn pal() -> multitop_agent::palette_view::PaletteView {
    multitop_agent::palette_view::PaletteView::for_theme(&multitop_agent::color::KARE)
}

/// The no-colour view, for tests that assert on layout and width.
///
/// A view over `PLAIN` passes its empty escapes through, so these see exactly
/// the uncoloured text the product draws under `NO_COLOR`.
#[must_use]
pub fn plain() -> multitop_agent::palette_view::PaletteView {
    pal()
}
