//! Turning events into what a column row shows. Pure functions, tested here;
//! the list model only stores the results.

use nm_core::nostr_sdk::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: EventId,
    pub author: PublicKey,
    /// Sort order (for reposts: when it was reposted).
    pub created_at: Timestamp,
    /// When the shown note was posted (for reposts: the original's time).
    pub posted_at: Timestamp,
    /// What to show under the author line.
    pub text: String,
    /// A short label for non-note kinds ("reacted", "zapped", "article").
    pub action: String,
    /// Parsed content for notes and comments (rendered with live names).
    pub content: Option<crate::content::Content>,
    /// Why this note is collapsed, if it is (spam and trust filters).
    pub hidden: Option<String>,
    /// For replies: whose note this answers (shown as "replying to …").
    pub reply_to: Option<PublicKey>,
    /// Quoted notes, filled in when they're available: (id, author, text).
    pub quoted: Vec<(EventId, Option<(PublicKey, String)>)>,
    /// Articles linked in the text, each its card (JSON) once found.
    pub articles: Vec<(Coordinate, Option<String>)>,
    /// For reposts: who reposted it. The row then shows the original note.
    pub reposted_by: Option<PublicKey>,
    /// For reposts: the original's id. Actions (reply, like…) apply to it.
    /// `None` content with this set means the original is still loading.
    pub subject: Option<EventId>,
    /// NIP-13 proof of work of the shown note, in committed bits.
    pub pow: u8,
    /// The note this row is about, shown under it: what a like or zap was
    /// for, or what a reply answers. Filled in when it's found.
    pub context: Option<Context>,
    /// Kind of the shown event (the original, for reposts).
    pub kind: u16,
    /// A typed card for kinds beyond notes (`kinds::card`), as JSON.
    pub card: String,
    /// Media from imeta tags (pictures and video kinds): (images, videos).
    pub media: (Vec<String>, Vec<String>),
    /// Pictures whose size the note states: (url, width / height).
    pub shapes: Vec<(String, f32)>,
    /// A reaction with a custom emoji (NIP-30): its image URL.
    pub reaction_image: Option<String>,
    /// A reaction's face ("❤️" for a plain like).
    pub face: Option<String>,
    /// A zap's sats, and the zapper's words with it.
    pub zap: Option<(u64, String)>,
    /// In the Notifications column: which sort it is.
    pub notice: Option<nm_core::notices::Sorted>,
    /// In the Notifications column: a card of several likes, reposts and
    /// zaps (see `notices`).
    pub group: Option<crate::notices::Group>,
    /// Columns sorted by engagement or trust: higher shows first (0 for
    /// newest-first columns, which sort by time alone).
    pub rank: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Context {
    pub id: EventId,
    /// Where to look for it (the tag's relay hint).
    pub relays: Vec<RelayUrl>,
    /// (author, preview text) once found.
    pub found: Option<(PublicKey, String)>,
}

/// What a like, zap or reply is about.
pub fn context_of(event: &Event) -> Option<Context> {
    match event.kind {
        Kind::Reaction | Kind::ZapReceipt => {
            // NIP-25 / NIP-57: the last e tag is the target.
            let tag = event.tags.iter().rfind(|t| t.kind() == "e")?;
            let s = tag.as_slice();
            let id = EventId::from_hex(s.get(1)?).ok()?;
            let relays = s.get(2).and_then(|r| RelayUrl::parse(r).ok()).into_iter().collect();
            Some(Context { id, relays, found: None })
        }
        Kind::TextNote | Kind::Comment if nm_core::is_reply(event) => {
            let parent = nm_core::reply_parent(event)?;
            Some(Context { id: parent.id, relays: parent.relay.into_iter().collect(), found: None })
        }
        _ => None,
    }
}

impl Row {
    /// The event actions apply to: the original for reposts.
    pub fn target(&self) -> EventId {
        self.subject.unwrap_or(self.id)
    }

    /// A repost whose original isn't here yet ("Loading the reposted note…").
    pub fn waits_for_original(&self) -> bool {
        self.reposted_by.is_some()
            && self.content.is_none()
            && self.action.is_empty()
            && matches!(Kind::from(self.kind), Kind::Repost | Kind::GenericRepost)
    }

    /// The reposted note arrived: show it in place of "Loading…". Its own
    /// quotes that `self` can't know about yet stay to be filled.
    pub fn fill_original(&mut self, original: &Event) {
        let mut filled = row(original);
        filled.id = self.id;
        filled.created_at = self.created_at;
        filled.reposted_by = self.reposted_by;
        filled.subject = Some(original.id);
        filled.hidden = self.hidden.take();
        filled.rank = self.rank;
        filled.notice = self.notice.take();
        if let Some(n) = &mut filled.notice {
            n.settle(&original.id, &original.pubkey);
        }
        *self = filled;
    }

    /// Fill in quoted notes, and what this row is about. Did any fit?
    pub fn fill_quotes(&mut self, found: &std::collections::HashMap<EventId, (PublicKey, String)>) -> bool {
        let quoted = self.quoted.iter_mut().map(|(id, q)| (*id, q));
        let context = self.context.iter_mut().map(|c| (c.id, &mut c.found));
        let mut hit = false;
        for (id, slot) in quoted.chain(context) {
            if slot.is_none()
                && let Some(v) = found.get(&id)
            {
                *slot = Some(v.clone());
                hit = true;
            }
        }
        // Whose note it turned out to be can change which sort this is.
        if let Some(n) = &mut self.notice
            && let Some((id, (author, _))) = n.waits_for().and_then(|id| Some((id, found.get(&id)?)))
        {
            hit |= n.settle(&id, author);
        }
        hit
    }

    /// Fill in linked articles (again, if a newer version came).
    pub fn fill_articles(&mut self, found: &std::collections::HashMap<Coordinate, String>) -> bool {
        let mut hit = false;
        for (at, card) in self.articles.iter_mut() {
            if let Some(new) = found.get(at)
                && card.as_ref() != Some(new)
            {
                *card = Some(new.clone());
                hit = true;
            }
        }
        hit
    }
}

/// The original inside a repost, if it's embedded and genuine: the signature
/// verifies and it's the event the `e` tag names.
pub fn embedded_original(repost: &Event) -> Option<Event> {
    let inner = Event::from_json(&repost.content).ok()?;
    inner.verify().ok()?;
    let named = repost.tags.event_ids().next();
    if named.is_some_and(|id| id != inner.id) {
        return None;
    }
    Some(inner)
}

/// The id a repost points at.
pub fn reposted_id(repost: &Event) -> Option<EventId> {
    repost.tags.event_ids().next()
}

/// A repost row: the original rendered in full, credited to the reposter, and
/// ordered by when it was reposted.
pub fn repost_row(repost: &Event, original: Option<&Event>) -> Row {
    let mut r = match original {
        Some(o) => row(o),
        None => Row {
            id: repost.id,
            author: repost.pubkey,
            created_at: repost.created_at,
            posted_at: repost.created_at,
            text: "Loading the reposted note…".into(),
            action: String::new(),
            content: None,
            hidden: None,
            reply_to: None,
            quoted: Vec::new(),
            articles: Vec::new(),
            reposted_by: None,
            subject: None,
            pow: 0,
            context: None,
            kind: repost.kind.as_u16(),
            card: String::new(),
            media: Default::default(),
            shapes: Vec::new(),
            reaction_image: None,
            face: None,
            zap: None,
            notice: None,
            group: None,
            rank: 0,
        },
    };
    r.subject = original.map(|o| o.id).or_else(|| reposted_id(repost));
    r.id = repost.id;
    r.created_at = repost.created_at;
    r.reposted_by = Some(repost.pubkey);
    if original.is_none() {
        r.author = repost.pubkey;
    }
    r
}

/// A quoted (or context) note: its author and raw text, capped. Rendered to
/// plain text with live names when shown (`content::to_plain`).
pub fn quote_preview(e: &Event) -> (PublicKey, String) {
    let text = match e.kind {
        Kind::LongFormTextNote => tag_value(e, "title").unwrap_or_else(|| "Untitled article".into()),
        _ => e.content.chars().take(2000).collect(),
    };
    (e.pubkey, text)
}

/// A linked article's card: what the Articles column shows for it, with
/// who wrote it (`pubkey`).
pub fn article_card(e: &Event) -> String {
    let mut card = crate::kinds::card(e).unwrap_or_default();
    card["pubkey"] = e.pubkey.to_hex().into();
    card.to_string()
}

/// A linked article for the apps: `at` opens it, `load` says whether its
/// picture loads without asking. Until it's found only `at` is set.
pub struct Linked {
    pub at: String,
    pub pubkey: String,
    pub author: String,
    pub title: String,
    pub summary: String,
    pub image: String,
    pub load: bool,
}

impl Row {
    /// The articles this row links. As with a link's preview, the picture
    /// loads if you trust whoever shared it, or whoever wrote it.
    pub fn linked(&self, name: impl Fn(&PublicKey) -> String, trusts: impl Fn(&PublicKey) -> bool) -> Vec<Linked> {
        self.articles
            .iter()
            .map(|(at, card)| {
                let card: serde_json::Value =
                    card.as_deref().and_then(|c| serde_json::from_str(c).ok()).unwrap_or_default();
                let field = |k: &str| card[k].as_str().unwrap_or_default().to_string();
                let found = !card.is_null();
                Linked {
                    at: at.to_string(),
                    pubkey: field("pubkey"),
                    author: if found { name(&at.public_key) } else { String::new() },
                    title: field("title"),
                    summary: field("summary"),
                    image: field("image"),
                    load: trusts(&self.author) || trusts(&at.public_key),
                }
            })
            .collect()
    }
}

/// Someone else's text on one line, for places where it sits beside
/// something that must stay in view (an approval, a warning): line breaks
/// and runs of space become one space, control and invisible formatting
/// characters go, and it's cut to `most` characters.
pub fn one_line(text: &str, most: usize) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in text.chars() {
        let invisible =
            matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
        if c.is_whitespace() || c == '\u{2028}' || c == '\u{2029}' {
            gap = !out.is_empty();
        } else if !c.is_control() && !invisible {
            if gap {
                out.push(' ');
                gap = false;
            }
            out.push(c);
        }
    }
    if out.chars().count() > most {
        out = out.chars().take(most).collect::<String>() + "…";
    }
    out
}

/// Short, readable fallback for someone without a profile name.
pub fn short_npub(pk: &PublicKey) -> String {
    let npub = pk.to_bech32().unwrap_or_default();
    if npub.len() > 16 { format!("{}…{}", &npub[..10], &npub[npub.len() - 4..]) } else { npub }
}

fn tag_value(event: &Event, name: &str) -> Option<String> {
    event.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content()).map(|s| s.to_string())
}

/// Collapse whitespace and cap the length, for one-line previews.
fn preview(text: &str, max: usize) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() > max {
        let mut s: String = joined.chars().take(max).collect();
        s.push('…');
        s
    } else {
        joined
    }
}

/// Amount in sats from a zap receipt's bolt11 description, if readable.
/// Sats actually paid (the invoice), for a receipt that holds together.
fn zap_sats(event: &Event) -> Option<u64> {
    nm_core::zaps::check_receipt(event).ok().map(|f| f.msats / 1000)
}

/// What a kind is, for the row's action line ("" for ordinary posts).
fn kind_label(kind: u16) -> Option<&'static str> {
    Some(match kind {
        20 => "posted a picture",
        21 | 22 | 34235 | 34236 => "posted a video",
        9802 => "highlighted",
        30000 => "made a follow set",
        39089 => "made a follow pack",
        30777 => "shared a column",
        36767 => "made a theme",
        30311 => "went live",
        30312 => "opened a room",
        30617 => "published a git repository",
        32267 => "published an app",
        35128 | 15128 => "published a site",
        30402 => "listed for sale",
        31922 | 31923 => "is hosting an event",
        1068 => "asked a poll",
        _ => return None,
    })
}

/// A row with nothing in it yet.
pub fn empty(id: EventId, author: PublicKey, created_at: Timestamp) -> Row {
    Row { action: String::new(), text: String::new(), ..deleted_placeholder(id, author, created_at) }
}

/// A note its author deleted, kept in a thread so the replies under it
/// still make sense. No content, no actions, nothing to open.
pub fn deleted_placeholder(id: EventId, author: PublicKey, created_at: Timestamp) -> Row {
    Row {
        id,
        author,
        created_at,
        posted_at: created_at,
        text: "This note was deleted by its author.".into(),
        action: DELETED.into(),
        content: None,
        hidden: None,
        reply_to: None,
        quoted: Vec::new(),
        articles: Vec::new(),
        reposted_by: None,
        subject: None,
        pow: 0,
        context: None,
        kind: 1,
        card: String::new(),
        media: Default::default(),
        shapes: Vec::new(),
        reaction_image: None,
        face: None,
        zap: None,
        notice: None,
        group: None,
        rank: 0,
    }
}

/// The action label of a deleted note's placeholder.
pub const DELETED: &str = "deleted";

pub fn row(event: &Event) -> Row {
    let (text, action) = match event.kind {
        Kind::LongFormTextNote => {
            let title = tag_value(event, "title").unwrap_or_else(|| "Untitled article".into());
            let summary = tag_value(event, "summary").unwrap_or_else(|| preview(&event.content, 200));
            (format!("{title}\n{}", preview(&summary, 280)), String::new())
        }
        Kind::Reaction => {
            let r = match event.content.trim() {
                "" | "+" => "liked".to_string(),
                "-" => "disliked".to_string(),
                other => format!("reacted {}", preview(other, 16)),
            };
            (String::new(), r)
        }
        // Reposts are built by `repost_row`; this is the bare fallback.
        Kind::Repost | Kind::GenericRepost => (String::new(), "reposted".into()),
        Kind::ZapReceipt => {
            let action = match zap_sats(event) {
                Some(sats) => format!("zapped {sats} sats"),
                None => "zapped".to_string(),
            };
            (String::new(), action)
        }
        Kind::TextNote | Kind::Comment => (preview(&event.content, 2000), String::new()),
        // Voice notes: the card plays them; the URL isn't text.
        k if matches!(k.as_u16(), 1222 | 1244) => (String::new(), String::new()),
        // Kinds without their own renderer yet (M4): name and description
        // from the usual tags, labelled with what they are.
        k => {
            let what = kind_label(k.as_u16());
            let name = ["title", "name", "alt"].iter().find_map(|t| tag_value(event, t));
            let about = ["summary", "description"].iter().find_map(|t| tag_value(event, t));
            let body = match (name, about) {
                (Some(n), Some(a)) => format!("{n}\n{}", preview(&a, 280)),
                (Some(n), None) => n,
                (None, Some(a)) => preview(&a, 280),
                (None, None) => preview(&event.content, 2000),
            };
            (body, what.map(String::from).unwrap_or_default())
        }
    };
    // Kinds with their own card show it instead of the plain text.
    let card = crate::kinds::card(event).map(|c| c.to_string()).unwrap_or_default();
    let media = if crate::kinds::media_kind(event.kind.as_u16()) {
        crate::kinds::imeta_media(event)
    } else {
        Default::default()
    };
    // A zap receipt is signed by the wallet service; the zapper is the `P` tag
    // or the request's author.
    let author = if event.kind == Kind::ZapReceipt {
        tag_value(event, "description").and_then(|d| Event::from_json(d).ok()).map(|r| r.pubkey).unwrap_or(event.pubkey)
    } else {
        event.pubkey
    };
    let content = matches!(event.kind, Kind::TextNote | Kind::Comment)
        .then(|| crate::content::parse_with_emoji(&event.content, &crate::content::emoji_tags(event)));
    let quoted = content.as_ref().map(|c| c.quotes.iter().map(|(id, _)| (*id, None)).collect()).unwrap_or_default();
    let articles =
        content.as_ref().map(|c| c.articles.iter().map(|(at, _)| (at.clone(), None)).collect()).unwrap_or_default();
    Row {
        id: event.id,
        author,
        created_at: event.created_at,
        posted_at: event.created_at,
        text,
        action,
        content,
        hidden: None,
        reply_to: reply_target(event),
        quoted,
        articles,
        reposted_by: None,
        // A like or zap opens the note it's about (NIP-25: the last e tag).
        subject: if matches!(event.kind, Kind::Reaction | Kind::ZapReceipt) {
            event.tags.event_ids().last()
        } else {
            None
        },
        pow: nm_core::pow::pow_of(event),
        context: context_of(event),
        kind: event.kind.as_u16(),
        card,
        media,
        shapes: crate::kinds::imeta_shapes(event),
        reaction_image: if event.kind == Kind::Reaction { reaction_image(event) } else { None },
        face: (event.kind == Kind::Reaction).then(|| match event.content.trim() {
            "" | "+" => crate::notices::LIKE.to_string(),
            "-" => "👎".to_string(),
            other => preview(other, 16),
        }),
        zap: (event.kind == Kind::ZapReceipt).then(|| {
            let words = nm_core::notices::zap_request(event).map(|r| preview(&r.content, 280)).unwrap_or_default();
            (zap_sats(event).unwrap_or(0), words)
        }),
        notice: None,
        group: None,
        rank: 0,
    }
}

/// A reaction's custom emoji image (NIP-30): content ":code:" with a
/// matching `emoji` tag pointing at an https URL.
pub fn reaction_image(event: &Event) -> Option<String> {
    let code = event.content.trim().strip_prefix(':')?.strip_suffix(':')?;
    crate::content::emoji_tags(event).get(code).cloned()
}

/// The author being replied to: a comment's lowercase `p` (parent author), or
/// a kind 1 reply's last `p` tag.
pub fn reply_target(event: &Event) -> Option<PublicKey> {
    if !nm_core::is_reply(event) {
        return None;
    }
    let ps = event
        .tags
        .iter()
        .filter(|t| t.kind() == "p")
        .filter_map(|t| t.content())
        .filter_map(|h| PublicKey::from_hex(h).ok());
    let mut ps = ps;
    let pk = if event.kind == Kind::Comment { ps.next() } else { ps.next_back() };
    pk.filter(|p| *p != event.pubkey).or(pk)
}

/// "now", "4m", "3h", "2d", then a date.
pub fn age(created_at: Timestamp, now: Timestamp) -> String {
    let secs = now.as_secs().saturating_sub(created_at.as_secs());
    match secs {
        0..=59 => "now".into(),
        60..=3_599 => format!("{}m", secs / 60),
        3_600..=86_399 => format!("{}h", secs / 3_600),
        86_400..=604_799 => format!("{}d", secs / 86_400),
        _ => format!("{}w", secs / 604_800),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_keeps_text_from_pushing_things_away() {
        assert_eq!(one_line("  Mara\n\n\n\n\nApprove this \t now ", 40), "Mara Approve this now");
        assert_eq!(one_line("a\u{202e}b\u{200b}c\u{2028}d\u{0007}", 40), "abc d");
        assert_eq!(one_line("abcdefgh", 4), "abcd…");
        assert_eq!(one_line("\n \n", 4), "");
    }

    fn ev(keys: &Keys, kind: Kind, content: &str, tags: Vec<Tag>) -> Event {
        EventBuilder::new(kind, content).tags(tags).finalize(keys).unwrap()
    }

    #[test]
    fn notes_keep_text_and_collapse_whitespace() {
        let k = Keys::generate();
        let r = row(&ev(&k, Kind::TextNote, "hello\n\n  world", vec![]));
        assert_eq!(r.text, "hello world");
        assert_eq!(r.action, "");
    }

    #[test]
    fn other_kinds_show_name_and_what_they_are() {
        let k = Keys::generate();
        let tags = vec![
            Tag::identifier("relay"),
            Tag::parse(["name", "nevermore-relay"]).unwrap(),
            Tag::parse(["description", "A tiny relay"]).unwrap(),
        ];
        let r = row(&ev(&k, Kind::from(30617), "", tags));
        assert_eq!(r.action, "published a git repository");
        assert!(r.text.starts_with("nevermore-relay\nA tiny relay"), "{}", r.text);
        assert!(r.card.contains("\"type\":\"repo\""), "{}", r.card);
    }

    #[test]
    fn articles_show_title_and_summary() {
        let k = Keys::generate();
        let tags =
            vec![Tag::parse(["title", "Your key got owned"]).unwrap(), Tag::parse(["summary", "Now what?"]).unwrap()];
        let r = row(&ev(&k, Kind::LongFormTextNote, "# body", tags));
        assert_eq!(r.text, "Your key got owned\nNow what?");
        assert_eq!(r.action, "");
    }

    #[test]
    fn reactions_describe_themselves() {
        let k = Keys::generate();
        assert_eq!(row(&ev(&k, Kind::Reaction, "+", vec![])).action, "liked");
        assert_eq!(row(&ev(&k, Kind::Reaction, "🔥", vec![])).action, "reacted 🔥");
        let custom = row(&ev(
            &k,
            Kind::Reaction,
            ":raven:",
            vec![Tag::parse(["emoji", "raven", "https://cdn.example/raven.png"]).unwrap()],
        ));
        assert_eq!(custom.action, "reacted :raven:");
        assert_eq!(custom.reaction_image.as_deref(), Some("https://cdn.example/raven.png"));
        // Without its tag it stays text.
        assert_eq!(row(&ev(&k, Kind::Reaction, ":raven:", vec![])).action, "reacted :raven:");
    }

    #[test]
    fn zap_receipts_credit_the_zapper_and_amount() {
        let (zapper, wallet) = (Keys::generate(), Keys::generate());
        let them = Keys::generate().public_key();
        let request =
            ev(&zapper, Kind::ZapRequest, "", vec![Tag::public_key(them), Tag::parse(["amount", "21000"]).unwrap()]);
        let receipt = ev(
            &wallet,
            Kind::ZapReceipt,
            "",
            vec![
                Tag::public_key(them),
                Tag::parse(["bolt11", "lnbc210n1pxyz"]).unwrap(),
                Tag::parse(["description", &request.as_json()]).unwrap(),
            ],
        );
        let r = row(&receipt);
        assert_eq!(r.author, zapper.public_key());
        assert_eq!(r.action, "zapped 21 sats");
        // A receipt claiming more than was paid shows no amount.
        let greedy =
            ev(&zapper, Kind::ZapRequest, "", vec![Tag::public_key(them), Tag::parse(["amount", "99000000"]).unwrap()]);
        let fake = ev(
            &wallet,
            Kind::ZapReceipt,
            "",
            vec![
                Tag::public_key(them),
                Tag::parse(["bolt11", "lnbc210n1pxyz"]).unwrap(),
                Tag::parse(["description", &greedy.as_json()]).unwrap(),
            ],
        );
        assert_eq!(row(&fake).action, "zapped");
    }

    #[test]
    fn likes_open_the_liked_note() {
        let (author, fan) = (Keys::generate(), Keys::generate());
        let note = ev(&author, Kind::TextNote, "hi", vec![]);
        let like = EventBuilder::new(Kind::Reaction, "+")
            .tags([Tag::event(note.id), Tag::public_key(author.public_key())])
            .finalize(&fan)
            .unwrap();
        assert_eq!(row(&like).target(), note.id);
        assert_eq!(row(&like).context.map(|c| c.id), Some(note.id), "shows what was liked");
    }

    #[test]
    fn replies_show_what_they_answer_and_notes_dont() {
        let (a, b) = (Keys::generate(), Keys::generate());
        let root = ev(&a, Kind::TextNote, "root", vec![]);
        let mid = ev(&b, Kind::TextNote, "mid", vec![]);
        let reply = ev(
            &a,
            Kind::TextNote,
            "leaf",
            vec![
                Tag::parse(["e", &root.id.to_hex(), "", "root"]).unwrap(),
                Tag::parse(["e", &mid.id.to_hex(), "wss://relay.example", "reply"]).unwrap(),
            ],
        );
        let c = row(&reply).context.expect("a reply has context");
        assert_eq!(c.id, mid.id, "the note it answers, not the root");
        assert_eq!(c.relays.len(), 1);
        assert!(row(&root).context.is_none());
    }

    #[test]
    fn image_only_reposts_show_the_image_not_its_url() {
        let author = Keys::generate();
        let url = "https://image.nostr.build/abc123.jpg";
        let original = ev(&author, Kind::TextNote, url, vec![]);
        let repost = EventBuilder::new(Kind::Repost, original.as_json())
            .tags([Tag::event(original.id), Tag::public_key(author.public_key())])
            .finalize(&Keys::generate())
            .unwrap();
        let r = repost_row(&repost, embedded_original(&repost).as_ref());
        let c = r.content.expect("parsed");
        assert_eq!(c.images, vec![url.to_string()]);
        let html = crate::content::to_styled(&c.segs, |_| None, true);
        assert!(!html.contains("nostr.build"), "{html}");
    }

    #[test]
    fn reposts_show_the_original_and_reject_forgeries() {
        let (author, reposter, forger) = (Keys::generate(), Keys::generate(), Keys::generate());
        let original = ev(&author, Kind::TextNote, "the original", vec![]);
        let repost = EventBuilder::new(Kind::Repost, original.as_json())
            .tags([Tag::event(original.id), Tag::public_key(author.public_key())])
            .finalize(&reposter)
            .unwrap();
        let inner = embedded_original(&repost).expect("genuine embedded event");
        let r = repost_row(&repost, Some(&inner));
        assert_eq!(r.author, author.public_key());
        assert_eq!(r.reposted_by, Some(reposter.public_key()));
        assert_eq!(r.target(), original.id);
        assert_eq!(r.id, repost.id);

        // An embedded event that isn't the one the e tag names is refused.
        let other = ev(&forger, Kind::TextNote, "fake", vec![]);
        let forged = EventBuilder::new(Kind::Repost, other.as_json())
            .tags([Tag::event(original.id)])
            .finalize(&reposter)
            .unwrap();
        assert!(embedded_original(&forged).is_none());
        // Without it the row waits for the original.
        let waiting = repost_row(&forged, None);
        assert_eq!(waiting.subject, Some(original.id));
        assert!(waiting.context.is_none(), "a repost is not about another note");
        assert!(waiting.content.is_none());
    }

    #[test]
    fn ages_are_short() {
        let now = Timestamp::from_secs(1_000_000);
        assert_eq!(age(Timestamp::from_secs(999_990), now), "now");
        assert_eq!(age(Timestamp::from_secs(1_000_000 - 240), now), "4m");
        assert_eq!(age(Timestamp::from_secs(1_000_000 - 3 * 3600), now), "3h");
        assert_eq!(age(Timestamp::from_secs(1_000_000 - 2 * 86400), now), "2d");
    }
}
