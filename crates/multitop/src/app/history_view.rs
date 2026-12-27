//! The two views drawn from a panel's history, `G` and `H`.
//!
//! Every path that draws one goes through [`App::draw_history`]: a packet, a
//! word from the monitor task, a resize, a key. So they agree on what "now"
//! is, and a host that stopped answering shows its gap growing instead of the
//! last curve it had.

use super::{App, VaultState};
use crate::graphs::{render_alerts, render_graphs, AlertConfig};
use crate::panel::Mode;

impl App {
    /// Draw `panel`'s history as it stands now, if that is what it shows.
    /// Returns whether it does.
    pub(super) fn draw_history(&mut self, panel: usize, dims: (u16, u16)) -> bool {
        let now = (self.clock)();
        self.history_dims = dims;
        let dims = self.pane_dims(panel, dims);
        let pal = self.current_theme();
        let pal = pal.as_ref();
        let vault_locked = self.vault.is_some() && matches!(self.vault_state, VaultState::Locked);
        let p = &mut self.panels[panel];
        let (cols, rows) = (usize::from(dims.0), usize::from(dims.1));
        let lines = match p.mode {
            Mode::Graphs => render_graphs(&p.history, cols, rows, pal, self.graph_zoom, now),
            Mode::Alerts => {
                let alerts = AlertConfig {
                    cpu: self.alert_cpu,
                    mem: self.alert_mem,
                    disk: self.alert_disk,
                    vault_locked,
                };
                render_alerts(&p.history, cols, rows, pal, alerts, now)
            }
            _ => return false,
        };
        p.show_frame(lines);
        true
    }
}
