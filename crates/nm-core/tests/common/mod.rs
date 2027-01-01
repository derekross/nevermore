//! Shared helpers for the end-to-end tests: a local `nak serve` relay and
//! `nak bunker` as the remote signer, with throwaway keys.
#![allow(dead_code)]

use std::process::{Child, Command, Stdio};
use std::time::Duration;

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

/// Each test keeps its data in `nm-<name>-<process id>`, and /tmp is often
/// memory: take away what runs that are over left behind.
fn tidy() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if !std::path::Path::new("/proc/self").exists() {
            return;
        }
        for entry in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some((_, process)) = name.strip_prefix("nm-").and_then(|n| n.rsplit_once('-')) else { continue };
            if process.parse::<u32>().is_ok() && !std::path::Path::new("/proc").join(process).exists() {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    });
}

#[allow(clippy::zombie_processes)] // reaped in Relay::drop
pub fn start_relay() -> Relay {
    tidy();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_test_writer()
        .try_init();
    start_relay_with(&[])
}

/// A relay with extra `nak serve` flags (e.g. `--blossom`).
#[allow(clippy::zombie_processes)] // reaped in Relay::drop
pub fn start_relay_with(extra: &[&str]) -> Relay {
    let port = free_port();
    let mut args =
        vec!["serve".to_string(), "--hostname".into(), "127.0.0.1".into(), "--port".into(), port.to_string()];
    args.extend(extra.iter().map(|s| s.to_string()));
    let child = Command::new("nak")
        .args(&args)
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

/// Running `nak bunker` processes, reaped when the test ends.
pub struct Bunker(Child);
impl Drop for Bunker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Start `nak bunker` (an independent NIP-46 signer, standing in for Opal) for
/// `user` on `relay`; returns the process and its bunker link. The throwaway
/// key goes to nak through its environment, never argv.
#[allow(clippy::zombie_processes)] // reaped in Bunker::drop
pub fn start_signer(user: &Keys, relay: &str) -> (Bunker, String) {
    use std::io::{BufRead, BufReader, Read};
    let mut child = Command::new("nak")
        .args(["bunker", relay])
        .env("NOSTR_SECRET_KEY", user.secret_key().to_secret_hex())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("nak must be installed for this test");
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
                    let _ = tx.send(line[i..].split_whitespace().next().unwrap_or("").to_string());
                }
            }
        });
    }
    let link = rx.recv_timeout(Duration::from_secs(10)).expect("nak bunker printed a bunker:// link");
    (Bunker(child), link)
}

/// A plain client on `relay`, for seeding and checking events.
pub async fn client(relay: &str) -> Client {
    let c = Client::default();
    c.add_relay(relay).await.unwrap();
    // Wait: sends before the socket is up fail quietly (Ok, with the relay
    // listed as failed), which made tests flaky.
    c.connect().and_wait(Duration::from_secs(10)).await;
    c
}

/// `nak bunker` prints its link before it's listening, and nothing keeps a
/// message sent too early: on a busy computer the first try can go unheard.
pub async fn sign_in(core: &std::sync::Arc<nm_core::Core>, link: &str) -> PublicKey {
    for _ in 0..4 {
        match tokio::time::timeout(Duration::from_secs(10), core.sign_in_with_bunker(link)).await {
            Ok(done) => return done.expect("sign-in failed"),
            Err(_) => eprintln!("the signer didn't hear the sign-in; trying again"),
        }
    }
    panic!("sign-in timed out");
}
