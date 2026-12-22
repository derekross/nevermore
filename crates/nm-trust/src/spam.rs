//! Cheap spam heuristics, run on every incoming note. Never applied to you,
//! people you follow, or your safelist (see [`crate::verdict`]).

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use nostr::prelude::*;

/// More hashtags than this looks like stuffing.
pub const MAX_HASHTAGS: usize = 8;
/// A stranger replying this fast (seconds) is almost always a bot.
pub const TOO_FAST_REPLY_SECS: u64 = 5;
/// Authors posting this many duplicates are hidden for the session.
pub const DUPLICATE_LIMIT: u32 = 5;
/// Reports from your follows at which a note collapses.
pub const REPORT_LIMIT: u32 = 5;

pub fn too_many_hashtags(e: &Event) -> bool {
    e.tags.iter().filter(|t| t.kind() == "t").count() > MAX_HASHTAGS
}

/// Seconds between a reply and its parent, if it's suspiciously quick.
pub fn too_fast_reply(reply: &Event, parent_created_at: Timestamp) -> bool {
    reply.created_at >= parent_created_at
        && reply.created_at.as_secs() - parent_created_at.as_secs() <= TOO_FAST_REPLY_SECS
}

/// Spots the same content posted again and again (Amethyst's rules): short
/// posts and bare `nostr:` references are exempt, so repeated "GM"s pass.
#[derive(Debug, Default)]
pub struct Duplicates {
    seen: HashMap<u64, HashSet<EventId>>,
    count: HashMap<PublicKey, u32>,
}

impl Duplicates {
    /// How many different texts are remembered at once.
    const MOST_TEXTS: usize = 200_000;

    fn exempt(content: &str) -> bool {
        let len = content.chars().count();
        len < 60 || (len < 180 && content.trim_start().starts_with("nostr:"))
    }

    /// Record an event; true if it repeats content seen before.
    pub fn observe(&mut self, e: &Event) -> bool {
        if Self::exempt(&e.content) {
            return false;
        }
        let mut h = DefaultHasher::new();
        e.content.trim().hash(&mut h);
        // A picture or video post is what it shows: the same caption (often
        // the same hashtags) under different pictures isn't a repeat.
        if matches!(e.kind.as_u16(), 20 | 21 | 22 | 34235 | 34236) {
            for t in e.tags.iter().filter(|t| t.kind() == "imeta") {
                t.as_slice().iter().find(|f| f.starts_with("url ")).hash(&mut h);
            }
        }
        // Over a long session this would otherwise only grow: past a
        // bound, texts seen just once are forgotten (the repeats, which are
        // what this is for, are kept), and if that's not enough, everything.
        if self.seen.len() >= Self::MOST_TEXTS {
            self.seen.retain(|_, ids| ids.len() > 1);
            if self.seen.len() >= Self::MOST_TEXTS / 2 {
                self.seen.clear();
            }
        }
        let ids = self.seen.entry(h.finish()).or_default();
        if ids.len() > 4096 {
            ids.clear();
        }
        // Seeing the same event again (from another relay, or judged twice)
        // isn't a new duplicate.
        if !ids.insert(e.id) {
            return ids.len() > 1;
        }
        if ids.len() > 1 {
            *self.count.entry(e.pubkey).or_default() += 1;
            true
        } else {
            false
        }
    }

    /// Everyone who's flooding (see [`Self::is_flooding`]).
    pub fn flooding(&self) -> impl Iterator<Item = &PublicKey> {
        self.count.iter().filter(|(_, n)| **n >= DUPLICATE_LIMIT).map(|(pk, _)| pk)
    }

    /// Posted at least [`DUPLICATE_LIMIT`] duplicates this session.
    pub fn is_flooding(&self, pk: &PublicKey) -> bool {
        self.count.get(pk).copied().unwrap_or(0) >= DUPLICATE_LIMIT
    }
}

/// Duplicates a relay must deliver before it counts as noisy.
pub const NOISY_RELAY_MIN: u32 = 20;

/// What each relay delivered first this session, and how much of it was
/// duplicate floods: a relay whose traffic is mostly floods is noisy.
#[derive(Debug, Default)]
pub struct RelayTally {
    counts: HashMap<String, (u32, u32)>,
}

impl RelayTally {
    /// Count one delivery; true the moment the relay becomes noisy
    /// (at least [`NOISY_RELAY_MIN`] duplicates, a third of what it sent).
    pub fn record(&mut self, relay: &str, duplicate: bool) -> bool {
        let (total, dups) = self.counts.entry(relay.to_string()).or_default();
        let was = *dups >= NOISY_RELAY_MIN && *dups * 3 >= *total;
        *total += 1;
        if duplicate {
            *dups += 1;
        }
        let is = *dups >= NOISY_RELAY_MIN && *dups * 3 >= *total;
        is && !was
    }

    /// Duplicates a relay delivered.
    pub fn duplicates(&self, relay: &str) -> u32 {
        self.counts.get(relay).map(|c| c.1).unwrap_or(0)
    }

    /// Start counting a relay afresh (you chose to use it again).
    pub fn forget(&mut self, relay: &str) {
        self.counts.remove(relay);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(k: &Keys, text: &str, tags: Vec<Tag>, at: u64) -> Event {
        EventBuilder::new(Kind::TextNote, text)
            .tags(tags)
            .custom_created_at(Timestamp::from_secs(at))
            .finalize(k)
            .unwrap()
    }

    #[test]
    fn hashtag_stuffing() {
        let k = Keys::generate();
        let tags: Vec<Tag> = (0..9).map(|i| Tag::hashtag(format!("t{i}"))).collect();
        assert!(too_many_hashtags(&note(&k, "x", tags, 1)));
        assert!(!too_many_hashtags(&note(&k, "x", vec![Tag::hashtag("nostr")], 1)));
    }

    #[test]
    fn instant_replies() {
        let k = Keys::generate();
        assert!(too_fast_reply(&note(&k, "x", vec![], 1003), Timestamp::from_secs(1000)));
        assert!(!too_fast_reply(&note(&k, "x", vec![], 1060), Timestamp::from_secs(1000)));
    }

    #[test]
    fn duplicates_flag_floods_but_not_gm() {
        let (bot, human) = (Keys::generate(), Keys::generate());
        let mut d = Duplicates::default();
        let spam = "Get free sats now at totally-legit.example, limited offer for nostr users only!!";
        for i in 0..6 {
            d.observe(&note(&bot, spam, vec![], 1000 + i));
        }
        assert!(d.is_flooding(&bot.public_key()));
        for i in 0..10 {
            assert!(!d.observe(&note(&human, "GM", vec![], 2000 + i)));
        }
        assert!(!d.is_flooding(&human.public_key()));
    }

    #[test]
    fn one_caption_under_different_pictures_is_not_a_flood() {
        let (artist, bot) = (Keys::generate(), Keys::generate());
        let caption = "#photography #art #nature #nostr #photostr #blackandwhite #streetphotography";
        let picture = |k: &Keys, file: u64, at: u64| {
            EventBuilder::new(Kind::from(20), caption)
                .tag(Tag::parse(["imeta", &format!("url https://x.example/{file}.jpg"), "m image/jpeg"]).unwrap())
                .custom_created_at(Timestamp::from_secs(at))
                .finalize(k)
                .unwrap()
        };
        let mut d = Duplicates::default();
        for i in 0..20 {
            assert!(!d.observe(&picture(&artist, i, 1000 + i)));
            d.observe(&picture(&bot, 99, 1000 + i));
        }
        assert!(!d.is_flooding(&artist.public_key()));
        assert!(d.is_flooding(&bot.public_key()), "the same picture over and over is one");
    }

    #[test]
    fn same_event_twice_is_not_a_new_duplicate() {
        let k = Keys::generate();
        let text = "a long enough post to count for the duplicate filter, more than sixty characters";
        let mut d = Duplicates::default();
        let first = note(&k, text, vec![], 1);
        assert!(!d.observe(&first));
        assert!(!d.observe(&first), "the same id again");
        let copy = note(&k, text, vec![], 2);
        assert!(d.observe(&copy));
        assert!(d.observe(&copy));
        assert_eq!(d.count.get(&k.public_key()), Some(&1));
    }

    #[test]
    fn relays_turn_noisy_on_mostly_floods() {
        let mut t = RelayTally::default();
        // A busy relay with some floods: fine.
        for i in 0..200 {
            assert!(!t.record("wss://busy", i % 10 == 0));
        }
        // A relay sending mostly floods: noisy once, at the 20th.
        let mut turned = 0;
        for i in 0..40 {
            if t.record("wss://spam", i % 4 != 0) {
                turned += 1;
                assert_eq!(t.duplicates("wss://spam"), NOISY_RELAY_MIN);
            }
        }
        assert_eq!(turned, 1);
        t.forget("wss://spam");
        assert_eq!(t.duplicates("wss://spam"), 0);
    }
}
