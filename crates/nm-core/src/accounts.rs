//! The list of accounts and which one is active. Public keys only, no secrets:
//! those live in the keyring. Stored as `accounts.json` in the data directory.

use std::path::Path;

use nostr_sdk::prelude::PublicKey;
use serde::{Deserialize, Serialize};

use crate::CoreError;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Accounts {
    accounts: Vec<String>,
    active: Option<String>,
}

const FILE: &str = "accounts.json";

impl Accounts {
    pub fn load(dir: &Path) -> Result<Self, CoreError> {
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_default()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(CoreError::Files { path, source }),
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), CoreError> {
        let path = dir.join(FILE);
        let text = serde_json::to_string_pretty(self).expect("accounts serialize");
        let tmp = dir.join(format!("{FILE}.tmp"));
        std::fs::write(&tmp, text)
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|source| CoreError::Files { path, source })
    }

    pub fn active(&self) -> Option<PublicKey> {
        self.active.as_deref().and_then(|h| PublicKey::from_hex(h).ok())
    }

    pub fn all(&self) -> Vec<PublicKey> {
        self.accounts.iter().filter_map(|h| PublicKey::from_hex(h).ok()).collect()
    }

    pub fn add_and_activate(&mut self, account: PublicKey) {
        let hex = account.to_hex();
        if !self.accounts.contains(&hex) {
            self.accounts.push(hex.clone());
        }
        self.active = Some(hex);
    }

    pub fn remove(&mut self, account: &PublicKey) {
        let hex = account.to_hex();
        self.accounts.retain(|a| a != &hex);
        if self.active.as_deref() == Some(hex.as_str()) {
            self.active = self.accounts.first().cloned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostr_sdk::prelude::Keys;

    #[test]
    fn add_remove_and_persist() {
        let dir = std::env::temp_dir().join(format!("nm-accounts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (Keys::generate().public_key(), Keys::generate().public_key());
        let mut acc = Accounts::default();
        acc.add_and_activate(a);
        acc.add_and_activate(b);
        assert_eq!(acc.active(), Some(b));
        acc.save(&dir).unwrap();
        let mut loaded = Accounts::load(&dir).unwrap();
        assert_eq!(loaded.all(), vec![a, b]);
        loaded.remove(&b);
        assert_eq!(loaded.active(), Some(a));
        std::fs::remove_dir_all(&dir).ok();
    }
}
