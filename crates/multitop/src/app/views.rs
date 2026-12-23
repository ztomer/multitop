use crate::app::App;
use crate::app::Overlay;
use crate::app::{AppMode, Confirm, QuitState, VaultState};
use crate::config::Server;
use crate::panel::{Mode, Panel};
use crate::types::Command;
use multitop_agent::SortBy;
impl App {
    // / The top of the scrollback, stored unclamped.
    pub const SCROLL_TOP: usize = usize::MAX;

    pub fn new(servers: Vec<Server>) -> Self {
        Self {
            panels: servers.into_iter().map(Panel::new).collect(),
            selected_panel: 0,
            mode: AppMode::Running,
            sort: SortBy::Cpu,
            theme_idx: 0,
            background: crate::background::Background::Unknown,
            palette_view: crate::palette_store::publish(crate::palette_store::default_view()),
            config_path: None,
            filter_query: String::new(),
            upgrade_history_lines: crate::config::DEFAULT_UPGRADE_HISTORY_LINES,
            banner_style: crate::layout::BannerStyle::default(),
            password_manager: None,
            last_update: None,
            upgrade_started_at: None,
            vault: None,
            vault_state: VaultState::default(),
            vault_password_input: String::new(),
            vault_epoch: 0,
            vault_bind_biometric: false,
            host_updates: std::collections::BTreeMap::new(),
            quit: QuitState::Running,
            panels_epoch: 0,
            overlay: Overlay::None,
            focused_panel: None,
            command_input: String::new(),
            graph_zoom: 1,
            alert_cpu: None,
            alert_mem: None,
            alert_disk: None,
            alert_targets: Vec::new(),
            saved_filters: Vec::new(),
            kill_confirm: None,
            status_note: None,
            clipboard: crate::clipboard::Clipboard::default(),
            durability: crate::state::Durability::Sync,
        }
    }

    /// The rows on screen, in order.
    #[must_use]
    pub fn servers(&self) -> Vec<Server> {
        self.panels.iter().map(|p| p.server.clone()).collect()
    }

    pub fn replace_panels(&mut self, servers: Vec<Server>) {
        self.panels_epoch += 1;
        // Generations continue upward instead of restarting at zero. `Frame` is
        // guarded by the epoch, but docker, fetch and upgrade tasks are gated on
        // `gen` -- and a task that outlives the swap still holds the value it was
        // spawned with. Counting a fresh panel back up from zero walks straight
        // through those values, so the first mode switch on the replacement
        // reached generation 1 and made a task spawned for the *old* host
        // acceptable again, on a panel that is now a different machine.
        let next_gen = self.panels.iter().map(|p| p.gen).max().unwrap_or(0) + 1;
        let mut panels: Vec<Panel> = servers.into_iter().map(Panel::new).collect();
        for panel in &mut panels {
            panel.gen = next_gen;
            // `Panel::new` builds the ring at the compiled-in default. The
            // configured `upgrade_history_lines` is applied once at startup, so
            // without this an edit to the server list silently reset every
            // panel's scrollback to the default whatever the config said.
            panel.last_upgrade.set_cap(self.upgrade_history_lines);
            // Carry the credential across when the same account survives the
            // edit, matched on the full identity rather than the host: two
            // entries on one machine with different users or ports are
            // different credentials, and handing the first one's password to
            // the rest would send one account's sudo password to another's
            // session. A custom panel on a server's account is a third thing:
            // its command is not handed the password typed for the server.
            if let Some(old) = self
                .panels
                .iter()
                .find(|p| crate::password_store::same_credential(&p.server, &panel.server))
            {
                panel.sudo_password.clone_from(&old.sudo_password);
                panel.password_saved = old.password_saved;
                panel.external_password = old.external_password;
                panel.lookup = old.lookup;
            }
            // The graph is the machine's, not the account's: a changed user keeps
            // it. A custom panel on the same machine samples nothing.
            let machine = |s: &Server| (s.host.clone(), s.port, s.custom_command.is_some());
            let new = machine(&panel.server);
            if let Some(old) = self.panels.iter().find(|p| machine(&p.server) == new) {
                panel.history.clone_from(&old.history);
            }
        }
        let count = panels.len();
        self.panels = panels;
        self.selected_panel = self.selected_panel.min(count.saturating_sub(1));
    }

    #[must_use]
    pub fn upgrades_in_flight(&self) -> bool {
        self.panels.iter().any(crate::panel::Panel::upgrading)
    }

    #[must_use]
    pub fn upgrade_skip_hosts(&self) -> Vec<String> {
        self.filtered_indices()
            .iter()
            .filter(|&&i| self.panels[i].server.upgrade_cmd.is_none())
            .map(|&i| self.panels[i].server.host.clone())
            .collect()
    }

    #[must_use]
    pub const fn should_quit(&self) -> bool {
        matches!(self.quit, QuitState::Requested)
    }

    #[must_use]
    pub const fn is_filtering(&self) -> bool {
        matches!(self.mode, AppMode::Filtering)
    }

    pub const fn set_filtering(&mut self, filtering: bool) {
        if filtering {
            self.mode = AppMode::Filtering;
        } else if matches!(self.mode, AppMode::Filtering) {
            self.mode = AppMode::Running;
        }
    }

    #[must_use]
    /// The panels the grid draws, in order.
    ///
    /// What counts as a match is the panel's own question -- it depends on what
    /// that panel is currently showing -- so it is asked rather than answered
    /// here against two fields chosen once.
    pub fn filtered_indices(&self) -> Vec<usize> {
        if let Some(focused) = self.focused_panel {
            if focused < self.panels.len() {
                return vec![focused];
            }
        }
        // `/ unhealthy` is a synthetic token that checks health rather than text,
        // and vault-locked is a client-side signal not in `Snapshot`. Handling
        // it here lets the app inject `vault_locked` and NET, while keeping
        // `Panel::matches_filter` pure for its own tests.
        if self.filter_query.trim().eq_ignore_ascii_case("unhealthy") {
            let cfg = crate::config::Config {
                servers: vec![],
                theme: None,
                upgrade_history_lines: 5000,
                history_lines_raised_from: None,
                banner_style: crate::layout::BannerStyle::default(),
                plaintext_passwords: vec![],
                alert_cpu: self.alert_cpu,
                alert_mem: self.alert_mem,
                alert_disk: self.alert_disk,
                alerts: self.alert_targets.clone(),
            };
            let vault_locked =
                self.vault.is_some() && matches!(self.vault_state, VaultState::Locked);
            return self
                .panels
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    if let Some(multitop_agent::proto::Payload::Monitor(snap)) = &p.last_monitor {
                        crate::health::is_breaching_with_vault(snap, &cfg, vault_locked)
                    } else {
                        false
                    }
                })
                .map(|(i, _)| i)
                .collect();
        }
        self.panels
            .iter()
            .enumerate()
            .filter(|(_, p)| p.matches_filter(&self.filter_query))
            .map(|(i, _)| i)
            .collect()
    }

    /// How many panes the grid is currently laying out.
    ///
    /// The number the grid is split by and the number the agent render size is
    /// derived from have to be the same number. They were not: `ui::draw`
    /// splits by `filtered_indices()`, while `agent_dims` was handed
    /// `panels.len()`. Filter four hosts down to one and the pane became the
    /// whole screen while the frame drawn into it stayed a quarter of it.
    #[must_use]
    pub fn visible_panes(&self) -> usize {
        self.filtered_indices().len()
    }

    pub const fn toggle_focus(&mut self) {
        if let Some(focused) = self.focused_panel {
            // Unfocus — restore selection to the focused host.
            self.selected_panel = focused;
            self.focused_panel = None;
        } else {
            // Focus the selected panel, even if it is filtered out — focus
            // is the one case where a hidden host is deliberately shown alone.
            self.focused_panel = Some(self.selected_panel);
        }
    }

    #[must_use]
    pub const fn is_focused(&self) -> bool {
        self.focused_panel.is_some()
    }

    pub fn bump(&mut self, idx: usize) -> u64 {
        let p = &mut self.panels[idx];
        p.gen += 1;
        p.gen
    }

    #[must_use]
    pub fn in_docker(&self) -> bool {
        self.panels.iter().any(|p| p.mode == Mode::Docker)
    }

    #[must_use]
    pub fn in_fetch(&self) -> bool {
        self.panels.iter().any(|p| p.mode == Mode::Fetch)
    }

    #[must_use]
    pub fn in_graphs(&self) -> bool {
        self.panels.iter().any(|p| p.mode == Mode::Graphs)
    }

    #[must_use]
    pub fn in_alerts(&self) -> bool {
        self.panels.iter().any(|p| p.mode == Mode::Alerts)
    }

    pub fn toggle_alerts(&mut self, dims: (u16, u16)) -> Vec<Command> {
        if self.in_alerts() {
            return Vec::new();
        }
        self.leave_current_view();
        let pal = self.current_theme();
        let pal = pal.as_ref();
        let vault_locked = self.vault.is_some() && matches!(self.vault_state, VaultState::Locked);
        for i in 0..self.panels.len() {
            if self.panels[i].upgrade_state != crate::panel::UpgradeState::STARTED {
                self.bump(i);
            }
            let p = &mut self.panels[i];
            p.mode = Mode::Alerts;
            let lines = crate::graphs::render_alerts(
                &p.history,
                dims.0 as usize,
                dims.1 as usize,
                pal,
                crate::graphs::AlertConfig {
                    cpu: self.alert_cpu,
                    mem: self.alert_mem,
                    disk: self.alert_disk,
                    vault_locked,
                },
            );
            p.show_frame(lines);
        }
        Vec::new()
    }

    /// Draw every panel's history. The Monitor stream is already running and
    /// already feeding `history`, so there is nothing to spawn and nothing to
    /// wait for -- this is a change of how the same packets are drawn.
    pub fn toggle_graphs(&mut self, dims: (u16, u16)) -> Vec<Command> {
        if self.in_graphs() {
            return Vec::new();
        }
        self.leave_current_view();
        let pal = self.current_theme();
        let pal = pal.as_ref();
        for i in 0..self.panels.len() {
            // Same rule as `switch_stats`: a panel mid-upgrade keeps its gen,
            // or the in-flight task's output is discarded.
            if self.panels[i].upgrade_state != crate::panel::UpgradeState::STARTED {
                self.bump(i);
            }
            let p = &mut self.panels[i];
            p.mode = Mode::Graphs;
            let lines = crate::graphs::render_graphs_with_zoom(
                &p.history,
                dims.0 as usize,
                dims.1 as usize,
                pal,
                self.graph_zoom,
            );
            p.show_frame(lines);
        }
        Vec::new()
    }

    #[must_use]
    pub fn in_upgrade(&self) -> bool {
        self.panels.iter().any(|p| p.mode == Mode::Upgrade)
    }

    pub fn toggle_fetch(&mut self, dims: (u16, u16)) -> Vec<Command> {
        if self.in_fetch() {
            return Vec::new();
        }
        self.leave_current_view();
        let pal = self.current_theme();
        let pal = pal.as_ref();
        let mut cmds = Vec::with_capacity(self.panels.len());
        for i in 0..self.panels.len() {
            let gen = self.bump(i);
            let p = &mut self.panels[i];
            p.mode = Mode::Fetch;
            // Show cached data immediately if we have it; the spawned task refreshes.
            if let Some(snap) = &p.last_fetch {
                let lines =
                    crate::fetch_render::render_fetch(snap, dims.0 as usize, dims.1 as usize, pal);
                p.show_frame(lines);
            } else {
                p.show_body(std::iter::once(format!(
                    "{}\u{2192} Fetching system info...{}",
                    pal.meter_mid(),
                    pal.reset
                )));
            }
            cmds.push(Command::RunFetch { panel: i, gen });
        }
        cmds
    }

    pub fn toggle_docker(&mut self, dims: (u16, u16)) -> Vec<Command> {
        if self.in_docker() {
            return Vec::new();
        }
        self.leave_current_view();
        let pal = self.current_theme();
        let pal = pal.as_ref();
        let mut cmds = Vec::with_capacity(self.panels.len());
        for i in 0..self.panels.len() {
            let gen = self.bump(i);
            let p = &mut self.panels[i];
            p.mode = Mode::Docker;
            // Show cached data immediately if we have it; the spawned task refreshes.
            if let Some(payload) = &p.last_docker {
                let lines = crate::render_payload::render_payload(payload, dims, self.sort, pal);
                p.show_frame(lines);
            } else {
                p.show_body(std::iter::once(format!(
                    "{}\u{2192} Docker loading...{}",
                    pal.meter_mid(),
                    pal.reset
                )));
            }
            cmds.push(Command::RunDocker { panel: i, gen });
        }
        cmds
    }

    pub fn switch_stats(&mut self) -> Vec<Command> {
        self.leave_current_view();
        for i in 0..self.panels.len() {
            // A panel mid-upgrade keeps its gen valid: the in-flight task
            // holds that gen and its output must keep landing in `last_upgrade`.
            // Bumping would retire the gen and discard every line the task
            // sends while the user is looking elsewhere.
            // Only the *generation* has to survive: scroll is handled above,
            // for every panel alike, because an offset into the upgrade log is
            // not an offset into the Monitor pane the user is about to see.
            let started = self.panels[i].upgrade_state == crate::panel::UpgradeState::STARTED;
            if !started {
                self.bump(i);
            }
            let p = &mut self.panels[i];
            // `last_upgrade` is maintained directly by the AuxLine/AuxDone
            // handlers, so it needs no snapshot here. Copying the view into it
            // used to be the only thing preserving the completion marker, and
            // it would now also copy the pane's status header into the log and
            // duplicate it on the way back in.
            p.mode = Mode::Monitor;
            p.show_last_frame(&self.palette_view);
        }
        Vec::new()
    }

    pub const fn quit(&mut self) {
        self.quit = QuitState::Requested;
    }

    #[must_use]
    pub const fn quit_armed(&self) -> bool {
        matches!(self.quit, QuitState::Armed)
    }

    #[must_use]
    pub const fn active_confirm(&self) -> Option<Confirm> {
        if self.quit_armed() {
            Some(Confirm::Quit)
        } else if self.kill_confirm.is_some() {
            Some(Confirm::Kill)
        } else if matches!(self.mode, AppMode::ShowUpgradeModal) {
            Some(Confirm::Upgrade)
        } else {
            None
        }
    }

    pub const fn cancel_quit(&mut self) {
        self.quit = self.quit.stand_down();
    }

    pub fn request_quit(&mut self) {
        self.quit = self.quit.request(self.upgrades_in_flight());
    }

    #[must_use]
    pub fn previous_upgrade_interrupted(&self) -> bool {
        self.upgrade_started_at
            .is_some_and(|started| self.last_update.is_none_or(|last| started > last))
    }

    #[must_use]
    pub fn running_upgrade_hosts(&self) -> Vec<String> {
        self.panels
            .iter()
            .filter(|p| p.upgrade_state == crate::panel::UpgradeState::STARTED)
            .map(|p| p.server.host.clone())
            .collect()
    }

    pub fn scroll_up(&mut self, delta: usize) {
        if let Some(p) = self.panels.get_mut(self.selected_panel) {
            p.scroll_offset = p.scroll_offset.saturating_add(delta);
        }
    }

    pub fn scroll_down(&mut self, delta: usize) {
        if self.selected_panel < self.panels.len() {
            let p = &mut self.panels[self.selected_panel];
            p.scroll_offset = p.scroll_offset.saturating_sub(delta);
        }
    }

    pub fn scroll_panel_up(&mut self, panel: usize, delta: usize) {
        if let Some(p) = self.panels.get_mut(panel) {
            p.scroll_offset = p.scroll_offset.saturating_add(delta);
        }
    }

    pub fn scroll_panel_down(&mut self, panel: usize, delta: usize) {
        if panel < self.panels.len() {
            let p = &mut self.panels[panel];
            p.scroll_offset = p.scroll_offset.saturating_sub(delta);
        }
    }

    pub fn scroll_to_top(&mut self) {
        if let Some(p) = self.panels.get_mut(self.selected_panel) {
            p.scroll_offset = Self::SCROLL_TOP;
        }
    }

    pub fn scroll_to_bottom(&mut self) {
        if let Some(p) = self.panels.get_mut(self.selected_panel) {
            p.scroll_offset = 0;
        }
    }

    /// Leave whatever view the panes are in: park the Upgrade log's offset
    /// where re-entry can find it, and start the next view at its own top.
    ///
    /// Called *after* the "already in this view" guard, never before. Running
    /// it first meant pressing a view's own key — a documented no-op that
    /// spawns nothing — silently threw the user's scroll position away.
    pub(super) fn leave_current_view(&mut self) {
        for p in &mut self.panels {
            if p.mode == Mode::Upgrade {
                p.upgrade_scroll_offset = p.scroll_offset;
            }
            p.scroll_offset = 0;
        }
    }

    pub fn reset_scroll(&mut self) {
        for panel in &mut self.panels {
            panel.scroll_offset = 0;
            // A fresh run clears the ring, so the place it was left is gone too.
            panel.upgrade_scroll_offset = 0;
        }
    }
}
