//! End-to-end NIP-46 login and signing against a local relay, with `nak bunker`
//! as the remote signer: an independent implementation, standing in for Opal.
//! The user key is a throwaway, handed to nak through its environment.
//!
//! Needs `nak` on PATH, so it's ignored by default:
//! `cargo test -p nm-signer -- --ignored`. Nothing leaves this machine.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use nm_keyring::Keyring;
use nm_signer::{SignerError, connect_bunker, restore};
use nostr::prelude::*;

struct Proc(Child);
impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

#[allow(clippy::zombie_processes)] // reaped in Proc::drop
fn start_relay() -> (Proc, String) {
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
            return (Proc(child), format!("ws://127.0.0.1:{port}"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("nak relay didn't start");
}

/// Start `nak bunker` for `user` on `relay`; returns its bunker:// link.
#[allow(clippy::zombie_processes)] // reaped in Proc::drop
fn start_bunker(user: &Keys, relay: &str) -> (Proc, String) {
    let mut child = Command::new("nak")
        .args(["bunker", relay])
        .env("NOSTR_SECRET_KEY", user.secret_key().to_secret_hex())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("nak must be installed for this test");
    // nak prints the bunker URI on stdout or stderr depending on version.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let streams: Vec<Box<dyn Read + Send>> = vec![
        Box::new(child.stdout.take().expect("piped stdout")),
        Box::new(child.stderr.take().expect("piped stderr")),
    ];
    for stream in streams {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                if let Some(i) = line.find("bunker://") {
                    let link = line[i..].split_whitespace().next().unwrap_or("").to_string();
                    let _ = tx.send(link);
                }
            }
        });
    }
    let link = rx.recv_timeout(Duration::from_secs(10)).expect("nak bunker printed a bunker:// link");
    (Proc(child), link)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn bunker_login_sign_encrypt_and_restore() {
    let (_relay, url) = start_relay();
    let user = Keys::generate();
    let (_bunker, link) = start_bunker(&user, &url);

    let keyring = Keyring::in_memory();
    let signer = connect_bunker(&link, &keyring, Duration::from_secs(20)).await.unwrap();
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

    // The saved connection reconnects after a "restart" without the one-time secret.
    let again = restore(&user.public_key(), &keyring, Duration::from_secs(20)).await.unwrap().unwrap();
    let e2 = again
        .sign(EventBuilder::new(Kind::TextNote, "after restart").finalize_unsigned(user.public_key()))
        .await
        .unwrap();
    assert!(e2.verify().is_ok());
}
