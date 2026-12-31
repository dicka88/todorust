use keyring::Entry;
use thiserror::Error;

const SERVICE_NAME: &str = "dev.nsh.todoist";
const ACCOUNT_NAME: &str = "api_token";
const ENV_VAR: &str = "TODOIST_API_TOKEN";

#[derive(Debug, Error)]
pub enum TokenError {
    #[error("The token is empty")]
    Empty,
    #[error("Could not use the macOS Keychain: {0}")]
    Keyring(#[from] keyring::Error),
}

fn entry() -> Result<Entry, TokenError> {
    Ok(Entry::new(SERVICE_NAME, ACCOUNT_NAME)?)
}

/// Loads the Todoist API token, checking `TODOIST_API_TOKEN` first for dev convenience,
/// then falling back to macOS Keychain.
pub fn load_token() -> Result<Option<String>, TokenError> {
    if let Ok(env_token) = std::env::var(ENV_VAR) {
        let trimmed = env_token.trim();
        if !trimmed.is_empty() {
            return Ok(Some(trimmed.to_owned()));
        }
    }

    match entry()?.get_password() {
        Ok(password) => {
            let trimmed = password.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed.to_owned()))
            }
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(err) => Err(TokenError::Keyring(err)),
    }
}

/// Persists the Todoist API token securely in macOS Keychain.
pub fn save_token(token: &str) -> Result<(), TokenError> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(TokenError::Empty);
    }
    entry()?.set_password(trimmed)?;
    Ok(())
}

/// Deletes the saved Todoist API token from macOS Keychain.
pub fn delete_token() -> Result<(), TokenError> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(err) => Err(TokenError::Keyring(err)),
    }
}
