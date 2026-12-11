//! Wallet (NIP-47 Nostr Wallet Connect) and zaps (NIP-57).
//!
//! - The wallet connection string lives only in the OS keyring.
//! - Every zap is checked against hard limits before anything is signed:
//!   a per-zap cap and a daily budget (Settings › Wallet). The UI asks for
//!   confirmation above a lower threshold, and always for accounts flagged as
//!   compromised.
//! - The invoice is checked against the amount asked for before paying.
//! - The zap request (kind 9734) is signed by your remote signer and audited.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nostr_sdk::prelude::*;
use nwc::prelude::{NostrWalletConnect, NostrWalletConnectUri, PayInvoiceRequest};
use serde::{Deserialize, Serialize};

use crate::{Core, CoreError};
use nm_keyring::Secret;
use nm_store::nostr_database::NostrDatabase;

const SPEND_FILE: &str = "wallet-spend.json";

/// What a zap needs: who, how much, and optionally which note.
#[derive(Debug, Clone)]
pub struct ZapTarget {
    pub recipient: PublicKey,
    pub event: Option<EventId>,
    pub sats: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WalletInfo {
    pub connected: bool,
    pub alias: Option<String>,
    pub balance_sats: Option<u64>,
    pub spent_today: u64,
}

/// Sats spent through Nevermore today (local day count since the epoch).
#[derive(Debug, Default, Serialize, Deserialize)]
struct Spend {
    day: u64,
    sats: u64,
}

fn today() -> u64 {
    Timestamp::now().as_secs() / 86_400
}

impl Spend {
    fn load(dir: &Path) -> Self {
        let s: Spend = std::fs::read_to_string(dir.join(SPEND_FILE))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if s.day == today() { s } else { Spend { day: today(), sats: 0 } }
    }
    fn save(&self, dir: &Path) {
        if let Ok(json) = serde_json::to_string(self) {
            let _ = std::fs::write(dir.join(SPEND_FILE), json);
        }
    }
}

/// Amount in millisats encoded in a BOLT11 invoice's human-readable part, if
/// any ("lnbc2500u1…" → 250 000 000 msat).
pub fn bolt11_msats(invoice: &str) -> Option<u64> {
    let lower = invoice.trim().to_ascii_lowercase();
    let lower = lower.strip_prefix("lightning:").unwrap_or(&lower);
    let hrp = &lower[..lower.rfind('1')?];
    let rest = hrp.strip_prefix("ln")?;
    // Currency prefix: letters before the amount digits.
    let digits_start = rest.find(|c: char| c.is_ascii_digit())?;
    let amount = &rest[digits_start..];
    let (num, mult) = match amount.chars().last()? {
        c @ ('m' | 'u' | 'n' | 'p') => (&amount[..amount.len() - 1], Some(c)),
        _ => (amount, None),
    };
    let n: u64 = num.parse().ok()?;
    // 1 BTC = 10^11 msat.
    Some(match mult {
        None => n.checked_mul(100_000_000_000)?,
        Some('m') => n.checked_mul(100_000_000)?,
        Some('u') => n.checked_mul(100_000)?,
        Some('n') => n.checked_mul(100)?,
        Some('p') => n / 10,
        _ => unreachable!(),
    })
}

/// The LNURL-pay endpoint for a lightning address (name@domain) or lud06.
pub fn lnurl_endpoint(lud16: Option<&str>, lud06: Option<&str>) -> Option<Url> {
    if let Some(addr) = lud16.map(str::trim).filter(|a| a.contains('@')) {
        let (name, domain) = addr.split_once('@')?;
        if name.is_empty() || domain.is_empty() || domain.contains('/') {
            return None;
        }
        return Url::parse(&format!("https://{domain}/.well-known/lnurlp/{name}")).ok();
    }
    let lud06 = lud06?.trim().to_ascii_lowercase();
    let (hrp, data) = bech32::decode(&lud06).ok()?;
    (hrp.as_str() == "lnurl").then_some(())?;
    let url = Url::parse(std::str::from_utf8(&data).ok()?).ok()?;
    (url.scheme() == "https").then_some(url)
}

fn encode_lnurl(url: &Url) -> Option<String> {
    let hrp = bech32::Hrp::parse("lnurl").ok()?;
    bech32::encode::<bech32::Bech32>(hrp, url.as_str().as_bytes()).ok()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PayParams {
    callback: String,
    min_sendable: u64,
    max_sendable: u64,
    #[serde(default)]
    allows_nostr: bool,
    nostr_pubkey: Option<String>,
}

#[derive(Debug, Deserialize)]
struct InvoiceResponse {
    pr: Option<String>,
    reason: Option<String>,
}

fn zap_err(msg: impl Into<String>) -> CoreError {
    CoreError::Publish(msg.into())
}

impl Core {
    async fn wallet(&self) -> Result<Option<NostrWalletConnect>, CoreError> {
        let Some(uri) = self.keyring.get(&Secret::WalletConnection)? else { return Ok(None) };
        let uri = NostrWalletConnectUri::parse(uri.as_str())
            .map_err(|_| zap_err("the saved wallet connection is invalid"))?;
        Ok(Some(NostrWalletConnect::builder(uri).timeout(Duration::from_secs(30)).build()))
    }

    /// Check a wallet connection string works, then keep it in the keyring.
    pub async fn connect_wallet(&self, uri: &str) -> Result<WalletInfo, CoreError> {
        let parsed = NostrWalletConnectUri::parse(uri.trim())
            .map_err(|_| zap_err("that isn't a wallet connection (nostr+walletconnect://…)"))?;
        let nwc = NostrWalletConnect::new(parsed);
        let balance = tokio::time::timeout(Duration::from_secs(20), nwc.get_balance()).await;
        let ok = matches!(balance, Ok(Ok(_)));
        let info = tokio::time::timeout(Duration::from_secs(10), nwc.get_info()).await.ok().and_then(|r| r.ok());
        nwc.shutdown().await;
        if !ok && info.is_none() {
            return Err(zap_err("the wallet didn't answer; check the connection string and that the wallet is online"));
        }
        self.keyring.put(&Secret::WalletConnection, uri.trim())?;
        Ok(WalletInfo {
            connected: true,
            alias: info.and_then(|i| i.alias),
            balance_sats: balance.ok().and_then(|r| r.ok()).map(|b| b.balance / 1000),
            spent_today: Spend::load(&self.data_dir).sats,
        })
    }

    pub async fn disconnect_wallet(&self) -> Result<(), CoreError> {
        self.keyring.delete(&Secret::WalletConnection)?;
        Ok(())
    }

    pub async fn wallet_info(&self) -> WalletInfo {
        let spent_today = Spend::load(&self.data_dir).sats;
        let Ok(Some(nwc)) = self.wallet().await else {
            return WalletInfo { connected: false, alias: None, balance_sats: None, spent_today };
        };
        let balance = tokio::time::timeout(Duration::from_secs(15), nwc.get_balance()).await.ok().and_then(|r| r.ok());
        nwc.shutdown().await;
        WalletInfo { connected: true, alias: None, balance_sats: balance.map(|b| b.balance / 1000), spent_today }
    }

    /// Hard limits: refuse before anything is signed or paid.
    pub async fn check_zap_limits(&self, sats: u64) -> Result<(), CoreError> {
        let prefs = self.prefs.read().await;
        if sats == 0 {
            return Err(zap_err("choose an amount"));
        }
        if sats > prefs.zap_max_sats {
            return Err(zap_err(format!(
                "{sats} sats is over your limit of {} per zap (Settings › Wallet)",
                prefs.zap_max_sats
            )));
        }
        let spent = Spend::load(&self.data_dir).sats;
        if spent + sats > prefs.zap_daily_sats {
            return Err(zap_err(format!(
                "that would pass your daily budget of {} sats ({spent} spent today; Settings › Wallet)",
                prefs.zap_daily_sats
            )));
        }
        Ok(())
    }

    /// Why this zap needs an explicit "yes" first, if it does: a large
    /// amount, or an account your network says was compromised.
    pub async fn zap_warning(self: &Arc<Self>, target: &ZapTarget) -> Option<String> {
        use nm_trust::attest::Status;
        match self.attestation_status(&target.recipient).await {
            Status::Migrated { .. } | Status::Compromised { .. } => {
                return Some(
                    "People you trust say this account was compromised. The money may go to whoever took it over."
                        .into(),
                );
            }
            Status::Disputed { .. } => {
                return Some("People you trust disagree about whether this account was compromised.".into());
            }
            _ => {}
        }
        let above = self.prefs.read().await.zap_confirm_above;
        (target.sats > above).then(|| format!("That's more than your {above} sats confirm-above setting."))
    }

    /// Zap someone (optionally for a note) through your connected wallet.
    pub async fn zap(self: &Arc<Self>, target: ZapTarget) -> Result<u64, CoreError> {
        self.check_zap_limits(target.sats).await?;
        let nwc = self.wallet().await?.ok_or_else(|| zap_err("connect a wallet first (Settings › Wallet)"))?;
        let me = self.account().await.ok_or(CoreError::SignedOut)?;

        // Their lightning address, from their profile.
        let profile = self
            .store
            .query(Filter::new().author(target.recipient).kind(Kind::Metadata).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next())
            .and_then(|e| Metadata::from_json(&e.content).ok())
            .ok_or_else(|| zap_err("their profile hasn't loaded yet"))?;
        let endpoint = lnurl_endpoint(profile.lud16.as_deref(), profile.lud06.as_deref())
            .ok_or_else(|| zap_err("they don't have a lightning address in their profile"))?;

        let http =
            reqwest::Client::builder().timeout(Duration::from_secs(15)).build().map_err(|e| zap_err(e.to_string()))?;
        let params: PayParams = http
            .get(endpoint.clone())
            .send()
            .await
            .map_err(|e| zap_err(format!("couldn't reach their lightning address: {e}")))?
            .json()
            .await
            .map_err(|_| zap_err("their lightning address didn't answer properly"))?;
        if !params.allows_nostr || params.nostr_pubkey.is_none() {
            return Err(zap_err("their lightning address doesn't support zaps"));
        }
        let msats = target.sats * 1000;
        if msats < params.min_sendable || msats > params.max_sendable {
            return Err(zap_err(format!(
                "their wallet takes {}–{} sats",
                params.min_sendable.div_ceil(1000),
                params.max_sendable / 1000
            )));
        }
        let callback = Url::parse(&params.callback).map_err(|_| zap_err("their wallet gave a bad callback"))?;
        if callback.scheme() != "https" {
            return Err(zap_err("their wallet's callback isn't https"));
        }

        // The zap request, signed by your signer.
        let relays: Vec<RelayUrl> =
            self.user_relays.read().await.iter().filter_map(|r| RelayUrl::parse(r).ok()).take(5).collect();
        let mut data = ZapRequestData::new(target.recipient, relays).amount(msats).message(target.message.clone());
        if let Some(lnurl) = encode_lnurl(&endpoint) {
            data = data.lnurl(lnurl);
        }
        data.event_id = target.event;
        let unsigned = data.into_event_builder().finalize_unsigned(me);
        let request = self.sign_only(unsigned, &format!("zap {} sats", target.sats)).await?;

        let mut url = callback;
        url.query_pairs_mut().append_pair("amount", &msats.to_string()).append_pair("nostr", &request.as_json());
        if let Some(lnurl) = encode_lnurl(&endpoint) {
            url.query_pairs_mut().append_pair("lnurl", &lnurl);
        }
        let invoice: InvoiceResponse = http
            .get(url)
            .send()
            .await
            .map_err(|e| zap_err(format!("their wallet didn't make an invoice: {e}")))?
            .json()
            .await
            .map_err(|_| zap_err("their wallet sent a bad invoice"))?;
        let pr = invoice.pr.ok_or_else(|| zap_err(invoice.reason.unwrap_or_else(|| "their wallet refused".into())))?;
        if bolt11_msats(&pr) != Some(msats) {
            return Err(zap_err("their invoice was for a different amount, so it wasn't paid"));
        }

        // Count it against today's budget before paying (a failed payment
        // over-counts, which errs on the safe side).
        let mut spend = Spend::load(&self.data_dir);
        spend.sats += target.sats;
        spend.save(&self.data_dir);
        let paid = nwc.pay_invoice(PayInvoiceRequest { id: None, invoice: pr, amount: None }).await;
        nwc.shutdown().await;
        match paid {
            Ok(_) => Ok(target.sats),
            Err(e) => {
                let mut spend = Spend::load(&self.data_dir);
                spend.sats = spend.sats.saturating_sub(target.sats);
                spend.save(&self.data_dir);
                Err(zap_err(format!("the payment failed: {e}")))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_clients_build_with_one_provider() {
        // Regression: two rustls providers in the build made every new TLS
        // connection panic.
        crate::install_tls_provider();
        reqwest::Client::builder().build().expect("https client");
        let _ = rustls::ClientConfig::builder();
    }

    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn https_requests_work() {
        crate::install_tls_provider();
        let r = reqwest::get("https://blossom.primal.net/").await.expect("TLS handshake and request");
        assert!(r.status().as_u16() < 500);
    }

    #[test]
    fn invoice_amounts() {
        assert_eq!(bolt11_msats("lnbc2500u1pvjluez"), Some(250_000_000));
        assert_eq!(bolt11_msats("lnbc210n1pxyz"), Some(21_000));
        assert_eq!(bolt11_msats("LNBC1m1abc"), Some(100_000_000));
        assert_eq!(bolt11_msats("lntb10u1abc"), Some(1_000_000));
        assert_eq!(bolt11_msats("lnbcrt50n1abc"), Some(5_000));
        assert_eq!(bolt11_msats("lnbc1pvjluez"), None, "no amount");
    }

    #[test]
    fn lightning_addresses() {
        assert_eq!(
            lnurl_endpoint(Some("derek@example.com"), None).unwrap().as_str(),
            "https://example.com/.well-known/lnurlp/derek"
        );
        assert!(lnurl_endpoint(Some("nope"), None).is_none());
        let url = Url::parse("https://example.com/lnurlp/derek").unwrap();
        let lud06 = encode_lnurl(&url).unwrap();
        assert_eq!(lnurl_endpoint(None, Some(&lud06)).unwrap(), url);
    }
}
