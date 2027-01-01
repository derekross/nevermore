//! What arrives for you while no column is open: following your
//! notifications on the desktop, listening with a few connections of its own
//! on a phone that's resting, and a one-off look for new messages.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;

use crate::feeds::notification_filter;
use crate::notices::{Sorted, actor};
use crate::{Core, network};

/// How often a followed inbox is asked for anything the live subscription
/// missed (relays drop subscriptions, and connections die quietly).
const CATCH_UP: Duration = Duration::from_secs(120);
/// How far back to ask at first.
const BACK: u64 = 7 * 24 * 60 * 60;
/// Wraps carry a made-up time, up to two days back.
const WRAP_BACK: u64 = 3 * 24 * 60 * 60;
/// The most relays listened to at once.
const MOST_RELAYS: usize = 8;

/// What a look for new messages found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewMessages {
    pub opened: usize,
    /// New, but the signer didn't open them.
    pub waiting: Vec<EventId>,
}

impl Core {
    /// Notifications after `since` from the store, newest first.
    pub async fn stored_notifications(&self, me: PublicKey, since: Timestamp) -> Vec<Event> {
        let filter = notification_filter(me).since(since + 1u64).limit(300);
        self.store.query(filter).await.map(|s| s.into_iter().collect()).unwrap_or_default()
    }

    /// The relays where people reach you: your inbox and message relays, or
    /// the ones Nevermore starts with.
    async fn inbox_relays(&self) -> Vec<RelayUrl> {
        let lists = self.relay_config().await;
        let mut out: Vec<RelayUrl> = Vec::new();
        for url in lists.dm.iter().chain(&lists.inbox).filter_map(|u| RelayUrl::parse(u).ok()) {
            if !out.contains(&url) && !self.relay_blocked(&url) {
                out.push(url);
            }
        }
        if lists.inbox.is_empty() {
            out.extend(self.bootstrap_relays.iter().cloned());
            out.sort();
            out.dedup();
        }
        out.truncate(MOST_RELAYS);
        out
    }

    /// Keep the signed-in account's notifications coming in, whether or not
    /// a column shows them: the bell and the alerts count what's stored.
    /// Runs until the app closes.
    pub async fn follow_notifications(self: Arc<Self>) {
        loop {
            let Some(me) = self.account().await else {
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            };
            let now = Timestamp::now().as_secs();
            let since = self.notices_seen(&me).await.as_secs().max(now.saturating_sub(BACK));
            let filter = notification_filter(me).since(Timestamp::from(since)).limit(200);
            let relays = self.inbox_relays().await;
            let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
            for r in &relays {
                let _ = self.client.add_relay(r.clone()).capabilities(RelayCapabilities::GOSSIP).await;
                let _ = self.client.try_connect_relay(r.clone(), Duration::from_secs(3)).await;
            }
            let subscription = self.client.subscribe(target).await.map(|o| o.id().clone()).ok();
            let (mut last, mut waited) = (since, Duration::ZERO);
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if self.account().await != Some(me) {
                    break;
                }
                waited += Duration::from_secs(2);
                if waited < CATCH_UP {
                    continue;
                }
                waited = Duration::ZERO;
                let from = last.saturating_sub(120);
                last = Timestamp::now().as_secs();
                let filter = filter.clone().since(Timestamp::from(from));
                let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
                if let Ok(found) = self.ask(target, Duration::from_secs(15)).await {
                    self.announce(found.into_iter().collect());
                }
            }
            if let Some(id) = subscription {
                let _ = self.client.unsubscribe(&id).await;
            }
        }
    }

    /// Look once for messages that weren't here yet, and open them. Unlike
    /// `sync_messages` it leaves the ones that couldn't be opened before
    /// alone, and follows nothing afterwards.
    pub async fn check_messages(self: &Arc<Self>, wait: Duration) -> NewMessages {
        let Some(me) = self.account().await else { return NewMessages::default() };
        if !self.messages_in_use().await {
            return NewMessages::default();
        }
        let relays = self.inbox_relays().await;
        for r in &relays {
            let _ = self.client.add_relay(r.clone()).capabilities(RelayCapabilities::GOSSIP).await;
            let _ = self.client.try_connect_relay(r.clone(), Duration::from_secs(3)).await;
        }
        let filter = wraps_for(me).limit(200);
        // Which are here already, before the answer is stored.
        let here: HashSet<EventId> =
            self.store.query(filter.clone()).await.map(|s| s.into_iter().map(|e| e.id).collect()).unwrap_or_default();
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), vec![filter.clone()])));
        let Ok(found) = self.ask(target, wait).await else { return NewMessages::default() };
        let new: Vec<Event> = found.into_iter().filter(|e| !here.contains(&e.id)).collect();
        for w in &new {
            let _ = self.store.save_event(w).await;
        }
        self.open_new(new).await
    }

    /// Open wraps that just arrived, giving the signer a limited time.
    async fn open_new(self: &Arc<Self>, mut wraps: Vec<Event>) -> NewMessages {
        wraps.truncate(crate::dms::live_allowance(wraps.len()));
        if wraps.is_empty() {
            return NewMessages::default();
        }
        let ids: Vec<[u8; 32]> = wraps.iter().map(|w| w.id.to_bytes()).collect();
        let opened = tokio::time::timeout(Duration::from_secs(20), self.open_wraps(wraps)).await.unwrap_or_default();
        let waiting = self.store.dm_unopened(ids).await.unwrap_or_default();
        NewMessages { opened, waiting: waiting.iter().filter_map(|id| EventId::from_slice(id).ok()).collect() }
    }

    /// Listen for notifications and messages while everything else rests:
    /// connections of its own to your inbox and message relays only, asking
    /// for nothing else. What arrives is stored and announced like anything
    /// else; messages the signer couldn't open go to `waiting`. Ends when
    /// `stop` is told or the account changes.
    pub async fn listen_apart(self: &Arc<Self>, stop: Arc<tokio::sync::Notify>, waiting: impl Fn(Vec<EventId>) + Send) {
        let Some(me) = self.account().await else { return };
        let mut builder =
            Client::builder().authenticator(self.auth.clone()).verify_subscriptions(true).database(self.store.clone());
        if let Some(proxy) = network::relay_proxy(self.network_running()) {
            builder = builder.proxy(proxy);
        }
        let client = builder.build();
        let relays = self.inbox_relays().await;
        for r in &relays {
            let _ = client.add_relay(r.clone()).await;
        }
        let mut events = client.notifications();
        client.connect().await;
        let now = Timestamp::now().as_secs();
        let since = self.notices_seen(&me).await.as_secs().max(now.saturating_sub(BACK));
        let mut filters = vec![notification_filter(me).since(Timestamp::from(since)).limit(100)];
        if self.messages_in_use().await {
            filters.push(wraps_for(me).limit(100));
        }
        let target = ReqTarget::manual(relays.iter().map(|r| (r.clone(), filters.clone())));
        if let Err(e) = client.subscribe(target).await {
            tracing::warn!("couldn't listen for notifications: {e}");
        }
        tracing::info!("listening for notifications on {} relays", relays.len());
        let mut batch: Vec<Event> = Vec::new();
        let stopped = stop.notified();
        tokio::pin!(stopped);
        let mut look = tokio::time::interval(Duration::from_secs(30));
        loop {
            tokio::select! {
                _ = &mut stopped => break,
                _ = look.tick() => if self.account().await != Some(me) { break },
                n = events.next() => match n {
                    Some(ClientNotification::Event { event, .. }) => batch.push(*event),
                    Some(ClientNotification::Shutdown) | None => break,
                    _ => {}
                },
                // A moment without more: take in what came.
                _ = tokio::time::sleep(Duration::from_millis(400)), if !batch.is_empty() => {
                    if self.account().await != Some(me) {
                        break;
                    }
                    let (wraps, news): (Vec<Event>, Vec<Event>) =
                        std::mem::take(&mut batch).into_iter().partition(|e| e.kind == Kind::GiftWrap);
                    self.look_up_with(&client, &me, &news).await;
                    self.announce(news);
                    let unopened = self.open_new(wraps).await.waiting;
                    if !unopened.is_empty() {
                        waiting(unopened);
                    }
                }
            }
        }
        client.shutdown().await;
        tracing::info!("stopped listening for notifications");
    }

    /// The notes these are about and the people who sent them, asked for
    /// over `client` (the core's own is resting). They land in the store.
    async fn look_up_with(&self, client: &Client, me: &PublicKey, news: &[Event]) {
        let mut filters = Vec::new();
        let notes: Vec<EventId> = self.sort_notices(me, news).await.iter().filter_map(Sorted::waits_for).collect();
        if !notes.is_empty() {
            filters.push(Filter::new().ids(notes));
        }
        let people: HashSet<PublicKey> = news.iter().map(actor).collect();
        let people: Vec<PublicKey> = people.into_iter().collect();
        let known: HashSet<PublicKey> = self.profiles(&people).await.iter().map(|p| p.pubkey).collect();
        let strangers: Vec<PublicKey> = people.into_iter().filter(|p| !known.contains(p)).collect();
        if !strangers.is_empty() {
            filters.push(Filter::new().authors(strangers).kind(Kind::Metadata));
        }
        for f in filters {
            if let Ok(found) = client.fetch_events(f).timeout(Duration::from_secs(5)).await {
                for e in found {
                    let _ = self.store.save_event(&e).await;
                }
            }
        }
    }
}

fn wraps_for(me: PublicKey) -> Filter {
    let since = Timestamp::now().as_secs().saturating_sub(WRAP_BACK);
    Filter::new().kind(Kind::GiftWrap).pubkey(me).since(Timestamp::from(since))
}
