//! What the app says, and about whom ([`crate::notices`]).

use crate::app::App;
use crate::notices::{About, Level, Topic};

impl App {
    /// The one way a notice comes to be.
    pub fn say(&mut self, about: About, topic: Topic, level: Level, text: impl Into<String>) {
        self.notices
            .say((self.clock)(), about, topic, level, text.into());
    }

    /// Answer something asked for on the Settings screen.
    pub(crate) fn say_in_settings(&mut self, topic: Topic, level: Level, text: impl Into<String>) {
        self.say(About::Settings, topic, level, text);
    }

    /// Report on the vault, which is asked for on the Settings screen or, by the
    /// palette and `u`, in front of the panels: where the user is looking.
    pub(crate) fn say_of_vault(&mut self, topic: Topic, level: Level, text: impl Into<String>) {
        let about = if self.password_manager.is_some() {
            About::Settings
        } else {
            About::App
        };
        self.say(about, topic, level, text);
    }

    /// Say something about the host of one panel.
    pub fn say_of_host(&mut self, panel: usize, topic: Topic, level: Level, text: String) {
        let mut keys = crate::panel_keys::panel_keys(&self.panels);
        if panel < keys.len() {
            self.say(About::Host(keys.swap_remove(panel)), topic, level, text);
        }
    }

    /// The size to render a panel's frame for: what its host's notices leave of
    /// the pane. A frame for the whole pane lost its first rows to them, which
    /// are the processor's and the memory's.
    pub(super) fn pane_dims(&self, panel: usize, (cols, rows): (u16, u16)) -> (u16, u16) {
        let (width, height) = (usize::from(cols), usize::from(rows));
        let taken = crate::ui::notices::pane_rows(self, panel, height, width).len();
        (cols, rows - u16::try_from(taken).unwrap_or(0))
    }

    /// The places of the notices about this panel's host, the most serious first.
    #[must_use]
    pub fn host_notices(&self, panel: usize) -> Vec<usize> {
        let of_a_host = |n: &crate::notices::Notice| matches!(n.about, About::Host(_));
        // The keys are made for the whole list, on every frame: not for nothing.
        if !self.notices.all().iter().any(of_a_host) {
            return Vec::new();
        }
        let keys = crate::panel_keys::panel_keys(&self.panels);
        self.notices
            .ranked(|n| matches!(&n.about, About::Host(key) if Some(key) == keys.get(panel)))
    }
}
