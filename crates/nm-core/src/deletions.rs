//! NIP-09 deletions: deleting your own events, finding out about other
//! people's, and keeping deleted events away.
//!
//! The store applies a deletion only when it comes from the deleted event's
//! own author, and refuses that event afterwards. Here:
//! - your own events are deleted with `e` (and `a` for addressable ones),
//!   `p` and `k` tags, sent to your relays and to every relay an event was
//!   seen on;
//! - columns ask for deletions of the notes they show (`#e`/`#a`), like
//!   Amethyst, instead of every author's deletions;
//! - a relay that sends an event its author deleted is sent the deletion.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nostr_sdk::prelude::*;

use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

/// How many of your own events to remember relays for.
const SEEN_KEEP: usize = 5000;
/// Ids per deletion lookup (one filter each).
const LOOKUP_CHUNK: usize = 200;

#[derive(Default)]
pub(crate) struct DeletionState {
    /// Relays each of your own events arrived from this session.
    seen_on: Mutex<HashMap<EventId, Vec<RelayUrl>>>,
    /// Events whose author deleted them (verified by the store).
    deleted: Mutex<HashSet<EventId>>,
    /// (relay, event) pairs already sent the deletion this session.
    told: Mutex<HashSet<(RelayUrl, EventId)>>,
}

/// The tags for deleting `events` (all yours): `e` for each, `a` for
/// addressable ones, `k` for each kind, and `p` for you.
pub fn deletion_tags(events: &[Event]) -> Vec<Tag> {
    let mut tags = Vec::new();
    let mut kinds: Vec<u16> = Vec::new();
    for e in events {
        tags.push(Tag::event(e.id));
        if e.kind.is_addressable() || e.kind.is_replaceable() {
            let c = Coordinate::new(e.kind, e.pubkey).identifier(e.tags.identifier().unwrap_or_default());
            tags.push(Tag::coordinate(c, None));
        }
        if !kinds.contains(&e.kind.as_u16()) {
            kinds.push(e.kind.as_u16());
        }
    }
    for k in kinds {
        tags.push(Tag::parse(["k", &k.to_string()]).expect("strings"));
    }
    if let Some(e) = events.first() {
        tags.push(Tag::public_key(e.pubkey));
    }
    tags
}

impl Core {
    /// Ask relays to delete your own events (NIP-09). Applied here at once
    /// (the store drops them), then sent to your relays and to every relay
    /// they were seen on.
    pub async fn delete_own(self: &Arc<Self>, ids: &[EventId]) -> Result<Published, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let mut events = Vec::new();
        for id in ids {
            let e = self.event(id).await.ok_or(CoreError::NotFound)?;
            if e.pubkey != me {
                return Err(CoreError::Publish("you can only delete your own posts".into()));
            }
            events.push(e);
        }
        if events.is_empty() {
            return Err(CoreError::NotFound);
        }
        let seen: Vec<RelayUrl> = {
            let map = self.deletions.seen_on.lock().unwrap();
            let mut v: Vec<RelayUrl> = events.iter().flat_map(|e| map.get(&e.id).cloned().unwrap_or_default()).collect();
            v.sort();
            v.dedup();
            v
        };
        let builder = EventBuilder::new(Kind::EventDeletion, "").tags(deletion_tags(&events));
        let published = self.publish(builder, PowChoice::Off, crate::pow::MiningJob::default()).await?;
        {
            let mut deleted = self.deletions.deleted.lock().unwrap();
            deleted.extend(events.iter().map(|e| e.id));
        }
        if !seen.is_empty() {
            let (client, event) = (self.client.clone(), published.event.clone());
            tokio::spawn(async move {
                let _ = tokio::time::timeout(Duration::from_secs(15), client.send_event(&event).to(seen)).await;
            });
        }
        Ok(published)
    }

    /// Ask relays for deletions of these events (by id) and addresses, as a
    /// column shows them. What's found is stored (the store checks each
    /// deletion's author) and announced, so open columns drop those notes.
    /// `since`: only deletions published after it (for re-checks).
    pub async fn look_up_deletions(self: &Arc<Self>, ids: Vec<EventId>, coords: Vec<Coordinate>, since: Option<Timestamp>) {
        let base = || {
            let f = Filter::new().kind(Kind::EventDeletion);
            match since {
                Some(t) => f.since(t),
                None => f,
            }
        };
        let mut filters: Vec<Filter> = ids.chunks(LOOKUP_CHUNK).map(|c| base().events(c.iter().copied())).collect();
        if !coords.is_empty() {
            let a: Vec<String> = coords.iter().take(LOOKUP_CHUNK).map(|c| c.to_string()).collect();
            filters.push(
                base()
                    .custom_tags(SingleLetterTag::from_char('a').expect("a is a valid tag"), a),
            );
        }
        for f in filters {
            if let Ok(found) = self.client.fetch_events(f).timeout(Duration::from_secs(6)).await {
                let found: Vec<Event> = found.into_iter().collect();
                self.note_deletions(&found).await;
                self.announce(found);
            }
        }
    }

    /// Remember which events these deletions removed (for telling relays
    /// that send them again).
    pub(crate) async fn note_deletions(&self, deletions: &[Event]) {
        for d in deletions.iter().filter(|e| e.kind == Kind::EventDeletion) {
            for id in d.tags.event_ids() {
                // The store dropped it (or refuses it): the author's own deletion.
                if self.event(&id).await.is_none() && self.store.verified_deleter(&id).await == Some(d.pubkey) {
                    self.deletions.deleted.lock().unwrap().insert(id);
                }
            }
        }
    }

    /// Note where one of your own events was seen.
    pub(crate) fn seen_own(&self, id: EventId, relay: &RelayUrl) {
        let mut map = self.deletions.seen_on.lock().unwrap();
        if map.len() >= SEEN_KEEP && !map.contains_key(&id) {
            map.clear();
        }
        let list = map.entry(id).or_default();
        if !list.contains(relay) && list.len() < 20 {
            list.push(relay.clone());
        }
    }

    /// A relay sent an event: if its author deleted it, send that relay the
    /// deletion (once per relay and event this session).
    pub(crate) fn resend_deletion_if_deleted(self: &Arc<Self>, relay: &RelayUrl, id: EventId) {
        if !self.deletions.deleted.lock().unwrap().contains(&id) {
            return;
        }
        if !self.deletions.told.lock().unwrap().insert((relay.clone(), id)) {
            return;
        }
        let (core, relay) = (self.clone(), relay.clone());
        tokio::spawn(async move {
            use nm_store::nostr_database::NostrDatabase;
            let filter = Filter::new().kind(Kind::EventDeletion).event(id).limit(5);
            let Ok(found) = core.store.query(filter).await else { return };
            let Some(author) = core.store.verified_deleter(&id).await else { return };
            if let Some(d) = found.into_iter().find(|d| d.pubkey == author) {
                let _ = tokio::time::timeout(Duration::from_secs(10), core.client.send_event(&d).to([relay])).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_name_each_event_its_kind_and_author() {
        let k = Keys::generate();
        let note = EventBuilder::new(Kind::TextNote, "oops").finalize(&k).unwrap();
        let article = EventBuilder::new(Kind::LongFormTextNote, "body")
            .tags([Tag::identifier("my-post")])
            .finalize(&k)
            .unwrap();
        let tags: Vec<Vec<String>> = deletion_tags(&[note.clone(), article.clone()])
            .iter()
            .map(|t| t.as_slice().to_vec())
            .collect();
        assert!(tags.contains(&vec!["e".into(), note.id.to_hex()]), "{tags:?}");
        assert!(tags.contains(&vec!["e".into(), article.id.to_hex()]), "{tags:?}");
        let addr = format!("30023:{}:my-post", k.public_key().to_hex());
        assert!(tags.contains(&vec!["a".into(), addr]), "{tags:?}");
        assert!(tags.contains(&vec!["k".into(), "1".into()]), "{tags:?}");
        assert!(tags.contains(&vec!["k".into(), "30023".into()]), "{tags:?}");
        assert!(tags.contains(&vec!["p".into(), k.public_key().to_hex()]), "{tags:?}");
        // No address for a plain note.
        assert_eq!(tags.iter().filter(|t| t[0] == "a").count(), 1);
    }
}
