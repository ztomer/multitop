//! What the Settings screen says of a password written to, or taken out of, the
//! two stores it lives in.

use crate::notices::Level;

/// What to say of a password taken out of the credential store and the vault.
pub fn password_removed(result: &Result<(), String>, vault_error: Option<&str>) -> (Level, String) {
    match (result, vault_error) {
        (Ok(()), None) => (
            Level::Information,
            "Saved password removed; this host now has none.".to_string(),
        ),
        // Named separately, because a password still in the vault is
        // a password that will come back, and the user has to know
        // that rather than believe it is gone.
        (Ok(()), Some(e)) => (
            Level::Error,
            format!(
                "Removed from the credential store, but NOT from the vault: {e}. \
                 It will be used again until the vault entry is removed."
            ),
        ),
        (Err(error), _) => (
            Level::Error,
            format!("Could not remove saved password: {error}"),
        ),
    }
}

/// What to say of a password written to the credential store and the vault.
pub fn password_saved(result: &Result<(), String>, vault_error: Option<&str>) -> (Level, String) {
    match (result, vault_error) {
        (Ok(()), None) => (
            Level::Information,
            "Password saved securely in system credential store.".to_string(),
        ),
        (Ok(()), Some(e)) => (
            Level::Error,
            format!("Saved to the credential store, but NOT to the vault: {e}"),
        ),
        (Err(error), _) => (
            Level::Error,
            format!("Password kept for this session; save failed: {error}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only both stores together are a success. One that kept, or did not get,
    /// the password is an error, and the text names it.
    #[test]
    fn a_store_that_failed_is_an_error_and_is_named() {
        let (done, failed) = (Ok(()), Err("locked".to_string()));
        for (what, (level, text), want, names) in [
            (
                "both",
                password_saved(&done, None),
                Level::Information,
                "saved",
            ),
            (
                "vault",
                password_saved(&done, Some("full")),
                Level::Error,
                "NOT to the vault: full",
            ),
            (
                "neither",
                password_saved(&failed, None),
                Level::Error,
                "for this session; save failed: locked",
            ),
            (
                "both",
                password_removed(&done, None),
                Level::Information,
                "now has none",
            ),
            (
                "vault",
                password_removed(&done, Some("full")),
                Level::Error,
                "NOT from the vault: full",
            ),
            (
                "neither",
                password_removed(&failed, None),
                Level::Error,
                "Could not remove saved password: locked",
            ),
        ] {
            assert_eq!(level, want, "{what}: {text}");
            assert!(text.contains(names), "{what}: {text}");
        }
    }
}
