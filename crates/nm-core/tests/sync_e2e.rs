//! Settings sync between two devices signed in to one account.

mod common;

use std::time::Duration;

use nm_core::decks::Column;
use nm_core::feedspec::presets;
use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

async fn device(name: &str, url: &str, link: &str) -> std::sync::Arc<Core> {
    let dir = std::env::temp_dir().join(format!("nm-sync-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![url.to_string()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, link).await;
    core
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn decks_and_prefs_follow_you_to_another_device() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let me = Keys::generate();
    let (_bunker, link) = common::start_signer(&me, &url);

    let laptop = device("laptop", &url, &link).await;
    let mut decks = laptop.decks().await;
    let mut col = Column::custom(presets::hashtag("nostr"));
    col.title = "Nostr talk".into();
    decks.decks[0].columns.push(col);
    decks.decks.push(nm_core::decks::Deck {
        id: "x".into(),
        name: "Build".into(),
        icon: "emoji:🛠️".into(),
        columns: vec![],
    });
    laptop.save_decks(decks).await.unwrap();
    let mut prefs = laptop.prefs().await;
    prefs.pow_badge_min = 24;
    laptop.set_prefs(prefs).await.unwrap();
    // Debounced: published a few seconds after the last change.
    tokio::time::sleep(Duration::from_secs(8)).await;

    let checker = common::client(&url).await;
    let synced = checker
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::ApplicationSpecificData))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(synced.len(), 2, "one event each for decks and prefs");
    assert!(synced.iter().all(|e| !e.content.contains("Nostr talk")), "encrypted");

    // A second device pairs separately (bunker secrets are single-use). Its
    // test bunker listens on another relay so the first one doesn't answer.
    let signer_relay = common::start_relay();
    let (_bunker2, link2) = common::start_signer(&me, &signer_relay.url);
    let desktop = device("desktop", &url, &link2).await;
    // Sign-in pulls in the background; pull explicitly to make the test deterministic.
    desktop.pull_synced().await;
    let d = desktop.decks().await;
    assert_eq!(d.decks.len(), 2);
    assert_eq!(d.decks[1].icon, "emoji:🛠️");
    assert!(d.decks[0].columns.iter().any(|c| c.title == "Nostr talk"));
    assert_eq!(desktop.prefs().await.pow_badge_min, 24);

    // An older remote copy never overwrites a newer local change.
    let mut local = desktop.decks().await;
    local.decks.truncate(1);
    desktop.save_decks(local).await.unwrap();
    assert!(desktop.pull_synced().await.iter().all(|d| *d != nm_core::sync::D_DECKS));
    assert_eq!(desktop.decks().await.decks.len(), 1);

    laptop.shutdown().await;
    desktop.shutdown().await;
}

/// A new device, signed in the way the app signs in (nothing pulls by
/// hand): the decks arrive on their own and the app is told.
async fn decks_arrive_after_sign_in(own_relay: bool) {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let mine = common::start_relay();
    let me = Keys::generate();
    if own_relay {
        // Your relay list, on the relays every device starts with, points at
        // a relay of your own.
        let c = common::client(&url).await;
        let list = EventBuilder::new(Kind::RelayList, "")
            .tag(Tag::parse(["r", mine.url.as_str()]).unwrap())
            .finalize(&me)
            .unwrap();
        c.send_event(&list).await.unwrap();
    }
    let (_bunker, link) = common::start_signer(&me, &url);
    let laptop = device(&format!("laptop-{own_relay}"), &url, &link).await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    let mut decks = laptop.decks().await;
    decks.decks.push(nm_core::decks::Deck {
        id: "x".into(),
        name: "Build".into(),
        icon: "emoji:🛠️".into(),
        columns: vec![],
    });
    laptop.save_decks(decks).await.unwrap();
    tokio::time::sleep(Duration::from_secs(8)).await;

    let signer_relay = common::start_relay();
    let (_bunker2, link2) = common::start_signer(&me, &signer_relay.url);
    let dir = std::env::temp_dir().join(format!("nm-sync-e2e-phone-{own_relay}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![url.to_string()], discovery_relays: vec![] };
    let phone = Core::start(config, Keyring::in_memory()).await.unwrap();
    let mut events = phone.subscribe();
    common::sign_in(&phone, &link2).await;
    let told = tokio::time::timeout(Duration::from_secs(45), async {
        loop {
            if let Ok(nm_core::CoreEvent::Synced) = events.recv().await {
                return;
            }
        }
    })
    .await;
    assert!(told.is_ok(), "the app is told when synced decks arrive");
    assert_eq!(phone.decks().await.decks.len(), 2);
    laptop.shutdown().await;
    phone.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_new_device_gets_your_decks_without_a_restart() {
    decks_arrive_after_sign_in(false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_new_device_gets_decks_kept_on_your_own_relay() {
    decks_arrive_after_sign_in(true).await;
}
