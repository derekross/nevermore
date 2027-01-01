//! Decks and columns as the Android app sees them: plain records, with
//! names and previews already filled in.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use nm_core::nostr_sdk::prelude::*;
use nm_core::{Core, FeedKind};
use nm_view::column::{Sink, Update};
use nm_view::content::{self, Seg};
use nm_view::notices::{Did, Filter, Group, Notices};
use nm_view::rows::{self, Row};
use nm_view::state::Rows;

use crate::MobileError;

#[derive(Debug, Clone, uniffi::Record)]
pub struct Decks {
    pub active: u32,
    pub decks: Vec<Deck>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Deck {
    pub id: String,
    pub name: String,
    /// The icon chosen for it (empty: automatic), and what to draw.
    pub icon: String,
    pub face: crate::decks::DeckFace,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Column {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    /// What `Mobile.open_column` takes.
    pub feed: String,
    /// It can be shared and its filters edited (not Bookmarks or a dashboard).
    pub editable: bool,
    /// You've shared it.
    pub shared: bool,
    /// It came from someone else's shared column.
    pub imported: bool,
    /// Relays a newer version of an imported column would add: it waits
    /// for your say-so (empty: nothing waiting).
    pub waiting: Vec<String>,
}

/// A piece of a note's text.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum Piece {
    Text {
        text: String,
    },
    Break,
    Mention {
        pubkey: String,
        name: String,
    },
    /// A NIP-19 reference that isn't a quote (an article, a profile…).
    Reference {
        bech32: String,
        label: String,
    },
    Link {
        url: String,
        label: String,
    },
    Hashtag {
        tag: String,
    },
    /// A custom emoji. Show the image only when the row's `autoload` is set.
    Emoji {
        code: String,
        url: String,
    },
}

/// Another note shown inside a row: a quote, or what a like or reply is about.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Inner {
    pub id: String,
    /// Empty until the note is found.
    pub pubkey: String,
    pub author: String,
    pub text: String,
}

/// An article linked in a note, shown as a card.
#[derive(Debug, Clone, uniffi::Record)]
pub struct LinkedArticle {
    /// Its address: opens it, found or not.
    pub at: String,
    /// Empty until the article is found.
    pub pubkey: String,
    pub author: String,
    pub title: String,
    pub summary: String,
    pub image: String,
    /// The picture loads without asking.
    pub load: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Counts {
    pub replies: u32,
    pub reposts: u32,
    pub reactions: u32,
    pub zap_sats: u64,
    /// Your reaction ("" if none) and its event, to take it back.
    pub mine: String,
    pub mine_id: String,
    /// The picture of a custom emoji reaction of yours (":code:"); "" if it
    /// isn't one, or if only people you don't follow named the picture.
    pub mine_image: String,
    pub reposted: bool,
}

/// What one person did with a note of yours.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Doer {
    pub pubkey: String,
    pub name: String,
    pub avatar: String,
    /// Their picture loads without asking.
    pub autoload: bool,
    /// Their reaction ("" for none), and its picture if it's a custom emoji.
    pub face: String,
    pub image: String,
    pub reposted: bool,
    pub zapped: bool,
    pub sats: u64,
    /// What they wrote with the zap.
    pub words: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Tally {
    pub face: String,
    pub image: String,
    pub count: u32,
}

/// Notifications: everything people did with one note in a day.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NoticeCard {
    /// "Edgar and 9 others"
    pub who: String,
    /// "liked and zapped your note"
    pub did: String,
    pub sats: u64,
    pub faces: Vec<Tally>,
    /// Everyone once, newest first, the first few.
    pub people: Vec<Doer>,
    /// How many things were done (a like and a zap are two).
    pub count: u32,
}

/// Notifications: the last 24 hours by sort, and what's picked.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NoticeBar {
    /// all, replies, mentions, reactions, zaps or tagged.
    pub filter: String,
    pub replies: u32,
    pub mentions: u32,
    pub reactions: u32,
    pub zaps: u32,
    pub sats: u64,
    pub tagged: u32,
    /// The key of the first row you had already seen, when there are newer
    /// ones above it ("" when not).
    pub earlier: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct NoteRow {
    /// Unique in the column (a repost and its original differ).
    pub key: String,
    /// The note actions apply to (the original, for reposts). Empty for a
    /// deleted note's placeholder.
    pub id: String,
    pub pubkey: String,
    pub author: String,
    /// Profile picture URL ("" if none). Load it only when `autoload`.
    pub avatar: String,
    /// The author is you or someone you follow: media loads without asking.
    pub autoload: bool,
    pub posted_at: u64,
    /// A short label for non-note kinds ("reacted", "zapped"…).
    pub action: String,
    /// The text as pieces, for notes and comments (`parsed`). It is empty
    /// when a note is only a picture or a quote: nothing is written then.
    pub pieces: Vec<Piece>,
    /// Whether `pieces` is this row's text. If not, show `text`.
    pub parsed: bool,
    /// Proof of work on the note, in bits (0 = none).
    pub pow: u8,
    pub text: String,
    pub images: Vec<String>,
    /// For each of `images`, its width / height where the note states the
    /// picture's size (0 where it doesn't): room is left before it loads.
    pub shapes: Vec<f32>,
    pub videos: Vec<String>,
    /// For each of `videos`, its width / height where the note states it (0 where it doesn't).
    pub video_shapes: Vec<f32>,
    pub invoices: Vec<String>,
    /// Why the note is collapsed ("" when it isn't).
    pub hidden: String,
    pub reply_to: String,
    pub reposted_by: String,
    pub quotes: Vec<Inner>,
    pub articles: Vec<LinkedArticle>,
    pub context: Option<Inner>,
    pub kind: u16,
    /// A typed card for kinds beyond notes, as JSON ("" for none).
    pub card: String,
    /// The first web link in the text ("" for none), for a preview card.
    pub link: String,
    /// That link is a song or an episode: its card is a player, shown even
    /// beside the note's pictures.
    pub link_plays: bool,
    pub counts: Option<Counts>,
    /// Notifications: a card of likes, reposts and zaps, about `context`.
    pub group: Option<NoticeCard>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Snapshot {
    pub loading: bool,
    pub status: String,
    pub rows: Vec<NoteRow>,
    /// Scrolling back found nothing older.
    pub older_done: bool,
    /// The Notifications column's own (none for other columns).
    pub notices: Option<NoticeBar>,
}

fn inner(state: &Rows, id: &EventId, found: &Option<(PublicKey, String)>) -> Inner {
    match found {
        Some((pk, text)) => Inner {
            id: id.to_hex(),
            pubkey: pk.to_hex(),
            author: state.name(pk),
            text: content::to_plain(text, |k| state.known_name(k), 280),
        },
        None => Inner { id: id.to_hex(), pubkey: String::new(), author: String::new(), text: String::new() },
    }
}

fn pieces(state: &Rows, segs: &[Seg]) -> Vec<Piece> {
    let mut out: Vec<Piece> = segs
        .iter()
        .filter_map(|seg| {
            Some(match seg {
                Seg::Text(t) => Piece::Text { text: t.clone() },
                Seg::Break => Piece::Break,
                Seg::Mention(pk) => Piece::Mention { pubkey: pk.to_hex(), name: state.name(pk) },
                Seg::Reference(bech32, label) => Piece::Reference { bech32: bech32.clone(), label: label.clone() },
                // Shown as a card below the text.
                Seg::Quote(_) | Seg::Article(_) => return None,
                Seg::Link(url) => Piece::Link { url: url.to_string(), label: content::link_label(url) },
                Seg::Hashtag(tag) => Piece::Hashtag { tag: tag.clone() },
                Seg::Emoji { code, url } => Piece::Emoji { code: code.clone(), url: url.clone() },
            })
        })
        .collect();
    // A quote or picture on its own line at the end is shown below the
    // text: the blank lines that led up to it would only be a gap.
    while matches!(out.last(), Some(Piece::Break))
        || matches!(out.last(), Some(Piece::Text { text }) if text.trim().is_empty())
    {
        out.pop();
    }
    out
}

/// Faces on a card before it's opened up; people listed in one that is.
const SHOWN_FACES: usize = 8;
const LISTED: usize = 300;

fn doers(state: &Rows, g: &Group, all: bool) -> Vec<Doer> {
    let mut once = std::collections::HashSet::new();
    g.doings
        .iter()
        .filter(|d| all || once.insert(d.who))
        .take(if all { LISTED } else { SHOWN_FACES })
        .map(|d| {
            let (mut face, mut image, mut sats, mut words) = (String::new(), String::new(), 0, String::new());
            match &d.did {
                Did::Reacted { face: f, image: i } => (face, image) = (f.clone(), i.clone().unwrap_or_default()),
                Did::Reposted => {}
                Did::Zapped { sats: s, words: w } => (sats, words) = (*s, w.clone()),
            }
            Doer {
                pubkey: d.who.to_hex(),
                name: state.name(&d.who),
                avatar: state.picture(&d.who).unwrap_or_default().to_string(),
                autoload: state.trusts(&d.who),
                reposted: d.did == Did::Reposted,
                zapped: matches!(d.did, Did::Zapped { .. }),
                face,
                image,
                sats,
                words,
            }
        })
        .collect()
}

fn notice_card(state: &Rows, g: &Group) -> NoticeCard {
    let h = g.headline(|pk| state.name(pk));
    NoticeCard {
        who: h.who,
        did: h.did,
        sats: h.sats,
        faces: h
            .faces
            .into_iter()
            .map(|(face, image, count)| Tally { face, image: image.unwrap_or_default(), count })
            .collect(),
        people: doers(state, g, false),
        count: g.doings.len() as u32,
    }
}

fn note_row(state: &Rows, r: &Row) -> NoteRow {
    let content = r.content.as_ref();
    let images: Vec<String> = content.iter().flat_map(|c| c.images.iter()).chain(r.media.0.iter()).cloned().collect();
    let shapes = images
        .iter()
        .map(|url| r.shapes.iter().find(|(u, _)| u == url).map(|(_, shape)| *shape).unwrap_or(0.0))
        .collect();
    let videos: Vec<String> = content.iter().flat_map(|c| c.videos.iter()).chain(r.media.1.iter()).cloned().collect();
    let video_shapes = videos
        .iter()
        .map(|url| r.shapes.iter().find(|(u, _)| u == url).map(|(_, shape)| *shape).unwrap_or(0.0))
        .collect();
    let link = content.and_then(content::card_link);
    NoteRow {
        key: r.id.to_hex(),
        id: if r.action == rows::DELETED { String::new() } else { r.target().to_hex() },
        pubkey: r.author.to_hex(),
        author: state.name(&r.author),
        avatar: state.picture(&r.author).unwrap_or_default().to_string(),
        autoload: state.trusts(&r.author),
        posted_at: r.posted_at.as_secs(),
        action: r.action.clone(),
        pieces: content.map(|c| pieces(state, &c.segs)).unwrap_or_default(),
        parsed: content.is_some(),
        pow: r.pow,
        text: r.text.clone(),
        images,
        shapes,
        videos,
        video_shapes,
        invoices: content.map(|c| c.invoices.clone()).unwrap_or_default(),
        hidden: r.hidden.clone().unwrap_or_default(),
        reply_to: r.reply_to.map(|pk| state.name(&pk)).unwrap_or_default(),
        reposted_by: r.reposted_by.map(|pk| state.name(&pk)).unwrap_or_default(),
        quotes: r.quoted.iter().map(|(id, q)| inner(state, id, q)).collect(),
        articles: r
            .linked(|pk| state.name(pk), |pk| state.trusts(pk))
            .into_iter()
            .map(|a| LinkedArticle {
                at: a.at,
                pubkey: a.pubkey,
                author: a.author,
                title: a.title,
                summary: a.summary,
                image: a.image,
                load: a.load,
            })
            .collect(),
        context: r.context.as_ref().map(|c| inner(state, &c.id, &c.found)),
        kind: r.kind,
        card: r.card.clone(),
        link_plays: link.as_deref().is_some_and(nm_core::links::song_link),
        link: link.unwrap_or_default(),
        counts: state.stats(&r.target()).map(|e| Counts {
            replies: e.replies,
            reposts: e.reposts,
            reactions: e.reactions,
            zap_sats: e.zap_sats,
            mine: e.mine.as_ref().map(|(face, _)| face.clone()).unwrap_or_default(),
            mine_id: e.mine.as_ref().map(|(_, id)| id.to_hex()).unwrap_or_default(),
            mine_image: mine_image(e),
            reposted: e.reposted,
        }),
        group: r.group.as_ref().map(|g| notice_card(state, g)),
    }
}

fn mine_image(e: &nm_core::Engagement) -> String {
    e.mine
        .as_ref()
        .and_then(|(face, _)| e.images.get(face))
        .filter(|(_, trusted)| *trusted)
        .map(|(url, _)| url.clone())
        .unwrap_or_default()
}

/// Told when an open column's rows change. Called from a background thread,
/// possibly many times a second: read the snapshot when convenient.
#[uniffi::export(with_foreign)]
pub trait ColumnListener: Send + Sync {
    fn changed(&self);
}

/// A column's rows, and the Notifications column's grouping of them.
struct Held {
    rows: Rows,
    notices: Option<Notices>,
    /// Whose notifications these are.
    account: Option<PublicKey>,
}

impl Held {
    fn take(&mut self, update: Update) {
        if let Update::Seen { me, .. } = &update {
            self.account = Some(*me);
        }
        match self.notices.as_mut() {
            Some(n) => n.apply(update).into_iter().for_each(|u| self.rows.apply(u)),
            None => self.rows.apply(update),
        }
    }
}

#[derive(Clone)]
struct ColumnSink {
    state: Arc<Mutex<Held>>,
    listener: Arc<dyn ColumnListener>,
    closed: Arc<AtomicBool>,
}

impl Sink for ColumnSink {
    fn send(&self, batch: Vec<Update>) -> bool {
        if self.closed.load(Ordering::Relaxed) {
            return false;
        }
        if batch.is_empty() {
            return true;
        }
        {
            let mut state = self.state.lock().unwrap();
            for update in batch {
                state.take(update);
            }
        }
        self.listener.changed();
        true
    }
}

/// A column that is open: the same engine the desktop's columns run.
#[derive(uniffi::Object)]
pub struct OpenColumn {
    core: Arc<Core>,
    state: Arc<Mutex<Held>>,
    listener: Arc<dyn ColumnListener>,
    closed: Arc<AtomicBool>,
    older: tokio::sync::mpsc::UnboundedSender<Timestamp>,
    stats: tokio::sync::mpsc::UnboundedSender<(EventId, bool)>,
}

impl OpenColumn {
    pub(crate) fn open(
        core: Arc<Core>,
        feed: &str,
        listener: Arc<dyn ColumnListener>,
        utc_offset: i64,
    ) -> Result<Arc<Self>, MobileError> {
        let (pinned, key) = nm_core::decks::split_account(feed);
        let kind = FeedKind::parse(key).ok_or_else(|| MobileError::Failed("Unknown feed".into()))?;
        let mut rows = Rows::new(kind.ascending());
        let notices = (kind == FeedKind::Notifications).then(|| Notices::new(utc_offset));
        rows.keep_all = notices.is_some();
        let state = Arc::new(Mutex::new(Held { rows, notices, account: None }));
        let closed = Arc::new(AtomicBool::new(false));
        let sink = ColumnSink { state: state.clone(), listener: listener.clone(), closed: closed.clone() };
        let (older, older_rx) = tokio::sync::mpsc::unbounded_channel();
        let (stats, stats_rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(nm_view::column::stats(core.clone(), sink.clone(), stats_rx));
        tokio::spawn(nm_view::column::feed(core.clone(), kind, pinned, sink, older_rx));
        Ok(Arc::new(Self { core, state, listener, closed, older, stats }))
    }
}

#[uniffi::export]
impl OpenColumn {
    /// The column as it is now.
    pub fn snapshot(&self) -> Snapshot {
        let mut held = self.state.lock().unwrap();
        let notices = held.notices.as_mut().map(|n| {
            let (c, earlier) = (n.counts(), n.divider());
            NoticeBar {
                filter: n.filter().key().to_string(),
                replies: c.replies,
                mentions: c.mentions,
                reactions: c.reactions,
                zaps: c.zaps,
                sats: c.sats,
                tagged: c.tagged,
                earlier: earlier.map(|id| id.to_hex()).unwrap_or_default(),
            }
        });
        let state = &held.rows;
        Snapshot {
            notices,
            loading: state.loading,
            status: state.status.clone(),
            rows: state.rows().iter().map(|r| note_row(state, r)).collect(),
            older_done: state.older_done,
        }
    }

    /// The reader reached the end: bring the page before the oldest row.
    pub fn load_older(&self) {
        let mut held = self.state.lock().unwrap();
        // (Cards and a filter hide how far back the rows really go.)
        let oldest = held.notices.as_ref().map_or_else(|| held.rows.oldest(), |n| n.oldest());
        let state = &mut held.rows;
        if state.older_busy || state.older_done {
            return;
        }
        if let Some(oldest) = oldest
            && self.older.send(oldest).is_ok()
        {
            state.older_busy = true;
        }
    }

    /// A note came on screen: fetch its counts (`fresh`: even if recent).
    pub fn want_counts(&self, id: String, fresh: bool) {
        if let Ok(id) = EventId::from_hex(&id) {
            let _ = self.stats.send((id, fresh));
        }
    }

    /// Notifications: show one sort (all, replies, mentions, reactions,
    /// zaps, tagged).
    pub fn filter_notices(&self, key: String) {
        {
            let mut held = self.state.lock().unwrap();
            let held = &mut *held;
            let Some(n) = held.notices.as_mut() else { return };
            for u in n.set_filter(Filter::parse(&key)) {
                held.rows.apply(u);
            }
        }
        self.listener.changed();
    }

    /// Notifications: everyone on a card (by its row's key).
    pub fn notice_people(&self, key: String) -> Vec<Doer> {
        let held = self.state.lock().unwrap();
        let row = held.rows.rows().iter().find(|r| r.id.to_hex() == key);
        row.and_then(|r| r.group.as_ref()).map(|g| doers(&held.rows, g, true)).unwrap_or_default()
    }

    /// Stop following the column. Its tasks end at their next update.
    pub fn stop(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl OpenColumn {
    /// Notifications: you've looked at what's here.
    pub async fn looked(&self) {
        let now = Timestamp::now();
        let account = {
            let mut held = self.state.lock().unwrap();
            if let Some(n) = held.notices.as_mut() {
                n.looked(now);
            }
            held.account
        };
        if let Some(me) = account {
            self.core.mark_notices_seen(&me, now).await;
        }
    }
}

impl Drop for OpenColumn {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}
