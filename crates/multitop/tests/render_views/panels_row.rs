//! Settings with a row selected that is not a `[[servers]]` one, and Edit
//! pressed: the refusal, typed through the real key handler.

use super::{with_stats, App, PasswordManager};
use crossterm::event::KeyCode;
use multitop::config::{Origin, Server};

const CONFIG: &str = r#"
[[servers]]
host = "web-01"
user = "admin"
upgrade_cmd = "sudo apt update && sudo apt upgrade -y"

[[panels]]
host = "gpu-01"
user = "admin"
command = "nvidia-smi"
"#;

pub fn refused(term: (u16, u16)) -> App {
    press(
        'e',
        1,
        multitop::config::parse(CONFIG).unwrap().servers,
        term,
    )
}

/// `--remote web-01,web-02`: Delete is refused, and Edit opens on the password.
pub fn remote_password(term: (u16, u16)) -> App {
    let given = |host: &str| Server {
        host: host.into(),
        port: 22,
        ..Server::blank(Origin::CommandLine)
    };
    let mut app = press('d', 0, vec![given("web-01"), given("web-02")], term);
    for key in ['e', 's', 'e', 'c'] {
        multitop::passwords::handle_key(&mut app, KeyCode::Char(key));
    }
    app
}

fn press(key: char, row: usize, rows: Vec<Server>, term: (u16, u16)) -> App {
    let mut app = App::new(rows);
    with_stats(&mut app, term);
    app.password_manager = Some(PasswordManager::new(row, false));
    multitop::passwords::handle_key(&mut app, KeyCode::Char(key));
    app
}
