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
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Replies, mentions, likes, reposts and zaps for the account after
    /// `since`, newest first. Asks the relays and waits up to `wait_secs`
    /// for answers. Leaves out what the Notifications column would hide or
    /// collapse (muted people, spam), and your own events.
    pub async fn new_notifications(&self, since: u64, wait_secs: u32) -> Result<Vec<Notice>, MobileError> {
        let core = &self.core;
        let me = core.account().await.ok_or_else(|| MobileError::Failed("Not signed in".into()))?;
        let kind = FeedKind::Notifications;
        let feed = core.open_feed(kind.clone()).await.map_err(failed)?;
        tokio::time::sleep(Duration::from_secs(u64::from(wait_secs.min(60)))).await;
        let page = core.feed_page(&feed, None, 100).await;
        core.close_feed(&feed).await;
        let fresh: Vec<Event> = page.into_iter().filter(|e| e.created_at.as_secs() > since && e.pubkey != me).collect();
        let rows = nm_view::column::judged_rows(core, &kind, &fresh).await;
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
