//! The wrapper's rc-sourcing path, held against a fixture `HOME`.
//!
//! Every other exec test runs under `multitop_testassert::home::bare_home`, a
//! `HOME` with no startup file, so none boots the developer's dotfiles
//! (MON.SPAWNLOGINSHELL). That leaves the reason the wrapper boots a login,
//! interactive shell at all -- an operator's alias in `upgrade_cmd` resolves --
//! untested by them, so it is held here, once, against a one-line rc that
//! defines an alias, in a `HOME` of this test's own. The last test holds the
//! other half: an in-process run under the suite's bare `HOME` sees no rc file.
#![cfg(test)]

use multitop_agent::exec::run::{run, Request};
use multitop_agent::exec::script::wrap;
use multitop_agent::exec::{ExecFrame, Stream};
use multitop_agent::proto::{decode_packet, Payload};
use multitop_testassert::home;

/// The alias the fixture rc defines, and what it prints.
const ALIAS: &str = "mt_rc_fixture_alias";
const SAID: &str = "said-by-the-fixture-rc";

#[test]
fn an_alias_from_the_operators_rc_file_resolves() {
    let home = tempfile::tempdir().expect("a fixture HOME");
    let rc = format!("alias {ALIAS}='echo {SAID}'\n");
    // Both: the wrapper boots zsh where zsh and a zsh rc exist and bash
    // otherwise (a Linux host without zsh), and the alias must resolve in
    // whichever it picks.
    for name in [".zshrc", ".bashrc"] {
        std::fs::write(home.path().join(name), &rc).expect("the fixture rc");
    }
    let out = multitop_spawn::command("/bin/sh")
        .arg("-c")
        .arg(wrap(ALIAS, false).expect("no NUL in the alias"))
        .env("HOME", home.path())
        .output()
        .expect("the wrapper ran");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(SAID),
        "the alias from the fixture rc did not resolve; stdout {stdout:?}, stderr {:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "the wrapper exited {:?}", out.status);
}

/// The same command under a `HOME` with no rc file is not found: the alias above
/// resolved because of the rc, not because of anything else on this machine.
#[test]
fn without_the_rc_file_the_alias_is_not_there() {
    let home = tempfile::tempdir().expect("an empty HOME");
    let out = multitop_spawn::command("/bin/sh")
        .arg("-c")
        .arg(wrap(ALIAS, false).expect("no NUL in the alias"))
        .env("HOME", home.path())
        .output()
        .expect("the wrapper ran");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains(SAID),
        "resolved with no rc file: {stdout:?}"
    );
    assert!(!out.status.success(), "an unknown command succeeded");
}

/// What an in-process run wrote to stdout, under the suite's bare `HOME`.
fn stdout_of(command: &str) -> String {
    home::bare_home(env!("CARGO_TARGET_TMPDIR"));
    let req = Request {
        command,
        password: None,
        use_lock: false,
        cols: 80,
        rows: 24,
        host: "test-host",
        lock_path: None,
        alive_every: multitop_agent::exec::pump::ALIVE_EVERY,
    };
    let mut buf = Vec::new();
    run(&req, &mut buf);
    let (mut out, mut pos) = (Vec::new(), 0);
    while pos + 8 <= buf.len() {
        let end = pos + 8 + usize::from(u16::from_le_bytes([buf[pos + 6], buf[pos + 7]]));
        if let Some(Payload::Exec(ExecFrame::Out {
            stream: Stream::Stdout,
            bytes,
            ..
        })) = buf.get(pos..end).and_then(decode_packet)
        {
            out.extend_from_slice(&bytes);
        }
        pos = end;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The bare `HOME` reaches the shell an in-process run boots: it finds no
/// startup file. Under the developer's real `HOME` every run booted their
/// dotfiles, ~137 processes and 1.2 s a run (MON.SPAWNLOGINSHELL);
/// `bare_home_seam_test.rs` holds every route to the wrapper to `bare_home`.
#[test]
fn an_exec_run_under_the_suite_finds_no_rc_file() {
    let out = stdout_of(&home::rc_probe());
    assert!(
        out.contains(home::CHECKED),
        "the probe did not run: {out:?}"
    );
    assert!(
        !out.contains(home::PLANTED),
        "the run booted under a HOME with rc files: {out:?}"
    );
}

/// The process groups a run's shell and the child it forks are in, as `ps`
/// reports them: the probe prints its shell's group, then a child's.
fn groups_of(command: &str) -> Vec<String> {
    stdout_of(command)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_string)
        .collect()
}

/// The wrapped shell runs its command without job control (MON.SETPGIDFLAKE).
/// With job control on, `bash -i` and `zsh -i` fork every command into a group
/// of its own, and the forked child asks the kernel for it with
/// `setpgid(self, self)`. Under load on macOS that call came back `EPERM`, and
/// bash printed `bash: child setpgid (14976 to 14976): Operation not permitted`
/// on the operator's stderr (land run 01797156496827908000). A child left in its
/// shell's group makes no such call, so nothing can print it. Both shells: bash
/// is what the bare `HOME` boots; zsh is forced where it is installed.
#[test]
fn the_wrapped_shell_keeps_its_commands_in_its_own_process_group() {
    let probe = "ps -o pgid= -p $$; sh -c 'ps -o pgid= -p $$'";
    let bash = groups_of(probe);
    assert_eq!(bash.len(), 2, "the probe did not run: {bash:?}");
    assert_eq!(
        bash[0], bash[1],
        "bash -i moved its command into a process group of its own"
    );

    let wrapped = wrap(probe, false).expect("no NUL in the probe");
    let zsh_forced = wrapped.replacen(
        "command -v zsh >/dev/null 2>&1 && { [ -f ~/.zshrc ] || [ -f ~/.zprofile ] || [ -f ~/.zshenv ]; }",
        "command -v zsh >/dev/null 2>&1",
        1,
    );
    assert_ne!(
        zsh_forced, wrapped,
        "the zsh branch's test moved; follow it"
    );
    let zsh = groups_of(&format!(
        "/bin/sh -c {}",
        shlex::try_quote(&zsh_forced).expect("no NUL in the script")
    ));
    assert_eq!(zsh.len(), 2, "the probe did not run: {zsh:?}");
    assert_eq!(
        zsh[0], zsh[1],
        "zsh -i moved its command into a process group of its own"
    );
}
