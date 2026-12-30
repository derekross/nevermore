//! Your web of trust as a picture: you in the middle, the people you follow
//! around you, the people they follow around them, and everyone else TrustR
//! ranked further out. This picks who is drawn and where they stand; each
//! app draws it. The same web always gives the same picture, and a small
//! change to the web moves it only a little.

use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::sync::Arc;

use nm_trust::wot::Graph;
use nostr_sdk::prelude::*;

use crate::{Core, CoreError};

/// How many people are drawn. The counts are always of everyone.
pub const SHOWN: usize = 400;
/// Shares of the picture: your follows, the people they follow, further
/// out, and people your follows muted or reported. What one doesn't use
/// goes to the others.
const SHARES: [usize; 4] = [110, 200, 50, 40];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ring {
    Follow,
    FollowOfFollow,
    /// Ranked by TrustR, but not followed by anyone you follow.
    Further,
}

/// One person in the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Star {
    pub pubkey: PublicKey,
    pub ring: Ring,
    /// 0–100: TrustR's, or your own web's without it. None for someone you
    /// follow whom TrustR didn't rank (or when it's off).
    pub score: Option<u8>,
    /// How many of your follows follow them.
    pub followed_by: u32,
    /// You muted them, or someone you follow muted or reported them. Never
    /// for the people you follow, unless you muted them yourself.
    pub flagged: bool,
    /// Where they stand: you are at 0,0,0, `y` is up, and the furthest ring
    /// is about 1 away.
    pub at: [f32; 3],
    /// 0–1: how big and bright.
    pub glow: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sky {
    /// Everyone in each ring, drawn or not (flagged people aren't in these).
    pub follows: usize,
    pub follows_of_follows: usize,
    pub further: usize,
    pub flagged: usize,
    /// When TrustR made the ranking used here, if one is.
    pub ranked_at: Option<u64>,
    pub stars: Vec<Star>,
}

/// A number that belongs to a key: the same every time, spread evenly.
/// (The end of the key: people mine the start of theirs.)
fn lot(pk: &PublicKey, salt: u64) -> u64 {
    let bytes = pk.to_bytes();
    let mut x =
        u64::from_le_bytes(bytes[24..].try_into().expect("eight bytes")) ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    // SplitMix64's finish.
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// `lot`, as 0–1.
fn chance(pk: &PublicKey, salt: u64) -> f32 {
    (lot(pk, salt) >> 40) as f32 / (1u64 << 24) as f32
}

/// Which ring someone is in, or None for someone who isn't in your web.
fn ring_of(graph: &Graph, ranks: Option<&HashMap<PublicKey, u8>>, pk: &PublicKey) -> Option<Ring> {
    if graph.follows().contains(pk) {
        Some(Ring::Follow)
    } else if graph.followed_by(pk) > 0 {
        Some(Ring::FollowOfFollow)
    } else if ranks.is_some_and(|r| r.contains_key(pk)) {
        Some(Ring::Further)
    } else {
        None
    }
}

/// The picture for one person's web. `include` is always drawn, if they're
/// in it (someone looked up by name).
pub fn arrange(
    me: &PublicKey,
    graph: &Graph,
    ranking: Option<(&HashMap<PublicKey, u8>, u64)>,
    muted: &HashSet<PublicKey>,
    include: Option<&PublicKey>,
) -> Sky {
    let ranks = ranking.map(|(r, _)| r);
    let mut sky = Sky { ranked_at: ranking.map(|(_, at)| at), ..Default::default() };
    // Your follows, flagged (drawn below, whatever their ring), and so on.
    let mut groups: [Vec<Star>; 4] = Default::default();

    let mut everyone: HashSet<PublicKey> = graph.follows().clone();
    match ranks {
        // With a ranking, the second ring is the people it ranks (as many
        // as the ranking says it has), not everyone anybody follows.
        Some(r) => everyone.extend(r.keys().copied()),
        None => everyone.extend(graph.second_ring()),
    }
    everyone.extend(include.copied());
    everyone.remove(me);

    let most = everyone.iter().map(|p| graph.followed_by(p)).max().unwrap_or(0).max(1) as f32;
    for pk in everyone {
        let Some(ring) = ring_of(graph, ranks, &pk) else { continue };
        let own = graph.score(&pk);
        let score = match (ranks, ring) {
            (Some(r), _) => r.get(&pk).copied(),
            (None, Ring::Follow) => None,
            (None, _) => Some(own.rank),
        };
        let followed_by = graph.followed_by(&pk);
        let flagged = muted.contains(&pk) || (ring != Ring::Follow && own.flagged_by > 0);
        let known = (1.0 + followed_by as f32).ln() / (1.0 + most).ln();
        // Someone you follow is never faint: you chose them.
        let worth = match (score, ring) {
            (Some(s), _) => f32::from(s) / 100.0,
            (None, Ring::Follow) => 0.8,
            (None, _) => 0.0,
        };
        let glow = (0.55 * worth + 0.45 * known).clamp(if ring == Ring::Follow { 0.4 } else { 0.0 }, 1.0);
        let group = match (flagged, ring) {
            (true, _) => {
                sky.flagged += 1;
                3
            }
            (_, Ring::Follow) => {
                sky.follows += 1;
                0
            }
            (_, Ring::FollowOfFollow) => {
                sky.follows_of_follows += 1;
                1
            }
            (_, Ring::Further) => {
                sky.further += 1;
                2
            }
        };
        groups[group].push(Star { pubkey: pk, ring, score, followed_by, flagged, at: [0.0; 3], glow });
    }

    let rooms = share_out(groups.each_ref().map(Vec::len));
    for (group, (mut stars, room)) in groups.into_iter().zip(rooms).enumerate() {
        pick(&mut stars, room, include);
        place(&mut stars, group);
        sky.stars.extend(stars);
    }
    sky
}

/// How many of each group are drawn.
fn share_out(have: [usize; 4]) -> [usize; 4] {
    let mut out = [0; 4];
    for i in 0..4 {
        out[i] = have[i].min(SHARES[i]);
    }
    let mut left = SHOWN - out.iter().sum::<usize>();
    for i in [1, 0, 2, 3] {
        let more = (have[i] - out[i]).min(left);
        out[i] += more;
        left -= more;
    }
    out
}

/// Keep `room` of them: half are the brightest, the rest are drawn by lot
/// from everyone else, so the picture isn't only the famous. The lot goes
/// by key: a refresh keeps the same people.
fn pick(stars: &mut Vec<Star>, room: usize, include: Option<&PublicKey>) {
    if stars.len() <= room {
        return;
    }
    let asked = |s: &Star| include == Some(&s.pubkey);
    stars.sort_by(|a, b| asked(b).cmp(&asked(a)).then(b.glow.total_cmp(&a.glow)).then_with(|| a.pubkey.cmp(&b.pubkey)));
    let best = room.div_ceil(2);
    stars[best..].sort_by_key(|s| (lot(&s.pubkey, 1), s.pubkey));
    stars.truncate(room);
}

/// Give each a place in their ring: evenly around it in the order of their
/// lot (so one person more or less moves the others only slightly), the
/// brighter ones nearer to you.
fn place(stars: &mut [Star], group: usize) {
    stars.sort_by_key(|s| (lot(&s.pubkey, 2), s.pubkey));
    // (nearest, furthest, how far above and below the plane)
    let (near, far, thick) = [(0.27, 0.43, 0.05), (0.56, 0.79, 0.08), (0.90, 1.04, 0.10), (0.30, 0.80, 0.07)][group];
    let n = stars.len().max(1) as f32;
    for (i, s) in stars.iter_mut().enumerate() {
        let angle = TAU * (i as f32 + 0.8 * chance(&s.pubkey, 3)) / n;
        let out = 0.5 * (1.0 - s.glow) + 0.5 * chance(&s.pubkey, 4);
        let r = near + (far - near) * out;
        let y = thick * (2.0 * chance(&s.pubkey, 5) - 1.0);
        s.at = [r * angle.cos(), if group == 3 { y - 0.36 } else { y }, r * angle.sin()];
    }
}

/// What the picture says about one person.
#[derive(Debug, Clone)]
pub struct Standing {
    /// None: not in your web.
    pub ring: Option<Ring>,
    pub score: Option<u8>,
    pub muted: bool,
    /// People you follow who follow them, best known first.
    pub followed_by: Vec<PublicKey>,
    /// How many people you follow muted or reported them.
    pub flagged_by: u32,
}

impl Core {
    /// Your web of trust as a picture (see [`arrange`]). None until your
    /// follow list is here.
    pub async fn constellation(&self, include: Option<PublicKey>) -> Option<Sky> {
        let me = self.account().await?;
        let t = self.trust.read().await;
        if !t.ready {
            return None;
        }
        let ranking = t.trustr.as_ref().filter(|r| r.owner == me).map(|r| (&r.ranks, r.at));
        Some(arrange(&me, &t.graph, ranking, &t.mutes.people.iter().copied().collect(), include.as_ref()))
    }

    /// Where one person stands in your web, and who you follow that follows
    /// them.
    pub async fn standing(self: &Arc<Self>, pk: &PublicKey) -> Result<Standing, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let lists = self
            .store
            .tagged_by("p", &pk.to_hex(), Kind::ContactList)
            .await
            .map_err(|e| CoreError::Publish(e.to_string()))?;
        let t = self.trust.read().await;
        let mut followed_by: Vec<PublicKey> =
            lists.into_iter().filter(|p| p != pk && t.graph.follows().contains(p)).collect();
        followed_by.sort_by_key(|p| (std::cmp::Reverse(t.graph.followed_by(p)), *p));
        followed_by.dedup();
        let ranks = t.trustr.as_ref().filter(|r| r.owner == me).map(|r| &r.ranks);
        let ring = ring_of(&t.graph, ranks, pk);
        let own = t.graph.score(pk);
        Ok(Standing {
            ring,
            score: match ranks {
                Some(r) => r.get(pk).copied(),
                None => (ring == Some(Ring::FollowOfFollow)).then_some(own.rank),
            },
            muted: t.mutes.people.contains(pk),
            followed_by,
            flagged_by: own.flagged_by,
        })
    }

    /// People in your web with a name like this, on this computer only.
    pub async fn find_in_web(self: &Arc<Self>, name: &str, limit: usize) -> Vec<crate::MentionCandidate> {
        let mut found = self.mention_candidates(name, 40, false).await;
        let me = self.account().await;
        let t = self.trust.read().await;
        let ranks = t.trustr.as_ref().filter(|r| Some(r.owner) == me).map(|r| &r.ranks);
        found.retain(|c| Some(c.pubkey) != me && ring_of(&t.graph, ranks, &c.pubkey).is_some());
        found.truncate(limit);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u32) -> PublicKey {
        let mut b = [1u8; 32];
        b[28..].copy_from_slice(&(n + 1).to_be_bytes());
        Keys::new(SecretKey::from_slice(&b).unwrap()).public_key()
    }

    fn list(kind: Kind, owner: &Keys, who: &[PublicKey]) -> Event {
        EventBuilder::new(kind, "").tags(who.iter().map(|p| Tag::public_key(*p))).finalize(owner).unwrap()
    }

    /// You follow a, b; a follows c, d; b follows c, a and mutes d.
    fn small() -> (PublicKey, [PublicKey; 4], Graph) {
        let (me, a, b) = (Keys::generate(), Keys::generate(), Keys::generate());
        let (c, d) = (key(1), key(2));
        let (ap, bp) = (a.public_key(), b.public_key());
        let mine = list(Kind::ContactList, &me, &[ap, bp]);
        let mut g = Graph::build(
            me.public_key(),
            Some(&mine),
            &[list(Kind::ContactList, &a, &[c, d]), list(Kind::ContactList, &b, &[c, ap])],
        );
        g.add_flags(&[list(Kind::MuteList, &b, &[d, ap])]);
        (me.public_key(), [ap, bp, c, d], g)
    }

    fn star<'a>(sky: &'a Sky, pk: &PublicKey) -> &'a Star {
        sky.stars.iter().find(|s| s.pubkey == *pk).expect("in the picture")
    }

    #[test]
    fn rings_from_your_own_follows() {
        let (me, [a, _, c, d], g) = small();
        let sky = arrange(&me, &g, None, &HashSet::new(), None);
        assert_eq!((sky.follows, sky.follows_of_follows, sky.further, sky.flagged), (2, 1, 0, 1));
        assert_eq!(sky.ranked_at, None);
        assert!(sky.stars.iter().all(|s| s.pubkey != me));
        // Someone you follow stays in your ring, whoever muted them.
        assert!(!star(&sky, &a).flagged);
        assert_eq!(star(&sky, &a).score, None);
        assert_eq!((star(&sky, &c).ring, star(&sky, &c).followed_by), (Ring::FollowOfFollow, 2));
        assert!(star(&sky, &d).flagged && star(&sky, &d).at[1] < -0.3, "below the rings");
    }

    #[test]
    fn rings_with_a_ranking_and_your_own_mutes() {
        let (me, [a, b, c, d], g) = small();
        let (far, unknown) = (key(3), key(4));
        let ranks = HashMap::from([(a, 90), (c, 70), (d, 60), (far, 20), (me, 100)]);
        let muted = HashSet::from([b, unknown]);
        let sky = arrange(&me, &g, Some((&ranks, 5)), &muted, Some(&unknown));
        assert_eq!((sky.follows, sky.follows_of_follows, sky.further, sky.flagged), (1, 1, 1, 2));
        assert_eq!(sky.ranked_at, Some(5));
        assert_eq!((star(&sky, &far).ring, star(&sky, &far).score), (Ring::Further, Some(20)));
        assert!(star(&sky, &b).flagged, "you muted them");
        assert!(sky.stars.iter().all(|s| s.pubkey != unknown && s.pubkey != me), "not in your web");
    }

    #[test]
    fn nobody_yet() {
        let me = key(1);
        let sky = arrange(&me, &Graph::build(me, None, &[]), None, &HashSet::new(), None);
        assert_eq!(sky, Sky::default());
    }

    #[test]
    fn a_big_web_is_sampled_the_same_way_each_time() {
        let me = Keys::generate();
        let all: Vec<PublicKey> = (0..1500).map(key).collect();
        let mine = list(Kind::ContactList, &me, &all[..300]);
        let g = Graph::build(me.public_key(), Some(&mine), &[]);
        let ranks: HashMap<PublicKey, u8> = all.iter().enumerate().map(|(i, p)| (*p, (i % 100 + 1) as u8)).collect();
        let look = |r: &HashMap<PublicKey, u8>, who: Option<&PublicKey>| {
            arrange(&me.public_key(), &g, Some((r, 1)), &HashSet::new(), who)
        };
        let sky = look(&ranks, None);
        assert_eq!((sky.follows, sky.further, sky.stars.len()), (300, 1200, SHOWN));
        assert_eq!(sky, look(&ranks.clone(), None));
        assert!(sky.stars.iter().all(|s| s.at.iter().all(|v| v.is_finite() && v.abs() < 1.1)));

        // Asking for someone who wasn't drawn draws them.
        let missing = *all.iter().find(|p| !sky.stars.iter().any(|s| s.pubkey == **p)).unwrap();
        assert!(look(&ranks, Some(&missing)).stars.iter().any(|s| s.pubkey == missing));

        // One person fewer: nearly everyone stays, close to where they were.
        let mut fewer = ranks.clone();
        fewer.remove(&all[700]);
        let after = look(&fewer, None);
        let kept = after.stars.iter().filter(|s| sky.stars.iter().any(|o| o.pubkey == s.pubkey)).count();
        assert!(kept >= SHOWN - 2, "{kept}");
    }

    #[test]
    fn room_is_shared_out() {
        assert_eq!(share_out([1337, 38_676, 2811, 2562]), SHARES);
        assert_eq!(share_out([3, 5, 0, 1]), [3, 5, 0, 1]);
        assert_eq!(share_out([1000, 0, 0, 0]), [SHOWN, 0, 0, 0]);
        assert_eq!(share_out([50, 9000, 0, 0]), [50, 350, 0, 0]);
    }
}
