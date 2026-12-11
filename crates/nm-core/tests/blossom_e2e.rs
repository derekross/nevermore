//! Blossom upload through the real signer path, against `nak serve --blossom`.
//! Ignored by default: `cargo test -p nm-core -- --ignored`.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;
use sha2::{Digest, Sha256};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn upload_strips_metadata_and_is_downloadable() {
    let relay = common::start_relay_with(&["--blossom"]);
    let me = Keys::generate();
    let http_base = relay.url.replace("ws://", "http://");

    // My server list points at the local Blossom server.
    let seeder = common::client(&relay.url).await;
    let list = EventBuilder::new(Kind::BlossomServerList, "")
        .tag(Tag::parse(["server", &http_base]).unwrap())
        .finalize(&me)
        .unwrap();
    seeder.send_event(&list).await.unwrap();

    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let dir = std::env::temp_dir().join(format!("nm-blossom-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;
    core.client()
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::BlossomServerList))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let (servers, mine) = core.blossom_servers().await;
    assert!(mine && servers[0].starts_with("http://127.0.0.1"));

    // A JPEG carrying fake GPS metadata.
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x10];
    jpeg.extend_from_slice(b"Exif\0\0GPSDATA!");
    jpeg.extend_from_slice(&[0xFF, 0xD9]);
    let up = core.upload(jpeg, "photo.jpg").await.expect("upload");
    assert_eq!(up.mime, "image/jpeg");

    let body = reqwest::get(&up.url).await.unwrap().bytes().await.unwrap();
    assert_eq!(hex::encode(Sha256::digest(&body)), up.sha256, "served bytes match the hash");
    assert!(!body.windows(7).any(|w| w == b"GPSDATA"), "location metadata never left this machine");

    let log = core.store().audit_log(5).await.unwrap();
    assert!(log.iter().any(|e| e.kind == 24242 && e.outcome == "signed"), "the upload authorization is audited");

    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
}

/// Voice notes (NIP-A0): the recording is uploaded and posted as kind 1222;
/// a voice reply is kind 1244 with NIP-22 tags and shows in the thread.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn voice_notes_and_replies() {
    let relay = common::start_relay_with(&["--blossom"]);
    let me = Keys::generate();
    let http_base = relay.url.replace("ws://", "http://");
    let seeder = common::client(&relay.url).await;
    seeder
        .send_event(
            &EventBuilder::new(Kind::BlossomServerList, "")
                .tag(Tag::parse(["server", &http_base]).unwrap())
                .finalize(&me)
                .unwrap(),
        )
        .await
        .unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let dir = std::env::temp_dir().join(format!("nm-voice-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;
    core.client()
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::BlossomServerList))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();

    let audio = b"\x00\x00\x00\x18ftypM4A fake audio".to_vec();
    let root = core.post_voice(audio.clone(), "voice.m4a", 8, &[10, 50, 100], None).await.expect("posted");
    let root = root.event;
    assert_eq!(root.kind, Kind::from(1222));
    assert!(root.content.starts_with("http://127.0.0.1"));
    let imeta: Vec<String> = root.tags.iter().find(|t| t.kind() == "imeta").unwrap().as_slice().to_vec();
    assert!(imeta.contains(&"m audio/mp4".to_string()));
    assert!(imeta.contains(&"duration 8".to_string()));
    assert!(imeta.contains(&"waveform 10 50 100".to_string()));
    assert!(!nm_core::is_reply(&root));
    let body = reqwest::get(&root.content).await.unwrap().bytes().await.unwrap();
    assert_eq!(&body[..], &audio[..]);

    let reply = core.post_voice(audio, "voice.m4a", 3, &[], Some(&root.id)).await.expect("replied");
    let reply = reply.event;
    assert_eq!(reply.kind, Kind::from(1244));
    assert!(nm_core::is_reply(&reply));
    assert_eq!(nm_core::reply_parent(&reply).unwrap().id, root.id);
    assert!(reply.tags.iter().any(|t| t.kind() == "E"), "NIP-22 root scope");
    assert!(reply.tags.iter().any(|t| t.kind() == "K" && t.content() == Some("1222")));
    let thread = core.open_feed(nm_core::FeedKind::Thread(root.id)).await.unwrap();
    let mut found = false;
    for _ in 0..20 {
        if core.feed_page(&thread, None, 20).await.iter().any(|e| e.id == reply.id) {
            found = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(found, "the voice reply is in the thread");
    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
}
