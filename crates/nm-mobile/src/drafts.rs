//! Note drafts on the phone, the same ones the desktop keeps (NIP-37): saved
//! in the encrypted database while you type, and one encrypted copy on your
//! relays when you leave the composer with text in it.

use nm_core::note_drafts::NoteDraft;
use serde_json::{Value, json};

use crate::{Mobile, MobileError, failed};

/// The note a post answers or quotes.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NoteRef {
    /// Empty for a quote that came from another app as a link only.
    pub id: String,
    pub pubkey: String,
    pub author: String,
    pub text: String,
    /// A quote's `nostr:` link ("" to have it made from the id).
    pub link: String,
}

/// "@Name" as typed, and the mention it stands for.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Pick {
    pub name: String,
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Draft {
    /// Its address ("" until first saved).
    pub d: String,
    /// The text as typed ("@Name" mentions).
    pub typed: String,
    pub picked: Vec<Pick>,
    pub reply_to: Option<NoteRef>,
    pub quoting: Option<NoteRef>,
    /// A content warning's reason, when it has one.
    pub warning: Option<String>,
    pub saved_at: u64,
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

impl From<NoteDraft> for Draft {
    fn from(n: NoteDraft) -> Self {
        // A draft from another app has no "as typed" text: show what it would post.
        let typed = if n.typed.is_empty() { n.text } else { n.typed };
        let picked = match n.picked {
            Some(Value::Object(map)) => {
                map.into_iter().filter_map(|(name, uri)| Some(Pick { name, uri: uri.as_str()?.to_string() })).collect()
            }
            _ => Vec::new(),
        };
        let reply_to = n.reply_to.map(|r| NoteRef {
            id: text(&r, "id"),
            pubkey: text(&r, "pubkey"),
            author: text(&r, "author"),
            text: text(&r, "content"),
            link: String::new(),
        });
        let quoting = n.quoting.map(|q| NoteRef {
            id: text(&q, "id"),
            pubkey: text(&q, "pubkey"),
            author: text(&q, "author"),
            text: text(&q, "text"),
            link: text(&q, "link"),
        });
        Self { d: n.d, typed, picked, reply_to, quoting, warning: n.warning, saved_at: n.saved_at }
    }
}

impl From<Draft> for NoteDraft {
    fn from(d: Draft) -> Self {
        // As it would post: each "@Name" written as its mention, longest
        // names first so "@Ann" doesn't eat "@Anna".
        let mut picks = d.picked.clone();
        picks.sort_by_key(|p| std::cmp::Reverse(p.name.len()));
        let mut posted = d.typed.clone();
        for p in &picks {
            posted = posted.replace(&format!("@{}", p.name), &p.uri);
        }
        let picked: serde_json::Map<String, Value> =
            d.picked.into_iter().map(|p| (p.name, Value::String(p.uri))).collect();
        NoteDraft {
            d: d.d,
            text: posted,
            typed: d.typed,
            picked: (!picked.is_empty()).then_some(Value::Object(picked)),
            reply_to: d
                .reply_to
                .map(|r| json!({ "id": r.id, "pubkey": r.pubkey, "author": r.author, "content": r.text })),
            quoting: d
                .quoting
                .map(|q| json!({ "id": q.id, "pubkey": q.pubkey, "author": q.author, "text": q.text, "link": q.link })),
            warning: d.warning,
            saved_at: d.saved_at,
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Your note drafts, most recently saved first.
    pub async fn note_drafts(&self) -> Vec<Draft> {
        self.core.note_drafts().await.into_iter().map(Draft::from).collect()
    }

    /// Save a draft on this phone only (no signer request). Returns it with
    /// its address.
    pub async fn save_note_draft(&self, draft: Draft) -> Result<Draft, MobileError> {
        self.core.save_note_draft(draft.into()).await.map(Draft::from).map_err(failed)
    }

    /// Save it, and store one encrypted copy on your relays so your other
    /// devices have it (two signer requests).
    pub async fn keep_note_draft(&self, draft: Draft) -> Result<(), MobileError> {
        self.core.sync_note_draft(draft.into()).await.map(|_| ()).map_err(failed)
    }

    /// Delete a draft here, and blank its relay copy if there is one.
    pub async fn delete_note_draft(&self, d: String) -> Result<(), MobileError> {
        self.core.delete_note_draft(&d).await.map_err(failed)
    }

    /// Bring in drafts from your relays (other devices). How many changed.
    pub async fn fetch_relay_note_drafts(&self) -> u32 {
        self.core.fetch_relay_note_drafts().await as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_survives_the_trip_to_the_core_and_back() {
        let quoted = NoteRef {
            id: "ab".repeat(32),
            pubkey: "cd".repeat(32),
            author: "Edgar".into(),
            text: "Quoth the raven".into(),
            link: "nostr:nevent1xyz".into(),
        };
        let draft = Draft {
            d: "d1".into(),
            typed: "hello @Anna and @Ann".into(),
            picked: vec![
                Pick { name: "Ann".into(), uri: "nostr:nprofile1ann".into() },
                Pick { name: "Anna".into(), uri: "nostr:nprofile1anna".into() },
            ],
            reply_to: None,
            quoting: Some(quoted),
            warning: Some("spoilers".into()),
            saved_at: 7,
        };
        let core: NoteDraft = draft.clone().into();
        assert_eq!(core.text, "hello nostr:nprofile1anna and nostr:nprofile1ann");
        let mut back: Draft = core.into();
        back.picked.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(back, draft);
    }

    #[test]
    fn a_draft_from_another_app_shows_what_it_would_post() {
        let core = NoteDraft { d: "d2".into(), text: "from elsewhere".into(), ..Default::default() };
        let draft: Draft = core.into();
        assert_eq!(draft.typed, "from elsewhere");
        assert!(draft.picked.is_empty());
    }
}
