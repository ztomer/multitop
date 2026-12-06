//! A `HOME` with no shell startup files, for every test that reaches the exec wrapper.
//!
//! The agent runs an upgrade command through `exec::script::wrap`, which boots
//! the operator's login shell and sources `~/.zshrc` (or `~/.bashrc`) so that an
//! alias in `upgrade_cmd` resolves. Under a test that keeps the developer's real
//! `HOME`, every one of those runs booted the developer's own dotfiles: measured
//! 2026-12-05 (EST.SPAWNMEASURE, eslogger), 102 runs of ~137 processes and 1.2 s
//! each -- starship, atuin, fzf, brew shellenv -- 13,986 of the 22,980 processes
//! of one coverage run, and every such test depending on what the developer
//! keeps in their rc files (MON.SPAWNLOGINSHELL).
//!
//! [`bare_home`] points this test process's `HOME` at an empty directory, once,
//! before the first run, so the wrapper finds no rc file and boots a bare shell;
//! every child the test spawns inherits it. The rc-sourcing path itself is held
//! by one contract test against a fixture rc (`crates/agent/tests/it/exec_rc_test.rs`).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Every startup file the wrapper's shells read from `HOME`, directly or by
/// being login and interactive shells. One present in the bare home is a test
/// that wrote one there, and it would put a real rc file back under every run.
pub const RC_FILES: &[&str] = &[
    ".zshenv",
    ".zprofile",
    ".zshrc",
    ".zlogin",
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".profile",
];

/// Set `HOME` for this whole test process to `<target_tmp>/bare-home` and return it.
///
/// `target_tmp` is the caller's `env!("CARGO_TARGET_TMPDIR")`: a directory cargo
/// keeps per target dir, so the home is one fixed path per build, made once and
/// reused, never a fresh directory left behind per run. Process-wide on purpose:
/// the wrapper reads `HOME` in a child of an in-process `exec::run` as well as
/// in a child of a spawned agent, and both inherit the process's environment.
/// Call it before the first spawn; the `OnceLock` makes later calls free.
///
/// # Panics
///
/// When the directory cannot be made, or holds one of [`RC_FILES`].
// reachability: test support by design; this crate is a dev-dependency only and links
// into no shipped binary (crates/testassert/Cargo.toml), so its callers are all tests.
pub fn bare_home(target_tmp: &str) -> &'static Path {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let home = Path::new(target_tmp).join("bare-home");
        let made = std::fs::create_dir_all(&home);
        assert!(
            made.is_ok(),
            "could not make the bare test HOME {}: {made:?}",
            home.display()
        );
        let planted: Vec<&str> = RC_FILES
            .iter()
            .copied()
            .filter(|f| home.join(f).exists())
            .collect();
        assert!(
            planted.is_empty(),
            "the bare test HOME {} holds shell startup files {planted:?}: a test wrote them there",
            home.display()
        );
        std::env::set_var("HOME", &home);
        home
    })
}

/// What [`rc_probe`] prints for each startup file it finds in `HOME`.
pub const PLANTED: &str = "planted:";
/// What [`rc_probe`] prints last, so a probe that never ran is not a clean one.
pub const CHECKED: &str = "rc-probe-checked";

/// A shell command that prints [`PLANTED`] and the name of every [`RC_FILES`]
/// entry present in `$HOME`, then [`CHECKED`]: run through the wrapper, it says
/// whether the shell the wrapper booted could have read a startup file.
// reachability: test support by design, as bare_home above: callers are tests only.
#[must_use]
pub fn rc_probe() -> String {
    let mut probe = String::new();
    for f in RC_FILES {
        let _ = write!(probe, "[ -e \"$HOME/{f}\" ] && echo {PLANTED}{f}; ");
    }
    probe.push_str("echo ");
    probe.push_str(CHECKED);
    probe
}
