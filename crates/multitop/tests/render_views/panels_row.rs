//! Settings with a `[[panels]]` row selected and Edit pressed: the refusal,
//! typed through the real key handler.

use super::{with_stats, App, PasswordManager};
use crossterm::event::KeyCode;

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
    let mut app = App::new(multitop::config::parse(CONFIG).unwrap().servers);
    with_stats(&mut app, term);
    app.password_manager = Some(PasswordManager::new(1, false));
    multitop::passwords::handle_key(&mut app, KeyCode::Char('e'));
    app
}
