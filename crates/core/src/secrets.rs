//! Credential storage backed by the OS keychain (FR-8.3, NFR-11).

use crate::error::Result;

pub const SERVICE: &str = "app.fetchly.desktop";

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
mod backend {
    use super::*;
    use crate::error::AppError;

    fn entry(account: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, account)
            .map_err(|err| AppError::Other(format!("OS keychain unavailable: {err}")))
    }

    pub fn set_secret(account: &str, secret: &str) -> Result<()> {
        entry(account)?
            .set_password(secret)
            .map_err(|err| AppError::Other(format!("Could not save credential: {err}")))
    }

    pub fn get_secret(account: &str) -> Result<Option<String>> {
        match entry(account)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(AppError::Other(format!("Could not read credential: {err}"))),
        }
    }

    pub fn delete_secret(account: &str) -> Result<()> {
        match entry(account)?.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(AppError::Other(format!(
                "Could not delete credential: {err}"
            ))),
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod backend {
    use super::*;
    use crate::error::AppError;

    pub fn set_secret(_account: &str, _secret: &str) -> Result<()> {
        Err(AppError::Other("No OS keychain on this platform".into()))
    }
    pub fn get_secret(_account: &str) -> Result<Option<String>> {
        Ok(None)
    }
    pub fn delete_secret(_account: &str) -> Result<()> {
        Ok(())
    }
}

pub use backend::{delete_secret, get_secret, set_secret};

/// Account key for a site/profile credential pair.
pub fn account_key(site: &str, username: &str) -> String {
    format!("{}::{}", site.trim().to_lowercase(), username.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_key_is_normalised() {
        assert_eq!(
            account_key(" Example.COM ", " Alice "),
            "example.com::Alice"
        );
    }

    // Keychain tests are intentionally not run by default: they prompt on
    // macOS and require a Secret Service on Linux.
}
