//! A signer app on the same device (NIP-55): the answers are checked like
//! a remote signer's, whoever wrote the app.

use std::sync::Arc;
use std::time::Duration;

use nm_keyring::Keyring;
use nm_signer::{DeviceAnswer, DeviceSigner, SignerError, connect_device, restore};
use nostr::prelude::*;

/// A signer app holding `keys`. `whole`: answers with the signed event
/// (else only its signature).
#[derive(Debug)]
struct App {
    keys: Keys,
    whole: bool,
}

impl DeviceSigner for App {
    fn sign_event(&self, _account: String, unsigned: String) -> DeviceAnswer<'_> {
        Box::pin(async move {
            let unsigned = UnsignedEvent::from_json(unsigned).map_err(|e| e.to_string())?;
            // Signs as its own key, whatever account was asked for.
            let mine = EventBuilder::new(unsigned.kind, unsigned.content.clone())
                .tags(unsigned.tags.clone())
                .custom_created_at(unsigned.created_at)
                .finalize(&self.keys)
                .map_err(|e| e.to_string())?;
            Ok(if self.whole { mine.as_json() } else { mine.sig.to_string() })
        })
    }
    fn nip44_encrypt(&self, _account: String, _to: String, _plaintext: String) -> DeviceAnswer<'_> {
        Box::pin(async { Err("declined".to_string()) })
    }
    fn nip44_decrypt(&self, _account: String, _from: String, _payload: String) -> DeviceAnswer<'_> {
        Box::pin(async { Err("declined".to_string()) })
    }
    fn nip04_decrypt(&self, _account: String, _from: String, _payload: String) -> DeviceAnswer<'_> {
        Box::pin(async { Err("declined".to_string()) })
    }
}

fn note(account: PublicKey) -> UnsignedEvent {
    EventBuilder::new(Kind::TextNote, "from the phone").finalize_unsigned(account)
}

#[tokio::test]
async fn a_signer_app_signs_and_comes_back_after_a_restart() {
    for whole in [true, false] {
        let keys = Keys::generate();
        let account = keys.public_key();
        let keyring = Keyring::in_memory();
        let app: Arc<dyn DeviceSigner> = Arc::new(App { keys: keys.clone(), whole });

        let signer = connect_device(app.clone(), account, &keyring).await.unwrap();
        let signed = signer.sign(note(account)).await.unwrap();
        assert_eq!(signed.pubkey, account);
        assert!(signed.verify().is_ok());

        // Next start: the saved account finds the signer app again.
        let again = restore(&account, &keyring, Duration::from_secs(1), Some(app)).await.unwrap().unwrap();
        assert_eq!(again.account(), account);
        // Without the app (the desktop, say) there's nothing to restore with.
        assert!(restore(&account, &keyring, Duration::from_secs(1), None).await.unwrap().is_none());
        // A refusal reads as one.
        assert!(matches!(again.nip44_encrypt(&account, "hi").await, Err(SignerError::Declined(_))));
    }
}

#[tokio::test]
async fn a_signer_app_must_hold_the_key_it_names() {
    let (victim, other) = (Keys::generate(), Keys::generate());
    let keyring = Keyring::in_memory();
    // The app says it is the victim, but can only sign as someone else.
    let app: Arc<dyn DeviceSigner> = Arc::new(App { keys: other, whole: true });
    let refused = connect_device(app.clone(), victim.public_key(), &keyring).await;
    assert!(matches!(refused, Err(SignerError::Unproven)));
    // Nothing was saved for that account.
    assert!(restore(&victim.public_key(), &keyring, Duration::from_secs(1), Some(app)).await.unwrap().is_none());
}
