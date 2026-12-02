//! Embed the prebuilt Linux agent binaries.
//!
//! Paths come from:
//! 1. `MULTITOP_AGENT_X86_64` / `MULTITOP_AGENT_AARCH64`, which `build.sh` sets
//!    after cross-compiling.
//! 2. Auto-compilation with `cargo zigbuild` if toolchains are available:
//!    cargo decides whether the agent is current, so it is never stale.
//! 3. Without that toolchain, candidate target directories (`CARGO_TARGET_DIR`,
//!    then the workspace's `target/`, `target/docker`, `target/agent-build`)
//!    where cross-compiled binaries reside. Only roots this checkout owns: a
//!    host-wide cache was a root until 2026-09-21, and an agent left there by
//!    an earlier build would have been embedded -- exactly the stale binary
//!    `tools/check_agent_version.py` exists to refuse.
//!
//! When an agent binary is not found and cannot be built, the corresponding slot is `None`
//! and the binary still builds — you just cannot monitor a host of that architecture,
//! and the panel says so.

// A build script's `expect()` IS its error reporting: a failed expectation
// fails the build with the message, which is the behaviour wanted.

use std::fmt::Write;
use std::path::{Path, PathBuf};

/// FNV-1a. The hash keys the remote cache filename; it needs to change when
/// the bytes change, nothing more.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn try_auto_build(target_triple: &str, workspace_root: &Path) -> Option<PathBuf> {
    let out_target_dir = workspace_root.join("target").join("agent-build");
    let has_zigbuild = std::process::Command::new("cargo-zigbuild")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());

    if has_zigbuild {
        let status = std::process::Command::new("cargo")
            .args([
                "zigbuild",
                "-p",
                "multitop-agent",
                "--target",
                target_triple,
                "--release",
                "--target-dir",
            ])
            .arg(&out_target_dir)
            // Its OWN build-dir. The host config keys build-dir by workspace path
            // (~/.cargo/build/<hash>), so a nested cargo for this same workspace
            // resolves the very `release/.cargo-build-lock` the outer `cargo build
            // --release` holds while it runs this script: both block at 0% CPU,
            // forever (found 2026-10-18 by a pre-push in a fresh worktree, where
            // no earlier step had left an agent to find). The environment
            // outranks every config file.
            .env("CARGO_BUILD_BUILD_DIR", out_target_dir.join("build-dir"))
            // The agent's bytes are the same whoever builds multitop: the outer
            // cargo's compiler settings (clippy's driver, coverage's
            // instrumentation flags, its target dir) are its own and must not
            // reach this build, or the release embeds an agent no plain build
            // would produce.
            .env_remove("RUSTC_WORKSPACE_WRAPPER")
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("CARGO_INCREMENTAL")
            .env_remove("LLVM_PROFILE_FILE")
            .current_dir(workspace_root)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();

        if let Ok(s) = status {
            if s.success() {
                let bin = out_target_dir
                    .join(target_triple)
                    .join("release")
                    .join("multitop-agent");
                if bin.is_file() {
                    return Some(bin);
                }
            }
        }
    }
    None
}

fn find_agent_binary(
    var: &str,
    target_triple: &str,
    out_dir: &Path,
    manifest_dir: &Path,
) -> Option<PathBuf> {
    // 1. Check explicit environment variable
    let explicit = std::env::var(var).unwrap_or_default();
    if !explicit.is_empty() {
        let p = PathBuf::from(&explicit);
        if p.is_file() {
            return Some(p);
        }
    }

    // 2. Build it: cargo decides whether the agent is current, a no-op when it
    // is. Discovery came first until 2026-11-29, and a discovered binary is
    // whatever an earlier build left: goh's kept push tree embedded agents from
    // 11-22 into a release built on 11-29 from changed agent sources, with the
    // version string unchanged so the gate below could not see it, and
    // `tools/installed_freshness.py` refused the push (MON.PUSHRED1120).
    if let Some(p) = try_auto_build(target_triple, manifest_dir_workspace(manifest_dir)) {
        return Some(p);
    }

    // 3. No toolchain to build with: discover from candidate target roots
    let mut roots: Vec<PathBuf> = Vec::new();

    // Climb up from OUT_DIR (e.g. <target_dir>/[<triple>/]<profile>/build/<multitop-hash>/out)
    let mut curr = out_dir;
    for _ in 0..6 {
        if let Some(parent) = curr.parent() {
            roots.push(parent.to_path_buf());
            curr = parent;
        }
    }

    // CARGO_TARGET_DIR env var
    if let Ok(target_dir) = std::env::var("CARGO_TARGET_DIR") {
        if !target_dir.is_empty() {
            roots.push(PathBuf::from(target_dir));
        }
    }

    let workspace_root = manifest_dir_workspace(manifest_dir);

    // Project target dirs
    roots.push(workspace_root.join("target"));
    roots.push(workspace_root.join("target").join("docker"));
    roots.push(workspace_root.join("target").join("agent-build"));

    for root in &roots {
        for profile in ["release", "debug"] {
            let p = root
                .join(target_triple)
                .join(profile)
                .join("multitop-agent");
            if p.is_file() {
                return Some(p);
            }
        }
    }

    None
}

/// The workspace root: `crates/multitop`'s grandparent.
fn manifest_dir_workspace(manifest_dir: &Path) -> &Path {
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or(manifest_dir)
}

/// A build script reports failure by returning it: cargo prints the error
/// and stops, which is what an `expect` did with less to read.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = std::env::var("OUT_DIR")?;
    let out_path = PathBuf::from(&out_dir);
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")?;
    let manifest_path = PathBuf::from(&manifest_dir);
    let workspace_root = manifest_path
        .parent()
        .and_then(Path::parent)
        .unwrap_or(&manifest_path);

    println!(
        "cargo:rerun-if-changed={}",
        workspace_root
            .join("crates")
            .join("agent")
            .join("src")
            .display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        workspace_root
            .join("crates")
            .join("agent")
            .join("Cargo.toml")
            .display()
    );

    let mut src = String::new();

    // Workspace version that must be inside the agent binary.
    // `CARGO_PKG_VERSION` is the `multitop` crate's version, which is the
    // workspace version. An agent built from an older checkout still contains
    // the old version string, so embedding it would make every Hello mismatch
    // and loop forever uploading the same stale bytes.
    let ws_version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let profile = std::env::var("PROFILE").unwrap_or_default();

    for (var, ident, triple) in [
        (
            "MULTITOP_AGENT_X86_64",
            "X86_64",
            "x86_64-unknown-linux-musl",
        ),
        (
            "MULTITOP_AGENT_AARCH64",
            "AARCH64",
            "aarch64-unknown-linux-musl",
        ),
    ] {
        println!("cargo:rerun-if-env-changed={var}");
        if let Some(path) = find_agent_binary(var, triple, &out_path, &manifest_path) {
            let path_str = path.display().to_string();
            println!("cargo:rerun-if-changed={path_str}");
            let bytes = std::fs::read(&path)?;
            // Hard gate: a release binary must embed an agent built from this
            // same checkout. A stale agent (e.g. 0.44.0 bytes inside a 0.44.1
            // build) makes Hello `0.44.0 vs 0.44.1` and the `replace_agent`
            // loop uploads the same stale bytes forever.
            if !ws_version.is_empty()
                && !bytes
                    .windows(ws_version.len())
                    .any(|w| w == ws_version.as_bytes())
            {
                let msg = format!(
                    "agent {triple} version mismatch: workspace {ws_version} not found in binary at {} — rebuild with ./build.sh",
                    path.display()
                );
                if profile == "release" {
                    return Err(msg.into());
                }
                println!("cargo:warning={msg}");
            }
            // The bytes embedded are the bytes checked above, copied into OUT_DIR:
            // rustc reads them there, never at `path`. A path in the tree's
            // target/ was read by rustc a step after this script, and whatever
            // removed target/agent-build in between (a fresh lane's first commit
            // hook, 2026-12-02) failed the build with a bare "couldn't read" that
            // a retry cleared (MON.AGENTBUILDFRESH). OUT_DIR is cargo's own,
            // written here, so the window is gone.
            let embedded = format!("agent-{triple}");
            std::fs::write(out_path.join(&embedded), &bytes)?;
            write!(
                src,
                "pub static AGENT_{ident}: Option<&[u8]> = Some(include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{embedded}\")));\n\
                 pub static HASH_{ident}: &str = \"{:016x}\";\n\
                 pub static VERSION_{ident}: &str = \"{ws_version}\";\n",
                fnv1a(&bytes)
            )?;
        } else {
            // An agent an earlier run copied in is not embedded now: drop it,
            // so OUT_DIR holds only what agents.rs names.
            match std::fs::remove_file(out_path.join(format!("agent-{triple}"))) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
            // Release builds must have an agent; debug can run local-only.
            if profile == "release" {
                println!(
                    "cargo:warning=No {triple} agent found for release build — local-only, no remote monitoring (rebuild with ./build.sh to include it)"
                );
            }
            write!(
                src,
                "pub static AGENT_{ident}: Option<&[u8]> = None;\n\
                 pub static HASH_{ident}: &str = \"missing\";\n\
                 pub static VERSION_{ident}: &str = \"missing\";\n"
            )?;
        }
    }

    std::fs::write(out_path.join("agents.rs"), src)?;
    Ok(())
}
