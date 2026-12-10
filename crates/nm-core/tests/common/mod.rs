//! Shared helpers for the end-to-end tests: a local `nak serve` relay and a
//! NIP-46 stand-in signer (rust-nostr's) holding a throwaway key.
#![allow(dead_code)]

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use nostr_connect::prelude::{
    NostrConnectKeys, NostrConnectRemoteSigner, NostrConnectRequest, NostrConnectSignerActions,
};
use nostr_sdk::prelude::*;

pub struct Relay {
    child: Child,
    pub url: String,
}

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A free port from the OS.
pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

#[allow(clippy::zombie_processes)] // reaped in Relay::drop
pub fn start_relay() -> Relay {
    let port = free_port();
    let child = Command::new("nak")
        .args(["serve", "--hostname", "127.0.0.1", "--port", &port.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("nak must be installed for this test");
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Relay { child, url: format!("ws://127.0.0.1:{port}") };
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("nak relay didn't start on port {port}");
}

struct ApproveAll;
impl NostrConnectSignerActions for ApproveAll {
    fn approve(&self, _pk: &PublicKey, _req: &NostrConnectRequest) -> bool {
        true
    }
}

/// Start a stand-in signer for `user` on `relay`; returns its bunker link.
pub async fn start_signer(user: &Keys, relay: &str) -> String {
    let remote =
        NostrConnectRemoteSigner::new(NostrConnectKeys::new(Keys::generate(), user.clone()), [relay], None, None)
            .unwrap();
    let link = remote.bunker_uri().to_string();
    tokio::spawn(async move {
        if let Err(e) = remote.serve(ApproveAll).await {
            eprintln!("remote signer stopped: {e}");
        }
    });
    tokio::time::sleep(Duration::from_millis(1500)).await;
    link
}

/// A plain client on `relay`, for seeding and checking events.
pub async fn client(relay: &str) -> Client {
    let c = Client::default();
    c.add_relay(relay).await.unwrap();
    c.connect().await;
    c
}

/// Sign in, retrying because the stand-in may miss a request sent before it
/// subscribed. (Opal is always running.)
pub async fn sign_in(core: &std::sync::Arc<nm_core::Core>, link: &str) -> PublicKey {
    for _ in 0..3 {
        if let Ok(Ok(a)) = tokio::time::timeout(Duration::from_secs(8), core.sign_in_with_bunker(link)).await {
            return a;
        }
    }
    panic!("couldn't sign in within three tries");
}
