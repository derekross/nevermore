//! What's new for you since a time, for the phone's background check.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nm_core::nostr_sdk::prelude::*;
use nm_view::alerts;

use crate::{Mobile, MobileError, failed};

/// One alert: a reply or mention, everything done with one note, or a
/// conversation with something new in it.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Alert {
    /// The same for the same note's card or conversation: a later one
    /// takes its place.
    pub key: String,
    /// "message", "reply", "mention", "reaction", "repost" or "zap".
    pub sort: String,
    /// "Mara", or "Edgar and 3 others".
    pub who: String,
    /// "replied to you", "liked your note".
    pub did: String,
    /// What they wrote, or the note it's about.
    pub text: String,
    /// The note or conversation to open ("" when it's only known that
    /// there is a message).
    pub open: String,
    /// The note or conversation an answer goes to ("" for none).
    pub answer: String,
    pub at: u64,
}

impl From<alerts::Alert> for Alert {
    fn from(a: alerts::Alert) -> Self {
        Self {
            key: a.key,
            sort: a.sort.into(),
            who: a.who,
            did: a.did,
            text: a.text,
            open: a.open,
            answer: a.answer,
            at: a.at,
        }
    }
}

/// Which sorts alert on this phone.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct Wanted {
    pub messages: bool,
    pub replies: bool,
    pub mentions: bool,
    pub zaps: bool,
    pub reactions: bool,
    pub reposts: bool,
}

impl From<Wanted> for alerts::Wants {
    fn from(w: Wanted) -> Self {
        Self {
            messages: w.messages,
            replies: w.replies,
            mentions: w.mentions,
            zaps: w.zaps,
            reactions: w.reactions,
            reposts: w.reposts,
        }
    }
}

/// Told about alerts while listening. Called from a background thread.
#[uniffi::export(with_foreign)]
pub trait AlertListener: Send + Sync {
    /// Which sorts alert now; nothing while the app is on screen.
    fn wanted(&self) -> Option<Wanted>;
    fn alerts(&self, alerts: Vec<Alert>);
}

/// Listening for notifications and messages, until it's stopped.
#[derive(uniffi::Object)]
pub struct Listening {
    /// Ends the connections in use; they're made again unless `ended`.
    stop: Arc<tokio::sync::Notify>,
    ended: Arc<AtomicBool>,
    watching: tokio::task::AbortHandle,
}

#[uniffi::export]
impl Listening {
    /// The network changed: connect afresh.
    pub fn again(&self) {
        self.stop.notify_one();
    }

    pub fn stop(&self) {
        self.ended.store(true, Ordering::Relaxed);
        self.stop.notify_one();
        self.watching.abort();
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop();
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// The regular check: what's new for the account after `since`. Asks
    /// the relays once and is done when they've answered, or after
    /// `wait_secs` at most. What alerted before isn't said again, and what
    /// the Notifications column would hide or collapse is left out.
    /// `utc_offset`: seconds east of UTC.
    pub async fn check_alerts(
        &self,
        since: u64,
        wait_secs: u32,
        utc_offset: i64,
        wanted: Wanted,
    ) -> Result<Vec<Alert>, MobileError> {
        let core = &self.core;
        if core.account().await.is_none() {
            return Err(MobileError::Failed("Not signed in".into()));
        }
        // The app may be resting (off screen, disconnected): connect for
        // this one question. Whoever called decides whether to rest again.
        if !core.wake_for_work(Duration::from_secs(10)).await {
            return Err(MobileError::Failed("No relay answered".into()));
        }
        // The first relay is up; the others get a moment to follow.
        tokio::time::sleep(Duration::from_secs(1)).await;
        let wait = Duration::from_secs(u64::from(wait_secs.clamp(3, 60)));
        let (since, wants) = (Timestamp::from(since), wanted.into());
        let fresh = core.notifications_since(since, wait).await;
        let mut out = alerts::for_news(core, &fresh, since, utc_offset, wants).await;
        if wanted.messages {
            let found = core.check_messages(wait).await;
            out.extend(alerts::for_messages(core, since, &found.waiting, wants).await);
        }
        Ok(out.into_iter().map(Alert::from).collect())
    }

    /// Connect, and reach the signer again, before something is sent with
    /// the app off screen. False when no relay answered.
    pub async fn wake_for_work(&self) -> bool {
        self.core.wake_for_work(Duration::from_secs(10)).await
    }

    /// Hear about notifications and messages as they happen, with the app
    /// closed: a few connections of its own, to your inbox and message
    /// relays only, while everything else rests.
    pub async fn listen(&self, utc_offset: i64, listener: Arc<dyn AlertListener>) -> Arc<Listening> {
        let core = self.core.clone();
        let started = Timestamp::now();
        let tell = |to: &Arc<dyn AlertListener>, found: Vec<alerts::Alert>| {
            if !found.is_empty() {
                to.alerts(found.into_iter().map(Alert::from).collect());
            }
        };
        let (asked, told) = (listener.clone(), listener.clone());
        let watching = tokio::spawn(alerts::watch(
            core.clone(),
            utc_offset,
            move || asked.wanted().map(Into::into),
            move |found| tell(&told, found),
        ));
        let (stop, ended) = (Arc::new(tokio::sync::Notify::new()), Arc::new(AtomicBool::new(false)));
        let (stopped, over) = (stop.clone(), ended.clone());
        tokio::spawn(async move {
            while !over.load(Ordering::Relaxed) {
                let (from, to) = (core.clone(), listener.clone());
                core.listen_apart(stopped.clone(), move |waiting| {
                    let (core, listener) = (from.clone(), to.clone());
                    tokio::spawn(async move {
                        let Some(wants) = listener.wanted() else { return };
                        tell(&listener, alerts::for_messages(&core, started, &waiting, wants.into()).await);
                    });
                })
                .await;
                // (Signed out, or the network is just changing.)
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
        Arc::new(Listening { stop, ended, watching: watching.abort_handle() })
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
