//! NIP-42 relay sign-in, only where you've said yes.
//!
//! Signing in to a relay tells it who you are. Nevermore never does that
//! on its own: a relay that asks is remembered as a request, and only
//! relays you allow (Settings › Relays) get a signed sign-in event. The
//! event is made by your signer like any other, with no client tag.

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, RwLock};

use nm_signer::RemoteSigner;
use nostr_sdk::prelude::*;

#[derive(Debug, Default)]
struct Inner {
    signer: RwLock<Option<RemoteSigner>>,
    allowed: RwLock<HashSet<String>>,
    asked: RwLock<BTreeSet<String>>,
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
        if let Ok(mut asked) = self.0.asked.write() {
            asked.retain(|u| !allowed.iter().any(|a| key(a) == *u));
        }
    }

    pub fn is_allowed(&self, url: &str) -> bool {
        self.0.allowed.read().map(|a| a.contains(&key(url))).unwrap_or(false)
    }

    /// Relays that asked you to sign in and haven't been allowed.
    pub fn requests(&self) -> Vec<String> {
        self.0.asked.read().map(|a| a.iter().cloned().collect()).unwrap_or_default()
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
                tracing::info!("{url} asked you to sign in; not allowed");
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
        // Allowed but signed out: still no event.
        assert!(gate.make_auth_event(&url, "abc").await.is_err());
    }
}
