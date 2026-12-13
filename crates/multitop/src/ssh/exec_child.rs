//! The exec agent's process, stopped the way its teardown needs (M.KILLDROP).
//!
//! `kill_on_drop` stops a child with `SIGKILL`, and `SIGKILL` runs no cleanup:
//! the agent never got to end its pty's session, so a command that ignores the
//! hangup outlived the stop at PPID 1. Dropping an [`ExecChild`] sends the
//! agent `SIGTERM` -- its handler ends the run's whole session and reaps it --
//! and only `SIGKILL`s whatever is still standing once [`STOP_GRACE`] is over.
//!
//! A streaming agent's stop is the end of its stdin instead (MON.AGENTPROFRAW):
//! it exits at its next tick, through its whole exit path. `kill_on_drop`
//! killed it there too -- for a one-shot view (Docker, Fetch), the moment it
//! had answered and was already exiting -- and under coverage that cut off its
//! profile write, leaving a truncated profraw that made `llvm-profdata merge`
//! refuse the run. [`ExecChild::closing_stdin`] owns such an agent.

use std::ops::{Deref, DerefMut};
use std::time::Duration;

use tokio::process::Child;

/// How long the agent has to tear its run down before it is killed. The
/// agent's own grace for the command's session is 2 s; this covers it.
pub const STOP_GRACE: Duration = Duration::from_secs(5);

/// How often a runtime-less drop looks for the agent having ended.
const STOP_POLL: Duration = Duration::from_millis(20);

/// An exec agent the client owns; dropped, it is asked to stop, then made to.
pub struct ExecChild(Option<Child>, Stop);

/// How a dropped [`ExecChild`] asks its agent to stop, before the grace.
#[derive(Debug, Clone, Copy)]
enum Stop {
    /// `SIGTERM`: the exec agent's handler tears its run's session down.
    Term,
    /// Close its stdin: a streaming agent ends on its own when it closes.
    CloseStdin,
}

impl ExecChild {
    /// Own `child`, which must have been spawned without `kill_on_drop`, or
    /// tokio would `SIGKILL` it first.
    #[must_use]
    pub const fn new(child: Child) -> Self {
        Self(Some(child), Stop::Term)
    }

    /// Own a streaming agent's `child` (spawned with its stdin piped and
    /// without `kill_on_drop`): dropped, its stdin is closed, which is the
    /// agent's stop, and it is killed only if still running after the grace.
    #[must_use]
    pub const fn closing_stdin(child: Child) -> Self {
        Self(Some(child), Stop::CloseStdin)
    }
}

impl Deref for ExecChild {
    type Target = Child;
    fn deref(&self) -> &Child {
        // Only `drop` takes it out.
        self.0
            .as_ref()
            .unwrap_or_else(|| unreachable!("taken only in drop"))
    }
}

impl DerefMut for ExecChild {
    fn deref_mut(&mut self) -> &mut Child {
        self.0
            .as_mut()
            .unwrap_or_else(|| unreachable!("taken only in drop"))
    }
}

impl Drop for ExecChild {
    fn drop(&mut self) {
        let Some(mut child) = self.0.take() else {
            return;
        };
        if matches!(self.1, Stop::CloseStdin) {
            drop(child.stdin.take());
        }
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        if matches!(self.1, Stop::CloseStdin) || term(&child) {
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                rt.spawn(async move {
                    if tokio::time::timeout(STOP_GRACE, child.wait())
                        .await
                        .is_err()
                    {
                        let _ = child.kill().await;
                    }
                });
                return;
            }
            // No runtime to wait on: wait here, bounded.
            let deadline = std::time::Instant::now() + STOP_GRACE;
            while std::time::Instant::now() < deadline {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(STOP_POLL);
            }
        }
        let _ = child.start_kill();
    }
}

/// Send `child` `SIGTERM`; whether it was sent. Its id is there: `drop` asks
/// only once `try_wait` has found it running, so not yet reaped.
fn term(child: &Child) -> bool {
    // `kill(1)`, not `libc::kill`: this crate denies `unsafe_code`. The pid
    // cannot be reused yet: `child` is not reaped until the drop waits on it.
    child.id().is_some_and(|pid| {
        multitop_spawn::command("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

#[cfg(test)]
#[path = "exec_child_tests.rs"]
mod tests;
