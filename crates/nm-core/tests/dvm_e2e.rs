//! NIP-90 content discovery: a fake DVM on a local relay answers 5300
//! requests with a 6300 list of notes; a column uses it as a source.
//! Run with `cargo test -p nm-core --test dvm_e2e -- --ignored` (needs nak).

mod common;

use std::time::Duration;

use nm_core::feedspec::{FeedSpec, Query};
use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn discovery_dvm_picks_notes_for_a_column() {
    let relay = common::start_relay();
    let (me, dvm, mara) = (Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;

    // Notes the DVM will pick, and one it won't.
    let mut picked = Vec::new();
    for text in ["first pick", "second pick"] {
        let e = EventBuilder::new(Kind::TextNote, text).finalize(&mara).unwrap();
        seed.send_event(&e).await.unwrap();
        picked.push(e.id);
    }
    seed.send_event(&EventBuilder::new(Kind::TextNote, "not picked").finalize(&mara).unwrap()).await.unwrap();
    // The DVM announces itself (NIP-89 handler for kind 5300).
    let handler = EventBuilder::new(Kind::from(31990), r#"{"name":"Fresh picks","about":"Notes worth reading"}"#)
        .tags([Tag::identifier("picks"), Tag::parse(["k", "5300"]).unwrap()])
        .finalize(&dvm)
        .unwrap();
    seed.send_event(&handler).await.unwrap();

    // The fake DVM: answer each request addressed to it.
    let answerer = common::client(&relay.url).await;
    let requests = Filter::new().kind(Kind::from(5300)).pubkey(dvm.public_key());
    let answer_ids = picked.clone();
    let asked_by = std::sync::Arc::new(std::sync::Mutex::new(Vec::<PublicKey>::new()));
    let seen = asked_by.clone();
    let dvm_keys = dvm.clone();
    tokio::spawn(async move {
        let mut answered = std::collections::HashSet::new();
        loop {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let Ok(found) = answerer.fetch_events(requests.clone()).timeout(Duration::from_secs(2)).await else {
                continue;
            };
            for event in found {
                if !answered.insert(event.id) {
                    continue;
                }
                seen.lock().unwrap().push(event.pubkey);
                let content = serde_json::to_string(
                    &answer_ids.iter().map(|id| vec!["e".to_string(), id.to_hex()]).collect::<Vec<_>>(),
                )
                .unwrap();
                let result = EventBuilder::new(Kind::from(6300), content)
                    .tags([
                        Tag::event(event.id),
                        Tag::public_key(event.pubkey),
                        Tag::parse(["request", &event.as_json()]).unwrap(),
                    ])
                    .finalize(&dvm_keys)
                    .unwrap();
                let _ = answerer.send_event(&result).await;
            }
        }
    });

    let dir = std::env::temp_dir().join(format!("nm-dvm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;

    let dvms = core.discovery_dvms(10).await;
    assert_eq!(dvms.len(), 1, "{dvms:?}");
    assert_eq!(dvms[0].name, "Fresh picks");
    assert_eq!(dvms[0].npub, dvm.public_key().to_bech32().unwrap());

    let ids = core.dvm_ids(&dvm.public_key()).await.unwrap();
    assert_eq!(ids, picked);
    let asked = asked_by.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_ne!(asked[0], me.public_key(), "requests use a throwaway key, never yours");

    // As a column source: the column shows exactly the picks.
    let spec = FeedSpec {
        title: "Picks".into(),
        sources: vec![Query { kinds: vec![1], dvm: Some(dvm.public_key().to_hex()), ..Default::default() }],
        ..Default::default()
    };
    let sources = core.spec_filters(&me.public_key(), &spec).await.unwrap();
    assert_eq!(sources.len(), 1);
    let filter = &sources[0].filter;
    assert_eq!(filter.ids.as_ref().map(|s| s.len()), Some(2));
    // A second load reuses the answer instead of asking again.
    let _ = core.spec_filters(&me.public_key(), &spec).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(asked_by.lock().unwrap().len(), 1, "cached");
    core.shutdown().await;
}
