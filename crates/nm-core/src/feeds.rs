//! The first built-in feeds. M3 replaces these with the general FeedSpec
//! engine; the shape (store query first, then a live relay subscription,
//! then match new events against the filter) stays the same.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;

use crate::{Core, CoreError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedKind {
    /// Notes and reposts from people the account follows.
    Following,
    /// Replies, mentions, reactions, reposts and zaps aimed at the account.
    Notifications,
    /// Long-form articles from people the account follows.
    Articles,
}

impl FeedKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "following" => Some(Self::Following),
            "notifications" => Some(Self::Notifications),
            "articles" => Some(Self::Articles),
            _ => None,
        }
    }
}

/// An open feed: its filter (to match new events) and its relay subscription.
#[derive(Debug, Clone)]
pub struct Feed {
    pub kind: FeedKind,
    pub filter: Filter,
    /// Set once the relay subscription is running (it starts in the background,
    /// because outbox routing first looks up every author's relay list).
    subscription: Arc<std::sync::Mutex<Option<SubscriptionId>>>,
}

impl Feed {
    pub fn matches(&self, event: &Event) -> bool {
        self.filter.match_event(event, MatchEventOptions::default())
    }
}

impl FeedKind {
    /// How far back a fresh subscription asks relays for. Articles are rare,
    /// notes are plentiful.
    fn backfill(self) -> Duration {
        const DAY: u64 = 24 * 60 * 60;
        Duration::from_secs(match self {
            FeedKind::Following => 2 * DAY,
            FeedKind::Notifications => 7 * DAY,
            FeedKind::Articles => 30 * DAY,
        })
    }
}

impl Core {
    /// People the account follows, from its newest contact list in the store.
    pub async fn follows(&self, account: &PublicKey) -> Vec<PublicKey> {
        let filter = Filter::new().author(*account).kind(Kind::ContactList).limit(1);
        match self.store.query(filter).await {
            Ok(events) => events.iter().next().map(|e| e.tags.public_keys().collect()).unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    /// Wait (up to `timeout`) for the account's contact list to arrive.
    async fn wait_for_follows(&self, account: &PublicKey, timeout: Duration) -> Vec<PublicKey> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let follows = self.follows(account).await;
            if !follows.is_empty() || tokio::time::Instant::now() >= deadline {
                return follows;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// Open a feed: build its filter and start the relay subscription.
    pub async fn open_feed(self: &Arc<Self>, kind: FeedKind) -> Result<Feed, CoreError> {
        let account = self.account().await.ok_or(CoreError::SignedOut)?;
        let since = Timestamp::now() - kind.backfill();
        let filter = match kind {
            FeedKind::Following | FeedKind::Articles => {
                let mut authors = self.wait_for_follows(&account, Duration::from_secs(8)).await;
                authors.push(account);
                let kinds = if kind == FeedKind::Following {
                    vec![Kind::TextNote, Kind::Repost, Kind::GenericRepost]
                } else {
                    vec![Kind::LongFormTextNote]
                };
                Filter::new().authors(authors).kinds(kinds)
            }
            FeedKind::Notifications => Filter::new().pubkey(account).kinds([
                Kind::TextNote,
                Kind::Comment,
                Kind::Reaction,
                Kind::Repost,
                Kind::GenericRepost,
                Kind::ZapReceipt,
            ]),
        };
        let feed = Feed { kind, filter: filter.clone(), subscription: Default::default() };
        let live = filter.since(since).limit(500);
        let (core, slot) = (self.clone(), feed.subscription.clone());
        tokio::spawn(async move {
            let started = std::time::Instant::now();
            match core.client.subscribe(live).await {
                Ok(output) => {
                    tracing::debug!("{kind:?} subscribed in {:?}", started.elapsed());
                    *slot.lock().unwrap() = Some(output.id().clone());
                }
                Err(e) => tracing::warn!("couldn't subscribe to {kind:?}: {e}"),
            }
        });
        Ok(feed)
    }

    pub async fn close_feed(&self, feed: &Feed) {
        let id = feed.subscription.lock().unwrap().take();
        if let Some(id) = id {
            let _ = self.client.unsubscribe(&id).await;
        }
    }

    /// A page of a feed from the local store, newest first.
    pub async fn feed_page(&self, feed: &Feed, until: Option<Timestamp>, limit: usize) -> Vec<Event> {
        let mut filter = feed.filter.clone().limit(limit);
        if let Some(until) = until {
            filter = filter.until(until);
        }
        match self.store.query(filter).await {
            Ok(events) => {
                let mut v: Vec<Event> = events.into_iter().collect();
                v.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
                v
            }
            Err(e) => {
                tracing::warn!("store query failed: {e}");
                Vec::new()
            }
        }
    }

    /// Newest profile (kind 0) for each pubkey that's in the store.
    pub async fn profiles(&self, pubkeys: &[PublicKey]) -> Vec<Event> {
        if pubkeys.is_empty() {
            return Vec::new();
        }
        let filter = Filter::new().authors(pubkeys.iter().copied()).kind(Kind::Metadata);
        self.store.query(filter).await.map(|s| s.into_iter().collect()).unwrap_or_default()
    }

    /// Ask relays for profiles we don't have yet. Fire-and-forget; results
    /// arrive through the normal stored-event path.
    pub fn fetch_missing_profiles(self: &Arc<Self>, pubkeys: Vec<PublicKey>) {
        let core = self.clone();
        tokio::spawn(async move {
            let have: HashSet<PublicKey> = core.profiles(&pubkeys).await.iter().map(|e| e.pubkey).collect();
            let missing: Vec<PublicKey> = pubkeys.into_iter().filter(|p| !have.contains(p)).collect();
            for chunk in missing.chunks(200) {
                let filter = Filter::new().authors(chunk.iter().copied()).kind(Kind::Metadata);
                if let Ok(events) = core.client.fetch_events(filter).timeout(Duration::from_secs(8)).await {
                    core.announce(events.into_iter().collect());
                }
            }
        });
    }
}

/// The name to show for a profile event: display_name, then name.
pub fn display_name(profile: &Event) -> Option<String> {
    let meta = Metadata::from_json(&profile.content).ok()?;
    meta.display_name
        .filter(|s| !s.trim().is_empty())
        .or(meta.name.filter(|s| !s.trim().is_empty()))
        .map(|s| s.trim().chars().take(64).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_prefers_display_name_and_trims() {
        let keys = Keys::generate();
        let e = EventBuilder::new(Kind::Metadata, r#"{"name":"raven","display_name":"  Derek  "}"#)
            .finalize(&keys)
            .unwrap();
        assert_eq!(display_name(&e).as_deref(), Some("Derek"));
        let e = EventBuilder::new(Kind::Metadata, r#"{"name":"raven","display_name":""}"#).finalize(&keys).unwrap();
        assert_eq!(display_name(&e).as_deref(), Some("raven"));
        let e = EventBuilder::new(Kind::Metadata, "not json").finalize(&keys).unwrap();
        assert_eq!(display_name(&e), None);
    }
}
