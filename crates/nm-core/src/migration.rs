//! "I've been compromised": the steps after posting a claim from your new
//! key. Ask people who know you to vouch (kind 31872), bring over your old
//! profile, and follow the people your old key followed, in batches (relays
//! reject a brand-new contact list with thousands of entries).
//!
//! Nothing here removes anything: follows are only added, profile fields only
//! filled in, and every step is something you start.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::pow::MiningJob;
use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

pub const KIND_ATTESTATION_REQUEST: u16 = 31872;
/// Attestor proficiency declaration: "I can verify kinds X, Y" (`k` tags).
pub const KIND_PROFICIENCY: u16 = 11871;

/// The kinds a proficiency declaration says its author can verify.
pub fn proficiency_kinds(e: &Event) -> Vec<u16> {
    let mut out: Vec<u16> = e
        .tags
        .iter()
        .filter(|t| t.kind() == "k")
        .filter_map(|t| t.content())
        .filter_map(|k| k.trim().trim_end_matches(',').parse::<u16>().ok())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// A kind, as a person would say what they verify.
pub fn verify_label(kind: u16) -> String {
    match kind {
        1 => "key migrations".into(),
        0 => "profiles".into(),
        30402 => "listings".into(),
        30023 => "articles".into(),
        30078 => "app claims".into(),
        k => format!("kind {k}"),
    }
}
/// Follows added per published contact list.
pub const FOLLOW_BATCH: usize = 150;

#[derive(Debug, Clone, Default, Serialize)]
pub struct OldAccount {
    pub pubkey: String,
    pub name: String,
    /// The old kind 0 fields Nevermore would copy.
    pub profile: serde_json::Map<String, serde_json::Value>,
    /// How many people the old key follows, and how many you don't yet.
    pub follows: usize,
    pub to_follow: usize,
    /// People to ask: they follow the old key and it follows them.
    pub friends: Vec<Friend>,
    /// Your claim for this old key, if posted.
    pub claim: Option<String>,
    /// Who you already asked.
    pub asked: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Friend {
    pub pubkey: String,
    pub name: String,
    /// They declared they verify key migrations (kind 11871, `k` 1).
    pub verifies: bool,
}

/// Tags for a request asking `friends` to vouch for a claim.
pub fn request_tags(claim: &EventId, old: &PublicKey, friends: &[PublicKey]) -> Vec<Tag> {
    let mut tags = vec![
        Tag::identifier(format!("key-migration:{}", old.to_hex())),
        Tag::event(*claim),
        Tag::hashtag("key-migration"),
        Tag::parse(["alt", "Request to vouch for a key migration"]).expect("valid alt tag"),
    ];
    tags.extend(friends.iter().map(|f| Tag::public_key(*f)));
    tags
}

/// The `p` tags to add to `current` so it follows everyone in `wanted`
/// (in order, without duplicates), at most `limit` of them.
pub fn follows_to_add(current: &[PublicKey], wanted: &[PublicKey], me: &PublicKey, limit: usize) -> Vec<PublicKey> {
    let have: HashSet<&PublicKey> = current.iter().collect();
    let mut seen = HashSet::new();
    wanted.iter().filter(|p| *p != me && !have.contains(p) && seen.insert(**p)).take(limit).copied().collect()
}

impl Core {
    /// Proficiency declarations (11871) of these people: kinds and note.
    pub async fn proficiencies(&self, who: &[PublicKey], fetch: bool) -> HashMap<PublicKey, (Vec<u16>, String)> {
        use nm_store::nostr_database::NostrDatabase;
        if who.is_empty() {
            return HashMap::new();
        }
        let f = Filter::new().kind(Kind::from(KIND_PROFICIENCY)).authors(who.to_vec());
        if fetch && let Ok(found) = self.client.fetch_events(f.clone()).timeout(Duration::from_secs(4)).await {
            for e in found {
                let _ = self.store.save_event(&e).await;
            }
        }
        let mut out: HashMap<PublicKey, (Event, Vec<u16>)> = HashMap::new();
        for e in self.store.query(f).await.map(|e| e.into_iter().collect::<Vec<_>>()).unwrap_or_default() {
            if out.get(&e.pubkey).is_none_or(|(old, _)| e.created_at > old.created_at) {
                let kinds = proficiency_kinds(&e);
                out.insert(e.pubkey, (e, kinds));
            }
        }
        out.into_iter().map(|(pk, (e, k))| (pk, (k, e.content.chars().take(280).collect()))).collect()
    }

    /// Say (or stop saying) that you verify key migrations for people you
    /// know: your 11871 gains or loses `k` 1; its other kinds and note stay.
    pub async fn set_verifies_migrations(self: &Arc<Self>, on: bool) -> Result<(), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let current = self.proficiencies(&[me], true).await.remove(&me);
        let (mut kinds, note) = current.unwrap_or_default();
        kinds.retain(|k| *k != 1);
        if on {
            kinds.push(1);
            kinds.sort_unstable();
        }
        let note = if note.trim().is_empty() && on {
            "I can check key migrations for people I know: get in touch another way before I vouch.".to_string()
        } else {
            note
        };
        let tags: Vec<Tag> = kinds.iter().map(|k| Tag::parse(["k", &k.to_string()]).expect("tag")).collect();
        self.publish(
            EventBuilder::new(Kind::from(KIND_PROFICIENCY), note).tags(tags),
            PowChoice::Off,
            MiningJob::default(),
        )
        .await?;
        Ok(())
    }

    /// Whether your own 11871 says you verify key migrations.
    pub async fn verifies_migrations(&self) -> bool {
        let Some(me) = self.account().await else { return false };
        self.proficiencies(&[me], false).await.get(&me).is_some_and(|(k, _)| k.contains(&1))
    }

    /// The old key's newest event of `kind` from your relays, discovery
    /// relays and its own outbox.
    async fn old_list(&self, old: &PublicKey, kind: Kind) -> Option<Event> {
        let mut relays: Vec<RelayUrl> = self.bootstrap_relays.clone();
        relays.extend(self.discovery_relays.iter().cloned());
        relays.extend(self.own_relays(old).await);
        relays.sort();
        relays.dedup();
        let filter = Filter::new().author(*old).kind(kind).limit(1);
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
        let fetched = self.client.fetch_events(target).timeout(Duration::from_secs(8)).await.ok();
        let stored = self.store.query(filter).await.ok();
        fetched.into_iter().flatten().chain(stored.into_iter().flatten()).max_by_key(|e| e.created_at)
    }

    async fn my_contacts(&self, me: &PublicKey) -> Option<Event> {
        self.store
            .query(Filter::new().author(*me).kind(Kind::ContactList).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next())
    }

    /// What can be brought over from the old key, and who to ask.
    pub async fn old_account(self: &Arc<Self>, old: &PublicKey) -> Result<OldAccount, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        if *old == me {
            return Err(CoreError::Publish("that's the account you're signed in with".into()));
        }
        let (profile, contacts) =
            tokio::join!(self.old_list(old, Kind::Metadata), self.old_list(old, Kind::ContactList));
        let mut out = OldAccount { pubkey: old.to_hex(), ..Default::default() };
        if let Some(p) = &profile {
            let all: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&p.content).unwrap_or_default();
            for k in crate::publish::PROFILE_FIELDS {
                if let Some(v) = all.get(*k).filter(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())) {
                    out.profile.insert((*k).into(), v.clone());
                }
            }
            out.name = crate::display_name(p).unwrap_or_default();
        }
        let theirs: Vec<PublicKey> = contacts.as_ref().map(|c| c.tags.public_keys().collect()).unwrap_or_default();
        let mine: Vec<PublicKey> =
            self.my_contacts(&me).await.map(|c| c.tags.public_keys().collect()).unwrap_or_default();
        out.follows = theirs.len();
        out.to_follow = follows_to_add(&mine, &theirs, &me, usize::MAX).len();

        // Mutuals: people who follow the old key back.
        let mut relays: Vec<RelayUrl> = self.bootstrap_relays.clone();
        relays.extend(self.discovery_relays.iter().cloned());
        relays.sort();
        relays.dedup();
        let followers_filter = Filter::new().kind(Kind::ContactList).pubkey(*old).limit(1000);
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![followers_filter.clone()])));
        let mut followers: HashSet<PublicKey> = HashSet::new();
        if let Ok(evs) = self.client.fetch_events(target).timeout(Duration::from_secs(8)).await {
            followers.extend(evs.into_iter().map(|e| e.pubkey));
        }
        if let Ok(evs) = self.store.query(followers_filter).await {
            followers.extend(evs.into_iter().map(|e| e.pubkey));
        }
        // Your follows first (people you still know), then in the old list's order.
        let my_set: HashSet<&PublicKey> = mine.iter().collect();
        let mut mutuals: Vec<PublicKey> =
            theirs.iter().filter(|p| followers.contains(p) && **p != me && *p != old).copied().collect();
        mutuals.sort_by_key(|p| !my_set.contains(p));
        mutuals.dedup();
        mutuals.truncate(40);
        self.fetch_missing_profiles(mutuals.clone());
        let names: HashMap<PublicKey, String> = self
            .profiles(&mutuals)
            .await
            .iter()
            .filter_map(|p| crate::display_name(p).map(|n| (p.pubkey, n)))
            .collect();
        let verifiers = self.proficiencies(&mutuals, true).await;
        out.friends = mutuals
            .iter()
            .map(|p| Friend {
                verifies: verifiers.get(p).is_some_and(|(k, _)| k.contains(&1)),
                pubkey: p.to_hex(),
                name: names
                    .get(p)
                    .cloned()
                    .unwrap_or_else(|| p.to_bech32().map(|b| b[..16].to_string() + "…").unwrap_or_default()),
            })
            .collect();

        out.claim = self.find_claim(old, &me).await.map(|c| c.id.to_hex());
        if let Ok(reqs) = self
            .store
            .query(
                Filter::new()
                    .author(me)
                    .kind(Kind::from(KIND_ATTESTATION_REQUEST))
                    .identifier(format!("key-migration:{}", old.to_hex())),
            )
            .await
            && let Some(r) = reqs.into_iter().max_by_key(|e| e.created_at)
        {
            out.asked = r.tags.public_keys().map(|p| p.to_hex()).collect();
        }
        Ok(out)
    }

    /// Ask people to vouch for your claim (they see it in their notifications).
    /// Everyone asked before stays asked.
    pub async fn request_vouches(
        self: &Arc<Self>,
        old: &PublicKey,
        friends: &[PublicKey],
    ) -> Result<Published, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let claim = self
            .find_claim(old, &me)
            .await
            .ok_or_else(|| CoreError::Publish("post your claim first: the request points people to it".into()))?;
        let before = self.old_account_asked(&me, old).await;
        let mut all: Vec<PublicKey> = before;
        for f in friends {
            if !all.contains(f) && f != &me && f != old {
                all.push(*f);
            }
        }
        if all.is_empty() {
            return Err(CoreError::Publish("pick at least one person to ask".into()));
        }
        let builder = EventBuilder::new(
            Kind::from(KIND_ATTESTATION_REQUEST),
            "My old key was compromised. If you know me, please check with me and vouch for my new key.",
        )
        .tags(request_tags(&claim.id, old, &all));
        self.publish(builder, PowChoice::Off, MiningJob::new()).await
    }

    async fn old_account_asked(&self, me: &PublicKey, old: &PublicKey) -> Vec<PublicKey> {
        self.store
            .query(
                Filter::new()
                    .author(*me)
                    .kind(Kind::from(KIND_ATTESTATION_REQUEST))
                    .identifier(format!("key-migration:{}", old.to_hex())),
            )
            .await
            .ok()
            .and_then(|r| r.into_iter().max_by_key(|e| e.created_at))
            .map(|r| r.tags.public_keys().collect())
            .unwrap_or_default()
    }

    /// Fill in your new profile from the old one: only fields your new
    /// profile doesn't have yet are copied.
    pub async fn copy_old_profile(self: &Arc<Self>, old: &PublicKey) -> Result<Published, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let theirs = self.old_list(old, Kind::Metadata).await.ok_or(CoreError::NotFound)?;
        let old_fields: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&theirs.content).unwrap_or_default();
        let current: serde_json::Map<String, serde_json::Value> = self
            .store
            .query(Filter::new().author(me).kind(Kind::Metadata).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next())
            .and_then(|e| serde_json::from_str(&e.content).ok())
            .unwrap_or_default();
        let mut edits = serde_json::Map::new();
        for k in crate::publish::PROFILE_FIELDS {
            let have = current.get(*k).and_then(|v| v.as_str()).is_some_and(|s| !s.trim().is_empty());
            if !have && let Some(v) = old_fields.get(*k).filter(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())) {
                edits.insert((*k).into(), v.clone());
            }
        }
        if edits.is_empty() {
            return Err(CoreError::Publish("your new profile already has everything the old one had".into()));
        }
        self.update_profile(edits).await
    }

    /// Follow the next batch of people the old key followed. Returns how many
    /// were added and how many are left; call again for the next batch.
    pub async fn adopt_follows(self: &Arc<Self>, old: &PublicKey) -> Result<(usize, usize), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        if !self.lists_ready().await {
            return Err(CoreError::Publish(
                "your lists haven't loaded from your relays yet, so changing follows now could erase them. Try again in a moment.".into(),
            ));
        }
        let theirs: Vec<PublicKey> =
            self.old_list(old, Kind::ContactList).await.ok_or(CoreError::NotFound)?.tags.public_keys().collect();
        // A new key may have no follow list at all yet; then there's nothing
        // to keep. An existing one is kept whole: only `p` tags are added.
        let current = self.my_contacts(&me).await;
        let mine: Vec<PublicKey> = current.as_ref().map(|c| c.tags.public_keys().collect()).unwrap_or_default();
        let add = follows_to_add(&mine, &theirs, &me, FOLLOW_BATCH);
        if add.is_empty() {
            return Ok((0, 0));
        }
        let mut tags: Vec<Tag> = current.as_ref().map(|c| c.tags.iter().cloned().collect()).unwrap_or_default();
        tags.extend(add.iter().map(|p| Tag::public_key(*p)));
        let content = current.map(|c| c.content.clone()).unwrap_or_default();
        self.publish(EventBuilder::new(Kind::ContactList, content).tags(tags), PowChoice::Off, MiningJob::new())
            .await?;
        let left = follows_to_add(&[mine, add.clone()].concat(), &theirs, &me, usize::MAX).len();
        Ok((add.len(), left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_only_missing_follows_in_batches() {
        let me = Keys::generate().public_key();
        let ks: Vec<PublicKey> = (0..5).map(|_| Keys::generate().public_key()).collect();
        let current = vec![ks[0]];
        let wanted = vec![ks[0], ks[1], me, ks[2], ks[1], ks[3], ks[4]];
        assert_eq!(follows_to_add(&current, &wanted, &me, 2), vec![ks[1], ks[2]]);
        assert_eq!(follows_to_add(&current, &wanted, &me, 99), vec![ks[1], ks[2], ks[3], ks[4]]);
        let tags = request_tags(&EventId::from_byte_array([1; 32]), &ks[0], &ks[1..3]);
        assert_eq!(tags.iter().filter(|t| t.kind() == "p").count(), 2);
        assert!(tags.iter().any(|t| t.kind() == "d" && t.content().unwrap().starts_with("key-migration:")));
    }
}
