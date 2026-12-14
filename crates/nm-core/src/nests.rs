//! Nests audio rooms (NIP-53 kind 30312, as Nests publishes them): what a
//! room says about itself, who's on stage, presence (kind 10312), and
//! making, ending and managing your own rooms. The audio itself is in the
//! nm-nests crate; this is the Nostr side.

use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::pow::MiningJob;
use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

pub const KIND_ROOM: u16 = 30312;
pub const KIND_PRESENCE: u16 = 10312;
/// Nests' own servers, for rooms that don't say (and for new rooms).
pub const DEFAULT_SERVER: &str = "https://moq.nostrnests.com:4443";
pub const DEFAULT_AUTH: &str = "https://moq-auth.nostrnests.com";
/// Your audio servers (NIP-51 style list): `["server", <moq url>, <auth url>]`.
pub const KIND_SERVER_LIST: u16 = 10112;

/// Same site (last two host labels), so a token from `auth` only goes to
/// `server`'s operator.
fn same_site(a: &str, b: &str) -> bool {
    fn site(u: &str) -> Option<String> {
        let host = Url::parse(u).ok()?.host_str()?.to_lowercase();
        let labels: Vec<&str> = host.split('.').collect();
        Some(labels[labels.len().saturating_sub(2)..].join("."))
    }
    site(a).is_some() && site(a) == site(b)
}

/// The auth service for a MoQ server when the list doesn't say (Nests'
/// convention: `moq.` → `moq-auth.`, no port).
pub fn derive_auth(server: &str) -> Option<String> {
    let url = Url::parse(server).ok()?;
    let host = url.host_str()?;
    let auth = match host.strip_prefix("moq.") {
        Some(rest) => format!("moq-auth.{rest}"),
        None => format!("moq-auth.{host}"),
    };
    Some(format!("{}://{auth}", url.scheme()))
}

/// Audio servers in a kind 10112 list, in order: (server, auth). Only https,
/// and only pairs whose auth is on the server's own site.
pub fn server_list(list: &Event) -> Vec<(String, String)> {
    list.tags
        .iter()
        .filter(|t| matches!(t.kind(), "server" | "relay"))
        .filter_map(|t| {
            let s = t.as_slice();
            let server = s.get(1)?.trim().to_string();
            if !server.starts_with("https://") {
                return None;
            }
            let auth =
                s.get(2).map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).or_else(|| derive_auth(&server))?;
            (auth.starts_with("https://") && same_site(&auth, &server)).then_some((server, auth))
        })
        .collect()
}
/// Presence older than this doesn't count as "in the room".
pub const PRESENCE_WINDOW: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Participant {
    pub pubkey: String,
    /// "host", "admin" or "speaker".
    pub role: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Room {
    pub address: String,
    pub host: String,
    pub d: String,
    pub title: String,
    pub summary: String,
    pub image: String,
    /// "live", "planned", "ended" (or "open"/"closed").
    pub status: String,
    pub server: String,
    pub auth: String,
    pub relays: Vec<String>,
    pub participants: Vec<Participant>,
    pub starts: u64,
}

fn tag<'a>(e: &'a Event, name: &str) -> Option<&'a str> {
    e.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content())
}

/// An http(s) URL, else nothing (a room can't point us anywhere else).
fn https(u: &str) -> Option<String> {
    let u = u.trim();
    (u.starts_with("https://")).then(|| u.to_string())
}

impl Room {
    pub fn parse(e: &Event) -> Option<Self> {
        if e.kind.as_u16() != KIND_ROOM {
            return None;
        }
        let d = e.tags.identifier()?.to_string();
        let mut participants: Vec<Participant> = e
            .tags
            .iter()
            .filter(|t| t.kind() == "p")
            .filter_map(|t| {
                let s = t.as_slice();
                let pk = PublicKey::from_hex(s.get(1)?).ok()?;
                let role = s.get(3).map(|r| r.to_lowercase()).unwrap_or_else(|| "speaker".into());
                matches!(role.as_str(), "host" | "admin" | "speaker" | "moderator").then(|| Participant {
                    pubkey: pk.to_hex(),
                    role: if role == "moderator" { "admin".into() } else { role },
                })
            })
            .collect();
        if !participants.iter().any(|p| p.pubkey == e.pubkey.to_hex()) {
            participants.insert(0, Participant { pubkey: e.pubkey.to_hex(), role: "host".into() });
        }
        Some(Room {
            address: format!("{KIND_ROOM}:{}:{d}", e.pubkey.to_hex()),
            host: e.pubkey.to_hex(),
            d,
            title: tag(e, "title").or_else(|| tag(e, "room")).unwrap_or("Untitled room").chars().take(140).collect(),
            summary: tag(e, "summary").unwrap_or("").chars().take(500).collect(),
            image: tag(e, "image").and_then(https).unwrap_or_default(),
            status: tag(e, "status").unwrap_or("live").to_lowercase(),
            server: tag(e, "streaming").and_then(https).unwrap_or_else(|| DEFAULT_SERVER.into()),
            auth: tag(e, "auth").and_then(https).unwrap_or_else(|| DEFAULT_AUTH.into()),
            relays: e
                .tags
                .iter()
                .find(|t| t.kind() == "relays")
                .map(|t| t.as_slice().iter().skip(1).filter(|r| RelayUrl::parse(r).is_ok()).take(8).cloned().collect())
                .unwrap_or_default(),
            participants,
            starts: tag(e, "starts").and_then(|s| s.parse().ok()).unwrap_or(e.created_at.as_secs()),
        })
    }

    /// May we sign in to this room's auth server as you? Only when it's on
    /// the same site as the audio server it hands the token to: otherwise a
    /// room could point "auth" at another service's login and have the
    /// token (your session there) sent to a server it controls.
    pub fn auth_matches_server(&self) -> bool {
        same_site(&self.auth, &self.server)
    }

    /// The MoQ namespace for the room.
    pub fn namespace(&self) -> String {
        format!("nests/{}", self.address)
    }

    pub fn role_of(&self, who: &PublicKey) -> Option<&str> {
        let hex = who.to_hex();
        self.participants.iter().find(|p| p.pubkey == hex).map(|p| p.role.as_str())
    }

    /// May this person speak (host, admin or speaker)?
    pub fn on_stage(&self, who: &PublicKey) -> bool {
        self.role_of(who).is_some()
    }

    pub fn is_live(&self) -> bool {
        matches!(self.status.as_str(), "live" | "open")
    }
}

/// What a new room has besides its name and line.
#[derive(Debug, Clone, Default)]
pub struct RoomOptions {
    /// Cover image (https).
    pub image: String,
    /// Hashtags, as typed ("#nostr, music" or "nostr music").
    pub hashtags: String,
    /// When it starts (unix seconds); None or now = live now.
    pub starts: Option<u64>,
}

/// Hashtags as typed: split on commas and spaces, `#` dropped, lowercase,
/// no repeats, at most 10.
pub fn room_hashtags(typed: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in typed.split(|c: char| c == ',' || c.is_whitespace()) {
        let t = t.trim().trim_start_matches('#').to_lowercase();
        if !t.is_empty() && t.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') && !out.contains(&t) {
            out.push(t);
        }
    }
    out.truncate(10);
    out
}

/// Someone's presence in a room (kind 10312).
#[derive(Debug, Clone, Default, Serialize)]
pub struct Presence {
    pub pubkey: String,
    pub hand: bool,
    pub publishing: bool,
    pub muted: bool,
    pub onstage: bool,
    pub at: u64,
}

pub fn parse_presence(e: &Event, room: &str) -> Option<Presence> {
    if e.kind.as_u16() != KIND_PRESENCE || !e.tags.iter().any(|t| t.kind() == "a" && t.content() == Some(room)) {
        return None;
    }
    let flag = |n: &str| tag(e, n) == Some("1");
    Some(Presence {
        pubkey: e.pubkey.to_hex(),
        hand: flag("hand"),
        publishing: flag("publishing"),
        muted: flag("muted"),
        onstage: flag("onstage"),
        at: e.created_at.as_secs(),
    })
}

/// The NIP-98 event moq-auth wants (unsigned): `u` = its /auth, POST.
pub fn auth_event(auth: &str, signer: PublicKey) -> UnsignedEvent {
    let url = format!("{}/auth", auth.trim_end_matches('/'));
    EventBuilder::new(Kind::HttpAuth, "")
        .tags([Tag::parse(["u", url.as_str()]).expect("u tag"), Tag::parse(["method", "POST"]).expect("method tag")])
        .finalize_unsigned(signer)
}

impl Core {
    /// A room's newest event, from the store and the room's own relays.
    pub async fn room(self: &Arc<Self>, address: &str) -> Option<(Room, Event)> {
        let at = crate::live::parse_address(address)?;
        if at.kind.as_u16() != KIND_ROOM {
            return None;
        }
        let e = self.live_event(&at).await?;
        Some((Room::parse(&e)?, e))
    }

    /// Who's in the room now (presence from the last few minutes).
    pub async fn room_presence(self: &Arc<Self>, room: &Room) -> Vec<Presence> {
        let since = Timestamp::now() - PRESENCE_WINDOW;
        let filter = Filter::new()
            .kind(Kind::from(KIND_PRESENCE))
            .custom_tag(SingleLetterTag::from_char('a').expect("a"), room.address.clone())
            .since(since);
        let mut relays: Vec<RelayUrl> = room.relays.iter().filter_map(|r| RelayUrl::parse(r).ok()).collect();
        relays.extend(self.bootstrap_relays.iter().cloned());
        relays.sort();
        relays.dedup();
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
        let mut events: Vec<Event> = self
            .client
            .fetch_events(target)
            .timeout(Duration::from_secs(5))
            .await
            .map(|e| e.into_iter().collect())
            .unwrap_or_default();
        if let Ok(stored) = self.store.query(filter).await {
            events.extend(stored);
        }
        events.sort_by_key(|e| std::cmp::Reverse(e.created_at));
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for e in &events {
            if seen.insert(e.pubkey)
                && let Some(p) = parse_presence(e, &room.address)
            {
                out.push(p);
            }
        }
        out
    }

    /// Say you're in the room (and whether your hand is up, you're on
    /// stage, publishing, muted). Sent to your relays and the room's.
    pub async fn announce_presence(
        self: &Arc<Self>,
        room: &Room,
        hand: bool,
        onstage: bool,
        publishing: bool,
        muted: bool,
    ) -> Result<Published, CoreError> {
        let b = |v: bool| if v { "1" } else { "0" };
        let tags = [
            Tag::parse(["a", &room.address, room.relays.first().map(String::as_str).unwrap_or(""), "root"])
                .map_err(|e| CoreError::Publish(e.to_string()))?,
            Tag::parse(["hand", b(hand)]).expect("tag"),
            Tag::parse(["publishing", b(publishing)]).expect("tag"),
            Tag::parse(["muted", b(muted)]).expect("tag"),
            Tag::parse(["onstage", b(onstage)]).expect("tag"),
        ];
        let builder = EventBuilder::new(Kind::from(KIND_PRESENCE), "").tags(tags);
        let published = self.publish(builder, PowChoice::Off, MiningJob::new()).await?;
        let relays: Vec<RelayUrl> = room.relays.iter().filter_map(|r| RelayUrl::parse(r).ok()).collect();
        if !relays.is_empty() {
            let _ = self.client.send_event(&published.event).to(relays).await;
        }
        Ok(published)
    }

    /// The signed NIP-98 event to get a speaking token (your own key).
    pub async fn room_auth_event(self: &Arc<Self>, room: &Room) -> Result<Event, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        if !room.auth_matches_server() {
            return Err(CoreError::Publish(
                "this room's sign-in server isn't on the same site as its audio server, so speaking is off".into(),
            ));
        }
        let host = Url::parse(&room.auth).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
        self.sign_only(auth_event(&room.auth, me), &format!("Speak in an audio room (sign in to {host})")).await
    }

    /// The audio server to host rooms on: the first in your kind 10112
    /// list, else Nests' own.
    pub async fn my_audio_server(&self, me: &PublicKey) -> (String, String) {
        use nm_store::nostr_database::NostrDatabase;
        let f = Filter::new().author(*me).kind(Kind::from(KIND_SERVER_LIST)).limit(1);
        let mut list = self.store.query(f.clone()).await.ok().and_then(|e| e.into_iter().next());
        if list.is_none()
            && let Ok(found) = self.client.fetch_events(f).timeout(Duration::from_secs(4)).await
        {
            list = found.into_iter().max_by_key(|e| e.created_at);
            if let Some(l) = &list {
                let _ = self.store.save_event(l).await;
            }
        }
        list.as_ref()
            .and_then(|l| server_list(l).into_iter().next())
            .unwrap_or_else(|| (DEFAULT_SERVER.into(), DEFAULT_AUTH.into()))
    }

    /// Start a room you host, on your audio server (10112) or Nests': live
    /// now, or planned for `options.starts` when that's later.
    pub async fn create_room(
        self: &Arc<Self>,
        title: &str,
        summary: &str,
        options: &RoomOptions,
    ) -> Result<(Room, Published), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(CoreError::Publish("give the room a name".into()));
        }
        let d: String = {
            use rand::Rng;
            let mut r = rand::rng();
            (0..12).map(|_| char::from(b"abcdefghijklmnopqrstuvwxyz0123456789"[r.random_range(0..36)])).collect()
        };
        let (server, auth) = self.my_audio_server(&me).await;
        let mut relays: Vec<String> = self.own_relays(&me).await.into_iter().map(|r| r.to_string()).collect();
        relays.extend(self.bootstrap_relays.iter().map(|r| r.to_string()));
        relays.sort();
        relays.dedup();
        relays.truncate(6);
        let now = Timestamp::now().as_secs();
        // A minute's grace: "now" typed in a time field isn't a plan.
        let planned = options.starts.filter(|s| *s > now + 60);
        if options.starts.is_some_and(|s| s + 300 < now) {
            return Err(CoreError::Publish("that start time has passed".into()));
        }
        let mut tags = vec![
            Tag::identifier(d),
            Tag::parse(["title", title]).expect("tag"),
            Tag::parse(["status", if planned.is_some() { "planned" } else { "live" }]).expect("tag"),
            Tag::parse(["starts", &planned.unwrap_or(now).to_string()]).expect("tag"),
            Tag::parse(["streaming", &server]).expect("tag"),
            Tag::parse(["auth", &auth]).expect("tag"),
            Tag::parse(["p", &me.to_hex(), "", "host"]).expect("tag"),
            Tag::parse(["alt", "Audio room"]).expect("tag"),
        ];
        if !summary.trim().is_empty() {
            tags.push(Tag::parse(["summary", summary.trim()]).expect("tag"));
        }
        if let Some(image) = https(&options.image) {
            tags.push(Tag::parse(["image", &image]).expect("tag"));
        }
        for t in room_hashtags(&options.hashtags) {
            tags.push(Tag::hashtag(t));
        }
        let mut r = vec!["relays".to_string()];
        r.extend(relays);
        tags.push(Tag::parse(r).expect("tag"));
        let published = self
            .publish(EventBuilder::new(Kind::from(KIND_ROOM), "").tags(tags), PowChoice::Off, MiningJob::new())
            .await?;
        let room = Room::parse(&published.event).ok_or(CoreError::NotFound)?;
        Ok((room, published))
    }

    /// Change your room: its status ("ended" to close it) or someone's
    /// role ("speaker", "admin", or "" to take them off stage). Everything
    /// else in the room event stays as it is.
    pub async fn edit_room(
        self: &Arc<Self>,
        address: &str,
        status: Option<&str>,
        role: Option<(&PublicKey, &str)>,
    ) -> Result<Published, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let (room, current) = self.room(address).await.ok_or(CoreError::NotFound)?;
        let my_role = room.role_of(&me);
        let allowed = current.pubkey == me || (my_role == Some("admin") && status.is_none());
        if !allowed {
            return Err(CoreError::Publish("only the room's host can change that".into()));
        }
        if current.pubkey != me {
            // Admins can't republish someone else's event: Nests uses kind 4312 for that.
            return Err(CoreError::Publish("only the host can change who's on stage here".into()));
        }
        let mut tags: Vec<Tag> = current.tags.iter().cloned().collect();
        if let Some(s) = status {
            tags.retain(|t| t.kind() != "status");
            tags.push(Tag::parse(["status", s]).map_err(|e| CoreError::Publish(e.to_string()))?);
            // Going live from planned: it starts now.
            if s == "live" && !room.is_live() {
                tags.retain(|t| t.kind() != "starts");
                tags.push(Tag::parse(["starts", &Timestamp::now().as_secs().to_string()]).expect("tag"));
            }
            if s == "ended" {
                tags.retain(|t| t.kind() != "ends");
                tags.push(Tag::parse(["ends", &Timestamp::now().as_secs().to_string()]).expect("tag"));
            }
        }
        if let Some((who, r)) = role {
            if *who == me {
                return Err(CoreError::Publish("you're the host".into()));
            }
            let hex = who.to_hex();
            tags.retain(|t| !(t.kind() == "p" && t.content() == Some(hex.as_str())));
            if !r.is_empty() {
                tags.push(Tag::parse(["p", &hex, "", r]).map_err(|e| CoreError::Publish(e.to_string()))?);
            }
        }
        let builder = EventBuilder::new(Kind::from(KIND_ROOM), current.content.clone()).tags(tags);
        let published = self.publish(builder, PowChoice::Off, MiningJob::new()).await?;
        let relays: Vec<RelayUrl> = room.relays.iter().filter_map(|r| RelayUrl::parse(r).ok()).collect();
        if !relays.is_empty() {
            let _ = self.client.send_event(&published.event).to(relays).await;
        }
        Ok(published)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashtags_as_typed() {
        assert_eq!(room_hashtags("#Nostr, music  #nostr bad!tag, live_audio"), ["nostr", "music", "live_audio"]);
        assert!(room_hashtags("  ,  ").is_empty());
    }

    #[test]
    fn rooms_and_presence_parse() {
        let (host, sp) = (Keys::generate(), Keys::generate());
        let e = EventBuilder::new(Kind::from(KIND_ROOM), "")
            .tags([
                Tag::identifier("abc"),
                Tag::parse(["title", "Friday nests"]).unwrap(),
                Tag::parse(["status", "live"]).unwrap(),
                Tag::parse(["streaming", "javascript:alert(1)"]).unwrap(),
                Tag::parse(["p", &sp.public_key().to_hex(), "", "Speaker"]).unwrap(),
                Tag::parse(["relays", "wss://r.example", "not a relay"]).unwrap(),
            ])
            .finalize(&host)
            .unwrap();
        let r = Room::parse(&e).unwrap();
        assert_eq!(r.title, "Friday nests");
        assert_eq!(r.server, DEFAULT_SERVER, "only https servers");
        assert_eq!(r.relays, vec!["wss://r.example"]);
        assert!(r.on_stage(&host.public_key()) && r.on_stage(&sp.public_key()));
        assert!(!r.on_stage(&Keys::generate().public_key()));
        assert_eq!(r.namespace(), format!("nests/30312:{}:abc", host.public_key().to_hex()));

        let p = EventBuilder::new(Kind::from(KIND_PRESENCE), "")
            .tags([Tag::parse(["a", &r.address]).unwrap(), Tag::parse(["hand", "1"]).unwrap()])
            .finalize(&sp)
            .unwrap();
        let pr = parse_presence(&p, &r.address).unwrap();
        assert!(pr.hand && !pr.onstage);
        assert!(parse_presence(&p, "30312:x:y").is_none(), "another room");
        assert!(r.auth_matches_server(), "defaults: nostrnests.com for both");
        let mut evil = r.clone();
        evil.auth = "https://login.example-bank.com".into();
        assert!(!evil.auth_matches_server());
        let a = auth_event("https://auth.example/", host.public_key());
        assert!(a.tags.iter().any(|t| t.content() == Some("https://auth.example/auth")));
    }

    #[test]
    fn audio_server_lists_keep_safe_pairs_in_order() {
        let k = Keys::generate();
        let list = EventBuilder::new(Kind::from(KIND_SERVER_LIST), "")
            .tags([
                Tag::parse(["server", "https://moq.example.org:4443"]).unwrap(),
                Tag::parse(["server", "https://moq.other.net", "https://login.bank.com"]).unwrap(),
                Tag::parse(["relay", "http://moq.plain.net"]).unwrap(),
                Tag::parse(["server", "https://audio.mine.io", "https://auth.mine.io"]).unwrap(),
            ])
            .finalize(&k)
            .unwrap();
        assert_eq!(
            server_list(&list),
            vec![
                ("https://moq.example.org:4443".to_string(), "https://moq-auth.example.org".to_string()),
                ("https://audio.mine.io".to_string(), "https://auth.mine.io".to_string()),
            ]
        );
        assert_eq!(derive_auth("https://moq.nostrnests.com:4443").as_deref(), Some(DEFAULT_AUTH));
    }
}
