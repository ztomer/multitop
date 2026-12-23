//! Writing config.toml must not destroy what the user wrote around the values.
//!
//! Every writer used to round-trip through `toml::Table`, which rebuilds the
//! file from its parsed values. Comments and blank lines are not values, so they
//! vanished. Adding a server, deleting one, stripping a plaintext password, or
//! merely pressing a settings toggle was enough to strip a hand-written
//! config -- silently, and to a file the user maintains by hand.

// A test crate, said where clippy reads it: the restriction lints
// (`unwrap_used`, `expect_used`, `panic`) are policy for production code and
// exempt for test code (clippy.toml), and an integration test is test code
// through and through -- helpers included.
#![cfg(test)]

// Integration-test crate: helper fns outside #[test] are not covered by
// clippy.toml's test exemption, so the restriction lints are expected here.
use multitop::config::{save_servers, strip_plaintext_passwords, Server};

const ANNOTATED: &str = r#"# multitop configuration -- keep these notes.
theme = "Kare"
show_sparklines = false

# The media server. Reboots on Sundays.
[[servers]]
host = "192.168.0.33"
port = 22
user = "ztomer"
upgrade_cmd = "us;ud"

# Spare box; upgrade_cmd deliberately omitted.
[[servers]]
host = "192.168.0.90"
port = 22
user = "ztomer"
"#;

/// A fresh scratch config path; the `#[test]` callers unwrap (a helper is
/// outside clippy's test exemption).
fn scratch(tag: &str) -> std::io::Result<std::path::PathBuf> {
    let dir = std::env::temp_dir().join(format!("mt_cfg_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("config.toml"))
}

fn server(host: &str, cmd: Option<&str>) -> Server {
    Server {
        name: None,
        host: host.to_string(),
        port: 22,
        user: "ztomer".to_string(),
        upgrade_cmd: cmd.map(ToString::to_string),
        custom_command: None,
        mcp: None,
        origin: multitop::config::Origin::Servers,
    }
}

/// The rows on screen before the save: all of the file's.
fn annotated() -> Vec<Server> {
    multitop::config::parse(ANNOTATED).unwrap().servers
}

/// Written, a list without one would empty `[[servers]]`.
#[test]
fn a_list_with_no_servers_row_is_refused_and_the_file_kept() {
    let path = scratch("none").expect("a scratch dir");
    std::fs::write(&path, ANNOTATED).unwrap();
    let mut given = server("192.168.0.33", None);
    given.origin = multitop::config::Origin::CommandLine;

    let refused = save_servers(
        &path,
        &annotated(),
        &[given],
        &multitop::state::Durability::Sync,
    );

    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), ANNOTATED);
}

#[test]
fn saving_servers_keeps_comments_and_other_settings() {
    let path = scratch("save").expect("a scratch dir");
    std::fs::write(&path, ANNOTATED).unwrap();

    save_servers(
        &path,
        &annotated(),
        &[
            server("192.168.0.33", Some("us;ud")),
            server("192.168.0.90", None),
            server("192.168.0.158", Some("./update_sys.sh")),
        ],
        &multitop::state::Durability::Sync,
    )
    .unwrap();

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(
        after.contains("keep these notes"),
        "header comment lost:\n{after}"
    );
    assert!(
        after.contains("Reboots on Sundays"),
        "per-server comment lost:\n{after}"
    );
    assert!(
        after.contains("deliberately omitted"),
        "comment lost:\n{after}"
    );
    assert!(after.contains("theme = \"Kare\""), "theme lost:\n{after}");

    // And the edit itself took effect.
    let cfg = multitop::config::parse(&after).unwrap();
    assert_eq!(cfg.servers.len(), 3);
    assert_eq!(cfg.servers[2].host, "192.168.0.158");
    assert_eq!(cfg.servers[1].upgrade_cmd, None);

    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn removing_a_server_keeps_the_remaining_comments() {
    let path = scratch("remove").expect("a scratch dir");
    std::fs::write(&path, ANNOTATED).unwrap();

    save_servers(
        &path,
        &annotated(),
        &[server("192.168.0.90", None)],
        &multitop::state::Durability::Sync,
    )
    .unwrap();

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(
        after.contains("keep these notes"),
        "header comment lost:\n{after}"
    );
    let cfg = multitop::config::parse(&after).unwrap();
    assert_eq!(cfg.servers.len(), 1);
    assert_eq!(cfg.servers[0].host, "192.168.0.90");

    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn stripping_a_plaintext_password_keeps_comments() {
    let path = scratch("strip").expect("a scratch dir");
    let with_secret = ANNOTATED.replace(
        "upgrade_cmd = \"us;ud\"",
        "upgrade_cmd = \"us;ud\"\nsudo_password = \"hunter2\"",
    );
    std::fs::write(&path, &with_secret).unwrap();

    assert_eq!(
        strip_plaintext_passwords(&path, &multitop::state::Durability::Sync).unwrap(),
        1
    );

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(
        !after.contains("hunter2"),
        "the secret must be gone:\n{after}"
    );
    assert!(
        !after.contains("sudo_password"),
        "the key must be gone:\n{after}"
    );
    assert!(after.contains("keep these notes"), "comment lost:\n{after}");
    assert!(
        after.contains("Reboots on Sundays"),
        "comment lost:\n{after}"
    );

    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// Cycling the theme must not strip the config file.
///
/// `save_banner_style`, the function immediately below `save_theme`, carries a
/// doc comment saying exactly this: "Round-tripping through `toml::Table`
/// rebuilds the file from its values, so every comment and blank line the user
/// wrote disappears -- and this runs on a keystroke, which means one press of a
/// display toggle was enough to strip a hand-written config."
///
/// It was fixed there and not here. `save_theme` does the identical job on the
/// identical file, reached by a different keystroke (`t`), and still parsed to
/// `toml::Table` and re-serialised.
#[test]
fn cycling_the_theme_keeps_the_users_comments() {
    let dir = std::env::temp_dir().join(format!("multitop_theme_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("config.toml");
    let original = r#"# multitop configuration
# Keep this file readable: it is edited by hand.

theme = "kare"

# The production box. Do not remove.
[[servers]]
host = "web-01"
port = 22
user = "deploy"
"#;
    std::fs::write(&path, original).unwrap();

    multitop::config::save_theme(&path, "dracula", &multitop::state::Durability::Sync);

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(
        after.contains("dracula"),
        "the theme must actually be saved: {after}"
    );
    assert!(
        after.contains("# multitop configuration"),
        "the header comment must survive a keystroke: {after}"
    );
    assert!(
        after.contains("# The production box. Do not remove."),
        "and so must the comment the user attached to a server: {after}"
    );
    assert!(
        after.contains("edited by hand"),
        "every comment, not just the first: {after}"
    );
}

/// Writing the config must never be able to truncate it.
///
/// `state.rs` grew `write_atomic` because a truncating write does not merely
/// fail to record the new value, it destroys the old one -- and then the config
/// writers, which run on a *keystroke* and target the file the user maintains by
/// hand, kept using `std::fs::write`. That is strictly the worse of the two
/// files to lose.
///
/// Checked by the observable consequence: a failed write leaves the previous
/// contents intact, and leaves no scratch file behind.
#[test]
fn a_config_write_that_fails_leaves_the_old_file_intact() {
    let dir = std::env::temp_dir().join(format!("multitop_atomic_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("config.toml");
    let original = "# hand written\ntheme = \"kare\"\n\n[[servers]]\nhost = \"web-01\"\nport = 22\nuser = \"deploy\"\n";
    std::fs::write(&path, original).unwrap();

    // Make the directory read-only so the temporary file cannot be created.
    let mut perms = std::fs::metadata(&dir).unwrap().permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        perms.set_mode(0o500);
    }
    std::fs::set_permissions(&dir, perms).unwrap();

    multitop::config::save_theme(&path, "dracula", &multitop::state::Durability::Sync);

    // Put it back before asserting, so a failure cannot leave an unwritable dir.
    let mut perms = std::fs::metadata(&dir).unwrap().permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        perms.set_mode(0o700);
    }
    std::fs::set_permissions(&dir, perms).unwrap();

    let after = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        after, original,
        "a write that could not happen must leave the config exactly as it was"
    );
    let strays: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "config.toml")
        .collect();
    assert!(
        strays.is_empty(),
        "no scratch file may be left behind: {strays:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Read as empty, a file that is not text would be replaced by the list alone.
#[test]
fn a_file_that_cannot_be_read_is_not_replaced() {
    let path = scratch("unread").expect("a scratch dir");
    let bytes = [ANNOTATED.as_bytes(), b"# caf\xe9\n"].concat();
    std::fs::write(&path, &bytes).unwrap();

    let refused = save_servers(
        &path,
        &annotated(),
        &annotated(),
        &multitop::state::Durability::Sync,
    );

    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

/// Both spellings of the list load, so a save may lose an entry of neither.
#[test]
fn an_inline_list_keeps_the_entries_that_are_not_shown() {
    let path = scratch("inline").expect("a scratch dir");
    let text =
        "servers = [{ host = \"a\" }, { host = \"b\", room = \"attic\" }, { host = \"c\" }]\n";
    std::fs::write(&path, text).unwrap();
    let rows = multitop::config::parse(text).unwrap().servers;
    let shown = [rows[0].clone(), rows[2].clone()];

    save_servers(
        &path,
        &shown,
        &shown[1..],
        &multitop::state::Durability::Sync,
    )
    .unwrap();

    let after = std::fs::read_to_string(&path).unwrap();
    let hosts: Vec<String> = multitop::config::parse(&after)
        .unwrap()
        .servers
        .into_iter()
        .map(|s| s.host)
        .collect();
    assert_eq!(hosts, ["b", "c"], "{after}");
    assert!(after.contains("attic"), "{after}");

    std::fs::write(&path, "servers = \"a\"\n").unwrap();
    let refused = save_servers(&path, &[], &shown, &multitop::state::Durability::Sync);
    assert!(refused.is_err(), "{refused:?}");
}
