//! Note drafts (NIP-37) through a real signer and relay: a reply draft
//! saved on one device opens on another, and discarding it blanks it.

mod common;

use std::time::Duration;

use nm_core::note_drafts::NoteDraft;
use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

async fn device(name: &str, relay: &str, me: &Keys) -> (std::sync::Arc<Core>, common::Bunker) {
    let dir = std::env::temp_dir().join(format!("nm-notedrafts-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.to_string()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (bunker, link) = common::start_signer(me, relay);
    common::sign_in(&core, &link).await;
    (core, bunker)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn drafts_follow_you_between_devices() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let seed = common::client(&relay.url).await;
    let parent = EventBuilder::new(Kind::TextNote, "what do you think?").finalize(&Keys::generate()).unwrap();
    seed.send_event(&parent).await.unwrap();

    // Laptop: a reply draft, closed (saved to relays).
    // (One signer at a time: two bunkers for one key answer each other's
    // connections.)
    let (laptop, b1) = device("laptop", &relay.url, &me).await;
    let draft = NoteDraft {
        text: "I think it's great".into(),
        reply_to: Some(
            serde_json::json!({ "id": parent.id.to_hex(), "pubkey": parent.pubkey.to_hex(), "author": "", "content": "" }),
        ),
        ..Default::default()
    };
    laptop.sync_note_draft(draft).await.unwrap();
    let d = laptop.note_drafts().await[0].d.clone();
    let wraps = seed
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::from(31234)))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let wrap = wraps.first().expect("on the relay");
    assert!(!wrap.content.contains("great"), "encrypted");
    assert!(!wrap.tags.iter().any(|t| t.kind() == "e"), "the relay can't see what it answers");

    drop(b1);
    // Desktop: picks it up, with what it answers.
    let (desktop, b2) = device("desktop", &relay.url, &me).await;
    desktop.fetch_by_ids(&[parent.id], &[]).await;
    assert_eq!(desktop.fetch_relay_note_drafts().await, 1);
    let got = desktop.note_drafts().await;
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].d, d);
    assert_eq!(got[0].text, "I think it's great");
    let reply = got[0].reply_to.as_ref().unwrap();
    assert_eq!(reply["id"], parent.id.to_hex());
    assert_eq!(reply["content"], "what do you think?");
    // Nothing newer: nothing opened again.
    assert_eq!(desktop.fetch_relay_note_drafts().await, 0);

    // Discarded on the desktop: blanked, and gone from the laptop too.
    desktop.delete_note_draft(&d).await.unwrap();
    assert!(desktop.note_drafts().await.is_empty());
    drop(b2);
    let (_b3, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&laptop, &link).await;
    assert_eq!(laptop.fetch_relay_note_drafts().await, 1);
    assert!(laptop.note_drafts().await.is_empty(), "a blanked draft goes everywhere");
}
