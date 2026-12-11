//! Joining a room: one MoQ session that subscribes to every speaker and,
//! when you're on stage, publishes your microphone.

use std::collections::HashMap;
use std::path::PathBuf;

use bytes::BytesMut;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::codec::{Decoder, Encoder};
use crate::{Error, FRAME, Result};

/// What happens in the room, as it happens.
#[derive(Debug, Clone)]
pub enum RoomEvent {
    /// A speaker's audio came online (or went away). `pubkey` is hex.
    Speaker { pubkey: String, online: bool },
    /// 20 ms or so of a speaker's audio: 48 kHz mono.
    Audio { pubkey: String, pcm: Vec<f32> },
    /// The connection ended.
    Closed(String),
}

#[derive(Debug, Clone, Default)]
pub struct JoinOptions {
    /// The room's `streaming` URL (https://host:port).
    pub server: String,
    /// `nests/30312:<host>:<d>`.
    pub namespace: String,
    /// From moq-auth.
    pub token: String,
    /// Publish under this hex pubkey (needs a publish token).
    pub speak_as: Option<String>,
    /// Extra TLS roots (tests with a local relay only).
    pub roots: Vec<PathBuf>,
}

/// A joined room. Dropping it leaves.
pub struct Joined {
    pub events: mpsc::Receiver<RoomEvent>,
    /// Microphone samples (48 kHz mono, any chunk size) when speaking.
    pub mic: Option<mpsc::Sender<Vec<f32>>>,
    tasks: Vec<JoinHandle<()>>,
}

impl Drop for Joined {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

fn moq<E: std::fmt::Display>(e: E) -> Error {
    Error::Moq(e.to_string())
}

pub async fn join(opts: JoinOptions) -> Result<Joined> {
    let mut url = url::Url::parse(&opts.server).map_err(|e| Error::Connect(e.to_string()))?;
    if url.scheme() != "https" {
        return Err(Error::Connect("the room's server must use https".into()));
    }
    url.set_path(&format!("/{}", opts.namespace));
    if !opts.token.is_empty() {
        url.query_pairs_mut().append_pair("jwt", &opts.token);
    }

    let subscribed = moq_tokio::origin::spawn();
    let published = moq_tokio::origin::spawn();
    let mut peer = moq_tokio::connect::Peer::default();
    peer.config.tls.root = opts.roots.clone();
    let client = peer.init(Default::default()).map_err(moq)?;
    let mut client = client.with_subscriber(subscribed.clone());
    if opts.speak_as.is_some() {
        client = client.with_publisher(published.consume());
    }
    let session = client.connect(url).await.map_err(|e| Error::Connect(e.to_string()))?;

    let (tx, events) = mpsc::channel(512);
    let mut tasks = Vec::new();

    // Speakers: follow announcements.
    let scope = moq_net::Prefixes::from(moq_net::Prefix::try_from("").map_err(moq)?);
    let consumer = subscribed.scope("", &scope).map_err(moq)?.consume();
    let me = opts.speak_as.clone();
    let listen_tx = tx.clone();
    tasks.push(tokio::spawn(async move {
        let mut announced = consumer.announced();
        let mut speakers: HashMap<String, JoinHandle<()>> = HashMap::new();
        while let Some(event) = announced.next().await {
            match event {
                moq_net::announce::Event::Present(update) => {
                    let name = update.prefix.to_string();
                    if Some(&name) == me.as_ref() || speakers.contains_key(&name) {
                        continue;
                    }
                    let _ = listen_tx.send(RoomEvent::Speaker { pubkey: name.clone(), online: true }).await;
                    let (c, t, n, p) = (consumer.clone(), listen_tx.clone(), name.clone(), update.prefix.clone());
                    speakers.insert(
                        name,
                        tokio::spawn(async move {
                            if let Err(e) = follow_speaker(c, p, n.clone(), t.clone()).await {
                                tracing::debug!("speaker {n}: {e}");
                            }
                        }),
                    );
                }
                moq_net::announce::Event::Absent(update) => {
                    let name = update.prefix.to_string();
                    if let Some(h) = speakers.remove(&name) {
                        h.abort();
                        let _ = listen_tx.send(RoomEvent::Speaker { pubkey: name, online: false }).await;
                    }
                }
                _ => {}
            }
        }
        for (_, h) in speakers {
            h.abort();
        }
    }));

    // Your microphone, when on stage.
    let mic = match opts.speak_as.clone() {
        Some(me) => {
            let (mic_tx, mic_rx) = mpsc::channel::<Vec<f32>>(256);
            let route = published.route(me.as_str(), moq_net::origin::RouteOptions::default()).map_err(moq)?;
            let mut broadcast = route.broadcast().clone();
            tasks.push(tokio::spawn(async move {
                let _route = route;
                if let Err(e) = publish(&mut broadcast, mic_rx).await {
                    tracing::warn!("publishing stopped: {e}");
                }
            }));
            Some(mic_tx)
        }
        None => None,
    };

    // The session itself: report when it ends.
    tasks.push(tokio::spawn(async move {
        let why = match session.closed().await {
            Ok(()) => "the room closed the connection".to_string(),
            Err(e) => e.to_string(),
        };
        let _ = tx.send(RoomEvent::Closed(why)).await;
    }));

    Ok(Joined { events, mic, tasks })
}

/// The first Opus rendition in a hang catalog: (track name, channels).
pub fn audio_track(catalog: &serde_json::Value) -> Option<(String, u32)> {
    let renditions = catalog.get("audio")?.get("renditions")?.as_object()?;
    renditions.iter().find_map(|(name, cfg)| {
        let codec = cfg.get("codec")?.as_str()?;
        if !codec.eq_ignore_ascii_case("opus") {
            return None;
        }
        if cfg.get("enabled").and_then(|e| e.as_bool()) == Some(false) {
            return None;
        }
        let track = cfg.get("track").and_then(|t| t.as_str()).unwrap_or(name).to_string();
        let channels = cfg.get("numberOfChannels").and_then(|c| c.as_u64()).unwrap_or(1) as u32;
        Some((track, channels))
    })
}

async fn follow_speaker(
    consumer: moq_net::origin::Consumer,
    prefix: moq_net::Path,
    pubkey: String,
    tx: mpsc::Sender<RoomEvent>,
) -> Result<()> {
    let broadcast = consumer.request(&prefix, None).await.map_err(moq)?;
    let mut catalog =
        broadcast.track(hang::catalog::Catalog::DEFAULT_NAME).map_err(moq)?.subscribe(None).await.map_err(moq)?;
    let mut group = catalog.recv_group().await.map_err(moq)?.ok_or_else(|| Error::Moq("no catalog".into()))?;
    let frame = group.read_frame().await.map_err(moq)?.ok_or_else(|| Error::Moq("empty catalog".into()))?;
    let json: serde_json::Value = serde_json::from_slice(&frame.payload).map_err(moq)?;
    let (track, channels) = audio_track(&json).ok_or_else(|| Error::Moq("no Opus audio in the catalog".into()))?;
    let mut audio = broadcast.track(&track).map_err(moq)?.subscribe(None).await.map_err(moq)?;
    let mut decoder = Decoder::new(channels)?;
    while let Some(mut group) = audio.recv_group().await.map_err(moq)? {
        while let Some(frame) = group.read_frame().await.map_err(moq)? {
            let Ok(f) = hang::container::Frame::decode(frame.payload.clone()) else { continue };
            match decoder.decode(&f.payload) {
                Ok(pcm) if !pcm.is_empty() => {
                    if tx.send(RoomEvent::Audio { pubkey: pubkey.clone(), pcm }).await.is_err() {
                        return Ok(());
                    }
                }
                Ok(_) => {}
                Err(e) => tracing::debug!("couldn't decode a frame: {e}"),
            }
        }
    }
    Ok(())
}

/// The catalog a speaker publishes: one Opus rendition, 48 kHz mono.
pub fn catalog_json() -> Result<String> {
    let mut catalog = hang::catalog::Catalog::<()>::default();
    let mut audio = hang::catalog::AudioConfig::new(hang::catalog::AudioCodec::Opus, crate::SAMPLE_RATE, 1);
    audio.container = hang::catalog::Container::Legacy;
    audio.bitrate = Some(32_000);
    catalog.audio.insert("audio", audio).map_err(moq)?;
    catalog.to_json().map_err(moq)
}

async fn publish(broadcast: &mut moq_net::broadcast::Producer, mut mic: mpsc::Receiver<Vec<f32>>) -> Result<()> {
    let catalog = broadcast
        .create_track(hang::catalog::Catalog::DEFAULT_NAME, hang::catalog::Catalog::default_track_info())
        .ok_or_else(|| Error::Moq("catalog track exists".into()))?;
    catalog
        .append_group(moq_net::frame::Frame::new(
            moq_net::Timestamp::ZERO,
            bytes::Bytes::from(catalog_json()?.into_bytes()),
        ))
        .map_err(moq)?
        .finish()
        .map_err(moq)?;
    let track = broadcast
        // Scale-less, so groups are numbered 0, 1, 2…: the Nests web player
        // expects consecutive group numbers (a timed track would number them
        // by start time, and it would skip every other one). Frame times are
        // in each payload (hang's legacy container) either way.
        .create_track(
            "audio",
            moq_net::track::Info::default()
                .with_max_age(hang::container::MAX_AGE)
                .with_priority(hang::catalog::PRIORITY.audio),
        )
        .ok_or_else(|| Error::Moq("audio track exists".into()))?;
    let mut encoder = Encoder::new()?;
    let mut pending: Vec<f32> = Vec::with_capacity(FRAME * 4);
    let mut n: u64 = 0;
    while let Some(chunk) = mic.recv().await {
        pending.extend(chunk);
        while pending.len() >= FRAME {
            let pcm: Vec<f32> = pending.drain(..FRAME).collect();
            let packet = encoder.encode(&pcm)?;
            let ts = moq_net::Timestamp::from_micros(n * 20_000).map_err(moq)?;
            // One frame per group, closed at once, as the Nests web client
            // publishes: its player skips whole groups that lag its 150 ms
            // target, and every Opus frame stands alone anyway.
            let mut buf = BytesMut::new();
            hang::container::Frame { timestamp: ts, payload: packet.into() }.encode(&mut buf).map_err(moq)?;
            track
                .append_group(moq_net::frame::Frame::new(moq_net::Timestamp::unscaled(n), buf.freeze()))
                .map_err(moq)?
                .finish()
                .map_err(moq)?;
            n += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_catalog_names_an_opus_track() {
        let json: serde_json::Value = serde_json::from_str(&catalog_json().unwrap()).unwrap();
        assert_eq!(audio_track(&json), Some(("audio".into(), 1)));
        let other = serde_json::json!({"audio": {"renditions": {"a": {"codec": "mp4a.40.2", "sampleRate": 48000, "numberOfChannels": 2}}}});
        assert_eq!(audio_track(&other), None, "only Opus");
    }
}
