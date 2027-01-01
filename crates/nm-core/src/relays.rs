//! Your relay configuration:
//! - NIP-65 (kind 10002): outbox (write) and inbox (read) relays. One `r` tag
//!   per relay, marked `read`, `write`, or unmarked for both.
//! - Kind 10050: where people should send you DMs.
//! - Kind 10007: NIP-50 search relays.
//! - Broadcast relays (local): every post is also sent there.
//! - Indexer relays (local): where profiles and relay lists are looked up.
//!
//! Lists are edited one entry at a time; every other entry is kept.

use std::sync::Arc;
use std::time::Duration;

use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;
use serde::Serialize;

use crate::pow::MiningJob;
use crate::{Core, CoreError, CoreEvent, PowChoice, Published};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayList {
    Outbox,
    Inbox,
    Dm,
    Search,
    Broadcast,
    Indexer,
    Blocked,
}

impl RelayList {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "outbox" => Self::Outbox,
            "inbox" => Self::Inbox,
            "dm" => Self::Dm,
            "search" => Self::Search,
            "broadcast" => Self::Broadcast,
            "indexer" => Self::Indexer,
            "blocked" => Self::Blocked,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RelayConfig {
    pub outbox: Vec<String>,
    pub inbox: Vec<String>,
    pub dm: Vec<String>,
    pub search: Vec<String>,
    pub broadcast: Vec<String>,
    pub indexer: Vec<String>,
    /// Your blocked relays (NIP-51 kind 10006): never connected to.
    pub blocked: Vec<String>,
}

/// Read and write relays from a kind 10002 list.
pub fn nip65_sets(list: &Event) -> (Vec<String>, Vec<String>) {
    let (mut write, mut read) = (Vec::new(), Vec::new());
    for t in list.tags.iter().filter(|t| t.kind() == "r") {
        let s = t.as_slice();
        let Some(url) = s.get(1) else { continue };
        match s.get(2).map(String::as_str) {
            Some("read") => read.push(url.clone()),
            Some("write") => write.push(url.clone()),
            _ => {
                read.push(url.clone());
                write.push(url.clone());
            }
        }
    }
    (write, read)
}

/// Change one relay's outbox/inbox membership in kind 10002 tags, keeping all
/// other tags. A relay in both becomes unmarked; in neither, it's removed.
/// The same relay, however it's written: case in the host, a trailing slash.
fn same_relay(a: &str, b: &str) -> bool {
    let norm = |u: &str| {
        let u = u.trim();
        RelayUrl::parse(u).map(|r| r.to_string()).unwrap_or_else(|_| u.to_string()).trim_end_matches('/').to_string()
    };
    norm(a) == norm(b)
}

pub fn edit_nip65(tags: &[Tag], url: &str, list: RelayList, add: bool) -> Vec<Tag> {
    let same = |t: &Tag| t.kind() == "r" && t.content().is_some_and(|u| same_relay(u, url));
    let current = tags.iter().find(|t| same(t)).map(|t| t.as_slice().get(2).cloned().unwrap_or_default());
    let (mut write, mut read) = match current.as_deref() {
        Some("read") => (false, true),
        Some("write") => (true, false),
        Some(_) => (true, true),
        None => (false, false),
    };
    match list {
        RelayList::Outbox => write = add,
        RelayList::Inbox => read = add,
        _ => {}
    }
    let mut out: Vec<Tag> = tags.iter().filter(|t| !same(t)).cloned().collect();
    let tag = match (write, read) {
        (true, true) => Some(Tag::parse(["r", url]).expect("valid r tag")),
        (true, false) => Some(Tag::parse(["r", url, "write"]).expect("valid r tag")),
        (false, true) => Some(Tag::parse(["r", url, "read"]).expect("valid r tag")),
        (false, false) => None,
    };
    out.extend(tag);
    out
}

/// Add or remove one `relay` tag (kinds 10050, 10007), keeping the rest.
pub fn edit_relay_tags(tags: &[Tag], url: &str, add: bool) -> Vec<Tag> {
    let same = |t: &Tag| t.kind() == "relay" && t.content().is_some_and(|u| same_relay(u, url));
    let mut out: Vec<Tag> = tags.iter().filter(|t| !same(t)).cloned().collect();
    if add {
        out.push(Tag::parse(["relay", url]).expect("valid relay tag"));
    }
    out
}

pub(crate) fn relay_tags(e: &Event) -> Vec<String> {
    e.tags.iter().filter(|t| t.kind() == "relay").filter_map(|t| t.content().map(str::to_string)).collect()
}

impl Core {
    /// Your outbox (write) and DM relays, from the lists in the store.
    pub(crate) async fn own_relays(&self, me: &PublicKey) -> Vec<RelayUrl> {
        let mut out: Vec<RelayUrl> = Vec::new();
        let lists = Filter::new().author(*me).kinds([Kind::RelayList, Kind::InboxRelays]);
        for e in self.store.query(lists).await.map(|s| s.into_iter().collect::<Vec<_>>()).unwrap_or_default() {
            let urls: Vec<String> = if e.kind == Kind::RelayList { nip65_sets(&e).0 } else { relay_tags(&e) };
            for u in urls {
                if let Ok(r) = RelayUrl::parse(&u)
                    && !out.contains(&r)
                    && out.len() < 12
                {
                    out.push(r);
                }
            }
        }
        out
    }

    async fn my_list(&self, kind: Kind) -> Option<Event> {
        let me = self.account().await?;
        self.store.query(Filter::new().author(me).kind(kind).limit(1)).await.ok()?.into_iter().next()
    }

    pub async fn relay_config(&self) -> RelayConfig {
        let mut c = RelayConfig::default();
        if let Some(list) = self.my_list(Kind::RelayList).await {
            (c.outbox, c.inbox) = nip65_sets(&list);
        }
        if let Some(list) = self.my_list(Kind::InboxRelays).await {
            c.dm = relay_tags(&list);
        }
        if let Some(list) = self.my_list(Kind::SearchRelays).await {
            c.search = relay_tags(&list);
        }
        if let Some(list) = self.my_list(Kind::Custom(10006)).await {
            c.blocked = relay_tags(&list);
        }
        let prefs = self.prefs.read().await;
        c.broadcast = prefs.broadcast_relays.clone();
        c.indexer = if prefs.indexer_relays.is_empty() {
            self.discovery_relays.iter().map(|r| r.to_string()).collect()
        } else {
            prefs.indexer_relays.clone()
        };
        c
    }

    /// Add or remove one relay in one of your lists.
    pub async fn edit_relay_list(
        self: &Arc<Self>,
        list: RelayList,
        url: &str,
        add: bool,
    ) -> Result<Option<Published>, CoreError> {
        let url = RelayUrl::parse(url.trim())
            .map_err(|_| CoreError::Relays("that isn't a relay address (wss://…)".into()))?;
        let url = url.to_string();
        match list {
            RelayList::Broadcast | RelayList::Indexer => {
                let mut prefs = self.prefs().await;
                let v =
                    if list == RelayList::Broadcast { &mut prefs.broadcast_relays } else { &mut prefs.indexer_relays };
                if list == RelayList::Indexer && v.is_empty() {
                    *v = self.discovery_relays.iter().map(|r| r.to_string()).collect();
                }
                v.retain(|u| u != &url);
                if add {
                    v.push(url.clone());
                }
                self.set_prefs(prefs).await?;
                if add {
                    let caps = if list == RelayList::Indexer {
                        RelayCapabilities::DISCOVERY
                    } else {
                        RelayCapabilities::WRITE
                    };
                    let _ = self.client.add_relay(url.as_str()).capabilities(caps).await;
                }
                return Ok(None);
            }
            _ => {}
        }
        if !self.lists_ready().await {
            return Err(CoreError::Publish(
                "your relay lists haven't loaded yet, so changing them now could erase them. Try again in a moment."
                    .into(),
            ));
        }
        let kind = match list {
            RelayList::Outbox | RelayList::Inbox => Kind::RelayList,
            RelayList::Dm => Kind::InboxRelays,
            RelayList::Blocked => Kind::Custom(10006),
            _ => Kind::SearchRelays,
        };
        let current = self.my_list(kind).await;
        let tags: Vec<Tag> = current.as_ref().map(|e| e.tags.iter().cloned().collect()).unwrap_or_default();
        let new_tags = match list {
            RelayList::Outbox | RelayList::Inbox => edit_nip65(&tags, &url, list, add),
            _ => edit_relay_tags(&tags, &url, add),
        };
        let content = current.map(|e| e.content).unwrap_or_default();
        let published =
            self.publish(EventBuilder::new(kind, content).tags(new_tags), PowChoice::Off, MiningJob::new()).await?;
        if list == RelayList::Blocked {
            self.load_blocked_relays().await;
        } else {
            self.refresh_own_auth_relays().await;
        }
        Ok(Some(published))
    }

    /// Tell relay sign-in which relays are yours: every relay in your relay
    /// lists (10002 read and write, 10050, 10007) and the ones in Settings.
    pub(crate) async fn refresh_own_auth_relays(&self) {
        let mut own: Vec<String> =
            crate::settings::SavedRelays::load(&self.store, &self.data_dir).await.map(|s| s.relays).unwrap_or_default();
        if let Some(me) = self.account().await {
            let lists = Filter::new().author(me).kinds([Kind::RelayList, Kind::InboxRelays, Kind::SearchRelays]);
            for e in self.store.query(lists).await.map(|s| s.into_iter().collect::<Vec<_>>()).unwrap_or_default() {
                if e.kind == Kind::RelayList {
                    let (write, read) = nip65_sets(&e);
                    own.extend(write);
                    own.extend(read);
                } else {
                    own.extend(relay_tags(&e));
                }
            }
        }
        self.auth.set_own(own);
        self.reconnect_newly_allowed();
    }

    /// Relays that asked you to sign in and are allowed now: reconnect them
    /// so they ask again and get an answer.
    pub(crate) fn reconnect_newly_allowed(&self) {
        let urls: Vec<RelayUrl> = self.auth.newly_allowed().iter().filter_map(|u| RelayUrl::parse(u).ok()).collect();
        if urls.is_empty() {
            return;
        }
        let client = self.client.clone();
        tokio::spawn(async move {
            for relay in urls {
                let _ = client.disconnect_relay(&relay).await;
                let _ = client.try_connect_relay(&relay, std::time::Duration::from_secs(5)).await;
            }
        });
    }
}

/// Relays in your blocked-relays list (NIP-51 kind 10006): never
/// connected to, whatever asks for them (outbox routing, relay hints, columns).
/// The second set: relays dropped this session for delivering mostly
/// duplicate floods (see `RelayTally`); never saved.
#[derive(Debug, Default, Clone)]
pub(crate) struct BlockedRelays(
    pub Arc<std::sync::RwLock<std::collections::HashSet<RelayUrl>>>,
    pub Arc<std::sync::RwLock<std::collections::HashSet<RelayUrl>>>,
    /// How many relays are in use, and which have failed too often (see `crowd`).
    pub Arc<crate::crowd::Crowd>,
);

type Admit<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<AdmitStatus, nostr_sdk::error::Error>> + Send + 'a>>;

impl BlockedRelays {
    fn check(&self, url: &RelayUrl) -> AdmitStatus {
        if self.0.read().unwrap().contains(url) {
            AdmitStatus::rejected("in your blocked relays list")
        } else if self.1.read().unwrap().contains(url) {
            AdmitStatus::rejected("sent mostly duplicate floods this session")
        } else {
            AdmitStatus::success()
        }
    }
}

impl AdmitPolicy for BlockedRelays {
    // Every relay may join the pool. Turning one away here makes outbox
    // routing fail as a whole: it asks for each relay by name whether or
    // not it was added, and one "no such relay" fails the request for all
    // the others (a column's subscription, a catch-up). What a relay isn't
    // wanted for is connecting, so that is where it's stopped.
    fn admit_connection<'a>(&'a self, relay_url: &'a RelayUrl) -> Admit<'a> {
        let mut status = self.check(relay_url);
        if status == AdmitStatus::Success
            && let Err(why) = self.2.attempt(relay_url)
        {
            tracing::debug!("{relay_url} not connected: {why}");
            status = AdmitStatus::rejected(why);
        }
        Box::pin(async move { Ok(status) })
    }
}

impl Core {
    /// Whether a relay is in your blocked-relays list (as applied).
    pub fn relay_blocked(&self, url: &RelayUrl) -> bool {
        self.blocked_relays.0.read().unwrap().contains(url)
    }

    /// Whether a relay is one you chose: in your relay lists, or one of the
    /// relays Nevermore started with.
    pub(crate) async fn is_own_relay(&self, url: &RelayUrl) -> bool {
        let own = self.relay_config().await;
        let same = |u: &String| RelayUrl::parse(u).ok().as_ref() == Some(url);
        own.outbox
            .iter()
            .chain(&own.inbox)
            .chain(&own.dm)
            .chain(&own.search)
            .chain(&own.broadcast)
            .chain(&own.indexer)
            .any(same)
            || self.bootstrap_relays.iter().any(|r| r == url)
    }

    /// A relay sent mostly duplicate floods: stop using it this session,
    /// unless it's one of your own relays (those you chose stay).
    pub(crate) async fn penalise_relay(&self, url: &RelayUrl) {
        if self.is_own_relay(url).await {
            tracing::info!("{url} is sending duplicate floods, but it's one of your relays: kept");
            return;
        }
        tracing::info!("dropping {url} for this session: most of what it sends is duplicate floods");
        self.blocked_relays.1.write().unwrap().insert(url.clone());
        let _ = self.client.remove_relay(url).force().await;
        let _ = self.events.send(CoreEvent::TrustUpdated);
    }

    /// Relays dropped this session for floods, with how many duplicates each sent.
    pub async fn noisy_relays(&self) -> Vec<(String, u32)> {
        let urls: Vec<RelayUrl> = self.blocked_relays.1.read().unwrap().iter().cloned().collect();
        let t = self.trust.read().await;
        let mut out: Vec<(String, u32)> =
            urls.iter().map(|u| (u.to_string(), t.relays.duplicates(u.as_str()))).collect();
        out.sort();
        out
    }

    /// Use a dropped relay again (counting starts afresh).
    pub async fn forgive_relay(&self, url: &str) {
        let Ok(url) = RelayUrl::parse(url) else { return };
        self.blocked_relays.1.write().unwrap().remove(&url);
        self.trust.write().await.relays.forget(url.as_str());
        let _ = self.events.send(CoreEvent::TrustUpdated);
    }

    /// Whether a relay may be connected to: false if you blocked it, or it
    /// was dropped this session for flooding.
    pub async fn relay_is_usable(&self, url: &RelayUrl) -> bool {
        self.blocked_relays.check(url) == AdmitStatus::Success
    }

    /// Apply your blocked-relays list: refuse those relays from now on and
    /// drop any that are connected.
    pub(crate) async fn load_blocked_relays(&self) {
        let Some(me) = self.account().await else { return };
        let list = self.store.query(Filter::new().author(me).kind(Kind::Custom(10006)).limit(1)).await.ok();
        let blocked: std::collections::HashSet<RelayUrl> = list
            .and_then(|s| s.into_iter().next())
            .map(|e| relay_tags(&e).iter().filter_map(|u| RelayUrl::parse(u).ok()).collect())
            .unwrap_or_default();
        *self.blocked_relays.0.write().unwrap() = blocked.clone();
        for url in blocked {
            if matches!(self.client.relay(&url).await, Ok(Some(_))) {
                tracing::info!("disconnecting from {url}: it's in your blocked relays list");
                let _ = self.client.remove_relay(&url).force().await;
            }
        }
    }

    /// Make every relay connection afresh. For after the device slept or the
    /// app sat in the background: the connections it had are dead by then,
    /// but nothing says so until a keep-alive goes unanswered (up to a
    /// minute). Meanwhile nothing new arrives and what's on screen is old.
    /// Each relay asks again for what it was subscribed to once it's back.
    pub async fn wake(self: &Arc<Self>) {
        let rested = std::mem::take(&mut *self.rested.lock().expect("not poisoned"));
        self.bring_back(true, &rested).await;
        let core = self.clone();
        tokio::spawn(async move { core.refresh_signer().await });
    }

    /// Wake for one job in the background, a check or a reply from the
    /// shade: true once a relay is connected and the signer can be reached
    /// again. (`wake` doesn't wait for the signer, and what was signed in
    /// that moment went into its dead connection.)
    pub async fn wake_for_work(self: &Arc<Self>, within: Duration) -> bool {
        if self.resting() || self.away.load(std::sync::atomic::Ordering::Relaxed) {
            let rested = std::mem::take(&mut *self.rested.lock().expect("not poisoned"));
            self.bring_back(true, &rested).await;
            self.refresh_signer().await;
        } else {
            self.nudge().await;
        }
        self.connected_within(within).await
    }

    /// A bunker is reached over relay connections of its own, which die in
    /// the same sleep and which nothing above remakes: the first thing
    /// signed after waking went into a dead connection and waited (a post
    /// sat "sending" for a quarter of a minute and more) until a keep-alive
    /// noticed. So the signer is connected afresh from its saved link, as
    /// it is when the app starts. The old one is let go of a minute later,
    /// in case something was being signed on it.
    async fn refresh_signer(self: &Arc<Self>) {
        let Some(old) = self.signer.read().await.clone() else { return };
        if !old.over_relays() {
            return;
        }
        match nm_signer::restore(&old.account(), &self.keyring, nm_signer::DEFAULT_TIMEOUT, self.device_signer()).await
        {
            Ok(Some(fresh)) => {
                // (Unless the account changed meanwhile.)
                let mut signer = self.signer.write().await;
                if signer.as_ref().map(|s| s.account()) != Some(old.account()) {
                    return;
                }
                self.auth.set_signer(Some(fresh.clone()));
                *signer = Some(fresh);
                drop(signer);
                tracing::info!("woke: the signer's connection is made afresh");
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    old.close().await;
                });
            }
            Ok(None) => {}
            Err(e) => tracing::warn!("couldn't reconnect the signer on waking: {e}"),
        }
    }

    /// Disconnect from every relay and stay that way until `wake`. For a
    /// phone whose app has left the screen: connections kept open there
    /// cost battery and data for notes nobody is looking at. Subscriptions
    /// are remembered and asked for again on `wake`.
    pub async fn rest(self: &Arc<Self>) {
        let relays = self.client.relays().all().await;
        let mut rested = Vec::new();
        for (url, relay) in relays {
            if matches!(
                relay.status(),
                RelayStatus::Connected | RelayStatus::Connecting | RelayStatus::Pending | RelayStatus::Disconnected
            ) {
                rested.push(url);
            }
        }
        // Marked first: nothing may bring one back between here and the last disconnect.
        self.rested.lock().expect("not poisoned").extend(rested.iter().cloned());
        for url in &rested {
            if let Ok(Some(relay)) = self.client.relay(url).await {
                relay.disconnect();
            }
        }
        tracing::info!("resting: disconnected from {} relays", rested.len());
    }

    /// The phone's app left the screen (true) or came back (false). While
    /// it's away nothing reconnects by itself: Android freezes the app and
    /// closes its connections within seconds, and thaws it now and then;
    /// making every connection afresh at each thaw, for a screen nobody is
    /// looking at, is what cost battery and data.
    pub fn set_away(&self, away: bool) {
        let was = self.away.swap(away, std::sync::atomic::Ordering::Relaxed);
        if was && !away {
            self.trustr.back.notify_one();
        }
    }

    /// Is the app resting (`rest` was called and `wake` hasn't been since)?
    pub fn resting(&self) -> bool {
        !self.rested.lock().expect("not poisoned").is_empty()
    }

    /// Wait until a relay is connected, up to `within`. True if one is.
    pub async fn connected_within(&self, within: Duration) -> bool {
        let started = std::time::Instant::now();
        loop {
            let relays = self.client.relays().all().await;
            if relays.values().any(|r| r.status() == RelayStatus::Connected) {
                return true;
            }
            if started.elapsed() >= within {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    /// Bring back only the relays that aren't connected; the others are left
    /// alone. For when someone asks for what's new and a relay is still out.
    pub async fn nudge(self: &Arc<Self>) {
        if self.resting() {
            // Someone is asking for what's new: that is being on screen.
            return self.wake().await;
        }
        self.bring_back(false, &Default::default()).await;
    }

    /// Returns once the relays are on their way; each is seen through to a
    /// connection in the background.
    /// `rested`: relays `rest` disconnected, to be connected again.
    async fn bring_back(self: &Arc<Self>, all: bool, rested: &std::collections::HashSet<RelayUrl>) {
        let relays = self.client.relays().all().await;
        let crowd = self.blocked_relays.2.clone();
        let (mut count, mut later) = (0, Vec::new());
        for (url, relay) in relays {
            let wanted = match relay.status() {
                RelayStatus::Connected => all,
                RelayStatus::Connecting | RelayStatus::Pending | RelayStatus::Disconnected => true,
                // Stopped by `rest`, which has just been called off. A relay
                // stopped for another reason stays stopped.
                RelayStatus::Terminated => rested.contains(&url),
                // Banned, shut down, or never started.
                _ => false,
            };
            if !wanted || crowd.sitting_out(&url) {
                continue;
            }
            // Other people's relays (there can be dozens) come after yours.
            if !crowd.is_own(&url) {
                later.push(relay);
                continue;
            }
            // One at a time for each relay, however many things noticed.
            if !self.waking.lock().expect("not poisoned").insert(url.clone()) {
                continue;
            }
            count += 1;
            let core = self.clone();
            tokio::spawn(async move {
                see_through(&relay).await;
                core.waking.lock().expect("not poisoned").remove(&url);
            });
        }
        tracing::info!("woke: reconnecting {count} of your relays, then {} others", later.len());
        // One attempt each, spread over half a minute: not all in the same
        // second, and after that each relay's own retrying takes over.
        if !later.is_empty() {
            let gap = (Duration::from_secs(30) / later.len() as u32).min(Duration::from_secs(1));
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                for relay in later {
                    if !matches!(relay.status(), RelayStatus::Connected) || all {
                        tokio::spawn(async move { kick(&relay).await });
                    }
                    tokio::time::sleep(gap).await;
                }
            });
        }
    }

    /// Your relays, and the ones Nevermore starts with: the ones that are
    /// never limited.
    async fn own_relay_set(&self) -> std::collections::HashSet<RelayUrl> {
        let mut own: std::collections::HashSet<RelayUrl> = self.bootstrap_relays.iter().cloned().collect();
        own.extend(self.discovery_relays.iter().cloned());
        own.extend(self.user_relays.read().await.iter().filter_map(|r| RelayUrl::parse(r).ok()));
        let lists = self.relay_config().await;
        let named =
            lists.outbox.iter().chain(&lists.inbox).chain(&lists.dm).chain(&lists.search).chain(&lists.broadcast);
        own.extend(named.filter_map(|r| RelayUrl::parse(r).ok()));
        own
    }

    /// Work out which relays are yours and which reach the people you
    /// follow (see `crowd`), from what's in the store.
    pub(crate) async fn refresh_crowd(&self) {
        use nm_store::nostr_database::NostrDatabase;
        let crowd = &self.blocked_relays.2;
        let own = self.own_relay_set().await;
        crowd.set_own(own.clone());
        let Some(me) = self.account().await else { return };
        let follows = self.follows(&me).await;
        if follows.is_empty() {
            return;
        }
        let filter = Filter::new().authors(follows.iter().copied()).kind(Kind::RelayList);
        let Ok(found) = self.store.query(filter).await else { return };
        let mut lists: std::collections::HashMap<PublicKey, Vec<RelayUrl>> = Default::default();
        for e in found.iter() {
            let write: Vec<RelayUrl> = nip65_sets(e).1.iter().filter_map(|r| RelayUrl::parse(r).ok()).collect();
            if !write.is_empty() {
                lists.insert(e.pubkey, write);
            }
        }
        let (chosen, unreached) = crate::crowd::choose(&lists, &own, &crowd.all_sitting_out(), crate::crowd::CHOSEN);
        tracing::debug!(
            "outbox relays: {} chosen for {} of {} follows with a relay list ({unreached} post to none of them or yours)",
            chosen.len(),
            lists.len() - unreached,
            lists.len(),
        );
        let let_go = crowd.set_chosen(chosen, lists.into_values().flatten().collect());
        // Connected before the choice was made (a first run), or since
        // passed over: not needed for your follows any more. A lookup that
        // names one connects it again, if there's room.
        for (url, relay) in self.client.relays().all().await {
            if let_go(&url)
                && relay.status() == RelayStatus::Connected
                && relay.capabilities().load() == RelayCapabilities::GOSSIP
            {
                relay.disconnect();
            }
        }
    }

    /// Notice that time jumped (the computer slept, or the phone froze the
    /// app) and reconnect: no timer ran meanwhile, so the clock on the wall
    /// is far ahead of where the last tick left it.
    ///
    /// It also looks after relays that have been out for a long while. One
    /// can end up marked "disconnected" with nothing retrying it, and then
    /// it stays out for good; so a relay out for over a minute gets a fresh
    /// attempt, then another after twice as long, up to every ten minutes.
    pub(crate) fn spawn_sleep_watch(self: Arc<Self>) {
        tokio::spawn(async move {
            let tick = Duration::from_secs(5);
            let mut last = std::time::SystemTime::now();
            // Relays that are out: when to try next, how long to wait after
            // that, and how many attempts it had made when it was first seen out.
            let mut out: std::collections::HashMap<RelayUrl, (std::time::Instant, Duration, usize)> =
                Default::default();
            let crowd = self.blocked_relays.2.clone();
            let mut ticks: u64 = 0;
            let (mut sent, mut slowed) = (0, 0);
            loop {
                tokio::time::sleep(tick).await;
                ticks += 1;
                // Which relays reach your follows: soon after starting (relay
                // lists are still arriving then), and now and again after.
                if matches!(ticks, 1 | 4 | 12 | 24) || ticks.is_multiple_of(120) {
                    self.refresh_crowd().await;
                }
                let now = std::time::SystemTime::now();
                // Resting: the app is off screen and chose to be disconnected.
                // Whoever needs the relays next (the app coming back, the
                // background check) wakes them itself.
                if self.resting() || self.away.load(std::sync::atomic::Ordering::Relaxed) {
                    last = now;
                    out.clear();
                    continue;
                }
                if now.duration_since(last).is_ok_and(|gap| gap > Duration::from_secs(45)) {
                    self.wake().await;
                    out.clear();
                }
                last = now;

                let relays = self.client.relays().all().await;
                out.retain(|url, _| relays.contains_key(url));
                // Who is connected (a relay seen connected is forgiven its
                // failures), and which of the spare relays have sat idle.
                let seen: Vec<crate::crowd::Seen> = relays
                    .iter()
                    .map(|(url, relay)| crate::crowd::Seen {
                        url: url.clone(),
                        connected: relay.status() == RelayStatus::Connected,
                    })
                    .collect();
                let mut busy: std::collections::HashSet<RelayUrl> = Default::default();
                if ticks.is_multiple_of(12) {
                    for (url, relay) in &relays {
                        if !crowd.is_own(url) && !relay.subscriptions().await.is_empty() {
                            busy.insert(url.clone());
                        }
                    }
                    for url in crowd.sweep(&seen, &busy) {
                        // Nothing to do there for a few minutes: let it go
                        // (it connects again when something next needs it).
                        if let Some(relay) = relays.get(&url)
                            && relay.capabilities().load() == RelayCapabilities::GOSSIP
                            && relay.subscriptions().await.is_empty()
                        {
                            relay.disconnect();
                            crowd.left(&url);
                        }
                    }
                    let connected = seen.iter().filter(|s| s.connected).count();
                    let (chosen, spare, sitting_out) = crowd.counts();
                    let (now_sent, now_slowed) = (
                        self.gate.sent.load(std::sync::atomic::Ordering::Relaxed),
                        self.gate.slowed.load(std::sync::atomic::Ordering::Relaxed),
                    );
                    tracing::info!(
                        "relays: {connected} connected ({chosen} chosen for your follows, {spare} others in use, {sitting_out} sitting out); last minute: {} lookups, told to slow down {} times",
                        now_sent - sent,
                        now_slowed - slowed,
                    );
                    (sent, slowed) = (now_sent, now_slowed);
                } else {
                    // Every tick: who is connected. (All "busy": the idle
                    // clock only runs on the slower round above.)
                    let all: std::collections::HashSet<RelayUrl> = seen.iter().map(|s| s.url.clone()).collect();
                    crowd.sweep(&seen, &all);
                }
                for (url, relay) in relays {
                    let status = relay.status();
                    let is_out =
                        matches!(status, RelayStatus::Connecting | RelayStatus::Pending | RelayStatus::Disconnected);
                    if !is_out || self.waking.lock().expect("not poisoned").contains(&url) {
                        out.remove(&url);
                        continue;
                    }
                    let own = crowd.is_own(&url);
                    let attempts = relay.stats().attempts();
                    let first = Duration::from_secs(75);
                    let (due, wait, attempts_then) =
                        out.entry(url).or_insert((std::time::Instant::now() + first, first, attempts));
                    if std::time::Instant::now() >= *due {
                        *wait = (*wait * 2).min(Duration::from_secs(600));
                        *due = std::time::Instant::now() + *wait;
                        // Someone else's relay that is retrying by itself is
                        // left to it (and sits out if it keeps failing);
                        // only one that has stopped trying gets a push.
                        let stuck = status == RelayStatus::Disconnected && attempts == *attempts_then;
                        *attempts_then = attempts;
                        if own || stuck {
                            tokio::spawn(async move { kick(&relay).await });
                        }
                    }
                }
            }
        });
    }
}

/// Connect a relay afresh and stay with it until it is connected.
///
/// Right after a phone wakes the network often isn't back yet: the first
/// attempt hangs or fails, and left to itself the relay would then wait ten
/// seconds to a minute before trying again. So the attempts here come close
/// together at first, then further apart, and after about a minute the
/// relay's own retrying takes over.
async fn see_through(relay: &Relay) {
    for gap in [2u64, 2, 3, 3, 4, 5, 6, 7, 8, 10, 10] {
        kick(relay).await;
        let started = std::time::Instant::now();
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let waited = started.elapsed();
            match relay.status() {
                RelayStatus::Connected => return,
                // Someone stopped or removed it meanwhile.
                // (Terminated: `rest` disconnected it while this was trying.)
                RelayStatus::Banned | RelayStatus::Shutdown | RelayStatus::Sleeping | RelayStatus::Terminated => return,
                // Failed already: the next try comes when this one's time is up.
                RelayStatus::Disconnected if waited >= Duration::from_secs(gap) => break,
                // Still trying: a slow network gets a fair while before it's cut short.
                _ if waited >= Duration::from_secs(gap.max(6)) => break,
                _ => {}
            }
        }
    }
}

/// One fresh connection attempt, made sure of.
///
/// Stopping a relay and starting it again can miss: its old task may not be
/// gone yet, or it failed in the same instant and left the relay marked
/// "disconnected" with nothing running, which nothing ever retries. So this
/// watches the relay's count of attempts and goes again until one began.
async fn kick(relay: &Relay) {
    for _ in 0..3 {
        let before = relay.stats().attempts();
        relay.disconnect();
        // The old connection's task gets a moment to finish.
        tokio::time::sleep(Duration::from_millis(250)).await;
        relay.connect();
        let started = std::time::Instant::now();
        while started.elapsed() < Duration::from_secs(1) {
            if relay.stats().attempts() > before || relay.status() == RelayStatus::Connected {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(spec: &[(&str, Option<&str>)]) -> Vec<Tag> {
        spec.iter()
            .map(|(u, m)| match m {
                Some(m) => Tag::parse(["r", u, m]).unwrap(),
                None => Tag::parse(["r", u]).unwrap(),
            })
            .collect()
    }

    fn marker(tags: &[Tag], url: &str) -> Option<String> {
        tags.iter().find(|t| t.content() == Some(url)).map(|t| t.as_slice().get(2).cloned().unwrap_or_default())
    }

    #[test]
    fn nip65_edits_keep_the_other_side() {
        let t = tags(&[("wss://a.example", None), ("wss://b.example", Some("read"))]);
        // Removing a both-ways relay from the outbox leaves it as inbox.
        let e = edit_nip65(&t, "wss://a.example", RelayList::Outbox, false);
        assert_eq!(marker(&e, "wss://a.example").as_deref(), Some("read"));
        assert_eq!(marker(&e, "wss://b.example").as_deref(), Some("read"), "others untouched");
        // Adding an inbox relay to the outbox makes it both (unmarked).
        let e = edit_nip65(&t, "wss://b.example", RelayList::Outbox, true);
        assert_eq!(marker(&e, "wss://b.example").as_deref(), Some(""));
        // Removing from the only side drops it.
        let e = edit_nip65(&t, "wss://b.example", RelayList::Inbox, false);
        assert!(marker(&e, "wss://b.example").is_none());
        // However it was written (host case, trailing slash), it's found.
        let mixed = tags(&[("wss://Relay.Example/", None)]);
        assert!(
            edit_nip65(&mixed, "wss://relay.example", RelayList::Outbox, false)
                .iter()
                .all(|t| t.kind() != "r" || t.as_slice().get(2).map(String::as_str) == Some("read"))
        );
        assert!(
            edit_relay_tags(&[Tag::parse(["relay", "wss://DM.example/"]).unwrap()], "wss://dm.example", false)
                .is_empty()
        );
        // New write-only relay.
        let e = edit_nip65(&t, "wss://c.example", RelayList::Outbox, true);
        assert_eq!(marker(&e, "wss://c.example").as_deref(), Some("write"));
        assert_eq!(e.len(), 3);
    }

    #[test]
    fn reads_nip65_sets() {
        let me = Keys::generate();
        let list = EventBuilder::new(Kind::RelayList, "")
            .tags(tags(&[
                ("wss://a.example", None),
                ("wss://b.example", Some("read")),
                ("wss://c.example", Some("write")),
            ]))
            .finalize(&me)
            .unwrap();
        let (write, read) = nip65_sets(&list);
        assert_eq!(write, vec!["wss://a.example", "wss://c.example"]);
        assert_eq!(read, vec!["wss://a.example", "wss://b.example"]);
    }

    #[test]
    fn relay_tag_lists() {
        let t = vec![Tag::parse(["relay", "wss://dm.example"]).unwrap()];
        assert_eq!(edit_relay_tags(&t, "wss://dm2.example", true).len(), 2);
        assert!(edit_relay_tags(&t, "wss://dm.example/", false).is_empty(), "trailing slash ignored");
    }
}
