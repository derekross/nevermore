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

const SPEND: &str = "wallet-spend";

/// What a zap needs: who, how much, and optionally which note.
#[derive(Debug, Clone)]
pub struct ZapTarget {
    pub recipient: PublicKey,
    pub event: Option<EventId>,
    pub sats: u64,
    pub message: String,
}

/// Most people one zap is split between (NIP-57 appendix G).
pub const MAX_SPLIT: usize = 8;

/// How `sats` divide among a note's `zap` tags (NIP-57 appendix G): by
/// weight; equally if no tag has one; tags without a weight get nothing when
/// others have one. Rounding leftovers go to the biggest shares. Empty when
/// the note has no zap tags (zap its author).
pub fn zap_split(event: &Event, sats: u64) -> Vec<(PublicKey, Option<RelayUrl>, u64)> {
    let mut parts: Vec<(PublicKey, Option<RelayUrl>, Option<f64>)> = Vec::new();
    for t in event.tags.iter().filter(|t| t.kind() == "zap") {
        let s = t.as_slice();
        let Some(pk) = s.get(1).and_then(|h| PublicKey::from_hex(h).ok()) else { continue };
        if parts.iter().any(|p| p.0 == pk) {
            continue;
        }
        let relay = s.get(2).and_then(|r| RelayUrl::parse(r).ok());
        let weight = s.get(3).and_then(|w| w.trim().parse::<f64>().ok()).filter(|w| w.is_finite() && *w >= 0.0);
        parts.push((pk, relay, weight));
    }
    parts.truncate(MAX_SPLIT);
    if parts.is_empty() {
        return Vec::new();
    }
    let any_weight = parts.iter().any(|p| p.2.is_some());
    let weights: Vec<f64> = parts.iter().map(|p| if any_weight { p.2.unwrap_or(0.0) } else { 1.0 }).collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return Vec::new();
    }
    let mut shares: Vec<u64> = weights.iter().map(|w| ((sats as f64) * w / total).floor() as u64).collect();
    let mut left = sats.saturating_sub(shares.iter().sum());
    let mut order: Vec<usize> = (0..parts.len()).filter(|i| weights[*i] > 0.0).collect();
    order.sort_by(|a, b| weights[*b].total_cmp(&weights[*a]).then(a.cmp(b)));
    for i in order.iter().cycle() {
        if left == 0 {
            break;
        }
        shares[*i] += 1;
        left -= 1;
    }
    parts.into_iter().zip(shares).filter(|(_, s)| *s > 0).map(|((pk, relay, _), s)| (pk, relay, s)).collect()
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
    async fn load(store: &nm_store::Store, dir: &Path) -> Self {
        let s: Spend = crate::saved::read(store, dir, SPEND).await.unwrap_or_default();
        if s.day == today() { s } else { Spend { day: today(), sats: 0 } }
    }
    async fn save(&self, store: &nm_store::Store) -> Result<(), CoreError> {
        crate::saved::write(store, SPEND, self).await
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

/// Whether an invoice was made for this zap request: its description hash,
/// if it has one, is the request's. (Wallets that describe the invoice in
/// words instead say nothing either way.)
pub(crate) fn invoice_is_for(invoice: &crate::invoice::Invoice, request_json: &str) -> bool {
    use sha2::Digest;
    match &invoice.description_hash {
        Some(hash) => hash.eq_ignore_ascii_case(&hex::encode(sha2::Sha256::digest(request_json.as_bytes()))),
        None => true,
    }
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
    pub(crate) async fn wallet(&self) -> Result<Option<NostrWalletConnect>, CoreError> {
        let Some(uri) = self.keyring.get(&self.wallet_secret().await?)? else { return Ok(None) };
        let uri = NostrWalletConnectUri::parse(uri.as_str())
            .map_err(|_| zap_err("the saved wallet connection is invalid"))?;
        Ok(Some(self.wallet_for(uri)))
    }

    /// A wallet connection, through the proxy when one is set (its relay
    /// would otherwise see your address).
    fn wallet_for(&self, uri: NostrWalletConnectUri) -> NostrWalletConnect {
        let mut builder = NostrWalletConnect::builder(uri).timeout(Duration::from_secs(30));
        if let Some(proxy) = crate::network::relay_proxy(&self.network) {
            builder = builder.relay(RelayOptions::default().proxy(proxy));
        }
        builder.build()
    }

    /// Check a wallet connection string works, then keep it in the keyring.
    pub async fn connect_wallet(&self, uri: &str) -> Result<WalletInfo, CoreError> {
        let parsed = NostrWalletConnectUri::parse(uri.trim())
            .map_err(|_| zap_err("that isn't a wallet connection (nostr+walletconnect://…)"))?;
        let nwc = self.wallet_for(parsed);
        let balance = tokio::time::timeout(Duration::from_secs(20), nwc.get_balance()).await;
        let ok = matches!(balance, Ok(Ok(_)));
        let info = tokio::time::timeout(Duration::from_secs(10), nwc.get_info()).await.ok().and_then(|r| r.ok());
        nwc.shutdown().await;
        if !ok && info.is_none() {
            return Err(zap_err("the wallet didn't answer; check the connection string and that the wallet is online"));
        }
        self.keyring.put(&self.wallet_secret().await?, uri.trim())?;
        Ok(WalletInfo {
            connected: true,
            alias: info.and_then(|i| i.alias),
            balance_sats: balance.ok().and_then(|r| r.ok()).map(|b| b.balance / 1000),
            spent_today: Spend::load(&self.store, &self.data_dir).await.sats,
        })
    }

    pub async fn disconnect_wallet(&self) -> Result<(), CoreError> {
        self.keyring.delete(&self.wallet_secret().await?)?;
        Ok(())
    }

    /// Where the signed-in account's wallet connection is kept.
    async fn wallet_secret(&self) -> Result<Secret, CoreError> {
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        Ok(Secret::WalletConnection { account: me.to_hex() })
    }

    pub async fn wallet_info(&self) -> WalletInfo {
        let spent_today = Spend::load(&self.store, &self.data_dir).await.sats;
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
        let spent = Spend::load(&self.store, &self.data_dir).await.sats;
        if spent + sats > prefs.zap_daily_sats {
            return Err(zap_err(format!(
                "that would pass your daily budget of {} sats ({spent} spent today; Settings › Wallet)",
                prefs.zap_daily_sats
            )));
        }
        Ok(())
    }

    /// Count a payment against today's budget before making it (give it
    /// back with `release_spend` if it fails). Checked and reserved under
    /// one lock, so two payments at once can't both fit under the budget.
    pub(crate) async fn reserve_spend(&self, sats: u64) -> Result<(), CoreError> {
        let _guard = BUDGET.lock().await;
        let daily = self.prefs.read().await.zap_daily_sats;
        let mut spend = Spend::load(&self.store, &self.data_dir).await;
        if spend.sats + sats > daily {
            return Err(zap_err(format!(
                "that would pass your daily budget of {daily} sats ({} spent today; Settings › Wallet)",
                spend.sats
            )));
        }
        spend.sats += sats;
        // Not counted, not paid: a budget that can't be kept isn't one.
        spend.save(&self.store).await
    }

    /// A reserved payment didn't happen: give its sats back to the budget.
    pub(crate) async fn release_spend(&self, sats: u64) {
        let _guard = BUDGET.lock().await;
        let mut spend = Spend::load(&self.store, &self.data_dir).await;
        spend.sats = spend.sats.saturating_sub(sats);
        if let Err(e) = spend.save(&self.store).await {
            tracing::warn!("couldn't give {sats} sats back to today's budget: {e}");
        }
    }

    /// A warning to show when writing to someone (a reply or a message):
    /// people you trust say their key was compromised, so whoever reads it
    /// may not be them. Fetches the claims and vouches about them first.
    pub async fn key_warning(self: &Arc<Self>, who: &PublicKey) -> Option<String> {
        use nm_trust::attest::Status;
        let status = self.attestation_status(who).await;
        if !status.is_confident() {
            return None;
        }
        match status {
            Status::Migrated { .. } => Some(
                "People you trust say this key was compromised and its owner moved to a new account. \
                 Whoever reads this may not be them."
                    .into(),
            ),
            Status::Compromised { .. } => {
                Some("People you trust say this key was compromised. Whoever reads this may not be them.".into())
            }
            Status::Disputed { .. } => Some("People you trust disagree about whether this key was compromised.".into()),
            _ => None,
        }
    }

    /// Why this zap needs an explicit "yes" first, if it does: a large
    /// amount, or an account your network says was compromised.
    pub async fn zap_warning(self: &Arc<Self>, target: &ZapTarget) -> Option<String> {
        use nm_trust::attest::Status;
        let mut who = vec![target.recipient];
        who.extend(self.zap_recipients(target).await.into_iter().map(|(p, _)| p));
        who.dedup();
        for pk in who {
            match self.attestation_status(&pk).await {
                Status::Migrated { .. } | Status::Compromised { .. } => {
                    return Some(
                        "People you trust say an account this goes to was compromised. The money may go to whoever took it over."
                            .into(),
                    );
                }
                Status::Disputed { .. } => {
                    return Some(
                        "People you trust disagree about whether an account this goes to was compromised.".into(),
                    );
                }
                _ => {}
            }
        }
        let above = self.prefs.read().await.zap_confirm_above;
        (target.sats > above).then(|| format!("That's more than your {above} sats confirm-above setting."))
    }

    /// Who a zap goes to: the note's zap split if it has one, otherwise the
    /// recipient. (pubkey, sats) pairs; split recipients' profiles fetched.
    pub async fn zap_recipients(self: &Arc<Self>, target: &ZapTarget) -> Vec<(PublicKey, u64)> {
        let zapped = match target.event {
            Some(id) => self.event(&id).await,
            None => None,
        };
        let split = zapped.as_ref().map(|e| zap_split(e, target.sats)).unwrap_or_default();
        if split.is_empty() {
            return vec![(target.recipient, target.sats)];
        }
        let who: Vec<PublicKey> = split.iter().map(|(p, _, _)| *p).collect();
        self.ensure_profiles(&who).await;
        split.into_iter().map(|(p, _, s)| (p, s)).collect()
    }

    /// Zap someone (optionally for a note) through your connected wallet.
    /// A note with zap tags splits the amount between them.
    pub async fn zap(self: &Arc<Self>, target: ZapTarget) -> Result<u64, CoreError> {
        self.check_zap_limits(target.sats).await?;
        let nwc = self.wallet().await?.ok_or_else(|| zap_err("connect a wallet first (Settings › Wallet)"))?;
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let parts = self.zap_recipients(&target).await;
        let mut paid = 0;
        let mut result = Ok(());
        for (recipient, sats) in &parts {
            let part = ZapTarget { recipient: *recipient, sats: *sats, ..target.clone() };
            match self.zap_part(&nwc, me, part).await {
                Ok(s) => paid += s,
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        nwc.shutdown().await;
        match result {
            Ok(()) => Ok(paid),
            Err(e) if paid > 0 => Err(zap_err(format!("paid {paid} of {} sats, then stopped: {e}", target.sats))),
            Err(e) => Err(e),
        }
    }

    /// One zap: their lightning address, a signed zap request, the invoice
    /// checked against the amount, the budget reserved, then paid.
    async fn zap_part(
        self: &Arc<Self>,
        nwc: &NostrWalletConnect,
        me: PublicKey,
        target: ZapTarget,
    ) -> Result<u64, CoreError> {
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

        // Their lightning address is theirs to choose: it's asked only on
        // the public web, and so is wherever it sends us on.
        if !crate::network::public_web(endpoint.as_str()) {
            return Err(zap_err("their lightning address isn't on the public web"));
        }
        let http = crate::network::http_abroad()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| zap_err(e.to_string()))?;
        let params: PayParams = http
            .get(endpoint.clone())
            .send()
            .await
            .map_err(|e| zap_err(format!("couldn't reach their lightning address: {e}")))
            .map(json_capped)?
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
        if !crate::network::public_web(callback.as_str()) {
            return Err(zap_err("their wallet's callback isn't a public https address"));
        }

        // The zap request, signed by your signer.
        let mut relays: Vec<RelayUrl> =
            self.user_relays.read().await.iter().filter_map(|r| RelayUrl::parse(r).ok()).take(5).collect();
        // Zapping something addressable (a stream, an article): name it by
        // its address too, so the receipt shows where it belongs (a stream's
        // chat lists zaps by `a`), and send the receipt to a stream's relays.
        let zapped = match target.event {
            Some(id) => self.event(&id).await,
            None => None,
        };
        let coordinate = zapped
            .as_ref()
            .filter(|e| e.kind.is_addressable())
            .map(|e| Coordinate::new(e.kind, e.pubkey).identifier(e.tags.identifier().unwrap_or_default()));
        if let Some(e) = zapped.as_ref().filter(|e| e.kind.as_u16() == 30311) {
            let theirs = e
                .tags
                .iter()
                .filter(|t| t.kind() == "relays")
                .flat_map(|t| t.as_slice().iter().skip(1))
                .filter_map(|u| RelayUrl::parse(u).ok())
                .take(4);
            for r in theirs {
                if !relays.contains(&r) {
                    relays.push(r);
                }
            }
        }
        let mut data = ZapRequestData::new(target.recipient, relays).amount(msats).message(target.message.clone());
        if let Some(lnurl) = encode_lnurl(&endpoint) {
            data = data.lnurl(lnurl);
        }
        data.event_id = target.event;
        data.event_coordinate = coordinate;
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
            .map_err(|e| zap_err(format!("their wallet didn't make an invoice: {e}")))
            .map(json_capped)?
            .await
            .map_err(|_| zap_err("their wallet sent a bad invoice"))?;
        let pr = invoice.pr.ok_or_else(|| zap_err(invoice.reason.unwrap_or_else(|| "their wallet refused".into())))?;
        if bolt11_msats(&pr) != Some(msats) {
            return Err(zap_err("their invoice was for a different amount, so it wasn't paid"));
        }
        // A zap's invoice commits to the zap request (NIP-57: its
        // description hash is the request's sha256). One that commits to
        // something else is an invoice for something else.
        let read = crate::invoice::decode(&pr).ok_or_else(|| zap_err("their wallet's invoice couldn't be read"))?;
        if !invoice_is_for(&read, &request.as_json()) {
            return Err(zap_err("their invoice wasn't made for this zap, so it wasn't paid"));
        }

        // Count it against today's budget before paying (a failed payment is
        // given back).
        self.reserve_spend(target.sats).await?;
        let paid = nwc.pay_invoice(PayInvoiceRequest { id: None, invoice: pr, amount: None }).await;
        match paid {
            Ok(_) => Ok(target.sats),
            Err(e) => {
                self.release_spend(target.sats).await;
                Err(zap_err(format!("the payment failed: {e}")))
            }
        }
    }
}

/// What a zap receipt claims, after checking it holds together.
#[derive(Debug, Clone, PartialEq)]
pub struct ZapFacts {
    /// Who zapped (the request's signer).
    pub zapper: PublicKey,
    pub recipient: PublicKey,
    /// Paid, from the invoice (not the request's claim).
    pub msats: u64,
    pub event: Option<EventId>,
}

/// Check a zap receipt (NIP-57 appendix F) without the network: the request
/// inside is a signed 9734, the invoice's amount matches the amount asked
/// for, and the receipt is for the same person and note as the request.
/// Whether the receipt's signer is the recipient's wallet service is
/// checked by [`Core::verify_zap`].
pub fn check_receipt(receipt: &Event) -> Result<ZapFacts, &'static str> {
    let tag =
        |e: &Event, name: &str| e.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content()).map(str::to_string);
    if receipt.kind != Kind::ZapReceipt {
        return Err("not a zap receipt");
    }
    let request = tag(receipt, "description").ok_or("no zap request inside")?;
    let request = Event::from_json(&request).map_err(|_| "the zap request is unreadable")?;
    if request.kind != Kind::ZapRequest {
        return Err("the zap request has the wrong kind");
    }
    request.verify().map_err(|_| "the zap request's signature is invalid")?;
    let msats = tag(receipt, "bolt11").as_deref().and_then(bolt11_msats).ok_or("no readable invoice")?;
    if let Some(asked) = tag(&request, "amount").and_then(|a| a.parse::<u64>().ok())
        && asked != msats
    {
        return Err("the invoice amount doesn't match the request");
    }
    let recipient = receipt.tags.public_keys().next().ok_or("no recipient")?;
    if request.tags.public_keys().next() != Some(recipient) {
        return Err("the receipt is for someone else than the request");
    }
    let event = receipt.tags.event_ids().next();
    if let Some(id) = event
        && request.tags.event_ids().next() != Some(id)
    {
        return Err("the receipt is for another note than the request");
    }
    Ok(ZapFacts { zapper: request.pubkey, recipient, msats, event })
}

/// Held while reading and updating today's zap spending.
static BUDGET: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Lightning servers answer with small JSON: refuse anything bigger than
/// this rather than reading an endless body.
const MAX_LNURL_BODY: usize = 64 * 1024;

async fn json_capped<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> Result<T, String> {
    crate::network::json_capped(r, MAX_LNURL_BODY).await
}

/// Recipients' wallet-service keys (LNURL `nostrPubkey`), looked up once per
/// session. `None` inside: they have no zap-capable wallet.
static PROVIDERS: std::sync::LazyLock<tokio::sync::Mutex<std::collections::HashMap<PublicKey, Option<PublicKey>>>> =
    std::sync::LazyLock::new(Default::default);

/// Lightning servers that didn't answer, and when: not asked again for a
/// minute, or every look at the bell would wait for each of them.
static UNREACHED: std::sync::LazyLock<tokio::sync::Mutex<std::collections::HashMap<PublicKey, std::time::Instant>>> =
    std::sync::LazyLock::new(Default::default);
const ASK_AGAIN: Duration = Duration::from_secs(60);

async fn remember_provider(recipient: PublicKey, key: Option<PublicKey>) {
    let mut known = PROVIDERS.lock().await;
    if known.len() >= 5_000 {
        known.clear();
    }
    known.insert(recipient, key);
}

/// Keys known to sign zap receipts: every wallet service seen for someone
/// whose lightning address was looked up (kept between sessions). A receipt
/// for a stranger, whose own address isn't looked up, counts only when one
/// of these signed it: anyone can sign a receipt that merely holds
/// together.
static SERVICES: std::sync::LazyLock<tokio::sync::Mutex<Option<std::collections::HashSet<PublicKey>>>> =
    std::sync::LazyLock::new(Default::default);
const SERVICES_SCOPE: &str = "zaps";
const SERVICES_KEY: &str = "services";
const SERVICES_KEEP: usize = 400;

impl Core {
    /// Whether this key is a wallet service that signs zap receipts.
    async fn zap_service_known(&self, key: &PublicKey) -> bool {
        let mut services = SERVICES.lock().await;
        if services.is_none() {
            let saved: Vec<String> = self
                .store
                .get_value(SERVICES_SCOPE, SERVICES_KEY)
                .await
                .ok()
                .flatten()
                .and_then(|j| serde_json::from_str(&j).ok())
                .unwrap_or_default();
            *services = Some(saved.iter().filter_map(|h| PublicKey::from_hex(h).ok()).collect());
        }
        services.as_ref().is_some_and(|s| s.contains(key))
    }

    /// A wallet service's key, learned from a lightning address.
    async fn remember_zap_service(&self, key: PublicKey) {
        if self.zap_service_known(&key).await {
            return;
        }
        let list: Vec<String> = {
            let mut services = SERVICES.lock().await;
            let set = services.get_or_insert_with(Default::default);
            if set.len() >= SERVICES_KEEP {
                return;
            }
            set.insert(key);
            set.iter().map(|k| k.to_hex()).collect()
        };
        if let Ok(json) = serde_json::to_string(&list) {
            let _ = self.store.set_value(SERVICES_SCOPE, SERVICES_KEY, &json).await;
        }
    }

    /// The key that signs zap receipts for this person, from their lightning
    /// address. `Err` when it couldn't be looked up right now.
    async fn zap_provider(&self, recipient: &PublicKey, lookup: bool) -> Result<Option<PublicKey>, ()> {
        if let Some(known) = PROVIDERS.lock().await.get(recipient) {
            return Ok(*known);
        }
        // Looking it up contacts their lightning server, which sees your IP:
        // only for you and people you follow, unless you opened their page.
        let me = self.account().await;
        if !lookup && me != Some(*recipient) {
            let follows = match me {
                Some(m) => self.follows(&m).await,
                None => Vec::new(),
            };
            if !follows.contains(recipient) {
                return Err(());
            }
        }
        let profile = self
            .store
            .query(Filter::new().author(*recipient).kind(Kind::Metadata).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next())
            .and_then(|e| Metadata::from_json(&e.content).ok())
            .ok_or(())?;
        let Some(endpoint) = lnurl_endpoint(profile.lud16.as_deref(), profile.lud06.as_deref()) else {
            remember_provider(*recipient, None).await;
            return Ok(None);
        };
        if !crate::network::public_web(endpoint.as_str()) {
            PROVIDERS.lock().await.insert(*recipient, None);
            return Ok(None);
        }
        if UNREACHED.lock().await.get(recipient).is_some_and(|at| at.elapsed() < ASK_AGAIN) {
            return Err(());
        }
        let http = crate::network::http_abroad().timeout(Duration::from_secs(5)).build().map_err(|_| ())?;
        let answer = async { json_capped::<PayParams>(http.get(endpoint).send().await.ok()?).await.ok() }.await;
        let Some(params) = answer else {
            let mut unreached = UNREACHED.lock().await;
            unreached.retain(|_, at| at.elapsed() < ASK_AGAIN);
            unreached.insert(*recipient, std::time::Instant::now());
            return Err(());
        };
        let key =
            params.allows_nostr.then_some(params.nostr_pubkey).flatten().and_then(|k| PublicKey::from_hex(&k).ok());
        remember_provider(*recipient, key).await;
        if let Some(key) = key {
            self.remember_zap_service(key).await;
        }
        Ok(key)
    }

    /// Check a zap receipt fully. `Ok(None)`: consistent, but the wallet
    /// service couldn't be reached to confirm who signed it. `Err(reason)`:
    /// not a genuine zap.
    pub async fn verify_zap(&self, receipt: &Event) -> Result<Option<ZapFacts>, &'static str> {
        self.verify_zap_with(receipt, false).await
    }

    /// Whether a receipt counts toward a note's zap total, and who zapped how
    /// much (msats). See `zap_counted`.
    pub(crate) async fn zap_counts(&self, receipt: &Event) -> Option<(PublicKey, u64)> {
        self.zap_counted(receipt, false).await.map(|f| (f.zapper, f.msats))
    }

    /// A receipt that counts toward a total: it holds together, and was
    /// signed by the recipient's wallet service. Where that can't be
    /// confirmed (a stranger's wallet isn't looked up, for privacy; or it
    /// didn't answer), it counts only if a known wallet service signed it:
    /// anyone can sign a receipt for an invoice that was never paid.
    /// `lookup`: look the recipient's wallet up even if you don't follow
    /// them (you opened their stream or page).
    pub async fn zap_counted(&self, receipt: &Event, lookup: bool) -> Option<ZapFacts> {
        let facts = check_receipt(receipt).ok()?;
        match self.zap_provider(&facts.recipient, lookup).await {
            Ok(Some(key)) if key == receipt.pubkey => Some(facts),
            Ok(_) => None,
            Err(()) => self.zap_service_known(&receipt.pubkey).await.then_some(facts),
        }
    }

    /// As `verify_zap`, looking up the recipient's wallet even if you don't
    /// follow them (you opened their stream or page).
    pub async fn verify_zap_with(&self, receipt: &Event, lookup: bool) -> Result<Option<ZapFacts>, &'static str> {
        let facts = check_receipt(receipt)?;
        match self.zap_provider(&facts.recipient, lookup).await {
            Ok(Some(key)) if key == receipt.pubkey => Ok(Some(facts)),
            Ok(Some(_)) => Err("it wasn't signed by their wallet service"),
            Ok(None) => Err("they have no zap-capable lightning address"),
            Err(()) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_zap_tags(tags: &[(&PublicKey, Option<&str>)]) -> Event {
        let tags = tags.iter().map(|(pk, w)| {
            let mut t = vec!["zap".to_string(), pk.to_hex(), "wss://relay.example".to_string()];
            if let Some(w) = w {
                t.push(w.to_string());
            }
            Tag::parse(t).unwrap()
        });
        EventBuilder::new(Kind::TextNote, "a collab").tags(tags).finalize(&Keys::generate()).unwrap()
    }

    #[test]
    fn zap_splits_follow_the_weights() {
        let (a, b, c) = (Keys::generate().public_key(), Keys::generate().public_key(), Keys::generate().public_key());
        // 1:1:2 of 1000 = 250, 250, 500.
        let e = with_zap_tags(&[(&a, Some("1")), (&b, Some("1")), (&c, Some("2"))]);
        let split: Vec<u64> = zap_split(&e, 1000).iter().map(|p| p.2).collect();
        assert_eq!(split, vec![250, 250, 500]);
        // No weights: equal, leftovers to the first; nothing lost.
        let e = with_zap_tags(&[(&a, None), (&b, None), (&c, None)]);
        let split = zap_split(&e, 100);
        assert_eq!(split.iter().map(|p| p.2).sum::<u64>(), 100);
        assert_eq!(split.iter().map(|p| p.2).collect::<Vec<_>>(), vec![34, 33, 33]);
        // Some weights: the ones without get nothing.
        let e = with_zap_tags(&[(&a, Some("3")), (&b, None)]);
        let split = zap_split(&e, 21);
        assert_eq!(split.len(), 1);
        assert_eq!((split[0].0, split[0].2), (a, 21));
        // No zap tags: no split (zap the author).
        let plain = EventBuilder::new(Kind::TextNote, "gm").finalize(&Keys::generate()).unwrap();
        assert!(zap_split(&plain, 21).is_empty());
    }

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

    fn receipt(wallet: &Keys, request: &Event, bolt11: &str, recipient: PublicKey) -> Event {
        EventBuilder::new(Kind::ZapReceipt, "")
            .tags([
                Tag::public_key(recipient),
                Tag::parse(["bolt11", bolt11]).unwrap(),
                Tag::parse(["description", &request.as_json()]).unwrap(),
            ])
            .finalize(wallet)
            .unwrap()
    }

    #[test]
    fn receipts_must_hold_together() {
        let (zapper, wallet, them) = (Keys::generate(), Keys::generate(), Keys::generate().public_key());
        // The amount is read from the invoice's prefix: 100n = 10 sats.
        let invoice = "lnbc100n1pxyz";
        let paid = bolt11_msats(invoice).unwrap();
        let request = |amount: u64| {
            EventBuilder::new(Kind::ZapRequest, "")
                .tags([Tag::public_key(them), Tag::parse(["amount", &amount.to_string()]).unwrap()])
                .finalize(&zapper)
                .unwrap()
        };
        let ok = check_receipt(&receipt(&wallet, &request(paid), invoice, them)).unwrap();
        assert_eq!((ok.zapper, ok.msats), (zapper.public_key(), paid));
        assert!(check_receipt(&receipt(&wallet, &request(paid * 100), invoice, them)).is_err(), "inflated amount");
        let other = Keys::generate().public_key();
        assert!(check_receipt(&receipt(&wallet, &request(paid), invoice, other)).is_err(), "someone else's");
        let mut forged = request(paid);
        forged.content = "changed".into();
        assert!(check_receipt(&receipt(&wallet, &forged, invoice, them)).is_err(), "bad signature");
    }
}
