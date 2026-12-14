//! Files in private messages: encrypted before upload, only ciphertext on
//! the Blossom server, the receiver can decrypt it, and Nevermore opens it
//! into a private folder after checking it.

mod common;

use std::time::Duration;

use aes_gcm::aead::{Aead, KeyInit};
use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;
use sha2::{Digest, Sha256};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn file_round_trip() {
    let relay = common::start_relay_with(&["--blossom"]);
    let (me, friend) = (Keys::generate(), Keys::generate());
    let http_base = relay.url.replace("ws://", "http://");
    let seed = common::client(&relay.url).await;
    for k in [&me, &friend] {
        let dm = EventBuilder::new(Kind::InboxRelays, "").tag(Tag::parse(["relay", relay.url.as_str()]).unwrap());
        seed.send_event(&dm.finalize(k).unwrap()).await.unwrap();
    }
    let servers = EventBuilder::new(Kind::BlossomServerList, "").tag(Tag::parse(["server", &http_base]).unwrap());
    seed.send_event(&servers.finalize(&me).unwrap()).await.unwrap();

    let runtime = std::env::temp_dir().join(format!("nm-dmfiles-run-{}", std::process::id()));
    std::fs::create_dir_all(&runtime).unwrap();
    // SAFETY: set before the core starts any threads that read it.
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", &runtime) };
    let dir = std::env::temp_dir().join(format!("nm-dmfiles-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    core.client()
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::BlossomServerList))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();

    // A picture with location metadata.
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x10];
    jpeg.extend_from_slice(b"Exif\0\0GPSDATA!");
    jpeg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x02]); // start of scan: the image data
    jpeg.extend_from_slice(b"the picture itself");
    jpeg.extend_from_slice(&[0xFF, 0xD9]);
    let sent = core.send_file(&[friend.public_key()], jpeg.clone(), "photo.jpg").await.expect("sent");
    assert_eq!(sent, 1);

    // The friend opens it with rust-nostr alone.
    let wraps = seed
        .fetch_events(Filter::new().kind(Kind::GiftWrap).pubkey(friend.public_key()))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let gift = UnwrappedGift::from_gift_wrap(&friend, wraps.iter().next().unwrap()).unwrap();
    assert_eq!(gift.sender, me.public_key());
    let rumor = gift.rumor;
    assert_eq!(rumor.kind.as_u16(), 15);
    let tag = |n: &str| rumor.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap().to_string();
    assert_eq!(tag("file-type"), "image/jpeg");
    assert_eq!(tag("encryption-algorithm"), "aes-gcm");
    assert!(rumor.tags.iter().all(|t| t.kind() != "client"), "no client tag in private messages");
    // nak's test Blossom server can answer a moment before the blob is
    // stored: give it a few tries before judging.
    let mut stored = Default::default();
    let mut status = None;
    for _ in 0..20 {
        let r = reqwest::get(&rumor.content).await.unwrap();
        status = Some(r.status());
        stored = r.bytes().await.unwrap();
        if status.is_some_and(|s| s.is_success()) && !stored.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    assert!(!stored.is_empty(), "the file never downloaded (last status {status:?})");
    assert_eq!(hex::encode(Sha256::digest(&stored)), tag("x"));
    assert!(!stored.windows(18).any(|w| w == b"the picture itself"), "the server only has ciphertext");
    let key = hex::decode(tag("decryption-key")).unwrap();
    let nonce = hex::decode(tag("decryption-nonce")).unwrap();
    let plain = aes_gcm::Aes256Gcm::new_from_slice(&key)
        .unwrap()
        .decrypt(aes_gcm::Nonce::from_slice(&nonce), stored.as_ref())
        .unwrap();
    assert!(plain.windows(18).any(|w| w == b"the picture itself"));
    assert!(!plain.windows(7).any(|w| w == b"GPSDATA"), "location removed before sending");
    assert_eq!(hex::encode(Sha256::digest(&plain)), tag("ox"));

    // My copy opens in Nevermore, into a folder only I can read.
    let convs = core.conversations().await;
    let msgs = core.messages(&convs[0].id, 10).await;
    assert_eq!(msgs[0].kind, 15);
    let path = core.open_dm_file(&convs[0].id, &msgs[0].id).await.expect("opened");
    assert!(path.starts_with(runtime.join("nevermore-files")));
    assert!(path.extension().is_some_and(|e| e == "jpg"));
    assert_eq!(std::fs::read(&path).unwrap(), plain);
    // Only you can read the opened file and its folder.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    }
    core.shutdown().await;
    std::fs::remove_dir_all(&runtime).ok();
}
