//! Settings sync between your devices (NIP-78): decks and preferences as
//! kind 30078 events on your own relays, NIP-44 encrypted to yourself by
//! your signer. Last change wins; a remote copy only replaces the local one
//! when it is newer than your last local change.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{Core, CoreError, CoreEvent};

pub const D_DECKS: &str = "nevermore/decks";
pub const D_PREFS: &str = "nevermore/prefs";
const DEBOUNCE: Duration = Duration::from_secs(5);

#[derive(Serialize, Deserialize)]
struct Envelope {
    /// Format version.
    v: u32,
    data: serde_json::Value,
}

/// Debounce generation per (account, d).
fn generations() -> &'static Mutex<HashMap<String, u64>> {
    static G: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    G.get_or_init(Default::default)
}

impl Core {
    fn sync_scope(me: &PublicKey) -> String {
        format!("sync:{}", me.to_hex())
    }

    async fn stamp(&self, me: &PublicKey, d: &str) -> u64 {
        self.store.get_value(&Self::sync_scope(me), d).await.ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    async fn set_stamp(&self, me: &PublicKey, d: &str, at: u64) {
        let _ = self.store.set_value(&Self::sync_scope(me), d, &at.to_string()).await;
    }

    /// A local change: remember when, and publish shortly (batched).
    pub(crate) async fn changed_locally(self: &Arc<Self>, d: &'static str) {
        let Some(me) = self.account().await else { return };
        self.set_stamp(&me, d, Timestamp::now().as_secs()).await;
        if !self.prefs().await.sync_settings {
            return;
        }
        let key = format!("{}:{d}", me.to_hex());
        let generation = {
            let mut g = generations().lock().unwrap();
            let n = g.entry(key.clone()).or_default();
            *n += 1;
            *n
        };
        let core = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(DEBOUNCE).await;
            if generations().lock().unwrap().get(&key) != Some(&generation) {
                return; // a newer change will publish
            }
            if let Err(e) = core.push_synced(d).await {
                tracing::warn!("couldn't sync {d}: {e}");
            }
        });
    }

    /// Publish the current decks or prefs, encrypted to yourself.
    pub async fn push_synced(self: &Arc<Self>, d: &str) -> Result<(), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let data = match d {
            D_DECKS => serde_json::to_value(self.decks().await),
            D_PREFS => serde_json::to_value(self.prefs().await),
            _ => return Err(CoreError::Publish("unknown sync item".into())),
        }
        .map_err(|e| CoreError::Publish(e.to_string()))?;
        let plain = serde_json::to_string(&Envelope { v: 1, data }).expect("serializes");
        let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
        let content = signer.nip44_encrypt(&me, &plain).await?;
        let builder = EventBuilder::new(Kind::ApplicationSpecificData, content).tag(Tag::identifier(d));
        let published = self.publish(builder, crate::PowChoice::Off, crate::pow::MiningJob::new()).await?;
        // Our own copy shouldn't look "newer than local" on the next pull.
        let at = published.event.created_at.as_secs().max(self.stamp(&me, d).await);
        self.set_stamp(&me, d, at).await;
        Ok(())
    }

    /// Fetch your synced decks and prefs; apply any that are newer than the
    /// local copy. Returns what was applied.
    pub async fn pull_synced(self: &Arc<Self>) -> Vec<&'static str> {
        self.pull_synced_once().await.0
    }

    /// Pull at sign-in, and again a few times if it couldn't finish: on a
    /// new device the relays may not have answered yet, or your signer may
    /// still be waiting for you to allow decryption.
    pub(crate) async fn pull_synced_until_done(self: &Arc<Self>) {
        let account = self.account().await;
        for wait in [0u64, 15, 45, 120] {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            if account.is_none() || self.account().await != account {
                return;
            }
            let (applied, done) = self.pull_synced_once().await;
            if !applied.is_empty() {
                tracing::info!("synced from another device: {applied:?}");
            }
            if done {
                return;
            }
        }
    }

    /// One pull: what was applied, and whether it finished (the relays
    /// answered and everything newer could be read).
    async fn pull_synced_once(self: &Arc<Self>) -> (Vec<&'static str>, bool) {
        let (applied, done) = self.pull_synced_inner().await;
        if !applied.is_empty() {
            let _ = self.events.send(CoreEvent::Synced);
        }
        (applied, done)
    }

    async fn pull_synced_inner(self: &Arc<Self>) -> (Vec<&'static str>, bool) {
        let mut applied = Vec::new();
        let mut done = true;
        let Some(me) = self.account().await else { return (applied, true) };
        if !self.prefs().await.sync_settings {
            return (applied, true);
        }
        let filter = Filter::new().author(me).kind(Kind::ApplicationSpecificData).identifiers([D_DECKS, D_PREFS]);
        match self.client.fetch_events(filter.clone()).timeout(Duration::from_secs(8)).await {
            Ok(events) => {
                for e in events.iter() {
                    let _ = self.store.save_event(e).await;
                }
            }
            Err(_) => done = false,
        }
        let Ok(events) = self.store.query(filter).await else { return (applied, false) };
        let Some(signer) = self.signer.read().await.clone() else { return (applied, true) };
        for d in [D_DECKS, D_PREFS] {
            let Some(event) = events
                .iter()
                .filter(|e| e.pubkey == me && e.tags.identifier().as_deref() == Some(d))
                .max_by_key(|e| e.created_at)
            else {
                continue;
            };
            if event.created_at.as_secs() <= self.stamp(&me, d).await {
                continue;
            }
            let Ok(plain) = signer.nip44_decrypt(&me, &event.content).await else {
                tracing::warn!("couldn't decrypt synced {d} (does your signer allow decryption?)");
                done = false;
                continue;
            };
            let Ok(env) = serde_json::from_str::<Envelope>(&plain) else { continue };
            let ok = match d {
                D_DECKS => match serde_json::from_value::<crate::decks::Decks>(env.data) {
                    Ok(decks) => self.save_decks_quietly(decks).await.is_ok(),
                    Err(_) => false,
                },
                _ => match serde_json::from_value::<crate::Prefs>(env.data) {
                    Ok(mut remote) => {
                        // Whether to sync is this device's choice.
                        remote.sync_settings = true;
                        self.set_prefs_quietly(remote).await.is_ok()
                    }
                    Err(_) => false,
                },
            };
            if ok {
                self.set_stamp(&me, d, event.created_at.as_secs()).await;
                applied.push(d);
            }
        }
        (applied, done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_round_trip() {
        let e = Envelope { v: 1, data: serde_json::to_value(crate::decks::Decks::default()).unwrap() };
        let s = serde_json::to_string(&e).unwrap();
        let back: Envelope = serde_json::from_str(&s).unwrap();
        let decks: crate::decks::Decks = serde_json::from_value(back.data).unwrap();
        assert_eq!(decks.decks[0].columns.len(), 4);
    }
}
