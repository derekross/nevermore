//! Your own lists are found wherever you keep them, stay current, and your
//! blocked relays are honored.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

async fn eventually<F, Fut>(what: &str, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..60 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("timed out waiting for {what}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn lists_on_your_own_relays_are_found_and_kept_current() {
    let public = common::start_relay(); // the app's configured relay
    let own = common::start_relay(); // only in your relay list
    let spare = common::start_relay(); // a relay you'll block
    let me = Keys::generate();
    let (_bunker, link) = common::start_signer(&me, &public.url);

    let on_public = common::client(&public.url).await;
    let on_own = common::client(&own.url).await;
    let sign = |b: EventBuilder| b.finalize(&me).unwrap();
    // The relay list is public; everything else lives only on your own relay.
    on_public
        .send_event(&sign(EventBuilder::new(Kind::RelayList, "").tag(Tag::parse(["r", own.url.as_str()]).unwrap())))
        .await
        .unwrap();
    on_own
        .send_event(&sign(
            EventBuilder::new(Kind::BlossomServerList, "")
                .tag(Tag::parse(["server", "https://blossom.example"]).unwrap()),
        ))
        .await
        .unwrap();
    on_own
        .send_event(&sign(
            EventBuilder::new(Kind::SearchRelays, "").tag(Tag::parse(["relay", "wss://search.example"]).unwrap()),
        ))
        .await
        .unwrap();

    let dir = std::env::temp_dir().join(format!("nm-lists-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![public.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;

    eventually("Blossom servers from your own relay", || async {
        core.blossom_servers().await == (vec!["https://blossom.example".to_string()], true)
    })
    .await;
    eventually("search relays from your own relay", || async {
        core.relay_config().await.search == vec!["wss://search.example".to_string()]
    })
    .await;

    // Edited in another app after sign-in: arrives live.
    tokio::time::sleep(Duration::from_secs(1)).await;
    on_own
        .send_event(&sign(
            EventBuilder::new(Kind::BlossomServerList, "").tag(Tag::parse(["server", "https://new.example"]).unwrap()),
        ))
        .await
        .unwrap();
    eventually("the edited Blossom list", || async {
        core.blossom_servers().await.0 == vec!["https://new.example".to_string()]
    })
    .await;

    // Blocking a relay: it's listed, and the app won't connect to it.
    let spare_url = RelayUrl::parse(&spare.url).unwrap();
    on_public
        .send_event(&sign(
            EventBuilder::new(Kind::Custom(10006), "").tag(Tag::parse(["relay", spare.url.as_str()]).unwrap()),
        ))
        .await
        .unwrap();
    eventually("the blocked relays list", || async { core.relay_config().await.blocked == vec![spare.url.clone()] })
        .await;
    eventually("the block to apply", || async { core.relay_blocked(&spare_url) }).await;
    assert!(!core.relay_is_usable(&spare_url).await, "a blocked relay is refused");
    let other = RelayUrl::parse(&common::start_relay().url).unwrap();
    assert!(core.relay_is_usable(&other).await, "other relays are still fine");

    // A list that's on your relays but never loaded here (dated before
    // sign-in, so the live subscription doesn't carry it; as if its relay
    // had been down). A first version made here must not replace it: the
    // edit is refused, the list loads, and the next try builds on it.
    let unseen = EventBuilder::new(Kind::Custom(10015), "")
        .tag(Tag::hashtag("ravens"))
        .custom_created_at(Timestamp::from_secs(Timestamp::now().as_secs() - 3600))
        .finalize(&me)
        .unwrap();
    on_public.send_event(&unseen).await.unwrap();
    assert!(core.event(&unseen.id).await.is_none(), "not loaded");
    let first = || EventBuilder::new(Kind::Custom(10015), "").tag(Tag::hashtag("poe"));
    let job = nm_core::pow::MiningJob::new;
    let refused = core.publish(first(), nm_core::PowChoice::Off, job()).await.unwrap_err().to_string();
    assert!(refused.contains("had not loaded"), "{refused}");
    assert!(core.event(&unseen.id).await.is_some(), "it has now");
    assert!(core.publish(first(), nm_core::PowChoice::Off, job()).await.is_ok(), "and an edit goes through");

    core.shutdown().await;
}
