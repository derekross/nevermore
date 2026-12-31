//! What changed in your web of trust since TrustR's ranking before this one:
//! who joined, who left, and whose score moved most.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use nostr_sdk::prelude::*;

use crate::Core;

/// How many are listed of each. The counts are of everyone.
const LISTED: usize = 30;
/// Scores wander a little from one ranking to the next: less than this isn't news.
const MOVED: u8 = 5;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    /// When the two rankings were made.
    pub before: u64,
    pub now: u64,
    pub joined: usize,
    pub left: usize,
    pub moved: usize,
    /// The best known first, with their score.
    pub newcomers: Vec<(PublicKey, u8)>,
    /// With the score they had.
    pub gone: Vec<(PublicKey, u8)>,
    /// The furthest first, with the score before and now.
    pub movers: Vec<(PublicKey, u8, u8)>,
}

type Ranks = HashMap<PublicKey, u8>;

/// `known`: how many of your follows follow someone, to order people whose
/// scores are alike. Nobody in `hidden` (you, and people you muted) counts.
fn compare(before: &Ranks, now: &Ranks, hidden: &HashSet<PublicKey>, known: impl Fn(&PublicKey) -> u32) -> Changes {
    let only = |a: &Ranks, b: &Ranks| -> Vec<(PublicKey, u8)> {
        let mut out: Vec<_> =
            a.iter().filter(|(p, _)| !b.contains_key(p) && !hidden.contains(p)).map(|(p, r)| (*p, *r)).collect();
        out.sort_by_key(|(p, r)| (Reverse(*r), Reverse(known(p)), *p));
        out
    };
    let (mut newcomers, mut gone) = (only(now, before), only(before, now));
    let mut movers: Vec<_> = now
        .iter()
        .filter(|(p, _)| !hidden.contains(p))
        .filter_map(|(p, new)| Some((*p, *before.get(p)?, *new)))
        .filter(|(_, old, new)| old.abs_diff(*new) >= MOVED)
        .collect();
    movers.sort_by_key(|(p, old, new)| (Reverse(old.abs_diff(*new)), Reverse(known(p)), *p));
    let (joined, left, moved) = (newcomers.len(), gone.len(), movers.len());
    newcomers.truncate(LISTED);
    gone.truncate(LISTED);
    movers.truncate(LISTED);
    Changes { joined, left, moved, newcomers, gone, movers, ..Default::default() }
}

impl Core {
    /// What the last refresh changed. None until there have been two rankings.
    pub async fn web_changes(self: &Arc<Self>) -> Option<Changes> {
        let me = self.account().await?;
        let before = self.ranking_before(&me).await?;
        let core = self.clone();
        // Tens of thousands of people, twice.
        tokio::task::spawn_blocking(move || {
            let t = core.trust.blocking_read();
            let now = t.trustr.as_ref().filter(|r| r.owner == me && r.at > before.at)?;
            let hidden = t.mutes.people.iter().copied().chain([me]).collect();
            let found = compare(&before.ranks, &now.ranks, &hidden, |p| t.graph.followed_by(p));
            Some(Changes { before: before.at, now: now.at, ..found })
        })
        .await
        .ok()?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_joined_left_and_moved() {
        let [me, muted, a, b, c, d, e, f] = std::array::from_fn(|_| Keys::generate().public_key());
        let before = Ranks::from([(me, 100), (a, 50), (b, 50), (c, 90), (d, 20)]);
        let now = Ranks::from([(muted, 99), (a, 54), (b, 10), (d, 30), (e, 70), (f, 70)]);
        let known = |p: &PublicKey| if *p == f { 3 } else { 0 };
        let got = compare(&before, &now, &HashSet::from([me, muted]), known);
        assert_eq!((got.joined, got.left, got.moved), (2, 1, 2));
        assert_eq!(got.newcomers, [(f, 70), (e, 70)], "the better known of two alike first");
        assert_eq!(got.gone, [(c, 90)]);
        assert_eq!(got.movers, [(b, 50, 10), (d, 20, 30)], "a few points either way isn't news");
    }

    #[test]
    fn lists_are_short_and_counts_are_not() {
        let now: Ranks = (0..100).map(|i| (Keys::generate().public_key(), i as u8 + 1)).collect();
        let got = compare(&Ranks::new(), &now, &HashSet::new(), |_| 0);
        assert_eq!((got.joined, got.newcomers.len(), got.newcomers[0].1), (100, LISTED, 100));
    }
}
