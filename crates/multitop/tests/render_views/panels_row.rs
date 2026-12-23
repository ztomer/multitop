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
    edit(1, multitop::config::parse(CONFIG).unwrap().servers, term)
}

/// `--remote web-01,web-02`: no row is the file's.
pub fn remote_refused(term: (u16, u16)) -> App {
    let given = |host: &str| Server {
        host: host.into(),
        port: 22,
        ..Server::blank(Origin::CommandLine)
    };
    edit(0, vec![given("web-01"), given("web-02")], term)
}

fn edit(row: usize, rows: Vec<Server>, term: (u16, u16)) -> App {
    let mut app = App::new(rows);
    with_stats(&mut app, term);
    app.password_manager = Some(PasswordManager::new(row, false));
    multitop::passwords::handle_key(&mut app, KeyCode::Char('e'));
    app
}
