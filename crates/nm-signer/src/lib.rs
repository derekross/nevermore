//! Nevermore never holds a user's secret key. Every signature and every
//! encryption goes to a signer: a NIP-46 remote signer (Opal, nsec.app,
//! Amber, …) or, on Android, a signer app on the same phone (NIP-55, see
//! [`DeviceSigner`]).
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
    #[error("the signer couldn't show it holds that account's key, so it wasn't connected")]
    Unproven,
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

/// A signer app on the same device (NIP-55 on Android), reached through
/// the app's platform side. Events and pubkeys cross as JSON and hex.
/// An `Err` carries what to tell the user ("declined", "not installed").
pub trait DeviceSigner: Send + Sync + std::fmt::Debug {
    /// Sign the unsigned event (JSON) as `account`. Returns the signed
    /// event's JSON, or just its signature (hex).
    fn sign_event(&self, account: String, unsigned: String) -> DeviceAnswer<'_>;
    fn nip44_encrypt(&self, account: String, to: String, plaintext: String) -> DeviceAnswer<'_>;
    fn nip44_decrypt(&self, account: String, from: String, payload: String) -> DeviceAnswer<'_>;
    fn nip04_decrypt(&self, account: String, from: String, payload: String) -> DeviceAnswer<'_>;
}

pub type DeviceAnswer<'a> = std::pin::Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;

/// What's saved as the connection of an account signed in on the device.
const DEVICE_LINK: &str = "device:";

#[derive(Debug, Clone)]
enum Via {
    Connect(Box<NostrConnect>),
    Device(std::sync::Arc<dyn DeviceSigner>),
}

/// A connected signer for one account.
#[derive(Debug, Clone)]
pub struct RemoteSigner {
    via: Via,
    account: PublicKey,
}

fn from_device(text: String) -> SignerError {
    let lower = text.to_lowercase();
    if lower.contains("reject") || lower.contains("declin") {
        SignerError::Declined(text)
    } else {
        SignerError::Connection(text)
    }
}

/// Sign in with the signer app on this device as `account` (what its
/// `get_public_key` answered). It has to prove it holds that key before
/// anything is saved.
pub async fn connect_device(
    device: std::sync::Arc<dyn DeviceSigner>,
    account: PublicKey,
    keyring: &Keyring,
) -> Result<RemoteSigner, SignerError> {
    let signer = RemoteSigner { via: Via::Device(device), account };
    signer.prove().await?;
    keyring.put(&Secret::SignerConnection { account: account.to_hex() }, DEVICE_LINK)?;
    Ok(signer)
}

static PROXY: std::sync::OnceLock<Option<nostr_sdk::proxy::Proxy>> = std::sync::OnceLock::new();

/// The proxy (Tor, SOCKS5) the signer's relay connections go through, as
/// the rest of the app's do. Set once, when the app starts; without it the
/// signer's relay would see your address whatever the proxy setting says.
pub fn set_proxy(proxy: Option<nostr_sdk::proxy::Proxy>) {
    let _ = PROXY.set(proxy);
}

fn relay_options() -> Option<nostr_sdk::relay::RelayOptions> {
    let proxy = PROXY.get().cloned().flatten()?;
    Some(nostr_sdk::relay::RelayOptions::default().proxy(proxy))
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
        let connect = NostrConnect::new(self.uri, self.client_keys.clone(), self.timeout, relay_options())
            .map_err(from_connect)?;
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
    let connect = NostrConnect::new(uri, client_keys.clone(), timeout, relay_options()).map_err(from_connect)?;
    finish(connect, client_keys, keyring).await
}

/// Reconnect a saved account. `Ok(None)` if nothing is saved for it.
pub async fn restore(
    account: &PublicKey,
    keyring: &Keyring,
    timeout: Duration,
    device: Option<std::sync::Arc<dyn DeviceSigner>>,
) -> Result<Option<RemoteSigner>, SignerError> {
    let hex = account.to_hex();
    // Signed in with the signer app on this device.
    if keyring.get(&Secret::SignerConnection { account: hex.clone() })?.is_some_and(|l| l.as_str() == DEVICE_LINK) {
        return Ok(device.map(|d| RemoteSigner { via: Via::Device(d), account: *account }));
    }
    let (Some(link), Some(client_key)) = (
        keyring.get(&Secret::SignerConnection { account: hex.clone() })?,
        keyring.get(&Secret::SignerClientKey { account: hex })?,
    ) else {
        return Ok(None);
    };
    let uri = NostrConnectUri::parse(link.as_str()).map_err(|_| SignerError::InvalidLink)?;
    let client_keys = Keys::parse(client_key.as_str()).map_err(|_| KeyringError::Damaged("signer client key"))?;
    let connect = NostrConnect::new(uri, client_keys, timeout, relay_options()).map_err(from_connect)?;
    // We already know who this account is; don't trust a different answer.
    connect.non_secure_set_user_public_key(*account).map_err(from_connect)?;
    Ok(Some(RemoteSigner { via: Via::Connect(Box::new(connect)), account: *account }))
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
    let signer = RemoteSigner { via: Via::Connect(Box::new(connect.clone())), account };
    signer.prove().await?;
    // The bunker form needs no one-time secret, so it can reconnect later.
    let saved = connect.bunker_uri().await.map_err(from_connect)?;
    tracing::debug!("saving signer connection");
    let hex = account.to_hex();
    keyring.put(&Secret::SignerConnection { account: hex.clone() }, &saved.to_string())?;
    keyring.put(&Secret::SignerClientKey { account: hex }, &client_keys.secret_key().to_secret_hex())?;
    Ok(signer)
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

    /// Is this signer reached over relays (a bunker), on a connection of
    /// its own that can die while the device sleeps?
    pub fn over_relays(&self) -> bool {
        matches!(self.via, Via::Connect(_))
    }

    /// Let go of a bunker's relay connections (it has been replaced).
    pub async fn close(self) {
        if let Via::Connect(connect) = self.via {
            connect.shutdown().await;
        }
    }

    /// Which account this is, is only the signer's word so far: a signer
    /// that names someone else's key would be saved as that account's signer
    /// and handed everything encrypted for it. Have it sign something only
    /// that key can: a login event no relay would accept (a random
    /// challenge, for a relay that can't exist).
    async fn prove(&self) -> Result<(), SignerError> {
        let challenge = hex_secret();
        let tags = [["relay", "wss://sign-in.nevermore.invalid"], ["challenge", challenge.as_str()]]
            .into_iter()
            .filter_map(|t| Tag::parse(t).ok());
        let proof = EventBuilder::new(Kind::Authentication, "").tags(tags).finalize_unsigned(self.account);
        let signed = self.ask_to_sign(proof.clone()).await.map_err(|e| match e {
            // Not answering, or you saying no at the signer, are what they are.
            e @ (SignerError::Timeout | SignerError::Declined(_)) => e,
            _ => SignerError::Unproven,
        })?;
        check_signed(&proof, &signed).map_err(|_| SignerError::Unproven)
    }

    /// The signer's answer, not yet checked.
    async fn ask_to_sign(&self, unsigned: UnsignedEvent) -> Result<Event, SignerError> {
        match &self.via {
            Via::Connect(connect) => connect.sign_event_async(unsigned).await.map_err(from_connect),
            Via::Device(device) => {
                let answer = device.sign_event(self.account.to_hex(), unsigned.as_json()).await.map_err(from_device)?;
                // Either the whole signed event, or its signature alone.
                match Event::from_json(answer.trim()) {
                    Ok(event) => Ok(event),
                    Err(_) => {
                        let signature = answer
                            .trim()
                            .parse()
                            .map_err(|_| SignerError::Tampered("the answer is neither an event nor a signature"))?;
                        unsigned.add_signature(signature).map_err(|_| SignerError::Tampered("invalid id or signature"))
                    }
                }
            }
        }
    }

    /// Sign an event and check the signer returned exactly that event.
    pub async fn sign(&self, unsigned: UnsignedEvent) -> Result<Event, SignerError> {
        if unsigned.pubkey != self.account {
            return Err(SignerError::Tampered("event is for a different account"));
        }
        check_time(&unsigned, Timestamp::now())?;
        let signed = self.ask_to_sign(unsigned.clone()).await?;
        check_signed(&unsigned, &signed)?;
        Ok(signed)
    }

    pub async fn nip44_encrypt(&self, to: &PublicKey, plaintext: &str) -> Result<String, SignerError> {
        match &self.via {
            Via::Connect(connect) => connect.nip44_encrypt_async(to, plaintext).await.map_err(from_connect),
            Via::Device(device) => device
                .nip44_encrypt(self.account.to_hex(), to.to_hex(), plaintext.to_owned())
                .await
                .map_err(from_device),
        }
    }

    /// Legacy NIP-04 decryption, only for reading old private lists.
    pub async fn nip04_decrypt(&self, from: &PublicKey, payload: &str) -> Result<String, SignerError> {
        match &self.via {
            Via::Connect(connect) => connect.nip04_decrypt_async(from, payload).await.map_err(from_connect),
            Via::Device(device) => device
                .nip04_decrypt(self.account.to_hex(), from.to_hex(), payload.to_owned())
                .await
                .map_err(from_device),
        }
    }

    pub async fn nip44_decrypt(&self, from: &PublicKey, payload: &str) -> Result<String, SignerError> {
        match &self.via {
            Via::Connect(connect) => connect.nip44_decrypt_async(from, payload).await.map_err(from_connect),
            Via::Device(device) => device
                .nip44_decrypt(self.account.to_hex(), from.to_hex(), payload.to_owned())
                .await
                .map_err(from_device),
        }
    }
}

/// How far ahead of this computer's clock an event may be dated (a list
/// edit is dated one second after the version it replaces).
pub const MAX_FUTURE_SECS: u64 = 10 * 60;
/// How far back: NIP-59 seals are dated up to two days back on purpose.
pub const MAX_PAST_SECS: u64 = 3 * 24 * 60 * 60;

/// Never sign something dated far from now: a backdated or future event
/// could replace newer lists or pose as old writing.
pub fn check_time(unsigned: &UnsignedEvent, now: Timestamp) -> Result<(), SignerError> {
    let (at, now) = (unsigned.created_at.as_secs(), now.as_secs());
    if at > now + MAX_FUTURE_SECS {
        return Err(SignerError::Tampered("dated in the future"));
    }
    if at + MAX_PAST_SECS < now {
        return Err(SignerError::Tampered("dated too far in the past"));
    }
    Ok(())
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
