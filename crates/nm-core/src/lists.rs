//! Mutes (NIP-51 kind 10000) and reports (NIP-56 kind 1984).
//!
//! A mute list is replaced wholesale on every change, and its private items
//! are NIP-44 encrypted to yourself in `.content`. Publishing one built from
//! an incomplete copy erases mutes, so edits here:
//! - only happen after the account's lists were fetched from relays;
//! - refuse if the private part exists but can't be decrypted;
//! - change exactly one entry, in the public or private part;
//! - leave the private ciphertext byte-for-byte unchanged when only public
//!   entries change.

use std::collections::HashSet;
use std::sync::Arc;

use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;

use crate::pow::MiningJob;
use crate::{Core, CoreError, CoreEvent, PowChoice, Published};

/// Something you can mute.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MuteItem {
    Person(PublicKey),
    /// A thread, by its root (or any) event id.
    Thread(EventId),
    Word(String),
    Hashtag(String),
}

impl MuteItem {
    fn tag(&self) -> Tag {
        match self {
            MuteItem::Person(pk) => Tag::public_key(*pk),
            MuteItem::Thread(id) => Tag::event(*id),
            MuteItem::Word(w) => Tag::parse(["word", &w.to_lowercase()]).expect("valid word tag"),
            MuteItem::Hashtag(h) => Tag::hashtag(h.to_lowercase()),
        }
    }

    fn matches(&self, tag: &Tag) -> bool {
        let s = tag.as_slice();
        let (k, v) = (s.first().map(String::as_str), s.get(1).map(String::as_str));
        match self {
            MuteItem::Person(pk) => k == Some("p") && v == Some(pk.to_hex().as_str()),
            MuteItem::Thread(id) => k == Some("e") && v == Some(id.to_hex().as_str()),
            MuteItem::Word(w) => k == Some("word") && v.map(str::to_lowercase) == Some(w.to_lowercase()),
            MuteItem::Hashtag(h) => k == Some("t") && v.map(str::to_lowercase) == Some(h.to_lowercase()),
        }
    }

    fn from_tag(tag: &Tag) -> Option<Self> {
        let s = tag.as_slice();
        let v = s.get(1)?;
        match s.first()?.as_str() {
            "p" => PublicKey::from_hex(v).ok().map(MuteItem::Person),
            "e" => EventId::from_hex(v).ok().map(MuteItem::Thread),
            "word" => Some(MuteItem::Word(v.to_lowercase())),
            "t" => Some(MuteItem::Hashtag(v.to_lowercase())),
            _ => None,
        }
    }
}

/// Everything muted, public and private, for filtering.
#[derive(Debug, Clone, Default)]
pub struct Mutes {
    pub people: HashSet<PublicKey>,
    pub threads: HashSet<EventId>,
    pub words: Vec<String>,
    pub hashtags: HashSet<String>,
    /// Items that are private (encrypted), for the settings screen.
    pub private: HashSet<MuteItem>,
}

impl Mutes {
    fn add(&mut self, item: MuteItem, private: bool) {
        match &item {
            MuteItem::Person(pk) => {
                self.people.insert(*pk);
            }
            MuteItem::Thread(id) => {
                self.threads.insert(*id);
            }
            MuteItem::Word(w) => self.words.push(w.clone()),
            MuteItem::Hashtag(h) => {
                self.hashtags.insert(h.clone());
            }
        }
        if private {
            self.private.insert(item);
        }
    }

    /// Is this event muted (author, thread, word or hashtag)?
    pub fn hides(&self, e: &Event) -> bool {
        if self.people.contains(&e.pubkey) || self.threads.contains(&e.id) {
            return true;
        }
        if crate::reply_parents(e).iter().any(|p| self.threads.contains(p)) {
            return true;
        }
        if e.tags
            .iter()
            .any(|t| t.kind() == "t" && t.content().is_some_and(|v| self.hashtags.contains(&v.to_lowercase())))
        {
            return true;
        }
        // A zap is its sender's doing, not the wallet service's.
        if let Some(request) = crate::notices::zap_request(e)
            && self.hides(&request)
        {
            return true;
        }
        if !self.words.is_empty() {
            let text = e.content.to_lowercase();
            if self.words.iter().any(|w| !w.is_empty() && text.contains(w.as_str())) {
                return true;
            }
        }
        false
    }

    pub fn all(&self) -> Vec<(MuteItem, bool)> {
        let mut out: Vec<(MuteItem, bool)> = Vec::new();
        let mut push = |i: MuteItem| {
            let p = self.private.contains(&i);
            out.push((i, p));
        };
        self.people.iter().for_each(|p| push(MuteItem::Person(*p)));
        self.threads.iter().for_each(|t| push(MuteItem::Thread(*t)));
        self.words.iter().for_each(|w| push(MuteItem::Word(w.clone())));
        self.hashtags.iter().for_each(|h| push(MuteItem::Hashtag(h.clone())));
        out
    }
}

/// NIP-56 report types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    Spam,
    Impersonation,
    Illegal,
    Nudity,
    Malware,
    Profanity,
    Other,
}

impl ReportKind {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "spam" => Self::Spam,
            "impersonation" => Self::Impersonation,
            "illegal" => Self::Illegal,
            "nudity" => Self::Nudity,
            "malware" => Self::Malware,
            "profanity" => Self::Profanity,
            "other" => Self::Other,
            _ => return None,
        })
    }
    fn word(self) -> &'static str {
        match self {
            Self::Spam => "spam",
            Self::Impersonation => "impersonation",
            Self::Illegal => "illegal",
            Self::Nudity => "nudity",
            Self::Malware => "malware",
            Self::Profanity => "profanity",
            Self::Other => "other",
        }
    }
}

/// The private part of a list, decrypted: tags as JSON arrays.
fn parse_private(json: &str) -> Option<Vec<Tag>> {
    let raw: Vec<Vec<String>> = serde_json::from_str(json).ok()?;
    raw.into_iter().map(|t| Tag::parse(t).ok()).collect()
}

/// Edit one entry of a list event's public tags. Returns the new tag list.
pub(crate) fn edit_tags(tags: &[Tag], item: &MuteItem, add: bool) -> Vec<Tag> {
    let mut out: Vec<Tag> = tags.iter().filter(|t| !item.matches(t)).cloned().collect();
    if add {
        out.push(item.tag());
    }
    out
}

impl Core {
    /// The newest mute list in the store, with its private part decrypted.
    /// `Err` if the private part exists but can't be read (then it must not
    /// be edited).
    async fn read_mute_list(&self) -> Result<(Option<Event>, Option<Vec<Tag>>), CoreError> {
        self.read_private_list(Kind::MuteList, "mute list").await
    }

    /// Your newest list of `kind` (NIP-51), with its private part decrypted.
    /// `Err` if a private part exists but can't be read.
    pub(crate) async fn read_private_list(
        &self,
        kind: Kind,
        what: &str,
    ) -> Result<(Option<Event>, Option<Vec<Tag>>), CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let list = self
            .store
            .query(Filter::new().author(me).kind(kind).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next());
        let Some(list) = list else { return Ok((None, None)) };
        if list.content.trim().is_empty() {
            return Ok((Some(list), Some(Vec::new())));
        }
        let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
        let plain = if list.content.contains("?iv=") {
            signer.nip04_decrypt(&me, &list.content).await
        } else {
            signer.nip44_decrypt(&me, &list.content).await
        };
        match plain.ok().and_then(|p| parse_private(&p)) {
            Some(tags) => Ok((Some(list), Some(tags))),
            None => Err(CoreError::Publish(format!(
                "your {what} has a private part Nevermore couldn't decrypt, so it won't change it (that could erase private entries). Check that your signer allows decryption."
            ))),
        }
    }

    /// Publish a new version of a NIP-51 list: public tags plus private tags
    /// encrypted to yourself. `keep_content` reuses the old ciphertext when
    /// the private part didn't change.
    pub(crate) async fn publish_private_list(
        self: &Arc<Self>,
        kind: Kind,
        public: Vec<Tag>,
        private: &[Tag],
        keep_content: Option<String>,
    ) -> Result<Published, CoreError> {
        let content = match keep_content {
            Some(c) => c,
            None if private.is_empty() => String::new(),
            None => {
                let me = self.account().await.ok_or(CoreError::SignedOut)?;
                let json: Vec<Vec<String>> = private.iter().map(|t| t.as_slice().to_vec()).collect();
                let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
                signer.nip44_encrypt(&me, &serde_json::to_string(&json).expect("tags serialize")).await?
            }
        };
        self.publish(EventBuilder::new(kind, content).tags(public), PowChoice::Off, MiningJob::new()).await
    }

    /// Load mutes into the trust state (called after the account's lists load).
    pub async fn load_mutes(&self) {
        let (list, private) = match self.read_mute_list().await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("{e}");
                // Still apply the public part.
                let list = match self.account().await {
                    Some(me) => self
                        .store
                        .query(Filter::new().author(me).kind(Kind::MuteList).limit(1))
                        .await
                        .ok()
                        .and_then(|s| s.into_iter().next()),
                    None => None,
                };
                (list, None)
            }
        };
        let mut mutes = Mutes::default();
        if let Some(list) = &list {
            for t in list.tags.iter() {
                if let Some(i) = MuteItem::from_tag(t) {
                    mutes.add(i, false);
                }
            }
        }
        for t in private.iter().flatten() {
            if let Some(i) = MuteItem::from_tag(t) {
                mutes.add(i, true);
            }
        }
        self.trust.write().await.mutes = mutes;
        let _ = self.events.send(CoreEvent::TrustUpdated);
    }

    pub async fn mutes(&self) -> Mutes {
        self.trust.read().await.mutes.clone()
    }

    /// Mute or unmute one item. `private` keeps it in the encrypted part, so
    /// nobody else can see you muted it.
    pub async fn set_muted(
        self: &Arc<Self>,
        item: MuteItem,
        mute: bool,
        private: bool,
    ) -> Result<Published, CoreError> {
        if !self.lists_ready().await {
            return Err(CoreError::Publish(
                "your lists haven't loaded from your relays yet, so changing mutes now could erase them. Try again in a moment.".into(),
            ));
        }
        let (list, private_tags) = self.read_mute_list().await?;
        let public_tags: Vec<Tag> = list.as_ref().map(|l| l.tags.iter().cloned().collect()).unwrap_or_default();
        let private_tags = private_tags.unwrap_or_default();

        // Remove from both parts on unmute; add to the chosen part on mute.
        let in_private = private_tags.iter().any(|t| item.matches(t));
        let new_public = edit_tags(&public_tags, &item, mute && !private);
        let new_private_tags = edit_tags(&private_tags, &item, mute && private);
        let private_changed = (mute && private) || in_private;
        let keep = (!private_changed).then(|| list.as_ref().map(|l| l.content.clone()).unwrap_or_default());
        let published = self.publish_private_list(Kind::MuteList, new_public, &new_private_tags, keep).await?;
        self.load_mutes().await;
        Ok(published)
    }

    /// Report a person (and optionally one of their notes) per NIP-56.
    pub async fn report(
        self: &Arc<Self>,
        who: &PublicKey,
        event: Option<EventId>,
        kind: ReportKind,
        reason: &str,
    ) -> Result<Published, CoreError> {
        let mut tags = vec![Tag::parse(["p", &who.to_hex(), kind.word()]).expect("valid p tag")];
        if let Some(id) = event {
            tags.push(Tag::parse(["e", &id.to_hex(), kind.word()]).expect("valid e tag"));
        }
        let builder = EventBuilder::new(Kind::Reporting, reason).tags(tags);
        self.publish(builder, PowChoice::Off, MiningJob::new()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_mutes_keeps_other_entries() {
        let (a, b) = (Keys::generate().public_key(), Keys::generate().public_key());
        let tags = vec![Tag::public_key(a), Tag::parse(["word", "crypto scam"]).unwrap(), Tag::hashtag("nsfw")];
        let added = edit_tags(&tags, &MuteItem::Person(b), true);
        assert_eq!(added.len(), 4);
        let removed = edit_tags(&tags, &MuteItem::Person(a), false);
        assert_eq!(removed.len(), 2);
        assert!(removed.iter().any(|t| t.kind() == "word"));
        // Muting twice doesn't duplicate.
        assert_eq!(edit_tags(&tags, &MuteItem::Person(a), true).iter().filter(|t| t.kind() == "p").count(), 1);
        // Words match case-insensitively.
        assert_eq!(edit_tags(&tags, &MuteItem::Word("Crypto Scam".into()), false).len(), 2);
    }

    #[test]
    fn mutes_hide_people_threads_words_and_hashtags() {
        let k = Keys::generate();
        let root = EventBuilder::new(Kind::TextNote, "root").finalize(&k).unwrap();
        let reply = TextNoteReplyBuilder::new("re", &root).into_event_builder().finalize(&Keys::generate()).unwrap();
        let mut m = Mutes::default();
        m.add(MuteItem::Thread(root.id), false);
        assert!(m.hides(&root) && m.hides(&reply), "muting a thread hides its replies");
        let mut m = Mutes::default();
        m.add(MuteItem::Word("airdrop".into()), true);
        let spam = EventBuilder::new(Kind::TextNote, "Free AIRDROP now").finalize(&k).unwrap();
        assert!(m.hides(&spam));
        assert!(m.private.contains(&MuteItem::Word("airdrop".into())));
        let mut m = Mutes::default();
        m.add(MuteItem::Hashtag("nsfw".into()), false);
        let tagged = EventBuilder::new(Kind::TextNote, "x").tag(Tag::hashtag("NSFW")).finalize(&k).unwrap();
        assert!(m.hides(&tagged));
    }

    #[test]
    fn private_part_parses() {
        let tags = parse_private(
            r#"[["p","79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798"],["word","spoiler"]]"#,
        )
        .unwrap();
        assert_eq!(tags.len(), 2);
        assert!(parse_private("not json").is_none());
    }
}
