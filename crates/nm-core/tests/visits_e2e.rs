//! A relay named by someone else's note (a hint) is asked for that note
//! and nothing more: your later posts don't go there.

mod common;

use std::time::Duration;

use nm_core::pow::MiningJob;
use nm_core::{Config, Core, Paths, PostExtras, PowChoice};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_hinted_relay_gets_no_posts() {
    let home = common::start_relay();
    let hinted = common::start_relay();
    let (me, bob) = (Keys::generate(), Keys::generate());
    let dir = std::env::temp_dir().join(format!("nm-visits-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![home.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &home.url);
    common::sign_in(&core, &link).await;

    // Bob's note is only on the relay his link names.
    let there = common::client(&hinted.url).await;
    let note = EventBuilder::new(Kind::TextNote, "only over here").finalize(&bob).unwrap();
    there.send_event(&note).await.unwrap();
    let hint = RelayUrl::parse(&hinted.url).unwrap();
    core.fetch_by_ids(&[note.id], std::slice::from_ref(&hint)).await;
    assert!(core.event(&note.id).await.is_some(), "found through the hint");

    // What I post next goes to my relay, not to the hinted one.
    core.post("after following a hint", &[], &PostExtras::default(), PowChoice::Off, MiningJob::new()).await.unwrap();
    let mine = Filter::new().author(me.public_key()).kind(Kind::TextNote);
    let at_home = common::client(&home.url).await;
    let found = at_home.fetch_events(mine.clone()).timeout(Duration::from_secs(5)).await.unwrap();
    assert_eq!(found.len(), 1, "posted to my relay");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let leaked = there.fetch_events(mine).timeout(Duration::from_secs(5)).await.unwrap();
    assert!(leaked.is_empty(), "the hinted relay got my post");
    core.shutdown().await;
}
