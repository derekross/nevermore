//! What's new for you since a time, for the phone's background check.

use std::time::Duration;

use nm_core::FeedKind;
use nm_core::nostr_sdk::prelude::*;

use crate::{Mobile, MobileError, failed};

/// One thing that happened: "Edgar liked", "Edgar: replying to you".
#[derive(Debug, Clone, uniffi::Record)]
pub struct Notice {
    pub id: String,
    pub who: String,
    /// What they did ("liked", "reposted", "zapped"), or empty for a reply
    /// or mention, whose words are in `text`.
    pub action: String,
    pub text: String,
    pub at: u64,
    /// Which sort it is, for the phone's own switches: "reply", "mention",
    /// "reaction", "repost" or "zap".
    pub sort: String,
    /// The note to open for it: the reply or mention itself, or the note
    /// that was liked, reposted or zapped.
    pub open: String,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Replies, mentions, likes, reposts and zaps for the account after
    /// `since`, newest first. Asks the relays once for what's new and is
    /// done when they've answered, or after `wait_secs` at most. Leaves
    /// out what the Notifications column would hide or collapse (muted
    /// people, spam), and your own events.
    pub async fn new_notifications(&self, since: u64, wait_secs: u32) -> Result<Vec<Notice>, MobileError> {
        let core = &self.core;
        if core.account().await.is_none() {
            return Err(MobileError::Failed("Not signed in".into()));
        }
        let kind = FeedKind::Notifications;
        // The app may be resting (off screen, disconnected): connect for
        // this one question. Whoever called decides whether to rest again.
        // (`nudge` wakes a resting core, and otherwise only brings back
        // relays that are out: good connections are left alone.)
        core.nudge().await;
        if !core.connected_within(Duration::from_secs(10)).await {
            return Err(MobileError::Failed("No relay answered".into()));
        }
        // The first relay is up; the others get a moment to follow.
        tokio::time::sleep(Duration::from_secs(1)).await;
        let wait = Duration::from_secs(u64::from(wait_secs.clamp(3, 60)));
        let fresh: Vec<Event> = core.notifications_since(Timestamp::from(since), wait).await;
        let rows = nm_view::column::judged_rows(core, &kind, None, &fresh).await;
        let authors: Vec<PublicKey> = rows.iter().map(|r| r.author).collect();
        let profiles = core.ensure_profiles(&authors).await;
        let name = |pk: &PublicKey| {
            profiles
                .iter()
                .find(|p| &p.pubkey == pk)
                .and_then(nm_core::display_name)
                .unwrap_or_else(|| nm_view::rows::short_npub(pk))
        };
        Ok(rows
            .iter()
            .filter(|r| r.hidden.is_none())
            .map(|r| Notice {
                sort: match fresh.iter().find(|e| e.id == r.id).map(|e| e.kind) {
                    Some(Kind::Reaction) => "reaction",
                    Some(Kind::Repost | Kind::GenericRepost) => "repost",
                    Some(Kind::ZapReceipt) => "zap",
                    _ if r.reply_to.is_some() => "reply",
                    _ => "mention",
                }
                .into(),
                // What it was about when that's another note, else itself.
                open: r
                    .subject
                    .or(r.context.as_ref().filter(|_| !r.action.is_empty()).map(|c| c.id))
                    .unwrap_or(r.id)
                    .to_hex(),
                id: r.id.to_hex(),
                who: name(&r.author),
                action: r.action.clone(),
                text: nm_view::content::to_plain(&r.text, |_| None, 200),
                at: r.created_at.as_secs(),
            })
            .collect())
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// A dashboard column's data as JSON (`widget:<kind>` columns: people,
    /// live, stats, trending, readlater, searches). `utc_offset`: seconds
    /// east of UTC, so "your week" is counted in your days.
    pub async fn widget(&self, kind: String, utc_offset: i64) -> Result<String, MobileError> {
        nm_view::widgets::compute(&self.core, &kind, utc_offset)
            .await
            .map(|v| v.to_string())
            .map_err(MobileError::Failed)
    }

    /// People to follow: never suggest this person again.
    pub async fn hide_suggestion(&self, pubkey: String) -> Result<(), MobileError> {
        let pk = PublicKey::from_hex(&pubkey).map_err(|_| MobileError::Failed("That isn't a public key".into()))?;
        self.core.hide_suggestion(pk).await.map_err(failed)
    }
}

/// What a web link points at, for a card under the note.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Preview {
    pub url: String,
    pub site: String,
    pub title: String,
    pub description: String,
    /// "" for none.
    pub image: String,
    /// A song or episode (Wavlake, Fountain, OnlyBoosts) that can play here: its audio. "" for none.
    pub audio: String,
    /// An album's tracks, in order. Empty for anything else.
    pub tracks: Vec<Track>,
}

/// One track of an album.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Track {
    pub title: String,
    pub audio: String,
}

/// A Lightning invoice found in a note.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Bill {
    pub invoice: String,
    /// None: the payer picks the amount.
    pub sats: Option<u64>,
    pub description: String,
    pub expired: bool,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Fetch a page's title, description and picture. This contacts the
    /// site: only ask for links posted by people the reader follows.
    pub async fn link_preview(&self, url: String) -> Option<Preview> {
        let core = self.core.clone();
        crate::away(async move { Ok(core.link_preview(&url).await) }).await.ok().flatten().map(|p| Preview {
            url: p.url,
            site: p.site,
            title: p.title,
            description: p.description,
            image: p.image,
            audio: p.audio,
            tracks: p.tracks.into_iter().map(|t| Track { title: t.title, audio: t.audio }).collect(),
        })
    }

    /// Read a Lightning invoice (nothing is paid).
    pub fn read_invoice(&self, invoice: String) -> Option<Bill> {
        let inv = nm_core::invoice::decode(&invoice)?;
        let now = Timestamp::now().as_secs();
        Some(Bill {
            expired: inv.expired(now),
            sats: inv.msats.map(|m| m / 1000),
            description: inv.description,
            invoice: inv.invoice,
        })
    }
}
