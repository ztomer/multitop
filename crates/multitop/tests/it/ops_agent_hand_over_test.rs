//! `--ops-agent` hands over to the binary that replaced it, as the real program: `exec` ends the
//! process that calls it, so no test in this process can run that step.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Output;
use std::time::{Duration, SystemTime};

/// Run a copy of multitop as the agent, and replace that copy with `new` during its first pass:
/// the host it reads is this machine, and the command it runs there is the `mv`.
fn replaced_by(new: &str, mode: u32) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    let quoted = |p: &Path| format!("\\\"{}\\\"", p.display());
    // spawn-ok(SP3 subject=replaced_by): the program replacing itself by exec is the subject
    std::fs::copy(env!("CARGO_BIN_EXE_multitop"), at("multitop")).unwrap();
    std::fs::write(at("new"), new).unwrap();
    let next = std::fs::File::options()
        .write(true)
        .open(at("new"))
        .unwrap();
    next.set_permissions(PermissionsExt::from_mode(mode))
        .unwrap();
    // A build made in the same tick of the file system's clock would look unchanged.
    next.set_modified(SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    drop(next);
    let mv = format!("mv {} {}", quoted(&at("new")), quoted(&at("multitop")));
    let config = format!("[[servers]]\nhost = \"localhost\"\nuser = \"me\"\nmcp = \"{mv}\"\n");
    std::fs::write(at("config.toml"), config).unwrap();
    multitop_spawn::command(at("multitop"))
        .arg("--ops-agent")
        .arg("--config")
        .arg(at("config.toml"))
        .env("HOME", dir.path())
        .output()
        .unwrap()
}

#[test]
fn the_agent_becomes_the_binary_that_replaced_it() {
    let ran = replaced_by("#!/bin/sh\necho \"the new one, asked for $1\"\n", 0o755);
    let said = String::from_utf8_lossy(&ran.stdout);
    assert!(ran.status.success(), "{ran:?}");
    assert!(said.contains("localhost · "), "the first pass: {said}");
    let end = "the installed binary was replaced: this agent is now the new one\n\
               the new one, asked for --ops-agent\n";
    assert!(said.ends_with(end), "{said}");
}

#[test]
fn a_new_binary_that_cannot_run_ends_the_agent_with_the_reason() {
    let ran = replaced_by("not a program", 0o644);
    assert_eq!(ran.status.code(), Some(1), "{ran:?}");
    let why = String::from_utf8_lossy(&ran.stderr);
    assert!(
        why.contains("[Error] the new binary could not be run: Permission denied"),
        "{why}"
    );
}
