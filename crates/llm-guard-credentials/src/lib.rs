//! Read-only credential sources for native provider clients.
//! The store never receives prompts, and platform errors omit secret material.
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CredentialError {
    #[error("credential lookup cancelled")]
    Cancelled,
    #[error("credential access denied")]
    Denied,
    #[error("credential not found")]
    Missing,
    #[error("credential must be nonempty UTF-8 text without control characters")]
    Invalid,
    #[error("credential store unavailable")]
    Unavailable,
}

/// The caller supplies the validated base URL, never an arbitrary Keychain service.
pub trait CredentialStore {
    fn environment(&self, variable: &str) -> Result<String, CredentialError>;
    fn keychain(&self, endpoint: &str, account: &str) -> Result<String, CredentialError>;
}

/// Resolves explicit references only. No shell commands, writes or fallback items.
pub struct SystemStore;

impl CredentialStore for SystemStore {
    fn environment(&self, variable: &str) -> Result<String, CredentialError> {
        std::env::var(variable).map_err(|error| match error {
            std::env::VarError::NotPresent => CredentialError::Missing,
            std::env::VarError::NotUnicode(_) => CredentialError::Invalid,
        })
    }

    #[cfg(target_os = "macos")]
    fn keychain(&self, endpoint: &str, account: &str) -> Result<String, CredentialError> {
        use security_framework::passwords::{generic_password, PasswordOptions};
        let service = format!("llm-guard:{}", endpoint.trim_end_matches('/'));
        let options = PasswordOptions::new_generic_password(&service, account);
        let bytes = generic_password(options).map_err(|e| keychain_error(e.code()))?;
        String::from_utf8(bytes).map_err(|_| CredentialError::Invalid)
    }

    #[cfg(not(target_os = "macos"))]
    fn keychain(&self, _: &str, _: &str) -> Result<String, CredentialError> {
        Err(CredentialError::Unavailable)
    }
}

#[cfg(any(target_os = "macos", test))]
fn keychain_error(status: i32) -> CredentialError {
    // OSStatus values from the macOS SDK's Security/SecBase.h.
    match status {
        -128 => CredentialError::Cancelled, // errSecUserCanceled
        -25293 | -25308 | -25243 => CredentialError::Denied, // AuthFailed, InteractionNotAllowed, NoAccessForItem
        -25300 => CredentialError::Missing,                  // errSecItemNotFound
        _ => CredentialError::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keychain_statuses_have_distinct_safe_errors() {
        for (status, error) in [
            (-128, CredentialError::Cancelled),
            (-25293, CredentialError::Denied),
            (-25308, CredentialError::Denied),
            (-25300, CredentialError::Missing),
            (-1, CredentialError::Unavailable),
        ] {
            assert_eq!(keychain_error(status), error);
        }
    }
}
