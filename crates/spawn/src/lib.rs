//! Every process this workspace starts goes through here, by absolute path (MON.SPAWNPATHPROBE).
//!
//! `Command::new("ps")` hands a bare name to `posix_spawnp`, and on macOS that creates one
//! process for EVERY PATH entry it misses before the one holding the program: each is created,
//! fails its exec and exits. With /usr/bin at PATH entry 17 every `ps`, `pbcopy`, `plutil`,
//! `launchctl` cost 16 failed processes first; one coverage run made 4,384 of them from this
//! workspace's binaries and tests (eslogger, EST.SPAWNMEASURE). [`command`] walks PATH in
//! process instead -- a `stat` per entry, no process -- and spawns the absolute path, which is
//! `posix_spawn`: one process.
//!
//! The walk runs per call against the PATH the child will see, so a test that prepends a
//! directory of fakes to PATH, and a Linux host's own layout, still win. The policy:
//! - a program naming a path (holding `/`) is used as given;
//! - only the entries ahead of the first relative or empty one are searched: a relative entry
//!   means a different directory under the child's `current_dir`, so a name found only past
//!   one stays bare and std searches exactly as it always did;
//! - a name nothing holds stays bare, and fails the way it always failed;
//! - argv\[0\] stays the name the caller wrote, so `ps`, `pgrep -f` and multicall binaries see
//!   what they saw before.
//!
//! The workspace clippy.toml disallows `std::process::Command::new` and
//! `tokio::process::Command::new` everywhere but this crate (its own clippy.toml is the
//! exemption), so a new bare spawn is a clippy error, not a habit.

// Linked into multitop, whose full-screen view a printing macro would break or, once the terminal
// is gone, abort: see crates/multitop/src/lib.rs.
#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

use std::ffi::OsStr;
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

/// A `Command` for `program`, resolved against this process's PATH.
#[must_use]
pub fn command(program: impl AsRef<OsStr>) -> Command {
    command_in(program, std::env::var_os("PATH").as_deref())
}

/// A `Command` for `program` resolved against `path`: the PATH the child is given, when a
/// caller sets one with `.env("PATH", ..)` or `.env_clear()`.
#[must_use]
pub fn command_in(program: impl AsRef<OsStr>, path: Option<&OsStr>) -> Command {
    let program = program.as_ref();
    let resolved = resolve_in(program, path);
    // spawn-ok(SP1): the resolver itself; `resolved` is the absolute path `resolve_in` walked
    // PATH for by stat, bare only where no entry ahead of a relative one holds it.
    let cmd = Command::new(&resolved);
    // Windows has no argv[0] separate from the image path (MON.WINDOWS): the child sees the
    // resolved path, which is what a Windows program sees from CreateProcess anyway.
    #[cfg(unix)]
    let cmd = {
        let mut cmd = cmd;
        if resolved.as_os_str() != program {
            cmd.arg0(program);
        }
        cmd
    };
    cmd
}

/// [`command`] as a `tokio::process::Command`.
#[cfg(feature = "tokio")]
#[must_use]
pub fn tokio_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    tokio::process::Command::from(command(program))
}

/// `program`'s absolute path under this process's PATH (see the module doc for when it stays
/// as given).
#[must_use]
pub fn resolve(program: impl AsRef<OsStr>) -> PathBuf {
    resolve_in(program.as_ref(), std::env::var_os("PATH").as_deref())
}

/// `program`'s absolute path under `path`, or `program` itself when it names a path, `path`
/// is unset, or no entry ahead of the first relative one holds it.
#[cfg(unix)]
#[must_use]
pub fn resolve_in(program: &OsStr, path: Option<&OsStr>) -> PathBuf {
    let bare = PathBuf::from(program);
    if program.is_empty() || program.as_bytes().contains(&b'/') {
        return bare;
    }
    let Some(path) = path else {
        return bare;
    };
    // The entries ahead of the first relative or empty one, as a slice of PATH itself.
    let bytes = path.as_bytes();
    let end: usize = bytes
        .split(|b| *b == b':')
        .take_while(|dir| dir.first() == Some(&b'/'))
        .map(|dir| dir.len() + 1)
        .sum();
    if end == 0 {
        return bare;
    }
    let searched = OsStr::from_bytes(&bytes[..end - 1]);
    which::which_in(program, Some(searched), "/").unwrap_or(bare)
}

/// Windows (MON.WINDOWS, best effort, untested): `which` walks `path` with PATHEXT, so
/// `ssh` finds `ssh.exe`; a name nothing holds, or one naming a path, stays as given and std's
/// own `CreateProcess` search applies, exactly as a bare `Command::new` would.
#[cfg(windows)]
#[must_use]
pub fn resolve_in(program: &OsStr, path: Option<&OsStr>) -> PathBuf {
    let bare = PathBuf::from(program);
    if program.is_empty() || bare.components().count() > 1 {
        return bare;
    }
    let Some(path) = path else {
        return bare;
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    which::which_in(program, Some(path), cwd).unwrap_or(bare)
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::{command_in, resolve, resolve_in};
    use std::ffi::{OsStr, OsString};
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    fn tool(dir: &Path, name: &str, mode: u32) {
        std::fs::create_dir_all(dir).expect("mkdir");
        let p = dir.join(name);
        std::fs::write(&p, "#!/bin/sh\nexit 0\n").expect("write tool");
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).expect("chmod");
    }

    fn path_of(dirs: &[&Path]) -> OsString {
        std::env::join_paths(dirs).expect("join")
    }

    fn at(program: &str, path: &OsStr) -> PathBuf {
        resolve_in(OsStr::new(program), Some(path))
    }

    #[test]
    fn the_first_entry_holding_an_executable_wins() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let (a, b, c) = (
            tmp.path().join("a"),
            tmp.path().join("b"),
            tmp.path().join("c"),
        );
        std::fs::create_dir_all(&a).expect("mkdir");
        tool(&b, "probe", 0o755);
        tool(&c, "probe", 0o755);
        assert_eq!(at("probe", &path_of(&[&a, &b, &c])), b.join("probe"));
    }

    #[test]
    fn a_planted_fake_ahead_of_the_system_dir_wins() {
        let tmp = tempfile::tempdir().expect("tempdir");
        tool(tmp.path(), "ps", 0o755);
        let path = path_of(&[tmp.path(), Path::new("/bin"), Path::new("/usr/bin")]);
        assert_eq!(at("ps", &path), tmp.path().join("ps"));
    }

    #[test]
    fn a_non_executable_file_and_a_directory_are_skipped() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let (a, b, c) = (
            tmp.path().join("a"),
            tmp.path().join("b"),
            tmp.path().join("c"),
        );
        tool(&a, "probe", 0o644);
        std::fs::create_dir_all(b.join("probe")).expect("mkdir dir named like it");
        tool(&c, "probe", 0o755);
        assert_eq!(at("probe", &path_of(&[&a, &b, &c])), c.join("probe"));
    }

    #[test]
    fn a_relative_or_empty_entry_is_a_barrier() {
        let tmp = tempfile::tempdir().expect("tempdir");
        tool(tmp.path(), "probe", 0o755);
        let mut relative = OsString::from("rel:");
        relative.push(tmp.path());
        assert_eq!(at("probe", &relative), PathBuf::from("probe"));
        let mut empty = OsString::from(":");
        empty.push(tmp.path());
        assert_eq!(at("probe", &empty), PathBuf::from("probe"));
    }

    #[test]
    fn a_path_an_unknown_name_and_no_path_stay_as_given() {
        let tmp = tempfile::tempdir().expect("tempdir");
        tool(tmp.path(), "probe", 0o755);
        let path = path_of(&[tmp.path()]);
        assert_eq!(at("./probe", &path), PathBuf::from("./probe"));
        assert_eq!(at("/bin/sh", &path), PathBuf::from("/bin/sh"));
        assert_eq!(
            at("no-such-tool-anywhere", &path),
            PathBuf::from("no-such-tool-anywhere")
        );
        assert_eq!(
            resolve_in(OsStr::new("probe"), None),
            PathBuf::from("probe")
        );
    }

    #[test]
    fn argv0_stays_the_name_the_caller_wrote() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let script = tmp.path().join("show0");
        std::fs::write(&script, "#!/bin/sh\nprintf '%s' \"$0\"\n").expect("write");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let cmd = command_in("show0", Some(&path_of(&[tmp.path()])));
        assert_eq!(cmd.get_program(), script.as_os_str());
        // A `#!` script sees its own path as $0 whatever argv[0] was; the Command's record of
        // argv[0] is what the kernel is handed.
        let ps = command_in("ps", Some(OsStr::new("/bin:/usr/bin")));
        assert!(
            Path::new(ps.get_program()).is_absolute(),
            "{:?}",
            ps.get_program()
        );
        let out = command_in("sh", Some(OsStr::new("/bin:/usr/bin")))
            .args(["-c", "echo $0"])
            .output()
            .expect("sh runs");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "sh");
    }

    /// Names the workspace starts, none of them a shell builtin (`command -v kill` names the
    /// builtin, not a file).
    #[cfg(target_os = "macos")]
    const CONTRACT_NAMES: &[&str] = &[
        "sh",
        "ps",
        "env",
        "uname",
        "sleep",
        "plutil",
        "launchctl",
        "pbcopy",
        "sysctl",
    ];
    #[cfg(not(target_os = "macos"))]
    const CONTRACT_NAMES: &[&str] = &["sh", "ps", "env", "uname", "sleep"];

    /// The contract: under this process's PATH every name resolves to what `command -v` names.
    #[test]
    fn resolve_agrees_with_command_v() {
        for name in CONTRACT_NAMES {
            let out = command_in("sh", Some(OsStr::new("/bin:/usr/bin")))
                .args(["-c", &format!("command -v {name}")])
                .output()
                .expect("sh runs");
            let shell = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            assert_eq!(resolve(name), PathBuf::from(&shell), "{name}");
        }
    }
}
