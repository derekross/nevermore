//! The list of accounts and which one is active. Public keys only, no secrets:
//! those live in the keyring. Kept in the encrypted database (see `saved`).

use std::path::Path;

use nm_store::Store;

use nostr_sdk::prelude::PublicKey;
use serde::{Deserialize, Serialize};

use crate::CoreError;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Accounts {
    accounts: Vec<String>,
    active: Option<String>,
}

const NAME: &str = "accounts";

impl Accounts {
    pub async fn load(store: &Store, dir: &Path) -> Self {
        crate::saved::read(store, dir, NAME).await.unwrap_or_default()
    }

    pub async fn save(&self, store: &Store) -> Result<(), CoreError> {
        crate::saved::write(store, NAME, self).await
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

    #[tokio::test]
    async fn add_remove_and_persist() {
        let dir = std::env::temp_dir().join(format!("nm-accounts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open_in_memory(&[1; 32]).unwrap();
        let (a, b) = (Keys::generate().public_key(), Keys::generate().public_key());
        let mut acc = Accounts::default();
        acc.add_and_activate(a);
        acc.add_and_activate(b);
        assert_eq!(acc.active(), Some(b));
        acc.save(&store).await.unwrap();
        assert!(!dir.join("accounts.json").exists(), "nothing is written beside the database");
        let mut loaded = Accounts::load(&store, &dir).await;
        assert_eq!(loaded.all(), vec![a, b]);
        loaded.remove(&b);
        assert_eq!(loaded.active(), Some(a));
        std::fs::remove_dir_all(&dir).ok();
    }
}
