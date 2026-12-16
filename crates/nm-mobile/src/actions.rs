//! What you can do from the Android app: post, reply, react, repost,
//! delete, follow. Each goes through the same core calls as the desktop
//! (signed by your signer, sent to your write relays).

use std::sync::Arc;

use nm_core::nostr_sdk::prelude::*;
use nm_core::pow::MiningJob;
use nm_core::{PostExtras, PowChoice};

use crate::{Mobile, MobileError, failed};

/// What happened after publishing.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Sent {
    pub id: String,
    /// Relays that accepted it. Zero: saved here, not sent yet.
    pub accepted_by: u32,
}

fn sent(p: nm_core::Published) -> Sent {
    Sent { id: p.event.id.to_hex(), accepted_by: p.accepted_by as u32 }
}

fn event_id(hex: &str) -> Result<EventId, MobileError> {
    EventId::from_hex(hex).map_err(|_| MobileError::Failed("That isn't a note id".into()))
}

fn person(hex: &str) -> Result<PublicKey, MobileError> {
    PublicKey::from_hex(hex).map_err(|_| MobileError::Failed("That isn't a public key".into()))
}

/// A person, for the top of their profile.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Person {
    pub pubkey: String,
    pub npub: String,
    pub name: String,
    pub about: String,
    pub picture: String,
    pub nip05: String,
    /// You follow them.
    pub following: bool,
    /// This is you.
    pub me: bool,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// A new note.
    pub async fn post(&self, text: String) -> Result<Sent, MobileError> {
        let core: &Arc<nm_core::Core> = &self.core;
        core.post(&text, &[], &PostExtras::default(), PowChoice::Default, MiningJob::new())
            .await
            .map(sent)
            .map_err(failed)
    }

    /// Reply to a note.
    pub async fn reply(&self, parent: String, text: String) -> Result<Sent, MobileError> {
        let parent = event_id(&parent)?;
        self.core.reply(&parent, &text, &[], PowChoice::Default, MiningJob::new()).await.map(sent).map_err(failed)
    }

    /// React to a note ("+" is a like).
    pub async fn react(&self, id: String, reaction: String) -> Result<Sent, MobileError> {
        let reaction = reaction.trim();
        if !nm_core::valid_reaction(reaction) {
            return Err(MobileError::Failed("That isn't a reaction".into()));
        }
        self.core.react(&event_id(&id)?, reaction).await.map(sent).map_err(failed)
    }

    /// Take back your reaction (its event id, `Counts.mine_id`).
    pub async fn unreact(&self, reaction: String) -> Result<Sent, MobileError> {
        self.core.unreact(&event_id(&reaction)?).await.map(sent).map_err(failed)
    }

    pub async fn repost(&self, id: String) -> Result<Sent, MobileError> {
        self.core.repost(&event_id(&id)?).await.map(sent).map_err(failed)
    }

    /// Ask relays to delete one of your own posts.
    pub async fn delete_own(&self, id: String) -> Result<Sent, MobileError> {
        self.core.delete_own(&[event_id(&id)?]).await.map(sent).map_err(failed)
    }

    pub async fn set_following(&self, pubkey: String, follow: bool) -> Result<Sent, MobileError> {
        self.core.set_following(&person(&pubkey)?, follow).await.map(sent).map_err(failed)
    }

    /// Who someone is: from the store, fetched if it isn't there.
    pub async fn person(&self, pubkey: String) -> Result<Person, MobileError> {
        let pk = person(&pubkey)?;
        let profile = self.core.ensure_profiles(&[pk]).await.into_iter().find(|p| p.pubkey == pk);
        let meta = profile.as_ref().and_then(|p| Metadata::from_json(&p.content).ok()).unwrap_or_default();
        let me = self.core.account().await;
        let following = match me {
            Some(me) => self.core.follows(&me).await.contains(&pk),
            None => false,
        };
        let web = |u: Option<String>| u.filter(|u| u.starts_with("https://")).unwrap_or_default();
        Ok(Person {
            pubkey: pk.to_hex(),
            npub: pk.to_bech32().unwrap_or_default(),
            name: profile.as_ref().and_then(nm_core::display_name).unwrap_or_else(|| nm_view::rows::short_npub(&pk)),
            about: meta.about.unwrap_or_default(),
            picture: web(meta.picture),
            nip05: meta.nip05.unwrap_or_default(),
            following,
            me: me == Some(pk),
        })
    }
}
