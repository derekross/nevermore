//! Note drafts (NIP-37), modelled on Amethyst's.
//!
//! While you type, a draft saves to the encrypted database only (no signer
//! requests). Closing the composer with text also stores one encrypted copy
//! on your relays: a kind 31234 wrap holding the unsigned note (kind 1,
//! with its reply and quote tags), encrypted to yourself. Replies and
//! quotes keep one draft per note answered or quoted; new notes each get
//! their own. Posting or discarding a draft deletes it here and blanks the
//! relay copy.

use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::pow::MiningJob;
use crate::publish::{PowChoice, Published};
use crate::{Core, CoreError};

const DRAFT_DAYS: u64 = 90;
/// The longest draft text kept (characters).
const MAX_TEXT: usize = 64_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NoteDraft {
    /// Its address (`d`): random, so a relay can't tell what it answers.
    #[serde(default)]
    pub d: String,
    /// The text as it would post (mentions written as nostr: links, without
    /// the quoted note's link).
    #[serde(default)]
    pub text: String,
    /// The editor's text as typed ("@Name" mentions) and the mentions it
    /// picked ("@Name" → "nostr:npub…"), to reopen it as it was. Empty for
    /// drafts from relays.
    #[serde(default)]
    pub typed: String,
    #[serde(default)]
    pub picked: Option<Value>,
    /// What it answers: {id, pubkey, author, content}.
    #[serde(default)]
    pub reply_to: Option<Value>,
    /// What it quotes: {id, pubkey, author, text, link}.
    #[serde(default)]
    pub quoting: Option<Value>,
    /// A content warning's reason, when it has one ("" = no reason given).
    #[serde(default)]
    pub warning: Option<String>,
    /// Last save (seconds).
    #[serde(default)]
    pub saved_at: u64,
}

fn field<'a>(v: &'a Option<Value>, key: &str) -> &'a str {
    v.as_ref().and_then(|v| v.get(key)).and_then(Value::as_str).unwrap_or("")
}

impl NoteDraft {
    /// Nothing worth keeping.
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.quoting.is_none()
    }

    /// The note it would post, unsigned: text (with the quoted link below),
    /// reply and quote tags, a content warning.
    pub fn note(&self, me: PublicKey) -> UnsignedEvent {
        let mut content = self.text.trim_end().to_string();
        let link = field(&self.quoting, "link");
        if !link.is_empty() {
            content = if content.is_empty() { link.to_string() } else { format!("{content}\n\n{link}") };
        }
        let mut tags = Vec::new();
        if let Ok(id) = EventId::from_hex(field(&self.reply_to, "id")) {
            tags.push(Tag::parse(["e", &id.to_hex(), "", "reply"]).expect("strings"));
            if let Ok(pk) = PublicKey::from_hex(field(&self.reply_to, "pubkey")) {
                tags.push(Tag::public_key(pk));
            }
        }
        if let Some(q) = quote_target(link) {
            tags.push(Tag::parse(["q", &q]).expect("strings"));
        }
        if let Some(w) = &self.warning {
            tags.push(Tag::parse(["content-warning", w.as_str()]).expect("strings"));
        }
        EventBuilder::new(Kind::TextNote, content).tags(tags).finalize_unsigned(me)
    }

    /// A draft from a note inside a wrap (from another device or app).
    fn from_note(u: &UnsignedEvent) -> Option<Self> {
        if u.kind != Kind::TextNote {
            return None;
        }
        let mut text = u.content.clone();
        // A quote: its link is the last line.
        let mut quoting = None;
        if u.tags.iter().any(|t| t.kind() == "q") {
            if let Some((before, last)) = text.trim_end().rsplit_once('\n').or(Some(("", text.trim_end()))) {
                let last = last.trim();
                if last.starts_with("nostr:") && quote_target(last).is_some() {
                    quoting = Some(serde_json::json!({ "id": "", "pubkey": "", "author": "", "text": "", "link": last }));
                    text = before.trim_end().to_string();
                }
            }
        }
        // A reply: the e tag marked "reply", else "root", else the last one.
        let es: Vec<&[String]> = u.tags.iter().map(|t| t.as_slice()).filter(|s| s.first().is_some_and(|k| k == "e")).collect();
        let parent = es
            .iter()
            .find(|s| s.get(3).is_some_and(|m| m == "reply"))
            .or_else(|| es.iter().find(|s| s.get(3).is_some_and(|m| m == "root")))
            .or(es.last())
            .and_then(|s| s.get(1))
            .and_then(|id| EventId::from_hex(id).ok());
        let reply_to = parent.map(|id| serde_json::json!({ "id": id.to_hex(), "pubkey": "", "author": "", "content": "" }));
        let warning = u.tags.iter().find(|t| t.kind() == "content-warning").map(|t| t.content().unwrap_or("").to_string());
        Some(Self { text, reply_to, quoting, warning, saved_at: u.created_at.as_secs(), ..Default::default() })
    }
}

/// What a quote link points at, as a `q` tag value: an event id, or an
/// address.
fn quote_target(link: &str) -> Option<String> {
    let bech = link.strip_prefix("nostr:")?;
    match Nip19::from_bech32(bech).ok()? {
        Nip19::EventId(id) => Some(id.to_hex()),
        Nip19::Event(e) => Some(e.event_id.to_hex()),
        Nip19::Coordinate(c) => Some(c.coordinate.to_string()),
        _ => None,
    }
}

impl Core {
    async fn note_drafts_scope(&self) -> Result<String, CoreError> {
        Ok(format!("notedrafts:{}", self.account().await.ok_or(CoreError::SignedOut)?.to_hex()))
    }

    /// Save a draft here (the encrypted database only). Gives it an address
    /// if it has none yet.
    pub async fn save_note_draft(&self, mut draft: NoteDraft) -> Result<NoteDraft, CoreError> {
        let scope = self.note_drafts_scope().await?;
        if draft.d.trim().is_empty() {
            draft.d = Keys::generate().public_key().to_hex()[..16].to_string();
        }
        if draft.text.chars().count() > MAX_TEXT {
            return Err(CoreError::Publish("that draft is too long to keep".into()));
        }
        draft.saved_at = Timestamp::now().as_secs();
        let json = serde_json::to_string(&draft).map_err(|e| CoreError::Publish(e.to_string()))?;
        self.store.set_value(&scope, &draft.d, &json).await.map_err(|e| CoreError::Publish(e.to_string()))?;
        Ok(draft)
    }

    /// Your note drafts, most recently saved first.
    pub async fn note_drafts(&self) -> Vec<NoteDraft> {
        let Ok(scope) = self.note_drafts_scope().await else { return Vec::new() };
        let mut out: Vec<NoteDraft> = self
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

    pub async fn note_draft(&self, d: &str) -> Option<NoteDraft> {
        let scope = self.note_drafts_scope().await.ok()?;
        serde_json::from_str(&self.store.get_value(&scope, d).await.ok()??).ok()
    }

    /// Save here, and store one encrypted copy on your relays (NIP-37):
    /// two signer requests (encrypt, sign).
    pub async fn sync_note_draft(self: &Arc<Self>, draft: NoteDraft) -> Result<Published, CoreError> {
        let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
        let me = signer.account();
        let draft = self.save_note_draft(draft).await?;
        let content = signer.nip44_encrypt(&me, &draft.note(me).as_json()).await?;
        let expires = Timestamp::from_secs(Timestamp::now().as_secs() + DRAFT_DAYS * 86400);
        let wrap = EventBuilder::new(Kind::from(31234), content).tags([
            Tag::identifier(&draft.d),
            Tag::parse(["k", "1"]).expect("strings"),
            Tag::expiration(expires),
        ]);
        self.publish(wrap, PowChoice::Off, MiningJob::default()).await
    }

    /// Delete a draft here only.
    pub async fn forget_note_draft(&self, d: &str) -> Result<(), CoreError> {
        let scope = self.note_drafts_scope().await?;
        self.store.delete_value(&scope, d).await.map_err(|e| CoreError::Publish(e.to_string()))?;
        Ok(())
    }

    /// Delete a draft here, and blank its relay copy if there is one
    /// (NIP-37: empty content means deleted).
    pub async fn delete_note_draft(self: &Arc<Self>, d: &str) -> Result<(), CoreError> {
        self.forget_note_draft(d).await?;
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let remote = Filter::new().author(me).kind(Kind::from(31234)).identifier(d).limit(1);
        let on_relays = match self.client.fetch_events(remote).timeout(Duration::from_secs(5)).await {
            Ok(evs) => evs.into_iter().any(|e| !e.content.is_empty()),
            Err(_) => false,
        };
        if on_relays {
            let blank = EventBuilder::new(Kind::from(31234), "")
                .tags([Tag::identifier(d), Tag::parse(["k", "1"]).expect("strings")]);
            self.publish(blank, PowChoice::Off, MiningJob::default()).await?;
        }
        Ok(())
    }

    /// Note drafts on your relays (from other devices or apps). Only wraps
    /// newer than the copy here are opened (one signer request each); a
    /// blanked one removes the copy here. Gives how many changed.
    pub async fn fetch_relay_note_drafts(self: &Arc<Self>) -> usize {
        let Some(signer) = self.signer.read().await.clone() else { return 0 };
        let me = signer.account();
        let filter = Filter::new()
            .author(me)
            .kind(Kind::from(31234))
            .custom_tag(SingleLetterTag::from_char('k').expect("k is a valid tag"), "1");
        let Ok(found) = self.client.fetch_events(filter).timeout(Duration::from_secs(8)).await else { return 0 };
        let Ok(scope) = self.note_drafts_scope().await else { return 0 };
        let mut changed = 0;
        for wrap in found.into_iter().take(100) {
            let Some(d) = wrap.tags.identifier().map(|s| s.to_string()) else { continue };
            let local = self.note_draft(&d).await;
            if local.as_ref().is_some_and(|l| l.saved_at >= wrap.created_at.as_secs()) {
                continue;
            }
            if wrap.content.is_empty() {
                // Discarded or posted elsewhere.
                if local.is_some() {
                    let _ = self.store.delete_value(&scope, &d).await;
                    changed += 1;
                }
                continue;
            }
            let Ok(json) = signer.nip44_decrypt(&me, &wrap.content).await else { continue };
            let Some(mut draft) = UnsignedEvent::from_json(&json).ok().and_then(|u| NoteDraft::from_note(&u)) else {
                continue;
            };
            draft.d = d;
            self.fill_in(&mut draft).await;
            if draft.is_empty() || draft.text.chars().count() > MAX_TEXT {
                continue;
            }
            // Kept with the wrap's time, so the next fetch skips it.
            draft.saved_at = wrap.created_at.as_secs();
            if let Ok(json) = serde_json::to_string(&draft) {
                if self.store.set_value(&scope, &draft.d, &json).await.is_ok() {
                    changed += 1;
                }
            }
        }
        changed
    }

    /// Names and previews for what a draft from relays answers or quotes,
    /// from what's stored here.
    async fn fill_in(&self, draft: &mut NoteDraft) {
        if let Some(r) = draft.reply_to.as_mut() {
            let id = r.get("id").and_then(Value::as_str).and_then(|s| EventId::from_hex(s).ok());
            if let Some(e) = match id {
                Some(id) => self.event(&id).await,
                None => None,
            } {
                r["pubkey"] = Value::from(e.pubkey.to_hex());
                r["content"] = Value::from(e.content.chars().take(280).collect::<String>());
                r["author"] = Value::from(self.name_for(e.pubkey).await);
            }
        }
        if let Some(q) = draft.quoting.as_mut() {
            if let Some(target) = q.get("link").and_then(Value::as_str).and_then(quote_target) {
                if let Ok(id) = EventId::from_hex(&target) {
                    q["id"] = Value::from(id.to_hex());
                    if let Some(e) = self.event(&id).await {
                        q["pubkey"] = Value::from(e.pubkey.to_hex());
                        q["text"] = Value::from(e.content.chars().take(280).collect::<String>());
                        q["author"] = Value::from(self.name_for(e.pubkey).await);
                    }
                }
            }
        }
    }

    /// A person's name from their stored profile, else a short npub.
    async fn name_for(&self, pk: PublicKey) -> String {
        use nm_store::nostr_database::NostrDatabase;
        let filter = Filter::new().author(pk).kind(Kind::Metadata).limit(1);
        let meta = self.store.query(filter).await.ok().and_then(|evs| evs.into_iter().next());
        let name = meta.and_then(|e| Metadata::from_json(&e.content).ok()).and_then(|m| {
            m.display_name.filter(|n| !n.trim().is_empty()).or(m.name.filter(|n| !n.trim().is_empty()))
        });
        name.unwrap_or_else(|| {
            let npub = pk.to_bech32().unwrap_or_default();
            format!("{}…", &npub[..npub.len().min(12)])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_quote_draft_goes_round_trip() {
        let me = Keys::generate();
        let parent = EventBuilder::new(Kind::TextNote, "parent").finalize(&Keys::generate()).unwrap();
        let quoted = EventBuilder::new(Kind::TextNote, "quoted").finalize(&Keys::generate()).unwrap();
        let link = format!("nostr:{}", Nip19Event::new(quoted.id).to_bech32().unwrap());
        let draft = NoteDraft {
            d: "abc".into(),
            text: "agreed\n".into(),
            reply_to: Some(serde_json::json!({ "id": parent.id.to_hex(), "pubkey": parent.pubkey.to_hex(), "author": "P", "content": "parent" })),
            quoting: Some(serde_json::json!({ "id": quoted.id.to_hex(), "pubkey": "", "author": "", "text": "", "link": link })),
            warning: Some("spoilers".into()),
            ..Default::default()
        };
        let note = draft.note(me.public_key());
        assert_eq!(note.content, format!("agreed\n\n{link}"));
        let tags: Vec<Vec<String>> = note.tags.iter().map(|t| t.as_slice().to_vec()).collect();
        assert!(tags.contains(&vec!["e".into(), parent.id.to_hex(), "".into(), "reply".into()]), "{tags:?}");
        assert!(tags.contains(&vec!["p".into(), parent.pubkey.to_hex()]), "{tags:?}");
        assert!(tags.contains(&vec!["q".into(), quoted.id.to_hex()]), "{tags:?}");
        assert!(tags.contains(&vec!["content-warning".into(), "spoilers".into()]), "{tags:?}");

        let back = NoteDraft::from_note(&note).unwrap();
        assert_eq!(back.text, "agreed");
        assert_eq!(field(&back.reply_to, "id"), parent.id.to_hex());
        assert_eq!(field(&back.quoting, "link"), link);
        assert_eq!(back.warning.as_deref(), Some("spoilers"));
    }

    #[test]
    fn a_plain_note_draft_has_no_tags() {
        let me = Keys::generate();
        let draft = NoteDraft { text: "gm".into(), ..Default::default() };
        let note = draft.note(me.public_key());
        assert!(note.tags.is_empty());
        let back = NoteDraft::from_note(&note).unwrap();
        assert_eq!(back.text, "gm");
        assert!(back.reply_to.is_none() && back.quoting.is_none() && back.warning.is_none());
        assert!(NoteDraft::default().is_empty());
    }
}
