//! Where a yank goes: the system clipboard, or a buffer the caller holds (MON.TESTCLIPBOARD).
//!
//! The `y` key and the palette's `yank` copy the selected host's target. Before this seam that
//! was a `pbcopy` start reached from every test that pressed `y`: 83 starts of /usr/bin/pbcopy
//! in one coverage run (eslogger, 2026-12-06), each one writing a host name into the
//! developer's real clipboard. The destination is now a value: [`App::new`] carries a
//! [`Clipboard::Fake`], and only the binary's boot path hands in [`Clipboard::System`], so no
//! test can reach the real clipboard unless it builds the system value itself.
//!
//! [`App::new`]: crate::app::App::new

use std::sync::{Arc, Mutex};

/// The yank destination.
#[derive(Debug, Clone)]
pub enum Clipboard {
    /// The OS clipboard: `pbcopy` on macOS, `xclip` then `xsel` on Linux, best effort.
    System,
    /// Every copied text, in order, kept where the holder of the `Arc` can read it.
    Fake(Arc<Mutex<Vec<String>>>),
}

impl Default for Clipboard {
    /// The fake: a value that forgets to choose must never reach the user's clipboard.
    fn default() -> Self {
        Self::Fake(Arc::default())
    }
}

impl Clipboard {
    /// Put `text` on this clipboard.
    pub fn copy(&self, text: &str) {
        match self {
            Self::System => copy_to_system(text),
            Self::Fake(buf) => {
                if let Ok(mut copied) = buf.lock() {
                    copied.push(text.to_owned());
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn copy_to_system(text: &str) {
    pipe_into(multitop_spawn::command("pbcopy"), text);
}

#[cfg(target_os = "linux")]
fn copy_to_system(text: &str) {
    for prog in ["xclip", "xsel"] {
        let mut cmd = multitop_spawn::command(prog);
        if prog == "xclip" {
            cmd.args(["-selection", "clipboard"]);
        }
        if pipe_into(cmd, text) {
            break;
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn copy_to_system(_text: &str) {}

/// Start `cmd` with `text` on its stdin and wait for it; whether it started.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn pipe_into(mut cmd: std::process::Command, text: &str) -> bool {
    use std::io::Write as _;
    let Ok(mut child) = cmd.stdin(std::process::Stdio::piped()).spawn() else {
        return false;
    };
    if let Some(stdin) = child.stdin.as_mut() {
        let _ = stdin.write_all(text.as_bytes());
    }
    // Close stdin before the wait, or the child waits for more input forever.
    drop(child.stdin.take());
    let _ = child.wait();
    true
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
