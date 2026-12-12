//! Trust providers (NIP-85): a service you choose publishes rank cards
//! (kind 30382) about accounts; Nevermore uses them for people outside your
//! own network, where your web of trust knows nothing. Your providers are in
//! your kind 10040 list (public, or NIP-44-private).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::pow::MiningJob;
use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError, CoreEvent};

pub const KIND_PROVIDERS: u16 = 10040;
pub const KIND_USER_ASSERTION: u16 = 30382;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Provider {
    pub service: String,
    pub relay: String,
    pub private: bool,
}

/// `30382:rank` entries of a provider list.
pub fn rank_providers(tags: &[Tag], private: bool) -> Vec<Provider> {
    tags.iter()
        .filter(|t| t.kind() == "30382:rank")
        .filter_map(|t| {
            let s = t.as_slice();
            let service = PublicKey::parse(s.get(1)?).ok()?;
            Some(Provider { service: service.to_hex(), relay: s.get(2).cloned().unwrap_or_default(), private })
        })
        .collect()
}

/// A rank card's rank, if it's from one of these services and about `d`.
pub fn rank_of(card: &Event, services: &[PublicKey]) -> Option<(PublicKey, u8)> {
    if card.kind.as_u16() != KIND_USER_ASSERTION || !services.contains(&card.pubkey) {
        return None;
    }
    let subject = PublicKey::from_hex(&card.tags.identifier()?).ok()?;
    let rank: u32 = card.tags.iter().find(|t| t.kind() == "rank")?.content()?.trim().parse().ok()?;
    Some((subject, rank.min(100) as u8))
}

impl Core {
    /// Your trust providers for ranks (public and private entries).
    pub async fn trust_providers(&self) -> Vec<Provider> {
        let Ok((list, private)) = self.read_private_list(Kind::from(KIND_PROVIDERS), "trust provider list").await
        else {
            return Vec::new();
        };
        let public: Vec<Tag> = list.map(|l| l.tags.iter().cloned().collect()).unwrap_or_default();
        let mut out = rank_providers(&public, false);
        out.extend(rank_providers(&private.unwrap_or_default(), true));
        out
    }

    /// Rank providers people you follow use (their public 10040 entries),
    /// most used first, without ones you already have: (provider, who uses it).
    pub async fn friends_trust_providers(self: &Arc<Self>) -> Vec<(Provider, Vec<PublicKey>)> {
        let Some(me) = self.account().await else { return Vec::new() };
        let follows = self.follows(&me).await;
        if follows.is_empty() {
            return Vec::new();
        }
        let filter = Filter::new().kind(Kind::from(KIND_PROVIDERS)).authors(follows.clone());
        // Fresh from relays (they're replaceable, one each), then the store.
        if let Ok(events) = self.client.fetch_events(filter.clone()).timeout(Duration::from_secs(5)).await {
            use nm_store::nostr_database::NostrDatabase;
            for e in events {
                let _ = self.store.save_event(&e).await;
            }
        }
        let lists = self.store.query(filter).await.map(|e| e.into_iter().collect::<Vec<_>>()).unwrap_or_default();
        let mine: HashSet<String> = self.trust_providers().await.into_iter().map(|p| p.service).collect();
        let mut by_service: HashMap<String, (Provider, Vec<PublicKey>)> = HashMap::new();
        for list in lists {
            let tags: Vec<Tag> = list.tags.iter().cloned().collect();
            for p in rank_providers(&tags, false) {
                if mine.contains(&p.service) {
                    continue;
                }
                let entry = by_service.entry(p.service.clone()).or_insert_with(|| (p.clone(), Vec::new()));
                if entry.0.relay.is_empty() {
                    entry.0.relay = p.relay.clone();
                }
                if !entry.1.contains(&list.pubkey) {
                    entry.1.push(list.pubkey);
                }
            }
        }
        let mut out: Vec<_> = by_service.into_values().collect();
        out.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.service.cmp(&b.0.service)));
        out.truncate(10);
        out
    }

    /// Add or remove a rank provider (a public entry). Everything else in
    /// the list, public and private, stays as it is.
    pub async fn set_trust_provider(
        self: &Arc<Self>,
        service: &str,
        relay: &str,
        add: bool,
    ) -> Result<Published, CoreError> {
        let service = PublicKey::parse(service.trim().trim_start_matches("nostr:"))
            .map_err(|_| CoreError::Publish("that isn't a valid service key (npub or hex)".into()))?;
        let relay = relay.trim();
        if add && !relay.is_empty() && RelayUrl::parse(relay).is_err() {
            return Err(CoreError::Publish("that relay address isn't valid (wss://…)".into()));
        }
        if !self.lists_ready().await {
            return Err(CoreError::Publish(
                "your lists haven't loaded from your relays yet, so changing this now could erase entries. Try again in a moment."
                    .into(),
            ));
        }
        let (list, _private) = self.read_private_list(Kind::from(KIND_PROVIDERS), "trust provider list").await?;
        let mut tags: Vec<Tag> = list.as_ref().map(|l| l.tags.iter().cloned().collect()).unwrap_or_default();
        let same = |t: &Tag| {
            t.kind() == "30382:rank" && t.as_slice().get(1).is_some_and(|s| PublicKey::parse(s).ok() == Some(service))
        };
        tags.retain(|t| !same(t));
        if add {
            let mut v = vec!["30382:rank".to_string(), service.to_hex()];
            if !relay.is_empty() {
                v.push(relay.to_string());
            }
            tags.push(Tag::parse(v).map_err(|e| CoreError::Publish(e.to_string()))?);
        }
        // The private part (encrypted content) is kept byte for byte.
        let content = list.as_ref().map(|l| l.content.clone()).unwrap_or_default();
        let builder = EventBuilder::new(Kind::from(KIND_PROVIDERS), content).tags(tags);
        let published = self.publish(builder, PowChoice::Off, MiningJob::default()).await?;
        self.trust.write().await.provider_ranks.clear();
        self.start_rank_fetcher().await;
        let _ = self.events.send(CoreEvent::TrustUpdated);
        Ok(published)
    }

    /// The rank a provider gave someone, if it's known yet. Unknown ones are
    /// queued and fetched in batches.
    pub(crate) fn provider_rank(t: &mut crate::trust::TrustState, pk: &PublicKey) -> Option<u8> {
        if !t.provider_on {
            return None;
        }
        if let Some(r) = t.provider_ranks.get(pk) {
            return Some(*r);
        }
        if t.provider_wanted.len() < 2000 {
            t.provider_wanted.insert(*pk);
        }
        None
    }

    /// Fetch queued ranks every couple of seconds while you have providers.
    pub(crate) async fn start_rank_fetcher(self: &Arc<Self>) {
        let providers = self.trust_providers().await;
        let services: Vec<PublicKey> = providers.iter().filter_map(|p| PublicKey::from_hex(&p.service).ok()).collect();
        {
            let mut t = self.trust.write().await;
            t.provider_on = !services.is_empty();
            if t.provider_fetcher || services.is_empty() {
                return;
            }
            t.provider_fetcher = true;
        }
        let mut relays: Vec<RelayUrl> = providers.iter().filter_map(|p| RelayUrl::parse(&p.relay).ok()).collect();
        relays.extend(self.bootstrap_relays.iter().cloned());
        relays.sort();
        relays.dedup();
        let core = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let (on, wanted): (bool, Vec<PublicKey>) = {
                    let mut t = core.trust.write().await;
                    (t.provider_on, t.provider_wanted.drain().collect())
                };
                if !on {
                    core.trust.write().await.provider_fetcher = false;
                    break;
                }
                if wanted.is_empty() {
                    continue;
                }
                let mut got: HashMap<PublicKey, u8> = HashMap::new();
                for chunk in wanted.chunks(200) {
                    let filter = Filter::new()
                        .kind(Kind::from(KIND_USER_ASSERTION))
                        .authors(services.iter().copied())
                        .identifiers(chunk.iter().map(|p| p.to_hex()));
                    let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
                    if let Ok(cards) = core.client.fetch_events(target).timeout(Duration::from_secs(8)).await {
                        // The first provider in your list wins where two disagree.
                        let mut cards: Vec<Event> = cards.into_iter().collect();
                        cards.sort_by_key(|c| services.iter().position(|s| *s == c.pubkey).unwrap_or(usize::MAX));
                        for c in &cards {
                            if let Some((who, rank)) = rank_of(c, &services) {
                                got.entry(who).or_insert(rank);
                            }
                        }
                    }
                }
                let asked: HashSet<PublicKey> = wanted.into_iter().collect();
                {
                    let mut t = core.trust.write().await;
                    if t.provider_ranks.len() > 50_000 {
                        t.provider_ranks.clear();
                    }
                    // No card: rank 0 (asked once, not again this session).
                    for who in asked {
                        let r = got.get(&who).copied().unwrap_or(0);
                        t.provider_ranks.insert(who, r);
                    }
                }
                if !got.is_empty() {
                    let _ = core.events.send(CoreEvent::TrustUpdated);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_cards_from_chosen_services_only() {
        let (service, other, who) = (Keys::generate(), Keys::generate(), Keys::generate().public_key());
        let card = |k: &Keys, rank: &str| {
            EventBuilder::new(Kind::from(30382), "")
                .tags([Tag::identifier(who.to_hex()), Tag::parse(["rank", rank]).unwrap()])
                .finalize(k)
                .unwrap()
        };
        let services = vec![service.public_key()];
        assert_eq!(rank_of(&card(&service, "89"), &services), Some((who, 89)));
        assert_eq!(rank_of(&card(&service, "400"), &services), Some((who, 100)), "capped");
        assert_eq!(rank_of(&card(&other, "89"), &services), None, "not a provider you chose");
        let list = [
            Tag::parse(["30382:rank", &service.public_key().to_hex(), "wss://r.example"]).unwrap(),
            Tag::parse(["30382:followers", &service.public_key().to_hex()]).unwrap(),
            Tag::parse(["30382:rank", "not-a-key"]).unwrap(),
        ];
        let p = rank_providers(&list, false);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].relay, "wss://r.example");
    }
}
