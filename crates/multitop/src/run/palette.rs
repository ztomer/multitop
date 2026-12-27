//! The `:` command palette: typed words to the same actions as the keys.

use tokio::sync::mpsc::Sender;

use crate::app::{App, Command, Msg, VaultState};
use crate::notices::{Level, Topic};

use super::commands::execute_cmds;
use super::nav_keys::{clamp_selection_to_filter, yank_selected_host};
use super::tasks::Tasks;
use multitop_agent::SortBy;

pub(super) fn execute_palette_command(
    input: &str,
    app: &mut App,
    dims: (u16, u16),
    tx: &Sender<Msg>,
    tasks: &mut Tasks,
) {
    let input = input.trim().to_lowercase();
    if let Some(stripped) = input.strip_prefix("filter ") {
        app.filter_query = stripped.to_string();
        clamp_selection_to_filter(app);
        app.persist_state();
    } else if input == "filter" || input == "clear filter" {
        app.filter_query.clear();
        clamp_selection_to_filter(app);
        app.persist_state();
    } else if input.starts_with("upgrade") {
        let loads = app.enter_upgrade_view();
        app.dispatch_credential_loads(loads, tx);
    } else if let Some(cmds) = palette_view(&input, app, dims) {
        // The same path the view keys take: one place decides which slot a
        // view task lands in (the Docker/Fetch copies that lived here were
        // twins of `execute_cmds`, and Ops would have been a third).
        execute_cmds(cmds, app, dims, tx, tasks);
        app.persist_state();
    } else if input.starts_with("sort ") {
        let old = app.sort;
        if input.contains("mem") {
            app.sort = SortBy::Mem;
        } else {
            app.sort = SortBy::Cpu;
        }
        if old != app.sort {
            app.persist_state();
        }
    } else if input == "theme" || input.starts_with("theme ") {
        app.cycle_theme();
        if let Some(ref path) = app.config_path {
            crate::config::save_theme(path, app.current_theme_name(), &app.durability);
        }
        app.rerender_all(dims);
    } else if input == "add server" || input == "add" {
        let load = crate::passwords::open(app, app.selected_panel, true);
        app.dispatch_credential_loads(load, tx);
    } else if input == "vault unlock" {
        if let Some((vault, epoch)) = app.begin_vault_unlock() {
            drop(crate::run::spawn::spawn_biometric_unlock(
                vault,
                epoch,
                tx.clone(),
            ));
        } else if app.show_vault_password_prompt() {
            // already prompting
        } else if app.vault.is_none() {
            // The word names the vault: with none, say so and how one is made,
            // rather than the upgrade confirmation (`u` keeps that fallback).
            app.note_no_vault("unlock");
        } else {
            // The word names the vault: whatever state it is in is the
            // answer, never the upgrade confirmation (`u` keeps that fallback).
            let state = match app.vault_state {
                VaultState::Unlocked { .. } => "already unlocked",
                VaultState::Unlocking { .. } => "unlocking",
                _ => "being set up",
            };
            app.say_of_vault(
                Topic::Vault,
                Level::Information,
                format!("Vault is {state}."),
            );
        }
    } else if input == "vault biometric" {
        app.begin_biometric_bind();
    } else if input == "yank" || input.starts_with("yank ") || input == "y" || input == "copy" {
        yank_selected_host(app);
    }
}

/// A palette word that switches the view, and the commands the switch made.
pub(super) fn palette_view(input: &str, app: &mut App, dims: (u16, u16)) -> Option<Vec<Command>> {
    Some(match input {
        "docker" => app.toggle_docker(dims),
        "fetch" => app.toggle_fetch(dims),
        "graphs" | "graph" => app.toggle_graphs(dims),
        "stats" | "s" => app.switch_stats(),
        "ops" => app.toggle_ops(dims),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run `vault unlock` on an app holding a vault in `state`, and return
    /// whether the upgrade modal opened and the notes the panel got. A unit
    /// test because `handle_key` swallows every key while an unlock is in
    /// flight or a vault is being created, so no key sequence reaches the
    /// palette in those states: the word is still answered for whoever
    /// calls it with the state set.
    async fn unlock_word_in(state: VaultState) -> (bool, Vec<String>) {
        let _g = crate::password_store::lock_for_test_async().await;
        crate::password_store::enable_mock_store();
        crate::password_store::clear_mock_store();
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(vec![crate::config::Server {
            host: "alpha".into(),
            ..crate::config::Server::blank(crate::config::Origin::Servers)
        }]);
        app.vault = Some(std::sync::Arc::new(multitop_vault::Vault::new(
            crate::vault::config_for(dir.path().join("vault.bin")),
        )));
        app.vault_state = state;
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let mut tasks = Tasks::new(1);

        execute_palette_command("vault unlock", &mut app, (80, 24), &tx, &mut tasks);

        (
            app.show_upgrade_modal(),
            app.notices.all().iter().map(|n| n.text.clone()).collect(),
        )
    }

    /// A vault that is unlocking is named as such, never answered with the
    /// upgrade confirmation (MON.VAULTUNLOCKOPEN).
    #[tokio::test]
    async fn vault_unlock_while_unlocking_notes_it_and_opens_no_modal() {
        let (modal, notes) = unlock_word_in(VaultState::Unlocking {
            awaiting_biometric: false,
        })
        .await;
        assert!(
            !modal,
            "vault unlock on an unlocking vault opened the upgrade modal"
        );
        assert!(
            notes.iter().any(|n| n == "Vault is unlocking."),
            "no unlocking status: {notes:?}"
        );
    }

    /// A vault whose master password is being chosen is named as being set
    /// up, never answered with the upgrade confirmation.
    #[tokio::test]
    async fn vault_unlock_while_being_set_up_notes_it_and_opens_no_modal() {
        let (modal, notes) = unlock_word_in(VaultState::Creating {
            error: None,
            in_flight: false,
        })
        .await;
        assert!(
            !modal,
            "vault unlock on a vault being set up opened the upgrade modal"
        );
        assert!(
            notes.iter().any(|n| n == "Vault is being set up."),
            "no being-set-up status: {notes:?}"
        );
    }
}
