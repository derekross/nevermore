//! Nevermore's core for the Android app.
//!
//! The Kotlin side sees one object, [`Mobile`], and plain records. Everything
//! Nostr (relays, the encrypted store, signing, feeds) stays in `nm-core`,
//! the same code the desktop app runs.

use std::path::PathBuf;
use std::sync::Arc;

use nm_core::{Config, Core, FeedKind, Paths};
use nm_keyring::Keyring;
use nostr::prelude::*;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MobileError {
    #[error("{0}")]
    Failed(String),
}

fn failed(e: impl std::fmt::Display) -> MobileError {
    MobileError::Failed(e.to_string())
}

/// One row of a column.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Note {
    pub id: String,
    pub author: String,
    pub name: String,
    pub content: String,
    pub created_at: u64,
}

#[derive(uniffi::Object)]
pub struct Mobile {
    core: Arc<Core>,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Open the store in `data_dir` and connect. An empty `relays` means the
    /// usual ones.
    #[uniffi::constructor]
    pub async fn start(data_dir: String, relays: Vec<String>) -> Result<Arc<Self>, MobileError> {
        nm_core::install_tls_provider();
        let mut config = Config::new(Paths { data: PathBuf::from(data_dir) });
        if !relays.is_empty() {
            config.relays = relays;
            config.discovery_relays.clear();
        }
        // TRIAL: secrets live in memory only. The real app keeps them in the
        // Android Keystore.
        let core = Core::start(config, Keyring::in_memory()).await.map_err(failed)?;
        Ok(Arc::new(Self { core }))
    }

    /// Sign in with a `bunker://` link. Returns the account's public key (hex).
    pub async fn sign_in_with_bunker(&self, link: String) -> Result<String, MobileError> {
        let pk = self.core.sign_in_with_bunker(&link).await.map_err(failed)?;
        Ok(pk.to_hex())
    }

    /// The newest notes from the people the account follows.
    pub async fn following(&self, limit: u32) -> Result<Vec<Note>, MobileError> {
        let feed = self.core.open_feed(FeedKind::Following).await.map_err(failed)?;
        // TRIAL: give the relays a moment, then read what arrived.
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        let events = self.core.feed_page(&feed, None, limit as usize).await;
        let authors: Vec<PublicKey> = events.iter().map(|e| e.pubkey).collect();
        let profiles = self.core.ensure_profiles(&authors).await;
        let notes = events
            .iter()
            .map(|e| Note {
                id: e.id.to_hex(),
                author: e.pubkey.to_hex(),
                name: profiles
                    .iter()
                    .find(|p| p.pubkey == e.pubkey)
                    .and_then(nm_core::display_name)
                    .unwrap_or_else(|| e.pubkey.to_hex()[..8].to_string()),
                content: e.content.clone(),
                created_at: e.created_at.as_secs(),
            })
            .collect();
        self.core.close_feed(&feed).await;
        Ok(notes)
    }
}
