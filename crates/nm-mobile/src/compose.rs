//! Writing from the Android app: notes and replies with photos, videos, a
//! content warning and mentions; polls; calendar events. The same core
//! calls as the desktop composer.

use std::sync::Arc;

use nm_core::nostr_sdk::prelude::*;
use nm_core::pow::MiningJob;
use nm_core::{PostExtras, PowChoice, Uploaded};

use crate::actions::{Sent, event_id, sent};
use crate::{Mobile, MobileError, away, failed};

/// A photo or video uploaded to your media servers, to attach to a post.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Attachment {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub mime: String,
    pub mirrors: Vec<String>,
}

impl From<Uploaded> for Attachment {
    fn from(u: Uploaded) -> Self {
        Self { url: u.url, sha256: u.sha256, size: u.size, mime: u.mime, mirrors: u.mirrors }
    }
}

impl From<Attachment> for Uploaded {
    fn from(a: Attachment) -> Self {
        Self { url: a.url, sha256: a.sha256, size: a.size, mime: a.mime, mirrors: a.mirrors }
    }
}

/// Someone to suggest after typing `@`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Mention {
    pub pubkey: String,
    pub name: String,
    pub nip05: String,
    /// Load it only for people you follow.
    pub picture: String,
    /// What goes in the post in place of "@Name" (`nostr:nprofile1…`).
    pub uri: String,
    pub follow: bool,
}

/// One of your custom emoji (NIP-30): typed as `:code:`, shown as its image.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Emoji {
    pub code: String,
    pub url: String,
    /// The set it's from.
    pub set: String,
}

/// A GIF from the picker.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Gif {
    pub url: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
}

/// What a post carries besides its text.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Extras {
    /// Readers see this reason and tap to reveal ("" = no reason given).
    pub warning: Option<String>,
    /// Custom emoji picked into the text.
    pub emoji: Vec<Emoji>,
    /// Proof of work: below zero = your usual setting, 0 = none, else bits.
    pub pow: i32,
}

fn extras(e: &Extras) -> PostExtras {
    PostExtras {
        content_warning: e.warning.clone(),
        emoji: e.emoji.iter().map(|e| (e.code.clone(), e.url.clone())).collect(),
    }
}

fn pow(bits: i32) -> PowChoice {
    match bits {
        b if b < 0 => PowChoice::Default,
        0 => PowChoice::Off,
        b => PowChoice::Bits(b.min(32) as u8),
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Upload a photo or video to your media servers. Photos lose their
    /// metadata (location included) first. `name` only needs the right
    /// extension ("photo.jpg").
    pub async fn upload(&self, bytes: Vec<u8>, name: String) -> Result<Attachment, MobileError> {
        let core = self.core.clone();
        away(async move { core.upload(bytes, &name).await.map(Attachment::from).map_err(failed) }).await
    }

    /// A new note.
    pub async fn post(&self, text: String, media: Vec<Attachment>, extra: Extras) -> Result<Sent, MobileError> {
        let core: &Arc<nm_core::Core> = &self.core;
        let media: Vec<Uploaded> = media.into_iter().map(Uploaded::from).collect();
        core.post(&text, &media, &extras(&extra), pow(extra.pow), MiningJob::new()).await.map(sent).map_err(failed)
    }

    /// Reply to a note.
    pub async fn reply(
        &self,
        parent: String,
        text: String,
        media: Vec<Attachment>,
        extra: Extras,
    ) -> Result<Sent, MobileError> {
        let parent = event_id(&parent)?;
        let media: Vec<Uploaded> = media.into_iter().map(Uploaded::from).collect();
        self.core
            .reply_with(&parent, &text, &media, &extras(&extra), pow(extra.pow), MiningJob::new())
            .await
            .map(sent)
            .map_err(failed)
    }

    /// The link that quotes a note: it goes at the end of your post.
    pub fn quote_link(&self, id: String, author: String) -> Result<String, MobileError> {
        let mut ev = Nip19Event::new(event_id(&id)?);
        if let Ok(pk) = PublicKey::from_hex(&author) {
            ev = ev.author(pk);
        }
        ev.to_bech32().map(|b| format!("nostr:{b}")).map_err(failed)
    }

    /// People to suggest for `@query`: people you follow first.
    pub async fn mention_candidates(&self, query: String) -> Vec<Mention> {
        self.core
            .mention_candidates(&query, 6, true)
            .await
            .into_iter()
            .map(|m| Mention {
                pubkey: m.pubkey.to_hex(),
                name: m.name,
                nip05: m.nip05,
                picture: m.picture,
                uri: m.uri,
                follow: m.follow,
            })
            .collect()
    }

    /// Your custom emoji (your emoji list and the sets it points to).
    pub async fn custom_emoji(&self) -> Vec<Emoji> {
        self.core.my_custom_emoji().await.into_iter().map(|(code, url, set)| Emoji { code, url, set }).collect()
    }

    /// The proof of work your posts usually carry, in bits (0 = none).
    pub async fn usual_pow(&self) -> u8 {
        self.core.prefs().await.pow_bits
    }

    /// GIFs: what's trending (empty query) or search results. The query
    /// goes to the GIF service.
    pub async fn gifs(&self, query: String) -> Result<Vec<Gif>, MobileError> {
        let found = away(async move { nm_core::gifs::search(&query).await.map_err(failed) }).await?;
        Ok(found.into_iter().map(|g| Gif { url: g.url, title: g.title, width: g.width, height: g.height }).collect())
    }

    /// A picked GIF as an attachment (linked, not uploaded).
    pub fn gif_attachment(&self, url: String) -> Option<Attachment> {
        nm_core::gifs::attachment(&url).map(Attachment::from)
    }

    /// A voice note (or a voice reply to `parent`), from an m4a recording.
    /// Its waveform and real length are read from the recording.
    pub async fn post_voice(
        &self,
        bytes: Vec<u8>,
        duration_ms: u64,
        parent: Option<String>,
    ) -> Result<Sent, MobileError> {
        let parent = match parent {
            Some(p) => Some(event_id(&p)?),
            None => None,
        };
        let copy = bytes.clone();
        let shape = tokio::task::spawn_blocking(move || nm_core::waveform::waveform(copy, "m4a")).await.ok().flatten();
        let (bars, secs) = match shape {
            Some((bars, s)) => (bars, (s.ceil() as u64).max(1)),
            None => (Vec::new(), duration_ms.div_ceil(1000)),
        };
        let core = self.core.clone();
        away(async move {
            core.post_voice(bytes, "voice.m4a", secs, &bars, parent.as_ref()).await.map(sent).map_err(failed)
        })
        .await
    }

    /// A poll. `hours`: until voting closes (none = open-ended).
    pub async fn post_poll(
        &self,
        question: String,
        options: Vec<String>,
        multiple: bool,
        hours: Option<u64>,
    ) -> Result<Sent, MobileError> {
        let draft = nm_core::PollDraft { question, options, multiple, hours, extras: PostExtras::default() };
        self.core.create_poll(&draft).await.map(sent).map_err(failed)
    }

    /// A calendar event. All-day: `start`/`end` are dates (YYYY-MM-DD);
    /// otherwise unix seconds. `end` may be empty. `tz`: the IANA time zone
    /// the times were entered in.
    #[allow(clippy::too_many_arguments)]
    pub async fn post_calendar_event(
        &self,
        title: String,
        description: String,
        all_day: bool,
        start: String,
        end: String,
        tz: String,
        location: String,
    ) -> Result<Sent, MobileError> {
        let draft = nm_core::EventDraft { title, description, all_day, start, end, tz, location, ..Default::default() };
        self.core.create_calendar_event(&draft).await.map(sent).map_err(failed)
    }
}
