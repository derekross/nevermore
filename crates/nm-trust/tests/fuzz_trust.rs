//! Fuzzing the trust parsers (stable Rust, seeded and repeatable): random
//! attestations, claims, contact lists, reports and notes. Nothing may
//! panic, and strangers alone must never be able to label an account.
//! `NEVERMORE_FUZZ_ITERS` raises the iteration count.

use nm_trust::attest::{self, Attestation, Claim, Status, Weigher};
use nm_trust::nspam::{Classifier, NoteInput};
use nm_trust::verdict::{self, Facts, Policy};
use nm_trust::wot::Graph;
use nostr::prelude::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn iters(d: usize) -> usize {
    std::env::var("NEVERMORE_FUZZ_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

fn value(r: &mut Rng, keys: &[Keys], ids: &[EventId]) -> String {
    match r.below(12) {
        0 => keys[r.below(keys.len())].public_key().to_hex(),
        1 => ids[r.below(ids.len())].to_hex(),
        2 => format!("0:{}:", keys[r.below(keys.len())].public_key().to_hex()),
        3 => ["valid", "invalid", "revoked", "verifying", "VALID", ""][r.below(6)].into(),
        4 => ["key-migration", "key-compromised", "previous-key", "root", "reply"][r.below(5)].into(),
        5 => (r.next() % 20_000_000_000).to_string(),
        6 => "18446744073709551615".into(),
        7 => "-1".into(),
        8 => "\u{202e}\u{0}é🧑‍🚀".into(),
        9 => "wss://relay.example".into(),
        10 => String::new(),
        _ => "x".repeat(r.below(300)),
    }
}

fn event(r: &mut Rng, keys: &[Keys], ids: &[EventId]) -> Event {
    let kind = [1u16, 3, 1984, 10000, 31871, 31872, 31873][r.below(7)];
    let names = ["s", "d", "e", "a", "p", "t", "valid_from", "valid_to", "expiration", "compromised", "k", "request"];
    let mut tags = Vec::new();
    for _ in 0..r.below(12) {
        let mut t = vec![names[r.below(names.len())].to_string()];
        for _ in 0..r.below(4) + 1 {
            t.push(value(r, keys, ids));
        }
        if let Ok(tag) = Tag::parse(t) {
            tags.push(tag);
        }
    }
    let content: String = (0..r.below(40)).map(|_| char::from_u32(r.next() as u32 % 0x2100).unwrap_or('?')).collect();
    let signer = &keys[r.below(keys.len())];
    EventBuilder::new(Kind::from(kind), content)
        .tags(tags)
        .custom_created_at(Timestamp::from_secs(r.next() % 4_000_000_000))
        .finalize(signer)
        .unwrap()
}

#[test]
fn trust_parsers_survive_hostile_events() {
    let mut r = Rng(0x7a57);
    let keys: Vec<Keys> = (0..8).map(|_| Keys::generate()).collect();
    let ids: Vec<EventId> = (0..4u8).map(|i| EventId::from_byte_array([i; 32])).collect();
    let me = keys[0].public_key();
    let nspam = Classifier::bundled();
    for i in 0..iters(500) {
        let events: Vec<Event> = (0..r.below(20)).map(|_| event(&mut r, &keys, &ids)).collect();
        for e in &events {
            let _ = Attestation::parse(e);
            let _ = Claim::parse(e);
        }
        let contacts: Vec<Event> = events.iter().filter(|e| e.kind == Kind::ContactList).cloned().collect();
        let mine = contacts.iter().find(|e| e.pubkey == me);
        let mut graph = Graph::build(me, mine, &contacts);
        graph.add_flags(&events);
        let _ = graph.suggestions(1, 10);
        let w = Weigher::new(&graph, &events);
        let claims: Vec<Event> = events.iter().filter(|e| e.kind == Kind::TextNote).cloned().collect();
        let atts: Vec<Event> = events.iter().filter(|e| e.kind.as_u16() == 31871).cloned().collect();
        for k in &keys {
            let s = attest::status(&k.public_key(), &claims, &atts, &w, Timestamp::now());
            let _ = s.is_confident();
            // With no follows at all, nobody's word counts: no labels.
            if mine.is_none() {
                assert!(
                    !matches!(s, Status::Migrated { .. } | Status::Compromised { .. }) || !s.is_confident(),
                    "iteration {i}: strangers labelled an account: {s:?}"
                );
            }
            let score = graph.score(&k.public_key());
            assert!(score.rank <= 100);
        }
        for e in &events {
            let facts = Facts {
                event: e,
                score: graph.score(&e.pubkey),
                safelisted: false,
                muted: false,
                flooding: false,
                parent_created_at: Some(Timestamp::from_secs(r.next() % 4_000_000_000)),
                nspam_flag: false,
                pow_pass: false,
            };
            let _ = verdict::judge(&facts, Policy::default());
        }
        if let Some(c) = nspam {
            let notes: Vec<NoteInput> = events
                .iter()
                .take(10)
                .map(|e| NoteInput {
                    content: e.content.clone(),
                    tags: e.tags.iter().map(|t| t.as_slice().to_vec()).collect(),
                    created_at: e.created_at.as_secs() as i64,
                })
                .collect();
            if let Some(s) = c.score(&notes) {
                assert!(s.is_finite(), "iteration {i}: nspam score {s}");
            }
        }
    }
}
