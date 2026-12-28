//! The modes that print and end, as the real program: that `main` hands each command line to its
//! own mode. What a mode does is tested in `src/headless_tests.rs`; here each one says what no
//! other says, so a mode wired to another's function is seen.
#![cfg(unix)]

use multitop::mcp::catalogue::Catalogue;
use multitop::ops::cache::{host_key, Cache, Raw, RawSnapshot};

/// What a run said, and the code it ended with.
#[derive(Debug, PartialEq, Eq)]
struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
}

/// The program, in a home of its own, over one host: this machine, whose `mcp_host` gives up
/// and whose last answer, already old, is kept beside the config.
fn multitop(args: &[&str]) -> Ran {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config.toml");
    // It reads what it is asked first: one that ends before that may break the pipe instead.
    let mcp = "read -r asked; echo 'planted: no mcp_host' >&2; exit 127";
    let text = format!("[[servers]]\nhost = \"localhost\"\nuser = \"me\"\nmcp = \"{mcp}\"\n");
    std::fs::write(&config, text).unwrap();
    let host = multitop::config::load(&config).unwrap().servers.remove(0);
    let kept = Cache::beside(&config);
    kept.write(&host_key(&host), &old_answer()).unwrap();
    // spawn-ok(SP3 subject=multitop): main's own choice of the mode, and its exit code, are the subject
    let ran = multitop_spawn::command(env!("CARGO_BIN_EXE_multitop"))
        .arg("--config")
        .arg(&config)
        .args(args)
        .env("HOME", home.path())
        .output()
        .unwrap();
    Ran {
        code: ran.status.code(),
        out: String::from_utf8(ran.stdout).unwrap(),
        err: String::from_utf8(ran.stderr).unwrap(),
    }
}

fn old_answer() -> RawSnapshot {
    let absent = || Raw::Absent("not on this host".into());
    RawSnapshot {
        server: ("planted_host".into(), "1.2.3".into()),
        at: 1_790_170_000,
        rule_every_s: 450,
        sampled_every_s: 450,
        catalogue: Catalogue::Listed { ttl_s: 3_600 },
        health: absent(),
        health_list: absent(),
        vpn: absent(),
        cron: absent(),
        containers: absent(),
        zfs: absent(),
        disk: absent(),
        facts: absent(),
        alerts: absent(),
        triage: absent(),
    }
}

#[test]
fn ops_frame_prints_the_kept_answer_and_succeeds() {
    let ran = multitop(&["--ops-frame", "localhost"]);
    assert_eq!((ran.code, ran.err.as_str()), (Some(0), ""), "{ran:?}");
    assert!(ran.out.contains("planted_host 1.2.3"), "{}", ran.out);
}

#[test]
fn ops_poll_asks_the_host_and_fails_when_it_does_not_answer() {
    let ran = multitop(&["--ops-poll"]);
    let want = Ran {
        code: Some(1),
        out: "localhost · failed: mcp_host closed the session: planted: no mcp_host\n".into(),
        err: String::new(),
    };
    assert_eq!(ran, want);
}

/// Refused before a token, a certificate or a port: nothing is left running.
#[test]
fn serve_refuses_an_address_that_is_none() {
    let ran = multitop(&["--serve", "nowhere:port"]);
    assert_eq!((ran.code, ran.out.as_str()), (Some(1), ""), "{ran:?}");
    let why = "[Error] Invalid --serve address 'nowhere:port': ";
    assert!(ran.err.starts_with(why), "{}", ran.err);
}
