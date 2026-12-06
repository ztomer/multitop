//! The agents are embedded from `OUT_DIR`, never from the tree's target/
//! (MON.AGENTBUILDFRESH).
//!
//! `build.rs` finds or builds each Linux agent under target/agent-build and
//! generates `agents.rs`. Until 2026-12-02 that file named the agent by its
//! target/ path, so rustc read the binary a step after the build script had
//! checked it: when target/agent-build was gone by then, a fresh lane's first
//! commit hook failed with a bare "couldn't read" that a retry cleared. The
//! script now copies the bytes it checked into `OUT_DIR` and embeds that copy.

/// The generated file itself, as rustc compiled it into this package.
const AGENTS_RS: &str = include_str!(concat!(env!("OUT_DIR"), "/agents.rs"));

/// Every `include_bytes!` in the generated file names `OUT_DIR`.
#[test]
fn every_embedded_agent_is_read_from_out_dir() {
    let embeds: Vec<&str> = AGENTS_RS
        .lines()
        .filter(|l| l.contains("include_bytes!"))
        .collect();
    for line in &embeds {
        assert!(
            line.contains(r#"include_bytes!(concat!(env!("OUT_DIR"), "/agent-"#),
            "an agent is embedded from outside OUT_DIR, which can vanish before rustc reads it: {line}"
        );
    }
}

/// A slot with no agent is `None`, and a slot with one names the copy for its
/// own triple, so the two architectures can never embed each other's bytes.
#[test]
fn each_slot_names_its_own_triple() {
    for (ident, triple) in [
        ("X86_64", "x86_64-unknown-linux-musl"),
        ("AARCH64", "aarch64-unknown-linux-musl"),
    ] {
        let decl = format!("pub static AGENT_{ident}: Option<&[u8]> = ");
        let line = AGENTS_RS
            .lines()
            .find(|l| l.starts_with(&decl))
            .unwrap_or_else(|| panic!("agents.rs declares no AGENT_{ident}:\n{AGENTS_RS}"));
        let rest = &line[decl.len()..];
        assert!(
            rest == "None;" || rest.contains(&format!("\"/agent-{triple}\"")),
            "AGENT_{ident} embeds something other than its own {triple} copy: {line}"
        );
    }
}
