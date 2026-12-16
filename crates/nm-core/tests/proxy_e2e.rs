//! Tor / SOCKS5: with the proxy set to "Everything", relay connections go
//! through it. A tiny SOCKS5 server here stands in for Tor and counts what
//! it carried. Ignored by default: `cargo test -p nm-core -- --ignored`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use nm_core::network::{NetworkSettings, ProxyMode};
use nm_core::pow::MiningJob;
use nm_core::{Config, Core, Paths, PowChoice};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A minimal SOCKS5 proxy (no auth, CONNECT only); returns its address and
/// how many connections it has carried.
async fn socks5() -> (std::net::SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let carried = Arc::new(AtomicUsize::new(0));
    let count = carried.clone();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let count = count.clone();
            tokio::spawn(async move {
                let mut head = [0u8; 2];
                client.read_exact(&mut head).await?;
                let mut methods = vec![0u8; head[1] as usize];
                client.read_exact(&mut methods).await?;
                client.write_all(&[5, 0]).await?;
                let mut req = [0u8; 4];
                client.read_exact(&mut req).await?;
                let host = match req[3] {
                    1 => {
                        let mut ip = [0u8; 4];
                        client.read_exact(&mut ip).await?;
                        std::net::Ipv4Addr::from(ip).to_string()
                    }
                    3 => {
                        let mut len = [0u8; 1];
                        client.read_exact(&mut len).await?;
                        let mut name = vec![0u8; len[0] as usize];
                        client.read_exact(&mut name).await?;
                        String::from_utf8_lossy(&name).into_owned()
                    }
                    _ => return Ok::<(), std::io::Error>(()),
                };
                let mut port = [0u8; 2];
                client.read_exact(&mut port).await?;
                let mut upstream = TcpStream::connect((host.as_str(), u16::from_be_bytes(port))).await?;
                client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
                count.fetch_add(1, Ordering::SeqCst);
                tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
                Ok(())
            });
        }
    });
    (addr, carried)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn relay_connections_go_through_the_proxy() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let (proxy, carried) = socks5().await;

    let dir = std::env::temp_dir().join(format!("nm-proxy-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // As a file from before settings moved into the database: read once,
    // then gone.
    let settings = NetworkSettings { mode: ProxyMode::All, proxy: proxy.to_string() };
    std::fs::write(dir.join("network.json"), serde_json::to_string(&settings).unwrap()).unwrap();

    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    assert_eq!(core.network_running().mode, ProxyMode::All);
    assert!(!dir.join("network.json").exists(), "the setting moved into the database");
    assert_eq!(core.network_settings().mode, ProxyMode::All);
    // The signer talks over its own connection: that goes through the
    // proxy as well.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let before = carried.load(Ordering::SeqCst);
    common::sign_in(&core, &link).await;
    assert!(carried.load(Ordering::SeqCst) > before, "the signer's connection went through the proxy");
    let note = core.post_note("through the proxy", PowChoice::Off, MiningJob::new()).await.unwrap();
    assert!(note.accepted_by >= 1, "the relay got it");
    assert!(carried.load(Ordering::SeqCst) >= 1, "the relay connection went through the proxy");

    // Nevermore's web requests go through it too.
    let before = carried.load(Ordering::SeqCst);
    let http = nm_core::network::http().timeout(Duration::from_secs(5)).build().unwrap();
    let info = relay.url.replace("ws://", "http://");
    let _ = http.get(&info).header("Accept", "application/nostr+json").send().await;
    assert!(carried.load(Ordering::SeqCst) > before, "web requests went through the proxy");
    let _ = std::fs::remove_dir_all(&dir);
}
