//! Attestations for compromised and migrated keys.
//!
//! The design from "Your Key Got Owned. Now What?" (BitFest 2026):
//! - **Claim**: the new key posts a normal kind 1 note tagged
//!   `["p", <old>, <relay>, "previous-key"]` and `["t", "key-migration"]`,
//!   optionally `["compromised", <unix ts>]`.
//! - **Vouch**: friends publish kind 31871 (Nathan Day's Attestations NIP)
//!   with `e` = the claim, `s` = valid | invalid | revoked | verifying,
//!   `p` tags for both keys, `t` = key-migration.
//! - **Compromised, no successor yet**: 31871 with `s` = invalid,
//!   `a` = `0:<old>:`, `t` = key-compromised.
//! - **Attestor recommendations** (kind 31873, `k` = 1) from people you
//!   follow add weight to an attestor.
//!
//! Only your web of trust counts: follows weigh 1.0, follows-of-follows 0.3.
//! Strangers' attestations are listed but never trigger a banner, so a pile
//! of fake accounts can't move anyone.

use std::collections::{HashMap, HashSet};

use nostr::prelude::*;

use crate::wot::{Graph, Hop};

pub const KIND_ATTESTATION: u16 = 31871;
pub const KIND_ATTESTOR_RECOMMENDATION: u16 = 31873;
/// Weight needed before a banner shows: at least one follow, or several
/// follows-of-follows.
pub const BANNER_THRESHOLD: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Verifying,
    Valid,
    Invalid,
    Revoked,
}

/// One attestation (kind 31871), parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct Attestation {
    pub attestor: PublicKey,
    pub d: String,
    pub created_at: Timestamp,
    pub event: Option<EventId>,
    pub address: Option<String>,
    pub state: State,
    pub valid_from: Option<Timestamp>,
    pub valid_to: Option<Timestamp>,
    pub topics: Vec<String>,
    pub note: String,
}

fn tag<'a>(e: &'a Event, name: &str) -> Option<&'a str> {
    e.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content())
}

fn ts(v: Option<&str>) -> Option<Timestamp> {
    v.and_then(|s| s.parse::<u64>().ok()).map(Timestamp::from_secs)
}

impl Attestation {
    pub fn parse(e: &Event) -> Option<Self> {
        if e.kind.as_u16() != KIND_ATTESTATION {
            return None;
        }
        let state = match tag(e, "s")? {
            "valid" => State::Valid,
            "invalid" => State::Invalid,
            "revoked" => State::Revoked,
            "verifying" => State::Verifying,
            _ => return None,
        };
        Some(Self {
            attestor: e.pubkey,
            d: tag(e, "d").unwrap_or_default().to_string(),
            created_at: e.created_at,
            event: tag(e, "e").and_then(|h| EventId::from_hex(h).ok()),
            address: tag(e, "a").map(str::to_string),
            state,
            valid_from: ts(tag(e, "valid_from")),
            valid_to: ts(tag(e, "valid_to")).or(ts(tag(e, "expiration"))),
            topics: e.tags.iter().filter(|t| t.kind() == "t").filter_map(|t| t.content().map(str::to_string)).collect(),
            note: e.content.chars().take(280).collect(),
        })
    }

    /// Valid and in force at `now`.
    pub fn in_force(&self, now: Timestamp) -> bool {
        self.state == State::Valid && self.valid_to.is_none_or(|t| now <= t)
    }
}

/// A key-migration claim (kind 1 from the new key), parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct Claim {
    pub id: EventId,
    pub new_key: PublicKey,
    pub old_key: PublicKey,
    pub created_at: Timestamp,
    pub compromised_at: Option<Timestamp>,
}

impl Claim {
    pub fn parse(e: &Event) -> Option<Self> {
        if e.kind != Kind::TextNote {
            return None;
        }
        let migration = e.tags.iter().any(|t| t.kind() == "t" && t.content() == Some("key-migration"));
        let old = e.tags.iter().find_map(|t| {
            let s = t.as_slice();
            (s.first().map(String::as_str) == Some("p") && s.get(3).map(String::as_str) == Some("previous-key"))
                .then(|| PublicKey::from_hex(&s[1]).ok())
                .flatten()
        })?;
        if !migration || old == e.pubkey {
            return None;
        }
        Some(Self {
            id: e.id,
            new_key: e.pubkey,
            old_key: old,
            created_at: e.created_at,
            compromised_at: ts(tag(e, "compromised")),
        })
    }
}

/// Someone who attested, as shown in "See who vouched".
#[derive(Debug, Clone, PartialEq)]
pub struct Voucher {
    pub pubkey: PublicKey,
    pub weight: f64,
    pub note: String,
    pub in_network: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Nothing known.
    None,
    /// This key was compromised and its owner moved to `to`.
    Migrated { to: PublicKey, since: Option<Timestamp>, score: f64, vouchers: Vec<Voucher> },
    /// This key was compromised; no successor vouched for yet.
    Compromised { since: Option<Timestamp>, score: f64, vouchers: Vec<Voucher> },
    /// This is the new key of `from`.
    MigratedFrom { from: PublicKey, score: f64, vouchers: Vec<Voucher> },
    /// Trusted people disagree: some vouch, some say the claim is false.
    Disputed { other: PublicKey, valid: f64, invalid: f64 },
}

impl Status {
    /// Strong enough to show a banner.
    pub fn is_confident(&self) -> bool {
        match self {
            Status::Migrated { score, .. } | Status::Compromised { score, .. } | Status::MigratedFrom { score, .. } => {
                *score >= BANNER_THRESHOLD
            }
            Status::Disputed { .. } => true,
            Status::None => false,
        }
    }
}

/// How much an attestor's word counts for you.
pub struct Weigher<'a> {
    graph: &'a Graph,
    recommended: HashSet<PublicKey>,
}

impl<'a> Weigher<'a> {
    /// `recommendations`: kind 31873 events; those from your follows that
    /// recommend an attestor for kind 1 add weight to that attestor.
    pub fn new(graph: &'a Graph, recommendations: &[Event]) -> Self {
        let recommended = recommendations
            .iter()
            .filter(|e| e.kind.as_u16() == KIND_ATTESTOR_RECOMMENDATION && graph.follows().contains(&e.pubkey))
            .filter(|e| e.tags.iter().any(|t| t.kind() == "k" && t.content() == Some("1")))
            .flat_map(|e| e.tags.public_keys().collect::<Vec<_>>())
            .collect();
        Self { graph, recommended }
    }

    pub fn weight(&self, pk: &PublicKey) -> f64 {
        let base: f64 = match self.graph.score(pk).hop {
            Hop::Me | Hop::Follow => 1.0,
            Hop::FollowOfFollow => 0.3,
            Hop::Unknown => 0.0,
        };
        let bonus = if self.recommended.contains(pk) { 0.2 } else { 0.0 };
        if base == 0.0 { 0.0 } else { (base + bonus).min(1.0) }
    }
}

/// Keep only the newest version of each addressable attestation.
fn newest(attestations: &[Event]) -> Vec<Attestation> {
    let mut best: HashMap<(PublicKey, String), Attestation> = HashMap::new();
    for a in attestations.iter().filter_map(Attestation::parse) {
        let key = (a.attestor, a.d.clone());
        if best.get(&key).is_none_or(|b| a.created_at > b.created_at) {
            best.insert(key, a);
        }
    }
    best.into_values().collect()
}

fn tally(atts: &[&Attestation], w: &Weigher, now: Timestamp) -> (f64, f64, Vec<Voucher>) {
    let (mut valid, mut invalid) = (0.0, 0.0);
    let mut vouchers = Vec::new();
    for a in atts {
        let weight = w.weight(&a.attestor);
        match a.state {
            State::Valid if a.in_force(now) => valid += weight,
            State::Invalid => invalid += weight,
            _ => continue,
        }
        if a.state == State::Valid && a.in_force(now) {
            vouchers.push(Voucher { pubkey: a.attestor, weight, note: a.note.clone(), in_network: weight > 0.0 });
        }
    }
    vouchers.sort_by(|a, b| b.weight.partial_cmp(&a.weight).unwrap_or(std::cmp::Ordering::Equal));
    (valid, invalid, vouchers)
}

/// The status of `subject`, from claims and attestations about it.
pub fn status(subject: &PublicKey, claims: &[Event], attestations: &[Event], w: &Weigher, now: Timestamp) -> Status {
    let claims: Vec<Claim> = claims.iter().filter_map(Claim::parse).collect();
    let atts = newest(attestations);

    // Is this the old key of some claim, or the new key?
    let mut best: Option<Status> = None;
    for claim in claims.iter().filter(|c| c.old_key == *subject || c.new_key == *subject) {
        let about: Vec<&Attestation> = atts.iter().filter(|a| a.event == Some(claim.id)).collect();
        let (valid, invalid, vouchers) = tally(&about, w, now);
        let other = if claim.old_key == *subject { claim.new_key } else { claim.old_key };
        let candidate = if invalid >= BANNER_THRESHOLD && invalid >= valid * 0.5 && valid > 0.0 {
            Status::Disputed { other, valid, invalid }
        } else if invalid >= BANNER_THRESHOLD && valid == 0.0 {
            continue; // trusted people say this claim is false; ignore it
        } else if claim.old_key == *subject {
            let since = claim.compromised_at.or_else(|| about.iter().filter_map(|a| a.valid_from).min());
            Status::Migrated { to: claim.new_key, since, score: valid, vouchers }
        } else {
            Status::MigratedFrom { from: claim.old_key, score: valid, vouchers }
        };
        let better = match (&best, &candidate) {
            (None, _) => true,
            (Some(Status::Migrated { score: a, .. }), Status::Migrated { score: b, .. })
            | (Some(Status::MigratedFrom { score: a, .. }), Status::MigratedFrom { score: b, .. }) => b > a,
            (Some(Status::Disputed { .. }), _) => false,
            (_, Status::Disputed { .. }) => true,
            _ => false,
        };
        if better {
            best = Some(candidate);
        }
    }
    if let Some(s) = best {
        return s;
    }

    // Compromised with no successor yet: s=invalid on `0:<subject>:`.
    let address = format!("0:{}:", subject.to_hex());
    let about: Vec<&Attestation> = atts
        .iter()
        .filter(|a| a.address.as_deref() == Some(address.as_str()) && a.topics.iter().any(|t| t == "key-compromised"))
        .collect();
    if !about.is_empty() {
        let mut score = 0.0;
        let mut vouchers = Vec::new();
        for a in &about {
            if a.state == State::Invalid && a.valid_to.is_none_or(|t| now <= t) {
                let weight = w.weight(&a.attestor);
                score += weight;
                vouchers.push(Voucher { pubkey: a.attestor, weight, note: a.note.clone(), in_network: weight > 0.0 });
            }
        }
        if score > 0.0 || !vouchers.is_empty() {
            let since = about.iter().filter_map(|a| a.valid_from).min();
            return Status::Compromised { since, score, vouchers };
        }
    }
    Status::None
}

/// Tags for a migration claim (kind 1), published by the new key.
pub fn claim_tags(old: &PublicKey, relay_hint: Option<&str>, compromised_at: Option<Timestamp>) -> Vec<Tag> {
    let mut tags = vec![
        Tag::parse(["p", &old.to_hex(), relay_hint.unwrap_or(""), "previous-key"]).expect("valid p tag"),
        Tag::hashtag("key-migration"),
        Tag::parse(["alt", "Key migration: my previous key was compromised"]).expect("valid alt tag"),
    ];
    if let Some(t) = compromised_at {
        tags.push(Tag::parse(["compromised", &t.as_secs().to_string()]).expect("valid tag"));
    }
    tags
}

/// Tags for a vouch (kind 31871) by `attestor` for a claim.
pub fn vouch_tags(attestor: &PublicKey, claim: &Claim, state: State) -> Vec<Tag> {
    let s = match state {
        State::Valid => "valid",
        State::Invalid => "invalid",
        State::Revoked => "revoked",
        State::Verifying => "verifying",
    };
    let mut tags = vec![
        Tag::identifier(format!("{}:key-migration:{}", attestor.to_hex(), claim.old_key.to_hex())),
        Tag::event(claim.id),
        Tag::public_key(claim.old_key),
        Tag::public_key(claim.new_key),
        Tag::parse(["s", s]).expect("valid s tag"),
        Tag::hashtag("key-migration"),
        Tag::parse(["alt", "Attestation about a key migration"]).expect("valid alt tag"),
    ];
    if let Some(t) = claim.compromised_at {
        tags.push(Tag::parse(["valid_from", &t.as_secs().to_string()]).expect("valid tag"));
    }
    tags
}

#[cfg(test)]
mod tests;
