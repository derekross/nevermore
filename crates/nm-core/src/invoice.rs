//! Lightning invoices (BOLT11) in notes and messages: found in text, read
//! for display, and paid from your NWC wallet.
//!
//! Reading needs nothing from the network: the amount, description and
//! expiry are in the invoice itself, so showing one tells nobody you saw it.
//! The signature isn't checked here; your wallet checks the invoice before
//! it pays.

use std::sync::Arc;

use bech32::Bech32;
use bech32::primitives::decode::CheckedHrpstring;
use nwc::prelude::*;
use serde::Serialize;

use crate::{Core, CoreError};

/// What a card shows about an invoice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Invoice {
    /// The invoice, lowercase, without `lightning:`.
    pub invoice: String,
    /// "bitcoin", "testnet", "signet" or "regtest".
    pub network: String,
    /// None for "any amount" invoices.
    pub msats: Option<u64>,
    /// The payer-facing note (`d` field), if any.
    pub description: String,
    /// Unix seconds.
    pub created_at: u64,
    pub expires_at: u64,
}

impl Invoice {
    pub fn expired(&self, now: u64) -> bool {
        now >= self.expires_at
    }
}

const PREFIXES: &[(&str, &str)] =
    &[("lnbcrt", "regtest"), ("lntbs", "signet"), ("lntb", "testnet"), ("lnbc", "bitcoin")];

/// Read a BOLT11 invoice (with or without `lightning:`). None if it isn't one.
pub fn decode(text: &str) -> Option<Invoice> {
    let text = text.trim();
    let raw = text.strip_prefix("lightning:").or_else(|| text.strip_prefix("LIGHTNING:")).unwrap_or(text);
    if raw.len() > 7089 {
        return None;
    }
    let invoice = raw.to_ascii_lowercase();
    let checked = CheckedHrpstring::new::<Bech32>(&invoice).ok()?;
    let hrp = checked.hrp().to_lowercase();
    let network = PREFIXES.iter().find(|(p, _)| hrp.starts_with(p)).map(|(_, n)| n.to_string())?;
    let msats = if hrp.chars().any(|c| c.is_ascii_digit()) { Some(crate::zaps::bolt11_msats(&invoice)?) } else { None };
    let data: Vec<u8> = checked.fe32_iter().map(|f| f.to_u8()).collect();
    // Timestamp (35 bits), tagged fields, then a 520-bit signature.
    if data.len() < 7 + 104 {
        return None;
    }
    let fields = &data[7..data.len() - 104];
    let number = |groups: &[u8]| groups.iter().fold(0u64, |n, g| (n << 5) | u64::from(*g));
    let created_at = number(&data[..7]);
    let mut description = String::new();
    let mut expiry = 3600;
    let mut i = 0;
    while i + 3 <= fields.len() {
        let kind = fields[i];
        let len = (usize::from(fields[i + 1]) << 5) | usize::from(fields[i + 2]);
        let Some(value) = fields.get(i + 3..i + 3 + len) else { break };
        match kind {
            // d: description (UTF-8 bytes, packed in 5-bit groups).
            13 => description = String::from_utf8_lossy(&regroup(value)).chars().take(640).collect(),
            // x: expiry in seconds.
            6 if len <= 12 => expiry = number(value),
            _ => {}
        }
        i += 3 + len;
    }
    Some(Invoice { invoice, network, msats, description, created_at, expires_at: created_at.saturating_add(expiry) })
}

/// 5-bit groups → bytes (any leftover padding bits dropped).
fn regroup(groups: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(groups.len() * 5 / 8);
    let (mut acc, mut bits) = (0u32, 0);
    for g in groups {
        acc = (acc << 5) | u32::from(*g);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// Whether a word of text is an invoice ("lnbc…", "lightning:lnbc…").
pub fn is_invoice(word: &str) -> bool {
    let lower = word.trim().to_ascii_lowercase();
    let raw = lower.strip_prefix("lightning:").unwrap_or(&lower);
    raw.len() > 100 && PREFIXES.iter().any(|(p, _)| raw.starts_with(p)) && decode(raw).is_some()
}

impl Core {
    /// Pay an invoice from your wallet (after you confirmed it). Returns
    /// the sats paid.
    pub async fn pay_invoice(self: &Arc<Self>, text: &str) -> Result<u64, CoreError> {
        let err = |m: String| CoreError::Publish(m);
        let inv = decode(text).ok_or_else(|| err("that isn't a Lightning invoice".into()))?;
        if inv.network != "bitcoin" {
            return Err(err(format!("that invoice is for {}, not bitcoin", inv.network)));
        }
        let msats = inv.msats.ok_or_else(|| err("that invoice has no amount; open it in a wallet app".into()))?;
        // The same limits as a zap: the most per payment, and today's
        // budget (part of a sat counts as a whole one).
        let sats = msats.div_ceil(1000);
        self.check_zap_limits(sats).await?;
        if inv.expired(nostr_sdk::prelude::Timestamp::now().as_secs()) {
            return Err(err("that invoice has expired".into()));
        }
        let nwc = self.wallet().await?.ok_or_else(|| err("connect a wallet first (Settings › Wallet)".into()))?;
        self.reserve_spend(sats).await?;
        let paid = nwc.pay_invoice(PayInvoiceRequest { id: None, invoice: inv.invoice, amount: None }).await;
        nwc.shutdown().await;
        if let Err(e) = paid {
            self.release_spend(sats).await;
            return Err(err(format!("the payment failed: {e}")));
        }
        Ok(msats / 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // BOLT11's own example: $3 for a cup of coffee, within one minute.
    const COFFEE: &str = "lnbc2500u1pvjluezsp5zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygspp5qqqsyqcyq5rqwzqfqqqsyqcyq5rqwzqfqqqsyqcyq5rqwzqfqypqdq5xysxxatsyp3k7enxv4jsxqzpu9qrsgquk0rl77nj30yxdy8j9vdx85fkpmdla2087ne0xh8nhedh8w27kyke0lp53ut353s06fv3qfegext0eh0ymjpf39tuven09sam30g4vgpfna3rh";

    #[test]
    fn reads_amount_description_and_expiry() {
        let inv = decode(&format!("lightning:{}", COFFEE.to_uppercase())).unwrap();
        assert_eq!(inv.network, "bitcoin");
        assert_eq!(inv.msats, Some(250_000_000));
        assert_eq!(inv.description, "1 cup coffee");
        assert_eq!(inv.created_at, 1_496_314_658);
        assert_eq!(inv.expires_at, 1_496_314_658 + 60);
        assert!(inv.expired(1_496_314_658 + 60));
        assert!(is_invoice(COFFEE));
    }

    #[test]
    fn refuses_what_isnt_an_invoice() {
        let mut broken = COFFEE.to_string();
        broken.replace_range(40..41, "q");
        assert!(decode(&broken).is_none(), "bad checksum");
        assert!(decode("lnbc1").is_none());
        assert!(!is_invoice(
            "lnurl1dp68gurn8ghj7um9wfmxjcm99e3k7mf0v9cxj0m385ekvcenxc6r2c35xvukxefcv5mkvv34x5ekzd3ev56nyd3hxqurzepexejxxepnxscrvwfnv9nxzcn9xq6xyefhvgcxxcmyxymnserxfq5fns"
        ));
        assert!(!is_invoice("lnbcool"));
    }
}
