//! Counts under each note: replies, reposts, reactions and zaps, and what
//! you did to it yourself. Counted from the local store; `fetch_engagement`
//! fills the store from relays. Muted people and likely spam don't count.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;

use crate::{Core, CoreError, Published, reply_parent};

/// What happened to one note.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Engagement {
    pub replies: u32,
    pub reposts: u32,
    pub reactions: u32,
    pub zap_sats: u64,
    /// The most used reactions, most first (at most three).
    pub top: Vec<(String, u32)>,
    /// Your reaction: what it was and its event (to take it back).
    pub mine: Option<(String, EventId)>,
    pub reposted: bool,
    /// Custom emoji among `top` and `mine` (":code:"): (image URL, whether
    /// you or someone you follow used it, so the picture may load).
    pub images: HashMap<String, (String, bool)>,
}

/// ":code:" for a NIP-30 custom emoji reaction.
fn custom_code(face: &str) -> Option<&str> {
    let code = face.strip_prefix(':')?.strip_suffix(':')?;
    (!code.is_empty() && code.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')).then_some(code)
}

/// How a reaction's content is shown: "+" (and empty) is a like, ❤️.
pub fn reaction_face(content: &str) -> Option<String> {
    match content.trim() {
        "" | "+" => Some("❤️".into()),
        "-" => None, // a dislike: not counted
        c => Some(c.chars().take(32).collect()),
    }
}

/// The note a reaction, repost or zap points at: the last `e` tag (NIP-25).
fn target(e: &Event) -> Option<EventId> {
    e.tags
        .iter()
        .rev()
        .find(|t| t.as_slice().first().map(String::as_str) == Some("e"))
        .and_then(|t| t.as_slice().get(1))
        .and_then(|h| EventId::from_hex(h).ok())
}

/// Everything that counts as engagement (for fetching it from relays).
const KINDS: [Kind; 7] = [
    Kind::TextNote,
    Kind::Comment,
    Kind::Repost,
    Kind::GenericRepost,
    Kind::Reaction,
    Kind::ZapReceipt,
    Kind::Custom(crate::feeds::KIND_VOICE_REPLY),
];

impl Core {
    /// Counts for these notes, from what's stored.
    /// A column's filters that need counts or trust (minimum zaps, hiding
    /// compromised keys), then its rank for each post that stays (0 for
    /// newest-first columns). Reposts are judged by the reposted note.
    pub async fn arrange(self: &Arc<Self>, spec: &crate::FeedSpec, events: &[Event]) -> HashMap<EventId, i64> {
        use crate::feedspec::Sort;
        let f = &spec.filters;
        let target = |e: &Event| -> (EventId, PublicKey) {
            if matches!(e.kind, Kind::Repost | Kind::GenericRepost)
                && let Some(id) = e.tags.event_ids().next()
            {
                let author = e.tags.public_keys().next().unwrap_or(e.pubkey);
                return (id, author);
            }
            (e.id, e.pubkey)
        };
        let needs_counts = f.min_zap_sats > 0 || spec.sort.ranked();
        let ids: Vec<EventId> = events.iter().map(|e| target(e).0).collect();
        let counts = if needs_counts { self.engagement(&ids).await } else { HashMap::new() };
        // A ranking of notes comes in its own order.
        let places = if spec.sort == Sort::Top { self.published_places(spec) } else { HashMap::new() };
        let mut compromised: HashMap<PublicKey, bool> = HashMap::new();
        let mut out = HashMap::new();
        // Ranked columns show each note once: the note itself if it's here,
        // otherwise its first repost.
        let originals: std::collections::HashSet<EventId> = events.iter().map(|e| e.id).collect();
        let mut shown: std::collections::HashSet<EventId> = std::collections::HashSet::new();
        for e in events {
            let (id, author) = target(e);
            if spec.sort.ranked() && ((id != e.id && originals.contains(&id)) || !shown.insert(id)) {
                continue;
            }
            let n = counts.get(&id).cloned().unwrap_or_default();
            if f.min_zap_sats > 0 && n.zap_sats < f.min_zap_sats {
                continue;
            }
            if f.hide_compromised {
                let bad = match compromised.get(&author) {
                    Some(b) => *b,
                    None => {
                        use nm_trust::attest::Status;
                        let status = self.attestation_status_local(&author).await;
                        let b = status.is_confident()
                            && matches!(status, Status::Migrated { .. } | Status::Compromised { .. });
                        compromised.insert(author, b);
                        b
                    }
                };
                if bad {
                    continue;
                }
            }
            let engagement = i64::from(n.reactions)
                + 2 * i64::from(n.reposts)
                + 3 * i64::from(n.replies)
                + (n.zap_sats / 100) as i64;
            let rank = match spec.sort {
                Sort::Recent => 0,
                Sort::Top => places.get(&id).copied().unwrap_or(engagement),
                Sort::Trusted => i64::from(self.score(&author).await.rank) * 1_000_000 + engagement,
            };
            out.insert(e.id, rank);
        }
        out
    }

    pub async fn engagement(self: &Arc<Self>, ids: &[EventId]) -> HashMap<EventId, Engagement> {
        let mut out: HashMap<EventId, Engagement> = ids.iter().map(|id| (*id, Engagement::default())).collect();
        if ids.is_empty() {
            return out;
        }
        let me = self.account().await;
        let mutes = self.mutes().await;

        // Reactions and reposts: counted from the store's engagement table,
        // without muted or spammy people.
        let excluded = self.engagement_excluded(&mutes, me).await;
        let targets: Vec<[u8; 32]> = ids.iter().map(|id| id.to_bytes()).collect();
        if let Ok(counts) = self.store.reactions(targets, me.map(|m| m.to_bytes()), excluded).await {
            for (target, r) in counts {
                let Some(n) = out.get_mut(&EventId::from_byte_array(target)) else { continue };
                n.reactions = r.reactions;
                n.reposts = r.reposts;
                n.reposted = r.reposted;
                n.mine = r.mine.and_then(|(face, id)| Some((reaction_face(&face)?, EventId::from_byte_array(id))));
                // "" and "+" are both a like.
                let mut faces: HashMap<String, u32> = HashMap::new();
                for (face, count) in r.faces {
                    if let Some(f) = reaction_face(&face) {
                        *faces.entry(f).or_default() += count;
                    }
                }
                let mut top: Vec<(String, u32)> = faces.into_iter().collect();
                top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                top.truncate(3);
                n.top = top;
            }
        }

        // Pictures for custom emoji reactions, from the reactions' own tags.
        let wanted: Vec<EventId> = out
            .iter()
            .filter(|(_, n)| {
                n.top.iter().any(|(f, _)| custom_code(f).is_some())
                    || n.mine.as_ref().is_some_and(|(f, _)| custom_code(f).is_some())
            })
            .map(|(id, _)| *id)
            .collect();
        if !wanted.is_empty() {
            let trusted: std::collections::HashSet<PublicKey> = match me {
                Some(me) => self.follows(&me).await.into_iter().chain([me]).collect(),
                None => Default::default(),
            };
            for id in wanted {
                let Some(n) = out.get_mut(&id) else { continue };
                let faces: Vec<String> = n
                    .top
                    .iter()
                    .map(|(f, _)| f.clone())
                    .chain(n.mine.iter().map(|(f, _)| f.clone()))
                    .filter(|f| custom_code(f).is_some())
                    .collect();
                let Ok(found) = self.store.query(Filter::new().kind(Kind::Reaction).event(id).limit(500)).await else {
                    continue;
                };
                for e in found.iter() {
                    let face = e.content.trim();
                    let Some(code) = custom_code(face) else { continue };
                    if !faces.iter().any(|f| f == face) {
                        continue;
                    }
                    let url = e.tags.iter().find_map(|t| {
                        let s = t.as_slice();
                        (s.len() >= 3 && s[0] == "emoji" && s[1] == code && s[2].starts_with("https://"))
                            .then(|| s[2].clone())
                    });
                    let Some(url) = url else { continue };
                    let ok = trusted.contains(&e.pubkey);
                    match n.images.get_mut(face) {
                        // A trusted person's copy wins.
                        Some(have) if !have.1 && ok => *have = (url, true),
                        Some(_) => {}
                        None => {
                            n.images.insert(face.to_string(), (url, ok));
                        }
                    }
                }
            }
        }

        // Replies (judged like any reply) and zaps (verified).
        let filter = Filter::new().events(ids.iter().copied()).kinds([
            Kind::TextNote,
            Kind::Comment,
            Kind::ZapReceipt,
            Kind::Custom(crate::feeds::KIND_VOICE_REPLY),
        ]);
        let Ok(events) = self.store.query(filter).await else { return out };
        for e in events.into_iter() {
            let mine = Some(e.pubkey) == me;
            if !mine && (mutes.people.contains(&e.pubkey) || self.spammy(&e).await) {
                continue;
            }
            if e.kind == Kind::ZapReceipt {
                let Some(id) = target(&e) else { continue };
                if !out.contains_key(&id) {
                    continue;
                }
                if let Some((zapper, msats)) = self.zap_counts(&e).await
                    && !mutes.people.contains(&zapper)
                    && let Some(n) = out.get_mut(&id)
                {
                    n.zap_sats += msats / 1000;
                }
            } else if let Some(p) = reply_parent(&e)
                && let Some(n) = out.get_mut(&p.id)
                && !mutes.threads.contains(&e.id)
            {
                n.replies += 1;
            }
        }
        out
    }

    /// People whose reactions and reposts aren't counted: muted, flooding,
    /// or scored as spam by nspam (unless you marked them "not spam").
    async fn engagement_excluded(
        &self,
        mutes: &crate::Mutes,
        me: Option<PublicKey>,
    ) -> std::collections::HashSet<[u8; 32]> {
        let (enabled, threshold) = {
            let p = self.prefs.read().await;
            (p.nspam_enabled, p.nspam_threshold)
        };
        let t = self.trust.read().await;
        let mut out: std::collections::HashSet<[u8; 32]> = mutes.people.iter().map(|p| p.to_bytes()).collect();
        for pk in t.duplicates.flooding() {
            if !t.safelist.contains(pk) {
                out.insert(pk.to_bytes());
            }
        }
        if enabled {
            for (pk, (score, _)) in &t.nspam {
                if *score >= threshold && !t.safelist.contains(pk) {
                    out.insert(pk.to_bytes());
                }
            }
        }
        if let Some(me) = me {
            out.remove(&me.to_bytes());
        }
        out
    }

    async fn spammy(self: &Arc<Self>, e: &Event) -> bool {
        if matches!(e.kind, Kind::TextNote | Kind::Comment) || e.kind.as_u16() == crate::feeds::KIND_VOICE_REPLY {
            return match self.judge(e, Default::default(), None).await {
                nm_trust::verdict::Verdict::Hide => true,
                nm_trust::verdict::Verdict::Collapse(r) => !matches!(r, nm_trust::verdict::Reason::LowTrust),
                nm_trust::verdict::Verdict::Show => false,
            };
        }
        let (enabled, threshold) = {
            let p = self.prefs.read().await;
            (p.nspam_enabled, p.nspam_threshold)
        };
        let t = self.trust.read().await;
        if t.safelist.contains(&e.pubkey) {
            return false;
        }
        t.duplicates.is_flooding(&e.pubkey)
            || (enabled && t.nspam.get(&e.pubkey).is_some_and(|(score, _)| *score >= threshold))
    }

    /// Fetch replies, reposts, reactions and zaps for these notes from
    /// relays into the store. The caller recounts afterwards.
    pub async fn fetch_engagement(self: &Arc<Self>, ids: &[EventId]) {
        if ids.is_empty() {
            return;
        }
        // With whatever other notes are being counted right now: one
        // request for what several columns show, not one per column.
        let core = self.clone();
        self.count_batch
            .ask(ids.to_vec(), move |ids: Vec<EventId>| {
                let core = core.clone();
                async move {
                    let filter = Filter::new().events(ids.iter().copied()).kinds(KINDS).limit(ids.len() * 200);
                    let _ = core.ask_quietly(filter, Duration::from_secs(6)).await;
                    ids.into_iter().collect()
                }
            })
            .await;
    }

    /// Take back your reaction (a NIP-09 deletion of it).
    pub async fn unreact(self: &Arc<Self>, reaction: &EventId) -> Result<Published, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let own = self.event(reaction).await.is_some_and(|e| e.pubkey == me && e.kind == Kind::Reaction);
        if !own {
            return Err(CoreError::NotFound);
        }
        let req = EventDeletionRequest::new().id(*reaction);
        self.publish(req.into_event_builder(), crate::PowChoice::Off, crate::pow::MiningJob::new()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces() {
        assert_eq!(reaction_face("+").as_deref(), Some("❤️"));
        assert_eq!(reaction_face("").as_deref(), Some("❤️"));
        assert_eq!(reaction_face("-"), None);
        assert_eq!(reaction_face("🔥").as_deref(), Some("🔥"));
    }

    #[test]
    fn reaction_targets_the_last_e() {
        let k = Keys::generate();
        let (a, b) = (EventId::from_byte_array([0; 32]), EventId::from_byte_array([1; 32]));
        let e = EventBuilder::new(Kind::Reaction, "+").tags([Tag::event(a), Tag::event(b)]).finalize(&k).unwrap();
        assert_eq!(target(&e), Some(b));
    }
}
