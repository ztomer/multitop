//! The terminal goes away under a running multitop: nothing on the way out may
//! panic, because the release profile makes a panic an abort.

use super::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A terminal that can go away: it keeps what is written while `alive`, then
/// fails every write, as a tty does once its window is closed.
#[derive(Clone)]
struct Tty {
    alive: Rc<Cell<bool>>,
    written: Rc<RefCell<Vec<u8>>>,
}

impl std::io::Write for Tty {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if !self.alive.get() {
            return Err(std::io::Error::other("the terminal went away"));
        }
        self.written.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A held terminal with its cursor hidden, as every drawn frame leaves it.
/// The viewport is fixed so that nothing asks the real terminal its size.
fn held_with_the_cursor_hidden() -> (HeldTerminal<CrosstermBackend<Tty>>, Tty) {
    let tty = Tty {
        alive: Rc::new(Cell::new(true)),
        written: Rc::default(),
    };
    let viewport = ratatui::Viewport::Fixed(ratatui::layout::Rect::new(0, 0, 4, 1));
    let terminal = ratatui::Terminal::with_options(
        CrosstermBackend::new(tty.clone()),
        ratatui::TerminalOptions { viewport },
    );
    let mut held = HeldTerminal::new(terminal.unwrap());
    held.hide_cursor().unwrap();
    (held, tty)
}

/// Dropping the held terminal still gives the shell its cursor back.
#[test]
fn a_dropped_terminal_shows_the_cursor() {
    let (held, tty) = held_with_the_cursor_hidden();
    assert_eq!(*tty.written.borrow(), b"\x1b[?25l");
    drop(held);
    assert_eq!(*tty.written.borrow(), b"\x1b[?25l\x1b[?25h");
}

/// A held terminal is used as the terminal it holds, to draw and to read.
#[test]
fn a_held_terminal_draws_and_answers_as_the_one_it_holds() {
    let backend = ratatui::backend::TestBackend::new(4, 1);
    let mut held = HeldTerminal::new(ratatui::Terminal::new(backend).unwrap());
    held.draw(|frame| frame.render_widget("mtop", frame.area()))
        .unwrap();
    assert_eq!(held.size().unwrap(), ratatui::layout::Size::new(4, 1));
    held.backend().assert_buffer_lines(["mtop"]);
}

/// Set in the child [`nothing_said_with_stderr_gone_panics`] spawns.
const DEAD_STDERR_CHILD: &str = "MULTITOP_TEST_DEAD_STDERR_CHILD";

/// The child half: a restore that failed, reported to the process's real
/// stderr, which the parent has closed. Does nothing in a normal run.
#[test]
fn restore_reports_into_a_dead_stderr() {
    if std::env::var_os(DEAD_STDERR_CHILD).is_none() {
        return;
    }
    restore_terminal(
        || Err(std::io::Error::other("the terminal went away")),
        &mut std::io::stderr(),
    );
}

/// The child half: the terminal went away while its cursor was hidden.
#[test]
fn a_terminal_is_dropped_into_a_dead_stderr() {
    if std::env::var_os(DEAD_STDERR_CHILD).is_none() {
        return;
    }
    let (held, tty) = held_with_the_cursor_hidden();
    tty.alive.set(false);
    drop(held);
}

/// The child half: a dump reported while the loop runs.
#[test]
fn a_dump_is_reported_into_a_dead_stderr() {
    if std::env::var_os(DEAD_STDERR_CHILD).is_none() {
        return;
    }
    crate::diag::report("diag: cannot open the dump");
}

/// The crash every `multitop` SIGABRT report of 2026-11-08 and of 2026-12-21
/// shows: the terminal goes away, a write to it fails, and reporting that
/// failure on the same dead terminal panics inside a `Drop` -- first
/// `TerminalGuard`'s, then `ratatui::Terminal`'s own. Reproduced for real:
/// this test binary is re-run with its stderr a pipe nobody reads, so every
/// write to it fails (`EPIPE`; Rust ignores `SIGPIPE`), as a write to a
/// closed tty does (`EIO`).
#[test]
fn nothing_said_with_stderr_gone_panics() {
    let module = module_path!().split_once("::").map_or("", |(_, rest)| rest);
    let mut child = multitop_spawn::command(std::env::current_exe().unwrap())
        .args([
            format!("{module}::restore_reports_into_a_dead_stderr"),
            format!("{module}::a_terminal_is_dropped_into_a_dead_stderr"),
            format!("{module}::a_dump_is_reported_into_a_dead_stderr"),
        ])
        .args(["--exact", "--nocapture", "--test-threads=1"])
        .env(DEAD_STDERR_CHILD, "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("re-run this test binary");
    // Close the only reader before the child can write.
    drop(child.stderr.take());
    let out = child.wait_with_output().expect("reap the child");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("running 3 tests\n"),
        "the child did not run exactly the three child halves: {stdout}"
    );
    assert!(
        out.status.success(),
        "writing to a dead stderr panicked: {stdout}"
    );
}
