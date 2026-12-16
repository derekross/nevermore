//! Signing with a signer app on the phone (NIP-55, e.g. Amber). The Kotlin
//! side talks to the app; the core checks every answer as it does a remote
//! signer's.

use std::sync::Arc;

use nm_core::nostr_sdk::prelude::*;
use nm_signer::DeviceAnswer;

use crate::{Mobile, MobileError, failed};

/// The phone's signer app, implemented in Kotlin. Each call may block while
/// the signer asks you (it's called from a background thread). Pubkeys are
/// hex. A failure's text is shown to the user: "declined" in it means you
/// said no.
#[uniffi::export(with_foreign)]
pub trait PhoneSigner: Send + Sync {
    /// The signed event's JSON, or its signature (hex).
    fn sign_event(&self, account: String, unsigned: String) -> Result<String, MobileError>;
    fn nip44_encrypt(&self, account: String, to: String, plaintext: String) -> Result<String, MobileError>;
    fn nip44_decrypt(&self, account: String, from: String, payload: String) -> Result<String, MobileError>;
    fn nip04_decrypt(&self, account: String, from: String, payload: String) -> Result<String, MobileError>;
}

struct Device(Arc<dyn PhoneSigner>);

impl std::fmt::Debug for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PhoneSigner")
    }
}

impl Device {
    /// Run a blocking call to the signer app off the async threads.
    fn ask(
        &self,
        call: impl FnOnce(&dyn PhoneSigner) -> Result<String, MobileError> + Send + 'static,
    ) -> DeviceAnswer<'_> {
        let phone = self.0.clone();
        Box::pin(async move {
            match tokio::task::spawn_blocking(move || call(phone.as_ref())).await {
                Ok(Ok(answer)) => Ok(answer),
                Ok(Err(MobileError::Failed(why))) => Err(why),
                Err(_) => Err("the signer app didn't answer".to_string()),
            }
        })
    }
}

impl nm_signer::DeviceSigner for Device {
    fn sign_event(&self, account: String, unsigned: String) -> DeviceAnswer<'_> {
        self.ask(move |p| p.sign_event(account, unsigned))
    }
    fn nip44_encrypt(&self, account: String, to: String, plaintext: String) -> DeviceAnswer<'_> {
        self.ask(move |p| p.nip44_encrypt(account, to, plaintext))
    }
    fn nip44_decrypt(&self, account: String, from: String, payload: String) -> DeviceAnswer<'_> {
        self.ask(move |p| p.nip44_decrypt(account, from, payload))
    }
    fn nip04_decrypt(&self, account: String, from: String, payload: String) -> DeviceAnswer<'_> {
        self.ask(move |p| p.nip04_decrypt(account, from, payload))
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Tell the core how to reach the phone's signer app. Call before
    /// `restore_session`, so an account signed in that way comes back.
    pub fn set_phone_signer(&self, signer: Arc<dyn PhoneSigner>) {
        self.core.set_device_signer(Arc::new(Device(signer)));
    }

    /// Sign in as the account the signer app named (hex or npub). The
    /// signer has to prove it holds that key by signing a challenge.
    pub async fn sign_in_with_phone_signer(&self, account: String) -> Result<String, MobileError> {
        let account = PublicKey::parse(account.trim())
            .map_err(|_| MobileError::Failed("The signer app didn't give a public key".into()))?;
        Ok(self.core.sign_in_with_device(account).await.map_err(failed)?.to_hex())
    }
}
