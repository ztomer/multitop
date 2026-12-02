// A test crate: the restriction lints are policy for production code and
// exempt for test code (clippy.toml).
#![cfg(test)]

//! The Hello handshake's replacement decision and the reason it gives, for
//! each way a remote agent can differ from the local build.

use multitop_agent::proto::{Hello, PROTO_MIN_VERSION, PROTO_VERSION};

fn hello(version: &str, proto: u8, min: u8) -> Hello {
    Hello {
        agent_version: version.to_string(),
        proto_version: proto,
        min_proto_version: min,
    }
}

#[test]
fn an_older_remote_is_replaced_and_a_newer_one_never_downgraded() {
    let older = Hello::new("0.42.9".into());
    assert!(older.needs_replacement("0.43.0"));
    assert_eq!(
        older.mismatch_reason("0.43.0"),
        "remote 0.42.9 vs local 0.43.0"
    );
    let newer = Hello::new("0.44.0-rc1".into());
    assert!(!newer.needs_replacement("0.43.0"));
    assert_eq!(
        newer.mismatch_reason("0.43.0"),
        "remote 0.44.0-rc1 newer than local 0.43.0 — update local"
    );
    assert_eq!(Hello::new("0.43.0".into()).mismatch_reason("0.43.0"), "");
}

#[test]
fn versions_that_do_not_parse_are_replaced_to_converge() {
    // Four parts is not a version; neither is a word.
    let four = Hello::new("0.43.0.1".into());
    assert!(four.is_valid());
    assert!(four.needs_replacement("0.43.0"));
    assert_eq!(
        four.mismatch_reason("0.43.0"),
        "remote 0.43.0.1 vs local 0.43.0"
    );
    assert!(Hello::new("dev".into()).needs_replacement("0.43.0"));
}

#[test]
fn an_invalid_hello_is_replaced_and_says_what_it_carried() {
    let bad = hello("0.43.0", 0, 0);
    assert!(bad.needs_replacement("0.43.0"));
    assert_eq!(
        bad.mismatch_reason("0.43.0"),
        "invalid Hello (agent_version=\"0.43.0\" proto=0 min=0)"
    );
}

#[test]
fn an_incompatible_proto_is_replaced_and_names_both_ranges() {
    let ahead = PROTO_VERSION + 2;
    let far = hello("0.43.0", ahead, ahead);
    assert!(far.is_valid());
    assert!(!far.is_compatible());
    assert!(far.needs_replacement("0.43.0"));
    assert_eq!(
        far.mismatch_reason("0.43.0"),
        format!(
            "incompatible proto remote {ahead} (min {ahead}) vs local {PROTO_VERSION} (min {PROTO_MIN_VERSION})"
        )
    );
}
