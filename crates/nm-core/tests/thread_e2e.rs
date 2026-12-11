//! Opening a reply shows the conversation that led to it, even when the
//! earlier notes live on relays the app doesn't use.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_reply_opens_with_its_ancestors() {
    let main = common::start_relay();
    let elsewhere = common::start_relay();
    let (mara, otto, ines) = (Keys::generate(), Keys::generate(), Keys::generate());

    let root = EventBuilder::new(Kind::TextNote, "Root post").finalize(&mara).unwrap();
    // Otto's reply lives only on another relay.
    let middle = EventBuilder::new(Kind::TextNote, "Middle reply")
        .tags([
            Tag::parse(["e", &root.id.to_hex(), main.url.as_str(), "root", &mara.public_key().to_hex()]).unwrap(),
            Tag::public_key(mara.public_key()),
        ])
        .finalize(&otto)
        .unwrap();
    // Ines replies to Otto, with a hint where Otto's reply is, and mentions
    // an unrelated note (which must not be mistaken for the parent).
    let unrelated = EventId::from_byte_array([7; 32]);
    let leaf = EventBuilder::new(Kind::TextNote, "Latest reply")
        .tags([
            Tag::parse(["e", &root.id.to_hex(), "", "root"]).unwrap(),
            Tag::parse(["e", &middle.id.to_hex(), elsewhere.url.as_str(), "reply", &otto.public_key().to_hex()])
                .unwrap(),
            Tag::parse(["e", &unrelated.to_hex(), "", "mention"]).unwrap(),
        ])
        .finalize(&ines)
        .unwrap();
    let on_main = common::client(&main.url).await;
    on_main.send_event(&root).await.unwrap();
    on_main.send_event(&leaf).await.unwrap();
    common::client(&elsewhere.url).await.send_event(&middle).await.unwrap();

    let dir = std::env::temp_dir().join(format!("nm-thread-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![main.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let me = Keys::generate();
    let (_bunker, link) = common::start_signer(&me, &main.url);
    common::sign_in(&core, &link).await;

    let chain = tokio::time::timeout(Duration::from_secs(30), core.thread_ancestors(leaf.id)).await.unwrap();
    assert_eq!(chain, vec![root.id, middle.id], "root first, then the reply it answers");
    assert!(core.event(&middle.id).await.is_some(), "fetched from the hinted relay and stored");

    // Opened as a column, the way the app does it.
    let feed = core.open_feed(nm_core::FeedKind::Thread(leaf.id)).await.unwrap();
    let page = core.feed_page(&feed, None, 50).await;
    let ids: Vec<EventId> = page.iter().map(|e| e.id).collect();
    for want in [root.id, middle.id, leaf.id] {
        assert!(ids.contains(&want), "thread column has {want}: {ids:?}");
    }
    core.shutdown().await;
}
