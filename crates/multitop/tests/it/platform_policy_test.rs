//! The platform policy over arch/width combinations no installed rustup target reaches
//! (`tests/test_target_platform.py` proves the compile error on real targets).

use multitop::platform::{support, Refusal, Support};

#[test]
fn windows_on_any_64_bit_arch_but_x86_64_and_aarch64_is_refused() {
    for arch in ["arm64ec", "riscv64", "x86"] {
        assert_eq!(
            support("windows", arch, 64),
            Support::Unsupported(Refusal::WindowsArch),
            "{arch}"
        );
    }
    assert_eq!(support("windows", "x86_64", 64), Support::BestEffort);
    assert_eq!(support("windows", "aarch64", 64), Support::BestEffort);
}

#[test]
fn any_width_but_64_is_refused_whatever_the_arch() {
    // x32 and ILP32 ABIs name a 64-bit arch with 32-bit pointers.
    for (os, arch, bits) in [
        ("linux", "x86_64", 32),
        ("linux", "aarch64", 32),
        ("macos", "aarch64", 32),
        ("windows", "x86_64", 32),
        ("linux", "arm", 32),
        ("unknown", "wasm32", 32),
        ("none", "msp430", 16),
    ] {
        assert_eq!(
            support(os, arch, bits),
            Support::Unsupported(Refusal::Not64Bit),
            "{os}/{arch}/{bits}"
        );
    }
}

#[test]
fn macos_builds_on_apple_silicon_only() {
    assert_eq!(support("macos", "aarch64", 64), Support::Supported);
    // "linux" and "macos" are the same length: the policy compares them byte by byte.
    assert_eq!(support("linux", "x86_64", 64), Support::Supported);
    assert_eq!(
        support("macos", "x86_64", 64),
        Support::Unsupported(Refusal::IntelMac)
    );
}
