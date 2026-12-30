//! Built-in feeds: the starter columns, plus profiles, threads and hashtags
//! opened from links. M3 generalizes these into the FeedSpec engine; the shape
//! (store query first, then a live relay subscription, then match new events
//! against the filters) stays the same.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;

use crate::{Core, CoreError};

#[derive(Debug, Clone, PartialEq)]
pub enum FeedKind {
    /// New notes, quotes and reposts from people the account follows (no replies).
    Following,
    /// Replies (kind 1 and kind 1111) written by people the account follows.
    Conversations,
    /// Replies, mentions, reactions, reposts and zaps aimed at the account.
    Notifications,
    /// Long-form articles from people the account follows.
    Articles,
    /// One person's notes, reposts and articles.
    Profile(PublicKey),
    /// A note with its ancestors and replies.
    Thread(EventId),
    /// Notes with a hashtag.
    Hashtag(String),
    /// Full-text search: the local store first, then NIP-50 search relays.
    Search(String),
    /// Notes you bookmarked (public and private).
    Bookmarks,
    /// A custom column (sources, post-filters, presentation).
    Spec(Box<crate::FeedSpec>),
}

impl FeedKind {
    /// Whether a column of this kind can be shown as another account.
    pub fn pinnable(&self) -> bool {
        matches!(self, Self::Following | Self::Conversations | Self::Notifications | Self::Articles | Self::Spec(_))
    }

    /// Built-in column names, plus `profile:<hex>`, `thread:<hex>`, `hashtag:<tag>`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "following" | "notes" => Some(Self::Following),
            "conversations" => Some(Self::Conversations),
            "notifications" => Some(Self::Notifications),
            "articles" => Some(Self::Articles),
            "bookmarks" => Some(Self::Bookmarks),
            _ if s.starts_with("spec:") => crate::FeedSpec::from_json(&s[5..]).map(|f| Self::Spec(Box::new(f))),
            // A profile tab: "profile:<hex>/<tab>".
            _ if s.starts_with("profile:") && s.contains('/') => {
                let (pk, tab) = s[8..].split_once('/')?;
                let pk = PublicKey::from_hex(pk).ok()?;
                crate::profile_tabs::tab_spec(&pk, tab).map(|f| Self::Spec(Box::new(f)))
            }
            _ => {
                let (kind, arg) = s.split_once(':')?;
                match kind {
                    "profile" => PublicKey::from_hex(arg).ok().map(Self::Profile),
                    "thread" => EventId::from_hex(arg).ok().map(Self::Thread),
                    "hashtag" if !arg.is_empty() => Some(Self::Hashtag(arg.to_lowercase())),
                    "search" if !arg.trim().is_empty() => Some(Self::Search(arg.trim().to_string())),
                    _ => None,
                }
            }
        }
    }

    /// How strict this column is with people outside your network.
    pub fn policy(&self) -> nm_trust::verdict::Policy {
        let min_rank = match self {
            // Your follows, or a profile you chose to open: show everything.
            FeedKind::Following
            | FeedKind::Conversations
            | FeedKind::Articles
            | FeedKind::Profile(_)
            | FeedKind::Bookmarks => 0,
            // Strangers replying, mentioning or tagging: collapse below 5/100.
            FeedKind::Notifications | FeedKind::Thread(_) | FeedKind::Hashtag(_) | FeedKind::Search(_) => 5,
            FeedKind::Spec(spec) => spec.filters.min_rank,
        };
        // Notifications follow the "only from my network" setting.
        let network_rule = matches!(self, FeedKind::Notifications);
        nm_trust::verdict::Policy { min_rank, network_rule }
    }

    /// Threads read oldest first; everything else newest first.
    pub fn ascending(&self) -> bool {
        matches!(self, Self::Thread(_))
    }

    /// How far back a fresh subscription asks relays for.
    fn backfill(&self) -> Option<Duration> {
        const DAY: u64 = 24 * 60 * 60;
        match self {
            FeedKind::Following | FeedKind::Conversations => Some(Duration::from_secs(2 * DAY)),
            FeedKind::Notifications | FeedKind::Hashtag(_) => Some(Duration::from_secs(7 * DAY)),
            FeedKind::Search(_) | FeedKind::Bookmarks | FeedKind::Spec(_) => None,
            FeedKind::Articles => Some(Duration::from_secs(30 * DAY)),
            // A profile or thread wants everything relays have (limit applies).
            FeedKind::Profile(_) | FeedKind::Thread(_) => None,
        }
    }
}

/// An open feed: its filters (an event matching any belongs) and its relay
/// subscription.
#[derive(Debug, Clone)]
pub struct Feed {
    pub kind: FeedKind,
    pub filters: Vec<Filter>,
    /// For the filter at the same place: the only authors that belong.
    only: Vec<Option<Arc<HashSet<PublicKey>>>>,
    /// Some(false): no replies (Notes). Some(true): only replies (Conversations).
    pub replies: Option<bool>,
    /// Custom columns: post-filters applied to everything shown.
    pub spec: Option<crate::FeedSpec>,
    /// Set once the relay subscriptions are running (they start in the
    /// background, because outbox routing first looks up every author's relay list).
    subscription: Arc<std::sync::Mutex<Vec<SubscriptionId>>>,
    /// Set when the column closes (stops the catch-up loop).
    closed: Arc<std::sync::atomic::AtomicBool>,
    /// The column's semantic filter, once the model is ready (until then
    /// everything passes).
    pub semantic: Arc<std::sync::RwLock<Option<Arc<crate::semantic::SemanticFilter>>>>,
    /// The column's rule for the local LLM, when one is set up.
    pub rule: Option<crate::classify::Rule>,
}

/// How often an open column asks its relays for anything it missed.
const CATCH_UP_EVERY: Duration = Duration::from_secs(90);

impl Feed {
    pub fn matches(&self, event: &Event) -> bool {
        self.filters
            .iter()
            .enumerate()
            .any(|(i, f)| self.allows(i, event) && f.match_event(event, MatchEventOptions::default()))
            && self.replies.is_none_or(|want| is_reply(event) == want)
            && self.spec.as_ref().is_none_or(|s| s.passes(event))
            && self.passes_semantic(event)
            && self.passes_rule(event)
    }

    /// Whether the author may come from the filter at `i`.
    fn allows(&self, i: usize, event: &Event) -> bool {
        self.only.get(i).and_then(Option::as_ref).is_none_or(|o| o.contains(&event.pubkey))
    }

    pub fn passes_rule(&self, event: &Event) -> bool {
        self.rule.as_ref().is_none_or(|r| r.passes(event))
    }

    /// Whether local models filter this column (rows can leave later).
    pub fn wants_local_models(&self) -> bool {
        self.wants_semantic() || self.rule.is_some()
    }

    pub fn passes_semantic(&self, event: &Event) -> bool {
        self.semantic.read().ok().and_then(|s| s.clone()).is_none_or(|s| s.passes(event))
    }

    /// Whether the column has a semantic filter (applied or waiting for the model).
    pub fn wants_semantic(&self) -> bool {
        self.spec.as_ref().is_some_and(|s| s.ai.is_some())
    }
}

/// A NIP-19/21 link resolved to something Nevermore can open.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkTarget {
    Profile {
        pubkey: PublicKey,
        relays: Vec<RelayUrl>,
    },
    Event {
        id: EventId,
        author: Option<PublicKey>,
        relays: Vec<RelayUrl>,
    },
    Address(Coordinate),
    /// Someone shared a secret key. Never used; the UI warns instead.
    SecretKey,
}

/// Web pages that show the Nostr post or person named in their address.
const NOSTR_PAGES: &[&str] = &["njump.me", "njump.to"];

/// The `npub…`/`nevent…`/… a link stands for: a `nostr:` link, or a page on
/// njump.me or njump.to (which show what's named in the address). `None` for
/// any other link, and for njump's own pages.
pub fn nostr_code(link: &str) -> Option<&str> {
    let link = link.trim();
    let after =
        |scheme: &str| link.get(..scheme.len()).filter(|s| s.eq_ignore_ascii_case(scheme)).map(|s| &link[s.len()..]);
    if let Some(rest) = after("nostr:") {
        return Some(rest.trim_start_matches('/').trim_end_matches('/'));
    }
    let rest = after("https://").or_else(|| after("http://"))?;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    if !NOSTR_PAGES.contains(&host.strip_prefix("www.").unwrap_or(&host)) {
        return None;
    }
    let code = path.split(['/', '?', '#']).next()?;
    ["npub1", "nprofile1", "note1", "nevent1", "naddr1", "nsec1", "ncryptsec1"]
        .iter()
        .any(|p| code.starts_with(p))
        .then_some(code)
}

/// The `naddr…` of the live stream a zap.stream or shosho.live page shows.
/// `None` for anything else on those sites (profiles, clips, categories).
///
/// Kept apart from [`nostr_code`]: in a note, a stream's link stays a link
/// with its preview card, and opens here when it's clicked.
pub fn stream_code(link: &str) -> Option<&str> {
    let link = link.trim();
    let url = Url::parse(link).ok().filter(|u| matches!(u.scheme(), "https" | "http"))?;
    let host = url.host_str()?;
    let before = match host.strip_prefix("www.").unwrap_or(host) {
        "zap.stream" => "/",
        "shosho.live" => "/live/",
        _ => return None,
    };
    let code = url.path().strip_prefix(before)?.trim_end_matches('/');
    let stream = matches!(Nip19::from_bech32(code).ok()?, Nip19::Coordinate(c) if c.coordinate.kind.as_u16() == 30311);
    // The same text, in the link that was given.
    stream.then(|| link.find(code).map(|at| &link[at..at + code.len()])).flatten()
}

/// Resolve a `nostr:` or njump link, a stream's page, or a bare
/// `npub…`/`note…`/`nevent…`/`nprofile…`/`naddr…`.
pub fn resolve_link(link: &str) -> Option<LinkTarget> {
    let bare = nostr_code(link).or_else(|| stream_code(link)).unwrap_or(link.trim());
    if bare.starts_with("nsec") || bare.starts_with("ncryptsec") {
        return Some(LinkTarget::SecretKey);
    }
    match Nip19::from_bech32(bare).ok()? {
        Nip19::Pubkey(pubkey) => Some(LinkTarget::Profile { pubkey, relays: vec![] }),
        Nip19::Profile(p) => Some(LinkTarget::Profile { pubkey: p.public_key, relays: p.relays }),
        Nip19::EventId(id) => Some(LinkTarget::Event { id, author: None, relays: vec![] }),
        Nip19::Event(e) => Some(LinkTarget::Event { id: e.event_id, author: e.author, relays: e.relays }),
        Nip19::Coordinate(c) => Some(LinkTarget::Address(c.coordinate)),
        _ => Some(LinkTarget::SecretKey),
    }
}

/// NIP-A0 voice notes: a root message and a reply (NIP-22 shaped).
/// What counts as a notification: things that tag you.
impl Core {
    /// Feeds ask for fewer notes at a time (a phone: see `live_limit`).
    pub fn set_lean(&self, lean: bool) {
        self.lean.store(lean, std::sync::atomic::Ordering::Relaxed);
    }

    /// How many notes a column's subscription asks each relay for. A relay
    /// sends that many again every time the connection is remade, and a
    /// phone remakes its connections each time you come back to the app:
    /// there, a smaller first page (older ones load as you scroll) is a
    /// third of the data.
    fn live_limit(&self) -> usize {
        if self.lean.load(std::sync::atomic::Ordering::Relaxed) { 150 } else { 500 }
    }

    /// What happened to the account after `since`, asked of the relays
    /// once: one request for only what's new, answered and done, with no
    /// subscription left open. For the phone's background check, which
    /// used to open the whole Notifications column (a week of it, every
    /// quarter of an hour) and wait a fixed time for it to fill.
    pub async fn notifications_since(self: &Arc<Self>, since: Timestamp, wait: Duration) -> Vec<Event> {
        let Some(account) = self.account().await else { return Vec::new() };
        // One second back: `since` is the newest already seen, and a relay
        // may hold another from that same second.
        let filter = notification_filter(account).since(Timestamp::from(since.as_secs().saturating_sub(1))).limit(100);
        match self.ask(filter, wait).await {
            Ok(events) => events.into_iter().filter(|e| e.created_at > since && e.pubkey != account).collect(),
            Err(e) => {
                tracing::debug!("checking for notifications failed: {e}");
                Vec::new()
            }
        }
    }
}

fn notification_filter(account: PublicKey) -> Filter {
    Filter::new().pubkey(account).kinds([
        Kind::TextNote,
        Kind::Comment,
        Kind::from(KIND_VOICE_REPLY),
        Kind::Reaction,
        Kind::Repost,
        Kind::GenericRepost,
        Kind::ZapReceipt,
        // Someone asks you to vouch for their new key.
        Kind::from(crate::migration::KIND_ATTESTATION_REQUEST),
    ])
}

pub const KIND_VOICE: u16 = 1222;
pub const KIND_VOICE_REPLY: u16 = 1244;

/// Is this a reply? Kind 1111 always is. A kind 1 is a reply when it has an
/// `e` tag marked `root` or `reply`, or an unmarked (legacy positional) `e`
/// tag. `e` tags marked `mention`, and `q` quotes, don't make it a reply.
pub fn is_reply(event: &Event) -> bool {
    match event.kind {
        // NIP-22 comments, and NIP-A0 voice replies (which follow NIP-22).
        Kind::Comment => true,
        k if k.as_u16() == KIND_VOICE_REPLY => true,
        Kind::TextNote => event.tags.iter().any(|t| {
            let s = t.as_slice();
            s.first().map(String::as_str) == Some("e")
                && match s.get(3).map(String::as_str) {
                    Some("root") | Some("reply") => true,
                    Some("mention") => false,
                    Some("") | None => true,
                    Some(_) => false,
                }
        }),
        _ => false,
    }
}

/// Where a reply's parent is: its id, plus the relay hint and author from
/// the tag when present (used to fetch it from the right relays).
#[derive(Debug, Clone, PartialEq)]
pub struct ParentRef {
    pub id: EventId,
    pub relay: Option<RelayUrl>,
    pub author: Option<PublicKey>,
}

/// The event a reply directly answers.
/// - NIP-22 comment: the lowercase `e` tag (the root `E` only if there's no `e`).
/// - NIP-10 kind 1: the `e` tag marked `reply`; else the one marked `root`
///   (a direct reply to the root); else, for legacy positional tags, the last
///   unmarked `e`. Tags marked `mention` never count.
pub fn reply_parent(event: &Event) -> Option<ParentRef> {
    let tags: Vec<&[String]> = event.tags.iter().map(|t| t.as_slice()).collect();
    let make = |s: &[String], author_at: usize| -> Option<ParentRef> {
        Some(ParentRef {
            id: EventId::from_hex(s.get(1)?).ok()?,
            relay: s.get(2).filter(|r| !r.is_empty()).and_then(|r| RelayUrl::parse(r).ok()),
            author: s.get(author_at).and_then(|p| PublicKey::from_hex(p).ok()),
        })
    };
    fn named<'a>(tags: &'a [&'a [String]], name: &'static str) -> impl Iterator<Item = &'a &'a [String]> + 'a {
        tags.iter().filter(move |s| s.first().map(String::as_str) == Some(name))
    }
    match event.kind {
        k if k == Kind::Comment || k.as_u16() == KIND_VOICE_REPLY => {
            named(&tags, "e").next().or_else(|| named(&tags, "E").next()).and_then(|s| make(s, 3))
        }
        Kind::TextNote => {
            let marked =
                |m: &str| named(&tags, "e").find(|s| s.get(3).map(String::as_str) == Some(m)).and_then(|s| make(s, 4));
            marked("reply").or_else(|| marked("root")).or_else(|| {
                named(&tags, "e")
                    .filter(|s| matches!(s.get(3).map(String::as_str), None | Some("")))
                    .last()
                    .and_then(|s| make(s, 4))
            })
        }
        _ => None,
    }
}

/// The parent and root event ids a reply points to (NIP-10 or NIP-22).
pub fn reply_parents(event: &Event) -> Vec<EventId> {
    let mut out = Vec::new();
    for tag in event.tags.iter() {
        let s = tag.as_slice();
        let comment = event.kind == Kind::Comment || event.kind.as_u16() == KIND_VOICE_REPLY;
        let is_parent = match s.first().map(String::as_str) {
            Some("e") => event.kind == Kind::TextNote || comment,
            Some("E") => comment,
            _ => false,
        };
        if is_parent
            && let Some(id) = s.get(1).and_then(|h| EventId::from_hex(h).ok())
            && !out.contains(&id)
        {
            out.push(id);
        }
    }
    out
}

/// The replies to a note.
fn thread_replies(focus: EventId) -> [Filter; 2] {
    [
        Filter::new().event(focus).kinds([Kind::TextNote, Kind::Comment, Kind::from(KIND_VOICE_REPLY)]),
        // Opened at the root: the whole conversation under it.
        Filter::new()
            .custom_tag(SingleLetterTag::from_char('E').expect("E is a valid tag"), focus.to_hex())
            .kinds([Kind::Comment, Kind::from(KIND_VOICE_REPLY)]),
    ]
}

impl Core {
    /// People the account follows, from its newest contact list in the store.
    pub async fn follows(&self, account: &PublicKey) -> Vec<PublicKey> {
        let filter = Filter::new().author(*account).kind(Kind::ContactList).limit(1);
        match self.store.query(filter).await {
            Ok(events) => events.iter().next().map(|e| e.tags.public_keys().collect()).unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    /// Wait (up to `timeout`) for the account's contact list to arrive.
    pub(crate) async fn wait_for_follows(&self, account: &PublicKey, timeout: Duration) -> Vec<PublicKey> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let follows = self.follows(account).await;
            if !follows.is_empty() || tokio::time::Instant::now() >= deadline {
                return follows;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// The ancestors of a note, root first (at most 40), fetching each from
    /// its tag's relay hint and its author's outbox relays as needed.
    pub async fn thread_ancestors(self: &Arc<Self>, id: EventId) -> Vec<EventId> {
        let mut chain: Vec<EventId> = Vec::new();
        let mut cursor = self.fetch_by_ids(&[id], &[]).await.into_iter().next();
        while let Some(event) = cursor.take() {
            let Some(parent) = reply_parent(&event) else { break };
            if parent.id == id || chain.contains(&parent.id) || chain.len() >= 40 {
                break;
            }
            chain.push(parent.id);
            cursor = self.fetch_parent(&parent).await;
        }
        chain.reverse();
        chain
    }

    /// One parent event: from the store, else from the tag's relay hint, the
    /// author's outbox relays (gossip), and the usual relays.
    async fn fetch_parent(self: &Arc<Self>, parent: &ParentRef) -> Option<Event> {
        if let Some(e) = self.event(&parent.id).await {
            return Some(e);
        }
        // The tag's relay hint and the relays we know first (quick when the
        // hint is right), then the author's outbox relays via gossip.
        let hints: Vec<RelayUrl> = parent.relay.iter().cloned().collect();
        if let Some(e) = self.fetch_by_ids(&[parent.id], &hints).await.into_iter().find(|e| e.id == parent.id) {
            return Some(e);
        }
        let author = parent.author?;
        let filter = Filter::new().id(parent.id).author(author);
        let events = self.ask(filter, Duration::from_secs(6)).await.ok()?;
        let found = events.into_iter().find(|e| e.id == parent.id)?;
        self.announce(vec![found.clone()]);
        Some(found)
    }

    /// A link was opened: look for its note on the relays the link names too.
    /// Links from outside often point at notes your own relays don't have.
    pub async fn fetch_link(self: &Arc<Self>, link: &str) {
        if let Some(LinkTarget::Event { id, relays, .. }) = resolve_link(link) {
            self.fetch_by_ids(&[id], &relays).await;
        }
    }

    /// Events by id from the store alone, in one read: never waits for a relay.
    pub async fn stored(&self, ids: &[EventId]) -> Vec<Event> {
        if ids.is_empty() {
            return Vec::new();
        }
        let filter = Filter::new().ids(ids.iter().copied());
        self.store.query(filter).await.map(|s| s.into_iter().collect()).unwrap_or_default()
    }

    /// Fetch specific events by id (store first, then relays incl. hints).
    /// Returns once all are found or given up on; what lands before that is
    /// announced as it lands (`CoreEvent::Stored`).
    pub async fn fetch_by_ids(self: &Arc<Self>, ids: &[EventId], hints: &[RelayUrl]) -> Vec<Event> {
        let mut found = self.stored(ids).await;
        let have: HashSet<EventId> = found.iter().map(|e| e.id).collect();
        let missing: Vec<EventId> = ids.iter().filter(|id| !have.contains(id)).copied().collect();
        if missing.is_empty() {
            return found;
        }
        // Hints come from whoever wrote the note or link: a few, public
        // relays only, asked for this and nothing else (see `visits`).
        if !hints.is_empty() {
            let hints = self.visit_relays(hints.iter().cloned(), crate::visits::HINTS, crate::visits::Stay::Once).await;
            self.note_hints.lock().expect("not poisoned").extend(hints);
            // Somewhere new to look: worth asking even if it was just missed.
            self.note_batch.forget(&missing);
        }
        // Gathered with whatever else is wanted right now: one request for
        // a column's worth of quoted notes, not one each.
        let core = self.clone();
        self.note_batch
            .ask(missing.clone(), move |ids: Vec<EventId>| {
                let core = core.clone();
                async move {
                    let hints: Vec<RelayUrl> = std::mem::take(&mut *core.note_hints.lock().expect("not poisoned"));
                    let filter = Filter::new().ids(ids.iter().copied());
                    let mut targets: Vec<RelayUrl> = core.bootstrap_relays.clone();
                    targets.extend(hints);
                    // Your relays (read and write ones; visited relays aren't among them).
                    targets.extend(core.client.relays().await.into_keys());
                    targets.sort();
                    targets.dedup();
                    let target = ReqTarget::manual(targets.into_iter().map(|r| (r, vec![filter.clone()])));
                    let mut left: HashSet<EventId> = ids.iter().copied().collect();
                    let all = |e: &Event| {
                        left.remove(&e.id);
                        left.is_empty()
                    };
                    let answer = core.ask_until(target, Duration::from_secs(8), Duration::ZERO, all).await;
                    answer.unwrap_or_default().iter().map(|e| e.id).collect()
                }
            })
            .await;
        found.extend(self.stored(&missing).await);
        found
    }

    /// What's stored of a conversation: the notes above this one, as far up
    /// as they're here, the note itself and its replies. Never waits for a
    /// relay (`open_feed` goes looking for the rest).
    pub async fn stored_thread(&self, id: EventId) -> Vec<Event> {
        let Some(focus) = self.event(&id).await else { return Vec::new() };
        let mut out: Vec<Event> = vec![focus];
        while let Some(parent) = out.last().and_then(reply_parent) {
            if out.len() > 40 || out.iter().any(|e| e.id == parent.id) {
                break;
            }
            let Some(e) = self.event(&parent.id).await else { break };
            out.push(e);
        }
        let mut seen: HashSet<EventId> = out.iter().map(|e| e.id).collect();
        for filter in thread_replies(id) {
            let found = self.store.query(filter.limit(300)).await.unwrap_or_default();
            out.extend(found.into_iter().filter(|e| seen.insert(e.id)));
        }
        out
    }

    /// Open a feed: build its filters and start the relay subscription.
    /// How many notifications arrived after `since` (from the local store:
    /// instant). Your own events, muted people and anything the column would
    /// collapse don't count. Stops counting at 100.
    pub async fn unread_notifications(&self, since: Timestamp) -> usize {
        let Some(me) = self.account().await else { return 0 };
        let filter = notification_filter(me).since(since + 1u64).limit(300);
        let events = self.store.query(filter).await.unwrap_or_default();
        let policy = FeedKind::Notifications.policy();
        let mut n = 0;
        for e in events.iter().filter(|e| e.pubkey != me) {
            if matches!(self.judge(e, policy, None).await, nm_trust::verdict::Verdict::Show) {
                n += 1;
                if n >= 100 {
                    break;
                }
            }
        }
        n
    }

    pub async fn open_feed(self: &Arc<Self>, kind: FeedKind) -> Result<Feed, CoreError> {
        self.open_feed_as(kind, None).await
    }

    /// Open a feed as seen by another of your saved accounts (a pinned
    /// column): its follows, its notifications, `$me` = that account. Only
    /// public data is read, so its signer isn't needed; private columns
    /// (messages, bookmarks) always belong to the active account.
    pub async fn open_feed_as(self: &Arc<Self>, kind: FeedKind, pinned: Option<PublicKey>) -> Result<Feed, CoreError> {
        let active = self.account().await.ok_or(CoreError::SignedOut)?;
        let account = match pinned {
            Some(pk) if self.accounts.read().await.all().contains(&pk) && kind.pinnable() => pk,
            _ => active,
        };
        // Custom columns: sources with variables resolved, and the relays
        // any of them pin.
        let spec_sources = match &kind {
            FeedKind::Spec(s) => self.spec_filters(&account, s).await?,
            _ => Vec::new(),
        };
        let filters: Vec<Filter> = match &kind {
            FeedKind::Following | FeedKind::Articles => {
                let mut authors = self.wait_for_follows(&account, Duration::from_secs(8)).await;
                authors.push(account);
                let kinds = if kind == FeedKind::Following {
                    vec![Kind::TextNote, Kind::Repost, Kind::GenericRepost, Kind::from(KIND_VOICE)]
                } else {
                    vec![Kind::LongFormTextNote]
                };
                vec![Filter::new().authors(authors).kinds(kinds)]
            }
            FeedKind::Conversations => {
                let mut authors = self.wait_for_follows(&account, Duration::from_secs(8)).await;
                authors.push(account);
                vec![Filter::new().authors(authors).kinds([
                    Kind::TextNote,
                    Kind::Comment,
                    Kind::from(KIND_VOICE_REPLY),
                ])]
            }
            FeedKind::Notifications => vec![notification_filter(account)],
            FeedKind::Profile(pk) => {
                // Their profile and relay list, so names and outbox work.
                let lists = Filter::new().author(*pk).kinds([
                    Kind::Metadata,
                    Kind::RelayList,
                    Kind::BlossomServerList,
                    Kind::Custom(crate::KIND_ACTIVE_THEME),
                ]);
                let core = self.clone();
                tokio::spawn(async move {
                    if let Ok(events) = core.ask(lists, Duration::from_secs(8)).await {
                        core.announce(events.into_iter().collect());
                    }
                });
                vec![Filter::new().author(*pk).kinds([
                    Kind::TextNote,
                    Kind::Repost,
                    Kind::GenericRepost,
                    Kind::LongFormTextNote,
                ])]
            }
            FeedKind::Thread(id) => {
                // The conversation leading to the note (its ancestors, each
                // fetched from where its tag says it lives), the note, and
                // the replies to it.
                let chain = self.thread_ancestors(*id).await;
                let focus = *id;
                let mut filters = vec![Filter::new().ids(chain.iter().copied().chain([focus]))];
                filters.extend(thread_replies(focus));
                filters
            }
            FeedKind::Hashtag(tag) => {
                vec![Filter::new().hashtag(tag).kinds([Kind::TextNote, Kind::Comment, Kind::from(KIND_VOICE)])]
            }
            FeedKind::Search(text) => {
                vec![Filter::new().search(text).kinds([Kind::TextNote, Kind::Comment, Kind::LongFormTextNote])]
            }
            FeedKind::Spec(_) => spec_sources.iter().map(|s| s.filter.clone()).collect(),
            FeedKind::Bookmarks => {
                let ids: Vec<EventId> = self.bookmarks().await.unwrap_or_default().into_iter().collect();
                if ids.is_empty() {
                    Vec::new()
                } else {
                    let core = self.clone();
                    let wanted = ids.clone();
                    tokio::spawn(async move {
                        core.fetch_by_ids(&wanted, &[]).await;
                    });
                    vec![Filter::new().ids(ids)]
                }
            }
        };

        let replies = match kind {
            FeedKind::Following => Some(false),
            FeedKind::Conversations => Some(true),
            _ => None,
        };
        let spec = match &kind {
            FeedKind::Spec(s) => Some((**s).clone()),
            _ => None,
        };
        let mut feed = Feed {
            kind: kind.clone(),
            filters: filters.clone(),
            only: spec_sources.iter().map(|s| s.only.clone()).collect(),
            replies,
            spec,
            subscription: Default::default(),
            closed: Default::default(),
            semantic: Default::default(),
            rule: None,
        };
        if let Some(rule) = feed.spec.as_ref().and_then(|s| s.rule.clone()) {
            feed.rule = self.classifier_rule(&rule).await;
        }
        // A semantic filter: right away if the model is here, else after it
        // downloads (the first time only).
        if let Some(ai) = feed.spec.as_ref().and_then(|s| s.ai.clone()) {
            let slot = feed.semantic.clone();
            let core = self.clone();
            let set = move |m: crate::semantic::Embedder| {
                if let Ok(mut s) = slot.write() {
                    *s = crate::semantic::SemanticFilter::new(m, &ai).map(Arc::new);
                }
            };
            match self.embedder().await {
                Some(m) => set(m),
                None => {
                    tokio::spawn(async move {
                        match core.ensure_embedder().await {
                            Ok(m) => {
                                set(m);
                                let _ = core.events.send(crate::CoreEvent::SemanticReady);
                            }
                            Err(e) => tracing::warn!("semantic filter unavailable: {e}"),
                        }
                    });
                }
            }
        }
        let since = kind.backfill().map(|d| Timestamp::now() - d);
        // Custom-column sources that name relays are subscribed there; the
        // rest go through outbox routing like any other column.
        let pinned_at: HashSet<usize> =
            spec_sources.iter().enumerate().filter(|(_, s)| !s.relays.is_empty()).map(|(i, _)| i).collect();
        let pinned: Vec<(Filter, Vec<RelayUrl>)> = spec_sources
            .into_iter()
            .filter(|s| !s.relays.is_empty())
            .map(|s| (s.filter.limit(self.live_limit()), s.relays))
            .collect();
        let live: Vec<Filter> = filters
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !pinned_at.contains(i))
            .map(|(_, f)| f)
            .map(|f| {
                let f = f.limit(self.live_limit());
                match since {
                    Some(t) => f.since(t),
                    None => f,
                }
            })
            .collect();
        if (live.is_empty() && pinned.is_empty()) || kind == FeedKind::Bookmarks {
            // Nothing live to follow (bookmarks are fetched once, by id).
            return Ok(feed);
        }
        let (core, slot) = (self.clone(), feed.subscription.clone());
        let is_search = matches!(kind, FeedKind::Search(_));
        let closed = feed.closed.clone();
        tokio::spawn(async move {
            let started = std::time::Instant::now();
            // Sources that name their own relays are asked there only.
            for (filter, relays) in &pinned {
                let relays = core.visit_relays(relays.iter().cloned(), 8, crate::visits::Stay::Live).await;
                if relays.is_empty() {
                    continue;
                }
                let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
                match core.client.subscribe(target).await {
                    Ok(output) => slot.lock().unwrap().push(output.id().clone()),
                    Err(e) => tracing::warn!("couldn't subscribe to a pinned source: {e}"),
                }
            }
            let search_relays = if is_search { core.search_relays().await } else { Vec::new() };
            if !live.is_empty() {
                // Search relays are yours (Settings): asked by name only.
                for r in &search_relays {
                    let _ = core.client.add_relay(r.clone()).capabilities(RelayCapabilities::GOSSIP).await;
                    let _ = core.client.try_connect_relay(r.clone(), Duration::from_secs(3)).await;
                }
                // Outbox routing waits (up to a few seconds) for relay lists
                // to sync. Ask your own relays straight away meanwhile, so
                // new posts start arriving at once; the store drops the
                // duplicates when both answer.
                if !is_search {
                    let mine: Vec<RelayUrl> =
                        core.user_relays.read().await.iter().filter_map(|r| RelayUrl::parse(r).ok()).take(5).collect();
                    if !mine.is_empty() {
                        let target = ReqTarget::manual(mine.iter().map(|r| (r.clone(), live.clone())));
                        match core.client.subscribe(target).await {
                            Ok(output) => {
                                tracing::debug!("{kind:?} asked your relays in {:?}", started.elapsed());
                                slot.lock().unwrap().push(output.id().clone());
                            }
                            Err(e) => tracing::debug!("couldn't ask your relays for {kind:?}: {e}"),
                        }
                    }
                }
                let target = if is_search {
                    ReqTarget::manual(search_relays.iter().map(|r| (r.clone(), live.clone())))
                } else {
                    ReqTarget::auto(live.clone())
                };
                match core.client.subscribe(target).await {
                    Ok(output) => {
                        tracing::debug!("{kind:?} subscribed in {:?}", started.elapsed());
                        slot.lock().unwrap().push(output.id().clone());
                    }
                    Err(e) => tracing::warn!("couldn't subscribe to {kind:?}: {e}"),
                }
            }

            // Catch up regularly. Relays close subscriptions (rate limits,
            // restarts) and connections die quietly (sleep, network change);
            // a short "anything newer?" fetch keeps the column current either way.
            let mut last = Timestamp::now();
            loop {
                tokio::time::sleep(CATCH_UP_EVERY).await;
                if closed.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let since = last - Duration::from_secs(120);
                last = Timestamp::now();
                let mut found: Vec<Event> = Vec::new();
                if !live.is_empty() {
                    let filters: Vec<Filter> = live.iter().map(|f| f.clone().since(since).limit(200)).collect();
                    let target = if is_search {
                        ReqTarget::manual(search_relays.iter().map(|r| (r.clone(), filters.clone())))
                    } else {
                        ReqTarget::auto(filters)
                    };
                    match core.ask(target, Duration::from_secs(20)).await {
                        Ok(events) => found.extend(events),
                        Err(e) => tracing::info!("{kind:?}: catch-up failed: {e}"),
                    }
                }
                for (filter, relays) in &pinned {
                    let f = filter.clone().since(since).limit(200);
                    let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![f.clone()])));
                    if let Ok(events) = core.ask(target, Duration::from_secs(20)).await {
                        found.extend(events);
                    }
                }
                if !found.is_empty() {
                    tracing::debug!("{kind:?}: catch-up found {} events", found.len());
                    core.announce(found);
                }
            }
        });
        Ok(feed)
    }

    pub async fn close_feed(&self, feed: &Feed) {
        feed.closed.store(true, std::sync::atomic::Ordering::Relaxed);
        let ids = std::mem::take(&mut *feed.subscription.lock().unwrap());
        for id in ids {
            let _ = self.client.unsubscribe(&id).await;
        }
    }

    /// A page of a feed from the local store, newest first.
    /// Ask relays for the feed's events before `until` (scrolling back past
    /// what's stored). They land in the store; read them with `feed_page`.
    pub async fn fetch_older(self: &Arc<Self>, feed: &Feed, until: Timestamp) {
        if feed.kind == FeedKind::Bookmarks || feed.filters.is_empty() {
            return;
        }
        let filters: Vec<Filter> = feed.filters.iter().map(|f| f.clone().until(until).limit(500)).collect();
        let target = if matches!(feed.kind, FeedKind::Search(_)) {
            let relays = self.search_relays().await;
            ReqTarget::manual(relays.iter().map(|r| (r.clone(), filters.clone())))
        } else {
            ReqTarget::auto(filters)
        };
        match self.ask(target, Duration::from_secs(8)).await {
            Ok(events) => tracing::debug!("{:?}: {} older events", feed.kind, events.len()),
            Err(e) => tracing::debug!("{:?}: couldn't fetch older events: {e}", feed.kind),
        }
    }

    pub async fn feed_page(&self, feed: &Feed, until: Option<Timestamp>, limit: usize) -> Vec<Event> {
        let mut seen = HashSet::new();
        let mut out: Vec<Event> = Vec::new();
        // When filtering replies in or out, look further back to fill the page.
        let fetch = if feed.wants_semantic() || feed.only.iter().any(Option::is_some) {
            limit * 10
        } else if feed.replies.is_some() || feed.spec.is_some() {
            limit * 4
        } else {
            limit
        };
        for (i, f) in feed.filters.iter().enumerate() {
            let mut filter = f.clone().limit(fetch);
            if let Some(until) = until {
                filter = filter.until(until);
            }
            match self.store.query(filter).await {
                Ok(events) => out.extend(
                    events
                        .into_iter()
                        .filter(|e| feed.allows(i, e))
                        .filter(|e| feed.replies.is_none_or(|want| is_reply(e) == want))
                        .filter(|e| feed.spec.as_ref().is_none_or(|s| s.passes(e)))
                        .filter(|e| feed.passes_semantic(e))
                        .filter(|e| feed.passes_rule(e))
                        .filter(|e| seen.insert(e.id)),
                ),
                Err(e) => tracing::warn!("store query failed: {e}"),
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
        out.truncate(limit);
        out
    }

    /// NIP-50 search relays: your kind 10007 list, or sensible defaults.
    pub async fn search_relays(&self) -> Vec<RelayUrl> {
        if let Some(me) = self.account().await
            && let Ok(lists) = self.store.query(Filter::new().author(me).kind(Kind::SearchRelays).limit(1)).await
            && let Some(list) = lists.into_iter().next()
        {
            let mine: Vec<RelayUrl> = list
                .tags
                .iter()
                .filter(|t| t.kind() == "relay")
                .filter_map(|t| t.content())
                .filter_map(|u| RelayUrl::parse(u).ok())
                .collect();
            if !mine.is_empty() {
                return mine;
            }
        }
        crate::DEFAULT_SEARCH_RELAYS.iter().filter_map(|u| RelayUrl::parse(u).ok()).collect()
    }

    /// People whose profile matches `text`: local first, then search relays.
    pub async fn search_people(self: &Arc<Self>, text: &str, limit: usize) -> Vec<Event> {
        let local = Filter::new().search(text).kind(Kind::Metadata).limit(limit);
        let mut found: Vec<Event> =
            self.store.query(local.clone()).await.map(|s| s.into_iter().collect()).unwrap_or_default();
        if found.len() < limit {
            let relays = self.search_relays().await;
            let target = ReqTarget::manual(relays.into_iter().map(|r| (r, vec![local.clone()])));
            if let Ok(events) = self.ask(target, Duration::from_secs(4)).await {
                let events: Vec<Event> = events.into_iter().collect();
                self.announce(events.clone());
                for e in events {
                    if !found.iter().any(|f| f.pubkey == e.pubkey) {
                        found.push(e);
                    }
                }
            }
        }
        // People in your network first.
        let mut scored: Vec<(u8, Event)> = Vec::new();
        for e in found {
            let rank = self.score(&e.pubkey).await.rank;
            scored.push((rank, e));
        }
        scored.sort_by_key(|s| std::cmp::Reverse(s.0));
        scored.into_iter().map(|(_, e)| e).take(limit).collect()
    }

    /// Newest profile (kind 0) for each pubkey that's in the store.
    pub async fn profiles(&self, pubkeys: &[PublicKey]) -> Vec<Event> {
        if pubkeys.is_empty() {
            return Vec::new();
        }
        let filter = Filter::new().authors(pubkeys.iter().copied()).kind(Kind::Metadata);
        self.store.query(filter).await.map(|s| s.into_iter().collect()).unwrap_or_default()
    }

    /// Profiles for these keys, fetching missing ones first (waits up to 5 s).
    pub async fn ensure_profiles(self: &Arc<Self>, pubkeys: &[PublicKey]) -> Vec<Event> {
        let have = self.profiles(pubkeys).await;
        let missing: Vec<PublicKey> =
            pubkeys.iter().filter(|p| !have.iter().any(|e| e.pubkey == **p)).copied().collect();
        if missing.is_empty() {
            return have;
        }
        self.gather_profiles(missing).await;
        self.profiles(pubkeys).await
    }

    /// Ask for these profiles along with whatever others are wanted right
    /// now (one request for the lot), and not for ones already being asked
    /// for or just not found. Returns when they've been answered.
    async fn gather_profiles(self: &Arc<Self>, missing: Vec<PublicKey>) {
        let core = self.clone();
        self.profile_batch
            .ask(missing, move |people: Vec<PublicKey>| {
                let core = core.clone();
                async move {
                    let mut relays = core.bootstrap_relays.clone();
                    relays.extend(core.discovery_relays.iter().cloned());
                    relays.sort();
                    relays.dedup();
                    let filter = Filter::new().authors(people.iter().copied()).kind(Kind::Metadata);
                    // Their own relays (outbox), and at the same time the
                    // bootstrap and discovery relays, for people whose relay
                    // list isn't known (they can't be routed to).
                    let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
                    let (routed, direct) = tokio::join!(
                        core.ask_quietly(filter.clone(), Duration::from_secs(8)),
                        core.ask_quietly(target, Duration::from_secs(6)),
                    );
                    let mut events: Vec<Event> = Vec::new();
                    for found in [routed, direct].into_iter().flatten() {
                        events.extend(found);
                    }
                    let got: HashSet<PublicKey> = events.iter().map(|e| e.pubkey).collect();
                    if !events.is_empty() {
                        core.announce(events);
                    }
                    got
                }
            })
            .await;
    }

    /// Ask relays for profiles we don't have yet. Fire-and-forget; results
    /// arrive through the normal stored-event path.
    pub fn fetch_missing_profiles(self: &Arc<Self>, pubkeys: Vec<PublicKey>) {
        let core = self.clone();
        tokio::spawn(async move {
            let have: HashSet<PublicKey> = core.profiles(&pubkeys).await.iter().map(|e| e.pubkey).collect();
            let missing: Vec<PublicKey> = pubkeys.into_iter().filter(|p| !have.contains(p)).collect();
            core.gather_profiles(missing).await;
        });
    }
}

/// The name to show for a profile event: display_name, then name.
/// Ditto avatar shape: a single emoji in kind 0's `shape` field (NIP-24
/// extension). `None` (a circle) when absent or invalid.
pub fn avatar_shape(profile: &Event) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(&profile.content).ok()?;
    let shape = v.get("shape")?.as_str()?.trim();
    let valid = !shape.is_empty() && shape.len() <= 20 && !shape.is_ascii() && !shape.chars().any(char::is_whitespace);
    valid.then(|| shape.to_string())
}

pub fn display_name(profile: &Event) -> Option<String> {
    let meta = Metadata::from_json(&profile.content).ok()?;
    meta.display_name
        .filter(|s| !s.trim().is_empty())
        .or(meta.name.filter(|s| !s.trim().is_empty()))
        .map(|s| plain_name(&s))
        .filter(|s| !s.is_empty())
}

/// A name as it is shown: on one line, without the invisible characters
/// that reorder text or hide in it. Names are set by their owners and are
/// placed inside our own sentences ("… reposted", "Zap …"), where a
/// right-to-left override or a zero-width character lets one name pass
/// for another or rearrange the line around it.
fn plain_name(name: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in name.chars() {
        let invisible = matches!(
            c,
            '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{061c}'
        );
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
    out.chars().take(64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_their_invisible_characters() {
        // A right-to-left override, a zero-width space and a line break.
        assert_eq!(plain_name("  Ed\u{202e}gar\u{200b} \n Poe "), "Edgar Poe");
        assert_eq!(plain_name("\u{202e}\u{200b}"), "");
        assert_eq!(plain_name("حسن"), "حسن");
    }

    #[test]
    fn resolves_links_and_refuses_secret_keys() {
        let keys = Keys::generate();
        let npub = keys.public_key().to_bech32().unwrap();
        assert_eq!(
            resolve_link(&format!("nostr:{npub}")),
            Some(LinkTarget::Profile { pubkey: keys.public_key(), relays: vec![] })
        );
        let nsec = keys.secret_key().to_bech32().unwrap();
        assert_eq!(resolve_link(&format!("nostr:{nsec}")), Some(LinkTarget::SecretKey));
        let note = EventId::from_byte_array([0; 32]).to_bech32().unwrap();
        assert!(matches!(resolve_link(&note), Some(LinkTarget::Event { .. })));
        assert_eq!(resolve_link("nostr:garbage"), None);
    }

    #[test]
    fn njump_pages_are_the_post_they_show() {
        let keys = Keys::generate();
        let npub = keys.public_key().to_bech32().unwrap();
        let person = Some(LinkTarget::Profile { pubkey: keys.public_key(), relays: vec![] });
        for link in [
            format!("https://njump.me/{npub}"),
            format!("https://njump.to/{npub}"),
            format!("http://www.njump.me/{npub}/"),
            format!("https://NJUMP.to/{npub}?lang=en#top"),
            format!("nostr://{npub}"),
            format!("NOSTR:{npub}"),
        ] {
            assert_eq!(resolve_link(&link), person, "{link}");
        }
        for link in [
            format!("https://njump.me.evil.example/{npub}"),
            format!("https://evil.example/njump.me/{npub}"),
            format!("https://njump.me@evil.example/{npub}"),
            "https://njump.me/".into(),
            "https://njump.me".into(),
            "https://njump.me/someone@example.com".into(),
            "https://njump.me/npub1broken".into(),
            "https://é".into(),
        ] {
            assert_eq!(resolve_link(&link), None, "{link}");
        }
        let nsec = keys.secret_key().to_bech32().unwrap();
        assert_eq!(resolve_link(&format!("https://njump.me/{nsec}")), Some(LinkTarget::SecretKey));
    }

    #[test]
    fn stream_pages_are_the_stream_they_show() {
        let pk = Keys::generate().public_key();
        let naddr = |kind: u16| Coordinate::new(Kind::from(kind), pk).identifier("s1").to_bech32().unwrap();
        let stream = naddr(30311);
        for link in [
            format!("https://zap.stream/{stream}"),
            format!("https://www.zap.stream/{stream}/"),
            format!("https://ZAP.stream/{stream}?utm=1#chat"),
            format!("https://shosho.live/live/{stream}"),
        ] {
            assert_eq!(stream_code(&link), Some(stream.as_str()), "{link}");
            assert!(matches!(resolve_link(&link), Some(LinkTarget::Address(c)) if c.kind.as_u16() == 30311), "{link}");
            // Only a click opens it here: in a note it's still a link.
            assert_eq!(nostr_code(&link), None, "{link}");
        }
        for link in [
            "https://zap.stream/".into(),
            "https://shosho.live/rod".into(),
            format!("https://shosho.live/clips/{stream}"),
            format!("https://zap.stream/{}", naddr(30023)),
            format!("https://zap.stream/{}", pk.to_bech32().unwrap()),
            format!("https://zap.stream.evil.example/{stream}"),
            format!("https://zap.stream@evil.example/{stream}"),
            format!("https://evil.example/zap.stream/{stream}"),
        ] {
            assert_eq!(resolve_link(&link), None, "{link}");
        }
    }

    #[test]
    fn finds_the_direct_parent() {
        let k = Keys::generate();
        let id = |n: u8| EventId::from_byte_array([n; 32]).to_hex();
        let note = |tags: Vec<Vec<String>>| {
            EventBuilder::new(Kind::TextNote, "x")
                .tags(tags.into_iter().map(|t| Tag::parse(t).unwrap()))
                .finalize(&k)
                .unwrap()
        };
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Marked: the "reply" tag wins, mentions never count.
        let marked = note(vec![
            v(&["e", &id(1), "", "root"]),
            v(&["e", &id(2), "wss://r.example", "reply", &k.public_key().to_hex()]),
            v(&["e", &id(3), "", "mention"]),
        ]);
        let p = reply_parent(&marked).unwrap();
        assert_eq!(p.id.to_hex(), id(2));
        assert_eq!(p.relay.unwrap().to_string(), "wss://r.example");
        assert_eq!(p.author, Some(k.public_key()));
        // Only a root: a direct reply to the root.
        assert_eq!(reply_parent(&note(vec![v(&["e", &id(1), "", "root"])])).unwrap().id.to_hex(), id(1));
        // Legacy positional: the last unmarked.
        let legacy = note(vec![v(&["e", &id(1)]), v(&["e", &id(2)]), v(&["e", &id(3), "", "mention"])]);
        assert_eq!(reply_parent(&legacy).unwrap().id.to_hex(), id(2));
        // A comment's parent is the lowercase e, whatever the tag order.
        let comment = EventBuilder::new(Kind::Comment, "x")
            .tags([
                Tag::parse(v(&["e", &id(5), "", &k.public_key().to_hex()])).unwrap(),
                Tag::parse(v(&["E", &id(1)])).unwrap(),
            ])
            .finalize(&k)
            .unwrap();
        assert_eq!(reply_parent(&comment).unwrap().id.to_hex(), id(5));
        assert!(reply_parent(&note(vec![v(&["e", &id(3), "", "mention"])])).is_none());
    }

    #[test]
    fn finds_reply_parents_for_notes_and_comments() {
        let k = Keys::generate();
        let root = EventBuilder::new(Kind::TextNote, "root").finalize(&k).unwrap();
        let reply = TextNoteReplyBuilder::new("re", &root).into_event_builder().finalize(&k).unwrap();
        assert_eq!(reply_parents(&reply), vec![root.id]);
        let comment = CommentBuilder::new("c", CommentTarget::event(root.id, root.kind, Some(root.pubkey), None))
            .into_event_builder()
            .finalize(&k)
            .unwrap();
        assert!(reply_parents(&comment).contains(&root.id));
    }

    #[test]
    fn tells_replies_from_notes() {
        let k = Keys::generate();
        let root = EventBuilder::new(Kind::TextNote, "root").finalize(&k).unwrap();
        let note = |tags: Vec<Tag>| EventBuilder::new(Kind::TextNote, "x").tags(tags).finalize(&k).unwrap();
        assert!(!is_reply(&root));
        let marked = TextNoteReplyBuilder::new("re", &root).into_event_builder().finalize(&k).unwrap();
        assert!(is_reply(&marked));
        assert!(is_reply(&note(vec![Tag::event(root.id)])), "legacy unmarked e tag");
        assert!(!is_reply(&note(vec![Tag::parse(["e", &root.id.to_hex(), "", "mention"]).unwrap()])));
        assert!(!is_reply(&note(vec![Tag::parse(["q", &root.id.to_hex()]).unwrap()])), "a quote is a new note");
        let comment = CommentBuilder::new("c", CommentTarget::event(root.id, root.kind, Some(root.pubkey), None))
            .into_event_builder()
            .finalize(&k)
            .unwrap();
        assert!(is_reply(&comment));
    }

    #[test]
    fn avatar_shapes() {
        let k = Keys::generate();
        let p = |c: &str| EventBuilder::new(Kind::Metadata, c).finalize(&k).unwrap();
        assert_eq!(avatar_shape(&p(r#"{"shape":"🔷"}"#)).as_deref(), Some("🔷"));
        assert_eq!(avatar_shape(&p(r#"{"shape":"square"}"#)), None, "not an emoji");
        assert_eq!(avatar_shape(&p(r#"{"name":"x"}"#)), None);
    }

    #[test]
    fn parses_feed_names() {
        let pk = Keys::generate().public_key();
        assert_eq!(FeedKind::parse(&format!("profile:{}", pk.to_hex())), Some(FeedKind::Profile(pk)));
        assert_eq!(FeedKind::parse("hashtag:Nostr"), Some(FeedKind::Hashtag("nostr".into())));
        assert!(FeedKind::parse("thread:nothex").is_none());
        assert!(FeedKind::Thread(EventId::from_byte_array([0; 32])).ascending());
    }

    #[test]
    fn display_name_prefers_display_name_and_trims() {
        let keys = Keys::generate();
        let e = EventBuilder::new(Kind::Metadata, r#"{"name":"raven","display_name":"  Derek  "}"#)
            .finalize(&keys)
            .unwrap();
        assert_eq!(display_name(&e).as_deref(), Some("Derek"));
        let e = EventBuilder::new(Kind::Metadata, r#"{"name":"raven","display_name":""}"#).finalize(&keys).unwrap();
        assert_eq!(display_name(&e).as_deref(), Some("raven"));
        let e = EventBuilder::new(Kind::Metadata, "not json").finalize(&keys).unwrap();
        assert_eq!(display_name(&e), None);
    }
}
