//! Private messages (NIP-17): gift-wrapped (NIP-59), opened through your
//! signer, kept decrypted only inside the encrypted database.
//!
//! - Receiving: kind 1059 wraps addressed to you, from your DM relays (kind
//!   10050) and inbox. Each needs two signer requests (open the wrap, open
//!   the seal), so they're opened newest first, a few at a time, and never
//!   twice (opened or given-up wraps are remembered).
//! - Sending: one rumor (kind 14, unsigned), sealed by your signer to each
//!   recipient and to yourself, each seal wrapped with a one-time key and
//!   sent only to that person's DM relays. No client tag, no PoW.
//! - Requests: conversations you haven't replied to, with people outside
//!   your network, are kept apart; their media doesn't load.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use nm_store::{AuditEntry, DmRow};
use nostr::nips::nip44;
use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::{Core, CoreError, CoreEvent};

/// At most this many wraps open at the same time (each is two signer requests).
const OPENING: usize = 4;

/// Who's in a message, as the conversation key: everyone but you, sorted
/// (you alone for notes to yourself).
pub fn conversation_of(rumor: &UnsignedEvent, me: &PublicKey) -> String {
    let mut people: BTreeSet<String> = rumor.tags.public_keys().filter(|p| p != me).map(|p| p.to_hex()).collect();
    if rumor.pubkey != *me {
        people.insert(rumor.pubkey.to_hex());
    }
    if people.is_empty() {
        return me.to_hex();
    }
    people.into_iter().collect::<Vec<_>>().join(",")
}

/// The people in a conversation key.
pub fn conversation_people(conversation: &str) -> Vec<PublicKey> {
    conversation.split(',').filter_map(|h| PublicKey::from_hex(h).ok()).collect()
}

/// Random time up to two days back, so wraps and seals don't reveal when a
/// message was sent (NIP-59).
fn jittered_now() -> Timestamp {
    let mut b = [0u8; 4];
    getrandom_bytes(&mut b);
    let back = u32::from_le_bytes(b) as u64 % (2 * 24 * 3600);
    Timestamp::from_secs(Timestamp::now().as_secs().saturating_sub(back))
}

fn getrandom_bytes(buf: &mut [u8]) {
    // A throwaway key is 32 random bytes from the OS: borrow them.
    let k = Keys::generate();
    let bytes = k.secret_key().to_secret_bytes();
    for (i, b) in buf.iter_mut().enumerate() {
        *b = bytes[i % 32];
    }
}

/// One message, for the UI.
#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub id: String,
    pub sender: String,
    pub mine: bool,
    pub kind: u16,
    pub text: String,
    pub at: u64,
    /// For kind 15 file messages: the file's URL and type.
    pub file_url: String,
    pub file_type: String,
}

/// One conversation in the list.
#[derive(Debug, Clone, Serialize)]
pub struct Conversation {
    pub id: String,
    pub people: Vec<String>,
    pub last_text: String,
    pub last_at: u64,
    pub last_mine: bool,
    pub count: u32,
    /// From someone outside your network whom you haven't answered.
    pub request: bool,
    /// Their last message is newer than when you last looked (not for
    /// requests: those never count as unread).
    pub unread: bool,
}

/// Why a wrap couldn't be opened.
#[derive(Debug)]
enum Unopened {
    /// Not for us, broken, or forged: remember and never ask again.
    Bad(&'static str),
    /// The signer didn't answer or said no: try again another time.
    Later,
}

impl Core {
    /// Open one gift wrap: wrap → seal (signed by the sender) → rumor.
    async fn open_wrap(&self, wrap: &Event) -> Result<UnsignedEvent, Unopened> {
        let signer = self.signer.read().await.clone().ok_or(Unopened::Later)?;
        if wrap.kind != Kind::GiftWrap {
            return Err(Unopened::Bad("not a gift wrap"));
        }
        let seal_json = signer.nip44_decrypt(&wrap.pubkey, &wrap.content).await.map_err(|e| match e {
            nm_signer::SignerError::Declined(_) | nm_signer::SignerError::Timeout => Unopened::Later,
            _ => Unopened::Bad("couldn't open the wrap"),
        })?;
        let seal = Event::from_json(&seal_json).map_err(|_| Unopened::Bad("unreadable seal"))?;
        if seal.kind != Kind::Seal {
            return Err(Unopened::Bad("not a seal"));
        }
        seal.verify().map_err(|_| Unopened::Bad("forged seal"))?;
        let rumor_json = signer.nip44_decrypt(&seal.pubkey, &seal.content).await.map_err(|e| match e {
            nm_signer::SignerError::Declined(_) | nm_signer::SignerError::Timeout => Unopened::Later,
            _ => Unopened::Bad("couldn't open the seal"),
        })?;
        let mut rumor = UnsignedEvent::from_json(&rumor_json).map_err(|_| Unopened::Bad("unreadable message"))?;
        // The seal's signer is the sender; a rumor claiming otherwise is forged.
        if rumor.pubkey != seal.pubkey {
            return Err(Unopened::Bad("sender doesn't match the seal"));
        }
        if !matches!(rumor.kind.as_u16(), 14 | 15) {
            return Err(Unopened::Bad("not a message"));
        }
        rumor.ensure_id();
        Ok(rumor)
    }

    /// Open wraps we haven't opened yet (newest first, a few at a time) and
    /// keep the messages. Returns how many new messages arrived.
    pub async fn open_wraps(self: &Arc<Self>, mut wraps: Vec<Event>) -> usize {
        let Some(me) = self.account().await else { return 0 };
        wraps.retain(|w| w.kind == Kind::GiftWrap && w.tags.public_keys().any(|p| p == me));
        if wraps.is_empty() {
            return 0;
        }
        let ids: Vec<[u8; 32]> = wraps.iter().map(|w| w.id.to_bytes()).collect();
        let unopened: std::collections::HashSet<[u8; 32]> =
            self.store.dm_unopened(ids).await.unwrap_or_default().into_iter().collect();
        wraps.retain(|w| unopened.contains(&w.id.to_bytes()));
        wraps.sort_by_key(|w| std::cmp::Reverse(w.created_at));
        wraps.dedup_by_key(|w| w.id);
        let total = wraps.len();
        let mut added = 0;
        let mut done = 0;
        for chunk in wraps.chunks(OPENING) {
            let mut set = tokio::task::JoinSet::new();
            for w in chunk.iter().cloned() {
                let core = self.clone();
                set.spawn(async move { (core.open_wrap(&w).await, w) });
            }
            while let Some(Ok((result, wrap))) = set.join_next().await {
                done += 1;
                match result {
                    Ok(rumor) => {
                        let row = DmRow {
                            wrap_id: wrap.id.to_bytes(),
                            account: me.to_bytes(),
                            conversation: conversation_of(&rumor, &me),
                            rumor_id: rumor.id.expect("ensured").to_bytes(),
                            sender: rumor.pubkey.to_bytes(),
                            kind: rumor.kind.as_u16(),
                            created_at: rumor.created_at.as_secs(),
                            json: rumor.as_json(),
                        };
                        if self.store.put_dm(row).await.unwrap_or(false) {
                            added += 1;
                        }
                    }
                    Err(Unopened::Bad(why)) => {
                        let _ = self.store.mark_dm_unreadable(wrap.id.to_bytes(), me.to_bytes(), why).await;
                    }
                    Err(Unopened::Later) => {}
                }
            }
            let _ = self.events.send(CoreEvent::Messages { opened: done, total });
        }
        added
    }

    /// Fetch your gift wraps (DM relays, inbox) and open the new ones.
    pub async fn sync_messages(self: &Arc<Self>) -> usize {
        let Some(me) = self.account().await else { return 0 };
        let mut relays: Vec<RelayUrl> =
            self.relay_config().await.dm.iter().filter_map(|u| RelayUrl::parse(u).ok()).collect();
        relays.extend(self.own_relays(&me).await);
        relays.extend(self.bootstrap_relays.iter().cloned());
        relays.sort();
        relays.dedup();
        for r in &relays {
            let _ = self.client.add_relay(r.clone()).capabilities(RelayCapabilities::READ).await;
            let _ = self.client.try_connect_relay(r.clone(), Duration::from_secs(3)).await;
        }
        // Wraps carry a randomized time up to two days back: look a bit further.
        let scope = format!("dm:{}", me.to_hex());
        let since = self.store.get_value(&scope, "fetched").await.ok().flatten().and_then(|s| s.parse::<u64>().ok());
        let started = Timestamp::now();
        let mut filter = Filter::new().kind(Kind::GiftWrap).pubkey(me);
        filter = match since {
            Some(s) => filter.since(Timestamp::from_secs(s.saturating_sub(3 * 24 * 3600))),
            None => filter.limit(2000),
        };
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
        let wraps: Vec<Event> = match self.client.fetch_events(target).timeout(Duration::from_secs(12)).await {
            Ok(events) => events.into_iter().collect(),
            Err(e) => {
                tracing::info!("couldn't fetch messages: {e}");
                Vec::new()
            }
        };
        // Wraps we stored before but couldn't open then (signer was away).
        let stored: Vec<Event> = self
            .store
            .query(Filter::new().kind(Kind::GiftWrap).pubkey(me).limit(2000))
            .await
            .map(|s| s.into_iter().collect())
            .unwrap_or_default();
        use nm_store::nostr_database::NostrDatabase;
        for w in &wraps {
            let _ = self.store.save_event(w).await;
        }
        let mut all = wraps;
        all.extend(stored);
        let added = self.open_wraps(all).await;
        let _ = self.store.set_value(&scope, "fetched", &started.as_secs().to_string()).await;
        // New wraps from now on, live.
        let live = Filter::new().kind(Kind::GiftWrap).pubkey(me).since(Timestamp::now());
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![live.clone()])));
        let _ = self.client.subscribe(target).await;
        added
    }

    /// You've looked at a conversation up to `at`.
    pub async fn mark_conversation_read(&self, conversation: &str, at: u64) {
        let Some(me) = self.account().await else { return };
        let scope = format!("dmread:{}", me.to_hex());
        let before = self.store.get_value(&scope, conversation).await.ok().flatten().and_then(|v| v.parse().ok());
        if before.is_none_or(|b: u64| at > b) {
            let _ = self.store.set_value(&scope, conversation, &at.to_string()).await;
            // Badges elsewhere refresh.
            let _ = self.events.send(crate::CoreEvent::Messages { opened: 0, total: 0 });
        }
    }

    /// Whether Messages was ever opened for this account (only then does
    /// Nevermore fetch and open messages by itself at startup: opening asks
    /// your signer to decrypt).
    pub async fn messages_in_use(&self) -> bool {
        let Some(me) = self.account().await else { return false };
        self.store.get_value(&format!("dm:{}", me.to_hex()), "fetched").await.ok().flatten().is_some()
    }

    /// Your conversations, most recent first.
    pub async fn conversations(self: &Arc<Self>) -> Vec<Conversation> {
        let Some(me) = self.account().await else { return Vec::new() };
        let rows = self.store.dm_conversations(me.to_bytes()).await.unwrap_or_default();
        let (graph_ready, scores) = {
            let t = self.trust.read().await;
            let scores: std::collections::HashMap<String, nm_trust::wot::Hop> = rows
                .iter()
                .flat_map(|r| conversation_people(&r.conversation))
                .map(|p| (p.to_hex(), t.graph.score(&p).hop))
                .collect();
            (t.ready, scores)
        };
        let safelist = self.trust.read().await.safelist.clone();
        let read: std::collections::HashMap<String, u64> = self
            .store
            .values(&format!("dmread:{}", me.to_hex()))
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(k, v)| v.parse().ok().map(|v| (k, v)))
            .collect();
        rows.into_iter()
            .map(|r| {
                let last = UnsignedEvent::from_json(&r.last_json).ok();
                let people: Vec<String> = conversation_people(&r.conversation).iter().map(|p| p.to_hex()).collect();
                // A request: you never wrote in it, and nobody in it is in
                // your network (or on your "not spam" list).
                let known = people.iter().any(|p| {
                    *p == me.to_hex()
                        || PublicKey::from_hex(p).is_ok_and(|k| safelist.contains(&k))
                        || matches!(
                            scores.get(p),
                            Some(
                                nm_trust::wot::Hop::Me
                                    | nm_trust::wot::Hop::Follow
                                    | nm_trust::wot::Hop::FollowOfFollow
                            )
                        )
                });
                let request = graph_ready && r.sent_by_me == 0 && !known;
                let last_mine = last.as_ref().is_some_and(|l| l.pubkey == me);
                Conversation {
                    id: r.conversation.clone(),
                    people,
                    last_text: last.as_ref().map(preview).unwrap_or_default(),
                    last_at: r.last_at,
                    last_mine,
                    count: r.count,
                    request,
                    unread: !request && !last_mine && r.last_at > read.get(&r.conversation).copied().unwrap_or(0),
                }
            })
            .collect()
    }

    /// Messages in a conversation, oldest first.
    pub async fn messages(&self, conversation: &str, limit: usize) -> Vec<Message> {
        let Some(me) = self.account().await else { return Vec::new() };
        let rows = self.store.dm_messages(me.to_bytes(), conversation, limit).await.unwrap_or_default();
        rows.iter()
            .filter_map(|j| UnsignedEvent::from_json(j).ok())
            .map(|e| {
                let tag =
                    |n: &str| e.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap_or("").to_string();
                let file = e.kind.as_u16() == 15;
                Message {
                    id: e.id.map(|i| i.to_hex()).unwrap_or_default(),
                    sender: e.pubkey.to_hex(),
                    mine: e.pubkey == me,
                    kind: e.kind.as_u16(),
                    text: if file { String::new() } else { e.content.clone() },
                    at: e.created_at.as_secs(),
                    file_url: if file { e.content.clone() } else { String::new() },
                    file_type: if file { tag("file-type") } else { String::new() },
                }
            })
            .collect()
    }

    /// Where someone wants DMs (their kind 10050), looked up if needed.
    pub async fn dm_relays_of(&self, who: &PublicKey) -> Vec<RelayUrl> {
        let filter = Filter::new().author(*who).kind(Kind::InboxRelays).limit(1);
        let mut list = self.store.query(filter.clone()).await.ok().and_then(|s| s.into_iter().next());
        if list.is_none()
            && let Ok(found) = self.client.fetch_events(filter).timeout(Duration::from_secs(6)).await
        {
            list = found.into_iter().max_by_key(|e| e.created_at);
            if let Some(l) = &list {
                use nm_store::nostr_database::NostrDatabase;
                let _ = self.store.save_event(l).await;
            }
        }
        list.map(|l| crate::relays::relay_tags(&l).iter().filter_map(|u| RelayUrl::parse(u).ok()).take(6).collect())
            .unwrap_or_default()
    }

    /// Send a message to the people in a conversation (and a copy to
    /// yourself). Fails before sending anything if someone has no DM relays.
    pub async fn send_message(self: &Arc<Self>, to: &[PublicKey], text: &str) -> Result<usize, CoreError> {
        let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
        let me = signer.account();
        let text = text.trim();
        if text.is_empty() {
            return Err(CoreError::Publish("the message is empty".into()));
        }
        let mut recipients: Vec<PublicKey> = to.iter().copied().filter(|p| *p != me).collect();
        recipients.sort();
        recipients.dedup();
        if recipients.len() > 20 {
            return Err(CoreError::Publish("too many people in one message".into()));
        }
        // Everyone's DM relays first: NIP-17 says not to send without them.
        let mut routes: Vec<(PublicKey, Vec<RelayUrl>)> = Vec::new();
        for p in recipients.iter().copied().chain([me]) {
            let relays = self.dm_relays_of(&p).await;
            if relays.is_empty() {
                let who = if p == me { "You haven't".to_string() } else { "They haven't".to_string() };
                return Err(CoreError::Publish(format!(
                    "{who} set up relays for private messages (kind 10050){}",
                    if p == me { ": add one in Settings › Relays" } else { "" }
                )));
            }
            routes.push((p, relays));
        }
        let mut rumor = EventBuilder::new(Kind::PrivateDirectMessage, text)
            .tags(recipients.iter().map(|p| Tag::public_key(*p)))
            .finalize_unsigned(me);
        rumor.ensure_id();
        let rumor_json = rumor.as_json();
        let mut delivered = 0;
        for (who, relays) in &routes {
            // Seal: the rumor encrypted to them, signed by you.
            let sealed = signer.nip44_encrypt(who, &rumor_json).await?;
            let seal = EventBuilder::new(Kind::Seal, sealed).custom_created_at(jittered_now()).finalize_unsigned(me);
            let signed = signer.sign(seal).await;
            let audit = AuditEntry {
                at: Timestamp::now().as_secs(),
                account: me.to_bytes(),
                kind: 13,
                event_id: signed.as_ref().ok().map(|e| e.id.to_bytes()),
                outcome: if signed.is_ok() { "signed".into() } else { "failed".into() },
                summary: "sealed a private message".into(),
            };
            let _ = self.store.record_signature(audit).await;
            let seal = signed?;
            // Wrap: the seal encrypted with a one-time key, so relays see
            // neither who sent it nor when.
            let once = Keys::generate();
            let content = nip44::encrypt(once.secret_key(), who, seal.as_json(), nip44::Version::V2)
                .map_err(|e| CoreError::Publish(e.to_string()))?;
            let wrap = EventBuilder::new(Kind::GiftWrap, content)
                .tag(Tag::public_key(*who))
                .custom_created_at(jittered_now())
                .finalize(&once)
                .map_err(|e| CoreError::Publish(e.to_string()))?;
            for r in relays {
                let _ = self.client.add_relay(r.clone()).capabilities(RelayCapabilities::WRITE).await;
                let _ = self.client.try_connect_relay(r.clone(), Duration::from_secs(3)).await;
            }
            match tokio::time::timeout(Duration::from_secs(15), self.client.send_event(&wrap).to(relays.clone())).await
            {
                Ok(Ok(out)) if !out.success.is_empty() => {
                    if *who != me {
                        delivered += 1;
                    }
                }
                _ => tracing::info!("a message copy wasn't accepted by {who}'s DM relays"),
            }
            // Your own copy is kept right away.
            if *who == me {
                let row = DmRow {
                    wrap_id: wrap.id.to_bytes(),
                    account: me.to_bytes(),
                    conversation: conversation_of(&rumor, &me),
                    rumor_id: rumor.id.expect("ensured").to_bytes(),
                    sender: me.to_bytes(),
                    kind: 14,
                    created_at: rumor.created_at.as_secs(),
                    json: rumor_json.clone(),
                };
                let _ = self.store.put_dm(row).await;
            }
        }
        let _ = self.events.send(CoreEvent::Messages { opened: 0, total: 0 });
        if delivered == 0 && !recipients.is_empty() {
            return Err(CoreError::Publish("none of their DM relays accepted the message".into()));
        }
        Ok(delivered)
    }
}

fn preview(e: &UnsignedEvent) -> String {
    if e.kind.as_u16() == 15 {
        return "📎 File".into();
    }
    let t: String = e.content.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s: String = t.chars().take(120).collect();
    if t.chars().count() > 120 {
        s.push('…');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversations_are_everyone_but_you() {
        let (me, a, b) = (Keys::generate().public_key(), Keys::generate().public_key(), Keys::generate().public_key());
        let from_a = EventBuilder::new(Kind::PrivateDirectMessage, "hi").tag(Tag::public_key(me)).finalize_unsigned(a);
        assert_eq!(conversation_of(&from_a, &me), a.to_hex());
        let mine = EventBuilder::new(Kind::PrivateDirectMessage, "yo").tag(Tag::public_key(a)).finalize_unsigned(me);
        assert_eq!(conversation_of(&mine, &me), a.to_hex(), "same conversation both ways");
        let group = EventBuilder::new(Kind::PrivateDirectMessage, "all")
            .tags([Tag::public_key(me), Tag::public_key(b)])
            .finalize_unsigned(a);
        let key = conversation_of(&group, &me);
        assert_eq!(conversation_people(&key).len(), 2);
        let to_self = EventBuilder::new(Kind::PrivateDirectMessage, "note").finalize_unsigned(me);
        assert_eq!(conversation_of(&to_self, &me), me.to_hex());
    }

    #[test]
    fn jitter_stays_within_two_days() {
        let now = Timestamp::now().as_secs();
        for _ in 0..20 {
            let t = jittered_now().as_secs();
            assert!(t <= now && now - t <= 2 * 24 * 3600 + 1);
        }
    }
}
