//! The master-password answer behind the vault prompt, binder seamed.

use super::{password_unlock, Binder};
use crate::app::Msg;

const MASTER: &str = "correct horse battery staple";

fn vault_in(dir: &tempfile::TempDir) -> multitop_vault::Vault {
    let vault = multitop_vault::Vault::new(crate::vault::config_for(dir.path().join("vault.bin")));
    vault.initialize(MASTER).expect("a vault on disk");
    vault
}

/// The bind took, the open did not: the reason says the bind took, so the
/// user is not left thinking nothing happened.
#[test]
fn an_open_failing_after_a_bind_says_the_bind_took() {
    let _g = crate::password_store::lock_for_test();
    crate::password_store::enable_mock_store();
    crate::password_store::clear_mock_store();
    let dir = tempfile::tempdir().expect("tempdir");
    let vault = vault_in(&dir);
    let took: Binder = |_, _| Ok(());

    let Msg::VaultUnlockFailed { error, epoch } = password_unlock(&vault, "wrong", 7, Some(took))
    else {
        panic!("a wrong password opened the vault");
    };
    assert_eq!(epoch, 7);
    assert!(
        error.starts_with("Biometric unlock enabled, but"),
        "{error}"
    );

    let Msg::VaultUnlockFailed { error, .. } = password_unlock(&vault, "wrong", 7, None) else {
        panic!("a wrong password opened the vault");
    };
    assert!(
        !error.contains("Biometric"),
        "a plain unlock claimed a bind: {error}"
    );
    assert!(matches!(
        password_unlock(&vault, MASTER, 7, Some(took)),
        Msg::VaultUnlocked { .. }
    ));
}
