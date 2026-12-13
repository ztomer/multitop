//! Tests for the keychain-use policy.

use crate::VaultConfig;

/// `VaultConfig::default()` is the one place a caller can avoid stating the
/// policy. It answers `true` on purpose: a test that slips through gets the
/// real keychain and is noticed immediately, whereas `false` would let
/// production quietly stop persisting the rollback counter.
#[test]
fn the_config_default_fails_loudly_rather_than_silently() {
    // keychain-safe: reads a field off a default config. Nothing is
    // constructed from it and nothing is opened.
    assert!(
        VaultConfig::default().use_os_keychain,
        "the default must be the fail-loud direction"
    );
}
