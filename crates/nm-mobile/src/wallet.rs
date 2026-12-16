//! Zaps from the phone, through the wallet you connect (Nostr Wallet
//! Connect). The connection string is kept in the Android Keystore, per
//! account, and never leaves the phone.

use nm_core::ZapTarget;
use nm_core::nostr_sdk::prelude::*;

use crate::{Mobile, MobileError, away, failed};

#[derive(Debug, Clone, uniffi::Record)]
pub struct Wallet {
    pub connected: bool,
    pub alias: Option<String>,
    pub balance_sats: Option<u64>,
    /// Sats zapped through Nevermore today.
    pub spent_today: u64,
}

impl From<nm_core::WalletInfo> for Wallet {
    fn from(w: nm_core::WalletInfo) -> Self {
        Self { connected: w.connected, alias: w.alias, balance_sats: w.balance_sats, spent_today: w.spent_today }
    }
}

fn target(pubkey: &str, note: Option<String>, sats: u64, message: String) -> Result<ZapTarget, MobileError> {
    let recipient = PublicKey::from_hex(pubkey).map_err(|_| MobileError::Failed("That isn't a public key".into()))?;
    let event = match note {
        Some(n) => Some(EventId::from_hex(&n).map_err(|_| MobileError::Failed("That isn't a note id".into()))?),
        None => None,
    };
    Ok(ZapTarget { recipient, event, sats, message })
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// The connected wallet, with its balance if it tells.
    pub async fn wallet(&self) -> Wallet {
        let core = self.core.clone();
        away(async move { Ok(core.wallet_info().await.into()) }).await.unwrap_or(Wallet {
            connected: false,
            alias: None,
            balance_sats: None,
            spent_today: 0,
        })
    }

    /// Check a `nostr+walletconnect://` string works, then keep it.
    pub async fn connect_wallet(&self, uri: String) -> Result<Wallet, MobileError> {
        let core = self.core.clone();
        away(async move { core.connect_wallet(&uri).await.map(Wallet::from).map_err(failed) }).await
    }

    pub async fn disconnect_wallet(&self) -> Result<(), MobileError> {
        self.core.disconnect_wallet().await.map_err(failed)
    }

    /// A reason to think twice before this zap (a key reported as
    /// compromised, an amount over your "ask first" limit), if there is one.
    pub async fn zap_warning(&self, pubkey: String, note: Option<String>, sats: u64) -> Option<String> {
        let target = target(&pubkey, note, sats, String::new()).ok()?;
        self.core.zap_warning(&target).await
    }

    /// Zap someone, optionally for a note. Returns the sats paid.
    pub async fn zap(
        &self,
        pubkey: String,
        note: Option<String>,
        sats: u64,
        message: String,
    ) -> Result<u64, MobileError> {
        let target = target(&pubkey, note, sats, message)?;
        let core = self.core.clone();
        away(async move { core.zap(target).await.map_err(failed) }).await
    }
}
