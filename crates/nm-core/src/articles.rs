//! Long-form articles (NIP-23, kind 30023) opened for reading.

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
        let events = self.client.fetch_events(at.filter()).timeout(Duration::from_secs(8)).await.ok()?;
        let found = newest(events.into_iter().collect())?;
        self.announce(vec![found.clone()]);
        Some(found)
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
