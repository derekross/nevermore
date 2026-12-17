//! What you can do from the Android app: post, reply, react, repost,
//! delete, follow. Each goes through the same core calls as the desktop
//! (signed by your signer, sent to your write relays).

use nm_core::nostr_sdk::prelude::*;

use crate::{Mobile, MobileError, failed};

/// What happened after publishing.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Sent {
    pub id: String,
    /// Relays that accepted it. Zero: saved here, not sent yet.
    pub accepted_by: u32,
}

pub(crate) fn sent(p: nm_core::Published) -> Sent {
    Sent { id: p.event.id.to_hex(), accepted_by: p.accepted_by as u32 }
}

pub(crate) fn event_id(hex: &str) -> Result<EventId, MobileError> {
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
    /// Their picture loads without asking (you, your follows, or your
    /// network when you chose that).
    pub media: bool,
    /// This is you.
    pub me: bool,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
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
            media: self.core.loads_media(&pk).await,
            me: me == Some(pk),
        })
    }
}

/// Ways to pass a note on.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NoteLinks {
    /// `nostr:nevent1…`, for other Nostr apps.
    pub nostr: String,
    /// A web page showing it, for everyone else.
    pub web: String,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// The notes you've bookmarked (your signer decrypts the private ones).
    pub async fn bookmarks(&self) -> Result<Vec<String>, MobileError> {
        Ok(self.core.bookmarks().await.map_err(failed)?.into_iter().map(|id| id.to_hex()).collect())
    }

    /// Bookmark a note privately, or remove the bookmark.
    pub async fn set_bookmarked(&self, id: String, add: bool) -> Result<Sent, MobileError> {
        self.core.set_bookmarked(event_id(&id)?, add, true).await.map(sent).map_err(failed)
    }

    /// Mute (privately) or unmute: `kind` is person, thread, word or hashtag.
    pub async fn set_muted(&self, kind: String, value: String, mute: bool) -> Result<Sent, MobileError> {
        let item = match kind.as_str() {
            "person" => Some(nm_core::MuteItem::Person(person(&value)?)),
            "thread" => Some(nm_core::MuteItem::Thread(event_id(&value)?)),
            "word" if !value.trim().is_empty() => Some(nm_core::MuteItem::Word(value.trim().to_lowercase())),
            "hashtag" if !value.trim().is_empty() => {
                Some(nm_core::MuteItem::Hashtag(value.trim().trim_start_matches('#').to_lowercase()))
            }
            _ => None,
        };
        let item = item.ok_or_else(|| MobileError::Failed("Nothing to mute there".into()))?;
        self.core.set_muted(item, mute, true).await.map(sent).map_err(failed)
    }

    /// Report someone, or one of their notes. `kind`: spam, impersonation,
    /// illegal, nudity, malware, profanity or other.
    pub async fn report(
        &self,
        pubkey: String,
        note: Option<String>,
        kind: String,
        reason: String,
    ) -> Result<Sent, MobileError> {
        let kind = nm_core::ReportKind::parse(&kind).ok_or_else(|| MobileError::Failed("Pick a reason".into()))?;
        let note = match note {
            Some(n) => Some(event_id(&n)?),
            None => None,
        };
        self.core.report(&person(&pubkey)?, note, kind, &reason).await.map(sent).map_err(failed)
    }

    /// Send a note as it is to all your relays. Says how it went.
    pub async fn broadcast(&self, id: String) -> Result<String, MobileError> {
        let (accepted, asked) = self.core.broadcast_event(&event_id(&id)?).await.map_err(failed)?;
        Ok(format!("{accepted} of {asked} relays took it"))
    }

    /// Links to a note, for copying and sharing.
    pub fn note_links(&self, id: String, author: String) -> Result<NoteLinks, MobileError> {
        let mut ev = Nip19Event::new(event_id(&id)?);
        if let Ok(pk) = PublicKey::from_hex(&author) {
            ev = ev.author(pk);
        }
        let bech = ev.to_bech32().map_err(failed)?;
        Ok(NoteLinks { nostr: format!("nostr:{bech}"), web: format!("https://njump.me/{bech}") })
    }

    /// A note as it was signed, for the curious.
    pub async fn note_json(&self, id: String) -> Result<String, MobileError> {
        let event = self.core.event(&event_id(&id)?).await.ok_or_else(|| MobileError::Failed("Not found".into()))?;
        let value: serde_json::Value = serde_json::from_str(&event.as_json()).map_err(failed)?;
        serde_json::to_string_pretty(&value).map_err(failed)
    }
}
