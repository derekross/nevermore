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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_literal_address_counts() {
        let s = |mode, proxy: &str| NetworkSettings { mode, proxy: proxy.into() };
        assert_eq!(s(ProxyMode::All, "127.0.0.1:9050").address(), Some("127.0.0.1:9050".parse().unwrap()));
        assert_eq!(s(ProxyMode::Off, "127.0.0.1:9050").address(), None);
        assert_eq!(s(ProxyMode::All, "localhost:9050").address(), None, "no DNS lookup for the proxy itself");
        assert_eq!(s(ProxyMode::Onion, "garbage").address(), None);
    }
}
