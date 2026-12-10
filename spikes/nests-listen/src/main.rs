//! Spike: can Rust join a live Nests audio room over MoQ?
//!
//! 1. Find a live room (kind 30312) on public relays.
//! 2. Get a listen-only JWT from moq-auth with a NIP-98 event signed by a
//!    throwaway key (generated per run, never saved).
//! 3. Connect to the MoQ relay, list announced speakers.
//! 4. Read a speaker's hang catalog and count audio frames for a few seconds.
//!
//! Listens only: publishes nothing to relays, sends no audio.
//! Usage: cargo run --release [-- <naddr-free "30312:<host>:<d>" coordinate>]

use std::time::Duration;

use anyhow::{Context, Result};
use base64::Engine;
use nostr_sdk::prelude::*;

const RELAYS: &[&str] = &["wss://relay.primal.net", "wss://nos.lol", "wss://relay.ditto.pub", "wss://relay.damus.io"];
const DEFAULT_MOQ: &str = "https://moq.nostrnests.com:4443";
const DEFAULT_AUTH: &str = "https://moq-auth.nostrnests.com";

struct Room {
    coordinate: String,
    title: String,
    streaming: String,
    auth: String,
}

fn tag(e: &Event, name: &str) -> Option<String> {
    e.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content()).map(str::to_owned)
}

async fn find_room() -> Result<Option<Room>> {
    let client = Client::default();
    for r in RELAYS {
        client.add_relay(*r).await?;
    }
    client.connect().await;
    let since = Timestamp::now() - Duration::from_secs(6 * 3600);
    let filter = Filter::new().kind(Kind::from(30312u16)).since(since).limit(100);
    let events = client.fetch_events(filter).timeout(Duration::from_secs(10)).await?;
    client.shutdown().await;
    let mut rooms: Vec<&Event> = events
        .iter()
        .filter(|e| tag(e, "status").as_deref() == Some("live"))
        .filter(|e| tag(e, "streaming").is_some_and(|s| s.contains("nostrnests")))
        .collect();
    rooms.sort_by_key(|e| std::cmp::Reverse(e.created_at));
    println!("live Nests rooms seen in the last 6h: {}", rooms.len());
    for e in rooms.iter().take(5) {
        println!("  - {} ({})", tag(e, "title").unwrap_or_default(), tag(e, "streaming").unwrap_or_default());
    }
    Ok(rooms.first().map(|e| Room {
        coordinate: format!("30312:{}:{}", e.pubkey.to_hex(), tag(e, "d").unwrap_or_default()),
        title: tag(e, "title").unwrap_or_default(),
        streaming: tag(e, "streaming").unwrap_or_else(|| DEFAULT_MOQ.into()),
        auth: tag(e, "auth").unwrap_or_else(|| DEFAULT_AUTH.into()),
    }))
}

/// NIP-98 login to moq-auth; returns a listen-only JWT.
async fn get_token(keys: &Keys, auth: &str, namespace: &str) -> Result<String> {
    let url = format!("{}/auth", auth.trim_end_matches('/'));
    let event = EventBuilder::new(Kind::HttpAuth, "")
        .tags([Tag::parse(["u", url.as_str()])?, Tag::parse(["method", "POST"])?])
        .finalize(keys)?;
    let header = format!("Nostr {}", base64::engine::general_purpose::STANDARD.encode(event.as_json()));
    let resp = reqwest::Client::new()
        .post(&url)
        .header("Authorization", header)
        .json(&serde_json::json!({ "namespace": namespace, "publish": false }))
        .send()
        .await?;
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.context("auth response wasn't JSON")?;
    anyhow::ensure!(status.is_success(), "moq-auth said {status}: {body}");
    Ok(body["token"].as_str().context("no token in auth response")?.to_owned())
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "warn".into())).init();

    let room = match std::env::args().nth(1) {
        Some(coord) => Room {
            coordinate: coord,
            title: "(given on the command line)".into(),
            streaming: DEFAULT_MOQ.into(),
            auth: DEFAULT_AUTH.into(),
        },
        None => match find_room().await? {
            Some(r) => r,
            None => {
                println!("no live room found; testing auth + connect on an empty namespace");
                Room {
                    coordinate: format!("30312:{}:nevermore-spike", Keys::generate().public_key().to_hex()),
                    title: "(empty test namespace)".into(),
                    streaming: DEFAULT_MOQ.into(),
                    auth: DEFAULT_AUTH.into(),
                }
            }
        },
    };
    let namespace = format!("nests/{}", room.coordinate);
    println!("room: {}  namespace: {namespace}", room.title);

    // Throwaway identity for this run only.
    let keys = Keys::generate();
    let token = get_token(&keys, &room.auth, &namespace).await?;
    println!("1/3 auth ok: got a listen-only token ({} bytes)", token.len());

    let mut url = url::Url::parse(&room.streaming)?;
    url.set_path(&format!("/{namespace}"));
    url.query_pairs_mut().append_pair("jwt", &token);

    let origin = moq_tokio::origin::spawn();
    let client = moq_tokio::connect::Peer::default().init(Default::default())?;
    let session = client.with_subscriber(origin.clone()).connect(url).await?;
    println!("2/3 connected to the MoQ relay");

    let scope = moq_net::Prefixes::from(moq_net::Prefix::try_from("")?);
    let consumer = origin.scope("", &scope).context("scope")?.consume();
    let mut announced = consumer.announced();

    let deadline = tokio::time::sleep(Duration::from_secs(20));
    tokio::pin!(deadline);
    let mut speakers = Vec::new();
    loop {
        tokio::select! {
            Some(event) = announced.next() => {
                if let moq_net::announce::Event::Present(update) = event {
                    let name = update.prefix.to_string();
                    println!("   speaker online: {}…", &name[..name.len().min(16)]);
                    speakers.push(update.prefix.clone());
                    if speakers.len() == 1 {
                        let broadcast = consumer.request(&update.prefix, None).await?;
                        let mut catalog = broadcast.track(hang::catalog::Catalog::DEFAULT_NAME)?.subscribe(None).await?;
                        if let Some(mut group) = catalog.recv_group().await? {
                            if let Some(frame) = group.read_frame().await? {
                                let text = String::from_utf8_lossy(&frame.payload);
                                println!("   catalog: {}", &text[..text.len().min(400)]);
                                let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
                                let audio_track = find_audio_track(&json).unwrap_or_else(|| "audio".into());
                                println!("   audio track: {audio_track}");
                                let mut audio = broadcast.track(&audio_track)?.subscribe(None).await?;
                                let (mut frames, mut bytes) = (0usize, 0usize);
                                let until = tokio::time::Instant::now() + Duration::from_secs(8);
                                while tokio::time::Instant::now() < until {
                                    match tokio::time::timeout(Duration::from_secs(3), audio.recv_group()).await {
                                        Ok(Ok(Some(mut g))) => {
                                            while let Ok(Some(f)) = g.read_frame().await {
                                                frames += 1;
                                                bytes += f.payload.len();
                                            }
                                        }
                                        _ => break,
                                    }
                                }
                                println!("3/3 received {frames} audio frames ({bytes} bytes) in ~8s");
                                return Ok(());
                            }
                        }
                    }
                }
            }
            res = session.closed() => { res?; anyhow::bail!("session closed"); }
            _ = &mut deadline => {
                println!("3/3 no speakers announced within 20s (room may be quiet)");
                return Ok(());
            }
        }
    }
}

/// The first audio rendition's track name from a hang catalog.
fn find_audio_track(catalog: &serde_json::Value) -> Option<String> {
    let audio = catalog.get("audio")?;
    let renditions = audio.get("renditions")?.as_object()?;
    renditions.keys().next().cloned()
}
