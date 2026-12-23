//! A panel's upgrade run: the only moves of [`UpgradeState`] and its `upgrade_gen`.
//!
//! `upgrade_state` and `upgrade_gen` were written as a pair at seven sites
//! across the app, the vault prompt and the task teardown, each with its own
//! idea of which move was legal. One of them was wrong: confirming an upgrade
//! moved a host that was already upgrading to started again, at a new
//! generation, so its log was cleared and a second upgrade was sent to a host
//! whose first one was still running. The moves:
//!
//! | from              | move                  | to                |
//! |-------------------|-----------------------|-------------------|
//! | not started, done | `begin_upgrade(gen)`  | started at `gen`  |
//! | not started, done | `skip_upgrade(gen)`   | done at `gen`     |
//! | started at `gen`  | `end_upgrade(gen)`    | done              |
//! | started           | `abandon_upgrade()`   | done              |
//!
//! Every other move is refused and reported as `false`: started -> started
//! above all, and an end for a generation that is not the one running.

use crate::panel::{Panel, UpgradeState};

impl Panel {
    /// An upgrade task is running for this panel.
    #[must_use]
    pub fn upgrading(&self) -> bool {
        self.upgrade_state == UpgradeState::STARTED
    }

    /// Start a run at `gen`. Refused for a panel already upgrading.
    pub fn begin_upgrade(&mut self, gen: u64) -> bool {
        self.settle(UpgradeState::STARTED, gen)
    }

    /// Record a run that did not happen (no `upgrade_cmd`) at `gen`.
    /// Refused for a panel already upgrading.
    pub fn skip_upgrade(&mut self, gen: u64) -> bool {
        self.settle(UpgradeState::DONE, gen)
    }

    /// The run at `gen` has ended. Refused for any other generation, and for
    /// a panel not upgrading: a late report of a superseded run moves nothing.
    pub fn end_upgrade(&mut self, gen: u64) -> bool {
        if !self.upgrading() || self.upgrade_gen != gen {
            return false;
        }
        self.upgrade_state = UpgradeState::DONE;
        true
    }

    /// The run's task is gone without a report (interrupted, aborted).
    pub fn abandon_upgrade(&mut self) -> bool {
        if !self.upgrading() {
            return false;
        }
        self.upgrade_state = UpgradeState::DONE;
        true
    }

    fn settle(&mut self, to: UpgradeState, gen: u64) -> bool {
        if self.upgrading() {
            return false;
        }
        self.upgrade_state = to;
        self.upgrade_gen = gen;
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::panel::{Panel, UpgradeState};

    fn panel() -> Panel {
        Panel::new(crate::config::Server {
            host: "h".to_string(),
            ..crate::config::Server::blank(crate::config::Origin::Servers)
        })
    }

    #[test]
    fn every_move_off_the_table_is_refused() {
        let mut p = panel();
        assert!(!p.end_upgrade(0), "ended a run that never began");
        assert!(!p.abandon_upgrade(), "abandoned a run that never began");
        assert!(p.begin_upgrade(3));
        assert!(!p.begin_upgrade(4), "started -> started");
        assert!(!p.skip_upgrade(4), "skipped a running host");
        assert!(!p.end_upgrade(2), "ended at a generation not running");
        assert_eq!((p.upgrade_state, p.upgrade_gen), (UpgradeState::STARTED, 3));
        assert!(p.end_upgrade(3));
        assert!(!p.end_upgrade(3), "ended twice");
        assert!(p.skip_upgrade(5));
        assert_eq!((p.upgrade_state, p.upgrade_gen), (UpgradeState::DONE, 5));
        assert!(p.begin_upgrade(6));
        assert!(p.abandon_upgrade());
        assert!(!p.upgrading());
    }
}
