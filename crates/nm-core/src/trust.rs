//! Trust in the core: keeps the web-of-trust graph current, judges notes for
//! timelines, and answers attestation questions about an account.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use nm_store::nostr_database::NostrDatabase;
use nm_trust::attest::{self, KIND_ATTESTATION, KIND_ATTESTOR_RECOMMENDATION, Status, Weigher};
use nm_trust::spam::Duplicates;
use nm_trust::verdict::{self, Facts, Policy, Verdict};
use nm_trust::wot::{Graph, Score};
use nostr_sdk::prelude::*;

use crate::{Core, CoreEvent};

/// Trust state for the signed-in account.
#[derive(Default)]
pub(crate) struct TrustState {
    pub graph: Graph,
    /// The graph has at least your own follows (from your contact list).
    /// Until then, nobody is collapsed for being "outside your network".
    pub ready: bool,
    pub duplicates: Duplicates,
    /// What each relay delivered first, and how much was duplicate floods.
    pub relays: nm_trust::spam::RelayTally,
    /// Authors you've marked "not spam".
    pub safelist: HashSet<PublicKey>,
    /// Mutes from your kind 10000 list (public and private).
    pub mutes: crate::lists::Mutes,
    /// nspam raw scores by author, with how many notes they were scored on.
    pub nspam: std::collections::HashMap<PublicKey, (f32, usize)>,
    /// Authors queued for (re)scoring, and when each was last scored.
    pub nspam_pending: HashSet<PublicKey>,
    pub nspam_checked: std::collections::HashMap<PublicKey, std::time::Instant>,
    /// Keys your network says were compromised, with since when (if known).
    pub compromised: std::collections::HashMap<PublicKey, Option<Timestamp>>,
    /// Authors collapsed this session: (why, how many of their posts).
    pub filtered: std::collections::HashMap<PublicKey, (String, u32)>,
    /// NIP-85: you have a rank provider.
    pub provider_on: bool,
    pub provider_fetcher: bool,
    /// Ranks your provider gave (0 = no card), and who to ask about next.
    pub provider_ranks: std::collections::HashMap<PublicKey, u8>,
    pub provider_wanted: HashSet<PublicKey>,
    /// Your TrustR ranking, for the account it was made for.
    pub trustr: Option<crate::trustr::Ranking>,
}

impl TrustState {
    /// Someone's trust from every source: your web of trust, then TrustR,
    /// then your NIP-85 providers.
    fn card(&self, pk: &PublicKey) -> nm_trust::provider::TrustCard {
        use nm_trust::provider::{RankCards, TrustProvider, Trustr, combine};
        let nip85 = RankCards(&self.provider_ranks);
        let trustr = self.trustr.as_ref().map(|r| Trustr(&r.ranks));
        let mut providers: Vec<&dyn TrustProvider> = vec![&self.graph];
        providers.extend(trustr.as_ref().map(|t| t as &dyn TrustProvider));
        providers.push(&nip85);
        combine(&providers, pk).expect("your web of trust always answers")
    }
}

/// What the Safety screen shows.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SafetyReport {
    pub safelist: Vec<PersonNote>,
    pub filtered: Vec<PersonNote>,
    /// NIP-85 rank providers: service key (as `pubkey`), name, relay (as `reason`).
    pub providers: Vec<PersonNote>,
    /// What Nevermore asked your signer to sign for this account, newest
    /// first (the audit log).
    pub signatures: Vec<SignatureNote>,
    /// Relays dropped this session for sending mostly duplicate floods
    /// (url as `name`, duplicates as `count`).
    pub noisy_relays: Vec<PersonNote>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SignatureNote {
    pub at: u64,
    pub kind: u16,
    /// "signed", "declined", "failed", "cancelled".
    pub outcome: String,
    pub summary: String,
    pub id: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PersonNote {
    pub pubkey: String,
    pub name: String,
    pub reason: String,
    pub count: u32,
}

/// The trust rank someone in your network needs for their media to load.
const MEDIA_NETWORK_RANK: u8 = 5;

impl Core {
    /// Rebuild the web of trust from the store, fetching what's missing:
    /// your follows' contact lists and their mutes and reports.
    pub async fn refresh_trust(self: &Arc<Self>) {
        let Some(me) = self.account().await else { return };
        self.load_trustr().await;
        let follows = self.follows(&me).await;
        // Your follows count straight away, from your own contact list; the
        // wider network (their follows) fills in after the fetches below.
        let quick = self.build_graph(&me, &follows).await;
        {
            let mut t = self.trust.write().await;
            t.graph = quick;
            t.ready = !follows.is_empty();
        }
        let _ = self.events.send(CoreEvent::TrustUpdated);
        if !follows.is_empty() {
            let lists = Filter::new().authors(follows.iter().copied()).kinds([Kind::ContactList, Kind::MuteList]);
            let reports = Filter::new().authors(follows.iter().copied()).kind(Kind::Reporting).limit(2000);
            let recs = Filter::new().authors(follows.iter().copied()).kind(Kind::from(KIND_ATTESTOR_RECOMMENDATION));
            // Your follows' attestations about compromised/migrated keys.
            let attests = Filter::new()
                .authors(follows.iter().copied())
                .kind(Kind::from(KIND_ATTESTATION))
                .hashtags(["key-migration", "key-compromised"]);
            for f in [lists, reports, recs, attests] {
                let _ = self.ask(f, Duration::from_secs(15)).await;
            }
        }
        let graph = self.build_graph(&me, &follows).await;
        {
            let mut t = self.trust.write().await;
            t.graph = graph;
            t.ready = true;
        }
        self.refresh_compromised(&follows).await;
        self.start_rank_fetcher().await;
        let _ = self.events.send(CoreEvent::TrustUpdated);
    }

    /// Keys your network says were compromised, and since when, from your
    /// follows' attestations already on this computer.
    async fn refresh_compromised(&self, follows: &[PublicKey]) {
        let attests = Filter::new()
            .authors(follows.iter().copied())
            .kind(Kind::from(KIND_ATTESTATION))
            .hashtags(["key-migration", "key-compromised"]);
        let Ok(found) = self.store.query(attests).await else { return };
        let mut subjects: HashSet<PublicKey> = HashSet::new();
        for e in found.iter() {
            subjects.extend(e.tags.public_keys());
            for t in e.tags.iter().filter(|t| t.kind() == "a") {
                if let Some(c) = t.content().and_then(|c| Coordinate::parse(c).ok()) {
                    subjects.insert(c.public_key);
                }
            }
        }
        let mut compromised = std::collections::HashMap::new();
        for pk in subjects.into_iter().take(500) {
            // Only when your network's word is strong enough to show the
            // banner too: one follow's (or a stranger's, vouched by one)
            // claim doesn't collapse someone's posts.
            let status = self.attestation_status_local(&pk).await;
            if !status.is_confident() {
                continue;
            }
            if let Status::Migrated { since, .. } | Status::Compromised { since, .. } = status {
                compromised.insert(pk, since);
            }
        }
        self.trust.write().await.compromised = compromised;
    }

    pub(crate) async fn build_graph(&self, me: &PublicKey, follows: &[PublicKey]) -> Graph {
        let mine = self
            .store
            .query(Filter::new().author(*me).kind(Kind::ContactList).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next());
        let theirs: Vec<Event> = if follows.is_empty() {
            Vec::new()
        } else {
            self.store
                .query(Filter::new().authors(follows.iter().copied()).kind(Kind::ContactList))
                .await
                .map(|s| s.into_iter().collect())
                .unwrap_or_default()
        };
        let mut graph = Graph::build(*me, mine.as_ref(), &theirs);
        if !follows.is_empty() {
            let flags: Vec<Event> = self
                .store
                .query(Filter::new().authors(follows.iter().copied()).kinds([Kind::MuteList, Kind::Reporting]))
                .await
                .map(|s| s.into_iter().collect())
                .unwrap_or_default();
            graph.add_flags(&flags);
        }
        graph
    }

    /// Whose pictures and media load without asking: you and the people you
    /// follow, and your wider network when you chose that (Settings › Media).
    /// The rank asked of the network is the one columns ask of strangers.
    pub async fn media_trusted(&self) -> std::collections::HashSet<PublicKey> {
        let mut trusted = std::collections::HashSet::new();
        let Some(me) = self.account().await else { return trusted };
        trusted.extend(self.follows(&me).await);
        trusted.insert(me);
        if self.prefs.read().await.media_from_network {
            trusted.extend(self.trust.read().await.graph.network(MEDIA_NETWORK_RANK));
        }
        trusted
    }

    /// The same question about one person (a profile's own picture).
    pub async fn loads_media(&self, pk: &PublicKey) -> bool {
        let score = self.trust.read().await.graph.score(pk);
        match score.hop {
            nm_trust::wot::Hop::Me | nm_trust::wot::Hop::Follow => true,
            nm_trust::wot::Hop::FollowOfFollow => {
                score.rank >= MEDIA_NETWORK_RANK && self.prefs.read().await.media_from_network
            }
            nm_trust::wot::Hop::Unknown => false,
        }
    }

    /// Web-of-trust score for one key.
    pub async fn score(&self, pk: &PublicKey) -> Score {
        self.trust.read().await.graph.score(pk)
    }

    /// Someone's trust from every provider: your web of trust, then TrustR
    /// and your NIP-85 providers for people outside your follows (asked for in the
    /// background when not known yet).
    pub async fn trust_card(&self, pk: &PublicKey) -> nm_trust::provider::TrustCard {
        let mut t = self.trust.write().await;
        let _ = Core::provider_rank(&mut t, pk);
        t.card(pk)
    }

    /// Judge a note for a column. `parent_created_at` is for replies.
    pub async fn judge(&self, event: &Event, mut policy: Policy, parent_created_at: Option<Timestamp>) -> Verdict {
        let (network_only, pow_pass) = {
            let p = self.prefs.read().await;
            (p.notifications_network_only, p.pow_passes_trust && crate::pow::pow_of(event) >= p.pow_badge_min.max(1))
        };
        if policy.network_rule && !network_only {
            policy.min_rank = 0;
        }
        // A zap is judged by who sent it, not the wallet service that signed.
        let who = crate::notices::actor(event);
        let nspam_flag = self.nspam_flag(event).await;
        let mut t = self.trust.write().await;
        // A compromised key's posts from after the compromise: collapsed with
        // a warning, even if you follow it.
        if let Some(since) = t.compromised.get(&who)
            && since.is_none_or(|s| event.created_at >= s)
            && !matches!(t.graph.score(&who).hop, nm_trust::wot::Hop::Me)
        {
            return Verdict::Collapse(nm_trust::verdict::Reason::Compromised);
        }
        // Don't call anyone an outsider before we know who's inside.
        if !t.ready {
            policy.min_rank = 0;
        }
        t.duplicates.observe(event);
        let mut score = t.graph.score(&who);
        // Outside your follows your graph knows little: TrustR's rank, or
        // else your NIP-85 providers', counts there (if it's higher).
        let _ = Core::provider_rank(&mut t, &who);
        score.rank = t.card(&who).rank;
        let facts = Facts {
            event,
            score,
            safelisted: t.safelist.contains(&who),
            muted: t.mutes.hides(event),
            // (Nor a flooder: people you follow are exempt, once they're known.)
            flooding: t.ready && t.duplicates.is_flooding(&who),
            parent_created_at,
            nspam_flag,
            pow_pass,
        };
        let v = verdict::judge(&facts, policy);
        // Remember who got collapsed, for the Safety screen.
        if let Verdict::Collapse(reason) = &v
            && !matches!(reason, nm_trust::verdict::Reason::Compromised)
        {
            if t.filtered.len() > 500 && !t.filtered.contains_key(&who) {
                t.filtered.clear();
            }
            let entry = t.filtered.entry(who).or_insert_with(|| (reason.describe(), 0));
            entry.0 = reason.describe();
            entry.1 += 1;
        }
        v
    }

    /// nspam on a stranger's reply: scores the author from their last 1–10
    /// notes on this computer (cached; rescored once they have 5+ notes).
    /// Never applies to you, people you follow, or "not spam" authors.
    async fn nspam_flag(&self, event: &Event) -> bool {
        let (enabled, threshold) = {
            let p = self.prefs.read().await;
            (p.nspam_enabled, p.nspam_threshold)
        };
        if !enabled || !(crate::is_reply(event) || event.kind == Kind::Comment) {
            return false;
        }
        let cached = {
            let t = self.trust.read().await;
            let me = self.signer.read().await.as_ref().map(|s| s.account());
            if Some(event.pubkey) == me
                || matches!(t.graph.score(&event.pubkey).hop, nm_trust::wot::Hop::Me | nm_trust::wot::Hop::Follow)
                || t.safelist.contains(&event.pubkey)
            {
                return false;
            }
            t.nspam.get(&event.pubkey).copied()
        };
        // Scored from five or more notes: settled, no need to look again.
        if let Some((score, n)) = cached
            && n >= 5
        {
            return score >= threshold;
        }
        // Not scored yet, or scored on too few notes: score in the
        // background. Until then the note isn't flagged; once the score is
        // in, columns re-judge (TrustUpdated).
        let fresh = {
            let mut t = self.trust.write().await;
            let recent = t.nspam_checked.get(&event.pubkey).is_some_and(|at| at.elapsed().as_secs() < 600);
            !recent && t.nspam_pending.insert(event.pubkey)
        };
        if fresh {
            let _ = self.nspam_jobs.send(event.pubkey);
        }
        cached.is_some_and(|(score, _)| score >= threshold)
    }

    /// Mark an author as "not spam" (kept, and synced with your settings).
    pub async fn safelist(self: &Arc<Self>, pk: PublicKey) {
        self.edit_safelist(pk, true).await;
    }

    /// Take someone off the "not spam" list.
    pub async fn unsafelist(self: &Arc<Self>, pk: PublicKey) {
        self.edit_safelist(pk, false).await;
    }

    async fn edit_safelist(self: &Arc<Self>, pk: PublicKey, add: bool) {
        let mut prefs = self.prefs().await;
        prefs.safelist.retain(|h| *h != pk.to_hex());
        if add {
            prefs.safelist.push(pk.to_hex());
        }
        if let Err(e) = self.set_prefs(prefs).await {
            tracing::warn!("couldn't save the safelist: {e}");
        }
        if add {
            self.trust.write().await.filtered.remove(&pk);
        }
    }

    /// Mirror the saved safelist into the trust state (start, prefs changed).
    pub(crate) async fn load_safelist(&self) {
        let list: HashSet<PublicKey> =
            self.prefs.read().await.safelist.iter().filter_map(|h| PublicKey::from_hex(h).ok()).collect();
        self.trust.write().await.safelist = list;
    }

    /// The "not spam" list and who was collapsed this session, with names.
    pub async fn safety_report(self: &Arc<Self>) -> SafetyReport {
        type Filtered = Vec<(PublicKey, (String, u32))>;
        let (safe, filtered): (Vec<PublicKey>, Filtered) = {
            let t = self.trust.read().await;
            let mut f: Vec<_> = t.filtered.iter().map(|(k, v)| (*k, v.clone())).collect();
            f.sort_by_key(|e| std::cmp::Reverse(e.1.1));
            f.truncate(200);
            (t.safelist.iter().copied().collect(), f)
        };
        let providers = self.trust_providers().await;
        let mut people: Vec<PublicKey> = safe.clone();
        people.extend(filtered.iter().map(|(k, _)| *k));
        people.extend(providers.iter().filter_map(|p| PublicKey::from_hex(&p.service).ok()));
        self.fetch_missing_profiles(people.clone());
        let names: std::collections::HashMap<PublicKey, String> =
            self.profiles(&people).await.iter().filter_map(|p| crate::display_name(p).map(|n| (p.pubkey, n))).collect();
        let name = |k: &PublicKey| names.get(k).cloned().unwrap_or_else(|| format!("{}…", &k.to_hex()[..12]));
        let mut safelist: Vec<PersonNote> = safe
            .iter()
            .map(|k| PersonNote { pubkey: k.to_hex(), name: name(k), reason: String::new(), count: 0 })
            .collect();
        safelist.sort_by_key(|p| p.name.to_lowercase());
        let me = self.account().await.map(|m| m.to_bytes());
        let signatures = self
            .store
            .audit_log(400)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|e| Some(e.account) == me)
            .take(100)
            .map(|e| SignatureNote {
                at: e.at,
                kind: e.kind,
                outcome: e.outcome,
                summary: e.summary,
                id: e.event_id.map(|b| EventId::from_byte_array(b).to_hex()).unwrap_or_default(),
            })
            .collect();
        let noisy_relays = self
            .noisy_relays()
            .await
            .into_iter()
            .map(|(url, n)| PersonNote { pubkey: String::new(), name: url, reason: String::new(), count: n })
            .collect();
        SafetyReport {
            noisy_relays,
            signatures,
            providers: providers
                .iter()
                .filter_map(|p| {
                    let k = PublicKey::from_hex(&p.service).ok()?;
                    let mut relay = p.relay.clone();
                    if p.private {
                        relay = format!("{relay} (private)").trim().to_string();
                    }
                    Some(PersonNote { pubkey: k.to_hex(), name: name(&k), reason: relay, count: 0 })
                })
                .collect(),
            safelist,
            filtered: filtered
                .iter()
                .map(|(k, (reason, count))| PersonNote {
                    pubkey: k.to_hex(),
                    name: name(k),
                    reason: reason.clone(),
                    count: *count,
                })
                .collect(),
        }
    }

    /// Attestation status of an account: compromised, migrated, the new key
    /// of someone, disputed, or nothing. Fetches claims and vouches about it.
    /// The newest migration claim (kind 1 from `new`, naming `old` as its
    /// previous key), if this computer has it.
    pub async fn migration_claim(&self, old: &PublicKey, new: &PublicKey) -> Option<EventId> {
        let f = Filter::new().author(*new).kind(Kind::TextNote).hashtag("key-migration").pubkey(*old);
        let mut found: Vec<Event> = self.store.query(f).await.ok()?.into_iter().collect();
        found.sort_by_key(|e| std::cmp::Reverse(e.created_at));
        found.first().map(|e| e.id)
    }

    pub async fn attestation_status(self: &Arc<Self>, subject: &PublicKey) -> Status {
        let about_them = Filter::new()
            .pubkey(*subject)
            .kinds([Kind::from(KIND_ATTESTATION), Kind::TextNote])
            .hashtags(["key-migration", "key-compromised"]);
        let their_claims = Filter::new().author(*subject).kind(Kind::TextNote).hashtag("key-migration");
        for f in [about_them.clone(), their_claims.clone()] {
            if let Ok(events) = self.ask(f, Duration::from_secs(8)).await {
                self.announce(events.into_iter().collect());
            }
        }
        // Vouches point at claims; fetch those too.
        let claims =
            self.store.query(their_claims.clone()).await.map(|s| s.into_iter().collect::<Vec<_>>()).unwrap_or_default();
        let mut claim_ids: Vec<EventId> = claims.iter().map(|e| e.id).collect();
        if let Ok(found) = self.store.query(about_them.clone().kind(Kind::TextNote)).await {
            claim_ids.extend(found.into_iter().map(|e| e.id));
        }
        if !claim_ids.is_empty() {
            let vouches = Filter::new().kind(Kind::from(KIND_ATTESTATION)).events(claim_ids);
            if let Ok(found) = self.ask(vouches, Duration::from_secs(8)).await {
                self.announce(found.into_iter().collect());
            }
        }
        self.attestation_status_local(subject).await
    }

    /// Attestation status from what's already on this computer (no fetching).
    pub async fn attestation_status_local(&self, subject: &PublicKey) -> Status {
        let about_them = Filter::new()
            .pubkey(*subject)
            .kinds([Kind::from(KIND_ATTESTATION), Kind::TextNote])
            .hashtags(["key-migration", "key-compromised"]);
        let their_claims = Filter::new().author(*subject).kind(Kind::TextNote).hashtag("key-migration");
        let mut events: Vec<Event> = Vec::new();
        for f in [about_them, their_claims] {
            if let Ok(found) = self.store.query(f).await {
                events.extend(found);
            }
        }
        let claims: Vec<Event> = events.iter().filter(|e| e.kind == Kind::TextNote).cloned().collect();
        let claim_ids: Vec<EventId> = claims.iter().map(|e| e.id).collect();
        if !claim_ids.is_empty()
            && let Ok(found) =
                self.store.query(Filter::new().kind(Kind::from(KIND_ATTESTATION)).events(claim_ids)).await
        {
            events.extend(found);
        }
        let mut seen = std::collections::HashSet::new();
        let attestations: Vec<Event> =
            events.iter().filter(|e| e.kind.as_u16() == KIND_ATTESTATION && seen.insert(e.id)).cloned().collect();
        let recs: Vec<Event> = match self.account().await {
            Some(me) => {
                let follows = self.follows(&me).await;
                self.store
                    .query(Filter::new().authors(follows).kind(Kind::from(KIND_ATTESTOR_RECOMMENDATION)))
                    .await
                    .map(|s| s.into_iter().collect())
                    .unwrap_or_default()
            }
            None => Vec::new(),
        };
        let t = self.trust.read().await;
        let weigher = Weigher::new(&t.graph, &recs);
        attest::status(subject, &claims, &attestations, &weigher, Timestamp::now())
    }
}

impl Core {
    /// Find the claim note behind a migration between `old` and `new`.
    pub(crate) async fn find_claim(&self, old: &PublicKey, new: &PublicKey) -> Option<attest::Claim> {
        let filter = Filter::new().author(*new).kind(Kind::TextNote).hashtag("key-migration");
        let claims = self.store.query(filter).await.ok()?;
        claims.iter().filter_map(attest::Claim::parse).filter(|c| c.old_key == *old).max_by_key(|c| c.created_at)
    }

    /// Vouch for (or revoke, or dispute) the claim that `old` moved to `new`.
    /// `note` says how you checked ("met in person at BitFest").
    pub async fn attest_migration(
        self: &Arc<Self>,
        old: &PublicKey,
        new: &PublicKey,
        state: attest::State,
        note: &str,
    ) -> Result<crate::Published, crate::CoreError> {
        let me = self.account().await.ok_or(crate::CoreError::SignedOut)?;
        let claim = self.find_claim(old, new).await.ok_or(crate::CoreError::NotFound)?;
        let builder =
            EventBuilder::new(Kind::from(KIND_ATTESTATION), note).tags(attest::vouch_tags(&me, &claim, state));
        let published = self.publish(builder, crate::PowChoice::Off, crate::pow::MiningJob::new()).await?;
        let _ = self.events.send(CoreEvent::TrustUpdated);
        Ok(published)
    }

    /// From your new key: say your old key was compromised and this is you now.
    pub async fn claim_migration(
        self: &Arc<Self>,
        old: &PublicKey,
        text: &str,
        compromised_at: Option<Timestamp>,
    ) -> Result<crate::Published, crate::CoreError> {
        let me = self.account().await.ok_or(crate::CoreError::SignedOut)?;
        if *old == me {
            return Err(crate::CoreError::Publish(
                "that's the account you're signed in with; sign in with your new key".into(),
            ));
        }
        let builder = EventBuilder::new(Kind::TextNote, text).tags(attest::claim_tags(old, None, compromised_at));
        self.publish(builder, crate::PowChoice::Default, crate::pow::MiningJob::new()).await
    }

    /// Whether I've vouched for the `old` → `new` claim (my newest attestation).
    pub async fn my_attestation(&self, old: &PublicKey, new: &PublicKey) -> Option<attest::State> {
        let me = self.account().await?;
        let claim = self.find_claim(old, new).await?;
        let filter = Filter::new().author(me).kind(Kind::from(KIND_ATTESTATION)).event(claim.id);
        let found = self.store.query(filter).await.ok()?;
        found.iter().filter_map(attest::Attestation::parse).max_by_key(|a| a.created_at).map(|a| a.state)
    }
}

/// Scores authors for nspam from their last 1–10 notes on this computer,
/// a batch at a time, then tells columns to re-judge (once per batch).
pub(crate) async fn nspam_worker(
    core: std::sync::Weak<Core>,
    mut queue: tokio::sync::mpsc::UnboundedReceiver<PublicKey>,
) {
    while let Some(first) = queue.recv().await {
        let mut batch = vec![first];
        while let Ok(pk) = queue.try_recv() {
            batch.push(pk);
            if batch.len() >= 64 {
                break;
            }
        }
        let Some(core) = core.upgrade() else { return };
        let mut changed = false;
        for pk in batch {
            let notes: Vec<Event> = core
                .store
                .query(Filter::new().author(pk).kinds([Kind::TextNote, Kind::Comment]).limit(10))
                .await
                .map(|s| s.into_iter().collect())
                .unwrap_or_default();
            let cached = core.trust.read().await.nspam.get(&pk).copied();
            // Nothing to score, or already scored on as many notes as there are.
            if notes.is_empty() || cached.is_some_and(|(_, n)| n >= notes.len()) {
                let mut t = core.trust.write().await;
                t.nspam_pending.remove(&pk);
                t.nspam_checked.insert(pk, std::time::Instant::now());
                continue;
            }
            let inputs: Vec<nm_trust::nspam::NoteInput> = notes
                .iter()
                .map(|e| nm_trust::nspam::NoteInput {
                    content: e.content.clone(),
                    tags: e.tags.iter().map(|t| t.as_slice().to_vec()).collect(),
                    created_at: e.created_at.as_secs() as i64,
                })
                .collect();
            let count = inputs.len();
            let score = tokio::task::spawn_blocking(move || {
                nm_trust::nspam::Classifier::bundled().and_then(|c| c.raw_score(&inputs))
            })
            .await
            .ok()
            .flatten();
            let mut t = core.trust.write().await;
            t.nspam_pending.remove(&pk);
            if t.nspam_checked.len() > 20_000 {
                t.nspam_checked.clear();
            }
            t.nspam_checked.insert(pk, std::time::Instant::now());
            if let Some(score) = score {
                if t.nspam.len() > 5000 {
                    t.nspam.clear();
                }
                let before = t.nspam.insert(pk, (score, count));
                changed |= before.is_none_or(|(s, _)| s != score);
            }
        }
        if changed {
            let _ = core.events.send(CoreEvent::TrustUpdated);
        }
    }
}
