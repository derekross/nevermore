//! Long-form articles (NIP-23, kind 30023) opened for reading.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;

use crate::Core;

/// Where an article is: an event id, or its address (kind:pubkey:d).
#[derive(Debug, Clone, PartialEq)]
pub enum ArticleRef {
    Id(EventId),
    Address(Coordinate),
}

impl ArticleRef {
    /// "<64 hex>" or "<kind>:<pubkey hex>:<d>".
    pub fn parse(spec: &str) -> Option<Self> {
        if let Ok(id) = EventId::from_hex(spec) {
            return Some(Self::Id(id));
        }
        Coordinate::parse(spec).ok().map(Self::Address)
    }

    pub fn spec(&self) -> String {
        match self {
            Self::Id(id) => id.to_hex(),
            Self::Address(c) => format!("{}:{}:{}", c.kind.as_u16(), c.public_key.to_hex(), c.identifier),
        }
    }

    fn filter(&self) -> Filter {
        match self {
            Self::Id(id) => Filter::new().id(*id),
            Self::Address(c) => {
                Filter::new().kind(c.kind).author(c.public_key).identifier(c.identifier.clone()).limit(1)
            }
        }
    }
}

/// How long to wait for a newer version once one has arrived.
const NEWER: Duration = Duration::from_secs(1);

/// An article's address.
pub fn article_address(e: &Event) -> Coordinate {
    Coordinate::new(e.kind, e.pubkey).identifier(e.tags.identifier().unwrap_or_default())
}

impl Core {
    /// The article: from the store when we have it, else from relays (the
    /// author's outbox relays for an address).
    pub async fn article(self: &Arc<Self>, at: &ArticleRef) -> Option<Event> {
        let newest = |events: Vec<Event>| events.into_iter().max_by_key(|e| e.created_at);
        if let Ok(found) = self.store.query(at.filter()).await
            && let Some(e) = newest(found.into_iter().collect())
        {
            return Some(e);
        }
        // An id names one version; an address may have a newer one.
        let settle = if matches!(at, ArticleRef::Id(_)) { Duration::ZERO } else { NEWER };
        newest(self.ask_until(at.filter(), Duration::from_secs(8), settle, |_| true).await.ok()?)
    }

    /// Articles by address from the store alone: never waits for a relay.
    pub async fn stored_articles(&self, at: &[Coordinate]) -> Vec<Event> {
        if at.is_empty() {
            return Vec::new();
        }
        // One read for the lot. It can bring an author's article that only
        // shares its name with another one asked for: left out.
        let filter = Filter::new()
            .kind(Kind::LongFormTextNote)
            .authors(at.iter().map(|c| c.public_key))
            .identifiers(at.iter().map(|c| c.identifier.clone()));
        let found = self.store.query(filter).await.unwrap_or_default();
        found.into_iter().filter(|e| at.contains(&article_address(e))).collect()
    }

    /// Look for articles on their authors' relays, your own, and the ones
    /// the links name. What lands is announced as it lands.
    pub async fn fetch_articles(self: &Arc<Self>, at: &[Coordinate], hints: &[RelayUrl]) -> Vec<Event> {
        if at.is_empty() {
            return Vec::new();
        }
        let filters: Vec<Filter> = at.iter().map(|c| ArticleRef::Address(c.clone()).filter()).collect();
        let all = || {
            let mut left: HashSet<Coordinate> = at.iter().cloned().collect();
            move |e: &Event| {
                left.remove(&article_address(e));
                left.is_empty()
            }
        };
        // Hints come from whoever wrote the link: a few, asked for this and
        // nothing else (see `visits`).
        let mut named = self.visit_relays(hints.iter().cloned(), crate::visits::HINTS, crate::visits::Stay::Once).await;
        named.extend(self.bootstrap_relays.iter().cloned());
        named.sort();
        named.dedup();
        let named = ReqTarget::manual(named.into_iter().map(|r| (r, filters.clone())));
        let wait = Duration::from_secs(8);
        // Whichever has them all first; if neither does, both to the end.
        let routed = self.ask_until(ReqTarget::auto(filters.clone()), wait, NEWER, all());
        let named = self.ask_until(named, wait, NEWER, all());
        tokio::pin!(routed, named);
        let whole = |found: &Vec<Event>| {
            let mut enough = all();
            found.iter().any(&mut enough)
        };
        let (mut found, first_was_routed) = tokio::select! {
            r = &mut routed => (r.unwrap_or_default(), true),
            r = &mut named => (r.unwrap_or_default(), false),
        };
        if !whole(&found) {
            let rest = if first_was_routed { named.await } else { routed.await };
            found.extend(rest.unwrap_or_default());
        }
        // Newest last, so it's the one that stays.
        found.sort_by_key(|e| e.created_at);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ids_and_addresses() {
        let pk = Keys::generate().public_key();
        let spec = format!("30023:{}:my-post", pk.to_hex());
        let r = ArticleRef::parse(&spec).unwrap();
        assert!(matches!(&r, ArticleRef::Address(c) if c.identifier == "my-post"));
        assert_eq!(r.spec(), spec);
        let id = EventId::from_byte_array([3; 32]);
        assert_eq!(ArticleRef::parse(&id.to_hex()), Some(ArticleRef::Id(id)));
        assert!(ArticleRef::parse("garbage").is_none());
    }
}
