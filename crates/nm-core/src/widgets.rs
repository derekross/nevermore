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
    /// Two of those, best known first.
    pub known: Vec<PublicKey>,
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
    /// The host is only named by whoever published this, and that isn't
    /// anyone your network knows.
    pub unconfirmed: bool,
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
    /// The same counts for each local calendar day, oldest first; the
    /// last is today.
    pub days: Vec<Day>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Day {
    pub notes: u32,
    pub replies: u32,
    pub reactions: u32,
    pub reposts: u32,
    pub zaps: u32,
    pub sats: u64,
}

/// Where `at` falls among the seven local days ending today (0 = six days
/// ago, 6 = today), for a clock `utc_offset` seconds east of UTC.
fn day_index(at: u64, now: u64, utc_offset: i64) -> Option<usize> {
    let day = |t: u64| (t as i64 + utc_offset).div_euclid(86_400);
    let back = day(now) - day(at);
    (0..7).contains(&back).then(|| (6 - back) as usize)
}

/// The start of the oldest of those seven local days (unix seconds).
fn week_start(now: u64, utc_offset: i64) -> u64 {
    let local = now as i64 + utc_offset;
    (local - local.rem_euclid(86_400) - 6 * 86_400 - utc_offset).max(0) as u64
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
        let _ = self.ask(filter, Duration::from_secs(8)).await;
    }

    /// People your follows follow (at least two of them), not muted and not
    /// closed by you (`hide_suggestion`). With TrustR, its highest scores
    /// come first, then who most of your follows follow.
    pub async fn suggest_people(self: &std::sync::Arc<Self>, limit: usize) -> Vec<Suggestion> {
        // Right after start the web of trust is still being built.
        for _ in 0..40 {
            if self.trust.read().await.ready {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let mutes = self.mutes().await;
        let hidden: std::collections::HashSet<String> = self.prefs().await.hidden_suggestions.into_iter().collect();
        let picks = {
            use nm_trust::provider::{RankCards, TrustProvider, recommend};
            let me = self.account().await;
            let t = self.trust.read().await;
            match t.trustr.as_ref().filter(|r| Some(r.owner) == me) {
                Some(r) => {
                    crate::beyond::order(&r.ranks, &t.graph, |pk| Some(*pk) == me || t.graph.followed_by(pk) < 2)
                        .into_iter()
                        .map(|pk| (pk, t.graph.followed_by(&pk)))
                        .collect()
                }
                None => {
                    let cards = RankCards(&t.provider_ranks);
                    let providers: [&dyn TrustProvider; 2] = [&t.graph, &cards];
                    recommend(&providers, limit * 2 + hidden.len().min(limit * 8))
                }
            }
        };
        let mut out = Vec::new();
        for (pk, followed_by) in
            picks.into_iter().filter(|(pk, _)| !mutes.people.contains(pk) && !hidden.contains(&pk.to_hex())).take(limit)
        {
            let mut known = self.standing(&pk).await.map(|s| s.followed_by).unwrap_or_default();
            known.truncate(2);
            out.push(Suggestion { pubkey: pk.to_hex(), followed_by, known });
        }
        out
    }

    /// Close someone in "People to follow": kept in your settings (synced
    /// with them, if you sync), so they're never suggested again.
    pub async fn hide_suggestion(self: &std::sync::Arc<Self>, pk: PublicKey) -> Result<(), crate::CoreError> {
        let mut prefs = self.prefs().await;
        let hex = pk.to_hex();
        if !prefs.hidden_suggestions.contains(&hex) {
            prefs.hidden_suggestions.push(hex);
            self.set_prefs(prefs).await?;
        }
        Ok(())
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
        if let Ok(more) = self.ask(target, Duration::from_secs(6)).await {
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
                let near = |p: &PublicKey| {
                    *p == me
                        || follows.contains(p)
                        || matches!(graph.graph.score(p).hop, nm_trust::wot::Hop::FollowOfFollow)
                };
                // A stranger naming someone you follow as host isn't shown
                // as theirs.
                let unconfirmed = host != e.pubkey && !near(&e.pubkey);
                near(&host).then(|| LiveNow {
                    unconfirmed,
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
            l.unconfirmed || !pk.is_some_and(|p| follows.contains(&p) || p == me)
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
    /// Your week: the seven local calendar days ending today, for a clock
    /// `utc_offset` seconds east of UTC.
    pub async fn my_week(&self, utc_offset: i64) -> Week {
        let Some(me) = self.account().await else { return Week::default() };
        let now = Timestamp::now().as_secs();
        let since = Timestamp::from(week_start(now, utc_offset));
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
        let mut w = Week { notes: mine.len() as u32, days: vec![Day::default(); 7], ..Default::default() };
        let day_of = |e: &Event| day_index(e.created_at.as_secs(), now, utc_offset);
        for e in &mine {
            if let Some(d) = day_of(e) {
                w.days[d].notes += 1;
            }
        }
        let mut score: HashMap<EventId, u32> = HashMap::new();
        for e in back.iter().filter(|e| e.pubkey != me) {
            let target = e.tags.event_ids().last();
            let mut spare = Day::default();
            let day = match day_of(e) {
                Some(d) => &mut w.days[d],
                None => &mut spare,
            };
            match e.kind {
                Kind::Reaction => {
                    w.reactions += 1;
                    day.reactions += 1;
                }
                Kind::Repost | Kind::GenericRepost => {
                    w.reposts += 1;
                    day.reposts += 1;
                }
                Kind::ZapReceipt => {
                    if let Some(facts) = self.zap_counted(e, false).await {
                        w.zaps += 1;
                        w.sats += facts.msats / 1000;
                        day.zaps += 1;
                        day.sats += facts.msats / 1000;
                    }
                }
                _ => {
                    w.replies += 1;
                    day.replies += 1;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_follow_the_local_calendar() {
        // 2026-12-14 15:00 UTC is 10:00 in New York (UTC-5).
        let now = 1_797_260_400;
        let ny = -5 * 3600;
        assert_eq!(day_index(now, now, ny), Some(6));
        // 04:59 UTC on the 14th is still the 13th in New York.
        assert_eq!(day_index(now - 10 * 3600 - 60, now, ny), Some(5));
        assert_eq!(day_index(now - 10 * 3600 + 60, now, ny), Some(6));
        // The week starts at local midnight six days back, and nothing before it counts.
        let start = week_start(now, ny);
        assert_eq!((start as i64 + ny).rem_euclid(86_400), 0);
        assert_eq!(day_index(start, now, ny), Some(0));
        assert_eq!(day_index(start - 1, now, ny), None);
        assert_eq!(day_index(now + 86_400, now, ny), None);
    }
}
