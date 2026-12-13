//! Which targets multitop builds for, as a compile error on every other one.
//!
//! House rule 3: macOS is Apple silicon only, Linux `x86_64` and `aarch64` stay, everything is
//! 64-bit. Owner ruling 1027 (2026-12-13, MON.WINDOWS) adds Windows as a BEST-EFFORT target,
//! and rulings 1041/1044 name its arches: `x86_64` and `aarch64`. Both build in CI and ship, but
//! nobody runs them before a release (README says so). 32-bit Windows stays unsupported.
//!
//! A compile error and not a runtime check, because Homebrew builds from source on the user's
//! machine: an unsupported target must fail where it is built. [`support`] is the one policy;
//! the assertions below turn each refusal into its own message. `tests/test_target_platform.py`
//! compiles this file alone for every named target, both directions.
//!
//! The file stands alone (no `crate::` paths) so that test can compile it by itself.

/// How multitop stands on a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    /// Builds. macOS `aarch64` and Linux `x86_64`/`aarch64` are tested before every release;
    /// other 64-bit targets the policy does not name (a BSD, Linux `riscv64`) build as they did
    /// before it, untested.
    Supported,
    /// Built in CI and shipped, never run before a release (Windows `x86_64` and `aarch64`).
    BestEffort,
    /// A compile error, for the reason named.
    Unsupported(Refusal),
}

/// Why a target is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Pointer width other than 64.
    Not64Bit,
    /// macOS on `x86_64`.
    IntelMac,
    /// Windows on a 64-bit arch other than `x86_64` and `aarch64` (`arm64ec`, say).
    WindowsArch,
}

/// The one pointer width multitop builds for (house rule 3: 64-bit only).
pub const POINTER_BITS: u32 = 64;

/// The policy for `os`/`arch` (`std::env::consts` spellings) at `pointer_width` bits.
#[must_use]
pub const fn support(os: &str, arch: &str, pointer_width: u32) -> Support {
    if pointer_width != POINTER_BITS {
        return Support::Unsupported(Refusal::Not64Bit);
    }
    if same(os, "macos") && !same(arch, "aarch64") {
        return Support::Unsupported(Refusal::IntelMac);
    }
    if same(os, "windows") {
        return if same(arch, "x86_64") || same(arch, "aarch64") {
            Support::BestEffort
        } else {
            Support::Unsupported(Refusal::WindowsArch)
        };
    }
    Support::Supported
}

/// This build's target under [`support`].
pub const TARGET: Support = support(std::env::consts::OS, std::env::consts::ARCH, usize::BITS);

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const _: () = assert!(
    !matches!(TARGET, Support::Unsupported(Refusal::Not64Bit)),
    "multitop is 64-bit only; 32-bit targets are not supported"
);
const _: () = assert!(
    !matches!(TARGET, Support::Unsupported(Refusal::IntelMac)),
    "multitop requires Apple Silicon on macOS; Intel Macs are not supported"
);
const _: () = assert!(
    !matches!(TARGET, Support::Unsupported(Refusal::WindowsArch)),
    "multitop builds for Windows x86_64 and aarch64 only (best effort, untested)"
);
