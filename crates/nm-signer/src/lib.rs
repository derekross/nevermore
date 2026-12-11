//! Nevermore never holds a user's secret key. Every signature and every
//! encryption goes to a NIP-46 remote signer (Opal, nsec.app, Amber, …).
//!
//! Two ways to connect:
//! - **bunker://** — the signer gives you a link (e.g. `opal bunker`), you paste it.
//! - **nostrconnect://** — Nevermore shows a link or QR code; the signer opens it
//!   (Opal registers as the handler, so `xdg-open` works).
//!
//! The only key Nevermore creates is the NIP-46 *client transport key*, which
//! identifies this app to the signer. It can't sign as the user. It lives in
//! the OS keyring with the connection URI.
//!
//! Every signed event that comes back is checked against what was asked for:
//! same author, kind, timestamp, tags and content, and a valid id and
//! signature. A signer that alters an event (which would also break proof of
//! work) is refused.

use std::time::Duration;

use nm_keyring::{Keyring, KeyringError, Secret};
use nostr::prelude::*;
use nostr_connect::client::NostrConnect;
use nostr_connect::error::Error as ConnectError;

/// How long to wait for the signer. Approvals in Opal can take a while.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, thiserror::Error)]
pub enum SignerError {
    #[error("that isn't a bunker:// or nostrconnect:// link")]
    InvalidLink,
    #[error("the signer didn't answer in time. Check it's running and approve the request there.")]
    Timeout,
    #[error("the signer declined: {0}")]
    Declined(String),
    #[error("the signer returned an event that doesn't match the request ({0}); it was not used")]
    Tampered(&'static str),
    #[error("couldn't reach the signer: {0}")]
    Connection(String),
    #[error(transparent)]
    Keyring(#[from] KeyringError),
}

fn from_connect(e: ConnectError) -> SignerError {
    let text = e.to_string();
    let lower = text.to_lowercase();
    if lower.contains("timeout") || lower.contains("timed out") {
        SignerError::Timeout
    } else if lower.contains("reject") || lower.contains("denied") || lower.contains("declin") {
        SignerError::Declined(text)
    } else {
        SignerError::Connection(text)
    }
}

/// A connected remote signer for one account.
#[derive(Debug, Clone)]
pub struct RemoteSigner {
    connect: NostrConnect,
    account: PublicKey,
}

/// A `nostrconnect://` request waiting for the signer to accept it.
pub struct PendingConnection {
    uri: NostrConnectUri,
    client_keys: Keys,
    timeout: Duration,
}

impl PendingConnection {
    /// The link to show as a QR code or hand to `xdg-open`.
    pub fn link(&self) -> String {
        self.uri.to_string()
    }

    /// Wait for the signer to accept, then save the connection.
    pub async fn wait(self, keyring: &Keyring) -> Result<RemoteSigner, SignerError> {
        let connect =
            NostrConnect::new(self.uri, self.client_keys.clone(), self.timeout, None).map_err(from_connect)?;
        finish(connect, self.client_keys, keyring).await
    }
}

/// Start a `nostrconnect://` connection that the signer accepts.
pub fn request_connection(
    relays: &[&str],
    app_name: &str,
    timeout: Duration,
) -> Result<PendingConnection, SignerError> {
    let relays: Vec<RelayUrl> =
        relays.iter().map(|r| RelayUrl::parse(r)).collect::<Result<_, _>>().map_err(|_| SignerError::InvalidLink)?;
    let client_keys = Keys::generate();
    let secret = hex_secret();
    let uri = NostrConnectUri::Client {
        public_key: client_keys.public_key(),
        relays,
        metadata: NostrConnectMetadata::new(app_name),
        secret,
    };
    Ok(PendingConnection { uri, client_keys, timeout })
}

/// Connect with a `bunker://` link from the signer.
pub async fn connect_bunker(link: &str, keyring: &Keyring, timeout: Duration) -> Result<RemoteSigner, SignerError> {
    let uri = NostrConnectUri::parse(link.trim()).map_err(|_| SignerError::InvalidLink)?;
    if !matches!(uri, NostrConnectUri::Bunker { .. }) {
        return Err(SignerError::InvalidLink);
    }
    let client_keys = Keys::generate();
    let connect = NostrConnect::new(uri, client_keys.clone(), timeout, None).map_err(from_connect)?;
    finish(connect, client_keys, keyring).await
}

/// Reconnect a saved account. `Ok(None)` if nothing is saved for it.
pub async fn restore(
    account: &PublicKey,
    keyring: &Keyring,
    timeout: Duration,
) -> Result<Option<RemoteSigner>, SignerError> {
    let hex = account.to_hex();
    let (Some(link), Some(client_key)) = (
        keyring.get(&Secret::SignerConnection { account: hex.clone() })?,
        keyring.get(&Secret::SignerClientKey { account: hex })?,
    ) else {
        return Ok(None);
    };
    let uri = NostrConnectUri::parse(link.as_str()).map_err(|_| SignerError::InvalidLink)?;
    let client_keys = Keys::parse(client_key.as_str()).map_err(|_| KeyringError::Damaged("signer client key"))?;
    let connect = NostrConnect::new(uri, client_keys, timeout, None).map_err(from_connect)?;
    // We already know who this account is; don't trust a different answer.
    connect.non_secure_set_user_public_key(*account).map_err(from_connect)?;
    Ok(Some(RemoteSigner { connect, account: *account }))
}

/// Forget an account's signer connection.
pub fn forget(account: &PublicKey, keyring: &Keyring) -> Result<(), SignerError> {
    let hex = account.to_hex();
    keyring.delete(&Secret::SignerConnection { account: hex.clone() })?;
    keyring.delete(&Secret::SignerClientKey { account: hex })?;
    Ok(())
}

async fn finish(connect: NostrConnect, client_keys: Keys, keyring: &Keyring) -> Result<RemoteSigner, SignerError> {
    let account = connect.get_public_key_async().await.map_err(from_connect)?;
    tracing::debug!("signer returned the account key");
    // The bunker form needs no one-time secret, so it can reconnect later.
    let saved = connect.bunker_uri().await.map_err(from_connect)?;
    tracing::debug!("saving signer connection");
    let hex = account.to_hex();
    keyring.put(&Secret::SignerConnection { account: hex.clone() }, &saved.to_string())?;
    keyring.put(&Secret::SignerClientKey { account: hex }, &client_keys.secret_key().to_secret_hex())?;
    Ok(RemoteSigner { connect, account })
}

fn hex_secret() -> String {
    // 16 random bytes from a throwaway key's entropy source.
    Keys::generate().secret_key().to_secret_hex()[..32].to_owned()
}

impl RemoteSigner {
    /// The account this signer signs for.
    pub fn account(&self) -> PublicKey {
        self.account
    }

    /// Sign an event and check the signer returned exactly that event.
    pub async fn sign(&self, unsigned: UnsignedEvent) -> Result<Event, SignerError> {
        if unsigned.pubkey != self.account {
            return Err(SignerError::Tampered("event is for a different account"));
        }
        let signed = self.connect.sign_event_async(unsigned.clone()).await.map_err(from_connect)?;
        check_signed(&unsigned, &signed)?;
        Ok(signed)
    }

    pub async fn nip44_encrypt(&self, to: &PublicKey, plaintext: &str) -> Result<String, SignerError> {
        self.connect.nip44_encrypt_async(to, plaintext).await.map_err(from_connect)
    }

    /// Legacy NIP-04 decryption, only for reading old private lists.
    pub async fn nip04_decrypt(&self, from: &PublicKey, payload: &str) -> Result<String, SignerError> {
        self.connect.nip04_decrypt_async(from, payload).await.map_err(from_connect)
    }

    pub async fn nip44_decrypt(&self, from: &PublicKey, payload: &str) -> Result<String, SignerError> {
        self.connect.nip44_decrypt_async(from, payload).await.map_err(from_connect)
    }
}

/// A signed event must be exactly the requested one, with a valid signature.
pub fn check_signed(requested: &UnsignedEvent, signed: &Event) -> Result<(), SignerError> {
    if signed.pubkey != requested.pubkey {
        return Err(SignerError::Tampered("different author"));
    }
    if signed.kind != requested.kind {
        return Err(SignerError::Tampered("different kind"));
    }
    if signed.created_at != requested.created_at {
        return Err(SignerError::Tampered("different timestamp"));
    }
    if signed.content != requested.content {
        return Err(SignerError::Tampered("different content"));
    }
    if signed.tags != requested.tags {
        return Err(SignerError::Tampered("different tags"));
    }
    if signed.verify().is_err() {
        return Err(SignerError::Tampered("invalid id or signature"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
