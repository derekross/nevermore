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

use sha2::{Digest, Sha256};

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

/// How many of `n` gift wraps that just arrived live may be opened now:
/// at most `LIVE_PER_MINUTE` a minute across the session.
pub(crate) fn live_allowance(n: usize) -> usize {
    const LIVE_PER_MINUTE: usize = 60;
    static RECENT: std::sync::Mutex<std::collections::VecDeque<std::time::Instant>> =
        std::sync::Mutex::new(std::collections::VecDeque::new());
    let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    while recent.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(60)) {
        recent.pop_front();
    }
    let allowed = n.min(LIVE_PER_MINUTE.saturating_sub(recent.len()));
    recent.extend(std::iter::repeat_n(now, allowed));
    if allowed < n {
        tracing::info!("{} messages arrived faster than they're opened; the rest wait for the next sync", n - allowed);
    }
    allowed
}

/// Wraps one `open_wraps` call is opening; released when it ends.
struct Claim<'a> {
    core: &'a Core,
    ids: Vec<EventId>,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        let mut busy = self.core.dm_opening.lock().unwrap_or_else(|e| e.into_inner());
        for id in &self.ids {
            busy.remove(id);
        }
    }
}

/// Why the signer couldn't decrypt. Only a signer saying the payload itself
/// is bad marks a message unreadable for good; a refusal, a timeout or a
/// connection problem leaves it to try again later.
fn unopened(e: nm_signer::SignerError, bad: &'static str) -> Unopened {
    use nm_signer::SignerError as E;
    match &e {
        E::Connection(text) => {
            let t = text.to_lowercase();
            let payload = ["mac", "decrypt", "padding", "base64", "invalid payload", "malformed", "version"];
            if payload.iter().any(|w| t.contains(w)) && !t.contains("relay") && !t.contains("connect") {
                tracing::info!("signer couldn't decrypt a message: {text}");
                Unopened::Bad(bad)
            } else {
                tracing::info!("signer unavailable while opening a message, will retry: {text}");
                Unopened::Later
            }
        }
        E::Tampered(_) | E::InvalidLink => Unopened::Bad(bad),
        _ => {
            tracing::info!("signer didn't open a message, will retry: {e}");
            Unopened::Later
        }
    }
}

impl Core {
    /// Open one gift wrap: wrap → seal (signed by the sender) → rumor.
    async fn open_wrap(&self, wrap: &Event) -> Result<UnsignedEvent, Unopened> {
        let signer = self.signer.read().await.clone().ok_or(Unopened::Later)?;
        if wrap.kind != Kind::GiftWrap {
            return Err(Unopened::Bad("not a gift wrap"));
        }
        let seal_json = signer
            .nip44_decrypt(&wrap.pubkey, &wrap.content)
            .await
            .map_err(|e| unopened(e, "couldn't open the wrap"))?;
        let seal = Event::from_json(&seal_json).map_err(|_| Unopened::Bad("unreadable seal"))?;
        if seal.kind != Kind::Seal {
            return Err(Unopened::Bad("not a seal"));
        }
        seal.verify().map_err(|_| Unopened::Bad("forged seal"))?;
        let rumor_json = signer
            .nip44_decrypt(&seal.pubkey, &seal.content)
            .await
            .map_err(|e| unopened(e, "couldn't open the seal"))?;
        let mut rumor = UnsignedEvent::from_json(&rumor_json).map_err(|_| Unopened::Bad("unreadable message"))?;
        // The seal's signer is the sender; a rumor claiming otherwise is forged.
        if rumor.pubkey != seal.pubkey {
            return Err(Unopened::Bad("sender doesn't match the seal"));
        }
        if !matches!(rumor.kind.as_u16(), 14 | 15) {
            return Err(Unopened::Bad("not a message"));
        }
        // The id is worked out here, never taken from the sender: messages
        // are kept by id, so a made-up one could stand in for (and keep
        // out) someone else's message.
        rumor.id = None;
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
        // Another call (a sync and the live feed see the same wraps) may be
        // opening some already: leave those to it, then count them below.
        let elsewhere: Vec<EventId> = {
            let mut busy = self.dm_opening.lock().unwrap_or_else(|e| e.into_inner());
            let (theirs, mine): (Vec<Event>, Vec<Event>) = wraps.into_iter().partition(|w| busy.contains(&w.id));
            for w in &mine {
                busy.insert(w.id);
            }
            wraps = mine;
            theirs.into_iter().map(|w| w.id).collect()
        };
        // Released even if this call is cancelled part way.
        let _claim = Claim { core: self, ids: wraps.iter().map(|w| w.id).collect() };
        let added = self.open_mine(&me, wraps).await;
        added + self.wait_for_others(&me, elsewhere).await
    }

    /// Wraps another call is opening: wait for it, then count the ones that
    /// turned into messages.
    async fn wait_for_others(&self, me: &PublicKey, ids: Vec<EventId>) -> usize {
        if ids.is_empty() {
            return 0;
        }
        for _ in 0..600 {
            let busy = self.dm_opening.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|i| ids.contains(i));
            if !busy {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let bytes: Vec<[u8; 32]> = ids.iter().map(|i| i.to_bytes()).collect();
        let still: std::collections::HashSet<[u8; 32]> =
            self.store.dm_unopened(bytes.clone()).await.unwrap_or_default().into_iter().collect();
        let opened: Vec<[u8; 32]> = bytes.into_iter().filter(|b| !still.contains(b)).collect();
        self.store.dm_opened_ok(opened, me.to_bytes()).await.unwrap_or(0)
    }

    /// Open the wraps this call claimed (see `open_wraps`).
    async fn open_mine(self: &Arc<Self>, me: &PublicKey, wraps: Vec<Event>) -> usize {
        let me = *me;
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
            {
                let mut busy = self.dm_opening.lock().unwrap_or_else(|e| e.into_inner());
                for w in chunk {
                    busy.remove(&w.id);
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
        // Your own relays, asked by name (not given your other subscriptions).
        for r in &relays {
            let _ = self.client.add_relay(r.clone()).capabilities(RelayCapabilities::GOSSIP).await;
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
        tracing::debug!("messages: {} wraps from {} relays, {} stored", wraps.len(), relays.len(), stored.len());
        let mut all = wraps;
        all.extend(stored);
        let added = self.open_wraps(all).await;
        let _ = self.store.set_value(&scope, "fetched", &started.as_secs().to_string()).await;
        // New wraps from now on, live. Their time is backdated at random (up
        // to two days), so `since` reaches back further; `limit(0)` asks for
        // nothing stored, only what arrives from now on.
        let live = Filter::new()
            .kind(Kind::GiftWrap)
            .pubkey(me)
            .since(Timestamp::from_secs(Timestamp::now().as_secs().saturating_sub(3 * 24 * 3600)))
            .limit(0);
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

    /// Mark every conversation read up to its last message. Returns how many
    /// changed.
    pub async fn mark_all_conversations_read(self: &Arc<Self>) -> usize {
        let Some(me) = self.account().await else { return 0 };
        let scope = format!("dmread:{}", me.to_hex());
        let mut changed = 0;
        for c in self.conversations().await {
            let before = self.store.get_value(&scope, &c.id).await.ok().flatten().and_then(|v| v.parse::<u64>().ok());
            if before.is_none_or(|b| c.last_at > b) {
                let _ = self.store.set_value(&scope, &c.id, &c.last_at.to_string()).await;
                changed += 1;
            }
        }
        if changed > 0 {
            let _ = self.events.send(crate::CoreEvent::Messages { opened: 0, total: 0 });
        }
        changed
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
        let text = text.trim();
        if text.is_empty() {
            return Err(CoreError::Publish("the message is empty".into()));
        }
        self.send_rumor(to, EventBuilder::new(Kind::PrivateDirectMessage, text)).await
    }

    /// Send a file (or voice message): it's encrypted here (AES-256-GCM),
    /// only the encrypted bytes go to your Blossom servers, and the key
    /// travels inside the private message (kind 15). Pictures lose their
    /// metadata (incl. location) first.
    pub async fn send_file(self: &Arc<Self>, to: &[PublicKey], bytes: Vec<u8>, name: &str) -> Result<usize, CoreError> {
        use aes_gcm::aead::{Aead, KeyInit};
        if bytes.is_empty() {
            return Err(CoreError::Publish("the file is empty".into()));
        }
        if bytes.len() > MAX_FILE {
            return Err(CoreError::Publish("files over 100 MB can't be sent".into()));
        }
        let mime = crate::blossom::mime_for(name);
        let plain = crate::blossom::strip_metadata(bytes, &mime);
        let key: [u8; 32] = rand::random();
        let nonce: [u8; 12] = rand::random();
        let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key).map_err(|e| CoreError::Publish(e.to_string()))?;
        let sealed = cipher
            .encrypt(aes_gcm::Nonce::from_slice(&nonce), plain.as_slice())
            .map_err(|_| CoreError::Publish("couldn't encrypt the file".into()))?;
        let original = hex::encode(Sha256::digest(&plain));
        let up = self.upload(sealed, "message.bin").await?;
        let tags = [
            ["file-type", mime.as_str()],
            ["encryption-algorithm", "aes-gcm"],
            ["decryption-key", &hex::encode(key)],
            ["decryption-nonce", &hex::encode(nonce)],
            ["x", &up.sha256],
            ["ox", &original],
            ["size", &plain.len().to_string()],
        ];
        let mut builder = EventBuilder::new(Kind::from(15), up.url.clone());
        for t in tags {
            builder = builder.tag(Tag::parse(t).map_err(|e| CoreError::Publish(e.to_string()))?);
        }
        for m in &up.mirrors {
            builder = builder.tag(Tag::parse(["fallback", m]).map_err(|e| CoreError::Publish(e.to_string()))?);
        }
        self.send_rumor(to, builder).await
    }

    /// Download, check and decrypt a file someone sent in a conversation.
    /// It's kept in a private folder in memory (cleared when you log out),
    /// never on disk. Returns its path.
    pub async fn open_dm_file(&self, conversation: &str, id: &str) -> Result<std::path::PathBuf, CoreError> {
        let err = |m: &str| CoreError::Publish(m.to_string());
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let rumor = self
            .store
            .dm_messages(me.to_bytes(), conversation, 5000)
            .await
            .unwrap_or_default()
            .iter()
            .filter_map(|j| UnsignedEvent::from_json(j).ok())
            .find(|e| e.kind.as_u16() == 15 && e.id.is_some_and(|i| i.to_hex() == id))
            .ok_or_else(|| err("that file message isn't here"))?;
        let tag = |n: &str| rumor.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).map(String::from);
        let file = FileInfo {
            mime: tag("file-type").unwrap_or_default(),
            algorithm: tag("encryption-algorithm").unwrap_or_default(),
            key: tag("decryption-key").unwrap_or_default(),
            nonce: tag("decryption-nonce").unwrap_or_default(),
            x: tag("x"),
            ox: tag("ox"),
        };
        let dir = private_files_dir().ok_or_else(|| err("no private folder to open files in"))?;
        let name = format!("{}.{}", &id[..16.min(id.len())], extension_for(&file.mime));
        let path = dir.join(name);
        if path.exists() {
            return Ok(path);
        }
        let mut urls = vec![rumor.content.trim().to_string()];
        urls.extend(rumor.tags.iter().filter(|t| t.kind() == "fallback").filter_map(|t| t.content()).map(String::from));
        let http = crate::network::http_abroad()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| CoreError::Publish(e.to_string()))?;
        let mut sealed = None;
        // The sender chose where the file is: only the public web is asked,
        // or a media server of your own (which may well be on your network).
        let (mine, _) = self.blossom_servers().await;
        let allowed = |u: &str| {
            crate::network::public_web(u)
                || mine.iter().any(|s| u.starts_with(&format!("{}/", s.trim_end_matches('/'))))
        };
        for u in urls.iter().filter(|u| allowed(u)) {
            if let Ok(r) = http.get(u).send().await
                && r.status().is_success()
                && r.content_length().is_none_or(|l| l as usize <= MAX_FILE)
                && let Some(b) = read_at_most(r, MAX_FILE).await
                // The encrypted file must be the one named in the message.
                && file.x.as_ref().is_none_or(|x| x.eq_ignore_ascii_case(&hex::encode(Sha256::digest(&b))))
            {
                sealed = Some(b);
                break;
            }
        }
        let sealed = sealed.ok_or_else(|| err("couldn't download the file (or it wasn't the one sent)"))?;
        if !file.algorithm.is_empty() && !file.algorithm.eq_ignore_ascii_case("aes-gcm") {
            return Err(err("this file uses an encryption Nevermore doesn't know"));
        }
        let key = hex::decode(&file.key).map_err(|_| err("the file's key is broken"))?;
        let nonce = hex::decode(&file.nonce).map_err(|_| err("the file's key is broken"))?;
        let plain = decrypt_file(&key, &nonce, &sealed).ok_or_else(|| err("couldn't decrypt the file"))?;
        if let Some(ox) = &file.ox
            && !ox.eq_ignore_ascii_case(&hex::encode(Sha256::digest(&plain)))
        {
            return Err(err("the file doesn't match what was sent"));
        }
        write_private(&path, &plain).map_err(|e| CoreError::Publish(e.to_string()))?;
        Ok(path)
    }

    async fn send_rumor(self: &Arc<Self>, to: &[PublicKey], builder: EventBuilder) -> Result<usize, CoreError> {
        let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
        let me = signer.account();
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
        let mut rumor = builder.tags(recipients.iter().map(|p| Tag::public_key(*p))).finalize_unsigned(me);
        let kind = rumor.kind.as_u16();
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
            // Their DM relays get this message, and nothing else of yours.
            let relays = self.visit_relays(relays.iter().cloned(), 6, crate::visits::Stay::Once).await;
            let sent = match relays.is_empty() {
                true => Err(()),
                false => tokio::time::timeout(Duration::from_secs(15), self.client.send_event(&wrap).to(relays))
                    .await
                    .map_err(|_| ()),
            };
            match sent {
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
                    kind,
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

/// Largest file sent or opened in messages.
const MAX_FILE: usize = 100 * 1024 * 1024;

struct FileInfo {
    mime: String,
    algorithm: String,
    key: String,
    nonce: String,
    x: Option<String>,
    ox: Option<String>,
}

/// AES-GCM with a 128- or 256-bit key and a 12- or 16-byte nonce (clients
/// differ).
fn decrypt_file(key: &[u8], nonce: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::aead::consts::{U12, U16};
    use aes_gcm::aead::generic_array::GenericArray;
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::aes::{Aes128, Aes256};
    type Gcm<A, N> = aes_gcm::AesGcm<A, N>;
    match (key.len(), nonce.len()) {
        (32, 12) => Gcm::<Aes256, U12>::new_from_slice(key).ok()?.decrypt(GenericArray::from_slice(nonce), sealed).ok(),
        (32, 16) => Gcm::<Aes256, U16>::new_from_slice(key).ok()?.decrypt(GenericArray::from_slice(nonce), sealed).ok(),
        (16, 12) => Gcm::<Aes128, U12>::new_from_slice(key).ok()?.decrypt(GenericArray::from_slice(nonce), sealed).ok(),
        (16, 16) => Gcm::<Aes128, U16>::new_from_slice(key).ok()?.decrypt(GenericArray::from_slice(nonce), sealed).ok(),
        _ => None,
    }
}

/// A folder only you can open, in memory where the system has one.
/// Where opened message files go when the app says (see `keep_opened_files_in`).
static OPENED_FILES: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Keep opened (decrypted) message files in `dir`, emptied now and at
/// sign-out. For the phone: an Android app has no runtime or temp folder
/// it can write to, so attachments couldn't be opened at all there, and
/// nothing would have cleaned them up either.
pub fn keep_opened_files_in(dir: std::path::PathBuf) {
    let _ = std::fs::remove_dir_all(&dir);
    let _ = OPENED_FILES.set(dir);
}

/// Delete the opened message files (the app's own folder only).
pub fn forget_opened_files() {
    if let Some(dir) = OPENED_FILES.get() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn private_files_dir() -> Option<std::path::PathBuf> {
    let dir = match OPENED_FILES.get() {
        Some(dir) => dir.clone(),
        None => std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("nevermore-files"),
    };
    std::fs::create_dir_all(&dir).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).ok()?;
    }
    Some(dir)
}

fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)?.write_all(bytes)
}

/// A safe file extension for a type (only known ones: the name never comes
/// from the sender).
fn extension_for(mime: &str) -> &'static str {
    match mime.split(';').next().unwrap_or("").trim() {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/ogg" | "audio/opus" => "ogg",
        "audio/mpeg" => "mp3",
        "audio/mp4" | "audio/x-m4a" | "audio/aac" => "m4a",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/webm" => "weba",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        _ => "bin",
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

/// A response body, stopping (and giving up) past `max` bytes: a server
/// that doesn't say how big the file is can't make us hold an endless one.
pub(crate) async fn read_at_most(mut r: reqwest::Response, max: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(chunk) = r.chunk().await.ok()? {
        out.extend_from_slice(&chunk);
        if out.len() > max {
            return None;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn files_decrypt_with_either_nonce_size() {
        use aes_gcm::aead::{Aead, KeyInit};
        let key = [7u8; 32];
        let n12 = [1u8; 12];
        let sealed = aes_gcm::Aes256Gcm::new_from_slice(&key)
            .unwrap()
            .encrypt(aes_gcm::Nonce::from_slice(&n12), b"hello".as_ref())
            .unwrap();
        assert_eq!(super::decrypt_file(&key, &n12, &sealed).as_deref(), Some(b"hello".as_ref()));
        assert!(super::decrypt_file(&[8u8; 32], &n12, &sealed).is_none(), "wrong key");
        assert!(super::decrypt_file(&key, &[1u8; 5], &sealed).is_none(), "odd nonce");
        type G16 = aes_gcm::AesGcm<aes_gcm::aes::Aes256, aes_gcm::aead::consts::U16>;
        let n16 = [2u8; 16];
        let sealed = G16::new_from_slice(&key).unwrap().encrypt((&n16).into(), b"hi".as_ref()).unwrap();
        assert_eq!(super::decrypt_file(&key, &n16, &sealed).as_deref(), Some(b"hi".as_ref()));
        assert_eq!(super::extension_for("image/jpeg"), "jpg");
        assert_eq!(super::extension_for("text/html"), "bin", "never a type that runs or renders");
    }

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
