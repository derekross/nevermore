//! Relay and account settings: the user's relay list (saved as `relays.json`
//! in the data directory), live relay status, and account switching.

use std::path::Path;
use std::sync::Arc;

use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{Core, CoreError, display_name};

const RELAYS_FILE: &str = "relays.json";

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct SavedRelays {
    pub relays: Vec<String>,
}

impl SavedRelays {
    pub fn load(dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(dir.join(RELAYS_FILE)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self, dir: &Path) -> Result<(), CoreError> {
        let path = dir.join(RELAYS_FILE);
        let tmp = dir.join(format!("{RELAYS_FILE}.tmp"));
        let text = serde_json::to_string_pretty(self).expect("relays serialize");
        std::fs::write(&tmp, text)
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|source| CoreError::Files { path, source })
    }
}

/// A relay as the settings screen shows it.
#[derive(Debug, Clone, Serialize)]
pub struct RelayInfo {
    pub url: String,
    /// "connected", "connecting", "disconnected", "sleeping", "banned", …
    pub status: String,
    /// "yours" (in your list), "discovery", or "outbox" (added to reach someone).
    pub role: &'static str,
}

/// An account as the settings screen shows it.
#[derive(Debug, Clone, Serialize)]
pub struct AccountInfo {
    pub pubkey: String,
    pub npub: String,
    pub name: Option<String>,
    pub active: bool,
}

fn status_word(s: RelayStatus) -> &'static str {
    match s {
        RelayStatus::Connected => "connected",
        RelayStatus::Connecting | RelayStatus::Pending | RelayStatus::Initialized => "connecting",
        RelayStatus::Sleeping => "sleeping",
        RelayStatus::Banned => "banned",
        _ => "disconnected",
    }
}

impl Core {
    /// Every relay in the pool, yours first.
    pub async fn relay_list(&self) -> Vec<RelayInfo> {
        let mine = self.user_relays.read().await.clone();
        let discovery: Vec<String> = self.discovery_relays.iter().map(|r| r.to_string()).collect();
        let mut out: Vec<RelayInfo> = self
            .client
            .relays()
            .all()
            .await
            .into_iter()
            .map(|(url, relay)| {
                let url = url.to_string();
                let role = if mine.contains(&url) {
                    "yours"
                } else if discovery.contains(&url) {
                    "discovery"
                } else {
                    "outbox"
                };
                RelayInfo { status: status_word(relay.status()).into(), url, role }
            })
            .collect();
        out.sort_by(|a, b| (a.role != "yours", a.role, &a.url).cmp(&(b.role != "yours", b.role, &b.url)));
        out
    }

    /// Add a relay to your list, connect to it, and save the list.
    pub async fn add_user_relay(&self, url: &str) -> Result<(), CoreError> {
        let url = RelayUrl::parse(url.trim())
            .map_err(|_| CoreError::Relays("that isn't a relay address (wss://…)".into()))?;
        let text = url.to_string();
        {
            let mut mine = self.user_relays.write().await;
            if mine.contains(&text) {
                return Ok(());
            }
            mine.push(text);
            SavedRelays { relays: mine.clone() }.save(&self.data_dir)?;
        }
        self.client.add_relay(url.clone()).await.map_err(|e| CoreError::Relays(e.to_string()))?;
        let _ = self.client.try_connect_relay(url, std::time::Duration::from_secs(5)).await;
        Ok(())
    }

    /// Remove a relay from your list and the pool, and save the list.
    pub async fn remove_user_relay(&self, url: &str) -> Result<(), CoreError> {
        {
            let mut mine = self.user_relays.write().await;
            mine.retain(|r| r != url);
            SavedRelays { relays: mine.clone() }.save(&self.data_dir)?;
        }
        if let Ok(url) = RelayUrl::parse(url) {
            let _ = self.client.remove_relay(url).await;
        }
        Ok(())
    }

    /// Saved accounts with their names, the active one marked.
    pub async fn account_list(&self) -> Vec<AccountInfo> {
        let (all, active) = {
            let a = self.accounts.read().await;
            (a.all(), a.active())
        };
        let profiles = self.profiles(&all).await;
        all.iter()
            .map(|pk| AccountInfo {
                pubkey: pk.to_hex(),
                npub: pk.to_bech32().unwrap_or_default(),
                name: profiles.iter().find(|p| &p.pubkey == pk).and_then(display_name),
                active: Some(*pk) == active,
            })
            .collect()
    }

    /// Switch to another saved account using its saved signer connection.
    pub async fn switch_account(self: &Arc<Self>, account: &PublicKey) -> Result<(), CoreError> {
        match nm_signer::restore(account, &self.keyring, nm_signer::DEFAULT_TIMEOUT).await? {
            Some(signer) => {
                self.signed_in(signer).await;
                Ok(())
            }
            None => Err(CoreError::SignedOut),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_relays_round_trip() {
        let dir = std::env::temp_dir().join(format!("nm-relays-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(SavedRelays::load(&dir).is_none());
        SavedRelays { relays: vec!["wss://relay.example.com".into()] }.save(&dir).unwrap();
        assert_eq!(SavedRelays::load(&dir).unwrap().relays, vec!["wss://relay.example.com".to_string()]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
