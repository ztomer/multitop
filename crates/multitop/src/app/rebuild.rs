//! An edited server list: which panel each row was, what it keeps, and the view
//! it opens in.

use multitop_agent::palette_view::PaletteView;

use crate::app::{App, Command};
use crate::config::Server;
use crate::panel::{Mode, Panel};

/// What a save in Settings does to the list.
pub enum ListEdit {
    /// The row at this place goes. By its place, not by the list without it:
    /// two equal rows leave the same list whichever of them is removed.
    Remove(usize),
    Replace(Vec<Server>),
}

impl ListEdit {
    /// The rows of `shown` after the edit.
    #[must_use]
    pub fn rows(&self, shown: &[Server]) -> Vec<Server> {
        match self {
            Self::Replace(servers) => servers.clone(),
            Self::Remove(gone) => {
                let mut rows = shown.to_vec();
                rows.remove(*gone);
                rows
            }
        }
    }
}

/// For each row of `new`, the row of `old` it was.
///
/// Every edit in Settings changes one stretch of the list: a row is changed in
/// its place, or rows are put in. What is equal before and after that stretch
/// is the same rows, which also tells apart two that are alike. Within it a row
/// is the one on its machine that runs the same command: a view is a way of
/// looking at a machine, and stays when the user, the name or the upgrade
/// command changes, as the graph does.
fn rows_kept(old: &[Server], new: &[Server]) -> Vec<Option<usize>> {
    let equal = |(a, b): &(&Server, &Server)| a == b;
    let head = old.iter().zip(new).take_while(equal).count();
    let (old_rest, new_rest) = (&old[head..], &new[head..]);
    let tail = old_rest
        .iter()
        .rev()
        .zip(new_rest.iter().rev())
        .take_while(equal)
        .count();
    let same = |a: &Server, b: &Server| {
        (&a.host, a.port, &a.custom_command) == (&b.host, b.port, &b.custom_command)
    };
    let mut free: Vec<usize> = (head..old.len() - tail).collect();
    let changed = new[head..new.len() - tail].iter().map(|row| {
        let at = free.iter().position(|&i| same(&old[i], row))?;
        Some(free.remove(at))
    });
    (0..head)
        .map(Some)
        .chain(changed)
        .chain((old.len() - tail..old.len()).map(Some))
        .collect()
}

/// The view a panel opens in again. A save stops every upgrade, so that view
/// has nothing left to show; it opens as it does after a restart.
const fn reopened(mode: Mode) -> Mode {
    match mode {
        Mode::Upgrade => mode.for_startup(),
        _ => mode,
    }
}

/// What a view says until its task has answered.
pub(super) fn loading(mode: Mode, pal: &PaletteView) -> Option<String> {
    let text = match mode {
        Mode::Docker => "Docker loading...",
        Mode::Fetch => "Fetching system info...",
        _ => return None,
    };
    Some(format!("{}\u{2192} {text}{}", pal.meter_mid(), pal.reset))
}

impl App {
    /// Show `servers` in place of the list on screen.
    pub fn replace_panels(&mut self, servers: Vec<Server>) {
        let kept = rows_kept(&self.servers(), &servers);
        self.rebuild_panels(servers, &kept);
    }

    /// Carry out `edit` on the list on screen.
    pub(crate) fn edit_panels(&mut self, edit: ListEdit) {
        match edit {
            ListEdit::Replace(servers) => self.replace_panels(servers),
            ListEdit::Remove(gone) => {
                let servers = edit.rows(&self.servers());
                let kept: Vec<_> = (0..self.panels.len())
                    .filter(|i| *i != gone)
                    .map(Some)
                    .collect();
                self.rebuild_panels(servers, &kept);
            }
        }
    }

    /// The view that all the hosts are in, or Monitor when they differ.
    fn shared_view(&self) -> Mode {
        let hosts = self.panels.iter();
        let mut modes = hosts
            .filter(|p| p.server.custom_command.is_none())
            .map(|p| p.mode);
        let first = modes.next().unwrap_or(Mode::Monitor);
        if modes.all(|mode| mode == first) {
            first
        } else {
            Mode::Monitor
        }
    }

    /// Build the panels of `servers`; the row at `i` was `kept[i]` until now.
    fn rebuild_panels(&mut self, servers: Vec<Server>, kept: &[Option<usize>]) {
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
        // A row that is new here, or now names another machine, opens in the
        // view the wall is in: a view key switches every panel at once, and
        // does nothing while one of them is in that view already.
        let shared = self.shared_view();
        for (panel, was) in panels.iter_mut().zip(kept) {
            panel.gen = next_gen;
            panel.mode = reopened(was.map_or(shared, |i| self.panels[i].mode));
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
        // The chosen row wherever it is now; one that names another machine
        // since is still the row that was chosen.
        let in_place = panels.len() == self.panels.len();
        let now = |i: usize| {
            let found = kept.iter().position(|was| *was == Some(i));
            found.or_else(|| in_place.then_some(i))
        };
        let last = panels.len().saturating_sub(1);
        self.selected_panel =
            now(self.selected_panel).unwrap_or_else(|| self.selected_panel.min(last));
        self.focused_panel = self.focused_panel.and_then(now);
        // What was said about a host goes with its row, and ends with it.
        let before = crate::panel_keys::panel_keys(&self.panels);
        let after = crate::panel_keys::panel_keys(&panels);
        self.notices.rekey(|key| {
            let row = before.iter().position(|k| k == key)?;
            after
                .get(kept.iter().position(|was| *was == Some(row))?)
                .cloned()
        });
        self.panels = panels;
    }

    /// The command behind each open view that needs one, and what every view
    /// shows until its data comes. A user's own panel is opened by its task.
    pub(crate) fn reopen_views(&mut self, dims: (u16, u16)) -> Vec<Command> {
        let pal = self.current_theme();
        let mut cmds = Vec::new();
        for (panel, p) in self.panels.iter_mut().enumerate() {
            if p.server.custom_command.is_some() {
                continue;
            }
            let gen = p.gen;
            match p.mode {
                Mode::Docker => cmds.push(Command::RunDocker { panel, gen }),
                Mode::Fetch => cmds.push(Command::RunFetch { panel, gen }),
                Mode::Ops if crate::ops::Source::of(&p.server).is_some() => {
                    cmds.push(Command::RunOps { panel, gen });
                }
                _ => {}
            }
            if let Some(line) = loading(p.mode, &pal) {
                p.show_body([line]);
            }
        }
        self.rerender_all(dims);
        cmds
    }
}

#[cfg(test)]
mod tests {
    use super::rows_kept;
    use crate::config::{CustomCommand, Origin, Server, PANEL_INTERVAL};

    fn row(host: &str, user: &str) -> Server {
        Server {
            host: host.into(),
            user: user.into(),
            port: 22,
            ..Server::blank(Origin::Servers)
        }
    }

    fn own(host: &str) -> Server {
        Server {
            custom_command: Some(CustomCommand {
                line: "sensors".into(),
                every: PANEL_INTERVAL,
            }),
            origin: Origin::Panels,
            ..row(host, "ann")
        }
    }

    #[test]
    fn a_row_is_the_one_it_was_also_beside_one_just_like_it() {
        let (a, b) = (row("a", "ann"), row("b", "ann"));
        let bob = row("a", "bob");
        let cases = [
            (
                "nothing",
                vec![a.clone(), b.clone()],
                vec![a.clone(), b.clone()],
                vec![Some(0), Some(1)],
            ),
            (
                "first twin's user",
                vec![a.clone(), a.clone()],
                vec![bob.clone(), a.clone()],
                vec![Some(0), Some(1)],
            ),
            (
                "second twin's user",
                vec![a.clone(), a.clone()],
                vec![a.clone(), bob],
                vec![Some(0), Some(1)],
            ),
            (
                "another host",
                vec![a.clone(), b.clone()],
                vec![a.clone(), row("c", "ann")],
                vec![Some(0), None],
            ),
            (
                "a row before two own panels alike",
                vec![a.clone(), own("a"), own("a")],
                vec![a.clone(), b, own("a"), own("a")],
                vec![Some(0), None, Some(1), Some(2)],
            ),
            (
                "a server is no own panel",
                vec![own("a")],
                vec![a],
                vec![None],
            ),
        ];
        for (what, old, new, kept) in cases {
            assert_eq!(rows_kept(&old, &new), kept, "{what}");
        }
    }
}
