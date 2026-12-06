//! `enclave.rs` explains how a changed biometric set is cured; that account
//! must name the real path, and the function it names must have a production
//! caller (MON.REBINDDEAD).
//!
//! The enclave cannot run in the suite, so the two halves are pinned at the
//! source: the explanation, and the call it points at.

const ENCLAVE: &str = include_str!("../../src/api/enclave.rs");
const HANDLER: &str = include_str!("../../../multitop/src/run/handle_key.rs");

/// The comment used to say `rebind_biometric` was "the only cure" and that "no
/// UI path reaches it". Both are false: an unlock repairs an orphaned wrapper
/// itself, and `vault biometric` reaches `rebind_biometric` to add one.
#[test]
fn enclave_does_not_claim_rebind_biometric_is_unreachable() {
    let src = ENCLAVE;
    assert!(
        !src.contains("no UI path reaches it"),
        "enclave.rs still says no UI path reaches `rebind_biometric`"
    );
    assert!(
        !src.contains("`rebind_biometric` is the only cure"),
        "enclave.rs still names `rebind_biometric` as the only cure for an orphaned wrapper"
    );
    assert!(
        src.contains("`vault biometric`"),
        "enclave.rs does not name the palette command that reaches `rebind_biometric`"
    );
}

/// A grep of the production sources finds a caller of `rebind_biometric`
/// outside tests: the `vault biometric` unlock path in the app.
#[test]
fn rebind_biometric_has_a_production_caller() {
    assert!(
        HANDLER.contains("multitop_vault::Vault::rebind_biometric"),
        "no production caller of Vault::rebind_biometric in the key handler"
    );
}
