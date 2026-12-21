//! How many relays Nevermore is connected to, and which.
//!
//! Outbox routing goes to the relays each person you follow posts to.
//! Left alone that meant every relay any of them named: a few hundred for
//! four hundred follows, a third of them dead, and each dead one tried
//! again a few times a minute for as long as the app ran.
//!
//! So, besides your own relays, which are never limited:
//! - a set is chosen that reaches the most of the people you follow with
//!   the fewest relays (`choose`), and outbox routing uses those;
//! - a few more may be connected at a time for everything else (someone's
//!   inbox for a reply, a profile you open), and are dropped once idle;
//! - a relay that keeps failing to connect sits out: ten minutes, and a
//!   day once that has happened three times;
//! - an address that can't be a relay is never tried.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nostr_sdk::prelude::*;

/// The most relays chosen for reaching the people you follow.
pub(crate) const CHOSEN: usize = 35;
/// How many of a person's relays to have among the chosen, when they name
/// that many.
const EACH: usize = 2;
/// Other relays (not yours, not chosen) in use at once.
const SPARE: usize = 20;
/// How long one of those may sit unused before it's dropped.
pub(crate) const IDLE: Duration = Duration::from_secs(180);
/// Connection attempts in a row that may fail before a relay sits out.
const TRIES: u32 = 5;
const SHORT_REST: Duration = Duration::from_secs(600);
const LONG_REST: Duration = Duration::from_secs(24 * 3600);
/// Sit-outs before the long one.
const ROUNDS: u32 = 3;
/// Addresses people put in relay lists that aren't relays.
const NOT_RELAYS: [&str; 3] = ["cache1.primal.net", "cache2.primal.net", "cache.primal.net"];

#[derive(Debug, Default)]
struct Out {
    /// Attempts since it was last seen connected.
    tries: u32,
    /// Times it has sat out since then.
    rounds: u32,
    until: Option<Instant>,
    /// It said it doesn't serve us (see `shun`): connecting doesn't change that.
    shunned: bool,
}

#[derive(Debug, Default)]
struct Inner {
    /// Your relays and the ones Nevermore starts with: never limited.
    own: HashSet<RelayUrl>,
    chosen: HashSet<RelayUrl>,
    /// Relays the people you follow post to that weren't chosen. Outbox
    /// routing asks for these all the time; they'd fill the room meant
    /// for everything else, so they're only let in when asked for by name.
    passed_over: HashSet<RelayUrl>,
    /// The others let in, and since when each has had nothing to do.
    spare: HashMap<RelayUrl, Option<Instant>>,
    out: HashMap<RelayUrl, Out>,
    /// Whether anything is connected. When nothing is, the network is
    /// down, and a failed attempt says nothing about the relay.
    online: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Crowd(Mutex<Inner>);

/// What the pool says about one relay (for `sweep`).
pub(crate) struct Seen {
    pub url: RelayUrl,
    pub connected: bool,
}

impl Crowd {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().expect("not poisoned")
    }

    pub(crate) fn is_own(&self, url: &RelayUrl) -> bool {
        self.inner().own.contains(url)
    }

    pub(crate) fn sitting_out(&self, url: &RelayUrl) -> bool {
        self.inner().out.get(url).and_then(|o| o.until).is_some_and(|u| u > Instant::now())
    }

    /// The relays sitting out now (not worth choosing).
    pub(crate) fn all_sitting_out(&self) -> HashSet<RelayUrl> {
        let now = Instant::now();
        self.inner().out.iter().filter(|(_, o)| o.until.is_some_and(|u| u > now)).map(|(r, _)| r.clone()).collect()
    }

    pub(crate) fn set_own(&self, own: HashSet<RelayUrl>) {
        let mut i = self.inner();
        for r in &own {
            i.spare.remove(r);
            i.out.remove(r);
        }
        i.own = own;
    }

    /// `all`: every relay the people you follow post to.
    ///
    /// Returns whether a relay now in the pool should be let go of: one
    /// that was passed over, or, the first time anything is chosen, one
    /// that got in while whoever came first was let in.
    pub(crate) fn set_chosen(
        &self,
        chosen: HashSet<RelayUrl>,
        all: Vec<RelayUrl>,
    ) -> impl Fn(&RelayUrl) -> bool + use<> {
        let mut i = self.inner();
        let first = i.chosen.is_empty() && !chosen.is_empty();
        if first {
            i.spare.clear();
        }
        for r in &chosen {
            i.spare.remove(r);
        }
        let passed_over: HashSet<RelayUrl> =
            all.into_iter().filter(|r| !chosen.contains(r) && !i.own.contains(r)).collect();
        // Ones already in the pool from before the choice stay there (a
        // column may be subscribed), but no longer take up spare room.
        i.spare.retain(|r, _| !passed_over.contains(r));
        i.passed_over = passed_over.clone();
        i.chosen = chosen.clone();
        // (Not one asked for by name meanwhile: those are in `spare`.)
        let keep: HashSet<RelayUrl> = i.own.iter().chain(i.spare.keys()).cloned().collect();
        move |r| !keep.contains(r) && !chosen.contains(r) && (first || passed_over.contains(r))
    }

    /// This relay is wanted by name (a hint in a note, someone's DM
    /// relays): it may join even if it was passed over for outbox routing.
    pub(crate) fn invite(&self, url: &RelayUrl) {
        let mut i = self.inner();
        if !i.own.contains(url) && !i.chosen.contains(url) && could_be_a_relay(url) {
            i.spare.insert(url.clone(), None);
        }
    }

    /// A connection to this relay is about to be attempted. `Err` says why
    /// it mustn't be (the relay then stays in the pool, unconnected:
    /// whatever is asked of it gets no answer from there, and the other
    /// relays asked alongside it carry on).
    ///
    /// Refusing a relay a place in the pool would be simpler, but outbox
    /// routing then fails as a whole: it asks for the relay by name
    /// regardless and is told there's no such relay.
    pub(crate) fn attempt(&self, url: &RelayUrl) -> Result<(), &'static str> {
        let mut i = self.inner();
        if i.own.contains(url) {
            return Ok(());
        }
        if !could_be_a_relay(url) {
            return Err("not a relay address");
        }
        let now = Instant::now();
        if i.out.get(url).and_then(|o| o.until).is_some_and(|u| u > now) {
            return Err("sitting out after failing to connect");
        }
        if !i.chosen.contains(url) && !i.spare.contains_key(url) {
            if i.passed_over.contains(url) {
                return Err("not among the relays chosen for the people you follow");
            }
            // Before anything is chosen (a first run, nobody's relay list
            // known yet), whoever comes first gets the chosen ones' room too.
            let room = if i.chosen.is_empty() { SPARE + CHOSEN } else { SPARE };
            if i.spare.len() >= room {
                return Err("enough relays in use for now");
            }
            i.spare.insert(url.clone(), None);
        }
        let online = i.online;
        let out = i.out.entry(url.clone()).or_default();
        out.until = None;
        out.tries += 1;
        if out.tries > TRIES && online {
            out.tries = 0;
            out.rounds += 1;
            out.until = Some(now + if out.rounds >= ROUNDS { LONG_REST } else { SHORT_REST });
            // Its place goes to another.
            i.spare.remove(url);
            return Err("failed to connect too many times: sitting out");
        }
        Ok(())
    }

    /// This relay said it doesn't serve what we ask of it: it sits out for
    /// a day. `false` for one of your own relays (those are left alone).
    pub(crate) fn shun(&self, url: &RelayUrl) -> bool {
        let mut i = self.inner();
        if i.own.contains(url) {
            return false;
        }
        let out = i.out.entry(url.clone()).or_default();
        out.shunned = true;
        out.until = Some(Instant::now() + LONG_REST);
        i.spare.remove(url);
        true
    }

    /// What the pool looks like now. Gives back the spare relays that have
    /// had nothing to do for too long, for the caller to drop if they
    /// still have nothing to do (`busy` says which have subscriptions).
    pub(crate) fn sweep(&self, pool: &[Seen], busy: &HashSet<RelayUrl>) -> Vec<RelayUrl> {
        let mut i = self.inner();
        let now = Instant::now();
        i.online = pool.iter().any(|s| s.connected);
        let there: HashSet<&RelayUrl> = pool.iter().map(|s| &s.url).collect();
        for s in pool.iter().filter(|s| s.connected) {
            // Connected: whatever it failed at before is forgiven.
            if i.out.get(&s.url).is_some_and(|o| !o.shunned) {
                i.out.remove(&s.url);
            }
        }
        i.spare.retain(|r, _| there.contains(r));
        let mut idle = Vec::new();
        for (r, since) in i.spare.iter_mut() {
            if busy.contains(r) {
                *since = None;
            } else {
                let since = since.get_or_insert(now);
                if now.duration_since(*since) > IDLE {
                    idle.push(r.clone());
                }
            }
        }
        // Old sit-outs that ended long ago aren't kept for ever.
        i.out.retain(|_, o| o.until.is_none_or(|u| now.saturating_duration_since(u) < LONG_REST));
        idle
    }

    /// The caller dropped this relay from the pool.
    pub(crate) fn left(&self, url: &RelayUrl) {
        self.inner().spare.remove(url);
    }

    /// (chosen, spare in use, sitting out), for the log.
    pub(crate) fn counts(&self) -> (usize, usize, usize) {
        let i = self.inner();
        let now = Instant::now();
        (i.chosen.len(), i.spare.len(), i.out.values().filter(|o| o.until.is_some_and(|u| u > now)).count())
    }
}

/// A relay's way of saying it doesn't answer requests at all (it only
/// takes posts, or serves another app).
pub(crate) fn says_no_requests(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    m.contains("does not accept req") || m.contains("doesn't accept req") || m.contains("does not serve req")
}

/// An address that could be a relay's: no stray whitespace or line breaks
/// in it (a pasted list gone wrong), and not one of the well-known
/// addresses that aren't relays.
pub(crate) fn could_be_a_relay(url: &RelayUrl) -> bool {
    let s = url.as_str().to_ascii_lowercase();
    if s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    if ["%0a", "%0d", "%20", "%09", "%00"].iter().any(|bad| s.contains(bad)) {
        return false;
    }
    let host = s.split("://").nth(1).unwrap_or("").split(['/', ':', '?']).next().unwrap_or("");
    !host.is_empty() && !NOT_RELAYS.contains(&host)
}

/// Choose relays that reach the most people with the fewest relays.
///
/// `lists`: where each person posts. `own`: your relays (someone who posts
/// to one of those is reached there already). `skip`: relays not worth
/// choosing (sitting out). Each pick is the relay that helps the most
/// people who don't yet have `EACH` of their relays covered; it stops at
/// `most` relays or when no relay would help anyone.
///
/// Also returns how many people post to none of your relays and none of
/// the chosen (they're only seen if their notes reach your relays).
pub(crate) fn choose(
    lists: &HashMap<PublicKey, Vec<RelayUrl>>,
    own: &HashSet<RelayUrl>,
    skip: &HashSet<RelayUrl>,
    most: usize,
) -> (HashSet<RelayUrl>, usize) {
    // Sorted, so the same lists always give the same choice.
    let mut people: Vec<(&PublicKey, &Vec<RelayUrl>)> = lists.iter().collect();
    people.sort_by_key(|(pk, _)| **pk);
    let mut need: Vec<usize> = people
        .iter()
        .map(|(_, relays)| {
            let usable = relays.iter().filter(|r| could_be_a_relay(r) && !skip.contains(*r)).count();
            let have = relays.iter().filter(|r| own.contains(*r)).count();
            EACH.min(usable).saturating_sub(have)
        })
        .collect();
    let mut by_relay: HashMap<&RelayUrl, Vec<usize>> = HashMap::new();
    for (n, (_, relays)) in people.iter().enumerate() {
        for r in relays.iter() {
            if !own.contains(r) && !skip.contains(r) && could_be_a_relay(r) {
                let who = by_relay.entry(r).or_default();
                if who.last() != Some(&n) {
                    who.push(n);
                }
            }
        }
    }
    let mut chosen: HashSet<RelayUrl> = HashSet::new();
    while chosen.len() < most {
        let best = by_relay
            .iter()
            .filter(|(r, _)| !chosen.contains(**r))
            .map(|(r, who)| (who.iter().filter(|n| need[**n] > 0).count(), *r, who))
            .filter(|(gain, _, _)| *gain > 0)
            // The most people; the same choice every time when it's a tie.
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.as_str().cmp(a.1.as_str())));
        let Some((_, relay, who)) = best else { break };
        for n in who {
            need[*n] = need[*n].saturating_sub(1);
        }
        chosen.insert(relay.clone());
    }
    let unreached =
        people.iter().filter(|(_, relays)| !relays.iter().any(|r| own.contains(r) || chosen.contains(r))).count();
    (chosen, unreached)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relay(s: &str) -> RelayUrl {
        RelayUrl::parse(s).unwrap()
    }

    fn people(lists: &[&[&str]]) -> HashMap<PublicKey, Vec<RelayUrl>> {
        lists.iter().map(|l| (Keys::generate().public_key(), l.iter().map(|r| relay(r)).collect())).collect()
    }

    #[test]
    fn chooses_the_relays_most_people_post_to() {
        let lists = people(&[
            &["wss://big.example", "wss://a.example"],
            &["wss://big.example", "wss://b.example"],
            &["wss://big.example", "wss://c.example"],
            &["wss://own.example", "wss://d.example"],
        ]);
        let own: HashSet<RelayUrl> = [relay("wss://own.example")].into();
        let (chosen, unreached) = choose(&lists, &own, &HashSet::new(), 1);
        assert_eq!(chosen, [relay("wss://big.example")].into());
        assert_eq!(unreached, 0, "the fourth posts to a relay of yours");
        // With room for more, each person gets a second relay.
        let (chosen, _) = choose(&lists, &own, &HashSet::new(), 10);
        assert_eq!(chosen.len(), 5);
        assert!(!chosen.contains(&relay("wss://own.example")));
    }

    #[test]
    fn says_who_is_left_out() {
        let lists = people(&[&["wss://big.example"], &["wss://big.example"], &["wss://alone.example"]]);
        let (chosen, unreached) = choose(&lists, &HashSet::new(), &HashSet::new(), 1);
        assert_eq!(chosen, [relay("wss://big.example")].into());
        assert_eq!(unreached, 1);
        // A relay that is sitting out isn't chosen.
        let skip: HashSet<RelayUrl> = [relay("wss://big.example")].into();
        let (chosen, _) = choose(&lists, &HashSet::new(), &skip, 1);
        assert_eq!(chosen, [relay("wss://alone.example")].into());
    }

    #[test]
    fn knows_what_cannot_be_a_relay() {
        assert!(could_be_a_relay(&relay("wss://relay.example/")));
        assert!(could_be_a_relay(&relay("ws://127.0.0.1:7777")));
        assert!(!could_be_a_relay(&relay("wss://cache2.primal.net/v1")));
        assert!(!could_be_a_relay(&relay("wss://relay.example/v1%0A")));
        assert!(!could_be_a_relay(&relay("wss://relay.example/%20other")));
    }

    #[test]
    fn only_so_many_others_at_once() {
        let crowd = Crowd::default();
        crowd.set_own([relay("wss://own.example")].into());
        let drop = crowd.set_chosen(
            [relay("wss://chosen.example")].into(),
            vec![relay("wss://chosen.example"), relay("wss://small.example")],
        );
        assert!(drop(&relay("wss://small.example")) && drop(&relay("wss://came-first.example")));
        assert!(!drop(&relay("wss://chosen.example")) && !drop(&relay("wss://own.example")));
        // A follow's relay that wasn't chosen: not for outbox routing, but
        // fine when a note names it.
        assert!(crowd.attempt(&relay("wss://small.example")).is_err());
        crowd.invite(&relay("wss://small.example"));
        assert!(crowd.attempt(&relay("wss://small.example")).is_ok());
        crowd.left(&relay("wss://small.example"));
        for n in 0..SPARE {
            assert!(crowd.attempt(&relay(&format!("wss://r{n}.example"))).is_ok());
        }
        assert!(crowd.attempt(&relay("wss://one-more.example")).is_err());
        // Yours and the chosen are let in regardless, and so is one already in.
        assert!(crowd.attempt(&relay("wss://own.example")).is_ok());
        assert!(crowd.attempt(&relay("wss://chosen.example")).is_ok());
        assert!(crowd.attempt(&relay("wss://r3.example")).is_ok());
        // One leaves: there's room again.
        crowd.left(&relay("wss://r3.example"));
        assert!(crowd.attempt(&relay("wss://one-more.example")).is_ok());
    }

    #[test]
    fn a_relay_that_keeps_failing_sits_out() {
        let crowd = Crowd::default();
        let (dead, fine) = (relay("wss://dead.example"), relay("wss://fine.example"));
        // Something is connected: the network is up.
        crowd.sweep(&[Seen { url: fine.clone(), connected: true }], &HashSet::new());
        for _ in 0..TRIES {
            assert!(crowd.attempt(&dead).is_ok());
        }
        assert!(crowd.attempt(&dead).is_err());
        assert!(crowd.sitting_out(&dead));
        // Seen connected: forgiven.
        crowd.sweep(&[Seen { url: dead.clone(), connected: true }], &HashSet::new());
        assert!(!crowd.sitting_out(&dead));
        assert!(crowd.attempt(&dead).is_ok());
    }

    #[test]
    fn a_relay_that_takes_no_requests_sits_out() {
        assert!(says_no_requests("restricted: this relay does not accept REQs"));
        assert!(says_no_requests("Denied! This relay does not accept REQs."));
        assert!(!says_no_requests("auth-required: authenticate with AUTH before subscribing"));
        let crowd = Crowd::default();
        let (r, mine) = (relay("wss://write-only.example"), relay("wss://mine.example"));
        crowd.set_own([mine.clone()].into());
        assert!(crowd.shun(&r));
        assert!(crowd.sitting_out(&r));
        // Still connected for the moment: that doesn't forgive it.
        crowd.sweep(&[Seen { url: r.clone(), connected: true }], &HashSet::new());
        assert!(crowd.sitting_out(&r));
        assert!(!crowd.shun(&mine));
    }

    #[test]
    fn nothing_sits_out_while_the_network_is_down() {
        let crowd = Crowd::default();
        let r = relay("wss://fine.example");
        crowd.sweep(&[Seen { url: r.clone(), connected: false }], &HashSet::new());
        for _ in 0..TRIES * 4 {
            assert!(crowd.attempt(&r).is_ok());
        }
        // And your own relays never do.
        crowd.set_own([r.clone()].into());
        crowd.sweep(&[Seen { url: relay("wss://up.example"), connected: true }], &HashSet::new());
        for _ in 0..TRIES * 4 {
            assert!(crowd.attempt(&r).is_ok());
        }
    }
}
