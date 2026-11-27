use anyhow::{Context as _, Result};
use keyring::Entry;

const SERVICE: &str = "Strata";

fn entry(account: &str) -> Result<Entry> {
    Entry::new(SERVICE, account).context("opening keychain entry")
}

pub fn connection_account(connection_id: &str) -> String {
    format!("connection:{connection_id}")
}

pub fn get(account: &str) -> Result<Option<String>> {
    match entry(account)?.get_password() {
        Ok(secret) => Ok(Some(secret)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error).context("reading from keychain"),
    }
}

pub fn set(account: &str, secret: &str) -> Result<()> {
    entry(account)?.set_password(secret).context("writing to keychain")
}

pub fn delete(account: &str) -> Result<()> {
    match entry(account)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error).context("deleting from keychain"),
    }
}
