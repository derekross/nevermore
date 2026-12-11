//! NIP-11 relay information: what a relay says about itself (name, icon,
//! description, software, supported NIPs, limits such as auth or payment).
//! Fetched over HTTP(S) from the relay's own address and cached for a day
//! in the encrypted store, so Settings › Relays fills in instantly.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::Core;

const SCOPE: &str = "nip11";
const MAX_AGE: u64 = 24 * 3600;
const MAX_BYTES: usize = 256 * 1024;

/// What a relay published about itself, kept to the fields Nevermore shows.
/// Text is shortened; it's the relay operator's, shown as plain text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RelayDetails {
    pub url: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    /// The operator's pubkey (hex) and contact, if given.
    pub pubkey: String,
    pub contact: String,
    pub software: String,
    pub version: String,
    pub supported_nips: Vec<u16>,
    pub auth_required: bool,
    pub payment_required: bool,
    pub restricted_writes: bool,
    pub min_pow: u8,
    pub max_message_length: Option<u64>,
    pub max_subscriptions: Option<u64>,
    pub payments_url: String,
    pub posting_policy: String,
    /// When it was fetched (unix seconds); 0 with `error` if it couldn't be.
    pub fetched_at: u64,
    pub error: String,
}

fn short(s: Option<&serde_json::Value>, max: usize) -> String {
    s.and_then(|v| v.as_str()).map(|v| v.trim().chars().take(max).collect()).unwrap_or_default()
}

/// Read a NIP-11 document (defensively: any field may be missing or odd).
pub fn parse(url: &str, doc: &serde_json::Value) -> RelayDetails {
    let lim = doc.get("limitation");
    let flag = |k: &str| lim.and_then(|l| l.get(k)).and_then(|v| v.as_bool()).unwrap_or(false);
    let num = |k: &str| lim.and_then(|l| l.get(k)).and_then(|v| v.as_u64());
    let http_url = |v: String| if v.starts_with("https://") || v.starts_with("http://") { v } else { String::new() };
    let mut nips: Vec<u16> = doc
        .get("supported_nips")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|n| n.as_u64()).filter(|n| *n < 10_000).map(|n| n as u16).collect())
        .unwrap_or_default();
    nips.sort_unstable();
    nips.dedup();
    nips.truncate(200);
    let pubkey = short(doc.get("pubkey"), 64);
    RelayDetails {
        url: url.to_string(),
        name: short(doc.get("name"), 80),
        description: short(doc.get("description"), 1000),
        icon: http_url(short(doc.get("icon"), 500)),
        pubkey: PublicKey::parse(&pubkey).map(|p| p.to_hex()).unwrap_or_default(),
        contact: short(doc.get("contact"), 200),
        software: short(doc.get("software"), 200),
        version: short(doc.get("version"), 60),
        supported_nips: nips,
        auth_required: flag("auth_required"),
        payment_required: flag("payment_required"),
        restricted_writes: flag("restricted_writes"),
        min_pow: num("min_pow_difficulty").unwrap_or(0).min(64) as u8,
        max_message_length: num("max_message_length"),
        max_subscriptions: num("max_subscriptions"),
        payments_url: http_url(short(doc.get("payments_url"), 500)),
        posting_policy: http_url(short(doc.get("posting_policy"), 500)),
        fetched_at: Timestamp::now().as_secs(),
        error: String::new(),
    }
}

/// The relay's HTTP address: wss → https, ws → http.
fn http_address(url: &RelayUrl) -> String {
    let s = url.as_str();
    if let Some(rest) = s.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = s.strip_prefix("ws://") {
        format!("http://{rest}")
    } else {
        s.to_string()
    }
}

async fn fetch(http: &reqwest::Client, url: &RelayUrl) -> Result<serde_json::Value, String> {
    let mut resp = http
        .get(http_address(url))
        .header("Accept", "application/nostr+json")
        .send()
        .await
        .map_err(|_| "couldn't reach it".to_string())?;
    if !resp.status().is_success() {
        return Err(format!("it answered {}", resp.status().as_u16()));
    }
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| "the answer was cut off".to_string())? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BYTES {
            return Err("its answer was too large".into());
        }
    }
    serde_json::from_slice(&body).map_err(|_| "it didn't send relay information".into())
}

impl Core {
    /// NIP-11 information for these relays: from the cache when it's less
    /// than a day old, else fetched (all at once, 6 s each at most).
    /// `refresh` ignores the cache.
    pub async fn relay_info(self: &Arc<Self>, urls: &[String], refresh: bool) -> HashMap<String, RelayDetails> {
        let now = Timestamp::now().as_secs();
        let mut out: HashMap<String, RelayDetails> = HashMap::new();
        let mut wanted: Vec<RelayUrl> = Vec::new();
        for u in urls {
            let Ok(url) = RelayUrl::parse(u.trim()) else { continue };
            let key = url.to_string();
            if out.contains_key(&key) || wanted.contains(&url) {
                continue;
            }
            let cached: Option<RelayDetails> =
                self.store.get_value(SCOPE, &key).await.ok().flatten().and_then(|j| serde_json::from_str(&j).ok());
            match cached {
                Some(info) if !refresh && now.saturating_sub(info.fetched_at) < MAX_AGE => {
                    out.insert(key, info);
                }
                _ => wanted.push(url),
            }
        }
        if wanted.is_empty() {
            return out;
        }
        let Ok(http) = reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .redirect(reqwest::redirect::Policy::limited(3))
            .user_agent("Nevermore")
            .build()
        else {
            return out;
        };
        let mut set = tokio::task::JoinSet::new();
        for url in wanted {
            let http = http.clone();
            set.spawn(async move {
                let key = url.to_string();
                let info = match fetch(&http, &url).await {
                    Ok(doc) => parse(&key, &doc),
                    Err(e) => RelayDetails {
                        url: key.clone(),
                        error: e,
                        fetched_at: Timestamp::now().as_secs(),
                        ..Default::default()
                    },
                };
                (key, info)
            });
        }
        while let Some(Ok((key, info))) = set.join_next().await {
            if let Ok(json) = serde_json::to_string(&info) {
                let _ = self.store.set_value(SCOPE, &key, &json).await;
            }
            out.insert(key, info);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defensively() {
        let doc = serde_json::json!({
            "name": "  Example relay  ",
            "description": "x".repeat(5000),
            "icon": "javascript:alert(1)",
            "pubkey": "not a key",
            "software": "git+https://github.com/hoytech/strfry.git",
            "version": "1.0.4",
            "supported_nips": [1, 11, 50, 11, -3, "x", 77],
            "limitation": { "auth_required": true, "payment_required": "yes", "min_pow_difficulty": 300 },
            "payments_url": "https://pay.example"
        });
        let i = parse("wss://relay.example", &doc);
        assert_eq!(i.name, "Example relay");
        assert_eq!(i.description.chars().count(), 1000);
        assert!(i.icon.is_empty(), "only http(s) icons");
        assert!(i.pubkey.is_empty());
        assert_eq!(i.supported_nips, [1, 11, 50, 77]);
        assert!(i.auth_required && !i.payment_required, "a string isn't a yes");
        assert_eq!(i.min_pow, 64);
        assert_eq!(i.payments_url, "https://pay.example");
        assert_eq!(parse("wss://x", &serde_json::json!("nonsense")).name, "");
    }

    #[test]
    fn http_addresses() {
        assert_eq!(http_address(&RelayUrl::parse("wss://relay.example/path").unwrap()), "https://relay.example/path");
        assert_eq!(http_address(&RelayUrl::parse("ws://127.0.0.1:7777").unwrap()), "http://127.0.0.1:7777");
    }
}
