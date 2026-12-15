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
        type Timeline = super::TimelineRust;

        #[qsignal]
        #[cxx_name = "statusChanged"]
        fn status_changed(self: Pin<&mut Timeline>);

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
use nm_core::nostr_sdk::prelude::*;
use nm_core::{CoreEvent, FeedKind, display_name};
use tokio::sync::broadcast::error::RecvError;

use crate::app;
use crate::rows::{Row, age, row, short_npub};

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
/// Rows per page when scrolling back.
const OLDER_PAGE: usize = 200;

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
        let (Some(tx), Some(oldest)) = (self.older_tx.clone(), self.rows.iter().map(|r| r.created_at).min()) else {
            return;
        };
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
            .filter(|(_, r)| trusted.contains(&r.author) != self.trusted.contains(&r.author))
            .map(|(i, _)| i as i32)
            .collect();
        self.as_mut().rust_mut().trusted = trusted;
        let mut roles = QVector::<i32>::default();
        roles.append(ROLE_AUTOLOAD);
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
                if row.reposted_by.is_some()
                    && row.content.is_none()
                    && let Some(o) = row.subject.and_then(|s| originals.get(&s))
                {
                    let mut filled = crate::rows::row(o);
                    filled.id = row.id;
                    filled.created_at = row.created_at;
                    filled.reposted_by = row.reposted_by;
                    filled.subject = Some(o.id);
                    filled.hidden = row.hidden.clone();
                    *row = filled;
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

    /// Quoted notes arrived: fill them into the rows that quote them.
    fn quotes(mut self: Pin<&mut Self>, found: HashMap<EventId, (PublicKey, String)>) {
        if found.is_empty() {
            return;
        }
        let mut touched = Vec::new();
        {
            let mut r = self.as_mut().rust_mut();
            for (i, row) in r.rows.iter_mut().enumerate() {
                let mut hit = false;
                for (id, q) in row.quoted.iter_mut() {
                    if q.is_none()
                        && let Some(v) = found.get(id)
                    {
                        *q = Some(v.clone());
                        hit = true;
                    }
                }
                if let Some(c) = row.context.as_mut()
                    && c.found.is_none()
                    && let Some(v) = found.get(&c.id)
                {
                    c.found = Some(v.clone());
                    hit = true;
                }
                if hit {
                    touched.push(i as i32);
                }
            }
        }
        let mut roles = QVector::<i32>::default();
        roles.append(ROLE_QUOTES);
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
                    // (Only a context by one of these people: "any context"
                    // made every row of Notifications redraw for each
                    // profile that arrived, whoever's it was.)
                    || r.context.as_ref().is_some_and(|c| c.found.as_ref().is_some_and(|(pk, _)| who.contains_key(pk)))
                    || r.reply_to.is_some_and(|pk| names.contains_key(&pk))
            })
            .map(|(i, _)| i as i32)
            .collect();
        self.as_mut().rust_mut().names.extend(names);
        let mut roles = QVector::<i32>::default();
        roles.append(ROLE_AUTHOR);
        roles.append(ROLE_HTML);
        roles.append(ROLE_QUOTES);
        roles.append(ROLE_CONTEXT);
        roles.append(ROLE_REPLY_TO);
        roles.append(ROLE_AVATAR);
        roles.append(ROLE_REPOSTED_BY);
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
        }
        let (older_tx, mut older_rx) = tokio::sync::mpsc::unbounded_channel::<Timestamp>();
        self.as_mut().rust_mut().older_tx = Some(older_tx);
        let qt = self.qt_thread();
        let (stats_tx, stats_rx) = tokio::sync::mpsc::unbounded_channel();
        self.as_mut().rust_mut().stats_tx = Some(stats_tx);
        app::spawn(stats_task(core.clone(), qt.clone(), stats_rx));

        app::spawn(async move {
            let mut events = core.subscribe();
            // Wait until an account is signed in.
            while core.account().await.is_none() {
                match events.recv().await {
                    Ok(_) | Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return,
                }
            }
            let _ = qt.queue(|this| this.set_status(true, "Loading"));
            let feed = match core.open_feed_as(kind.clone(), pinned).await {
                Ok(f) => f,
                Err(e) => {
                    let msg = e.to_string();
                    let _ = qt.queue(move |this| this.set_status(false, &msg));
                    return;
                }
            };

            // Paint from the store right away: the first screenful, then the
            // rest of the page. Profiles stored from here on reach the live
            // loop below (it subscribed before this read), so names fill in
            // as they land.
            let mut page = core.feed_page(&feed, None, 300).await;
            let rest = page.split_off(page.len().min(FIRST_PAINT));
            let mut trusted: HashSet<PublicKey> = HashSet::new();
            // A pinned column trusts what that account follows.
            if let Some(me) = pinned.or(core.account().await) {
                trusted.extend(core.follows(&me).await);
                trusted.insert(me);
            }
            let first = judged_rows(&core, &kind, &page).await;
            // What's shown (and what rows are about), to look up deletions
            // of, and to drop when they're deleted.
            let mut shown: HashSet<EventId> = HashSet::new();
            let mut lookups: Vec<EventId> = Vec::new();
            // Watched for deletions while this column is open (the core
            // asks relays once for every open column together).
            let mut watched = Watched { core: core.clone(), ids: Vec::new() };
            track(&first, &mut shown, &mut lookups);
            let empty = first.is_empty();
            let (first, names, wants) = paint_prep(&core, first).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().trusted = trusted;
                this.as_mut().names(names);
                this.as_mut().merge(first);
                this.set_status(empty, if empty { "Looking on your relays…" } else { "" });
            });
            resolve_quotes(&core, &qt, wants);
            // Threads: the note that was opened, and a placeholder for what it
            // answers if its author deleted it.
            let focus_at: Option<Timestamp> = match &kind {
                FeedKind::Thread(focus) => core.event(focus).await.map(|e| e.created_at),
                _ => None,
            };
            // The people a thread's notes name (p tags): a deletion of a
            // missing note by one of them is its author's.
            let mut thread_people: HashSet<PublicKey> = HashSet::new();
            let mut thread_earliest = Timestamp::now();
            if let FeedKind::Thread(_) = &kind {
                for e in page.iter().chain(rest.iter()) {
                    thread_people.insert(e.pubkey);
                    thread_people.extend(e.tags.public_keys());
                    thread_earliest = thread_earliest.min(e.created_at);
                }
                let placeholders = deleted_ancestors(&core, &feed, thread_earliest, &thread_people).await;
                if !placeholders.is_empty() {
                    let _ = qt.queue(move |mut this| {
                        this.as_mut().merge(placeholders);
                    });
                }
                // Notes up the thread that couldn't be found: were they deleted?
                for id in thread_ids(&feed) {
                    if core.event(&id).await.is_none() && shown.insert(id) {
                        lookups.push(id);
                    }
                }
            }
            if !rest.is_empty() {
                let rows = judged_rows(&core, &kind, &rest).await;
                track(&rows, &mut shown, &mut lookups);
                let (rows, names, wants) = paint_prep(&core, rows).await;
                let _ = qt.queue(move |mut this| {
                    this.as_mut().names(names);
                    this.as_mut().merge(rows);
                });
                resolve_quotes(&core, &qt, wants);
            }
            // Were any of these deleted? (Like Amethyst: asked by the ids
            // shown, not by every author's deletions.)
            watched.add(std::mem::take(&mut lookups));
            // Trust changes come in bursts while the graph builds: re-judge
            // at most every couple of seconds.
            let mut trust_due: Option<tokio::time::Instant> = None;
            let mut last_rejudge: Option<tokio::time::Instant> = None;

            // Then follow new events.
            loop {
                let mut rejudge_now = false;
                let next = tokio::select! {
                    Some(until) = older_rx.recv() => Err(until),
                    ev = events.recv() => Ok(ev),
                    _ = async { tokio::time::sleep_until(trust_due.expect("guarded")).await }, if trust_due.is_some() => {
                        trust_due = None;
                        rejudge_now = true;
                        Ok(Ok(CoreEvent::TrustUpdated))
                    }
                };
                let ev = match next {
                    Ok(ev) => ev,
                    // Scrolling back: the store first, then relays if it's thin.
                    Err(until) => {
                        let mut page = core.feed_page(&feed, Some(until), OLDER_PAGE).await;
                        if page.len() < OLDER_PAGE / 4 {
                            core.fetch_older(&feed, until).await;
                            page = core.feed_page(&feed, Some(until), OLDER_PAGE).await;
                        }
                        let rows = judged_rows(&core, &kind, &page).await;
                        track(&rows, &mut shown, &mut lookups);
                        watched.add(std::mem::take(&mut lookups));
                        let wants = quote_wants(&rows);
                        let authors: Vec<PublicKey> =
                            rows.iter().map(|r| r.author).collect::<HashSet<_>>().into_iter().collect();
                        let names = names_for(&core.profiles(&authors).await);
                        core.fetch_missing_profiles(authors);
                        if qt
                            .queue(move |mut this| {
                                this.as_mut().names(names);
                                this.older_arrived(rows);
                            })
                            .is_err()
                        {
                            break;
                        }
                        resolve_quotes(&core, &qt, wants);
                        continue;
                    }
                };
                let batch = match ev {
                    Ok(CoreEvent::Stored(batch)) => batch,
                    Ok(CoreEvent::TrustUpdated) if !rejudge_now => {
                        if trust_due.is_none() {
                            // Soon; but while the graph keeps moving, not
                            // again right after the last time.
                            let soon = tokio::time::Instant::now() + TRUST_COALESCE;
                            trust_due = Some(last_rejudge.map_or(soon, |at| soon.max(at + TRUST_REST)));
                        }
                        continue;
                    }
                    Ok(CoreEvent::TrustUpdated) => {
                        let page = core.feed_page(&feed, None, 300).await;
                        let mutes = core.mutes().await;
                        let removed: HashSet<EventId> = page.iter().filter(|e| mutes.hides(e)).map(|e| e.id).collect();
                        let verdicts = verdicts(&core, &kind, &mutes, &page).await;
                        last_rejudge = Some(tokio::time::Instant::now());
                        let mut trusted: HashSet<PublicKey> = HashSet::new();
                        if let Some(me) = core.account().await {
                            trusted.extend(core.follows(&me).await);
                            trusted.insert(me);
                        }
                        if qt
                            .queue(move |mut this| {
                                this.as_mut().set_trusted(trusted);
                                this.as_mut().remove_rows(&removed);
                                this.rejudge(verdicts)
                            })
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                    // The semantic model arrived: rows that aren't on topic go.
                    // The semantic model arrived, or the local LLM judged
                    // notes: rows that don't fit go.
                    Ok(CoreEvent::SemanticReady) => {
                        if !feed.wants_local_models() {
                            continue;
                        }
                        let mut removed: HashSet<EventId> = HashSet::new();
                        for f in &feed.filters {
                            if let Ok(evs) = core.store().query(f.clone().limit(1000)).await {
                                removed.extend(
                                    evs.into_iter()
                                        .filter(|e| !feed.passes_semantic(e) || !feed.passes_rule(e))
                                        .map(|e| e.id),
                                );
                            }
                        }
                        if qt.queue(move |mut this| this.as_mut().remove_rows(&removed)).is_err() {
                            break;
                        }
                        continue;
                    }
                    Ok(CoreEvent::SignedOut) | Err(RecvError::Closed) => break,
                    // Fell behind (a burst of events): everything is in the
                    // store, so pick up the newest page from there.
                    Err(RecvError::Lagged(n)) => {
                        tracing::debug!("{kind:?}: skipped {n} updates; reloading from the store");
                        core.feed_page(&feed, None, 100).await
                    }
                    Ok(_) => continue,
                };
                // Deletions: drop what their authors deleted.
                let deletions: Vec<&Event> = batch.iter().filter(|e| e.kind == Kind::EventDeletion).collect();
                if !deletions.is_empty() {
                    if focus_at.is_some() {
                        let placeholders = deleted_ancestors(&core, &feed, thread_earliest, &thread_people).await;
                        if !placeholders.is_empty()
                            && qt
                                .queue(move |mut this| {
                                    this.as_mut().merge(placeholders);
                                })
                                .is_err()
                        {
                            break;
                        }
                    }
                    let gone = deleted_among(&core, &deletions, &shown).await;
                    if !gone.is_empty() {
                        shown.retain(|id| !gone.contains(id));
                        if qt.queue(move |mut this| this.as_mut().drop_deleted(&gone, focus_at)).is_err() {
                            break;
                        }
                    }
                }
                let profiles: Vec<Event> = batch.iter().filter(|e| e.kind == Kind::Metadata).cloned().collect();
                let matching: Vec<Event> = batch.iter().filter(|e| feed.matches(e)).cloned().collect();
                let fresh: Vec<Row> = judged_rows(&core, &kind, &matching).await;
                if !fresh.is_empty() {
                    track(&fresh, &mut shown, &mut lookups);
                    watched.add(std::mem::take(&mut lookups));
                }
                let wants = quote_wants(&fresh);
                let new_authors: Vec<PublicKey> = fresh
                    .iter()
                    .flat_map(|r| {
                        std::iter::once(r.author)
                            .chain(r.reply_to)
                            .chain(r.content.iter().flat_map(|c| c.mentions.iter().copied()))
                    })
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .collect();
                // Names for new authors: from the store if we have their
                // profile, otherwise fetched (and announced when they land).
                let mut names = names_for(&profiles);
                if !new_authors.is_empty() {
                    names.extend(names_for(&core.profiles(&new_authors).await));
                    core.fetch_missing_profiles(new_authors);
                }
                if fresh.is_empty() && names.is_empty() {
                    continue;
                }
                if qt
                    .queue(move |mut this| {
                        if !names.is_empty() {
                            this.as_mut().names(names);
                        }
                        if !fresh.is_empty() {
                            this.as_mut().merge(fresh);
                            this.set_status(false, "");
                        }
                    })
                    .is_err()
                {
                    break; // the column was closed
                }
                resolve_quotes(&core, &qt, wants);
            }
            core.close_feed(&feed).await;
        });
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
            ROLE_LINK => {
                s(&r.content.as_ref().and_then(|c| crate::content::links(c).into_iter().next()).unwrap_or_default())
            }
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
        roles.insert(ROLE_REPLY_TO, QByteArray::from("replyTo"));
        roles.insert(ROLE_AVATAR, QByteArray::from("avatar"));
        roles.insert(ROLE_VIDEOS, QByteArray::from("videos"));
        roles.insert(ROLE_LINK, QByteArray::from("link"));
        roles.insert(ROLE_CONTEXT, QByteArray::from("context"));
        roles.insert(ROLE_KIND, QByteArray::from("kind"));
        roles.insert(ROLE_CARD, QByteArray::from("card"));
        roles.insert(ROLE_POW, QByteArray::from("pow"));
        roles.insert(ROLE_SHAPE, QByteArray::from("shape"));
        roles.insert(ROLE_REPOSTED_BY, QByteArray::from("repostedBy"));
        roles.insert(ROLE_INVOICES, QByteArray::from("invoices"));
        roles
    }

    pub fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rows.len() as i32
    }
}

/// Rows for events, judged by the trust layer for this column. Muted authors
/// are dropped; collapsed ones carry their reason.
async fn judged_rows(core: &std::sync::Arc<nm_core::Core>, kind: &FeedKind, events: &[Event]) -> Vec<Row> {
    let policy = kind.policy();
    // Filters that need counts or trust, and the rank for sorted columns.
    let ranks = match kind {
        FeedKind::Spec(spec) => Some(core.arrange(spec, events).await),
        _ => None,
    };
    let mutes = core.mutes().await;
    let mut out = Vec::with_capacity(events.len());
    for e in events {
        let rank = match &ranks {
            Some(ranks) => match ranks.get(&e.id) {
                Some(rank) => *rank,
                None => continue,
            },
            None => 0,
        };
        // For replies, when the parent was posted (instant-reply check).
        let parent_at = if policy.min_rank > 0 {
            match nm_core::reply_parents(e).last() {
                Some(p) => core.event(p).await.map(|p| p.created_at),
                None => None,
            }
        } else {
            None
        };
        // Reposts show the original; muting either the reposter or the
        // original's author hides it.
        let original =
            if matches!(e.kind, Kind::Repost | Kind::GenericRepost) { crate::rows::embedded_original(e) } else { None };
        let Some(hidden) = verdict_for(core, policy, &mutes, e, original.as_ref(), parent_at).await else { continue };
        let mut r = if matches!(e.kind, Kind::Repost | Kind::GenericRepost) {
            crate::rows::repost_row(e, original.as_ref())
        } else {
            row(e)
        };
        r.rank = rank;
        r.hidden = hidden;
        out.push(r);
    }
    out
}

/// Whether a note is shown in a column: `None` it isn't; `Some(reason)` it
/// is, collapsed behind a reason if there is one. `original`: the note a
/// repost carries.
async fn verdict_for(
    core: &std::sync::Arc<nm_core::Core>,
    policy: nm_core::nm_trust::verdict::Policy,
    mutes: &nm_core::Mutes,
    e: &Event,
    original: Option<&Event>,
    parent_at: Option<Timestamp>,
) -> Option<Option<String>> {
    use nm_core::nm_trust::verdict::Verdict;
    if original.is_some_and(|o| mutes.hides(o)) {
        return None;
    }
    let mut hidden = match core.judge(original.unwrap_or(e), policy, parent_at).await {
        Verdict::Hide => return None,
        Verdict::Show => None,
        Verdict::Collapse(reason) => Some(reason.describe()),
    };
    if original.is_some() && core.judge(e, policy, None).await == Verdict::Hide {
        return None; // you muted the reposter
    }
    // Zap receipts: only genuine ones count (signed by the recipient's
    // wallet service, amount from the paid invoice).
    if e.kind == Kind::ZapReceipt
        && let Err(reason) = core.verify_zap(e).await
    {
        hidden = Some(format!("Unverified zap: {reason}"));
    }
    Some(hidden)
}

/// The verdicts alone, for rows already on screen (trust changed). Unlike
/// `judged_rows` this builds no rows and counts no engagement: a column
/// re-judges every time the trust graph moves, and that used to render
/// every note again just to read one field.
async fn verdicts(
    core: &std::sync::Arc<nm_core::Core>,
    kind: &FeedKind,
    mutes: &nm_core::Mutes,
    events: &[Event],
) -> HashMap<EventId, Option<String>> {
    let policy = kind.policy();
    let mut out = HashMap::with_capacity(events.len());
    for e in events {
        let parent_at = if policy.min_rank > 0 {
            match nm_core::reply_parents(e).last() {
                Some(p) => core.event(p).await.map(|p| p.created_at),
                None => None,
            }
        } else {
            None
        };
        let original =
            if matches!(e.kind, Kind::Repost | Kind::GenericRepost) { crate::rows::embedded_original(e) } else { None };
        if let Some(hidden) = verdict_for(core, policy, mutes, e, original.as_ref(), parent_at).await {
            out.insert(e.id, hidden);
        }
    }
    out
}

/// Quoted notes, reposted originals and what likes/replies are about, for
/// these rows. Take it before the rows are handed to the model, and pass it
/// to `resolve_quotes` only after queueing them: results applied before the
/// rows exist would find nothing to fill ("Loading the reposted note…").
struct QuoteWants {
    wanted: Vec<(EventId, Vec<RelayUrl>)>,
    originals: Vec<EventId>,
}

fn quote_wants(rows: &[Row]) -> QuoteWants {
    let mut wanted: Vec<(EventId, Vec<RelayUrl>)> =
        rows.iter().flat_map(|r| r.content.iter().flat_map(|c| c.quotes.iter().cloned())).collect();
    // Reposts whose original wasn't embedded.
    let originals: Vec<EventId> = rows
        .iter()
        .filter(|r| r.reposted_by.is_some() && r.content.is_none() && r.action.is_empty())
        .filter_map(|r| r.subject)
        .collect();
    wanted.extend(originals.iter().map(|id| (*id, Vec::new())));
    // What likes, zaps and replies are about.
    wanted.extend(rows.iter().filter_map(|r| r.context.as_ref()).map(|c| (c.id, c.relays.clone())));
    QuoteWants { wanted, originals }
}

/// Resolve what `quote_wants` found: from the store now, the rest fetched in
/// the background (using nevent relay hints) and applied when they land.
/// The events a column shows, watched for deletions for as long as the
/// column is open (dropped with its task).
struct Watched {
    core: std::sync::Arc<nm_core::Core>,
    ids: Vec<EventId>,
}

impl Watched {
    fn add(&mut self, ids: Vec<EventId>) {
        if !ids.is_empty() {
            self.core.watch_deletions(&ids);
            self.ids.extend(ids);
        }
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        self.core.unwatch_deletions(&self.ids);
    }
}

/// Note rows as shown: their ids and what they're about (a repost's
/// original, what a like or zap was for). New ones are queued for a
/// deletion lookup.
fn track(rows: &[Row], shown: &mut HashSet<EventId>, lookups: &mut Vec<EventId>) {
    for r in rows {
        let about = r.subject.into_iter().chain(r.context.as_ref().map(|c| c.id));
        for id in std::iter::once(r.id).chain(about) {
            if shown.insert(id) {
                lookups.push(id);
            }
        }
    }
}

/// Which shown events these deletions removed: gone from the store, and
/// deleted by their own author (the store checked).
async fn deleted_among(
    core: &std::sync::Arc<nm_core::Core>,
    deletions: &[&Event],
    shown: &HashSet<EventId>,
) -> HashSet<EventId> {
    // An address deletion names no ids: check everything shown (one
    // lookup for the lot; the store records which events it removed).
    let by_address = deletions.iter().any(|d| d.tags.coordinates().next().is_some());
    let candidates: Vec<EventId> = if by_address {
        shown.iter().copied().collect()
    } else {
        deletions.iter().flat_map(|d| d.tags.event_ids()).filter(|id| shown.contains(id)).collect()
    };
    if candidates.is_empty() {
        return HashSet::new();
    }
    core.store().verified_deleted(&candidates).await
}

/// The notes a thread asked for by id: the opened note and what it answers.
fn thread_ids(feed: &nm_core::Feed) -> Vec<EventId> {
    feed.filters.first().and_then(|f| f.ids.as_ref()).map(|s| s.iter().copied().collect()).unwrap_or_default()
}

/// A thread whose walk up stopped at a note its author deleted: a
/// placeholder for it at the top, so the replies under it make sense.
/// A missing note counts as deleted by its author if that deletion was
/// verified here, or (never seen here) the deleter is someone the thread's
/// notes name: a stranger's claim doesn't label a note deleted.
async fn deleted_ancestors(
    core: &std::sync::Arc<nm_core::Core>,
    feed: &nm_core::Feed,
    earliest: Timestamp,
    people: &HashSet<PublicKey>,
) -> Vec<Row> {
    let mut out = Vec::new();
    for id in thread_ids(feed) {
        if core.event(&id).await.is_some() {
            continue;
        }
        let deleters = core.store().deleters(&id).await.unwrap_or_default();
        let who = deleters
            .iter()
            .find(|(_, v)| *v)
            .or_else(|| deleters.iter().find(|(pk, _)| people.contains(pk)))
            .map(|(pk, _)| *pk);
        if let Some(author) = who {
            let at = Timestamp::from_secs(earliest.as_secs().saturating_sub(1));
            out.push(crate::rows::deleted_placeholder(id, author, at));
        }
    }
    out
}

fn resolve_quotes(
    core: &std::sync::Arc<nm_core::Core>,
    qt: &cxx_qt::CxxQtThread<qobject::Timeline>,
    wants: QuoteWants,
) {
    let QuoteWants { wanted, originals } = wants;
    if wanted.is_empty() {
        return;
    }
    let (core, qt) = (core.clone(), qt.clone());
    app::spawn(async move {
        let ids: Vec<EventId> = wanted.iter().map(|(id, _)| *id).collect();
        let hints: Vec<RelayUrl> = wanted.iter().flat_map(|(_, h)| h.iter().cloned()).collect();
        let events = core.fetch_by_ids(&ids, &hints).await;
        // Authors, and people mentioned in those notes (shown as @name).
        let mut authors: Vec<PublicKey> = events.iter().map(|e| e.pubkey).collect();
        authors.extend(events.iter().flat_map(|e| e.tags.public_keys()).take(200));
        authors.sort();
        authors.dedup();
        core.fetch_missing_profiles(authors.clone());
        let names = names_for(&core.profiles(&authors).await);
        let found: HashMap<EventId, (PublicKey, String)> =
            events.iter().map(|e| (e.id, crate::rows::quote_preview(e))).collect();
        let fetched_originals: HashMap<EventId, Event> =
            events.into_iter().filter(|e| originals.contains(&e.id)).map(|e| (e.id, e)).collect();
        let _ = qt.queue(move |mut this| {
            this.as_mut().names(names);
            this.as_mut().fill_reposts(fetched_originals);
            this.quotes(found);
        });
    });
}

/// Name, picture and avatar shape from a profile.
type Who = (Option<String>, Option<String>, Option<String>);

/// Rows painted before the rest of the first page is built.
const FIRST_PAINT: usize = 40;
/// Trust updates within this long are handled as one.
const TRUST_COALESCE: std::time::Duration = std::time::Duration::from_secs(2);
/// And at least this long between two re-judgings of one column.
const TRUST_REST: std::time::Duration = std::time::Duration::from_secs(6);

/// Quotes, names and missing profiles for rows about to be shown.
async fn paint_prep(
    core: &std::sync::Arc<nm_core::Core>,
    rows: Vec<Row>,
) -> (Vec<Row>, HashMap<PublicKey, Who>, QuoteWants) {
    let wants = quote_wants(&rows);
    let authors: Vec<PublicKey> = rows
        .iter()
        .flat_map(|r| {
            std::iter::once(r.author).chain(r.reply_to).chain(r.content.iter().flat_map(|c| c.mentions.iter().copied()))
        })
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let names = names_for(&core.profiles(&authors).await);
    core.fetch_missing_profiles(authors);
    (rows, names, wants)
}

fn names_for(profiles: &[Event]) -> HashMap<PublicKey, Who> {
    profiles
        .iter()
        .map(|p| {
            let picture = Metadata::from_json(&p.content)
                .ok()
                .and_then(|m| m.picture)
                .filter(|u| u.starts_with("https://") || u.starts_with("http://"));
            (p.pubkey, (display_name(p), picture, nm_core::avatar_shape(p)))
        })
        .filter(|(_, (n, pic, shape))| n.is_some() || pic.is_some() || shape.is_some())
        .collect()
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

/// Counts for notes as they come on screen: batched, from the store at once,
/// then from relays (at most every five minutes per note unless asked fresh).
async fn stats_task(
    core: std::sync::Arc<nm_core::Core>,
    qt: cxx_qt::CxxQtThread<qobject::Timeline>,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<(EventId, bool)>,
) {
    use std::time::{Duration, Instant};
    let mut fetched: HashMap<EventId, Instant> = HashMap::new();
    while let Some(first) = rx.recv().await {
        // Gather what scrolled into view together.
        tokio::time::sleep(Duration::from_millis(150)).await;
        let mut asked: HashMap<EventId, bool> = HashMap::from([first]);
        while let Ok((id, fresh)) = rx.try_recv() {
            *asked.entry(id).or_default() |= fresh;
        }
        let ids: Vec<EventId> = asked.keys().copied().collect();
        let send = |counts: HashMap<EventId, nm_core::Engagement>| {
            let json: HashMap<EventId, String> = counts.iter().map(|(id, e)| (*id, stats_json(e))).collect();
            qt.queue(move |this| this.set_stats(json)).is_ok()
        };
        if !send(core.engagement(&ids).await) {
            return;
        }
        let stale: Vec<EventId> = ids
            .into_iter()
            .filter(|id| asked[id] || fetched.get(id).is_none_or(|t| t.elapsed() > Duration::from_secs(300)))
            .collect();
        if stale.is_empty() {
            continue;
        }
        for chunk in stale.chunks(50) {
            core.fetch_engagement(chunk).await;
            for id in chunk {
                fetched.insert(*id, Instant::now());
            }
            if !send(core.engagement(chunk).await) {
                return;
            }
        }
    }
}
