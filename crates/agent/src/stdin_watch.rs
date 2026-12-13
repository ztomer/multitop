//! What the client says on the agent's stdin: its panel's size, and -- by
//! closing it -- that it has gone.
//!
//! The client draws the panel; the agent decides how many process rows to
//! sample for it. That count used to come from laying out a pretend 120x50
//! panel, whatever the client's actually was -- 92 rows on a small host, 72
//! on a 128-core one, while a full-screen panel on a 200x100 terminal draws
//! 192, and the user resizes the terminal whenever they like (roadmap M2). So
//! the client says the size, once the agent is running and again whenever it
//! changes, as one line: `size <cols> <lines>`.
//!
//! The line arrives on the stdin the agent already watches for EOF, so an
//! older agent reads it and throws it away, and a newer agent that is never
//! told keeps the old layout. It is written only after the agent's Hello,
//! because before that the bytes would reach the bootstrap `sh`, which reads
//! its script from the same stdin.

use std::io::Read;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use crate::consts::STDIN_WATCH_BUF;

/// The size the client last said its panel is, shared with the watcher
/// thread. Packed into one atomic so a reader never sees the columns of one
/// size with the lines of another.
///
/// A new size is also news for the wait between frames ([`PanelSize::news`]):
/// read only at the next tick, a grown panel drew the rows of the old one for
/// up to two intervals (MON.GROWSIZELAG).
#[derive(Clone, Debug, Default)]
pub struct PanelSize(Arc<AtomicU32>, StdinGone);

impl PanelSize {
    /// `(cols, lines)`, or `None` until the client has said.
    #[must_use]
    pub fn get(&self) -> Option<(usize, usize)> {
        let v = self.0.load(Ordering::Relaxed);
        (v != 0).then(|| (usize::from(hi(v)), usize::from(lo(v))))
    }

    /// Record a size and wake the wait between frames, so the next frame is
    /// sampled for it now rather than an interval later.
    pub fn set(&self, cols: u16, lines: u16) {
        self.0
            .store(u32::from(cols) << 16 | u32::from(lines), Ordering::Relaxed);
        self.1.resized();
    }

    /// The news this panel's sizes and its stdin's end are told on.
    #[must_use]
    pub fn news(&self) -> StdinGone {
        self.1.clone()
    }
}

const fn hi(v: u32) -> u16 {
    (v >> 16) as u16
}

const fn lo(v: u32) -> u16 {
    (v & 0xFFFF) as u16
}

/// The line that tells the agent its panel is `cols` x `lines`: the one
/// spelling, for the client that writes it and the agent that reads it.
#[must_use]
pub fn size_line(cols: u16, lines: u16) -> String {
    format!("size {cols} {lines}\n")
}

/// The size a `size <cols> <lines>` line states. Anything else -- another
/// word, a zero, a number past `u16` -- states nothing.
#[must_use]
pub fn parse_size_line(line: &[u8]) -> Option<(u16, u16)> {
    let line = std::str::from_utf8(line).ok()?;
    let mut words = line.split_ascii_whitespace();
    if words.next()? != "size" {
        return None;
    }
    let cols: u16 = words.next()?.parse().ok()?;
    let lines: u16 = words.next()?.parse().ok()?;
    (words.next().is_none() && cols > 0 && lines > 0).then_some((cols, lines))
}

/// Read `input` to its end, recording every size it states in `size`.
///
/// A line longer than the buffer is no command this reads, and is passed
/// over whole, as is a line that states nothing.
pub fn read_commands(input: impl Read, size: &PanelSize) {
    crate::proc_read::for_each_line_in(input, &mut [0u8; STDIN_WATCH_BUF], |line| {
        if let Some((cols, lines)) = parse_size_line(line.as_bytes()) {
            size.set(cols, lines);
        }
    });
}

/// What ended a wait between frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// Stdin has ended: the client is gone.
    Gone,
    /// The client said a new panel size.
    Resized,
    /// The interval ran out.
    Interval,
}

#[derive(Debug, Default)]
struct News {
    gone: bool,
    resized: bool,
}

/// The news that stdin has reached its end, or that the client said a new
/// size, and a wait that wakes the moment either happens.
///
/// A flag alone made the monitor loop sleep its whole interval before looking
/// at it, so an agent whose client had gone kept running up to two seconds --
/// and every test of monitor mode paid those seconds to watch it leave.
#[derive(Clone, Debug, Default)]
pub struct StdinGone(Arc<(Mutex<News>, Condvar)>);

impl StdinGone {
    /// Say that stdin has reached its end, waking every waiter.
    pub fn set(&self) {
        let (news, woken) = &*self.0;
        news.lock().unwrap_or_else(PoisonError::into_inner).gone = true;
        woken.notify_all();
    }

    /// Say that the panel has a new size, waking every waiter.
    fn resized(&self) {
        let (news, woken) = &*self.0;
        news.lock().unwrap_or_else(PoisonError::into_inner).resized = true;
        woken.notify_all();
    }

    /// The wait between two frames: up to `interval`, ended early by the
    /// client leaving or saying a new size. A resize is consumed by the wait
    /// it ends, so one resize is one early frame.
    #[must_use]
    pub fn wait_frame(&self, interval: Duration) -> Wake {
        let (news, woken) = &*self.0;
        let guard = news.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut guard, _) = woken
            .wait_timeout_while(guard, interval, |n| !n.gone && !n.resized)
            .unwrap_or_else(PoisonError::into_inner);
        if guard.gone {
            Wake::Gone
        } else if std::mem::take(&mut guard.resized) {
            Wake::Resized
        } else {
            Wake::Interval
        }
    }
}

/// Watch stdin: record the sizes the client states in `size`, and return the
/// news that goes up when stdin reaches EOF, which is how the agent learns its
/// reader is gone.
///
/// Every stdin but a terminal's is the client's. A terminal's belongs to the
/// user, who leaves with Ctrl-C, so it is never read. Anything else -- the
/// client's pipe or socket, a file, `/dev/null` from a harness, a launchd job
/// or `nohup` -- is read to its end, and the end is the client gone: a stdin
/// no client can speak on (`/dev/null` reaches its end at once) has nobody to
/// stream for, and a monitor kept alive by it used to sample forever.
#[must_use]
pub fn stdin_watcher(size: &PanelSize) -> StdinGone {
    use std::io::{self, IsTerminal};

    let stdin_gone = size.news();
    if !io::stdin().is_terminal() {
        let (sig, size) = (stdin_gone.clone(), size.clone());
        std::thread::spawn(move || {
            read_commands(io::stdin(), &size);
            sig.set();
        });
    }
    stdin_gone
}
