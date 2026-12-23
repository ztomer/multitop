//! The event loop, driven end to end against a test backend.
//!
//! Everything in `run::event_loop` used to be unreachable from a test: it took
//! the real terminal and read the real stdin, so the only way to exercise it
//! was a person watching a real terminal. Every defect it has ever shipped was
//! found that way. This drives the loop with an injected backend and an
//! injected event stream instead.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.
use std::sync::atomic::{AtomicU16, Ordering};
#[path = "../common/mod.rs"]
mod common;
use std::time::Duration;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use multitop::config::Server;
use multitop::password_store;
use ratatui::backend::TestBackend;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::StreamExt as _;

/// A panel whose upgrade runs as a real local command instead of reaching for
/// ssh: `127.0.0.1` is `is_local`, so `spawn_command` uses `$SHELL -c` and the
/// stream is real output, not a dying connection.
fn local_server(port: u16, cmd: &str) -> Server {
    Server {
        port,
        user: "admin".to_string(),
        upgrade_cmd: Some(cmd.to_string()),
        ..common::local_server("127.0.0.1")
    }
}

static PORT_COUNTER: AtomicU16 = AtomicU16::new(41000);

/// Callers pass `.example` hosts, a name RFC 2606 reserves and no resolver
/// answers, so a monitor task that reaches for one during the test cannot
/// touch anything real.
fn test_server(host: &str) -> Server {
    Server {
        name: None,
        host: host.to_string(),
        port: PORT_COUNTER.fetch_add(1, Ordering::Relaxed),
        user: "admin".to_string(),
        upgrade_cmd: Some("true".to_string()),
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    }
}

const fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new_with_kind(
        code,
        KeyModifiers::NONE,
        KeyEventKind::Press,
    ))
}

/// Divert credentials to the in-memory store. An integration binary is not
/// compiled with `cfg(test)`, so without this the server edit below reaches the
/// real OS keychain and the suite stops on a dialog.
async fn isolate_keychain() -> tokio::sync::MutexGuard<'static, ()> {
    let guard = password_store::lock_for_test_async().await;
    password_store::set_mock_load_delay(None);
    password_store::enable_mock_store();
    password_store::clear_mock_store();
    guard
}

struct Harness {
    _dir: tempfile::TempDir,
    dims: tokio::sync::watch::Receiver<(u16, u16)>,
    loop_task: tokio::task::JoinHandle<multitop::run::LoopOutcome>,
}

/// Wait until the state file records `finished_at` for the host, then say
/// whether it did. Upgrades record their outcome through `AuxDone` on the loop
/// thread, so this polls the durable artifact rather than timing a guess.
fn state_says_finished(cfg: &std::path::Path, account: &str) -> bool {
    let path = multitop::state::state_file_path(cfg);
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    // The same parse the app's own loader trusts, so a record this says is
    // finished is a record the app believed too. `str::parse` is a *value*
    // parser here, not a document one, and rejects the file.
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return false;
    };
    value
        .get("hosts")
        .and_then(|h| h.get(account))
        .and_then(|entry| entry.get("finished_at"))
        .is_some_and(toml::Value::is_integer)
}

/// Whether the loop has written its state file at all.
///
/// The mark that it has *acted*, as opposed to having been sent something. A
/// suite that waits on this is waiting on the loop rather than on a clock, and
/// that is the difference between a test that passes and one that passes
/// usually.
fn state_file_exists(cfg: &std::path::Path) -> bool {
    multitop::state::state_file_path(cfg).is_file()
}

/// Whether the state file records `started_at` for the host -- the durable
/// mark of a run actually beginning. The confirm deferral must keep this absent
/// while a credential lookup is still in flight.
fn state_says_started(cfg: &std::path::Path, account: &str) -> bool {
    let path = multitop::state::state_file_path(cfg);
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return false;
    };
    value
        .get("hosts")
        .and_then(|h| h.get(account))
        .and_then(|entry| entry.get("started_at"))
        .is_some_and(toml::Value::is_integer)
}

impl Harness {
    /// Start the loop on a background task with `events` scripted, then left
    /// open so the loop keeps running until the test aborts it.
    fn start(servers: Vec<Server>, size: (u16, u16), events: Vec<Event>) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let config_path = dir.path().join("config.toml");
        let (dims_tx, dims_rx) = tokio::sync::watch::channel((0, 0));
        let mut stream =
            tokio_stream::iter(events.into_iter().map(Ok)).chain(tokio_stream::pending());
        let loop_task = tokio::spawn(async move {
            let backend = TestBackend::new(size.0, size.1);
            let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
            multitop::run::event_loop(
                &mut terminal,
                &mut stream,
                dims_tx,
                servers,
                config_path,
                None,
                multitop::clipboard::Clipboard::default(),
            )
            .await
        });
        Self {
            _dir: dir,
            dims: dims_rx,
            loop_task,
        }
    }

    /// Wait until the published agent render size settles on `want`, or fail
    /// saying what it settled on instead.
    ///
    /// The watch channel keeps only the newest value, so this waits for the
    /// value to *arrive* rather than asserting on a snapshot -- the loop
    /// processes a scripted burst faster than the test can look at it.
    async fn expect_dims(&mut self, want: (u16, u16), what: &str) {
        // Ceiling, not a sleep: early when healthy. 5s tripped under
        // parallel-suite load before the loop had even started; every wait
        // here now shares the one ceiling (see `SETTLE_CEILING`).
        let waited = tokio::time::timeout(SETTLE_CEILING, async {
            while *self.dims.borrow_and_update() != want {
                if self.dims.changed().await.is_err() {
                    return;
                }
            }
        })
        .await;
        let got = *self.dims.borrow();
        assert!(
            waited.is_ok() && got == want,
            "{what}: the agents were told to render at {got:?}, expected {want:?}"
        );
    }
}

/// The paced variant: an open event channel the test drives with real timing.
///
/// A key here is sent at the moment the test wants it to be *read* -- an
/// upgrade streaming through the same channel is the traffic it has to compete
/// with, which is the whole arrangement under test. Unlike `Harness`, exiting
/// is part of the contract, so `Drop` aborts the loop so a waiting test cannot
/// hang the suite.
struct PacedHarness {
    _dir: tempfile::TempDir,
    cfg: std::path::PathBuf,
    loop_task: Option<tokio::task::JoinHandle<multitop::run::LoopOutcome>>,
}

impl PacedHarness {
    fn start(
        servers: Vec<Server>,
        size: (u16, u16),
    ) -> (Self, tokio::sync::mpsc::Sender<std::io::Result<Event>>) {
        let dir = tempfile::tempdir().expect("temp dir");
        let config_path = dir.path().join("config.toml");
        let (dims_tx, _dims_rx) = tokio::sync::watch::channel((0, 0));
        let (tx, rx) = tokio::sync::mpsc::channel(64);
        let mut stream = ReceiverStream::new(rx);
        let cfg_for_task = config_path.clone();
        let loop_task = tokio::spawn(async move {
            let backend = TestBackend::new(size.0, size.1);
            let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
            multitop::run::event_loop(
                &mut terminal,
                &mut stream,
                dims_tx,
                servers,
                cfg_for_task,
                None,
                multitop::clipboard::Clipboard::default(),
            )
            .await
        });
        (
            Self {
                _dir: dir,
                cfg: config_path,
                loop_task: Some(loop_task),
            },
            tx,
        )
    }

    /// Take the loop task out for awaiting; the rest of the harness is only the
    /// temp dir and the config path, which live to see the record written.
    const fn finish(&mut self) -> tokio::task::JoinHandle<multitop::run::LoopOutcome> {
        self.loop_task.take().expect("task only taken once")
    }
}

/// Press `code` until `acted` says the loop has acted on it, or fail naming it.
///
/// # Why this is not a sleep
///
/// The sequences this replaces were `sleep(300ms)` between presses, which is a
/// guess at how long an interactive login shell, a credential read and one
/// event-loop poll take: three subprocesses and a scheduler, none of which
/// have a fixed duration. Under `llvm-cov` the guess is simply too short, and
/// `event_loop_e2e` and `upgrade_loop_e2e` between them failed the coverage
/// gate on a loaded machine while passing six times out of six in isolation.
/// A suite that fires under load is a gate people learn to distrust, and
/// `Harness::expect_dims` in this file already carries the note: *"Ceiling, not
/// a sleep: 5s tripped under parallel-suite load."* This is that, for the
/// other wait in the same file.
///
/// # Why pressing again is correct, not a retry
///
/// The thing being waited for is the credential lookup, and the app **defers
/// the confirm until it lands** -- so a press that arrives early is queued and
/// consumed the moment the answer is in, rather than lost. Pressing on an
/// interval until the durable mark appears is the same action at a pace the
/// machine can keep up with. A `started_at` appearing after a later press is
/// not a different outcome; it is the first press arriving.
///
/// The ceiling is a backstop, not the assertion: `acted` returning true early
/// is the pass, and the tests still assert on the state the loop reached.
async fn press_until<F>(
    tx: &tokio::sync::mpsc::Sender<std::io::Result<Event>>,
    code: KeyCode,
    acted: F,
    what: &str,
) where
    // `Send + Sync` because these are awaited on a multi-thread runtime: a
    // predicate holding a `&Path` is neither by default, and the future has to
    // be movable across workers to be awaitable there at all.
    F: Fn() -> bool + Send + Sync,
{
    let ceiling = tokio::time::timeout(SETTLE_CEILING, async {
        while !acted() {
            tx.send(Ok(key(code)))
                .await
                .expect("the loop is still reading events");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(
        ceiling.is_ok(),
        "{what}: the loop never acted within {SETTLE_CEILING:?}"
    );
}

/// Wait until `ready` says the loop has acted, or fail. For the waits where
/// nothing needs re-sending -- a run finishing, a resize landing.
///
/// A `describe` is carried alongside so a timeout can say WHAT WAS THERE. The
/// first version printed only the directory listing, which named a path and no
/// state; a wait that has run out of time is the one moment the answer is
/// worth having, and "it did not happen" is not an answer.
async fn settle<F, D>(ready: F, what: &str, describe: D)
where
    F: Fn() -> bool + Send + Sync,
    D: Fn() -> String + Send + Sync,
{
    let done = tokio::time::timeout(SETTLE_CEILING, async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(
        done.is_ok(),
        "{what}: never happened within {SETTLE_CEILING:?}.\n  observed: {}",
        describe()
    );
}

/// How long [`settle`] and [`press_until`] will wait.
///
/// Thirty seconds for work that normally takes three. It is a ceiling on "this
/// is not going to happen", not a budget for how long it may take: the suite
/// runs a real forked pty, a real interactive login shell and 300 echoes, all
/// under `llvm-cov` in the coverage gate, so the instrumentation is the reason
/// the ceiling is generous rather than tight.
const SETTLE_CEILING: Duration = Duration::from_secs(30);

/// Every wait in this harness uses [`SETTLE_CEILING`]; none sets its own.
///
/// The class this pins: a wait written by hand with its own number. Five did,
/// at 10, 15 and 20 seconds, each tuned on a quiet machine. The 10-second one
/// failed the coverage gate at load 97 (2026-10-17) on a run that takes about
/// one second, and `panel_gen`'s had already been raised once. The ceiling
/// exists so that the bound is chosen once, with its reasoning written down.
/// This reads the harness's own source, so a new hand-set deadline fails here
/// by name instead of in a loaded gate weeks later.
#[test]
fn every_wait_uses_the_shared_ceiling() {
    // A behaviour wait (`tokio::time::timeout`), not runtime teardown; split so
    // this line is not itself a match.
    const NEEDLE: &str = concat!("time::timeout(", "Duration::");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/event_loop_e2e");
    let mut own = Vec::new();
    let mut read = 0usize;
    for entry in std::fs::read_dir(&dir).expect("the harness directory") {
        let path = entry.expect("an entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        read += 1;
        let src = std::fs::read_to_string(&path).expect("a harness file");
        for (n, line) in src.lines().enumerate() {
            if line.contains(NEEDLE) {
                own.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(
        read >= 2,
        "read {} from {}",
        multitop::fmt::counted(read, "harness file"),
        dir.display()
    );
    assert!(
        own.is_empty(),
        "a wait with its own deadline; use SETTLE_CEILING:\n{}",
        own.join("\n")
    );
}

/// The state file's contents, for a failure message.
///
/// A `started_at` with no `finished_at` beside it is a different failure from
/// no record at all -- one is a run that began and did not end, the other is a
/// run that never began -- and the two have nothing in common to fix.
fn state_dump(cfg: &std::path::Path) -> String {
    let path = multitop::state::state_file_path(cfg);
    match std::fs::read_to_string(&path) {
        Ok(text) => text.replace('\n', "\n  "),
        Err(e) => format!("(no state file at {}: {e})", path.display()),
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.loop_task.abort();
    }
}

impl Drop for PacedHarness {
    fn drop(&mut self) {
        if let Some(task) = self.loop_task.take() {
            task.abort();
        }
    }
}

fn dims_for(size: (u16, u16), panels: usize) -> (u16, u16) {
    multitop::ui::agent_dims(
        ratatui::layout::Size {
            width: size.0,
            height: size.1,
        },
        panels,
    )
}

// Split into a directory target because the single file had reached 619 lines
// and was EXEMPT from the 500-line cap via `.gatesrc`'s GOH_LINE_EXCLUDE while
// also being absent from `tools/loc_baseline.txt` -- so neither the cap nor the
// ratchet applied to it and it could grow without limit. The harness above is
// what all four modules share; the split is by what each one drives.
mod liveness;
mod panel_gen;
mod reap;
mod resize;
