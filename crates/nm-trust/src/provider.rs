//! Where trust scores come from. Your own web of trust ([`Graph`]) is
//! always the first provider. [`Trustr`], then NIP-85 rank cards from services
//! you chose ([`RankCards`]), speak only for people outside your follows.
//! Another service plugs in by implementing [`TrustProvider`].

use std::collections::HashMap;

use nostr::prelude::PublicKey;

use crate::wot::{Graph, Hop, Score};

/// What one provider knows about an account.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrustCard {
    /// 0–100.
    pub rank: u8,
    /// Where they sit in your graph (your web of trust only).
    pub hop: Option<Hop>,
    pub followed_by: u32,
    pub flagged_by: u32,
    /// Which provider said so ("your network", "NIP-85"…).
    pub source: &'static str,
}

pub trait TrustProvider {
    fn name(&self) -> &'static str;
    /// Its card for `pk`, if it knows them.
    fn card(&self, pk: &PublicKey) -> Option<TrustCard>;
    /// People worth a look (for "people to follow" and finding people):
    /// (who, strength), strongest first.
    fn recommend(&self, _limit: usize) -> Vec<(PublicKey, u32)> {
        Vec::new()
    }
}

pub const LOCAL: &str = "your network";
pub const NIP85: &str = "a trust provider";
pub const TRUSTR: &str = "TrustR";

impl TrustProvider for Graph {
    fn name(&self) -> &'static str {
        LOCAL
    }

    fn card(&self, pk: &PublicKey) -> Option<TrustCard> {
        let Score { hop, rank, followed_by, flagged_by } = self.score(pk);
        Some(TrustCard { rank, hop: Some(hop), followed_by, flagged_by, source: LOCAL })
    }

    /// Followed by at least two people you follow, most followed first.
    fn recommend(&self, limit: usize) -> Vec<(PublicKey, u32)> {
        self.suggestions(2, limit)
    }
}

/// Your TrustR ranking. Nobody in it means it has nothing to say (they were
/// below its minimum, or out of its reach), not that they're untrusted.
pub struct Trustr<'a>(pub &'a HashMap<PublicKey, u8>);

impl TrustProvider for Trustr<'_> {
    fn name(&self) -> &'static str {
        TRUSTR
    }

    fn card(&self, pk: &PublicKey) -> Option<TrustCard> {
        self.0.get(pk).map(|rank| TrustCard { rank: *rank, hop: None, followed_by: 0, flagged_by: 0, source: TRUSTR })
    }
}

/// NIP-85 rank cards fetched from your providers (kind 30382 `rank`).
pub struct RankCards<'a>(pub &'a HashMap<PublicKey, u8>);

impl TrustProvider for RankCards<'_> {
    fn name(&self) -> &'static str {
        NIP85
    }

    fn card(&self, pk: &PublicKey) -> Option<TrustCard> {
        self.0.get(pk).map(|rank| TrustCard { rank: *rank, hop: None, followed_by: 0, flagged_by: 0, source: NIP85 })
    }
}

/// One card from several providers. The first (your web of trust) decides
/// for you, your follows and anyone flagged. For the rest, the first of the
/// others that knows them speaks for all of them, and its rank counts if it's
/// higher than your own network's (the card says where it came from).
pub fn combine(providers: &[&dyn TrustProvider], pk: &PublicKey) -> Option<TrustCard> {
    let mut cards = providers.iter().filter_map(|p| p.card(pk));
    let mut best = cards.next()?;
    let decided = matches!(best.hop, Some(Hop::Me | Hop::Follow)) || best.flagged_by > 0;
    if !decided
        && let Some(c) = cards.next()
        && c.rank > best.rank
    {
        best.rank = c.rank;
        best.source = c.source;
    }
    Some(best)
}

/// Recommendations from every provider, merged (strongest first, each
/// person once).
pub fn recommend(providers: &[&dyn TrustProvider], limit: usize) -> Vec<(PublicKey, u32)> {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<(PublicKey, u32)> =
        providers.iter().flat_map(|p| p.recommend(limit)).filter(|(pk, _)| seen.insert(*pk)).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostr::prelude::*;

    fn contacts(k: &Keys, who: &[PublicKey]) -> Event {
        EventBuilder::new(Kind::ContactList, "").tags(who.iter().map(|p| Tag::public_key(*p))).finalize(k).unwrap()
    }

    #[test]
    fn your_network_decides_and_providers_fill_in_outside_it() {
        let (me, a, b, c, stranger) =
            (Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate());
        let mine = contacts(&me, &[a.public_key(), b.public_key()]);
        let theirs = [contacts(&a, &[c.public_key()]), contacts(&b, &[c.public_key()])];
        let graph = Graph::build(me.public_key(), Some(&mine), &theirs);
        let ranks: HashMap<PublicKey, u8> = [(stranger.public_key(), 70), (a.public_key(), 3)].into();
        let cards = RankCards(&ranks);
        let providers: [&dyn TrustProvider; 2] = [&graph, &cards];

        // A follow: your graph decides, a provider's low rank changes nothing.
        let follow = combine(&providers, &a.public_key()).unwrap();
        assert_eq!((follow.hop, follow.source), (Some(Hop::Follow), LOCAL));
        // A stranger: the provider's rank counts, and says so.
        let s = combine(&providers, &stranger.public_key()).unwrap();
        assert_eq!((s.rank, s.source, s.hop), (70, NIP85, Some(Hop::Unknown)));
        // With TrustR too: it speaks first, even when the other rates higher;
        // someone it doesn't know falls to the NIP-85 provider.
        let other = Keys::generate().public_key();
        let ours: HashMap<PublicKey, u8> = [(stranger.public_key(), 20), (a.public_key(), 1)].into();
        let ranks: HashMap<PublicKey, u8> = [(stranger.public_key(), 70), (other, 40)].into();
        let (trustr, nip85) = (Trustr(&ours), RankCards(&ranks));
        let all: [&dyn TrustProvider; 3] = [&graph, &trustr, &nip85];
        let said = |pk: &PublicKey| combine(&all, pk).map(|c| (c.rank, c.source)).unwrap();
        assert_eq!(said(&stranger.public_key()), (20, TRUSTR));
        assert_eq!(said(&other), (40, NIP85));
        assert_eq!(said(&a.public_key()).1, LOCAL, "a follow is never second-guessed");
        // Recommendations: c is followed by both your follows.
        assert_eq!(recommend(&providers, 5), vec![(c.public_key(), 2)]);
    }
}
