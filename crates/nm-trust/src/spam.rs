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
        let ids = self.seen.entry(h.finish()).or_default();
        if ids.len() > 4096 {
            ids.clear();
        }
        ids.insert(e.id);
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
}
