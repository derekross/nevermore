//! Relays other people name: hints in notes and links, a poll's or
//! stream's relays, someone's DM relays, an imported column's sources.
//!
//! They join the pool the way the SDK's own outbox relays do (`GOSSIP`):
//! usable by name, but not among your READ relays (which get every
//! subscription) or WRITE relays (which get every post). Only encrypted,
//! public relays are accepted, a few at a time; ones used for a single
//! lookup are dropped again once idle.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nostr_sdk::prelude::*;

use crate::Core;

/// The most relay hints followed for one lookup.
pub(crate) const HINTS: usize = 4;
/// How long a relay visited for one lookup stays connected after its last use.
const IDLE: Duration = Duration::from_secs(300);

#[derive(Default)]
pub(crate) struct Visits {
    /// Relays this added for one-off lookups, and when each was last used.
    once: Mutex<HashMap<RelayUrl, Instant>>,
}

/// How long a visit lasts.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Stay {
    /// One lookup or send: dropped when idle.
    Once,
    /// A live subscription uses it: kept for the session.
    Live,
}

impl Core {
    /// Whether relays on this computer or network may be visited: only in
    /// a setup that itself runs on local relays (tests, development).
    fn local_relays_ok(&self) -> bool {
        self.bootstrap_relays.iter().any(|r| !crate::network::public_relay(r))
    }

    /// Connect to relays someone else named, at most `most` of them, and
    /// give back the ones that may be used (in the pool already, or fit to
    /// visit). Ask them by name: `ReqTarget::manual`, `send_event().to()`.
    pub(crate) async fn visit_relays(
        &self,
        relays: impl IntoIterator<Item = RelayUrl>,
        most: usize,
        stay: Stay,
    ) -> Vec<RelayUrl> {
        self.leave_idle_relays().await;
        let local_ok = self.local_relays_ok();
        let mut usable: Vec<RelayUrl> = Vec::new();
        let mut fresh: Vec<RelayUrl> = Vec::new();
        for r in relays {
            if usable.contains(&r) || self.relay_blocked(&r) {
                continue;
            }
            let known = matches!(self.client.relay(&r).await, Ok(Some(_)));
            if !known {
                if fresh.len() >= most || !(local_ok || crate::network::public_relay(&r)) {
                    continue;
                }
                fresh.push(r.clone());
            }
            usable.push(r);
        }
        for r in &fresh {
            // Asked for by name: let in even if outbox routing passed it over.
            self.blocked_relays.2.invite(r);
            let _ = self.client.add_relay(r.clone()).capabilities(RelayCapabilities::GOSSIP).await;
        }
        // Connect together: a dead hint costs three seconds once, not each.
        let connects = usable.iter().map(|r| self.client.try_connect_relay(r.clone(), Duration::from_secs(3)));
        futures_util::future::join_all(connects).await;
        let mut once = self.visits.once.lock().unwrap();
        for r in &usable {
            match stay {
                // Still in use if another lookup comes; only ones this added are tracked.
                Stay::Once if fresh.contains(r) || once.contains_key(r) => {
                    once.insert(r.clone(), Instant::now());
                }
                Stay::Once => {}
                Stay::Live => {
                    once.remove(r);
                }
            }
        }
        usable
    }

    /// Drop relays that were visited for a lookup and not used since, unless
    /// they've become relays of yours in the meantime.
    async fn leave_idle_relays(&self) {
        let idle: Vec<RelayUrl> = {
            let mut once = self.visits.once.lock().unwrap();
            let idle: Vec<RelayUrl> =
                once.iter().filter(|(_, at)| at.elapsed() > IDLE).map(|(r, _)| r.clone()).collect();
            for r in &idle {
                once.remove(r);
            }
            idle
        };
        for r in idle {
            // Not if it's since become a relay of yours, or something is
            // still subscribed there (outbox routing may use it too; the
            // SDK adds it back when it next needs it).
            if let Ok(Some(relay)) = self.client.relay(&r).await
                && relay.capabilities().load() == RelayCapabilities::GOSSIP
                && relay.subscriptions().await.is_empty()
            {
                let _ = self.client.remove_relay(&r).force().await;
            }
        }
    }
}
