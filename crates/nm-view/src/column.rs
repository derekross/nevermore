//! A column's life, the same for every app: open the feed, paint from the
//! store, follow new events, scroll back, re-judge when trust moves, drop
//! what's deleted. It runs as a task and reports what changed as
//! [`Update`]s; the app's list model applies them (the Qt model on the
//! desktop, [`crate::state::Rows`] on Android).

use std::collections::{HashMap, HashSet};

use nm_core::nostr_sdk::prelude::*;
use nm_core::{CoreEvent, FeedKind, display_name};
use tokio::sync::broadcast::error::RecvError;

use crate::rows::{self, Row, row};

/// Rows per page when scrolling back.
const OLDER_PAGE: usize = 200;

/// A change to a column. Updates sent together are applied together.
#[derive(Debug)]
pub enum Update {
    /// Empty it: the column starts over.
    Restart,
    Status {
        loading: bool,
        text: String,
    },
    /// Whose media loads automatically (follows and yourself).
    Trusted(HashSet<PublicKey>),
    /// Names, pictures and avatar shapes that arrived.
    Names(HashMap<PublicKey, Who>),
    /// Rows to merge in (new ones, or the first pages).
    Rows(Vec<Row>),
    /// The page asked for by scrolling back (empty: there's nothing older).
    Older(Vec<Row>),
    /// That page was the last (`done`), or there may be more: sent in place
    /// of `Older` where a page's rows aren't shown one for one.
    OlderEnd {
        done: bool,
    },
    /// Rows already shown that changed; one with a new time moves.
    Replace(Vec<Row>),
    /// Notifications: whose they are, and when they last looked.
    Seen {
        me: PublicKey,
        at: Timestamp,
    },
    /// Rows to drop (muted, or no longer fitting the column).
    Remove(HashSet<EventId>),
    /// New collapse reasons after the web of trust changed.
    Rejudge(HashMap<EventId, Option<String>>),
    /// Notes their authors deleted. In a thread, ones up to `keep_through`
    /// stay as a placeholder.
    Deleted {
        gone: HashSet<EventId>,
        keep_through: Option<Timestamp>,
    },
    /// Quoted notes and what rows are about, by id: (author, preview).
    Quotes(HashMap<EventId, (PublicKey, String)>),
    /// Linked articles' cards, by address.
    Articles(HashMap<Coordinate, String>),
    /// Originals of reposts that weren't embedded.
    Reposts(HashMap<EventId, Event>),
    /// Counts under notes.
    Stats(HashMap<EventId, nm_core::Engagement>),
}

/// Where a column's updates go. `send` returns false once the column is
/// closed, which ends its tasks.
pub trait Sink: Clone + Send + Sync + 'static {
    fn send(&self, batch: Vec<Update>) -> bool;
}

/// Run a column until it closes or the account signs out. `older` carries
/// "the page before this time" requests from scrolling back.
pub async fn feed<S: Sink>(
    core: std::sync::Arc<nm_core::Core>,
    kind: FeedKind,
    pinned: Option<PublicKey>,
    sink: S,
    mut older_rx: tokio::sync::mpsc::UnboundedReceiver<Timestamp>,
) {
    let mut events = core.subscribe();
    // Wait until an account is signed in.
    while core.account().await.is_none() {
        match events.recv().await {
            Ok(_) | Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        }
    }
    if !sink.send(vec![Update::Status { loading: true, text: "Loading".into() }]) {
        return;
    }
    // A conversation: what's here of it now, before looking for the rest.
    // (Finding the notes above it can take a while, if someone lost one.)
    if let FeedKind::Thread(id) = &kind {
        let stored = core.stored_thread(*id).await;
        let rows = judged_rows(&core, &kind, pinned, &stored).await;
        if !rows.is_empty() {
            let (rows, names, wants) = paint_prep(&core, rows).await;
            let trusted = core.media_trusted().await;
            if !sink.send(vec![Update::Trusted(trusted), Update::Names(names), Update::Rows(rows)]) {
                return;
            }
            resolve(&core, &sink, wants);
        }
    }
    // A column of people TrustR trusts starts over with each new ranking.
    while follow(&core, &kind, pinned, &sink, &mut older_rx, &mut events).await {}
}

/// Whether this column follows a TrustR ranking, and whose.
async fn ranked_for(core: &nm_core::Core, kind: &FeedKind, pinned: Option<PublicKey>) -> Option<PublicKey> {
    match kind {
        FeedKind::Spec(s) if s.uses_trustr() => match pinned {
            Some(pk) => Some(pk),
            None => core.account().await,
        },
        _ => None,
    }
}

/// Open the feed and follow it until the column closes. True: open it again
/// (the ranking it goes by changed).
async fn follow<S: Sink>(
    core: &std::sync::Arc<nm_core::Core>,
    kind: &FeedKind,
    pinned: Option<PublicKey>,
    sink: &S,
    older_rx: &mut tokio::sync::mpsc::UnboundedReceiver<Timestamp>,
    events: &mut tokio::sync::broadcast::Receiver<CoreEvent>,
) -> bool {
    let (core, kind, sink) = (core.clone(), kind.clone(), sink.clone());
    let ranked = ranked_for(&core, &kind, pinned).await;
    let ranking = match &ranked {
        Some(pk) => core.trustr_ranking_at(pk).await,
        None => None,
    };
    let feed = match core.open_feed_as(kind.clone(), pinned).await {
        Ok(f) => f,
        Err(e) => {
            let off = matches!(e, nm_core::CoreError::NoRanking);
            if matches!(e, nm_core::CoreError::RankingGone) {
                // Its relays may be back shortly.
                let said = sink.send(vec![Update::Status { loading: false, text: e.to_string() }]);
                tokio::time::sleep(RETRY).await;
                return said && sink.send(vec![Update::Status { loading: true, text: "Loading".into() }]);
            }
            if !sink.send(vec![Update::Status { loading: false, text: e.to_string() }]) || !off {
                return false;
            }
            // Until there's a ranking.
            loop {
                match events.recv().await {
                    Ok(CoreEvent::TrustrChanged) | Err(RecvError::Lagged(_)) => {
                        let Some(pk) = &ranked else { return false };
                        if core.trustr_ranking_at(pk).await.is_some() {
                            return sink.send(vec![Update::Status { loading: true, text: "Loading".into() }]);
                        }
                    }
                    Ok(CoreEvent::SignedOut) | Err(RecvError::Closed) => return false,
                    Ok(_) => {}
                }
            }
        }
    };

    if kind == FeedKind::Notifications
        && let Some(me) = match pinned {
            Some(pk) => Some(pk),
            None => core.account().await,
        }
    {
        sink.send(vec![Update::Seen { me, at: core.notices_seen(&me).await }]);
    }

    // Paint from the store right away: the first screenful, then the
    // rest of the page. Profiles stored from here on reach the live
    // loop below (it subscribed before this read), so names fill in
    // as they land.
    let mut page = core.feed_page(&feed, None, 300).await;
    let rest = page.split_off(page.len().min(FIRST_PAINT));
    // A pinned column trusts what that account follows.
    let trusted: HashSet<PublicKey> = match pinned {
        Some(account) => {
            let mut theirs: HashSet<PublicKey> = core.follows(&account).await.into_iter().collect();
            theirs.insert(account);
            theirs
        }
        None => core.media_trusted().await,
    };
    let first = judged_rows(&core, &kind, pinned, &page).await;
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
    sink.send(vec![
        Update::Trusted(trusted),
        Update::Names(names),
        Update::Rows(first),
        Update::Status { loading: empty, text: if empty { "Looking on your relays…" } else { "" }.into() },
    ]);
    resolve(&core, &sink, wants);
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
            sink.send(vec![Update::Rows(placeholders)]);
        }
        // Notes up the thread that couldn't be found: were they deleted?
        for id in thread_ids(&feed) {
            if core.event(&id).await.is_none() && shown.insert(id) {
                lookups.push(id);
            }
        }
    }
    if !rest.is_empty() {
        let rows = judged_rows(&core, &kind, pinned, &rest).await;
        track(&rows, &mut shown, &mut lookups);
        let (rows, names, wants) = paint_prep(&core, rows).await;
        sink.send(vec![Update::Names(names), Update::Rows(rows)]);
        resolve(&core, &sink, wants);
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
                let rows = judged_rows(&core, &kind, pinned, &page).await;
                track(&rows, &mut shown, &mut lookups);
                watched.add(std::mem::take(&mut lookups));
                let (rows, names, wants) = paint_prep(&core, rows).await;
                if !sink.send(vec![Update::Names(names), Update::Older(rows)]) {
                    break;
                }
                resolve(&core, &sink, wants);
                continue;
            }
        };
        // A new ranking, or none: other people belong here now.
        if let (Some(pk), Ok(CoreEvent::TrustrChanged) | Err(RecvError::Lagged(_))) = (&ranked, &ev)
            && core.trustr_ranking_at(pk).await != ranking
        {
            core.close_feed(&feed).await;
            return sink.send(vec![Update::Restart, Update::Status { loading: true, text: "Loading".into() }]);
        }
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
                let trusted = core.media_trusted().await;
                if !sink.send(vec![Update::Trusted(trusted), Update::Remove(removed), Update::Rejudge(verdicts)]) {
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
                            evs.into_iter().filter(|e| !feed.passes_semantic(e) || !feed.passes_rule(e)).map(|e| e.id),
                        );
                    }
                }
                if !sink.send(vec![Update::Remove(removed)]) {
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
                if !placeholders.is_empty() && !sink.send(vec![Update::Rows(placeholders)]) {
                    break;
                }
            }
            let gone = deleted_among(&core, &deletions, &shown).await;
            if !gone.is_empty() {
                shown.retain(|id| !gone.contains(id));
                if !sink.send(vec![Update::Deleted { gone, keep_through: focus_at }]) {
                    break;
                }
            }
        }
        let profiles: Vec<Event> = batch.iter().filter(|e| e.kind == Kind::Metadata).cloned().collect();
        let matching: Vec<Event> = batch.iter().filter(|e| feed.matches(e)).cloned().collect();
        let fresh: Vec<Row> = judged_rows(&core, &kind, pinned, &matching).await;
        if !fresh.is_empty() {
            track(&fresh, &mut shown, &mut lookups);
            watched.add(std::mem::take(&mut lookups));
        }
        // Names from profiles that just came, and for the new rows (from the
        // store if we have them, otherwise fetched and announced).
        let mut names = names_for(&profiles);
        let (fresh, theirs, wants) = paint_prep(&core, fresh).await;
        names.extend(theirs);
        if fresh.is_empty() && names.is_empty() {
            continue;
        }
        let mut batch = Vec::new();
        if !names.is_empty() {
            batch.push(Update::Names(names));
        }
        if !fresh.is_empty() {
            batch.push(Update::Rows(fresh));
            batch.push(Update::Status { loading: false, text: String::new() });
        }
        if !sink.send(batch) {
            break; // the column was closed
        }
        resolve(&core, &sink, wants);
    }
    core.close_feed(&feed).await;
    false
}

/// Stored notes that judging a page needs, read together: what its replies
/// answer, and the originals of reposts that only name them.
struct Around(HashMap<EventId, Event>);

impl Around {
    async fn of(
        core: &std::sync::Arc<nm_core::Core>,
        policy: nm_core::nm_trust::verdict::Policy,
        events: &[Event],
    ) -> Self {
        let ids: HashSet<EventId> = events
            .iter()
            .filter_map(|e| match e.kind {
                Kind::Repost | Kind::GenericRepost => rows::reposted_id(e),
                _ if policy.min_rank > 0 => nm_core::reply_parents(e).last().copied(),
                _ => None,
            })
            .collect();
        let ids: Vec<EventId> = ids.into_iter().collect();
        Self(core.stored(&ids).await.into_iter().map(|e| (e.id, e)).collect())
    }

    /// For replies, when the parent was posted (instant-reply check).
    fn parent_at(&self, e: &Event) -> Option<Timestamp> {
        if matches!(e.kind, Kind::Repost | Kind::GenericRepost) {
            return None;
        }
        self.0.get(nm_core::reply_parents(e).last()?).map(|p| p.created_at)
    }

    /// The note a repost shows: the one inside it, or the stored one it names.
    fn original(&self, e: &Event) -> Option<Event> {
        if !matches!(e.kind, Kind::Repost | Kind::GenericRepost) {
            return None;
        }
        rows::embedded_original(e).or_else(|| self.0.get(&rows::reposted_id(e)?).cloned())
    }
}

/// Rows for events, judged by the trust layer for this column. Muted authors
/// are dropped; collapsed ones carry their reason.
/// `pinned`: the account it's for, if not the active one.
pub async fn judged_rows(
    core: &std::sync::Arc<nm_core::Core>,
    kind: &FeedKind,
    pinned: Option<PublicKey>,
    events: &[Event],
) -> Vec<Row> {
    let policy = kind.policy();
    // Notifications: only what's news to the account, and which sort it is.
    let me = match (kind, pinned) {
        (FeedKind::Notifications, Some(pk)) => Some(pk),
        (FeedKind::Notifications, None) => core.account().await,
        _ => None,
    };
    let mut sorts: HashMap<EventId, nm_core::notices::Sorted> = match &me {
        Some(me) => events.iter().map(|e| e.id).zip(core.sort_notices(me, events).await).collect(),
        None => HashMap::new(),
    };
    // Filters that need counts or trust, and the rank for sorted columns.
    let ranks = match kind {
        FeedKind::Spec(spec) => Some(core.arrange(spec, events).await),
        _ => None,
    };
    let mutes = core.mutes().await;
    let around = Around::of(core, policy, events).await;
    let mut out = Vec::with_capacity(events.len());
    for e in events {
        if me.is_some_and(|me| !nm_core::notices::is_news(e, &me)) {
            continue;
        }
        let rank = match &ranks {
            Some(ranks) => match ranks.get(&e.id) {
                Some(rank) => *rank,
                None => continue,
            },
            None => 0,
        };
        let parent_at = around.parent_at(e);
        // Reposts show the original; muting either the reposter or the
        // original's author hides it.
        let original = around.original(e);
        let Some(hidden) = verdict_for(core, policy, &mutes, e, original.as_ref(), parent_at).await else { continue };
        let mut r = if matches!(e.kind, Kind::Repost | Kind::GenericRepost) {
            rows::repost_row(e, original.as_ref())
        } else {
            row(e)
        };
        r.rank = rank;
        r.hidden = hidden;
        r.notice = sorts.remove(&e.id);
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
    // (In Notifications it's the reposter who's judged: the note is yours.)
    let shown = original.filter(|_| !policy.network_rule).unwrap_or(e);
    let mut hidden = match core.judge(shown, policy, parent_at).await {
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
    let around = Around::of(core, policy, events).await;
    let mut out = HashMap::with_capacity(events.len());
    for e in events {
        let parent_at = around.parent_at(e);
        let original = around.original(e);
        if let Some(hidden) = verdict_for(core, policy, mutes, e, original.as_ref(), parent_at).await {
            out.insert(e.id, hidden);
        }
    }
    out
}

/// What rows show of other events and don't have yet: quoted notes,
/// reposted originals, what likes and replies are about, linked articles.
#[derive(Default)]
struct Wants {
    notes: Vec<(EventId, Vec<RelayUrl>)>,
    /// Those of `notes` that a repost shows in full.
    originals: HashSet<EventId>,
    articles: Vec<(Coordinate, Vec<RelayUrl>)>,
}

impl Wants {
    fn of(rows: &[Row]) -> Self {
        let mut w = Self::default();
        for r in rows {
            if r.waits_for_original()
                && let Some(id) = r.subject
            {
                w.notes.push((id, Vec::new()));
                w.originals.insert(id);
            }
            let content = r.content.iter();
            w.notes.extend(content.clone().flat_map(|c| c.quotes.iter().cloned()));
            w.articles.extend(content.flat_map(|c| c.articles.iter().cloned()));
            w.notes.extend(r.context.iter().map(|c| (c.id, c.relays.clone())));
        }
        w
    }

    fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.articles.is_empty()
    }

    /// The ones among these events. They're no longer wanted.
    fn take(&mut self, events: &[Event]) -> Found {
        let mut found = Found::default();
        let (ids, at): (HashSet<EventId>, HashSet<Coordinate>) =
            (self.notes.iter().map(|(id, _)| *id).collect(), self.articles.iter().map(|(at, _)| at.clone()).collect());
        for e in events {
            if ids.contains(&e.id) {
                found.people.extend(std::iter::once(e.pubkey).chain(e.tags.public_keys().take(20)));
                found.quotes.insert(e.id, rows::quote_preview(e));
                if self.originals.contains(&e.id) {
                    found.originals.insert(e.id, e.clone());
                }
            }
            if e.kind == Kind::LongFormTextNote {
                let address = nm_core::articles::article_address(e);
                if at.contains(&address) {
                    found.people.push(e.pubkey);
                    found.articles.insert(address, rows::article_card(e));
                }
            }
        }
        self.notes.retain(|(id, _)| !found.quotes.contains_key(id));
        self.articles.retain(|(at, _)| !found.articles.contains_key(at));
        found
    }

    /// The ones already stored.
    async fn take_stored(&mut self, core: &nm_core::Core) -> Found {
        let ids: Vec<EventId> = self.notes.iter().map(|(id, _)| *id).collect();
        let at: Vec<Coordinate> = self.articles.iter().map(|(at, _)| at.clone()).collect();
        let (mut events, articles) = tokio::join!(core.stored(&ids), core.stored_articles(&at));
        events.extend(articles);
        self.take(&events)
    }
}

/// Events that rows wanted, as the rows show them.
#[derive(Default)]
struct Found {
    quotes: HashMap<EventId, (PublicKey, String)>,
    originals: HashMap<EventId, Event>,
    articles: HashMap<Coordinate, String>,
    /// Their authors, and people mentioned in them (shown as @name).
    people: Vec<PublicKey>,
}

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
            out.push(rows::deleted_placeholder(id, author, at));
        }
    }
    out
}

/// Look for what `paint_prep` didn't find in the store, in the background,
/// and show each as it lands. Call it only after the rows were sent: results
/// applied before the rows exist would find nothing to fill.
fn resolve<S: Sink>(core: &std::sync::Arc<nm_core::Core>, sink: &S, wants: Wants) {
    resolve_through(core, sink, wants, true);
}

/// `deeper`: a reposted note that lands is looked through for quotes of its
/// own (once: what those quote isn't shown).
fn resolve_through<S: Sink>(core: &std::sync::Arc<nm_core::Core>, sink: &S, mut wants: Wants, deeper: bool) {
    if wants.is_empty() {
        return;
    }
    let (core, sink) = (core.clone(), sink.clone());
    tokio::spawn(async move {
        let mut landed = core.subscribe();
        let ids: Vec<EventId> = wants.notes.iter().map(|(id, _)| *id).collect();
        let hints: Vec<RelayUrl> = wants.notes.iter().flat_map(|(_, h)| h.iter().cloned()).collect();
        let at: Vec<Coordinate> = wants.articles.iter().map(|(at, _)| at.clone()).collect();
        let at_hints: Vec<RelayUrl> = wants.articles.iter().flat_map(|(_, h)| h.iter().cloned()).collect();
        let fetch = async {
            let (mut notes, articles) =
                tokio::join!(core.fetch_by_ids(&ids, &hints), core.fetch_articles(&at, &at_hints));
            notes.extend(articles);
            notes
        };
        tokio::pin!(fetch);
        loop {
            let (events, done) = tokio::select! {
                all = &mut fetch => (all, true),
                ev = landed.recv() => match ev {
                    Ok(CoreEvent::Stored(batch)) => (batch, false),
                    Ok(_) | Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return,
                },
            };
            let mut found = wants.take(&events);
            if !found.quotes.is_empty() || !found.articles.is_empty() {
                let inner: Vec<Row> = found.originals.values().map(row).collect();
                let mut theirs = Wants::of(&inner);
                let stored = theirs.take_stored(&core).await;
                found.quotes.extend(stored.quotes);
                found.articles.extend(stored.articles);
                found.people.extend(stored.people);
                found.people.extend(inner.iter().flat_map(people));
                let updates = vec![
                    Update::Names(names_of(&core, found.people).await),
                    Update::Reposts(found.originals),
                    Update::Quotes(found.quotes),
                    Update::Articles(found.articles),
                ];
                if !sink.send(updates) {
                    return;
                }
                if deeper {
                    resolve_through(&core, &sink, theirs, false);
                }
            }
            if done && !at.is_empty() {
                // The first version to land may not have been the newest.
                let newest = core.stored_articles(&at).await;
                sink.send(vec![Update::Articles(
                    newest.iter().map(|e| (nm_core::articles::article_address(e), rows::article_card(e))).collect(),
                )]);
            }
            // (A dropped article lookup would miss that newer version.)
            if done || (wants.is_empty() && at.is_empty()) {
                return;
            }
        }
    });
}

/// Name, picture and avatar shape from a profile.
pub type Who = (Option<String>, Option<String>, Option<String>);

/// Rows painted before the rest of the first page is built.
const FIRST_PAINT: usize = 40;
/// How soon to look again for a published ranking that couldn't be read.
const RETRY: std::time::Duration = std::time::Duration::from_secs(120);
/// Trust updates within this long are handled as one.
const TRUST_COALESCE: std::time::Duration = std::time::Duration::from_secs(2);
/// And at least this long between two re-judgings of one column.
const TRUST_REST: std::time::Duration = std::time::Duration::from_secs(6);

/// Everyone a row names.
fn people(r: &Row) -> impl Iterator<Item = PublicKey> + '_ {
    std::iter::once(r.author).chain(r.reply_to).chain(r.content.iter().flat_map(|c| c.mentions.iter().copied()))
}

/// Names from the store; the missing profiles are fetched, and announced
/// when they land.
async fn names_of(
    core: &std::sync::Arc<nm_core::Core>,
    people: impl IntoIterator<Item = PublicKey>,
) -> HashMap<PublicKey, Who> {
    let people: Vec<PublicKey> = people.into_iter().collect::<HashSet<_>>().into_iter().collect();
    if people.is_empty() {
        return HashMap::new();
    }
    let names = names_for(&core.profiles(&people).await);
    core.fetch_missing_profiles(people);
    names
}

/// Rows about to be shown, with everything the store has for them filled in
/// (quoted notes, what they answer, linked articles), and names. What's left
/// to look for goes to `resolve`, once the rows are sent.
async fn paint_prep(
    core: &std::sync::Arc<nm_core::Core>,
    mut rows: Vec<Row>,
) -> (Vec<Row>, HashMap<PublicKey, Who>, Wants) {
    let mut wants = Wants::of(&rows);
    let found = wants.take_stored(core).await;
    for r in &mut rows {
        r.fill_quotes(&found.quotes);
        r.fill_articles(&found.articles);
    }
    let names = names_of(core, rows.iter().flat_map(people).chain(found.people)).await;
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

/// Counts for notes as they come on screen: batched, from the store at once,
/// then from relays (at most every five minutes per note unless asked fresh).
pub async fn stats<S: Sink>(
    core: std::sync::Arc<nm_core::Core>,
    sink: S,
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
        let send = |counts: HashMap<EventId, nm_core::Engagement>| sink.send(vec![Update::Stats(counts)]);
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
