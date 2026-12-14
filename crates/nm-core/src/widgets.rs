//! Widget columns: small views built from what's already known (the store,
//! your web of trust), not feeds. People to follow, live now, your week,
//! trending in your network, read later.

use std::collections::HashMap;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::Core;

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub pubkey: String,
    /// How many people you follow follow them.
    pub followed_by: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveNow {
    /// `30311:<pubkey>:<d>` (or 30312 for rooms).
    pub address: String,
    pub title: String,
    pub host: String,
    pub image: String,
    pub viewers: u32,
    pub room: bool,
    /// Scheduled, not started yet.
    pub planned: bool,
    /// When it started, or starts (unix seconds).
    pub starts: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Week {
    pub replies: u32,
    pub reactions: u32,
    pub reposts: u32,
    pub zaps: u32,
    pub sats: u64,
    pub notes: u32,
    /// Your post with the most reactions, reposts and zaps.
    pub best: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Trending {
    /// Hashtags people you follow used, with how many of them used each.
    pub hashtags: Vec<(String, u32)>,
    /// Note ids people you follow reacted to or reposted most.
    pub notes: Vec<(String, u32)>,
}

fn tag<'a>(e: &'a Event, n: &str) -> Option<&'a str> {
    e.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content())
}

impl Core {
    /// Fetch what a widget counts from relays first (it lands in the
    /// store), so it doesn't depend on which columns happened to load.
    async fn warm(&self, filter: Filter) {
        let _ = self.client.fetch_events(filter).timeout(Duration::from_secs(8)).await;
    }

    /// People your follows follow (at least two of them), not muted.
    pub async fn suggest_people(&self, limit: usize) -> Vec<Suggestion> {
        // Right after start the web of trust is still being built.
        for _ in 0..40 {
            if self.trust.read().await.ready {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let mutes = self.mutes().await;
        let picks = {
            use nm_trust::provider::{RankCards, TrustProvider, recommend};
            let t = self.trust.read().await;
            let cards = RankCards(&t.provider_ranks);
            let providers: [&dyn TrustProvider; 2] = [&t.graph, &cards];
            recommend(&providers, limit * 2)
        };
        picks
            .into_iter()
            .filter(|(pk, _)| !mutes.people.contains(pk))
            .take(limit)
            .map(|(pk, n)| Suggestion { pubkey: pk.to_hex(), followed_by: n })
            .collect()
    }

    /// Streams live now and open rooms, hosted by you or people you follow
    /// (or their follows); then what's planned for the coming week, soonest
    /// first.
    pub async fn live_now(&self) -> Vec<LiveNow> {
        let Some(me) = self.account().await else { return Vec::new() };
        let follows = self.follows(&me).await;
        let now = Timestamp::now();
        // Live ones were updated in the last 12 hours (older "live" ones were
        // left on by mistake); plans can be made a couple of weeks ahead.
        let recent = now - Duration::from_secs(12 * 3600);
        let filter = Filter::new()
            .kinds([Kind::from(30311), Kind::from(30312)])
            .since(now - Duration::from_secs(14 * 24 * 3600))
            .limit(500);
        let mut found: Vec<Event> =
            self.store.query(filter.clone()).await.map(|s| s.into_iter().collect()).unwrap_or_default();
        let mut relays = self.bootstrap_relays.clone();
        relays.extend(self.discovery_relays.iter().cloned());
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
        if let Ok(more) = self.client.fetch_events(target).timeout(Duration::from_secs(6)).await {
            found.extend(more);
        }
        // Newest version of each.
        let mut latest: HashMap<String, Event> = HashMap::new();
        for e in found {
            let a = format!("{}:{}:{}", e.kind.as_u16(), e.pubkey.to_hex(), e.tags.identifier().unwrap_or_default());
            match latest.get(&a) {
                Some(old) if old.created_at >= e.created_at => {}
                _ => {
                    latest.insert(a, e);
                }
            }
        }
        let graph = self.trust.read().await;
        let mut out: Vec<LiveNow> = latest
            .into_iter()
            .filter_map(|(a, e)| {
                let starts: u64 = tag(&e, "starts").and_then(|s| s.parse().ok()).unwrap_or(e.created_at.as_secs());
                let planned = match tag(&e, "status") {
                    Some("live" | "open") if e.created_at >= recent => false,
                    // Starting within the week (or just now, running late).
                    Some("planned") if starts + 3600 >= now.as_secs() && starts <= now.as_secs() + 7 * 24 * 3600 => {
                        true
                    }
                    _ => return None,
                };
                let host = crate::live::host(&e);
                let near = host == me
                    || follows.contains(&host)
                    || matches!(graph.graph.score(&host).hop, nm_trust::wot::Hop::FollowOfFollow);
                near.then(|| LiveNow {
                    address: a,
                    title: tag(&e, "title").unwrap_or("Untitled").chars().take(120).collect(),
                    host: host.to_hex(),
                    image: tag(&e, "image")
                        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
                        .unwrap_or("")
                        .to_string(),
                    viewers: tag(&e, "current_participants").and_then(|v| v.parse().ok()).unwrap_or(0),
                    room: e.kind.as_u16() == 30312,
                    planned,
                    starts,
                })
            })
            .collect();
        let close = |l: &LiveNow| {
            let pk = PublicKey::from_hex(&l.host).ok();
            !pk.is_some_and(|p| follows.contains(&p) || p == me)
        };
        let (mut upcoming, mut live): (Vec<LiveNow>, Vec<LiveNow>) = out.drain(..).partition(|l| l.planned);
        // Live: people you follow first, then by audience. Upcoming: soonest.
        live.sort_by_key(|l| (close(l), std::cmp::Reverse(l.viewers)));
        live.truncate(20);
        upcoming.sort_by_key(|l| (l.starts, close(l)));
        upcoming.truncate(8);
        live.extend(upcoming);
        live
    }

    /// Your last seven days: what you posted and what came back.
    pub async fn my_week(&self) -> Week {
        let Some(me) = self.account().await else { return Week::default() };
        let since = Timestamp::now() - Duration::from_secs(7 * 24 * 3600);
        let _ = tokio::join!(
            self.warm(
                Filter::new()
                    .author(me)
                    .kinds([Kind::TextNote, Kind::Comment, Kind::LongFormTextNote])
                    .since(since)
                    .limit(500)
            ),
            self.warm(
                Filter::new()
                    .pubkey(me)
                    .kinds([
                        Kind::TextNote,
                        Kind::Comment,
                        Kind::Reaction,
                        Kind::Repost,
                        Kind::GenericRepost,
                        Kind::ZapReceipt
                    ])
                    .since(since)
                    .limit(2000)
            ),
        );
        let mine: Vec<Event> = self
            .store
            .query(
                Filter::new()
                    .author(me)
                    .kinds([Kind::TextNote, Kind::Comment, Kind::LongFormTextNote])
                    .since(since)
                    .limit(1000),
            )
            .await
            .map(|s| s.into_iter().collect())
            .unwrap_or_default();
        let back: Vec<Event> = self
            .store
            .query(
                Filter::new()
                    .pubkey(me)
                    .kinds([
                        Kind::TextNote,
                        Kind::Comment,
                        Kind::Reaction,
                        Kind::Repost,
                        Kind::GenericRepost,
                        Kind::ZapReceipt,
                    ])
                    .since(since)
                    .limit(5000),
            )
            .await
            .map(|s| s.into_iter().collect())
            .unwrap_or_default();
        let mut w = Week { notes: mine.len() as u32, ..Default::default() };
        let mut score: HashMap<EventId, u32> = HashMap::new();
        for e in back.iter().filter(|e| e.pubkey != me) {
            let target = e.tags.event_ids().last();
            match e.kind {
                Kind::Reaction => w.reactions += 1,
                Kind::Repost | Kind::GenericRepost => w.reposts += 1,
                Kind::ZapReceipt => {
                    let facts = match self.verify_zap(e).await {
                        Ok(Some(f)) => Some(f),
                        Ok(None) => crate::zaps::check_receipt(e).ok(),
                        Err(_) => None,
                    };
                    if let Some(facts) = facts {
                        w.zaps += 1;
                        w.sats += facts.msats / 1000;
                    }
                }
                _ => w.replies += 1,
            }
            if let Some(t) = target
                && mine.iter().any(|m| m.id == t)
            {
                *score.entry(t).or_default() += 1;
            }
        }
        w.best = score.into_iter().max_by_key(|(_, n)| *n).map(|(id, _)| id.to_hex());
        w
    }

    /// What people you follow are talking about (hashtags) and passing
    /// around (notes they reacted to or reposted), over the last `hours`.
    pub async fn trending(&self, hours: u64) -> Trending {
        let Some(me) = self.account().await else { return Trending { hashtags: vec![], notes: vec![] } };
        let follows = self.follows(&me).await;
        let since = Timestamp::now() - Duration::from_secs(hours * 3600);
        self.warm(
            Filter::new()
                .authors(follows.iter().copied().take(1000))
                .kinds([Kind::TextNote, Kind::Reaction, Kind::Repost, Kind::GenericRepost])
                .since(since)
                .limit(3000),
        )
        .await;
        let recent: Vec<Event> = self
            .store
            .query(
                Filter::new()
                    .authors(follows.iter().copied().take(2000))
                    .kinds([Kind::TextNote, Kind::Reaction, Kind::Repost, Kind::GenericRepost])
                    .since(since)
                    .limit(5000),
            )
            .await
            .map(|s| s.into_iter().collect())
            .unwrap_or_default();
        let mutes = self.mutes().await;
        let mut tags: HashMap<String, std::collections::HashSet<PublicKey>> = HashMap::new();
        let mut notes: HashMap<EventId, std::collections::HashSet<PublicKey>> = HashMap::new();
        for e in &recent {
            if e.kind == Kind::TextNote {
                for t in e.tags.hashtags() {
                    let t = t.to_lowercase();
                    if !mutes.hashtags.contains(&t) {
                        tags.entry(t).or_default().insert(e.pubkey);
                    }
                }
            } else if let Some(id) = e.tags.event_ids().last()
                && !mutes.threads.contains(&id)
            {
                notes.entry(id).or_default().insert(e.pubkey);
            }
        }
        let mut hashtags: Vec<(String, u32)> =
            tags.into_iter().map(|(t, who)| (t, who.len() as u32)).filter(|(_, n)| *n >= 2).collect();
        hashtags.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        hashtags.truncate(12);
        let mut top: Vec<(String, u32)> =
            notes.into_iter().map(|(id, who)| (id.to_hex(), who.len() as u32)).filter(|(_, n)| *n >= 2).collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        top.truncate(10);
        Trending { hashtags, notes: top }
    }

    /// Articles you bookmarked, newest bookmark first (as stored).
    pub async fn read_later(&self) -> Vec<Event> {
        let Ok(ids) = self.bookmarks().await else { return Vec::new() };
        let mut out = Vec::new();
        for id in ids {
            if let Some(e) = self.event(&id).await
                && e.kind == Kind::LongFormTextNote
            {
                out.push(e);
            }
        }
        out.sort_by_key(|e| std::cmp::Reverse(e.created_at));
        out
    }

    /// Searches you kept as columns (any deck), with how many matches
    /// arrived in the last day and the newest one.
    pub async fn saved_searches(&self) -> Vec<SavedSearch> {
        let decks = self.decks().await;
        let mutes = self.mutes().await;
        let mut out: Vec<SavedSearch> = Vec::new();
        for deck in &decks.decks {
            for column in &deck.columns {
                let Some(spec) = column.as_spec() else { continue };
                for q in &spec.sources {
                    let Some(query) = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) else { continue };
                    if out.iter().any(|s| s.query.eq_ignore_ascii_case(query)) {
                        continue;
                    }
                    let kinds: Vec<Kind> = if q.kinds.is_empty() {
                        vec![Kind::TextNote, Kind::LongFormTextNote]
                    } else {
                        q.kinds.iter().map(|k| Kind::from(*k)).collect()
                    };
                    let day = Timestamp::from_secs(Timestamp::now().as_secs().saturating_sub(86_400));
                    let f = Filter::new().search(query).kinds(kinds).since(day).limit(200);
                    let mut found: Vec<Event> =
                        self.store.query(f).await.map(|e| e.into_iter().collect()).unwrap_or_default();
                    found.retain(|e| !mutes.hides(e));
                    found.sort_by_key(|e| std::cmp::Reverse(e.created_at));
                    out.push(SavedSearch {
                        query: query.to_string(),
                        column: column.title.clone(),
                        today: found.len(),
                        newest: found.into_iter().next(),
                    });
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct SavedSearch {
    pub query: String,
    /// The column it's in.
    pub column: String,
    /// Matches stored in the last 24 hours.
    pub today: usize,
    pub newest: Option<Event>,
}
