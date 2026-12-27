//! What the app has to say to the person using it, in one list.
//!
//! A notice is a thing of its own: about the app, one host, or the Settings
//! screen; how serious it is; when it was said; and it ends. It was a line in
//! some panel before (MON.READINGS): one about the app was copied into every
//! panel, a panel kept four and dropped the oldest unread, and the Settings
//! screen had one slot, in which two results of one action were glued together.
//!
//! The views draw from this list and keep nothing: `ui::notices` the rows, the
//! hosts' panes and the list behind `N`, `config_ui` the Settings screen.

use std::time::SystemTime;

/// How serious a notice is. The order counts: the last is the most serious.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Information,
    Warning,
    Error,
}

impl Level {
    /// Drawn before the text, so that no notice is told apart by colour alone.
    #[must_use]
    pub const fn sign(self) -> &'static str {
        match self {
            Self::Information => "\u{b7}",
            Self::Warning => "\u{26a0}",
            Self::Error => "\u{2717}",
        }
    }

    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Information => "information",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// What a notice is about, which is also where it is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    /// The app itself: drawn once, under the panels.
    App,
    /// One panel, by its key ([`crate::panel_keys`]): drawn in its pane.
    Host(String),
    /// Something done on the Settings screen: drawn there, and as the app's
    /// when it comes, or is still unread, after that screen has closed.
    Settings,
}

/// The matter of a notice. A newer notice on the same matter takes the place
/// of the older one, so two matters must not share a name here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Topic {
    /// `upgrade_history_lines` was raised to the least that works.
    HistoryLines,
    /// `sudo_password` lines taken out of `config.toml`.
    PlainPasswords,
    /// `state.toml` could not be read.
    StateLoad,
    /// `state.toml` could not be written. Ends with the next write that works.
    StateSave,
    /// The vault: made, open, busy or missing.
    Vault,
    /// Passwords that a new vault did not take.
    VaultSeed,
    /// The vault's master password.
    MasterPassword,
    /// How often an own panel starts its command.
    Interval,
    /// The server list in `config.toml`.
    ServerList,
    /// The stored password of this account.
    SavedPassword(String),
    /// Hosts from `~/.ssh/config`.
    Import,
    /// The banner style.
    Banner,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub about: About,
    pub topic: Topic,
    pub level: Level,
    pub text: String,
    pub said: SystemTime,
    /// Drawn to its end on a screen that ends what it has shown when it closes:
    /// the list behind `N`, or Settings.
    read: bool,
}

/// The most notices that are kept. An unread error is never dropped for it.
const MAX_NOTICES: usize = 64;

/// Every notice there is, the oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notices {
    list: Vec<Notice>,
    /// How many were dropped unread because the list was full.
    dropped: usize,
}

impl Notices {
    /// Add a notice. What was said before on the same matter ends, but an error
    /// that nobody has read only ends for another error. A result on the
    /// Settings screen also ends the ones already read there: they answered an
    /// earlier key.
    pub fn say(&mut self, now: SystemTime, about: About, topic: Topic, level: Level, text: String) {
        self.list.retain(|old| {
            let answered = old.about == About::Settings && about == About::Settings && old.read;
            let same = old.about == about && old.topic == topic;
            let keeps = old.level == Level::Error && level < Level::Error && !old.read;
            !answered && (!same || keeps)
        });
        self.list.push(Notice {
            about,
            topic,
            level,
            text,
            said: now,
            read: false,
        });
        if self.list.len() > MAX_NOTICES {
            let oldest = |level| self.list.iter().position(|n| n.level == level);
            if let Some(at) = oldest(Level::Information).or_else(|| oldest(Level::Warning)) {
                self.dropped += usize::from(!self.list.remove(at).read);
            }
        }
    }

    /// The cause of these is gone.
    pub fn end(&mut self, about: &About, topic: &Topic) {
        self.list.retain(|n| n.about != *about || n.topic != *topic);
    }

    /// Notices about a panel follow it to the key it has now; those about one
    /// that is gone end. `now` answers the new key for an old one.
    pub fn rekey(&mut self, now: impl Fn(&str) -> Option<String>) {
        self.list.retain_mut(|n| {
            let About::Host(key) = &mut n.about else {
                return true;
            };
            now(key).is_some_and(|new| {
                *key = new;
                true
            })
        });
    }

    #[must_use]
    pub fn all(&self) -> &[Notice] {
        &self.list
    }

    #[must_use]
    pub const fn dropped(&self) -> usize {
        self.dropped
    }

    /// The places in the list of the notices that `which` picks, the most
    /// serious first and then the newest.
    #[must_use]
    pub fn ranked(&self, which: impl Fn(&Notice) -> bool) -> Vec<usize> {
        let mut at: Vec<usize> = (0..self.list.len())
            .rev()
            .filter(|&i| which(&self.list[i]))
            .collect();
        at.sort_by_key(|&i| std::cmp::Reverse(self.list[i].level));
        at
    }

    /// The notices at these places were drawn to their end.
    pub fn mark_read(&mut self, places: &[usize]) {
        for &at in places {
            if let Some(notice) = self.list.get_mut(at) {
                notice.read = true;
            }
        }
    }

    /// The screen that showed them has closed: what was read ends.
    pub fn end_read(&mut self) {
        self.list.retain(|n| !n.read);
        // Read to the last one, and with it the row that counts the dropped.
        if self.list.is_empty() {
            self.dropped = 0;
        }
    }
}

#[cfg(test)]
#[path = "notices_tests.rs"]
mod tests;
