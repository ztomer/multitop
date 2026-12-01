//! Which side of the command a stdout byte falls on: one state, three values.
//!
//! The pump used to carry this as two fields, `held: Option<Vec<u8>>` and
//! `done: bool`, whose four combinations meant three things and whose moves
//! were spread over the marker handler, the hold limit and the close path.
//! One of the four was wrong: a `Started` marker read after `Done` cleared the
//! hold, so a shell that never printed `Started` until after its command had
//! finished lost that command's whole output, which was sitting in the hold.
//!
//! The moves:
//!
//! | from        | event               | to          | forwarded            |
//! |-------------|---------------------|-------------|----------------------|
//! | `Holding`   | output              | `Holding`   | nothing (held)       |
//! | `Holding`   | output past limit   | `Forwarding`| everything held      |
//! | `Holding`   | `Started`           | `Forwarding`| nothing (noise gone) |
//! | `Holding`   | `Done` or close     | `Finished`  | everything held      |
//! | `Forwarding`| output              | `Forwarding`| the output           |
//! | `Forwarding`| `Done` or close     | `Finished`  | nothing              |
//! | `Finished`  | anything            | `Finished`  | nothing              |
//!
//! `Finished` is final: what a login shell writes on its way out is never the
//! operator's output, and no late marker brings the hold back to drop.

/// The stdout side of one run.
#[derive(Debug, PartialEq, Eq)]
pub enum StdoutPhase {
    /// The shell is still starting; its output is held, up to `limit`.
    Holding(Vec<u8>),
    /// The command is running; output goes straight out.
    Forwarding,
    /// The command has finished; nothing more is the operator's.
    Finished,
}

impl StdoutPhase {
    #[must_use]
    pub const fn new() -> Self {
        Self::Holding(Vec::new())
    }

    /// Command output. `emit` is handed whatever is to go out now.
    pub fn output(&mut self, bytes: &[u8], limit: usize, emit: &mut impl FnMut(&[u8])) {
        match self {
            Self::Holding(buf) => {
                buf.extend_from_slice(bytes);
                if buf.len() >= limit {
                    self.release(Self::Forwarding, emit);
                }
            }
            Self::Forwarding => emit(bytes),
            Self::Finished => {}
        }
    }

    /// The shell has started: what it said while starting was noise.
    pub fn started(&mut self) {
        if matches!(self, Self::Holding(_)) {
            *self = Self::Forwarding;
        }
    }

    /// The command has finished, or stdout closed: release any hold.
    pub fn finish(&mut self, emit: &mut impl FnMut(&[u8])) {
        self.release(Self::Finished, emit);
    }

    fn release(&mut self, next: Self, emit: &mut impl FnMut(&[u8])) {
        if matches!(self, Self::Finished) {
            return;
        }
        if let Self::Holding(buf) = std::mem::replace(self, next) {
            if !buf.is_empty() {
                emit(&buf);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StdoutPhase;

    fn run(phase: &mut StdoutPhase, steps: &[&str]) -> Vec<u8> {
        let mut sent = Vec::new();
        let mut emit = |b: &[u8]| sent.extend_from_slice(b);
        for step in steps {
            match *step {
                "S" => phase.started(),
                "D" => phase.finish(&mut emit),
                text => phase.output(text.as_bytes(), 8, &mut emit),
            }
        }
        sent
    }

    #[test]
    fn startup_noise_is_dropped_and_command_output_goes_out() {
        let mut p = StdoutPhase::new();
        assert_eq!(run(&mut p, &["rc", "S", "out", "D", "bye"]), b"out");
        assert_eq!(p, StdoutPhase::Finished);
    }

    #[test]
    fn a_hold_past_its_limit_is_released_whole() {
        let mut p = StdoutPhase::new();
        assert_eq!(run(&mut p, &["12345", "6789", "x"]), b"123456789x");
        assert_eq!(p, StdoutPhase::Forwarding);
    }

    #[test]
    fn finishing_an_empty_hold_sends_no_frame() {
        // An empty hold is not an empty frame: the client would get a stdout
        // record with nothing in it.
        let mut p = StdoutPhase::new();
        let mut frames = 0;
        p.finish(&mut |_| frames += 1);
        assert_eq!(frames, 0);
        assert_eq!(p, StdoutPhase::Finished);
    }

    #[test]
    fn finishing_without_a_start_releases_the_hold() {
        let mut p = StdoutPhase::new();
        assert_eq!(run(&mut p, &["only", "D"]), b"only");
    }

    #[test]
    fn finished_is_final_and_a_late_start_cannot_drop_released_output() {
        // The refused move: Finished -> Forwarding on a late `Started`.
        let mut p = StdoutPhase::new();
        let sent = run(&mut p, &["out", "D", "S", "late", "D"]);
        assert_eq!(sent, b"out");
        assert_eq!(p, StdoutPhase::Finished);
    }
}
