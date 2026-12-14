//! NIP-42 relay sign-in, only where you've said yes.
//!
//! Signing in to a relay tells it who you are. Nevermore never does that
//! on its own: a relay that asks is remembered as a request, and only
//! relays you allow get a signed sign-in event. Settings › Relays picks
//! how far that goes ([`Policy`]): relays you allowed one by one (the
//! default), those plus your own relays, or any relay that asks. The
//! event is made by your signer like any other, with no client tag.

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, RwLock};

use nm_signer::RemoteSigner;
use nostr_sdk::prelude::*;

/// Where Nevermore signs in when a relay asks.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// Only relays you allowed one by one.
    #[default]
    Allowed,
    /// Those, plus your own relays: the ones in your relay lists (10002,
    /// 10050, 10007) and in Settings.
    Mine,
    /// Any relay that asks (each learns your public key).
    Any,
}

impl Policy {
    pub fn parse(s: &str) -> Self {
        match s {
            "mine" => Self::Mine,
            "any" => Self::Any,
            _ => Self::Allowed,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Mine => "mine",
            Self::Any => "any",
        }
    }
}

#[derive(Debug, Default)]
struct Inner {
    signer: RwLock<Option<RemoteSigner>>,
    allowed: RwLock<HashSet<String>>,
    asked: RwLock<BTreeSet<String>>,
    policy: RwLock<Policy>,
    /// Your own relays, for `Policy::Mine`.
    own: RwLock<HashSet<String>>,
}

/// The client's authenticator: shared with `Core`, which keeps its signer
/// and allowed relays current.
#[derive(Debug, Default, Clone)]
pub struct AuthGate(Arc<Inner>);

/// Relays compared without a trailing slash.
pub fn key(url: &str) -> String {
    url.trim().trim_end_matches('/').to_string()
}

impl AuthGate {
    pub fn new(allowed: &[String]) -> Self {
        let gate = Self::default();
        gate.set_allowed(allowed);
        gate
    }

    pub fn set_signer(&self, signer: Option<RemoteSigner>) {
        if let Ok(mut s) = self.0.signer.write() {
            *s = signer;
        }
    }

    pub fn set_allowed(&self, allowed: &[String]) {
        if let Ok(mut a) = self.0.allowed.write() {
            *a = allowed.iter().map(|u| key(u)).collect();
        }
    }

    pub fn set_policy(&self, policy: Policy) {
        if let Ok(mut p) = self.0.policy.write() {
            *p = policy;
        }
    }

    pub fn policy(&self) -> Policy {
        self.0.policy.read().map(|p| *p).unwrap_or_default()
    }

    /// Your own relays (lists and Settings), for `Policy::Mine`.
    pub fn set_own(&self, own: impl IntoIterator<Item = String>) {
        if let Ok(mut o) = self.0.own.write() {
            *o = own.into_iter().map(|u| key(&u)).collect();
        }
    }

    pub fn is_allowed(&self, url: &str) -> bool {
        let url = key(url);
        if self.0.allowed.read().map(|a| a.contains(&url)).unwrap_or(false) {
            return true;
        }
        match self.policy() {
            Policy::Allowed => false,
            Policy::Mine => self.0.own.read().map(|o| o.contains(&url)).unwrap_or(false),
            Policy::Any => true,
        }
    }

    /// Relays that asked you to sign in and aren't allowed now.
    pub fn requests(&self) -> Vec<String> {
        let asked: Vec<String> = self.0.asked.read().map(|a| a.iter().cloned().collect()).unwrap_or_default();
        asked.into_iter().filter(|u| !self.is_allowed(u)).collect()
    }

    /// Relays that asked earlier and are allowed now (to reconnect, so they
    /// can ask again); they leave the request list.
    pub fn newly_allowed(&self) -> Vec<String> {
        let Ok(mut asked) = self.0.asked.write() else { return Vec::new() };
        let now: Vec<String> = asked.iter().filter(|u| self.is_allowed(u)).cloned().collect();
        asked.retain(|u| !now.contains(u));
        now
    }

    fn note_request(&self, url: &str) {
        if let Ok(mut a) = self.0.asked.write() {
            a.insert(key(url));
        }
    }
}

impl Authenticator for AuthGate {
    fn make_auth_event<'a>(
        &'a self,
        relay_url: &'a RelayUrl,
        challenge: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Event, nostr_sdk::error::Error>> + Send + 'a>> {
        Box::pin(async move {
            let url = relay_url.to_string();
            if !self.is_allowed(&url) {
                self.note_request(&url);
                tracing::debug!("{url} asked you to sign in; not allowed");
                return Err(nostr_sdk::error::Error::other("signing in to this relay isn't allowed"));
            }
            let signer = self.0.signer.read().ok().and_then(|s| s.clone());
            let Some(signer) = signer else {
                return Err(nostr_sdk::error::Error::other("signed out"));
            };
            let unsigned = ClientAuthentication::new(challenge, relay_url.clone())
                .into_event_builder()
                .finalize_unsigned(signer.account());
            signer.sign(unsigned).await.map_err(|e| nostr_sdk::error::Error::other(e.to_string()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn relays_you_havent_allowed_are_only_remembered() {
        let gate = AuthGate::new(&["wss://allowed.example/".into()]);
        let url = RelayUrl::parse("wss://other.example").unwrap();
        assert!(gate.make_auth_event(&url, "abc").await.is_err());
        assert_eq!(gate.requests(), vec!["wss://other.example".to_string()]);
        assert!(gate.is_allowed("wss://allowed.example"));
        // Allowing it clears the request.
        gate.set_allowed(&["wss://other.example".into()]);
        assert!(gate.requests().is_empty());
        assert_eq!(gate.newly_allowed(), vec!["wss://other.example".to_string()]);
        // Allowed but signed out: still no event.
        assert!(gate.make_auth_event(&url, "abc").await.is_err());
    }

    #[tokio::test]
    async fn the_policy_widens_who_gets_a_sign_in() {
        let gate = AuthGate::new(&[]);
        gate.set_own(["wss://mine.example/".to_string()]);
        let (mine, stranger) = ("wss://mine.example", "wss://stranger.example");
        for u in [mine, stranger] {
            let _ = gate.make_auth_event(&RelayUrl::parse(u).unwrap(), "abc").await;
        }
        // Only what you allowed (nothing yet): both are requests.
        assert!(!gate.is_allowed(mine) && !gate.is_allowed(stranger));
        assert_eq!(gate.requests().len(), 2);
        // Your own relays: yours signs in, the stranger still waits.
        gate.set_policy(Policy::Mine);
        assert!(gate.is_allowed(mine) && !gate.is_allowed(stranger));
        assert_eq!(gate.requests(), vec![stranger.to_string()]);
        assert_eq!(gate.newly_allowed(), vec![mine.to_string()]);
        // Any relay.
        gate.set_policy(Policy::Any);
        assert!(gate.is_allowed(stranger));
        assert!(gate.requests().is_empty());
        assert_eq!(Policy::parse("junk"), Policy::Allowed);
        assert_eq!(Policy::parse(Policy::Mine.as_str()), Policy::Mine);
    }
}
