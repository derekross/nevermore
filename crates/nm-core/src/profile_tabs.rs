//! Profile tabs: which ones a person has, the feed behind each, their
//! follows and followers, and the About tab.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::Core;
use crate::feedspec::{FeedSpec, PostFilters, Query, Replies};

/// Tabs in their default order. `optional` ones show only when the person
/// has that kind of content.
pub const TABS: &[(&str, &str, bool)] = &[
    ("notes", "Notes", false),
    ("replies", "Replies", false),
    ("media", "Media", false),
    ("articles", "Articles", false),
    ("highlights", "Highlights", true),
    ("curation", "Curation", true),
    ("live", "Live & video", true),
    ("builder", "Builder", true),
    ("market", "Market & events", true),
    ("following", "Following", false),
    ("followers", "Followers", false),
    ("about", "About", false),
];

const HIGHLIGHTS: &[u16] = &[9802];
const CURATION: &[u16] = &[crate::feedspec::KIND_COLUMN, 39089, 30000, 36767, 30030];
const LIVE: &[u16] = &[30311, 30312, 21, 22, 34235, 34236];
const BUILDER: &[u16] = &[30617, 32267, 35128, 15128, 1621, 1617];
const MARKET: &[u16] = &[30402, 31922, 31923, 1068];

/// Apply your order and hidden tabs. About can't be hidden (it's where
/// trust and safety information lives).
pub fn arrange(available: &[String], order: &[String], hidden: &[String]) -> Vec<String> {
    let mut out: Vec<String> = order.iter().filter(|t| available.contains(t)).cloned().collect();
    for t in available {
        if !out.contains(t) {
            // Not in your saved order (e.g. new): its default neighbour decides.
            let default_pos = TABS.iter().position(|(k, _, _)| k == t).unwrap_or(usize::MAX);
            let at = out
                .iter()
                .position(|o| TABS.iter().position(|(k, _, _)| k == o).unwrap_or(usize::MAX) > default_pos)
                .unwrap_or(out.len());
            out.insert(at, t.clone());
        }
    }
    out.retain(|t| t == "about" || !hidden.contains(t));
    out
}

pub fn label(tab: &str) -> &'static str {
    TABS.iter().find(|(k, _, _)| *k == tab).map(|(_, l, _)| *l).unwrap_or("")
}

fn kinds_of(tab: &str) -> &'static [u16] {
    match tab {
        "highlights" => HIGHLIGHTS,
        "curation" => CURATION,
        "live" => LIVE,
        "builder" => BUILDER,
        "market" => MARKET,
        _ => &[],
    }
}

/// The feed behind a profile tab (`None` for Following/Followers/About).
pub fn tab_spec(pk: &PublicKey, tab: &str) -> Option<FeedSpec> {
    let me = vec![pk.to_hex()];
    let q = |kinds: &[u16]| Query { kinds: kinds.to_vec(), authors: me.clone(), ..Default::default() };
    let (sources, filters) = match tab {
        "notes" => (vec![q(&[1, 6, 16, 1222])], PostFilters { replies: Replies::Hide, ..Default::default() }),
        "replies" => (vec![q(&[1, 1111, 1244])], PostFilters { replies: Replies::Only, ..Default::default() }),
        "media" => (vec![q(&[1, 20, 21, 22, 34235, 34236])], PostFilters { media_only: true, ..Default::default() }),
        "articles" => (vec![q(&[30023])], PostFilters::default()),
        "live" => {
            // Streams name their host in a `p` tag (the service may sign them).
            let mut hosted = Query { kinds: vec![30311, 30312], ..Default::default() };
            hosted.tags.insert("p".into(), me.clone());
            (vec![q(LIVE), hosted], PostFilters::default())
        }
        "highlights" | "curation" | "builder" | "market" => (vec![q(kinds_of(tab))], PostFilters::default()),
        _ => return None,
    };
    Some(FeedSpec { title: tab.into(), sources, filters, ..Default::default() })
}

#[derive(Debug, Clone, Serialize)]
pub struct PersonRow {
    pub pubkey: String,
    pub name: String,
    pub picture: String,
    pub nip05: String,
    pub you_follow: bool,
    pub follows_you: bool,
    pub is_you: bool,
    /// Your trust score for them (0–100).
    pub rank: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct Vouch {
    pub by: String,
    pub by_name: String,
    pub about: String,
    pub about_name: String,
    pub state: String,
    pub note: String,
    pub at: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct About {
    pub rank: u8,
    /// "you", "follow", "network", "unknown".
    pub relation: String,
    /// How many people you follow follow them.
    pub followed_by: u32,
    /// How many people you follow muted or reported them.
    pub flagged_by: u32,
    pub follows_you: bool,
    pub following_count: usize,
    pub write_relays: Vec<String>,
    pub read_relays: Vec<String>,
    pub zaps_received: usize,
    pub sats_received: u64,
    pub vouches_received: Vec<Vouch>,
    pub vouches_given: Vec<Vouch>,
    pub first_seen: Option<u64>,
    /// What they say they can verify (kind 11871), in words, and their note.
    pub verifies: Vec<String>,
    pub verifies_note: String,
}

impl Core {
    /// Their profile, relay lists and theme, fetched so names and outbox
    /// routing work (also done when a profile column opens).
    pub fn prefetch_profile(self: &Arc<Self>, pk: PublicKey) {
        let lists = Filter::new().author(pk).kinds([
            Kind::Metadata,
            Kind::RelayList,
            Kind::BlossomServerList,
            Kind::ContactList,
            Kind::Custom(crate::KIND_ACTIVE_THEME),
            Kind::from(crate::migration::KIND_PROFICIENCY),
        ]);
        let core = self.clone();
        tokio::spawn(async move {
            if let Ok(events) = core.client.fetch_events(lists).timeout(Duration::from_secs(8)).await {
                core.announce(events.into_iter().collect());
            }
        });
    }

    /// Which tabs to show for this person: the always-on ones, plus optional
    /// ones they have content for (looked up on their relays).
    pub async fn profile_tabs(self: &Arc<Self>, pk: &PublicKey) -> Vec<String> {
        let optional: Vec<u16> = [HIGHLIGHTS, CURATION, LIVE, BUILDER, MARKET].concat();
        let authored = Filter::new().author(*pk).kinds(optional.iter().map(|k| Kind::from(*k))).limit(300);
        let hosted = Filter::new().pubkey(*pk).kinds([Kind::from(30311), Kind::from(30312)]).limit(20);
        for f in [authored.clone(), hosted.clone()] {
            if let Ok(events) = self.client.fetch_events(f).timeout(Duration::from_secs(8)).await {
                self.announce(events.into_iter().collect());
            }
        }
        let mut have: HashSet<u16> = HashSet::new();
        for f in [authored, hosted] {
            if let Ok(events) = self.store.query(f).await {
                have.extend(events.into_iter().map(|e| e.kind.as_u16()));
            }
        }
        let available: Vec<String> = TABS
            .iter()
            .filter(|(key, _, optional)| !optional || kinds_of(key).iter().any(|k| have.contains(k)))
            .map(|(key, _, _)| key.to_string())
            .collect();
        let prefs = self.prefs().await;
        arrange(&available, &prefs.profile_tab_order, &prefs.profile_tabs_hidden)
    }

    async fn person_rows(&self, keys: &[PublicKey], me: Option<PublicKey>) -> Vec<PersonRow> {
        let my_follows: HashSet<PublicKey> = match me {
            Some(me) => self.follows(&me).await.into_iter().collect(),
            None => HashSet::new(),
        };
        let profiles: BTreeMap<PublicKey, Event> =
            self.profiles(keys).await.into_iter().map(|e| (e.pubkey, e)).collect();
        let t = self.trust.read().await;
        let mut follows_me: HashSet<PublicKey> = HashSet::new();
        if let Some(me) = me
            && let Ok(lists) =
                self.store.query(Filter::new().authors(keys.iter().copied()).kind(Kind::ContactList)).await
        {
            follows_me =
                lists.into_iter().filter(|l| l.tags.public_keys().any(|p| p == me)).map(|l| l.pubkey).collect();
        }
        let mut rows: Vec<PersonRow> = keys
            .iter()
            .map(|pk| {
                let meta = profiles.get(pk).and_then(|e| Metadata::from_json(&e.content).ok()).unwrap_or_default();
                PersonRow {
                    pubkey: pk.to_hex(),
                    name: meta
                        .display_name
                        .clone()
                        .filter(|n| !n.trim().is_empty())
                        .or(meta.name.clone())
                        .unwrap_or_default(),
                    picture: meta.picture.clone().unwrap_or_default(),
                    nip05: meta.nip05.clone().unwrap_or_default(),
                    you_follow: my_follows.contains(pk),
                    is_you: me == Some(*pk),
                    follows_you: follows_me.contains(pk),
                    rank: t.graph.score(pk).rank,
                }
            })
            .collect();
        // People you know first, then by trust.
        rows.sort_by_key(|r| (std::cmp::Reverse(r.is_you), std::cmp::Reverse(r.you_follow), std::cmp::Reverse(r.rank)));
        rows
    }

    /// Who they follow, from their newest contact list.
    pub async fn profile_following(self: &Arc<Self>, pk: &PublicKey) -> Vec<PersonRow> {
        let f = Filter::new().author(*pk).kind(Kind::ContactList).limit(1);
        if let Ok(events) = self.client.fetch_events(f.clone()).timeout(Duration::from_secs(8)).await {
            self.announce(events.into_iter().collect());
        }
        let list = self.store.query(f).await.ok().and_then(|s| s.into_iter().max_by_key(|e| e.created_at));
        let keys: Vec<PublicKey> = list.map(|l| l.tags.public_keys().take(5000).collect()).unwrap_or_default();
        self.fetch_missing_profiles(keys.iter().take(300).copied().collect());
        let me = self.account().await;
        self.person_rows(&keys, me).await
    }

    /// Who follows them (as far as their relays and yours know; capped).
    pub async fn profile_followers(self: &Arc<Self>, pk: &PublicKey) -> (Vec<PersonRow>, bool) {
        const CAP: usize = 1000;
        let f = Filter::new().pubkey(*pk).kind(Kind::ContactList).limit(CAP);
        if let Ok(events) = self.client.fetch_events(f.clone()).timeout(Duration::from_secs(12)).await {
            self.announce(events.into_iter().collect());
        }
        let lists = self.store.query(f).await.map(|s| s.into_iter().collect::<Vec<_>>()).unwrap_or_default();
        let mut keys: Vec<PublicKey> = lists.iter().map(|e| e.pubkey).collect();
        keys.sort();
        keys.dedup();
        let capped = keys.len() >= CAP;
        self.fetch_missing_profiles(keys.iter().take(300).copied().collect());
        let me = self.account().await;
        (self.person_rows(&keys, me).await, capped)
    }

    /// The About tab.
    /// What the About tab shows. With `network`, first asks relays for zaps
    /// and vouches (in parallel, a few seconds at most); without, answers
    /// from the store at once.
    pub async fn profile_about(self: &Arc<Self>, pk: &PublicKey, network: bool) -> About {
        let me = self.account().await;
        let mut about = About::default();
        let score = self.trust.read().await.graph.score(pk);
        about.rank = score.rank;
        about.followed_by = score.followed_by;
        about.flagged_by = score.flagged_by;
        about.relation = match score.hop {
            nm_trust::wot::Hop::Me => "you",
            nm_trust::wot::Hop::Follow => "follow",
            nm_trust::wot::Hop::FollowOfFollow => "network",
            nm_trust::wot::Hop::Unknown => "unknown",
        }
        .into();

        let zaps = Filter::new().pubkey(*pk).kind(Kind::ZapReceipt).limit(500);
        let vouches_about = Filter::new().pubkey(*pk).kind(Kind::from(nm_trust::attest::KIND_ATTESTATION));
        let vouches_by = Filter::new().author(*pk).kind(Kind::from(nm_trust::attest::KIND_ATTESTATION));
        if network {
            let get = |f: Filter| async move { self.client.fetch_events(f).timeout(Duration::from_secs(5)).await };
            let (a, b, c) = tokio::join!(get(zaps.clone()), get(vouches_about.clone()), get(vouches_by.clone()));
            for events in [a, b, c].into_iter().flatten() {
                self.announce(events.into_iter().collect());
            }
        }
        if let Ok(receipts) = self.store.query(zaps).await {
            about.zaps_received = receipts.len();
            about.sats_received = receipts
                .iter()
                .filter_map(|r| r.tags.iter().find(|t| t.kind() == "bolt11").and_then(|t| t.content()))
                .filter_map(crate::zaps::bolt11_msats)
                .sum::<u64>()
                / 1000;
        }
        if let Ok(lists) = self.store.query(Filter::new().author(*pk).kind(Kind::RelayList).limit(1)).await
            && let Some(list) = lists.into_iter().next()
        {
            (about.write_relays, about.read_relays) = crate::relays::nip65_sets(&list);
        }
        if let Ok(lists) = self.store.query(Filter::new().author(*pk).kind(Kind::ContactList).limit(1)).await
            && let Some(list) = lists.into_iter().next()
        {
            about.following_count = list.tags.public_keys().count();
            about.follows_you = me.is_some_and(|me| list.tags.public_keys().any(|p| p == me));
        }
        // Oldest of their recent-most 2000 stored events: loading everything
        // they ever posted just for this made the tab slow.
        if let Some((kinds, note)) = self.proficiencies(&[*pk], false).await.remove(pk) {
            about.verifies = kinds.into_iter().map(crate::migration::verify_label).collect();
            about.verifies_note = note;
        }
        if let Ok(oldest) = self.store.query(Filter::new().author(*pk).limit(2000)).await {
            about.first_seen = oldest.into_iter().map(|e| e.created_at.as_secs()).min();
        }
        let to_vouch = |e: &Event, about_key: Option<PublicKey>| {
            let state = e.tags.iter().find(|t| t.kind() == "s").and_then(|t| t.content()).unwrap_or("").to_string();
            let about_pk = about_key.or_else(|| e.tags.public_keys().find(|p| *p != e.pubkey));
            (e.pubkey, about_pk, state, e.content.chars().take(280).collect::<String>(), e.created_at.as_secs())
        };
        let mut received = Vec::new();
        let mut given = Vec::new();
        if let Ok(found) = self.store.query(vouches_about).await {
            received.extend(found.iter().filter(|e| e.pubkey != *pk).map(|e| to_vouch(e, Some(*pk))));
        }
        if let Ok(found) = self.store.query(vouches_by).await {
            given.extend(found.iter().map(|e| to_vouch(e, None)));
        }
        let mut names_for: Vec<PublicKey> = received.iter().map(|v| v.0).collect();
        names_for.extend(given.iter().filter_map(|v| v.1));
        let names: BTreeMap<PublicKey, String> = self
            .profiles(&names_for)
            .await
            .into_iter()
            .filter_map(|e| crate::display_name(&e).map(|n| (e.pubkey, n)))
            .collect();
        let short = |pk: &PublicKey| names.get(pk).cloned().unwrap_or_else(|| format!("{}…", &pk.to_hex()[..8]));
        let build = |v: &(PublicKey, Option<PublicKey>, String, String, u64)| Vouch {
            by: v.0.to_hex(),
            by_name: short(&v.0),
            about: v.1.map(|p| p.to_hex()).unwrap_or_default(),
            about_name: v.1.map(|p| short(&p)).unwrap_or_default(),
            state: v.2.clone(),
            note: v.3.clone(),
            at: v.4,
        };
        about.vouches_received = received.iter().map(build).collect();
        about.vouches_given = given.iter().map(build).collect();
        about.vouches_received.sort_by_key(|v| std::cmp::Reverse(v.at));
        about.vouches_given.sort_by_key(|v| std::cmp::Reverse(v.at));
        about
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arranging_tabs() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let available = s(&["notes", "replies", "media", "articles", "builder", "following", "followers", "about"]);
        assert_eq!(arrange(&available, &[], &[]), available);
        let order = s(&["media", "notes", "about"]);
        let got = arrange(&available, &order, &s(&["replies", "about"]));
        assert_eq!(got, s(&["media", "notes", "articles", "builder", "following", "followers", "about"]));
    }

    #[test]
    fn tab_specs() {
        let pk = Keys::generate().public_key();
        let k = Keys::generate();
        let notes = tab_spec(&pk, "notes").unwrap();
        assert_eq!(notes.sources[0].authors, vec![pk.to_hex()]);
        assert_eq!(notes.filters.replies, Replies::Hide);
        assert!(tab_spec(&pk, "about").is_none());
        let live = tab_spec(&pk, "live").unwrap();
        assert_eq!(live.sources[1].tags["p"], vec![pk.to_hex()], "streams they host");
        let media = tab_spec(&pk, "media").unwrap();
        let pic = EventBuilder::new(Kind::TextNote, "https://x.example/a.png").finalize(&k).unwrap();
        let text = EventBuilder::new(Kind::TextNote, "words").finalize(&k).unwrap();
        assert!(media.passes(&pic) && !media.passes(&text));
        // Every optional tab has kinds; every feed tab has a spec.
        for (key, _, optional) in TABS {
            assert_eq!(*optional, !kinds_of(key).is_empty());
            assert_eq!(tab_spec(&pk, key).is_some(), !matches!(*key, "following" | "followers" | "about"));
        }
    }
}
