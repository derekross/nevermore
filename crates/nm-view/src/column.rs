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
    let feed = match core.open_feed_as(kind.clone(), pinned).await {
        Ok(f) => f,
        Err(e) => {
            sink.send(vec![Update::Status { loading: false, text: e.to_string() }]);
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
    sink.send(vec![
        Update::Trusted(trusted),
        Update::Names(names),
        Update::Rows(first),
        Update::Status { loading: empty, text: if empty { "Looking on your relays…" } else { "" }.into() },
    ]);
    resolve_quotes(&core, &sink, wants);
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
        let rows = judged_rows(&core, &kind, &rest).await;
        track(&rows, &mut shown, &mut lookups);
        let (rows, names, wants) = paint_prep(&core, rows).await;
        sink.send(vec![Update::Names(names), Update::Rows(rows)]);
        resolve_quotes(&core, &sink, wants);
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
                if !sink.send(vec![Update::Names(names), Update::Older(rows)]) {
                    break;
                }
                resolve_quotes(&core, &sink, wants);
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
        resolve_quotes(&core, &sink, wants);
    }
    core.close_feed(&feed).await;
}

/// Rows for events, judged by the trust layer for this column. Muted authors
/// are dropped; collapsed ones carry their reason.
pub async fn judged_rows(core: &std::sync::Arc<nm_core::Core>, kind: &FeedKind, events: &[Event]) -> Vec<Row> {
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
            if matches!(e.kind, Kind::Repost | Kind::GenericRepost) { rows::embedded_original(e) } else { None };
        let Some(hidden) = verdict_for(core, policy, &mutes, e, original.as_ref(), parent_at).await else { continue };
        let mut r = if matches!(e.kind, Kind::Repost | Kind::GenericRepost) {
            rows::repost_row(e, original.as_ref())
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
            if matches!(e.kind, Kind::Repost | Kind::GenericRepost) { rows::embedded_original(e) } else { None };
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
            out.push(rows::deleted_placeholder(id, author, at));
        }
    }
    out
}

fn resolve_quotes<S: Sink>(core: &std::sync::Arc<nm_core::Core>, sink: &S, wants: QuoteWants) {
    let QuoteWants { wanted, originals } = wants;
    if wanted.is_empty() {
        return;
    }
    let (core, sink) = (core.clone(), sink.clone());
    tokio::spawn(async move {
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
            events.iter().map(|e| (e.id, rows::quote_preview(e))).collect();
        let fetched_originals: HashMap<EventId, Event> =
            events.into_iter().filter(|e| originals.contains(&e.id)).map(|e| (e.id, e)).collect();
        sink.send(vec![Update::Names(names), Update::Reposts(fetched_originals), Update::Quotes(found)]);
    });
}

/// Name, picture and avatar shape from a profile.
pub type Who = (Option<String>, Option<String>, Option<String>);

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
