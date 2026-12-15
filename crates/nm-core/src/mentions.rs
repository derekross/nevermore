//! Mentions (NIP-27): tagging the people and notes a post mentions, and
//! suggesting people while you type `@name`.
//!
//! Suggestions come from profiles already in the local store first (no
//! network, nothing leaves the machine); search relays are asked only when
//! the caller allows it and nothing local matches well.

use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;

use crate::Core;

/// Kinds whose content is text a person wrote, where `nostr:` mentions get
/// tags. Never DMs, lists, profiles or anything private.
const MENTION_KINDS: [u16; 13] = [1, 20, 21, 22, 1068, 1111, 1222, 1244, 9802, 30023, 31922, 31923, 30311];

/// Add a `p` tag for each person and a `q` tag for each note the content
/// mentions with a `nostr:` URI, unless already tagged.
pub fn add_mention_tags(mut unsigned: UnsignedEvent) -> UnsignedEvent {
    if !MENTION_KINDS.contains(&unsigned.kind.as_u16()) {
        return unsigned;
    }
    let mut tags = unsigned.tags.clone().to_vec();
    let has = |tags: &[Tag], kind: &str, value: &str| {
        tags.iter().any(|t| {
            let s = t.as_slice();
            s.first().map(String::as_str) == Some(kind) && s.get(1).map(String::as_str) == Some(value)
        })
    };
    let before = tags.len();
    for (kind, value, hint, author) in mentions_in(&unsigned.content) {
        if has(&tags, kind, &value) {
            continue;
        }
        let mut t = vec![kind.to_string(), value];
        if hint.is_some() || author.is_some() {
            t.push(hint.unwrap_or_default());
        }
        if let Some(a) = author {
            t.push(a);
        }
        if let Ok(tag) = Tag::parse(t) {
            tags.push(tag);
        }
    }
    if tags.len() != before {
        unsigned.tags = Tags::from_list(tags);
        unsigned.id = None; // the id covers the tags
    }
    unsigned
}

/// `("p"|"q", hex, relay hint, quoted author)` for each `nostr:` mention in
/// the text. A quoted note's author (when its nevent names them) is also
/// mentioned, so they hear about it (NIP-18).
fn mentions_in(text: &str) -> Vec<Mention> {
    let mut out = Vec::new();
    for (i, _) in text.match_indices("nostr:") {
        let rest = &text[i + 6..];
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
        let Ok(nip21) = Nip21::parse(&format!("nostr:{}", &rest[..end])) else { continue };
        let first = |r: &[RelayUrl]| r.first().map(|u| u.to_string());
        let mut items = match nip21 {
            Nip21::Pubkey(pk) => vec![("p", pk.to_hex(), None, None)],
            Nip21::Profile(p) => vec![("p", p.public_key.to_hex(), first(&p.relays), None)],
            Nip21::EventId(id) => vec![("q", id.to_hex(), None, None)],
            Nip21::Event(e) => {
                let author = e.author.map(|a| a.to_hex());
                let mut v = vec![("q", e.event_id.to_hex(), first(&e.relays), author.clone())];
                if let Some(a) = author {
                    v.push(("p", a, None, None));
                }
                v
            }
            // A quoted stream, room or article: by its address (NIP-18).
            Nip21::Coordinate(c) => {
                let author = c.public_key.to_hex();
                vec![("q", c.coordinate.to_string(), first(&c.relays), None), ("p", author, None, None)]
            }
            _ => continue,
        };
        for item in items.drain(..) {
            if !out.iter().any(|o: &Mention| o.0 == item.0 && o.1 == item.1) {
                out.push(item);
            }
        }
    }
    out
}

type Mention = (&'static str, String, Option<String>, Option<String>);

/// Someone to mention.
#[derive(Debug, Clone)]
pub struct MentionCandidate {
    pub pubkey: PublicKey,
    pub name: String,
    pub nip05: String,
    pub picture: String,
    /// `nostr:nprofile1…` with up to two of their relays as hints.
    pub uri: String,
    pub follow: bool,
}

/// How well a profile's names match what was typed: 3 = a name starts with
/// it, 2 = a word in a name does, 1 = a name contains it, 0 = only the bio.
fn name_match(meta: &Metadata, query: &str) -> u8 {
    let q = query.to_lowercase();
    let names = [meta.display_name.as_deref(), meta.name.as_deref(), meta.nip05.as_deref()];
    let mut best = 0;
    for n in names.into_iter().flatten() {
        let n = n.to_lowercase();
        let m = if n.starts_with(&q) {
            3
        } else if n.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) {
            2
        } else if n.contains(&q) {
            1
        } else {
            0
        };
        best = best.max(m);
    }
    best
}

impl Core {
    /// People to suggest for `@query`. `remote` also asks search relays (it
    /// sends what was typed to them) when the local store has too few.
    pub async fn mention_candidates(
        self: &Arc<Self>,
        query: &str,
        limit: usize,
        remote: bool,
    ) -> Vec<MentionCandidate> {
        let query: String = query.trim().trim_start_matches('@').chars().take(40).collect();
        if query.is_empty() {
            return Vec::new();
        }
        let local = Filter::new().search(&query).kind(Kind::Metadata).limit(80);
        let mut profiles: Vec<Event> =
            self.store.query(local.clone()).await.map(|s| s.into_iter().collect()).unwrap_or_default();
        let mut ranked = self.rank_mentions(&profiles, &query).await;
        if remote && ranked.len() < limit.min(4) {
            let relays = self.search_relays().await;
            let target = ReqTarget::manual(relays.into_iter().map(|r| (r, vec![local.clone().limit(20)])));
            if let Ok(found) = self.client.fetch_events(target).timeout(Duration::from_secs(4)).await {
                profiles.extend(found.into_iter().filter(|e| e.verify().is_ok()));
                ranked = self.rank_mentions(&profiles, &query).await;
            }
        }
        ranked.truncate(limit);
        let mut out = Vec::with_capacity(ranked.len());
        for (e, meta, follow) in ranked {
            let relays = self.write_relay_hints(&e.pubkey).await;
            let uri = Nip19Profile::new(e.pubkey, relays)
                .to_bech32()
                .map(|b| format!("nostr:{b}"))
                .unwrap_or_else(|_| format!("nostr:{}", e.pubkey.to_bech32().unwrap_or_default()));
            out.push(MentionCandidate {
                pubkey: e.pubkey,
                name: crate::display_name(&e).unwrap_or_else(|| short_npub(&e.pubkey)),
                nip05: meta.nip05.clone().unwrap_or_default(),
                picture: meta.picture.clone().unwrap_or_default(),
                uri,
                follow,
            });
        }
        out
    }

    /// Newest profile per person, names matching, not muted; people you
    /// follow first, then the best name match, then trust.
    async fn rank_mentions(&self, profiles: &[Event], query: &str) -> Vec<(Event, Metadata, bool)> {
        let mutes = self.mutes().await;
        let mut newest: std::collections::HashMap<PublicKey, &Event> = Default::default();
        for e in profiles {
            if newest.get(&e.pubkey).is_none_or(|n| n.created_at < e.created_at) {
                newest.insert(e.pubkey, e);
            }
        }
        let mut scored = Vec::new();
        for e in newest.into_values() {
            if mutes.people.contains(&e.pubkey) {
                continue;
            }
            let Ok(meta) = Metadata::from_json(&e.content) else { continue };
            let m = name_match(&meta, query);
            if m == 0 {
                continue;
            }
            let score = self.score(&e.pubkey).await;
            let close = matches!(score.hop, nm_trust::wot::Hop::Me | nm_trust::wot::Hop::Follow);
            scored.push((close, m, score.rank, e.clone(), meta));
        }
        // Ties: alphabetical by name, so the list doesn't reshuffle.
        let name = |m: &Metadata| m.display_name.clone().or(m.name.clone()).unwrap_or_default().to_lowercase();
        scored.sort_by(|a, b| (b.0, b.1, b.2).cmp(&(a.0, a.1, a.2)).then_with(|| name(&a.4).cmp(&name(&b.4))));
        scored.into_iter().map(|(close, _, _, e, meta)| (e, meta, close)).collect()
    }

    /// Up to two relays someone writes to (from their stored NIP-65 list).
    pub(crate) async fn write_relay_hints(&self, pk: &PublicKey) -> Vec<RelayUrl> {
        let filter = Filter::new().author(*pk).kind(Kind::RelayList).limit(1);
        let Some(list) = self.store.query(filter).await.ok().and_then(|s| s.into_iter().next()) else {
            return Vec::new();
        };
        nip65::extract_relay_list(&list)
            .filter(|(_, m)| !matches!(m, Some(RelayMetadata::Read)))
            .map(|(u, _)| u.clone())
            .take(2)
            .collect()
    }
}

fn short_npub(pk: &PublicKey) -> String {
    let b = pk.to_bech32().unwrap_or_default();
    format!("{}…", b.chars().take(12).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unsigned(kind: u16, text: &str) -> UnsignedEvent {
        EventBuilder::new(Kind::from(kind), text).finalize_unsigned(Keys::generate().public_key())
    }

    #[test]
    fn mentions_become_tags_once() {
        let pk = Keys::generate().public_key();
        let relay = RelayUrl::parse("wss://relay.example").unwrap();
        let nprofile = Nip19Profile::new(pk, [relay.clone()]).to_bech32().unwrap();
        let note = EventId::from_byte_array([3; 32]);
        let text = format!(
            "hi nostr:{nprofile}, and again nostr:{}. See nostr:{}!",
            pk.to_bech32().unwrap(),
            note.to_bech32().unwrap()
        );
        let e = add_mention_tags(unsigned(1, &text));
        let tags: Vec<Vec<String>> = e.tags.iter().map(|t| t.as_slice().to_vec()).collect();
        assert_eq!(tags.iter().filter(|t| t[0] == "p").count(), 1, "one p per person: {tags:?}");
        assert!(tags.contains(&vec!["p".into(), pk.to_hex(), relay.to_string()]));
        assert!(tags.contains(&vec!["q".into(), note.to_hex()]));
    }

    #[test]
    fn a_quote_tags_the_note_and_its_author() {
        let author = Keys::generate().public_key();
        let id = EventId::from_byte_array([4; 32]);
        let nevent = Nip19Event::new(id).author(author).to_bech32().unwrap();
        let e = add_mention_tags(unsigned(1, &format!("Worth reading\n\nnostr:{nevent}")));
        let tags: Vec<Vec<String>> = e.tags.iter().map(|t| t.as_slice().to_vec()).collect();
        assert!(tags.contains(&vec!["q".into(), id.to_hex(), String::new(), author.to_hex()]), "{tags:?}");
        assert!(tags.contains(&vec!["p".into(), author.to_hex()]), "{tags:?}");
    }

    #[test]
    fn a_quoted_address_tags_it_and_its_author() {
        let host = Keys::generate().public_key();
        let relay = RelayUrl::parse("wss://relay.example").unwrap();
        let c = Coordinate::new(Kind::from(30311), host).identifier("stream-1");
        let naddr = Nip19Coordinate::new(c.clone(), [relay.clone()]).to_bech32().unwrap();
        let e = add_mention_tags(unsigned(1, &format!("Watch this\n\nnostr:{naddr}")));
        let tags: Vec<Vec<String>> = e.tags.iter().map(|t| t.as_slice().to_vec()).collect();
        assert!(tags.contains(&vec!["q".into(), c.to_string(), relay.to_string()]), "{tags:?}");
        assert!(tags.contains(&vec!["p".into(), host.to_hex()]), "{tags:?}");
    }

    #[test]
    fn existing_tags_and_private_kinds_are_left_alone() {
        let pk = Keys::generate().public_key();
        let text = format!("nostr:{}", pk.to_bech32().unwrap());
        let tagged = EventBuilder::new(Kind::TextNote, &text)
            .tag(Tag::public_key(pk))
            .finalize_unsigned(Keys::generate().public_key());
        assert_eq!(add_mention_tags(tagged).tags.len(), 1);
        for kind in [0u16, 3, 4, 14, 10000, 30078] {
            assert!(add_mention_tags(unsigned(kind, &text)).tags.is_empty(), "kind {kind}");
        }
        assert!(add_mention_tags(unsigned(1, "nostr:npub1garbage and plain text")).tags.is_empty());
    }

    #[test]
    fn names_match_by_prefix_first() {
        let meta = Metadata::new().name("mara").display_name("Mara Quill").about("makes relays");
        assert_eq!(name_match(&meta, "Ma"), 3);
        assert_eq!(name_match(&meta, "qui"), 2);
        assert_eq!(name_match(&meta, "uill"), 1);
        assert_eq!(name_match(&meta, "relays"), 0, "bio-only matches aren't suggested");
    }
}
