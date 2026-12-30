//! Web of trust from contact lists.
//!
//! Hop 1 = people you follow (score 100). Hop 2 = people they follow, scored
//! by how many of your follows follow them (1 → ~22, 3 → ~53, 10 → ~92).
//! Mutes and reports from your follows pull a score down. Everyone else is
//! unknown (score 0) — not bad, just outside your network.

use std::collections::{HashMap, HashSet};

use nostr::prelude::*;

/// Contact lists bigger than this only count their first entries (Amethyst does
/// the same), so a 50k-follow bot can't dominate hop 2.
pub const MAX_FOLLOWS_COUNTED: usize = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hop {
    Me,
    Follow,
    FollowOfFollow,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    pub hop: Hop,
    /// 0–100.
    pub rank: u8,
    /// How many of your follows follow them (hop 2).
    pub followed_by: u32,
    /// How many of your follows muted or reported them.
    pub flagged_by: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Graph {
    me: Option<PublicKey>,
    follows: HashSet<PublicKey>,
    /// For hop 2: how many of my follows follow each key.
    followed_by: HashMap<PublicKey, u32>,
    /// How many of my follows muted or reported each key.
    flagged_by: HashMap<PublicKey, u32>,
}

impl Graph {
    /// Build from my contact list and my follows' contact lists.
    pub fn build(me: PublicKey, my_contacts: Option<&Event>, their_contacts: &[Event]) -> Self {
        let follows: HashSet<PublicKey> =
            my_contacts.map(|e| e.tags.public_keys().take(MAX_FOLLOWS_COUNTED).collect()).unwrap_or_default();
        let mut followed_by: HashMap<PublicKey, u32> = HashMap::new();
        let mut seen_authors = HashSet::new();
        for list in their_contacts {
            // Only my follows' lists count, and only their newest one.
            if list.kind != Kind::ContactList || !follows.contains(&list.pubkey) || !seen_authors.insert(list.pubkey) {
                continue;
            }
            let theirs: HashSet<PublicKey> = list.tags.public_keys().take(MAX_FOLLOWS_COUNTED).collect();
            for pk in theirs {
                *followed_by.entry(pk).or_default() += 1;
            }
        }
        Self { me: Some(me), follows, followed_by, flagged_by: HashMap::new() }
    }

    /// Count mute lists (kind 10000, public `p` tags) and reports (kind 1984)
    /// from my follows.
    pub fn add_flags(&mut self, events: &[Event]) {
        let mut counted: HashSet<(PublicKey, PublicKey)> = HashSet::new();
        for e in events {
            if !self.follows.contains(&e.pubkey) || !matches!(e.kind, Kind::MuteList | Kind::Reporting) {
                continue;
            }
            for target in e.tags.public_keys() {
                if counted.insert((e.pubkey, target)) {
                    *self.flagged_by.entry(target).or_default() += 1;
                }
            }
        }
    }

    /// People you don't follow yet, most followed by your follows first
    /// (at least `min` of them), leaving out anyone your follows flagged.
    pub fn suggestions(&self, min: u32, limit: usize) -> Vec<(PublicKey, u32)> {
        let mut out: Vec<(PublicKey, u32)> = self
            .followed_by
            .iter()
            .filter(|(pk, n)| {
                **n >= min && Some(**pk) != self.me && !self.follows.contains(*pk) && !self.flagged_by.contains_key(*pk)
            })
            .map(|(pk, n)| (*pk, *n))
            .collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        out.truncate(limit);
        out
    }

    pub fn follows(&self) -> &HashSet<PublicKey> {
        &self.follows
    }

    /// How many of your follows follow them (someone you follow too).
    pub fn followed_by(&self, pk: &PublicKey) -> u32 {
        self.followed_by.get(pk).copied().unwrap_or(0)
    }

    /// Everyone your follows follow whom you don't, whatever their rank.
    pub fn second_ring(&self) -> impl Iterator<Item = PublicKey> + '_ {
        self.followed_by.keys().filter(|pk| Some(**pk) != self.me && !self.follows.contains(*pk)).copied()
    }

    /// People your follows follow, with at least this rank (flags from your
    /// follows count against it): your network beyond the people you follow.
    pub fn network(&self, min_rank: u8) -> impl Iterator<Item = PublicKey> + '_ {
        self.followed_by
            .keys()
            .filter(move |pk| {
                let s = self.score(pk);
                s.hop == Hop::FollowOfFollow && s.rank >= min_rank
            })
            .copied()
    }

    pub fn score(&self, pk: &PublicKey) -> Score {
        let flagged_by = self.flagged_by.get(pk).copied().unwrap_or(0);
        if Some(*pk) == self.me {
            return Score { hop: Hop::Me, rank: 100, followed_by: 0, flagged_by: 0 };
        }
        if self.follows.contains(pk) {
            return Score { hop: Hop::Follow, rank: 100, followed_by: 0, flagged_by };
        }
        let n = self.followed_by.get(pk).copied().unwrap_or(0);
        if n == 0 {
            return Score { hop: Hop::Unknown, rank: 0, followed_by: 0, flagged_by };
        }
        let base = 100.0 * (1.0 - (-(n as f64) / 4.0).exp());
        let rank = (base - 15.0 * flagged_by as f64).clamp(0.0, 99.0).round() as u8;
        Score { hop: Hop::FollowOfFollow, rank, followed_by: n, flagged_by }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contacts(owner: &Keys, follows: &[PublicKey]) -> Event {
        EventBuilder::new(Kind::ContactList, "")
            .tags(follows.iter().map(|p| Tag::public_key(*p)))
            .finalize(owner)
            .unwrap()
    }

    #[test]
    fn the_network_is_who_your_follows_follow() {
        let (me, a, b) = (Keys::generate(), Keys::generate(), Keys::generate());
        let (c, d, stranger) =
            (Keys::generate().public_key(), Keys::generate().public_key(), Keys::generate().public_key());
        let mine = contacts(&me, &[a.public_key(), b.public_key()]);
        let theirs = vec![contacts(&a, &[c, d, b.public_key()]), contacts(&b, &[c])];
        let g = Graph::build(me.public_key(), Some(&mine), &theirs);
        let network: HashSet<PublicKey> = g.network(5).collect();
        // Not you or the people you follow (they're trusted already), and
        // not someone nobody you follow follows.
        assert_eq!(network, HashSet::from([c, d]));
        assert!(!network.contains(&stranger));
        // A rank nobody two hops out can reach leaves it empty.
        assert_eq!(g.network(100).count(), 0);
    }

    #[test]
    fn hops_and_ranks() {
        let (me, a, b) = (Keys::generate(), Keys::generate(), Keys::generate());
        let (c, stranger) = (Keys::generate().public_key(), Keys::generate().public_key());
        let mine = contacts(&me, &[a.public_key(), b.public_key()]);
        let theirs = vec![contacts(&a, &[c]), contacts(&b, &[c])];
        let g = Graph::build(me.public_key(), Some(&mine), &theirs);
        assert_eq!(g.score(&me.public_key()).hop, Hop::Me);
        assert_eq!(g.score(&a.public_key()).rank, 100);
        let sc = g.score(&c);
        assert_eq!((sc.hop, sc.followed_by), (Hop::FollowOfFollow, 2));
        assert!(sc.rank > 30 && sc.rank < 50, "two follows → about 39, got {}", sc.rank);
        assert_eq!(g.score(&stranger).hop, Hop::Unknown);
    }

    #[test]
    fn lists_from_strangers_do_not_count() {
        let (me, a, stranger) = (Keys::generate(), Keys::generate(), Keys::generate());
        let target = Keys::generate().public_key();
        let mine = contacts(&me, &[a.public_key()]);
        let g = Graph::build(me.public_key(), Some(&mine), &[contacts(&stranger, &[target])]);
        assert_eq!(g.score(&target).hop, Hop::Unknown);
    }

    #[test]
    fn mutes_and_reports_from_follows_lower_scores() {
        let (me, a, b) = (Keys::generate(), Keys::generate(), Keys::generate());
        let c = Keys::generate().public_key();
        let mine = contacts(&me, &[a.public_key(), b.public_key()]);
        let mut g = Graph::build(me.public_key(), Some(&mine), &[contacts(&a, &[c]), contacts(&b, &[c])]);
        let before = g.score(&c).rank;
        let mute = EventBuilder::new(Kind::MuteList, "").tag(Tag::public_key(c)).finalize(&a).unwrap();
        g.add_flags(&[mute.clone(), mute]);
        let after = g.score(&c);
        assert_eq!(after.flagged_by, 1, "the same muter counts once");
        assert_eq!(after.rank, before - 15);
    }
}
