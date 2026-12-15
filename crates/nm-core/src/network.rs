//! Tor / SOCKS5: route connections through a proxy (this computer only,
//! saved as `network.json`; applied when Nevermore starts).
//!
//! "All" sends relay connections and Nevermore's own web requests (link
//! previews, uploads, GIF search, wallet lookups, relay info, the model
//! download) through the proxy, with names resolved by the proxy
//! (`socks5h`) so lookups don't leak either. "Onion" only routes `.onion`
//! relays through it. Audio rooms (QUIC) and stream playback can't use a
//! SOCKS proxy; the settings screen says so.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::CoreError;

const FILE: &str = "network.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    #[default]
    Off,
    /// Everything that can go through a proxy does.
    All,
    /// Only `.onion` relays.
    Onion,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    pub mode: ProxyMode,
    /// `host:port` of the SOCKS5 proxy, e.g. `127.0.0.1:9050` for Tor.
    pub proxy: String,
}

impl NetworkSettings {
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> Result<(), CoreError> {
        let path = dir.join(FILE);
        let tmp = dir.join(format!("{FILE}.tmp"));
        let text = serde_json::to_string_pretty(self).expect("network settings serialize");
        std::fs::write(&tmp, text)
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|source| CoreError::Files { path, source })
    }

    /// The proxy address, if one is set and in use.
    pub fn address(&self) -> Option<SocketAddr> {
        if self.mode == ProxyMode::Off {
            return None;
        }
        parse_address(&self.proxy)
    }
}

/// `host:port` with a literal IP (a proxy named by hostname would need a
/// DNS lookup outside it).
pub fn parse_address(text: &str) -> Option<SocketAddr> {
    text.trim().parse().ok()
}

/// The proxy every web request goes through, set once at startup.
static HTTP_PROXY: OnceLock<Option<SocketAddr>> = OnceLock::new();

pub(crate) fn set_http_proxy(settings: &NetworkSettings) {
    let addr = if settings.mode == ProxyMode::All { settings.address() } else { None };
    let _ = HTTP_PROXY.set(addr);
}

/// A web client builder that goes through the proxy when "All" is on.
pub fn http() -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder();
    match HTTP_PROXY.get().copied().flatten() {
        Some(addr) => match reqwest::Proxy::all(format!("socks5h://{addr}")) {
            Ok(proxy) => builder.proxy(proxy),
            Err(_) => builder,
        },
        None => builder,
    }
}

/// The relay pool's proxy policy.
pub(crate) fn relay_proxy(settings: &NetworkSettings) -> Option<nostr_sdk::proxy::Proxy> {
    let addr = settings.address()?;
    match settings.mode {
        ProxyMode::All => Some(nostr_sdk::proxy::Proxy::all(addr)),
        ProxyMode::Onion => Some(nostr_sdk::proxy::Proxy::onion(addr)),
        ProxyMode::Off => None,
    }
}

impl crate::Core {
    /// The proxy settings in use (as they were when Nevermore started).
    pub fn network_running(&self) -> &NetworkSettings {
        &self.network
    }

    /// This computer's proxy settings.
    pub fn network_settings(&self) -> NetworkSettings {
        NetworkSettings::load(self.data_dir())
    }

    /// Save proxy settings; they apply the next time Nevermore starts. A
    /// proxy that's on needs a valid `ip:port`.
    pub fn set_network_settings(&self, settings: NetworkSettings) -> Result<(), CoreError> {
        if settings.mode != ProxyMode::Off && parse_address(&settings.proxy).is_none() {
            return Err(CoreError::Publish("enter the proxy as ip:port, e.g. 127.0.0.1:9050".into()));
        }
        settings.save(self.data_dir())
    }
}

/// Whether a host named by someone else is on the public internet: not this
/// computer, not the local network. (Names are judged as written; this is a
/// first line, not a defence against DNS that points inward.)
pub fn public_host(host: &str) -> bool {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    let v4_public = |ip: std::net::Ipv4Addr| {
        let o = ip.octets();
        !(ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_broadcast()
            || ip.is_multicast()
            // Carrier-grade NAT, 100.64.0.0/10.
            || (o[0] == 100 && (o[1] & 0xc0) == 64))
    };
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => v4_public(ip),
        Ok(std::net::IpAddr::V6(ip)) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return v4_public(v4);
            }
            let first = ip.segments()[0];
            !(ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || (first & 0xfe00) == 0xfc00  // unique local
                || (first & 0xffc0) == 0xfe80) // link-local
        }
        Err(_) => {
            // A name: needs a dot, and none of the local-only endings.
            host.contains('.')
                && !["localhost", "local", "lan", "internal", "home", "home.arpa", "intranet"]
                    .iter()
                    .any(|end| host == *end || host.ends_with(&format!(".{end}")))
        }
    }
}

/// Whether an address someone else gave is fit to fetch without being
/// asked (media that loads by itself, a preview, a file's fallback
/// server): encrypted (or an onion service) and on the public internet.
/// Plain http shows everyone on the way what you're looking at, and an
/// address on your own network is a request made from inside it.
pub fn public_web(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url.trim()) else { return false };
    let Some(host) = u.host_str() else { return false };
    let onion = host.to_ascii_lowercase().ends_with(".onion");
    public_host(host) && (u.scheme() == "https" || (onion && u.scheme() == "http"))
}

/// A web client for addresses other people chose: it follows a redirect
/// only to another address that passes `public_web` (a public page could
/// otherwise send the request on to your router), a few at most.
pub fn http_abroad() -> reqwest::ClientBuilder {
    http().redirect(reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 4 {
            attempt.error("too many redirects")
        } else if public_web(attempt.url().as_str()) {
            attempt.follow()
        } else {
            attempt.error("redirected off the public web")
        }
    }))
}

/// Read a JSON answer of at most `most` bytes: a server can't make us
/// read without end.
pub async fn json_capped<T: serde::de::DeserializeOwned>(mut r: reqwest::Response, most: usize) -> Result<T, String> {
    if r.content_length().is_some_and(|n| n as usize > most) {
        return Err("response too large".into());
    }
    let mut body = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|e| e.to_string())? {
        body.extend_from_slice(&chunk);
        if body.len() > most {
            return Err("response too large".into());
        }
    }
    serde_json::from_slice(&body).map_err(|e| e.to_string())
}

/// Whether a relay someone else named is fit to connect to: encrypted (or
/// an onion service), on the public internet.
pub fn public_relay(url: &nostr_sdk::prelude::RelayUrl) -> bool {
    let Ok(u) = reqwest::Url::parse(url.as_str()) else { return false };
    let Some(host) = u.host_str() else { return false };
    let onion = host.to_ascii_lowercase().ends_with(".onion");
    public_host(host) && (u.scheme() == "wss" || (onion && u.scheme() == "ws"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_encrypted_addresses_are_fetched_unasked() {
        for ok in ["https://example.com/a.png", "http://abcdef.onion/a.png", " https://8.8.8.8/x "] {
            assert!(public_web(ok), "{ok}");
        }
        for no in [
            "http://example.com/a.png",
            "https://192.168.1.1/admin",
            "https://localhost/x",
            "http://127.0.0.1:8080/",
            "https://router.lan/",
            "https://[::1]/",
            "ftp://example.com/",
            "example.com",
        ] {
            assert!(!public_web(no), "{no}");
        }
    }

    #[test]
    fn only_public_hosts_and_encrypted_relays() {
        for h in ["relay.damus.io", "8.8.8.8", "2606:4700::1111", "abcdef.onion"] {
            assert!(public_host(h), "{h}");
        }
        for h in [
            "localhost",
            "printer.local",
            "router.lan",
            "nas",
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.9",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "[::1]",
            "fc00::1",
            "fe80::1",
            "::ffff:192.168.1.1",
            "",
        ] {
            assert!(!public_host(h), "{h}");
        }
        let relay = |u: &str| public_relay(&nostr_sdk::prelude::RelayUrl::parse(u).unwrap());
        assert!(relay("wss://relay.damus.io"));
        assert!(relay("ws://abcdefabcdefabcdef.onion"));
        assert!(!relay("ws://relay.damus.io"), "unencrypted");
        assert!(!relay("wss://192.168.1.1"));
        assert!(!relay("ws://127.0.0.1:7777"));
        assert!(!relay("wss://localhost"));
    }

    #[test]
    fn only_a_literal_address_counts() {
        let s = |mode, proxy: &str| NetworkSettings { mode, proxy: proxy.into() };
        assert_eq!(s(ProxyMode::All, "127.0.0.1:9050").address(), Some("127.0.0.1:9050".parse().unwrap()));
        assert_eq!(s(ProxyMode::Off, "127.0.0.1:9050").address(), None);
        assert_eq!(s(ProxyMode::All, "localhost:9050").address(), None, "no DNS lookup for the proxy itself");
        assert_eq!(s(ProxyMode::Onion, "garbage").address(), None);
    }
}
