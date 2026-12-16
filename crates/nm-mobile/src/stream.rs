//! Live streams and audio rooms: their details and chat. Streams play on
//! the phone; a room's audio (Media over QUIC) isn't on the phone yet, so a
//! room shows who's hosting, its chat, and where to listen on the web.

use std::collections::HashMap;

use nm_core::nm_trust::verdict::Verdict;
use nm_core::nostr_sdk::prelude::*;
use nm_view::rows::{one_line, short_npub};

use crate::actions::{Sent, sent};
use crate::{Mobile, MobileError, failed};

#[derive(Debug, Clone, uniffi::Record)]
pub struct Stream {
    pub title: String,
    pub summary: String,
    pub image: String,
    /// live, planned or ended.
    pub status: String,
    /// What to play ("" for a room, or when the stream names nothing playable).
    pub video: String,
    pub host: String,
    pub host_pubkey: String,
    /// Who published it, when that's a stranger naming someone else as host.
    pub published_by: String,
    /// You or someone you follow hosts it: it plays without asking.
    pub trusted: bool,
    pub viewers: u32,
    pub room: bool,
    /// Where it is on the web (zap.stream, or Nests for a room).
    pub web: String,
    /// `nostr:naddr1…`, for sharing.
    pub link: String,
    /// The zap goal: what it's for ("" if none), its target and what's in.
    pub goal: String,
    pub goal_target: u64,
    pub goal_raised: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ChatLine {
    pub id: String,
    pub pubkey: String,
    pub name: String,
    pub text: String,
    /// Sats, when the line is a zap.
    pub sats: u64,
}

fn no(text: &str) -> MobileError {
    MobileError::Failed(text.into())
}

fn tag(e: &Event, n: &str) -> String {
    e.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap_or("").to_string()
}

fn place(spec: &str) -> Result<Coordinate, MobileError> {
    let spec = spec.trim().trim_start_matches("live:").trim_start_matches("nostr:");
    if let Some(at) = nm_core::live::parse_address(spec) {
        return Ok(at);
    }
    match Nip19::from_bech32(spec) {
        Ok(Nip19::Coordinate(c)) if matches!(c.coordinate.kind.as_u16(), 30311 | 30312) => Ok(c.coordinate),
        _ => Err(no("That isn't a stream or a room")),
    }
}

/// Zaps are signed by the wallet service: the zapper is the request's author.
fn chat_author(e: &Event) -> PublicKey {
    if e.kind == Kind::ZapReceipt {
        return Event::from_json(tag(e, "description")).map(|r| r.pubkey).unwrap_or(e.pubkey);
    }
    e.pubkey
}

impl Mobile {
    async fn names(&self, pks: &[PublicKey]) -> HashMap<PublicKey, String> {
        self.core.fetch_missing_profiles(pks.to_vec());
        self.core.profiles(pks).await.iter().filter_map(|p| nm_core::display_name(p).map(|n| (p.pubkey, n))).collect()
    }

    async fn chat_lines(&self, chat: &[Event]) -> Vec<ChatLine> {
        let mut authors: Vec<PublicKey> = chat.iter().map(chat_author).collect();
        authors.sort();
        authors.dedup();
        let names = self.names(&authors).await;
        let mut out = Vec::new();
        for e in chat.iter().rev().take(300).rev() {
            // Spam and mutes apply to chat too.
            if !matches!(self.core.judge(e, Default::default(), None).await, Verdict::Show) {
                continue;
            }
            let (text, sats) = match e.kind.as_u16() {
                // Genuine zaps only (signed by the recipient's wallet service).
                9735 => {
                    let Some(facts) = self.core.zap_counted(e, true).await else { continue };
                    if facts.msats < 1000 {
                        continue;
                    }
                    let comment = Event::from_json(tag(e, "description")).map(|r| r.content).unwrap_or_default();
                    (one_line(&comment, 300), facts.msats / 1000)
                }
                1312 => (format!("↗ raiding another stream {}", one_line(&e.content, 200)), 0),
                1313 => (format!("🎬 clipped {}", one_line(&tag(e, "title"), 80)), 0),
                _ => (nm_view::content::to_plain(&e.content, |k| names.get(k).cloned(), 600), 0),
            };
            let who = chat_author(e);
            out.push(ChatLine {
                id: e.id.to_hex(),
                pubkey: who.to_hex(),
                name: names.get(&who).cloned().unwrap_or_else(|| short_npub(&who)),
                text,
                sats,
            });
        }
        out
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// A stream or room: `address` is `30311:<key>:<d>` (or 30312, or a link).
    pub async fn stream(&self, address: String) -> Result<Stream, MobileError> {
        let at = place(&address)?;
        let core = &self.core;
        let e = core.live_event(&at).await.ok_or_else(|| no("Couldn't find that stream"))?;
        let host = nm_core::live::host(&e);
        let names = self.names(&[host, e.pubkey]).await;
        let name = |pk: &PublicKey| names.get(pk).cloned().unwrap_or_else(|| short_npub(pk));
        // It plays by itself only for you and people you follow, and only
        // when the host really is them (not just named by a stranger).
        let confirmed = core.host_confirmed(&e).await;
        let trusted = confirmed
            && match core.account().await {
                Some(me) if me == host => true,
                Some(me) => core.follows(&me).await.contains(&host),
                None => false,
            };
        let room = e.kind.as_u16() == 30312;
        let naddr = Coordinate::new(e.kind, e.pubkey)
            .identifier(e.tags.identifier().unwrap_or_default())
            .to_bech32()
            .unwrap_or_default();
        let goal = core.stream_goal(&e).await;
        let image = tag(&e, "image");
        Ok(Stream {
            title: tag(&e, "title"),
            summary: tag(&e, "summary"),
            image: if image.starts_with("https://") { image } else { String::new() },
            status: match tag(&e, "status").as_str() {
                "live" | "open" => "live",
                "ended" | "closed" => "ended",
                _ => "planned",
            }
            .into(),
            video: if room { String::new() } else { nm_core::live::stream_url(&e).unwrap_or_default() },
            host: name(&host),
            host_pubkey: host.to_hex(),
            published_by: if confirmed { String::new() } else { one_line(&name(&e.pubkey), 40) },
            trusted,
            viewers: tag(&e, "current_participants").parse().unwrap_or(0),
            room,
            web: if room { format!("https://nostrnests.com/{naddr}") } else { format!("https://zap.stream/{naddr}") },
            link: format!("nostr:{naddr}"),
            goal: match &goal {
                Some(g) if g.description.is_empty() => "Zap goal".into(),
                Some(g) => g.description.clone(),
                None => String::new(),
            },
            goal_target: goal.as_ref().map(|g| g.target_sats).unwrap_or(0),
            goal_raised: goal.as_ref().map(|g| g.raised_sats).unwrap_or(0),
        })
    }

    /// The chat, oldest first. `fresh` asks the stream's relays (do that
    /// once, on opening: it also keeps new chat coming); after that, read
    /// what has arrived.
    pub async fn stream_chat(&self, address: String, fresh: bool) -> Result<Vec<ChatLine>, MobileError> {
        let at = place(&address)?;
        let mut chat: Vec<Event> = if fresh {
            let e = self.core.live_event(&at).await.ok_or_else(|| no("Couldn't find that stream"))?;
            self.core.live_chat(&e).await
        } else {
            Vec::new()
        };
        let filter = Filter::new()
            .kinds([Kind::from(1311), Kind::from(1312), Kind::from(1313), Kind::ZapReceipt])
            .coordinate(&at)
            .limit(300);
        if let Ok(stored) = self.core.store().query(filter).await {
            for e in stored {
                if !chat.iter().any(|c| c.id == e.id) {
                    chat.push(e);
                }
            }
        }
        chat.sort_by_key(|e| e.created_at);
        Ok(self.chat_lines(&chat).await)
    }

    /// Say something in a stream's or room's chat.
    pub async fn send_stream_chat(&self, address: String, text: String) -> Result<Sent, MobileError> {
        let at = place(&address)?;
        let e = self.core.live_event(&at).await.ok_or_else(|| no("Couldn't find that stream"))?;
        self.core.send_live_chat(&e, text.trim()).await.map(sent).map_err(failed)
    }
}
