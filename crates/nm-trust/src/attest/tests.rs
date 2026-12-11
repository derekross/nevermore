use super::*;

const NOW: u64 = 1_800_000_000;

struct World {
    me: Keys,
    friends: Vec<Keys>,
    stranger: Keys,
    old: Keys,
    new: Keys,
    graph: Graph,
}

fn world() -> World {
    let me = Keys::generate();
    let friends: Vec<Keys> = (0..3).map(|_| Keys::generate()).collect();
    let contacts = EventBuilder::new(Kind::ContactList, "")
        .tags(friends.iter().map(|f| Tag::public_key(f.public_key())))
        .finalize(&me)
        .unwrap();
    let graph = Graph::build(me.public_key(), Some(&contacts), &[]);
    World { me, friends, stranger: Keys::generate(), old: Keys::generate(), new: Keys::generate(), graph }
}

fn claim(w: &World) -> Event {
    EventBuilder::new(Kind::TextNote, "I'm Derek. My old key is compromised. This is my new key.")
        .tags(claim_tags(&w.old.public_key(), None, Some(Timestamp::from_secs(NOW - 1000))))
        .custom_created_at(Timestamp::from_secs(NOW - 900))
        .finalize(&w.new)
        .unwrap()
}

fn vouch(by: &Keys, claim_event: &Event, state: State, at: u64) -> Event {
    let c = Claim::parse(claim_event).unwrap();
    EventBuilder::new(Kind::from(KIND_ATTESTATION), "Verified with Derek in person at BitFest.")
        .tags(vouch_tags(&by.public_key(), &c, state))
        .custom_created_at(Timestamp::from_secs(at))
        .finalize(by)
        .unwrap()
}

fn now() -> Timestamp {
    Timestamp::from_secs(NOW)
}

#[test]
fn claim_round_trips() {
    let w = world();
    let c = Claim::parse(&claim(&w)).unwrap();
    assert_eq!(c.old_key, w.old.public_key());
    assert_eq!(c.new_key, w.new.public_key());
    assert_eq!(c.compromised_at, Some(Timestamp::from_secs(NOW - 1000)));
}

#[test]
fn friends_vouching_marks_the_old_key_migrated_and_the_new_key_vouched() {
    let w = world();
    let c = claim(&w);
    let vouches: Vec<Event> = w.friends.iter().map(|f| vouch(f, &c, State::Valid, NOW - 500)).collect();
    let weigher = Weigher::new(&w.graph, &[]);

    match status(&w.old.public_key(), std::slice::from_ref(&c), &vouches, &weigher, now()) {
        Status::Migrated { to, score, vouchers, since } => {
            assert_eq!(to, w.new.public_key());
            assert_eq!(score, 3.0);
            assert_eq!(vouchers.len(), 3);
            assert_eq!(since, Some(Timestamp::from_secs(NOW - 1000)));
        }
        other => panic!("expected Migrated, got {other:?}"),
    }
    let s = status(&w.new.public_key(), &[c], &vouches, &weigher, now());
    assert!(matches!(s, Status::MigratedFrom { score, .. } if score == 3.0));
    assert!(s.is_confident());
}

#[test]
fn strangers_cannot_trigger_a_banner() {
    let w = world();
    let c = claim(&w);
    // A hundred fake accounts vouching count for nothing.
    let fakes: Vec<Event> = (0..100).map(|_| vouch(&Keys::generate(), &c, State::Valid, NOW - 10)).collect();
    let s = status(&w.old.public_key(), &[c], &fakes, &Weigher::new(&w.graph, &[]), now());
    match &s {
        Status::Migrated { score, vouchers, .. } => {
            assert_eq!(*score, 0.0);
            assert!(vouchers.iter().all(|v| !v.in_network));
        }
        other => panic!("expected an unconfident Migrated, got {other:?}"),
    }
    assert!(!s.is_confident());
}

#[test]
fn revoking_replaces_a_vouch() {
    let w = world();
    let c = claim(&w);
    let f = &w.friends[0];
    let atts = vec![vouch(f, &c, State::Valid, NOW - 500), vouch(f, &c, State::Revoked, NOW - 100)];
    let s = status(&w.old.public_key(), &[c], &atts, &Weigher::new(&w.graph, &[]), now());
    assert!(matches!(s, Status::Migrated { score, .. } if score == 0.0));
}

#[test]
fn trusted_people_saying_invalid_disputes_the_claim() {
    let w = world();
    let c = claim(&w);
    let atts = vec![
        vouch(&w.friends[0], &c, State::Valid, NOW - 500),
        vouch(&w.friends[1], &c, State::Invalid, NOW - 400),
        vouch(&w.friends[2], &c, State::Invalid, NOW - 300),
    ];
    let s = status(&w.old.public_key(), &[c], &atts, &Weigher::new(&w.graph, &[]), now());
    assert!(matches!(s, Status::Disputed { .. }), "got {s:?}");
}

#[test]
fn compromised_without_a_successor() {
    let w = world();
    let att = EventBuilder::new(Kind::from(KIND_ATTESTATION), "His key leaked; he told me on a call.")
        .tags([
            Tag::identifier("compromised"),
            Tag::parse(["a", &format!("0:{}:", w.old.public_key().to_hex())]).unwrap(),
            Tag::parse(["s", "invalid"]).unwrap(),
            Tag::hashtag("key-compromised"),
        ])
        .finalize(&w.friends[0])
        .unwrap();
    let s = status(&w.old.public_key(), &[], &[att], &Weigher::new(&w.graph, &[]), now());
    assert!(matches!(s, Status::Compromised { score, .. } if score == 1.0));
}

#[test]
fn recommended_attestors_weigh_more_but_strangers_stay_at_zero() {
    let w = world();
    let mut graph = w.graph.clone();
    // A follow-of-follow attestor gets 0.3, plus 0.2 when a follow recommends them.
    let fof = Keys::generate();
    let friend_list = EventBuilder::new(Kind::ContactList, "")
        .tag(Tag::public_key(fof.public_key()))
        .finalize(&w.friends[0])
        .unwrap();
    let my_list = EventBuilder::new(Kind::ContactList, "")
        .tags(w.friends.iter().map(|f| Tag::public_key(f.public_key())))
        .finalize(&w.me)
        .unwrap();
    graph = Graph::build(w.me.public_key(), Some(&my_list), &[friend_list]);
    let rec = EventBuilder::new(Kind::from(KIND_ATTESTOR_RECOMMENDATION), "Good at verifying people")
        .tags([Tag::identifier("x"), Tag::public_key(fof.public_key()), Tag::parse(["k", "1"]).unwrap()])
        .finalize(&w.friends[1])
        .unwrap();
    let weigher = Weigher::new(&graph, &[rec]);
    assert!((weigher.weight(&fof.public_key()) - 0.5).abs() < 1e-9);
    assert_eq!(weigher.weight(&w.stranger.public_key()), 0.0);
}
