//! Article drafts end to end: save locally, store an encrypted draft on the
//! relay (NIP-37), pick it up on a second device, publish, and the relay
//! draft is blanked.

mod common;

use std::time::Duration;

use nm_core::writing::ArticleDraft;
use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

async fn device(relay: &str, link: &str, name: &str) -> std::sync::Arc<Core> {
    let dir = std::env::temp_dir().join(format!("nm-writing-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.to_string()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, link).await;
    core
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn drafts_travel_and_publishing_clears_them() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let (bunker, link) = common::start_signer(&me, &relay.url);
    let laptop = device(&relay.url, &link, "laptop").await;

    let draft = laptop
        .save_draft(ArticleDraft { title: "First light".into(), body: "Draft body".into(), ..Default::default() })
        .await
        .unwrap();
    assert!(draft.d.starts_with("first-light-"));
    assert_eq!(laptop.drafts().await.len(), 1);
    laptop.sync_draft(&draft).await.unwrap();

    // The relay copy is encrypted: no title or body in the clear.
    let raw = common::client(&relay.url).await;
    let wraps = raw
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::from(31234)))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let wrap = wraps.first().unwrap().clone();
    assert!(!wrap.content.contains("First light") && !wrap.content.contains("Draft body"));
    assert!(wrap.tags.iter().any(|t| t.kind() == "expiration"));
    assert!(wrap.tags.iter().all(|t| t.kind() != "client"), "drafts carry no client tag");

    // A second device finds it.
    // Each bunker link's secret works once, and a second bunker for the same
    // key would be answered by the first too: the laptop's signer goes away.
    drop(bunker);
    let (_bunker2, link2) = common::start_signer(&me, &relay.url);
    let desktop = device(&relay.url, &link2, "desktop").await;
    assert_eq!(desktop.fetch_relay_drafts().await, 1);
    let found = desktop.draft(&draft.d).await.unwrap();
    assert_eq!(found.body, "Draft body");

    // Publish from there: same address; the relay draft is blanked and
    // the local one gone.
    let mut final_draft = found.clone();
    final_draft.body = "Final body".into();
    let p = desktop.publish_article(&final_draft).await.unwrap();
    assert_eq!(p.event.tags.identifier().as_deref(), Some(draft.d.as_str()));
    assert!(desktop.drafts().await.is_empty());
    tokio::time::sleep(Duration::from_millis(500)).await;
    let wraps = raw
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::from(31234)))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let newest = wraps.into_iter().max_by_key(|w| w.created_at).unwrap();
    assert!(newest.content.is_empty(), "deleted drafts are blanked");
    laptop.shutdown().await;
    desktop.shutdown().await;
}
