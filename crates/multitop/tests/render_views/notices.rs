//! What the app has to say, where it is said (MON.READINGS).

use super::{base, App, PasswordManager};
use multitop::notices::{About, Level, Topic};

const NOT_SAVED: &str = "could not save upgrade state (Permission denied) -- an interrupted run \
                         will not be detectable after a restart.";

/// Five matters, one of each kind of level and more.
fn five() -> [(Topic, Level, &'static str); 5] {
    [
        (
            Topic::Interval,
            Level::Warning,
            "config: interval_s = 0.5 starts this command up to 120 times a minute.",
        ),
        (
            Topic::StateLoad,
            Level::Error,
            "The state file could not be parsed; a fresh one was started.",
        ),
        (Topic::StateSave, Level::Error, NOT_SAVED),
        (
            Topic::Vault,
            Level::Information,
            "Vault created. Sudo passwords are now stored encrypted; unlock with Touch ID.",
        ),
        (
            Topic::MasterPassword,
            Level::Information,
            "Biometric unlock enabled for this vault.",
        ),
    ]
}

/// The frames as the event loop draws them: rendered again for what is left.
fn settled(mut app: App, (width, height): (u16, u16)) -> App {
    let size = ratatui::layout::Size { width, height };
    let left = ratatui::layout::Size {
        width,
        height: height - multitop::ui::strip_rows(&app, size),
    };
    let dims = multitop::ui::agent_dims(left, app.visible_panes());
    for i in 0..app.panels.len() {
        let spread = f64::from(u8::try_from(i).unwrap_or(0));
        let snap = super::snapshot(&app.panels[i].server.host, spread.mul_add(31.0, 23.0));
        app.panels[i].last_monitor = Some(multitop_agent::proto::Payload::Monitor(snap));
    }
    app.rerender_all(dims);
    app
}

/// A warning about the app, and a frame that came after it.
pub fn app_after_a_frame(t: (u16, u16)) -> App {
    let mut app = base(2, t);
    app.say(
        About::App,
        Topic::HistoryLines,
        Level::Warning,
        "config: upgrade_history_lines = 0 would leave the Upgrade pane \
         with nothing to show; using 50 instead.",
    );
    settled(app, t)
}

/// One notice about the app, three hosts.
pub fn app_with_three_hosts(t: (u16, u16)) -> App {
    let mut app = base(3, t);
    app.say(About::App, Topic::StateSave, Level::Error, NOT_SAVED);
    settled(app, t)
}

/// Five notices about one host of two.
pub fn five_about_one_host(t: (u16, u16)) -> App {
    let mut app = base(2, t);
    for (topic, level, text) in five() {
        app.say_of_host(0, topic, level, text.to_string());
    }
    settled(app, t)
}

/// The same with one about the app, and the list behind `N` open.
pub fn list(t: (u16, u16)) -> App {
    let mut app = five_about_one_host(t);
    app.say(About::App, Topic::StateSave, Level::Error, NOT_SAVED);
    app.overlay = multitop::app::Overlay::Notices { top: 0 };
    settled(app, t)
}

/// The password screen after an edit that saved the list, stopped an upgrade
/// for it and could not save the password.
pub fn settings_two_results(t: (u16, u16)) -> App {
    let mut app = base(2, t);
    app.password_manager = Some(PasswordManager::new(0, false));
    app.say(
        About::Settings,
        Topic::ServerList,
        Level::Warning,
        "Server configuration saved. The upgrade on web-01 was interrupted -- if it had started \
         installing, remove ~/.multitop-upgrade.lock on that host before the next run.",
    );
    app.say(
        About::Settings,
        Topic::SavedPassword("web-01".into()),
        Level::Error,
        "Password kept for this session; save failed: the credential store is locked",
    );
    app
}
