//! Writing articles (NIP-23 kind 30023) with drafts (NIP-37).
//!
//! Drafts save to the encrypted database as you type (no signer requests).
//! "Save to relays" publishes a kind 31234 draft wrap: the unsigned article
//! encrypted to yourself, expiring in 90 days. Publishing keeps an edited
//! article's `d` and first `published_at`, and blanks the relay draft.

use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::pow::MiningJob;
use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

const DRAFT_DAYS: u64 = 90;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ArticleDraft {
    /// The article's address (`d`); stays the same across edits.
    pub d: String,
    pub title: String,
    pub summary: String,
    pub image: String,
    pub hashtags: Vec<String>,
    pub body: String,
    /// When it was first published (editing keeps it).
    #[serde(default)]
    pub published_at: Option<u64>,
    /// Last local save.
    #[serde(default)]
    pub saved_at: u64,
}

/// A readable, URL-safe address from the title ("Your key got owned!" →
/// "your-key-got-owned"), with a short random suffix so two articles with
/// the same title don't replace each other.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    let suffix: String = Keys::generate().public_key().to_hex()[..6].to_string();
    if out.is_empty() { suffix } else { format!("{out}-{suffix}") }
}

fn clean_tag(t: &str) -> Option<String> {
    let t: String =
        t.trim().trim_start_matches('#').to_lowercase().chars().filter(|c| !c.is_whitespace()).take(48).collect();
    (!t.is_empty()).then_some(t)
}

impl ArticleDraft {
    /// The article event this draft would publish.
    pub fn builder(&self) -> EventBuilder {
        let mut tags = vec![Tag::identifier(&self.d), Tag::parse(["title", self.title.trim()]).expect("strings")];
        if !self.summary.trim().is_empty() {
            tags.push(Tag::parse(["summary", self.summary.trim()]).expect("strings"));
        }
        let image = self.image.trim();
        if image.starts_with("https://") || image.starts_with("http://") {
            tags.push(Tag::parse(["image", image]).expect("strings"));
        }
        let published = self.published_at.unwrap_or_else(|| Timestamp::now().as_secs());
        tags.push(Tag::parse(["published_at", &published.to_string()]).expect("strings"));
        let mut seen = Vec::new();
        for h in self.hashtags.iter().filter_map(|h| clean_tag(h)) {
            if !seen.contains(&h) && seen.len() < 12 {
                tags.push(Tag::hashtag(&h));
                seen.push(h);
            }
        }
        tags.push(Tag::parse(["alt", &format!("Article: {}", self.title.trim())]).expect("strings"));
        EventBuilder::new(Kind::LongFormTextNote, self.body.clone()).tags(tags)
    }

    /// A draft from a published article (for editing).
    pub fn from_event(e: &Event) -> Self {
        let tag = |n: &str| e.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap_or("").to_string();
        Self {
            d: tag("d"),
            title: tag("title"),
            summary: tag("summary"),
            image: tag("image"),
            hashtags: e.tags.hashtags().map(String::from).collect(),
            body: e.content.clone(),
            published_at: tag("published_at").parse().ok().or(Some(e.created_at.as_secs())),
            saved_at: Timestamp::now().as_secs(),
        }
    }

    /// A draft from an unsigned article inside a draft wrap.
    fn from_unsigned(u: &UnsignedEvent) -> Option<Self> {
        if u.kind != Kind::LongFormTextNote {
            return None;
        }
        let tag = |n: &str| u.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap_or("").to_string();
        Some(Self {
            d: tag("d"),
            title: tag("title"),
            summary: tag("summary"),
            image: tag("image"),
            hashtags: u.tags.hashtags().map(String::from).collect(),
            body: u.content.clone(),
            published_at: tag("published_at").parse().ok(),
            saved_at: u.created_at.as_secs(),
        })
    }
}

impl Core {
    async fn drafts_scope(&self) -> Result<String, CoreError> {
        Ok(format!("drafts:{}", self.account().await.ok_or(CoreError::SignedOut)?.to_hex()))
    }

    /// Save a draft locally (encrypted database only). Gives it an address
    /// if it has none yet.
    pub async fn save_draft(&self, mut draft: ArticleDraft) -> Result<ArticleDraft, CoreError> {
        if draft.d.trim().is_empty() {
            draft.d = slug(&draft.title);
        }
        draft.saved_at = Timestamp::now().as_secs();
        self.keep_draft(&draft).await?;
        Ok(draft)
    }

    /// Store a draft as it is, with the time it already has.
    async fn keep_draft(&self, draft: &ArticleDraft) -> Result<(), CoreError> {
        let scope = self.drafts_scope().await?;
        let json = serde_json::to_string(draft).map_err(|e| CoreError::Publish(e.to_string()))?;
        self.store.set_value(&scope, &draft.d, &json).await.map_err(|e| CoreError::Publish(e.to_string()))
    }

    /// Your local drafts, most recently saved first.
    pub async fn drafts(&self) -> Vec<ArticleDraft> {
        let Ok(scope) = self.drafts_scope().await else { return Vec::new() };
        let mut out: Vec<ArticleDraft> = self
            .store
            .values(&scope)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(_, v)| serde_json::from_str(&v).ok())
            .collect();
        out.sort_by_key(|d| std::cmp::Reverse(d.saved_at));
        out
    }

    pub async fn draft(&self, d: &str) -> Option<ArticleDraft> {
        let scope = self.drafts_scope().await.ok()?;
        serde_json::from_str(&self.store.get_value(&scope, d).await.ok()??).ok()
    }

    /// Store an encrypted copy on your relays (NIP-37), to pick up elsewhere.
    pub async fn sync_draft(self: &Arc<Self>, draft: &ArticleDraft) -> Result<Published, CoreError> {
        let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
        let me = signer.account();
        let draft = self.save_draft(draft.clone()).await?;
        let unsigned = draft.builder().finalize_unsigned(me);
        let content = signer.nip44_encrypt(&me, &unsigned.as_json()).await?;
        let expires = Timestamp::from_secs(Timestamp::now().as_secs() + DRAFT_DAYS * 86400);
        let wrap = EventBuilder::new(Kind::from(31234), content).tags([
            Tag::identifier(&draft.d),
            Tag::parse(["k", "30023"]).expect("strings"),
            Tag::expiration(expires),
        ]);
        self.publish(wrap, PowChoice::Off, MiningJob::default()).await
    }

    /// Drafts saved on your relays (from other devices): opened through
    /// your signer and kept locally when newer than the local copy. The
    /// signer isn't asked about ones already here.
    pub async fn fetch_relay_drafts(self: &Arc<Self>) -> usize {
        let Some(signer) = self.signer.read().await.clone() else { return 0 };
        let me = signer.account();
        let filter = Filter::new()
            .author(me)
            .kind(Kind::from(31234))
            .custom_tag(SingleLetterTag::from_char('k').expect("k is a valid tag"), "30023");
        let Ok(found) = self.ask(filter, Duration::from_secs(8)).await else { return 0 };
        let mut added = 0;
        for wrap in found.into_iter().filter(|w| !w.content.is_empty()).take(50) {
            let Some(at) = wrap.tags.identifier().map(|s| s.to_string()) else { continue };
            let saved_at = wrap.created_at.as_secs();
            if self.draft(&at).await.is_some_and(|local| local.saved_at >= saved_at) {
                continue;
            }
            let Ok(json) = signer.nip44_decrypt(&me, &wrap.content).await else { continue };
            let Some(mut d) = UnsignedEvent::from_json(&json).ok().and_then(|u| ArticleDraft::from_unsigned(&u)) else {
                continue;
            };
            if d.d != at || d.title.len() > 1000 {
                continue;
            }
            // Kept with the wrap's time: the next fetch skips it, and a
            // newer copy from another device still replaces it.
            d.saved_at = saved_at;
            if self.keep_draft(&d).await.is_ok() {
                added += 1;
            }
        }
        added
    }

    /// Delete a draft here, and blank its relay copy if there is one.
    pub async fn delete_draft(self: &Arc<Self>, d: &str) -> Result<(), CoreError> {
        let scope = self.drafts_scope().await?;
        let _ = self.store.delete_value(&scope, d).await;
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let remote = Filter::new().author(me).kind(Kind::from(31234)).identifier(d).limit(1);
        let on_relays = match self.ask(remote, Duration::from_secs(5)).await {
            Ok(evs) => evs.into_iter().any(|e| !e.content.is_empty()),
            Err(_) => false,
        };
        if on_relays {
            // NIP-37: a blank content means the draft was deleted.
            let blank = EventBuilder::new(Kind::from(31234), "")
                .tags([Tag::identifier(d), Tag::parse(["k", "30023"]).expect("strings")]);
            self.publish(blank, PowChoice::Off, MiningJob::default()).await?;
        }
        Ok(())
    }

    /// Publish (or update) the article, then remove its draft.
    pub async fn publish_article(self: &Arc<Self>, draft: &ArticleDraft) -> Result<Published, CoreError> {
        if draft.title.trim().is_empty() {
            return Err(CoreError::Publish("give the article a title".into()));
        }
        if draft.body.trim().is_empty() {
            return Err(CoreError::Publish("the article is empty".into()));
        }
        let mut draft = draft.clone();
        if draft.d.trim().is_empty() {
            draft.d = slug(&draft.title);
        }
        let published = self.publish(draft.builder(), PowChoice::Default, MiningJob::default()).await?;
        let _ = self.delete_draft(&draft.d).await;
        Ok(published)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_readable_and_unique() {
        let a = slug("Your key got owned. Now what?");
        assert!(a.starts_with("your-key-got-owned-now-what-"), "{a}");
        assert_ne!(a, slug("Your key got owned. Now what?"));
        assert_eq!(slug("!!!").len(), 6);
    }

    #[test]
    fn articles_keep_their_address_and_first_date() {
        let keys = Keys::generate();
        let draft = ArticleDraft {
            d: "relay-for-one".into(),
            title: "A relay for one".into(),
            summary: "Small".into(),
            image: "javascript:alert(1)".into(),
            hashtags: vec!["#Nostr".into(), "nostr".into(), " relays ".into()],
            body: "# Hi".into(),
            published_at: Some(1_700_000_000),
            saved_at: 0,
        };
        let e = draft.builder().finalize(&keys).unwrap();
        assert_eq!(e.kind, Kind::LongFormTextNote);
        assert_eq!(e.tags.identifier().as_deref(), Some("relay-for-one"));
        assert!(e.tags.iter().all(|t| t.kind() != "image"), "only web images");
        assert_eq!(e.tags.hashtags().collect::<Vec<_>>(), vec!["nostr", "relays"]);
        let back = ArticleDraft::from_event(&e);
        assert_eq!(back.published_at, Some(1_700_000_000));
        assert_eq!(back.d, "relay-for-one");
        assert_eq!(back.body, "# Hi");
    }
}
