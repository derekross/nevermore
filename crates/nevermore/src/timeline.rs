//! `Timeline`: one column's list model. It paints from the local store first,
//! then merges events as relays deliver them, and fills in author names as
//! profiles arrive. All event handling happens on the core runtime; only
//! finished rows cross to the GUI thread.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++Qt" {
        include!(<QtCore/QAbstractListModel>);
        #[qobject]
        type QAbstractListModel;
    }

    unsafe extern "C++" {
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvector.h");
        type QVector_i32 = cxx_qt_lib::QVector<i32>;
    }

    extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[qml_element]
        #[qproperty(bool, loading, READ, NOTIFY = status_changed)]
        #[qproperty(QString, status, READ, NOTIFY = status_changed)]
        /// Notifications: the last 24 hours by sort, as JSON ("" elsewhere).
        #[qproperty(QString, notice_counts, cxx_name = "noticeCounts", READ, NOTIFY = notices_changed)]
        /// Notifications: the `rowKey` of the first row you had already
        /// seen, when there are newer ones above it.
        #[qproperty(QString, divider, READ, NOTIFY = notices_changed)]
        type Timeline = super::TimelineRust;

        #[qsignal]
        #[cxx_name = "statusChanged"]
        fn status_changed(self: Pin<&mut Timeline>);

        #[qsignal]
        #[cxx_name = "noticesChanged"]
        fn notices_changed(self: Pin<&mut Timeline>);
        /// Notifications: show one sort (all, replies, mentions, reactions, zaps, tagged).
        #[qinvokable]
        #[cxx_name = "filterNotices"]
        fn filter_notices(self: Pin<&mut Timeline>, key: &QString);
        /// Notifications: you've looked at what's here.
        #[qinvokable]
        fn looked(self: Pin<&mut Timeline>);
        /// Notifications: a card (by `rowKey`) with everyone on it, as JSON.
        #[qinvokable]
        #[cxx_name = "groupPeople"]
        fn group_people(self: &Timeline, key: &QString) -> QString;

        /// Start the feed: "following", "notifications" or "articles".
        #[qinvokable]
        fn open(self: Pin<&mut Timeline>, feed: &QString);
        /// Load the page before the oldest row (scrolling back). Does nothing
        /// while a page is loading or once the feed has run out.
        #[qinvokable]
        #[cxx_name = "loadOlder"]
        fn load_older(self: Pin<&mut Timeline>);
        /// The row showing this event (hex id), or -1.
        /// Ask for this note's counts (hex id); `fresh` fetches from relays
        /// again even if it was fetched recently (after you acted on it).
        #[qinvokable]
        #[cxx_name = "wantStats"]
        fn want_stats(self: &Timeline, id: &QString, fresh: bool);
        #[qinvokable]
        #[cxx_name = "indexOf"]
        fn index_of(self: &Timeline, id: &QString) -> i32;

        #[qinvokable]
        #[cxx_override]
        fn data(self: &Timeline, index: &QModelIndex, role: i32) -> QVariant;

        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &Timeline) -> QHash_i32_QByteArray;

        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &Timeline, parent: &QModelIndex) -> i32;
    }

    impl cxx_qt::Threading for Timeline {}

    unsafe extern "RustQt" {
        #[inherit]
        #[qsignal]
        #[cxx_name = "dataChanged"]
        fn data_changed(
            self: Pin<&mut Timeline>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QVector_i32,
        );

        #[inherit]
        fn index(self: &Timeline, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;

        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(self: Pin<&mut Timeline>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut Timeline>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        unsafe fn begin_remove_rows(self: Pin<&mut Timeline>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        unsafe fn end_remove_rows(self: Pin<&mut Timeline>);
        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut Timeline>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut Timeline>);
    }
}

use core::pin::Pin;
use std::collections::{HashMap, HashSet};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant, QVector};
use nm_core::FeedKind;
use nm_core::nostr_sdk::prelude::*;
use nm_view::column::{Update, Who};

use crate::app;
use crate::rows::{Row, age, short_npub};

const ROLE_ID: i32 = 0x0101;
const ROLE_AUTHOR: i32 = 0x0102;
const ROLE_CONTENT: i32 = 0x0103;
const ROLE_AGE: i32 = 0x0104;
const ROLE_ACTION: i32 = 0x0105;
const ROLE_HTML: i32 = 0x0106;
const ROLE_IMAGES: i32 = 0x0107;
const ROLE_AUTOLOAD: i32 = 0x0108;
const ROLE_PUBKEY: i32 = 0x0109;
const ROLE_HIDDEN: i32 = 0x010a;
const ROLE_QUOTES: i32 = 0x010b;
const ROLE_REPLY_TO: i32 = 0x010c;
const ROLE_AVATAR: i32 = 0x010d;
const ROLE_REPOSTED_BY: i32 = 0x010e;
const ROLE_VIDEOS: i32 = 0x010f;
const ROLE_POW: i32 = 0x0110;
const ROLE_SHAPE: i32 = 0x0111;
const ROLE_LINK: i32 = 0x0112;
/// The note a like, zap or reply is about: {id, author, pubkey, text}, or "".
const ROLE_CONTEXT: i32 = 0x0113;
/// The shown event's kind (e.g. 30023 opens the reader).
const ROLE_KIND: i32 = 0x0114;
const ROLE_CARD: i32 = 0x0115;
/// Counts under the note, as JSON (see `stats_json`), or "" until known.
const ROLE_STATS: i32 = 0x0116;
/// A custom-emoji reaction's image URL, or "".
const ROLE_REACTION_IMAGE: i32 = 0x0117;
/// Lightning invoices in the text, shown as cards.
const ROLE_INVOICES: i32 = 0x0118;
/// Linked articles, as cards: [{at, pubkey, author, title, summary, image, load}].
const ROLE_ARTICLES: i32 = 0x0119;
/// For each of `videos`, its width / height where the note states it (0 where it doesn't), comma-separated.
const ROLE_VIDEO_SHAPES: i32 = 0x011a;
/// The row's own id (two cards can be about one note).
const ROLE_ROW_KEY: i32 = 0x011b;
/// Notifications: a card of likes, reposts and zaps (see `group_json`), or "".
const ROLE_GROUP: i32 = 0x011c;

pub struct TimelineRust {
    loading: bool,
    status: QString,
    started: bool,
    rows: Vec<Row>,
    ids: HashSet<EventId>,
    names: HashMap<PublicKey, String>,
    /// Profile picture URLs (only loaded for trusted authors, see ROLE_AUTOLOAD).
    pictures: HashMap<PublicKey, String>,
    /// Ditto avatar shapes (an emoji) by author.
    shapes: HashMap<PublicKey, String>,
    /// Media from these authors loads automatically (follows and yourself).
    trusted: HashSet<PublicKey>,
    /// Threads read oldest first.
    ascending: bool,
    /// Asks the feed task for the page before a time (scrolling back).
    older_tx: Option<tokio::sync::mpsc::UnboundedSender<Timestamp>>,
    older_busy: bool,
    /// Nothing older was found last time: stop asking.
    older_done: bool,
    /// When you last scrolled back for older rows.
    older_at: Option<std::time::Instant>,
    /// Counts by note (the original, for reposts), as JSON for QML.
    stats: HashMap<EventId, String>,
    stats_tx: Option<tokio::sync::mpsc::UnboundedSender<(EventId, bool)>>,
    /// The Notifications column's grouping and filter.
    notices: Option<nm_view::notices::Notices>,
    notice_counts: QString,
    divider: QString,
    /// Whose notifications these are.
    account: Option<PublicKey>,
}

impl Default for TimelineRust {
    fn default() -> Self {
        Self {
            loading: true,
            status: QString::from("Waiting for sign-in"),
            started: false,
            rows: Vec::new(),
            ids: HashSet::new(),
            names: HashMap::new(),
            pictures: HashMap::new(),
            shapes: HashMap::new(),
            trusted: HashSet::new(),
            ascending: false,
            older_tx: None,
            older_busy: false,
            older_done: false,
            older_at: None,
            stats: HashMap::new(),
            stats_tx: None,
            notices: None,
            notice_counts: QString::default(),
            divider: QString::default(),
            account: None,
        }
    }
}

impl qobject::Timeline {
    fn set_status(mut self: Pin<&mut Self>, loading: bool, status: &str) {
        {
            let mut r = self.as_mut().rust_mut();
            r.loading = loading;
            r.status = QString::from(status);
        }
        self.status_changed();
    }

    /// Insert rows we haven't seen, keeping newest first (threads: oldest
    /// first). Rows that land next to each other go in as one insert, so a
    /// page of hundreds is one model change, not hundreds. Returns how many
    /// were new.
    fn merge(mut self: Pin<&mut Self>, incoming: Vec<Row>) -> usize {
        let ascending = self.ascending;
        // Ranked columns (top, trusted) put rank first; others have rank 0.
        let key = |r: &Row| (r.rank, r.created_at, std::cmp::Reverse(r.id));
        // `a` shows above `b`.
        let before = move |a: &Row, b: &Row| if ascending { key(a) < key(b) } else { key(a) > key(b) };
        let mut seen = HashSet::new();
        let mut incoming: Vec<Row> =
            incoming.into_iter().filter(|r| !self.ids.contains(&r.id) && seen.insert(r.id)).collect();
        incoming.sort_by(|a, b| if before(a, b) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
        let added = incoming.len();
        let mut incoming = incoming.into_iter().peekable();
        while let Some(first) = incoming.next() {
            let pos = self.rows.partition_point(|r| before(r, &first));
            let mut run = vec![first];
            while let Some(next) = incoming.peek() {
                if pos < self.rows.len() && !before(next, &self.rows[pos]) {
                    break;
                }
                run.push(incoming.next().expect("peeked"));
            }
            let last = pos + run.len() - 1;
            unsafe {
                self.as_mut().begin_insert_rows(&QModelIndex::default(), pos as i32, last as i32);
                let mut r = self.as_mut().rust_mut();
                r.ids.extend(run.iter().map(|x| x.id));
                r.rows.splice(pos..pos, run);
                self.as_mut().end_insert_rows();
            }
        }
        self.as_mut().trim();
        added
    }

    /// A column left open for days would keep every row it ever showed.
    /// Past `MOST_ROWS`, the far end goes (it's still in the store:
    /// scrolling back brings it again). Not while you're reading back
    /// there, nor in a thread (which is read whole).
    fn trim(mut self: Pin<&mut Self>) {
        const MOST_ROWS: usize = 3000;
        const KEEP_ROWS: usize = 2500;
        const READING_BACK: std::time::Duration = std::time::Duration::from_secs(30 * 60);
        if self.rows.len() <= MOST_ROWS
            || self.ascending
            || self.notices.is_some()
            || self.older_busy
            || self.older_at.is_some_and(|at| at.elapsed() < READING_BACK)
        {
            return;
        }
        let last = self.rows.len() - 1;
        unsafe {
            self.as_mut().begin_remove_rows(&QModelIndex::default(), KEEP_ROWS as i32, last as i32);
            let mut r = self.as_mut().rust_mut();
            let gone: Vec<Row> = r.rows.drain(KEEP_ROWS..).collect();
            for row in &gone {
                r.ids.remove(&row.id);
                r.stats.remove(&row.target());
            }
            r.older_done = false;
            self.as_mut().end_remove_rows();
        }
    }

    pub fn load_older(mut self: Pin<&mut Self>) {
        if self.ascending || self.older_busy || self.older_done {
            return;
        }
        // Ranked columns aren't in time order: page back from the oldest row.
        let oldest = match &self.notices {
            Some(n) => n.oldest(),
            None => self.rows.iter().map(|r| r.created_at).min(),
        };
        let (Some(tx), Some(oldest)) = (self.older_tx.clone(), oldest) else { return };
        if tx.send(oldest).is_ok() {
            let mut r = self.as_mut().rust_mut();
            r.older_busy = true;
            r.older_at = Some(std::time::Instant::now());
        }
    }

    /// A page from scrolling back arrived.
    fn older_arrived(mut self: Pin<&mut Self>, rows: Vec<Row>) {
        let added = self.as_mut().merge(rows);
        let mut r = self.as_mut().rust_mut();
        r.older_busy = false;
        r.older_done = added == 0;
    }

    /// New verdicts after the web of trust changed: update collapsed state in
    /// place (rows whose author is now muted just stay collapsed until reload).
    fn rejudge(mut self: Pin<&mut Self>, verdicts: HashMap<EventId, Option<String>>) {
        let mut changed = Vec::new();
        {
            let mut r = self.as_mut().rust_mut();
            for (i, row) in r.rows.iter_mut().enumerate() {
                if let Some(v) = verdicts.get(&row.id)
                    && row.hidden != *v
                {
                    row.hidden = v.clone();
                    changed.push(i as i32);
                }
            }
        }
        let mut roles = QVector::<i32>::default();
        roles.append(ROLE_HIDDEN);
        for i in changed {
            let idx = self.index(i, 0, &QModelIndex::default());
            self.as_mut().data_changed(&idx, &idx, &roles);
        }
    }

    /// Your follows changed (or loaded after this column first painted):
    /// rows whose author moved in or out load their media accordingly.
    fn set_trusted(mut self: Pin<&mut Self>, trusted: HashSet<PublicKey>) {
        if trusted == self.trusted {
            return;
        }
        let changed: Vec<i32> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                std::iter::once(&r.author)
                    .chain(r.articles.iter().map(|(at, _)| &at.public_key))
                    .chain(r.group.iter().flat_map(|g| g.doings.iter().map(|d| &d.who)))
                    .any(|pk| trusted.contains(pk) != self.trusted.contains(pk))
            })
            .map(|(i, _)| i as i32)
            .collect();
        self.as_mut().rust_mut().trusted = trusted;
        let mut roles = QVector::<i32>::default();
        roles.append(ROLE_AUTOLOAD);
        roles.append(ROLE_ARTICLES);
        roles.append(ROLE_GROUP);
        for i in changed {
            let idx = self.index(i, 0, &QModelIndex::default());
            self.as_mut().data_changed(&idx, &idx, &roles);
        }
    }

    /// Originals of reposts arrived: show them in place of "Loading…".
    fn fill_reposts(mut self: Pin<&mut Self>, originals: HashMap<EventId, Event>) {
        if originals.is_empty() {
            return;
        }
        let mut touched = Vec::new();
        {
            let mut r = self.as_mut().rust_mut();
            for (i, row) in r.rows.iter_mut().enumerate() {
                if row.waits_for_original()
                    && let Some(o) = row.subject.and_then(|s| originals.get(&s))
                {
                    row.fill_original(o);
                    touched.push(i as i32);
                }
            }
        }
        for i in touched {
            let idx = self.index(i, 0, &QModelIndex::default());
            let roles = QVector::<i32>::default(); // empty = all roles
            self.as_mut().data_changed(&idx, &idx, &roles);
        }
    }

    /// Quoted notes or linked articles arrived: `fill` puts them in the
    /// rows that show them, and says which rows those are.
    fn fill(mut self: Pin<&mut Self>, fill: impl Fn(&mut Row) -> bool) {
        let touched: Vec<i32> = {
            let mut r = self.as_mut().rust_mut();
            r.rows.iter_mut().enumerate().filter_map(|(i, row)| fill(row).then_some(i as i32)).collect()
        };
        let mut roles = QVector::<i32>::default();
        roles.append(ROLE_QUOTES);
        roles.append(ROLE_ARTICLES);
        roles.append(ROLE_CONTEXT);
        roles.append(ROLE_REPLY_TO);
        roles.append(ROLE_AVATAR);
        roles.append(ROLE_REPOSTED_BY);
        // One signal for the span (views only redraw what's on screen).
        if let (Some(&first), Some(&last)) = (touched.first(), touched.last()) {
            let a = self.index(first, 0, &QModelIndex::default());
            let b = self.index(last, 0, &QModelIndex::default());
            self.as_mut().data_changed(&a, &b, &roles);
        }
    }

    /// Empty it: the column starts over.
    fn restart(mut self: Pin<&mut Self>) {
        unsafe {
            self.as_mut().begin_reset_model();
            let mut r = self.as_mut().rust_mut();
            r.rows.clear();
            r.ids.clear();
            r.stats.clear();
            r.older_busy = false;
            r.older_done = false;
            self.as_mut().end_reset_model();
        }
    }

    /// Drop rows (e.g. from someone you just muted).
    fn remove_rows(mut self: Pin<&mut Self>, ids: &HashSet<EventId>) {
        if ids.is_empty() {
            return;
        }
        let mut i = 0;
        while i < self.rows.len() {
            if ids.contains(&self.rows[i].id) {
                unsafe {
                    self.as_mut().begin_remove_rows(&QModelIndex::default(), i as i32, i as i32);
                    let mut r = self.as_mut().rust_mut();
                    let row = r.rows.remove(i);
                    r.ids.remove(&row.id);
                    self.as_mut().end_remove_rows();
                }
            } else {
                i += 1;
            }
        }
    }

    /// Notes their authors deleted: drop them, and rows about them (reposts,
    /// likes, zaps). In a thread, ones up to `keep_through` (the opened note
    /// and what it answers) stay as a placeholder so the replies make sense.
    fn drop_deleted(mut self: Pin<&mut Self>, gone: &HashSet<EventId>, keep_through: Option<Timestamp>) {
        if gone.is_empty() {
            return;
        }
        let mut remove: HashSet<EventId> = HashSet::new();
        let mut keep: Vec<usize> = Vec::new();
        for (i, r) in self.rows.iter().enumerate() {
            let about = r.subject.is_some_and(|s| gone.contains(&s))
                || r.context.as_ref().is_some_and(|c| gone.contains(&c.id));
            if gone.contains(&r.id) && keep_through.is_some_and(|t| r.created_at <= t) {
                if r.action != crate::rows::DELETED {
                    keep.push(i);
                }
            } else if gone.contains(&r.id) || about {
                remove.insert(r.id);
            }
        }
        for i in keep {
            let (id, author, at) = (self.rows[i].id, self.rows[i].author, self.rows[i].created_at);
            self.as_mut().rust_mut().rows[i] = crate::rows::deleted_placeholder(id, author, at);
            let idx = self.index(i as i32, 0, &QModelIndex::default());
            self.as_mut().data_changed(&idx, &idx, &Default::default());
        }
        self.remove_rows(&remove);
    }

    /// New author names: update affected rows in place.
    fn names(mut self: Pin<&mut Self>, who: HashMap<PublicKey, Who>) {
        // Only people whose name, picture or shape is new or different:
        // profiles are re-announced often, and touching every row of a
        // prolific author on each page made long columns stutter.
        let who: HashMap<PublicKey, Who> = who
            .into_iter()
            .filter(|(k, (n, p, sh))| {
                self.names.get(k) != n.as_ref()
                    || self.pictures.get(k) != p.as_ref()
                    || self.shapes.get(k) != sh.as_ref()
            })
            .collect();
        if who.is_empty() {
            return;
        }
        let names: HashMap<PublicKey, String> =
            who.iter().filter_map(|(k, (n, _, _))| n.clone().map(|n| (*k, n))).collect();
        let pictures: HashMap<PublicKey, String> =
            who.iter().filter_map(|(k, (_, p, _))| p.clone().map(|p| (*k, p))).collect();
        let shapes: HashMap<PublicKey, String> =
            who.iter().filter_map(|(k, (_, _, s))| s.clone().map(|s| (*k, s))).collect();
        self.as_mut().rust_mut().pictures.extend(pictures);
        self.as_mut().rust_mut().shapes.extend(shapes);
        let touched: Vec<i32> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                who.contains_key(&r.author)
                    || r.reposted_by.is_some_and(|pk| who.contains_key(&pk))
                    || r.content.as_ref().is_some_and(|c| c.mentions.iter().any(|m| names.contains_key(m)))
                    || r.quoted.iter().any(|(_, q)| q.as_ref().is_some_and(|(pk, _)| names.contains_key(pk)))
                    || r.articles.iter().any(|(at, _)| names.contains_key(&at.public_key))
                    // (Only a context by one of these people: "any context"
                    // made every row of Notifications redraw for each
                    // profile that arrived, whoever's it was.)
                    || r.context.as_ref().is_some_and(|c| c.found.as_ref().is_some_and(|(pk, _)| who.contains_key(pk)))
                    || r.reply_to.is_some_and(|pk| names.contains_key(&pk))
                    || r.group.as_ref().is_some_and(|g| g.has(|pk| who.contains_key(pk)))
            })
            .map(|(i, _)| i as i32)
            .collect();
        self.as_mut().rust_mut().names.extend(names);
        let mut roles = QVector::<i32>::default();
        roles.append(ROLE_AUTHOR);
        roles.append(ROLE_HTML);
        roles.append(ROLE_QUOTES);
        roles.append(ROLE_ARTICLES);
        roles.append(ROLE_CONTEXT);
        roles.append(ROLE_REPLY_TO);
        roles.append(ROLE_AVATAR);
        roles.append(ROLE_REPOSTED_BY);
        roles.append(ROLE_GROUP);
        // Neighbouring rows go out as one change.
        let mut runs: Vec<(i32, i32)> = Vec::new();
        for i in touched {
            match runs.last_mut() {
                Some((_, last)) if *last + 1 == i => *last = i,
                _ => runs.push((i, i)),
            }
        }
        for (first, last) in runs {
            let (from, to) =
                (self.index(first, 0, &QModelIndex::default()), self.index(last, 0, &QModelIndex::default()));
            self.as_mut().data_changed(&from, &to, &roles);
        }
    }

    pub fn want_stats(&self, id: &QString, fresh: bool) {
        if let (Some(tx), Ok(id)) = (&self.stats_tx, EventId::from_hex(&id.to_string())) {
            let _ = tx.send((id, fresh));
        }
    }

    /// New counts arrived: update the rows showing those notes.
    fn set_stats(mut self: Pin<&mut Self>, stats: HashMap<EventId, String>) {
        let mut changed = Vec::new();
        {
            let mut r = self.as_mut().rust_mut();
            let fresh: Vec<(EventId, String)> =
                stats.into_iter().filter(|(id, j)| r.stats.get(id) != Some(j)).collect();
            if fresh.is_empty() {
                return;
            }
            let ids: HashSet<EventId> = fresh.iter().map(|(id, _)| *id).collect();
            for (i, row) in r.rows.iter().enumerate() {
                if ids.contains(&row.target()) {
                    changed.push(i as i32);
                }
            }
            r.stats.extend(fresh);
        }
        let mut roles = QVector::<i32>::default();
        roles.append(ROLE_STATS);
        for i in changed {
            let idx = self.index(i, 0, &QModelIndex::default());
            self.as_mut().data_changed(&idx, &idx, &roles);
        }
    }

    pub fn index_of(&self, id: &QString) -> i32 {
        let id = id.to_string();
        self.rows.iter().position(|r| r.target().to_hex() == id).map(|i| i as i32).unwrap_or(-1)
    }

    pub fn open(mut self: Pin<&mut Self>, feed: &QString) {
        if self.started {
            return;
        }
        let feed_key = feed.to_string();
        let (pinned, feed_key) = nm_core::decks::split_account(&feed_key);
        let Some(kind) = FeedKind::parse(feed_key) else {
            return self.set_status(false, "Unknown feed");
        };
        let Some(core) = app::core() else { return self.set_status(false, "Nevermore couldn't start") };
        {
            let mut r = self.as_mut().rust_mut();
            r.started = true;
            r.ascending = kind.ascending();
            if kind == FeedKind::Notifications {
                let offset = cxx_qt_lib::QDateTime::current_date_time().offset_from_utc() as i64;
                r.notices = Some(nm_view::notices::Notices::new(offset));
            }
        }
        let (older_tx, older_rx) = tokio::sync::mpsc::unbounded_channel::<Timestamp>();
        self.as_mut().rust_mut().older_tx = Some(older_tx);
        let (stats_tx, stats_rx) = tokio::sync::mpsc::unbounded_channel();
        self.as_mut().rust_mut().stats_tx = Some(stats_tx);

        let sink = QtSink(self.qt_thread());
        app::spawn(nm_view::column::stats(core.clone(), sink.clone(), stats_rx));
        app::spawn(nm_view::column::feed(core, kind, pinned, sink, older_rx));
    }

    pub fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(r) = self.rows.get(index.row() as usize) else { return QVariant::default() };
        let s = |v: &str| QVariant::from(&QString::from(v));
        match role {
            // Actions apply to the original for reposts. A deleted note's
            // placeholder has nothing to open or act on.
            ROLE_ID if r.action == crate::rows::DELETED => s(""),
            ROLE_ID => s(&r.target().to_hex()),
            ROLE_AUTHOR => s(&self.names.get(&r.author).cloned().unwrap_or_else(|| short_npub(&r.author))),
            ROLE_CONTENT => s(&r.text),
            ROLE_AGE => s(&age(r.posted_at, Timestamp::now())),
            ROLE_ACTION => s(&r.action),
            ROLE_HTML => match &r.content {
                Some(c) => s(&crate::content::to_styled(
                    &c.segs,
                    |pk| self.names.get(pk).cloned(),
                    self.trusted.contains(&r.author),
                )),
                // Kinds with a card show it instead.
                None if !r.card.is_empty() => s(""),
                None => s(&crate::content::escape(&r.text).replace('\n', "<br>")),
            },
            ROLE_IMAGES => {
                let mut list = cxx_qt_lib::QStringList::default();
                for url in r.content.iter().flat_map(|c| c.images.iter()).chain(r.media.0.iter()) {
                    list.append(QString::from(url.as_str()));
                }
                QVariant::from(&list)
            }
            ROLE_AUTOLOAD => QVariant::from(&self.trusted.contains(&r.author)),
            ROLE_PUBKEY => s(&r.author.to_hex()),
            ROLE_HIDDEN => s(r.hidden.as_deref().unwrap_or("")),
            ROLE_LINK => s(&r.content.as_ref().and_then(crate::content::card_link).unwrap_or_default()),
            ROLE_INVOICES => {
                let mut list = cxx_qt_lib::QStringList::default();
                for inv in r.content.iter().flat_map(|c| c.invoices.iter()) {
                    list.append(QString::from(inv.as_str()));
                }
                QVariant::from(&list)
            }
            ROLE_VIDEOS => {
                let mut list = cxx_qt_lib::QStringList::default();
                for url in r.content.iter().flat_map(|c| c.videos.iter()).chain(r.media.1.iter()) {
                    list.append(QString::from(url.as_str()));
                }
                QVariant::from(&list)
            }
            ROLE_VIDEO_SHAPES => {
                let videos = r.content.iter().flat_map(|c| c.videos.iter()).chain(r.media.1.iter());
                let shapes: Vec<String> = videos
                    .map(|url| r.shapes.iter().find(|(u, _)| u == url).map_or(0.0, |(_, shape)| *shape).to_string())
                    .collect();
                s(&shapes.join(","))
            }
            ROLE_POW => QVariant::from(&(r.pow as i32)),
            ROLE_SHAPE => s(self.shapes.get(&r.author).map(String::as_str).unwrap_or("")),
            ROLE_AVATAR => s(self.pictures.get(&r.author).map(String::as_str).unwrap_or("")),
            ROLE_REPOSTED_BY => match &r.reposted_by {
                Some(pk) => s(&self.names.get(pk).cloned().unwrap_or_else(|| short_npub(pk))),
                None => s(""),
            },
            ROLE_REPLY_TO => match &r.reply_to {
                Some(pk) => s(&self.names.get(pk).cloned().unwrap_or_else(|| short_npub(pk))),
                None => s(""),
            },
            ROLE_KIND => QVariant::from(&(r.kind as i32)),
            ROLE_CARD => s(&r.card),
            ROLE_STATS => s(self.stats.get(&r.target()).map(String::as_str).unwrap_or("")),
            ROLE_REACTION_IMAGE => s(r.reaction_image.as_deref().unwrap_or("")),
            ROLE_CONTEXT => match &r.context {
                Some(c) => {
                    let v = match &c.found {
                        Some((pk, text)) => serde_json::json!({
                            "id": c.id.to_hex(),
                            "author": self.names.get(pk).cloned().unwrap_or_else(|| short_npub(pk)),
                            "pubkey": pk.to_hex(),
                            "text": crate::content::to_plain(text, |k| self.names.get(k).cloned(), 280),
                        }),
                        None => serde_json::json!({ "id": c.id.to_hex(), "author": "", "pubkey": "", "text": "" }),
                    };
                    s(&v.to_string())
                }
                None => s(""),
            },
            ROLE_ROW_KEY => s(&r.id.to_hex()),
            ROLE_GROUP => match &r.group {
                Some(g) => s(&self.group_json(g, SHOWN_FACES).to_string()),
                None => s(""),
            },
            ROLE_ARTICLES if r.articles.is_empty() => s("[]"),
            ROLE_ARTICLES => {
                let name = |pk: &PublicKey| self.names.get(pk).cloned().unwrap_or_else(|| short_npub(pk));
                let list: Vec<serde_json::Value> = r
                    .linked(name, |pk| self.trusted.contains(pk))
                    .into_iter()
                    .map(|a| {
                        serde_json::json!({
                            "at": a.at, "pubkey": a.pubkey, "author": a.author, "title": a.title,
                            "summary": a.summary, "image": a.image, "load": a.load,
                        })
                    })
                    .collect();
                s(&serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()))
            }
            ROLE_QUOTES => {
                let list: Vec<serde_json::Value> = r
                    .quoted
                    .iter()
                    .map(|(id, q)| match q {
                        Some((pk, text)) => serde_json::json!({
                            "id": id.to_hex(),
                            "author": self.names.get(pk).cloned().unwrap_or_else(|| short_npub(pk)),
                            "pubkey": pk.to_hex(),
                            "text": crate::content::to_plain(text, |k| self.names.get(k).cloned(), 280),
                        }),
                        None => serde_json::json!({ "id": id.to_hex(), "author": "", "pubkey": "", "text": "" }),
                    })
                    .collect();
                s(&serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()))
            }
            _ => QVariant::default(),
        }
    }

    pub fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        roles.insert(ROLE_ID, QByteArray::from("eventId"));
        roles.insert(ROLE_STATS, QByteArray::from("stats"));
        roles.insert(ROLE_REACTION_IMAGE, QByteArray::from("reactionImage"));
        roles.insert(ROLE_AUTHOR, QByteArray::from("author"));
        roles.insert(ROLE_CONTENT, QByteArray::from("content"));
        roles.insert(ROLE_AGE, QByteArray::from("age"));
        roles.insert(ROLE_ACTION, QByteArray::from("action"));
        roles.insert(ROLE_HTML, QByteArray::from("html"));
        roles.insert(ROLE_IMAGES, QByteArray::from("images"));
        roles.insert(ROLE_AUTOLOAD, QByteArray::from("autoload"));
        roles.insert(ROLE_PUBKEY, QByteArray::from("pubkey"));
        roles.insert(ROLE_HIDDEN, QByteArray::from("hidden"));
        roles.insert(ROLE_QUOTES, QByteArray::from("quotes"));
        roles.insert(ROLE_ARTICLES, QByteArray::from("articles"));
        roles.insert(ROLE_REPLY_TO, QByteArray::from("replyTo"));
        roles.insert(ROLE_AVATAR, QByteArray::from("avatar"));
        roles.insert(ROLE_VIDEOS, QByteArray::from("videos"));
        roles.insert(ROLE_VIDEO_SHAPES, QByteArray::from("videoShapes"));
        roles.insert(ROLE_LINK, QByteArray::from("link"));
        roles.insert(ROLE_CONTEXT, QByteArray::from("context"));
        roles.insert(ROLE_KIND, QByteArray::from("kind"));
        roles.insert(ROLE_CARD, QByteArray::from("card"));
        roles.insert(ROLE_POW, QByteArray::from("pow"));
        roles.insert(ROLE_SHAPE, QByteArray::from("shape"));
        roles.insert(ROLE_REPOSTED_BY, QByteArray::from("repostedBy"));
        roles.insert(ROLE_INVOICES, QByteArray::from("invoices"));
        roles.insert(ROLE_ROW_KEY, QByteArray::from("rowKey"));
        roles.insert(ROLE_GROUP, QByteArray::from("group"));
        roles
    }

    pub fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rows.len() as i32
    }
}

/// The column's task reaches the model through the Qt event loop.
#[derive(Clone)]
struct QtSink(cxx_qt::CxxQtThread<qobject::Timeline>);

impl nm_view::column::Sink for QtSink {
    fn send(&self, batch: Vec<Update>) -> bool {
        self.0
            .queue(move |mut this| {
                this.as_mut().take_batch(batch);
            })
            .is_ok()
    }
}

/// Faces on a card before it's opened up.
const SHOWN_FACES: usize = 8;
/// People listed in one that is (a note can have thousands of likes).
const LISTED: usize = 300;

impl qobject::Timeline {
    /// Notifications go through the grouping first.
    fn take_batch(mut self: Pin<&mut Self>, batch: Vec<Update>) {
        for update in batch {
            if let Update::Seen { me, .. } = &update {
                self.as_mut().rust_mut().account = Some(*me);
            }
            let grouped = match self.as_mut().rust_mut().notices.as_mut() {
                Some(n) => n.apply(update),
                None => vec![update],
            };
            for u in grouped {
                self.as_mut().apply(u);
            }
        }
        self.notices_moved();
    }

    /// Counts and the line between new and old, when they changed.
    fn notices_moved(mut self: Pin<&mut Self>) {
        let (counts, divider) = {
            let mut r = self.as_mut().rust_mut();
            let Some(n) = r.notices.as_mut() else { return };
            let c = n.counts();
            let counts = serde_json::json!({
                "filter": n.filter().key(),
                "replies": c.replies, "mentions": c.mentions, "reactions": c.reactions,
                "zaps": c.zaps, "sats": c.sats, "tagged": c.tagged,
            });
            (counts.to_string(), n.divider().map(|id| id.to_hex()).unwrap_or_default())
        };
        let (counts, divider) = (QString::from(&counts), QString::from(&divider));
        if counts != self.notice_counts || divider != self.divider {
            let mut r = self.as_mut().rust_mut();
            r.notice_counts = counts;
            r.divider = divider;
            self.notices_changed();
        }
    }

    pub fn filter_notices(mut self: Pin<&mut Self>, key: &QString) {
        let filter = nm_view::notices::Filter::parse(&key.to_string());
        let updates = match self.as_mut().rust_mut().notices.as_mut() {
            Some(n) => n.set_filter(filter),
            None => return,
        };
        for u in updates {
            self.as_mut().apply(u);
        }
        self.notices_moved();
    }

    pub fn looked(mut self: Pin<&mut Self>) {
        let now = Timestamp::now();
        if let Some(n) = self.as_mut().rust_mut().notices.as_mut() {
            n.looked(now);
        }
        let (Some(core), Some(me)) = (app::core(), self.account) else { return };
        app::spawn(async move { core.mark_notices_seen(&me, now).await });
        self.notices_moved();
    }

    pub fn group_people(&self, key: &QString) -> QString {
        let key = key.to_string();
        let group = self.rows.iter().find(|r| r.id.to_hex() == key).and_then(|r| r.group.as_ref());
        QString::from(&group.map(|g| self.group_json(g, LISTED).to_string()).unwrap_or_default())
    }

    /// A card for QML: {who, did, sats, faces: [[face, image, n]], count,
    /// people: [{pubkey, name, avatar, shape, load, face, image, reposted, sats, words, age}]}.
    /// `people` has everyone once, then, opened up, everything they did.
    fn group_json(&self, g: &nm_view::notices::Group, most: usize) -> serde_json::Value {
        use nm_view::notices::Did;
        let name = |pk: &PublicKey| self.names.get(pk).cloned().unwrap_or_else(|| short_npub(pk));
        let h = g.headline(name);
        let now = Timestamp::now();
        let mut once = HashSet::new();
        let people: Vec<serde_json::Value> = g
            .doings
            .iter()
            .filter(|d| most > SHOWN_FACES || once.insert(d.who))
            .take(most)
            .map(|d| {
                let (face, image, sats, words) = match &d.did {
                    Did::Reacted { face, image } => (face.as_str(), image.as_deref().unwrap_or(""), 0, ""),
                    Did::Reposted => ("", "", 0, ""),
                    Did::Zapped { sats, words } => ("", "", *sats, words.as_str()),
                };
                serde_json::json!({
                    "pubkey": d.who.to_hex(), "name": name(&d.who),
                    "avatar": self.pictures.get(&d.who).map(String::as_str).unwrap_or(""),
                    "shape": self.shapes.get(&d.who).map(String::as_str).unwrap_or(""),
                    "load": self.trusted.contains(&d.who),
                    "face": face, "image": image, "sats": sats, "words": words,
                    "reposted": d.did == Did::Reposted, "zapped": matches!(d.did, Did::Zapped { .. }),
                    "age": age(d.at, now),
                })
            })
            .collect();
        serde_json::json!({
            "who": h.who, "did": h.did, "sats": h.sats, "faces": h.faces,
            "count": g.doings.len(), "everyone": g.people().len(), "people": people,
        })
    }

    /// Rows that changed: in place, or moved if their time did.
    fn replace(mut self: Pin<&mut Self>, rows: Vec<Row>) {
        let mut moved = Vec::new();
        for row in rows {
            match self.rows.iter().position(|r| r.id == row.id) {
                Some(i) if self.rows[i].created_at == row.created_at => {
                    self.as_mut().rust_mut().rows[i] = row;
                    let idx = self.index(i as i32, 0, &QModelIndex::default());
                    self.as_mut().data_changed(&idx, &idx, &Default::default());
                }
                _ => moved.push(row),
            }
        }
        self.as_mut().remove_rows(&moved.iter().map(|r| r.id).collect());
        self.merge(moved);
    }

    fn apply(mut self: Pin<&mut Self>, update: Update) {
        match update {
            Update::Seen { .. } => {}
            Update::Replace(rows) => self.replace(rows),
            Update::OlderEnd { done } => {
                let mut r = self.as_mut().rust_mut();
                r.older_busy = false;
                r.older_done = done;
            }
            Update::Restart => self.restart(),
            Update::Status { loading, text } => self.set_status(loading, &text),
            Update::Trusted(trusted) => self.set_trusted(trusted),
            Update::Names(who) => self.names(who),
            Update::Rows(rows) => {
                self.merge(rows);
            }
            Update::Older(rows) => self.older_arrived(rows),
            Update::Remove(ids) => self.remove_rows(&ids),
            Update::Rejudge(verdicts) => self.rejudge(verdicts),
            Update::Deleted { gone, keep_through } => self.drop_deleted(&gone, keep_through),
            Update::Quotes(found) => self.fill(|row| row.fill_quotes(&found)),
            Update::Articles(found) => self.fill(|row| row.fill_articles(&found)),
            Update::Reposts(originals) => self.fill_reposts(originals),
            Update::Stats(counts) => {
                self.set_stats(counts.iter().map(|(id, e)| (*id, stats_json(e))).collect());
            }
        }
    }
}

/// The counts as QML reads them.
fn stats_json(e: &nm_core::Engagement) -> String {
    serde_json::json!({
        "replies": e.replies,
        "reposts": e.reposts,
        "reactions": e.reactions,
        "zaps": e.zap_sats,
        "top": e.top.iter().map(|(f, n)| serde_json::json!([f, n])).collect::<Vec<_>>(),
        "images": e.images.iter().map(|(f, (url, trusted))| (f.clone(), serde_json::json!({ "url": url, "trusted": trusted })))
            .collect::<serde_json::Map<_, _>>(),
        "mine": e.mine.as_ref().map(|(f, _)| f.as_str()).unwrap_or(""),
        "mineId": e.mine.as_ref().map(|(_, id)| id.to_hex()).unwrap_or_default(),
        "reposted": e.reposted,
    })
    .to_string()
}
