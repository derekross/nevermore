//! Alerts: what pops up on the desktop and goes in the phone's shade. Built
//! from the same rows and cards as the Notifications column, so an alert
//! says what the column says; and each thing alerts once, however it arrived
//! (live, or in the phone's regular check).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nm_core::nostr_sdk::prelude::*;
use nm_core::notices::{Sort, is_news};
use nm_core::{Core, CoreEvent, FeedKind, display_name};
use serde::{Deserialize, Serialize};

use crate::column::{Update, judged_rows};
use crate::notices::{Did, Notices};
use crate::rows::{Row, short_npub};

/// Which sorts alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wants {
    pub messages: bool,
    pub replies: bool,
    pub mentions: bool,
    pub zaps: bool,
    pub reactions: bool,
    pub reposts: bool,
}

impl Default for Wants {
    fn default() -> Self {
        Self { messages: true, replies: true, mentions: true, zaps: true, reactions: false, reposts: false }
    }
}

impl Wants {
    fn takes(&self, sort: Sort) -> bool {
        match sort {
            Sort::Reply => self.replies,
            Sort::Mention | Sort::Quote | Sort::Vouch => self.mentions,
            Sort::Reaction => self.reactions,
            Sort::Repost => self.reposts,
            Sort::Zap => self.zaps,
            Sort::Tagged => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    /// The same for the same card or conversation: a later one replaces it.
    pub key: String,
    /// message, reply, mention, reaction, repost or zap.
    pub sort: &'static str,
    /// "Mara", or "Edgar and 3 others".
    pub who: String,
    /// "replied to you", "liked and zapped your note".
    pub did: String,
    /// What they wrote, or the note it's about ("" for neither).
    pub text: String,
    /// What to open: a note's id, or a conversation's. "" for your messages.
    pub open: String,
    /// The note to answer ("" when there's nothing to answer).
    pub answer: String,
    pub at: u64,
}

/// How many handled ones are remembered.
const REMEMBER: usize = 600;

/// One at a time: a live event and the regular check can be about the same
/// thing at the same moment.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn scope(me: &PublicKey) -> String {
    format!("alerted:{}", me.to_hex())
}

async fn handled(core: &Core, me: &PublicKey) -> Vec<String> {
    let saved = core.store().get_value(&scope(me), "ids").await.ok().flatten();
    saved.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

async fn remember(core: &Core, me: &PublicKey, mut before: Vec<String>, new: impl IntoIterator<Item = String>) {
    before.extend(new);
    let from = before.len().saturating_sub(REMEMBER);
    let _ =
        core.store().set_value(&scope(me), "ids", &serde_json::to_string(&before[from..]).unwrap_or_default()).await;
}

/// Alerts for notifications that just arrived. `since`: nothing older than
/// this alerts, nor anything you've already looked at. `offset`: seconds
/// east of UTC.
pub async fn for_news(core: &Arc<Core>, fresh: &[Event], since: Timestamp, offset: i64, wants: Wants) -> Vec<Alert> {
    let Some(me) = core.account().await else { return Vec::new() };
    let seen = core.notices_seen(&me).await;
    let since = since.max(seen);
    let fresh: Vec<Event> = fresh
        .iter()
        .filter(|e| e.created_at > since && is_news(e, &me) && e.tags.public_keys().any(|p| p == me))
        .filter(|e| core.is_notification(e))
        .cloned()
        .collect();
    if fresh.is_empty() {
        return Vec::new();
    }
    // (A phone that's listening has looked these up already.)
    if !core.resting() {
        core.find_what_they_are_about(&me, &fresh, Duration::from_secs(6)).await;
    }
    let _turn = TURN.lock().await;
    let before = handled(core, &me).await;
    let new: HashSet<EventId> = fresh.iter().map(|e| e.id).filter(|id| !before.contains(&id.to_hex())).collect();
    if new.is_empty() {
        return Vec::new();
    }
    remember(core, &me, before, new.iter().map(|id| id.to_hex())).await;

    // With everything else since you last looked, so a card is whole.
    let mut all = core.stored_notifications(me, seen).await;
    let have: HashSet<EventId> = all.iter().map(|e| e.id).collect();
    all.extend(fresh.into_iter().filter(|e| !have.contains(&e.id)));
    let rows: Vec<Row> = judged_rows(core, &FeedKind::Notifications, None, &all)
        .await
        .into_iter()
        .filter(|r| r.hidden.is_none() && r.notice.as_ref().is_some_and(|n| wants.takes(n.sort)))
        .collect();
    let mut cards = Notices::new(offset);
    cards.apply(Update::Seen { me, at: seen });
    let cards: Vec<Row> = cards
        .apply(Update::Rows(rows))
        .into_iter()
        .flat_map(|u| if let Update::Rows(rows) = u { rows } else { Vec::new() })
        .filter(|r| match &r.group {
            Some(g) => g.doings.iter().any(|d| new.contains(&d.id)),
            None => new.contains(&r.id),
        })
        .collect();

    let mut people: HashSet<PublicKey> = cards.iter().map(|r| r.author).collect();
    people.extend(cards.iter().filter_map(|r| r.group.as_ref()).flat_map(|g| g.people().into_iter().take(2)));
    let names = names(core, people).await;
    let name = |pk: &PublicKey| names.get(pk).cloned().unwrap_or_else(|| short_npub(pk));
    let about: Vec<EventId> = cards.iter().filter_map(|r| r.context.as_ref().map(|c| c.id)).collect();
    let about: HashMap<EventId, String> =
        core.stored(&about).await.into_iter().map(|e| (e.id, e.content.clone())).collect();
    let plain = |text: &str| crate::content::to_plain(text, |pk| names.get(pk).cloned(), 200);
    let mut out: Vec<Alert> = cards
        .iter()
        .map(|r| {
            let sort = r.notice.as_ref().map_or(Sort::Mention, |n| n.sort);
            let note = r.context.as_ref().map(|c| c.id);
            if let Some(g) = &r.group {
                let h = g.headline(name);
                let words = match g.doings.as_slice() {
                    [one] => match &one.did {
                        Did::Zapped { words, .. } => words.as_str(),
                        _ => "",
                    },
                    _ => "",
                };
                let did = if h.sats > 0 { format!("{} (⚡ {} sats)", h.did, h.sats) } else { h.did };
                let text = if words.is_empty() { note.and_then(|id| about.get(&id)).map_or("", |t| t) } else { words };
                return Alert {
                    key: r.id.to_hex(),
                    sort: sort.key(),
                    who: h.who,
                    did,
                    text: plain(text),
                    open: note.map(|id| id.to_hex()).unwrap_or_default(),
                    answer: String::new(),
                    at: r.created_at.as_secs(),
                };
            }
            let (sort, did) = match sort {
                Sort::Reply => ("reply", "replied to you"),
                Sort::Quote => ("mention", "quoted you"),
                Sort::Vouch => ("mention", "asks you to vouch for their new key"),
                _ => ("mention", "mentioned you"),
            };
            Alert {
                key: r.id.to_hex(),
                sort,
                who: name(&r.author),
                did: did.into(),
                text: plain(&r.text),
                open: r.id.to_hex(),
                answer: r.id.to_hex(),
                at: r.created_at.as_secs(),
            }
        })
        .collect();
    out.sort_by_key(|a| a.at);
    out
}

/// Alerts for conversations with something new in them since `since`.
/// Strangers' requests don't alert. `waiting`: messages that arrived but the
/// signer didn't open, which only say that there is one.
pub async fn for_messages(core: &Arc<Core>, since: Timestamp, waiting: &[EventId], wants: Wants) -> Vec<Alert> {
    let Some(me) = core.account().await.filter(|_| wants.messages) else { return Vec::new() };
    let _turn = TURN.lock().await;
    let before = handled(core, &me).await;
    let mut marks = Vec::new();
    let mut found = Vec::new();
    for c in core.conversations().await {
        let mark = format!("{}@{}", c.id, c.last_at);
        if c.unread && c.last_at > since.as_secs() && !before.contains(&mark) {
            marks.push(mark);
            found.push(c);
        }
    }
    let waiting: Vec<String> = waiting.iter().map(|id| id.to_hex()).filter(|id| !before.contains(id)).collect();
    if found.is_empty() && waiting.is_empty() {
        return Vec::new();
    }
    let people = |c: &nm_core::dms::Conversation| -> Vec<PublicKey> {
        c.people.iter().filter_map(|p| PublicKey::from_hex(p).ok()).filter(|p| *p != me).collect()
    };
    let names = names(core, found.iter().flat_map(people).collect()).await;
    let mut out: Vec<Alert> = found
        .iter()
        .map(|c| Alert {
            key: format!("dm:{}", c.id),
            sort: "message",
            who: people(c)
                .iter()
                .map(|pk| names.get(pk).cloned().unwrap_or_else(|| short_npub(pk)))
                .collect::<Vec<_>>()
                .join(", "),
            did: "sent you a message".into(),
            text: crate::content::to_plain(&c.last_text, |_| None, 200),
            open: c.id.clone(),
            answer: c.id.clone(),
            at: c.last_at,
        })
        .collect();
    if !waiting.is_empty() {
        out.push(Alert {
            key: "dm:waiting".into(),
            sort: "message",
            who: "New message".into(),
            did: String::new(),
            text: String::new(),
            open: String::new(),
            answer: String::new(),
            at: Timestamp::now().as_secs(),
        });
    }
    remember(core, &me, before, marks.into_iter().chain(waiting)).await;
    out.sort_by_key(|a| a.at);
    out
}

async fn names(core: &Arc<Core>, people: HashSet<PublicKey>) -> HashMap<PublicKey, String> {
    let people: Vec<PublicKey> = people.into_iter().collect();
    let found = if core.resting() { core.profiles(&people).await } else { core.ensure_profiles(&people).await };
    found.iter().filter_map(|p| Some((p.pubkey, display_name(p)?))).collect()
}

/// Alert about what arrives from now on, until the app closes (or the task
/// is stopped). `wants`: asked each time; `None` while nothing should pop up
/// (you're looking at the app), and what came then doesn't alert later.
pub async fn watch(
    core: Arc<Core>,
    offset: i64,
    wants: impl Fn() -> Option<Wants> + Send,
    out: impl Fn(Vec<Alert>) + Send,
) {
    let started = Timestamp::now();
    let mut events = core.subscribe();
    loop {
        let (mut fresh, mut messages) = (Vec::new(), false);
        // The first thing, then whatever else comes in the same moment: ten
        // likes at once are one alert.
        let mut until: Option<tokio::time::Instant> = None;
        loop {
            let next = async {
                match until {
                    Some(at) => tokio::time::timeout_at(at, events.recv()).await.ok(),
                    None => Some(events.recv().await),
                }
            };
            match next.await {
                None => break,
                Some(Ok(CoreEvent::Stored(stored))) => {
                    fresh.extend(stored.into_iter().filter(|e| e.created_at > started && core.is_notification(e)));
                }
                Some(Ok(CoreEvent::Messages { .. })) => messages = true,
                Some(Err(tokio::sync::broadcast::error::RecvError::Closed)) => return,
                Some(_) => {}
            }
            if until.is_none() && (messages || !fresh.is_empty()) {
                until = Some(tokio::time::Instant::now() + Duration::from_millis(1500));
            }
        }
        let now = wants();
        let want = now.unwrap_or_default();
        let mut alerts = for_news(&core, &fresh, started, offset, want).await;
        if messages {
            alerts.extend(for_messages(&core, started, &[], want).await);
        }
        if now.is_some() && !alerts.is_empty() {
            out(alerts);
        }
    }
}
