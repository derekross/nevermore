//! NIP-09 deletions: deleting your own events, finding out about other
//! people's, and keeping deleted events away.
//!
//! The store applies a deletion only when it comes from the deleted event's
//! own author, and refuses that event afterwards. Here:
//! - your own events are deleted with `e` (and `a` for addressable ones),
//!   `p` and `k` tags, sent to your relays and to every relay an event was
//!   seen on;
//! - deletions of the notes columns show are asked for (`#e`), like
//!   Amethyst, instead of every author's deletions: once for all open
//!   columns together, however many show the same note;
//! - a relay that sends an event its author deleted is sent the deletion.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nostr_sdk::prelude::*;

use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

/// How many of your own events to remember relays for.
const SEEN_KEEP: usize = 5000;
/// Ids per deletion lookup (one filter each).
const LOOKUP_CHUNK: usize = 200;
/// Filters per request: relays cap how many one request may carry.
const LOOKUP_FILTERS: usize = 5;
/// How long newly shown notes wait to be asked about together.
const WATCH_GATHER: Duration = Duration::from_secs(1);
/// How often to ask again about the latest notes shown, for deletions
/// published since.
const RECHECK_EVERY: Duration = Duration::from_secs(60);
/// How many of the latest shown notes the re-check covers, across all
/// open columns.
const RECHECK_MOST: usize = 1000;

/// The events open columns show, watched for deletions.
#[derive(Default)]
struct Watch {
    /// How many columns show each event.
    shown: HashMap<EventId, u32>,
    /// Newly shown, not asked about yet.
    fresh: Vec<EventId>,
    /// Everything watched, in the order it was first shown.
    order: VecDeque<EventId>,
    /// The watcher task is running.
    running: bool,
}

#[derive(Default)]
pub(crate) struct DeletionState {
    /// Relays each of your own events arrived from this session.
    seen_on: Mutex<HashMap<EventId, Vec<RelayUrl>>>,
    /// Events whose author deleted them (verified by the store).
    deleted: Mutex<HashSet<EventId>>,
    /// (relay, event) pairs already sent the deletion this session.
    told: Mutex<HashSet<(RelayUrl, EventId)>>,
    watch: Mutex<Watch>,
    /// Something new is shown: the watcher needn't wait for its next check.
    wake: tokio::sync::Notify,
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

/// These notes only save work (re-sending a deletion to a relay that still
/// has the event); the store is what decides. So when one has grown past a
/// session's worth, it starts over.
fn forget_if_full<T>(set: &mut HashSet<T>) {
    if set.len() >= SEEN_KEEP {
        set.clear();
    }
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
            let mut v: Vec<RelayUrl> =
                events.iter().flat_map(|e| map.get(&e.id).cloned().unwrap_or_default()).collect();
            v.sort();
            v.dedup();
            v
        };
        let builder = EventBuilder::new(Kind::EventDeletion, "").tags(deletion_tags(&events));
        let published = self.publish(builder, PowChoice::Off, crate::pow::MiningJob::default()).await?;
        {
            let mut deleted = self.deletions.deleted.lock().unwrap();
            forget_if_full(&mut deleted);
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

    /// A column shows these events: watch them for deletions until it
    /// says otherwise (`unwatch_deletions`, with the same ids). One watcher
    /// asks for all columns: new ones together a moment after they show,
    /// and the latest again each minute for deletions published since.
    pub fn watch_deletions(self: &Arc<Self>, ids: &[EventId]) {
        let start = {
            let mut w = self.deletions.watch.lock().unwrap();
            for id in ids {
                let n = w.shown.entry(*id).or_insert(0);
                *n += 1;
                if *n == 1 {
                    w.fresh.push(*id);
                    w.order.push_back(*id);
                }
            }
            !w.shown.is_empty() && !std::mem::replace(&mut w.running, true)
        };
        if start {
            tokio::spawn(self.clone().watch_for_deletions());
        } else {
            self.deletions.wake.notify_one();
        }
    }

    /// A column that showed these events closed.
    pub fn unwatch_deletions(&self, ids: &[EventId]) {
        let mut w = self.deletions.watch.lock().unwrap();
        for id in ids {
            if let Some(n) = w.shown.get_mut(id) {
                *n -= 1;
                if *n == 0 {
                    w.shown.remove(id);
                }
            }
        }
    }

    /// How many events are watched, and whether the watcher runs (tests).
    pub fn deletions_watched(&self) -> (usize, bool) {
        let w = self.deletions.watch.lock().unwrap();
        (w.shown.len(), w.running)
    }

    /// The watcher: runs while any column shows anything.
    async fn watch_for_deletions(self: Arc<Self>) {
        let mut last_check = Timestamp::now();
        let mut checked = tokio::time::Instant::now();
        loop {
            let recheck = checked.elapsed() >= RECHECK_EVERY;
            let (fresh, again) = {
                let mut w = self.deletions.watch.lock().unwrap();
                let w = &mut *w;
                if w.shown.is_empty() {
                    *w = Watch::default();
                    return;
                }
                let fresh: Vec<EventId> = w.fresh.drain(..).filter(|id| w.shown.contains_key(id)).collect();
                let again: Vec<EventId> = if recheck {
                    w.order.retain(|id| w.shown.contains_key(id));
                    // Not the ones being asked about in full right now.
                    w.order.iter().rev().filter(|id| !fresh.contains(id)).take(RECHECK_MOST).copied().collect()
                } else {
                    Vec::new()
                };
                (fresh, again)
            };
            if !fresh.is_empty() {
                self.look_up_deletions(fresh, Vec::new(), None).await;
            }
            if !again.is_empty() {
                // Some slack for clocks and slow relays.
                let since = Timestamp::from_secs(last_check.as_secs().saturating_sub(120));
                last_check = Timestamp::now();
                self.look_up_deletions(again, Vec::new(), Some(since)).await;
            }
            if recheck {
                checked = tokio::time::Instant::now();
            }
            // Until the next re-check, or something new shows (then a
            // moment more, so a page of notes is asked about together).
            tokio::select! {
                _ = tokio::time::sleep_until(checked + RECHECK_EVERY) => {}
                _ = self.deletions.wake.notified() => tokio::time::sleep(WATCH_GATHER).await,
            }
        }
    }

    /// Ask relays for deletions of these events (by id) and addresses.
    /// What's found is stored (the store checks each deletion's author) and
    /// announced, so open columns drop those notes.
    /// `since`: only deletions published after it (for re-checks).
    pub async fn look_up_deletions(
        self: &Arc<Self>,
        ids: Vec<EventId>,
        coords: Vec<Coordinate>,
        since: Option<Timestamp>,
    ) {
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
            filters.push(base().custom_tags(SingleLetterTag::from_char('a').expect("a is a valid tag"), a));
        }
        // A few filters per request, not a request each.
        for f in filters.chunks(LOOKUP_FILTERS) {
            if let Ok(found) = self.client.fetch_events(f.to_vec()).timeout(Duration::from_secs(6)).await {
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
                    let mut deleted = self.deletions.deleted.lock().unwrap();
                    forget_if_full(&mut deleted);
                    deleted.insert(id);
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
        {
            let mut told = self.deletions.told.lock().unwrap();
            forget_if_full(&mut told);
            if !told.insert((relay.clone(), id)) {
                return;
            }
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
        let article =
            EventBuilder::new(Kind::LongFormTextNote, "body").tags([Tag::identifier("my-post")]).finalize(&k).unwrap();
        let tags: Vec<Vec<String>> =
            deletion_tags(&[note.clone(), article.clone()]).iter().map(|t| t.as_slice().to_vec()).collect();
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
