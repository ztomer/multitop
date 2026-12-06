//! Every agent test that reaches the exec wrapper runs it under a bare `HOME`.
//!
//! The wrapper boots a login, interactive shell and sources the rc files in
//! `HOME`; a test that reaches it with the developer's real `HOME` boots their
//! dotfiles on every run (~137 processes and 1.2 s a run, measured; 60.9% of a
//! coverage run's processes before MON.SPAWNLOGINSHELL) and depends on them.
//! `multitop_testassert::home::bare_home` is the remedy; this walks `tests/`,
//! subdirectories included,
//! and names every file that reaches the wrapper -- `exec::run`'s `run`
//! in process, or the agent binary's `exec` mode -- without calling it. The
//! needles are assembled with `concat!` so this file's own source holds none.
//! `exec_rc_test.rs` runs the wrapper's script directly with a fixture `HOME`
//! per child, which is the rc path's own contract, and is not a route here.
#![cfg(test)]

use std::fs;
use std::path::Path;

/// In-process: `use multitop_agent::exec::run::{run, ...}`.
const IN_PROCESS: &str = concat!("run::{", "run");
/// Out of process: the agent binary started in its `exec` mode.
const AGENT_BIN: &str = concat!("CARGO_BIN_EXE_", "multitop-agent");
const EXEC_MODE: &str = concat!(".arg(\"", "exec\")");
const REMEDY: &str = concat!("bare_", "home(");

fn reaches_the_wrapper(text: &str) -> bool {
    text.contains(IN_PROCESS) || (text.contains(AGENT_BIN) && text.contains(EXEC_MODE))
}

/// Every `.rs` under `dir`, at any depth: the folded `tests/it/` binary holds
/// its tests in subdirectories (MON.SPAWNTESTBINS).
fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).expect("a test directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_test_reaching_the_wrapper_has_a_bare_home() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = Vec::new();
    rs_files(&dir, &mut files);
    assert!(
        files.iter().any(|p| p.ends_with("exec_serve_test.rs")),
        "the walk missed a file that reaches the wrapper -- a gate over nothing passes: {files:?}"
    );
    let mut missing = Vec::new();
    for path in files {
        let text = fs::read_to_string(&path).expect("a test source");
        if reaches_the_wrapper(&text) && !text.contains(REMEDY) {
            missing.push(
                path.strip_prefix(&dir)
                    .expect("under tests/")
                    .display()
                    .to_string(),
            );
        }
    }
    assert!(
        missing.is_empty(),
        "these tests reach the exec wrapper under the real HOME; call \
         multitop_testassert::home::bare_home(env!(\"CARGO_TARGET_TMPDIR\")) \
         before the first run: {missing:?}"
    );
}

/// The needles find what they are for: the guard above is only as good as these.
#[test]
fn the_needles_find_both_routes_to_the_wrapper() {
    let in_process = format!("use multitop_agent::exec::{IN_PROCESS}, Request}};");
    let out_of_process = format!("Command::new(env!(\"{AGENT_BIN}\"))\n        {EXEC_MODE}");
    assert!(reaches_the_wrapper(&in_process));
    assert!(reaches_the_wrapper(&out_of_process));
    assert!(!reaches_the_wrapper("Command::new(\"true\")"));
}
