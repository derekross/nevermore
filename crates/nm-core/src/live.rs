//! Live streams (NIP-53 kind 30311, e.g. zap.stream): the stream event and
//! its chat (kind 1311, tagged with the stream's address).

use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;

use crate::pow::MiningJob;
use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

/// A stream's address from `30311:<pubkey>:<d>` or an naddr.
pub fn parse_address(spec: &str) -> Option<Coordinate> {
    let s = spec.trim().trim_start_matches("nostr:");
    let c = if s.starts_with("naddr1") {
        match Nip19::from_bech32(s).ok()? {
            Nip19::Coordinate(c) => c.coordinate,
            _ => return None,
        }
    } else {
        Coordinate::parse(s).ok()?
    };
    matches!(c.kind.as_u16(), 30311 | 30312).then_some(c)
}

/// Who's hosting: the `p` tag marked host, else the event's author (some
/// services sign the event for the streamer). When the two differ this is
/// only the signer's word: see `Core::host_confirmed` before trusting it.
pub fn host(e: &Event) -> PublicKey {
    e.tags
        .iter()
        .filter(|t| t.kind() == "p")
        .find(|t| t.as_slice().get(3).is_some_and(|r| r.eq_ignore_ascii_case("host")))
        .and_then(|t| t.content())
        .and_then(|h| PublicKey::from_hex(h).ok())
        .unwrap_or(e.pubkey)
}

/// The stream's playable URL (HLS), if it has one we can play.
pub fn stream_url(e: &Event) -> Option<String> {
    e.tags
        .iter()
        .filter(|t| t.kind() == "streaming")
        .filter_map(|t| t.content())
        // Played without asking when you trust the host: public and
        // encrypted only.
        .find(|u| crate::network::public_web(u))
        .map(String::from)
}

fn relays_of(e: &Event) -> Vec<RelayUrl> {
    e.tags
        .iter()
        .filter(|t| t.kind() == "relays")
        .flat_map(|t| t.as_slice().iter().skip(1))
        .filter_map(|u| RelayUrl::parse(u).ok())
        .take(6)
        .collect()
}

impl Core {
    /// Whether the stream's host is who it says. Anyone can publish a
    /// stream naming someone else as host, so the name counts only when the
    /// host signed it themself, or it's signed by you, someone you follow,
    /// or someone they follow (a streaming service your network uses).
    pub async fn host_confirmed(&self, stream: &Event) -> bool {
        let signer = stream.pubkey;
        if host(stream) == signer {
            return true;
        }
        let Some(me) = self.account().await else { return false };
        if signer == me || self.follows(&me).await.contains(&signer) {
            return true;
        }
        matches!(self.trust.read().await.graph.score(&signer).hop, nm_trust::wot::Hop::FollowOfFollow)
    }

    /// The newest version of a stream event (store, then relays).
    pub async fn live_event(&self, at: &Coordinate) -> Option<Event> {
        let filter = Filter::new().author(at.public_key).kind(at.kind).identifier(&at.identifier).limit(1);
        let local = self.store.query(filter.clone()).await.ok().and_then(|s| s.into_iter().next());
        let mut targets = self.bootstrap_relays.clone();
        targets.extend(self.discovery_relays.iter().cloned());
        let target = ReqTarget::manual(targets.iter().map(|r| (r.clone(), vec![filter.clone()])));
        let remote = self
            .client
            .fetch_events(target)
            .timeout(Duration::from_secs(6))
            .await
            .ok()
            .and_then(|s| s.into_iter().max_by_key(|e| e.created_at));
        match (local, remote) {
            (Some(l), Some(r)) => Some(if r.created_at > l.created_at { r } else { l }),
            (l, r) => r.or(l),
        }
    }

    /// Chat so far (oldest first), and keep it coming (live subscription).
    pub async fn live_chat(&self, stream: &Event) -> Vec<Event> {
        let a = Coordinate::new(stream.kind, stream.pubkey).identifier(stream.tags.identifier().unwrap_or_default());
        // Chat, zaps, raids (1312) and clips (1313).
        let filter = Filter::new()
            .kinds([Kind::from(1311), Kind::from(1312), Kind::from(1313), Kind::ZapReceipt])
            .coordinate(&a)
            .limit(200);
        // The stream names its relays: visited for its chat only.
        let mut relays = relays_of(stream);
        relays.extend(self.bootstrap_relays.iter().cloned());
        relays.sort();
        relays.dedup();
        let relays = self.visit_relays(relays, 6, crate::visits::Stay::Live).await;
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
        let mut chat: Vec<Event> = match self.client.fetch_events(target).timeout(Duration::from_secs(8)).await {
            Ok(evs) => evs.into_iter().collect(),
            Err(_) => self.store.query(filter.clone()).await.map(|s| s.into_iter().collect()).unwrap_or_default(),
        };
        let live = filter.limit(0).since(Timestamp::now());
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![live.clone()])));
        let _ = self.client.subscribe(target).await;
        chat.sort_by_key(|e| e.created_at);
        chat
    }

    /// The stream's zap goal (NIP-75 kind 9041, named by its `goal` tag):
    /// what it's for, the target, and what genuine zaps to it add up to.
    pub async fn stream_goal(&self, stream: &Event) -> Option<Goal> {
        let id = stream.tags.iter().find(|t| t.kind() == "goal").and_then(|t| t.content())?;
        let id = EventId::from_hex(id).ok()?;
        let mut relays = relays_of(stream);
        relays.extend(self.bootstrap_relays.iter().cloned());
        relays.sort();
        relays.dedup();
        let ask = |f: Filter| {
            let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![f.clone()])));
            self.client.fetch_events(target).timeout(Duration::from_secs(6))
        };
        let goal = match self.event(&id).await {
            Some(e) => e,
            None => ask(Filter::new().id(id).kind(Kind::from(9041))).await.ok()?.into_iter().next()?,
        };
        if goal.kind.as_u16() != 9041 || goal.id != id {
            return None;
        }
        let target_msats: u64 = goal.tags.iter().find(|t| t.kind() == "amount")?.content()?.parse().ok()?;
        let receipts: Vec<Event> = ask(Filter::new().kind(Kind::ZapReceipt).event(id).limit(500))
            .await
            .map(|e| e.into_iter().collect())
            .unwrap_or_default();
        // Genuine zaps only (you opened this stream: the goal owner's wallet
        // is looked up): a receipt anyone made up doesn't fill the goal.
        let mut seen = std::collections::HashSet::new();
        let mut raised_msats: u64 = 0;
        for r in receipts.iter().filter(|r| seen.insert(r.id)) {
            if let Some(f) = self.zap_counted(r, true).await
                && f.event == Some(id)
            {
                raised_msats += f.msats;
            }
        }
        Some(Goal {
            description: goal.content.trim().chars().take(200).collect(),
            target_sats: target_msats / 1000,
            raised_sats: raised_msats / 1000,
        })
    }

    /// Say something in a stream's chat.
    pub async fn send_live_chat(self: &Arc<Self>, stream: &Event, text: &str) -> Result<Published, CoreError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(CoreError::Publish("the message is empty".into()));
        }
        let a = Coordinate::new(stream.kind, stream.pubkey).identifier(stream.tags.identifier().unwrap_or_default());
        let relay = relays_of(stream).into_iter().next();
        let tag = match &relay {
            Some(r) => Tag::parse(["a", &a.to_string(), r.as_str(), "root"]),
            None => Tag::parse(["a", &a.to_string(), "", "root"]),
        }
        .map_err(|e| CoreError::Publish(e.to_string()))?;
        let builder = EventBuilder::new(Kind::from(1311), text.chars().take(2000).collect::<String>()).tag(tag);
        let p = self.publish(builder, PowChoice::Off, MiningJob::default()).await?;
        // The stream's own relays, where its chat lives.
        let relays = relays_of(stream);
        if !relays.is_empty() {
            let _ = self.client.send_event(&p.event).to(relays).await;
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_stream_link_opens_in_the_live_view() {
        // A note linking a stream (nostr:naddr…): the app turns it into
        // "live:<kind:pubkey:d>", which must parse back to the same stream.
        let naddr = "naddr1qqjrxdty8p3nsdny943njvek956rwvnp94skyepk943nzvf4xgcnyce5xq6rqqgwwaehxw309ahx7uewd3hkctczyrm2yku87lnmajdxj83hs5d3k4a8kj06qza5xy5qxqcq9gltefyfzqcyqqq8vecf2t26l";
        let Some(crate::LinkTarget::Address(c)) = crate::resolve_link(&format!("nostr:{naddr}")) else {
            panic!("an naddr is an address")
        };
        assert_eq!(c.kind.as_u16(), 30311);
        let back = parse_address(&c.to_string()).expect("the live view reads it");
        assert_eq!(back, c);
        assert_eq!(back.identifier, "35d8c86d-c936-472a-abd6-c115212c4040");
    }

    #[test]
    fn streams_parse_and_name_their_host() {
        let service = Keys::generate();
        let streamer = Keys::generate().public_key();
        let e = EventBuilder::new(Kind::from(30311), "")
            .tags([
                Tag::identifier("s1"),
                Tag::parse(["streaming", "https://cdn.test/live.m3u8"]).unwrap(),
                Tag::parse(["p", &streamer.to_hex(), "", "Host"]).unwrap(),
                Tag::parse(["relays", "wss://relay.test", "wss://two.test"]).unwrap(),
            ])
            .finalize(&service)
            .unwrap();
        assert_eq!(host(&e), streamer);
        assert_eq!(stream_url(&e).as_deref(), Some("https://cdn.test/live.m3u8"));
        assert_eq!(relays_of(&e).len(), 2);
        let spec = format!("30311:{}:s1", service.public_key().to_hex());
        assert_eq!(parse_address(&spec).unwrap().identifier, "s1");
        assert!(parse_address(&format!("30023:{}:x", service.public_key().to_hex())).is_none());
    }
}

/// A stream's zap goal (NIP-75).
#[derive(Debug, Clone, PartialEq)]
pub struct Goal {
    pub description: String,
    pub target_sats: u64,
    pub raised_sats: u64,
}
