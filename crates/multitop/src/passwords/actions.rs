use crate::app::App;
use crate::config::{Origin, Server};
use crate::notices::{Level, Topic};
use crate::passwords::types::{PasswordAction, PasswordEdit, PasswordManager, ServerDraft};
use crossterm::event::KeyCode;
use secrecy::{ExposeSecret, SecretString};

pub fn open(app: &mut App, selected: usize, resume_upgrade: bool) -> Vec<(usize, Server)> {
    if !app.panels.is_empty() {
        let idx = selected.min(app.panels.len() - 1);
        app.password_manager = Some(PasswordManager::new(idx, resume_upgrade));
        // The selected host's credential-state row reads from the store; the
        // lookup is dispatched off the loop thread like every other store read,
        // and the manager paints whatever the panel knows until it lands.
        return app
            .panels
            .get(idx)
            .filter(|p| p.needs_credential_load())
            .map(|p| (idx, p.server.clone()))
            .into_iter()
            .collect();
    }
    Vec::new()
}

/// One list, one set of keys.
///
/// This was two sections with `Tab` between them: a Passwords list and a
/// Servers list, showing the same hosts with different columns and different
/// meanings for the same key -- `d` deleted a password on one side and a server
/// on the other. The password for a host is a property of that host, so it is
/// edited where the host is edited, and there is nothing left to switch between.
pub fn handle_key(app: &mut App, key: KeyCode) -> PasswordAction {
    if app.password_manager.is_none() {
        return PasswordAction::None;
    }
    row_key(app, key)
}

/// Resolve a removal the user has been asked to confirm.
///
/// Anything other than an explicit yes cancels, so a stray keystroke can only
/// ever be the safe answer.
fn answer_pending_delete(app: &mut App, key: KeyCode) -> PasswordAction {
    let Some(manager) = app.password_manager.as_mut() else {
        return PasswordAction::None;
    };
    let Some(idx) = manager.pending_delete.take() else {
        return PasswordAction::None;
    };
    // Only the key the question names. `Enter` used to confirm as well, and it
    // is exactly the wrong key to accept here for two reasons.
    //
    // It is not offered: the prompt reads `[y] confirm  [Esc] cancel`, so a
    // confirmation on `Enter` is a key that acts without being advertised.
    //
    // And it is *this panel's own key for opening a row to edit it*. `d` then
    // `Enter` -- press `d` to see what the question says, then the key you use
    // to work on a row -- removed the host and, through `write_servers`,
    // aborted any upgrade running on it: a `dpkg` transaction interrupted on a
    // real machine by two keystrokes that never meant to.
    //
    // The quit confirmation dropped `Enter` for the same reason earlier in this
    // round -- "`Enter` is what an operator hits to dismiss something they have
    // not read" -- and this is that instance's surviving sibling.
    let confirmed = matches!(key, KeyCode::Char('y' | 'Y'));
    if !confirmed || idx >= app.panels.len() {
        app.say_in_settings(Topic::ServerList, Level::Information, "Removal cancelled.");
        return PasswordAction::None;
    }
    PasswordAction::RemoveServer { panel: idx }
}

/// Keys while a text prompt is open. The prompt owns every printable key.
fn prompt_key(app: &mut App, key: KeyCode) -> PasswordAction {
    let Some(manager) = app.password_manager.as_mut() else {
        return PasswordAction::None;
    };
    match key {
        KeyCode::Esc => {
            manager.edit = None;
            manager.input.clear();
        }
        KeyCode::Enter => {
            let typed = std::mem::take(&mut manager.input);
            let stage = manager.edit.take();
            if typed.is_empty() {
                let text = "Password was not changed.";
                app.say_in_settings(Topic::MasterPassword, Level::Information, text);
                return PasswordAction::None;
            }
            match stage {
                Some(PasswordEdit::RotateCurrent) => {
                    // Not checked here: verifying it means running the KDF,
                    // which belongs off the event loop. The rotation attempt
                    // does it once and reports back, rather than paying for it
                    // twice and freezing the UI to say something the user
                    // learns a moment later anyway.
                    manager.edit = Some(PasswordEdit::RotateNew {
                        current: SecretString::from(typed),
                    });
                }
                Some(PasswordEdit::RotateNew { current }) => {
                    return PasswordAction::RotateVaultPassword {
                        current: current.expose_secret().to_string(),
                        new: typed,
                    };
                }
                None => {}
            }
        }
        KeyCode::Backspace => {
            manager.input.pop();
        }
        KeyCode::Char(character) => manager.input.push(character),
        _ => {}
    }
    PasswordAction::None
}

/// Keys while a server row is open for editing.
fn draft_key(app: &mut App, key: KeyCode) -> PasswordAction {
    let Some(manager) = app.password_manager.as_mut() else {
        return PasswordAction::None;
    };
    let Some(draft) = manager.draft.as_mut() else {
        return PasswordAction::None;
    };
    match key {
        KeyCode::Esc => manager.draft = None,
        KeyCode::Tab | KeyCode::Down | KeyCode::Up if draft.password_only() => {}
        KeyCode::Tab | KeyCode::Down => draft.field = (draft.field + 1) % 5,
        KeyCode::Up => draft.field = draft.field.checked_sub(1).unwrap_or(4),
        KeyCode::Backspace => {
            draft.active_field().pop();
        }
        KeyCode::Char(character) => draft.active_field().push(character),
        KeyCode::Enter => {
            let Some(draft) = manager.draft.take() else {
                return PasswordAction::None;
            };
            // An emptied password field means "this host has no password of its
            // own". Keeping the old one would contradict what the editor showed
            // when it was saved, and there is no other way to take one back now
            // that the separate Passwords list is gone.
            let password = Some(draft.password.clone()).filter(|p| !p.trim().is_empty());
            let original_idx = draft.original;
            if let (true, Some(panel)) = (draft.password_only(), original_idx) {
                return password.map_or(PasswordAction::Delete { panel }, |password| {
                    PasswordAction::Save {
                        panel,
                        password,
                        resume_upgrade: false,
                    }
                });
            }
            match draft.clone().into_server() {
                Ok(server) => {
                    let mut servers = app.servers();
                    let target_idx = if let Some(index) = original_idx {
                        servers[index] = server;
                        index
                    } else {
                        let end = Server::end_of_servers(&servers);
                        servers.insert(end, server);
                        end
                    };
                    return PasswordAction::ApplyServerEdit {
                        servers,
                        target_idx,
                        password,
                    };
                }
                Err(error) => {
                    manager.draft = Some(draft);
                    app.say_in_settings(Topic::ServerList, Level::Error, error);
                }
            }
        }
        _ => {}
    }
    PasswordAction::None
}

/// Why `key` changes nothing here, when the row it is for is not a
/// `[[servers]]` one: those are all that is ever written.
///
/// `given` says that the whole list is the command line's. The file's servers
/// were not read then, so what would be added to them is not on screen.
fn not_ours_to_write(key: KeyCode, row: Option<&Server>, given: bool) -> Option<String> {
    let edits = matches!(key, KeyCode::Enter | KeyCode::Char('e' | 'E'));
    let origin = match key {
        _ if edits => row?.origin,
        KeyCode::Char('d' | 'D') => row?.origin,
        KeyCode::Char('a' | 'A' | 'i' | 'I') if given => Origin::CommandLine,
        _ => return None,
    };
    match origin {
        Origin::Servers => None,
        // Its password is not the file's, and the form offers nothing else.
        Origin::CommandLine if edits => None,
        Origin::Panels => Some(format!(
            "{} is a [[panels]] entry: edit it in the config file, then restart.",
            row?.host
        )),
        Origin::CommandLine => {
            Some("Given on the command line: only passwords can be changed here.".to_string())
        }
    }
}

fn row_key(app: &mut App, key: KeyCode) -> PasswordAction {
    let Some(manager) = app.password_manager.as_mut() else {
        return PasswordAction::None;
    };
    if manager.edit.is_some() {
        return prompt_key(app, key);
    }
    if manager.draft.is_some() {
        return draft_key(app, key);
    }
    // A pending removal owns the next keystroke, so no other binding can be hit
    // by accident while the question is on screen.
    if manager.pending_delete.is_some() {
        return answer_pending_delete(app, key);
    }

    let servers = app
        .panels
        .iter()
        .filter(|p| p.server.origin == Origin::Servers)
        .count();
    let row = app.panels.get(manager.selected).map(|p| &p.server);
    let given = app
        .panels
        .iter()
        .all(|p| p.server.origin == Origin::CommandLine);
    if let Some(why) = not_ours_to_write(key, row, given) {
        app.say_in_settings(Topic::ServerList, Level::Warning, why);
        return PasswordAction::None;
    }

    match key {
        // Leaving is Esc or `q`, the two keys that mean "back" everywhere else
        // in the app. `e` used to close it -- the key that opens the panel is
        // not the key that closes it, and `e` is needed for Edit, which is the
        // one thing this list is for.
        KeyCode::Esc | KeyCode::Char('q' | 'Q') => {
            app.password_manager = None;
            app.notices.end_read();
        }
        KeyCode::Up | KeyCode::Char('k' | 'K') => {
            manager.selected = manager.selected.saturating_sub(1);
        }
        KeyCode::Down | KeyCode::Char('j' | 'J') => {
            manager.selected = (manager.selected + 1).min(app.panels.len().saturating_sub(1));
        }
        // Edit this host: name, user, port, upgrade command and password, all
        // in one place. `e` as well as Enter, because the panel is a list of
        // rows and "edit the row" is the action it exists for.
        KeyCode::Enter | KeyCode::Char('e' | 'E') => {
            manager.draft = app.panels.get(manager.selected).map(|panel| {
                ServerDraft::new(
                    Some(manager.selected),
                    Some(&panel.server),
                    panel.sudo_password.as_deref(),
                )
            });
        }
        KeyCode::Char('a' | 'A') => manager.draft = Some(ServerDraft::new(None, None, None)),
        // Not the length of the list: a file whose only entries are
        // `[[panels]]` does not load.
        KeyCode::Char('d' | 'D') if servers > 1 => {
            manager.pending_delete = Some(manager.selected);
        }
        KeyCode::Char('d' | 'D') => {
            let text = "Cannot remove the last remaining server.";
            app.say_in_settings(Topic::ServerList, Level::Warning, text);
        }
        // Import from ~/.ssh/config. Additive only: see `config::merge_ssh_hosts`
        // for why nothing already configured is touched.
        KeyCode::Char('b' | 'B') => return PasswordAction::CycleBannerStyle,
        KeyCode::Char('i' | 'I') => return PasswordAction::ImportSshHosts,
        // Change the vault master password. Offered only when a vault exists,
        // and only when one is not already being changed.
        KeyCode::Char('r' | 'R') => {
            if manager.rotating {
                let text = "The master password is already being changed; one moment.";
                app.say_in_settings(Topic::MasterPassword, Level::Information, text);
            } else if app.vault.is_some() {
                manager.edit = Some(PasswordEdit::RotateCurrent);
                manager.input.clear();
            } else {
                let text = "No vault to rotate; save a password to create one.";
                app.say_in_settings(Topic::MasterPassword, Level::Warning, text);
            }
        }
        _ => {}
    }
    PasswordAction::None
}

/// The question that a pending removal asks, while it is asked.
///
/// Applying the edit stops every run in flight -- the generations all move, so
/// nothing could report on them afterwards anyway. That is an interrupted
/// package transaction, and the operator is told before the key that does it,
/// not after. Asked through the same method the quit path names its hosts with,
/// so the two answers cannot drift apart.
#[must_use]
pub fn removal_question(app: &App) -> Option<String> {
    let at = app.password_manager.as_ref()?.pending_delete?;
    let host = &app.panels.get(at)?.server.host;
    let running = app.running_upgrade_hosts();
    Some(if running.is_empty() {
        format!("Remove {host} from the configuration? [y] confirm  [Esc] cancel")
    } else {
        format!(
            "Remove {host}? This interrupts the upgrade running on {}. \
             [y] confirm  [Esc] cancel",
            running.join(", ")
        )
    })
}
