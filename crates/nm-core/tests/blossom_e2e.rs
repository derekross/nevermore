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
