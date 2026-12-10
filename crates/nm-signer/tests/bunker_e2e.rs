//! End-to-end NIP-46 login and signing against a local relay.
//!
//! Needs `nak` on PATH (it runs `nak serve` on a spare port), so it's ignored
//! by default: `cargo test -p nm-signer -- --ignored`.
//! The remote signer is rust-nostr's NIP-46 signer with throwaway keys,
//! standing in for Opal. Nothing leaves this machine.

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use nm_keyring::Keyring;
use nm_signer::{SignerError, connect_bunker, restore};
use nostr::prelude::*;
use nostr_connect::prelude::{
    NostrConnectKeys, NostrConnectRemoteSigner, NostrConnectRequest, NostrConnectSignerActions,
};

struct Relay(Child);
impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[allow(clippy::zombie_processes)] // reaped in Relay::drop
fn start_relay(port: u16) -> Relay {
    let child = Command::new("nak")
        .args(["serve", "--hostname", "127.0.0.1", "--port", &port.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("nak must be installed for this test");
    // Wait until it accepts connections (up to 5 s).
    for _ in 0..50 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Relay(child)
}

/// Ask the OS for a free port.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

struct ApproveAll;
impl NostrConnectSignerActions for ApproveAll {
    fn approve(&self, _pk: &PublicKey, _req: &NostrConnectRequest) -> bool {
        true
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn bunker_login_sign_encrypt_and_restore() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_default())
        .with_test_writer()
        .try_init();
    let port = free_port();
    let _relay = start_relay(port);
    let url = format!("ws://127.0.0.1:{port}");

    // Stand-in for Opal: a NIP-46 signer holding a throwaway user key.
    let user = Keys::generate();
    let signer_keys = NostrConnectKeys::new(Keys::generate(), user.clone());
    // No one-time secret: rust-nostr's signer would demand it again on every
    // reconnect, while Opal acknowledges a known app by its transport key
    // (opal-signer/src/server.rs, `connect`). This mirrors Opal.
    let remote = NostrConnectRemoteSigner::new(signer_keys, [url.as_str()], None, None).unwrap();
    let link = remote.bunker_uri().to_string();
    tokio::spawn(async move {
        if let Err(e) = remote.serve(ApproveAll).await {
            eprintln!("remote signer stopped: {e}");
        }
    });
    // The stand-in subscribes with `since: now`; give it time before we send.
    tokio::time::sleep(Duration::from_millis(1500)).await;

    let keyring = Keyring::in_memory();
    // The stand-in may miss a request sent before its subscription is live;
    // retry instead of guessing how long it needs. (Opal is always running.)
    let mut signer = None;
    for _ in 0..3 {
        match connect_bunker(&link, &keyring, Duration::from_secs(8)).await {
            Ok(s) => {
                signer = Some(s);
                break;
            }
            Err(SignerError::Timeout) => continue,
            Err(e) => panic!("{e}"),
        }
    }
    let signer = signer.expect("signer answered within three tries");
    assert_eq!(signer.account(), user.public_key());

    // Signing returns exactly the requested event.
    let unsigned = EventBuilder::new(Kind::TextNote, "hello from nevermore").finalize_unsigned(signer.account());
    let event = signer.sign(unsigned).await.unwrap();
    assert_eq!(event.content, "hello from nevermore");
    assert!(event.verify().is_ok());

    // NIP-44 round trip through the signer.
    let other = Keys::generate();
    let ciphertext = signer.nip44_encrypt(&other.public_key(), "secret bookmark").await.unwrap();
    let back = nip44::decrypt(other.secret_key(), &user.public_key(), &ciphertext).unwrap();
    assert_eq!(back, "secret bookmark");

    // An event for another account is refused before it reaches the signer.
    let wrong = EventBuilder::new(Kind::TextNote, "x").finalize_unsigned(other.public_key());
    assert!(matches!(signer.sign(wrong).await, Err(SignerError::Tampered(_))));

    // The saved connection reconnects without the one-time secret.
    let again = restore(&user.public_key(), &keyring, Duration::from_secs(20)).await.unwrap().unwrap();
    let e2 = again
        .sign(EventBuilder::new(Kind::TextNote, "after restart").finalize_unsigned(user.public_key()))
        .await
        .unwrap();
    assert!(e2.verify().is_ok());
}
