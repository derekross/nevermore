//! NIP-85 trust providers: a rank card from your provider lifts a stranger
//! over a column's trust bar; strangers without one stay collapsed; adding a
//! provider keeps the rest of your 10040 list.

mod common;

use std::time::Duration;

use nm_core::nm_trust::verdict::{Policy, Verdict};
use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn provider_ranks_strangers() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let (me, friend, service, other_service) = (Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate());
    let (ranked, unranked) = (Keys::generate(), Keys::generate());
    let seed = common::client(&url).await;
    let send = |e: Event| {
        let seed = seed.clone();
        async move { seed.send_event(&e).await.unwrap() }
    };
    send(EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(friend.public_key())).finalize(&me).unwrap())
        .await;
    // An existing provider entry for something else: must survive.
    send(
        EventBuilder::new(Kind::from(10040), "")
            .tag(Tag::parse(["30382:followers", &other_service.public_key().to_hex(), url.as_str()]).unwrap())
            .finalize(&me)
            .unwrap(),
    )
    .await;
    send(
        EventBuilder::new(Kind::from(30382), "")
            .tags([Tag::identifier(ranked.public_key().to_hex()), Tag::parse(["rank", "60"]).unwrap()])
            .finalize(&service)
            .unwrap(),
    )
    .await;
    // A card from a service you didn't choose counts for nothing.
    send(
        EventBuilder::new(Kind::from(30382), "")
            .tags([Tag::identifier(unranked.public_key().to_hex()), Tag::parse(["rank", "99"]).unwrap()])
            .finalize(&other_service)
            .unwrap(),
    )
    .await;

    let dir = std::env::temp_dir().join(format!("nm-nip85-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &url);
    common::sign_in(&core, &link).await;
    core.refresh_trust().await;

    let policy = Policy { min_rank: 5, network_rule: false };
    let note = |k: &Keys| EventBuilder::new(Kind::TextNote, "hello").finalize(k).unwrap();
    assert!(matches!(core.judge(&note(&ranked), policy, None).await, Verdict::Collapse(_)), "no provider yet");

    // Lists load in the background after sign-in.
    let mut added = Err(nm_core::CoreError::SignedOut);
    for _ in 0..50 {
        added = core.set_trust_provider(&service.public_key().to_bech32().unwrap(), url.as_str(), true).await;
        if added.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    added.expect("provider added");
    // Visible at once, even though the old list was made in the same second
    // (the new version is dated after it; a tie used to lose half the time).
    let providers = core.trust_providers().await;
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].service, service.public_key().to_hex());
    let list = seed
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::from(10040)))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let list = list.into_iter().max_by_key(|e| e.created_at).unwrap();
    assert!(list.tags.iter().any(|t| t.kind() == "30382:followers"), "other entries kept");

    // Asked once, answered in the background.
    let mut shown = false;
    for _ in 0..40 {
        if core.judge(&note(&ranked), policy, None).await == Verdict::Show {
            shown = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(shown, "the provider's rank 60 clears min rank 5");
    for _ in 0..12 {
        core.judge(&note(&unranked), policy, None).await;
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(
        matches!(core.judge(&note(&unranked), policy, None).await, Verdict::Collapse(_)),
        "a card from another service doesn't count"
    );

    // A friend's provider list: offered to copy; yours isn't offered again.
    let friends_service = Keys::generate();
    send(
        EventBuilder::new(Kind::from(10040), "")
            .tags([
                Tag::parse(["30382:rank", &friends_service.public_key().to_hex(), url.as_str()]).unwrap(),
                Tag::parse(["30382:rank", &service.public_key().to_hex(), url.as_str()]).unwrap(),
            ])
            .finalize(&friend)
            .unwrap(),
    )
    .await;
    let offered = core.friends_trust_providers().await;
    assert_eq!(offered.len(), 1, "{offered:?}");
    assert_eq!(offered[0].0.service, friends_service.public_key().to_hex());
    assert_eq!(offered[0].1, vec![friend.public_key()]);

    // Removing it: back to your network alone.
    core.set_trust_provider(&service.public_key().to_hex(), "", false).await.unwrap();
    assert!(core.trust_providers().await.is_empty());
    assert!(matches!(core.judge(&note(&ranked), policy, None).await, Verdict::Collapse(_)));

    // A private entry can be removed too; what else is private stays.
    let private = serde_json::json!([
        ["30382:rank", service.public_key().to_hex(), url.as_str()],
        ["30382:rank", other_service.public_key().to_hex(), url.as_str()],
    ])
    .to_string();
    let sealed =
        nostr::nips::nip44::encrypt(me.secret_key(), &me.public_key(), private, nostr::nips::nip44::Version::V2)
            .unwrap();
    let later = Timestamp::now() + 5u64;
    send(EventBuilder::new(Kind::from(10040), sealed).custom_created_at(later).finalize(&me).unwrap()).await;
    for _ in 0..40 {
        if core.trust_providers().await.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_eq!(core.trust_providers().await.len(), 2);
    core.set_trust_provider(&service.public_key().to_hex(), "", false).await.unwrap();
    let left = core.trust_providers().await;
    assert_eq!(left.len(), 1);
    assert!(left[0].private && left[0].service == other_service.public_key().to_hex());
    core.shutdown().await;
}

/// NIP-77: rank cards for your wider network sync into the store once;
/// a second sync downloads nothing new.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn rank_cards_sync_with_negentropy() {
    let relay = common::start_relay_with(&["--negentropy"]);
    let url = relay.url.clone();
    let (me, f1, f2, service) = (Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate());
    let (stranger, other) = (Keys::generate(), Keys::generate());
    let seed = common::client(&url).await;
    let contacts = |who: &Keys, follows: &[&Keys]| {
        EventBuilder::new(Kind::ContactList, "")
            .tags(follows.iter().map(|k| Tag::public_key(k.public_key())))
            .finalize(who)
            .unwrap()
    };
    for e in [contacts(&me, &[&f1, &f2]), contacts(&f1, &[&stranger, &other]), contacts(&f2, &[&stranger])] {
        seed.send_event(&e).await.unwrap();
    }
    // Cards: the stranger two follows follow (synced), and someone only one
    // follows (outside the sync set).
    for (who, rank) in [(&stranger, "70"), (&other, "40")] {
        let card = EventBuilder::new(Kind::from(30382), "")
            .tags([Tag::identifier(who.public_key().to_hex()), Tag::parse(["rank", rank]).unwrap()])
            .finalize(&service)
            .unwrap();
        seed.send_event(&card).await.unwrap();
    }

    let dir = std::env::temp_dir().join(format!("nm-nip77-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &url);
    common::sign_in(&core, &link).await;
    for _ in 0..40 {
        core.refresh_trust().await;
        if core.score(&stranger.public_key()).await.followed_by == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_eq!(core.score(&stranger.public_key()).await.followed_by, 2);

    let first = core.sync_rank_cards(&[service.public_key()], &[RelayUrl::parse(&url).unwrap()]).await;
    assert_eq!(first, 1, "only the wider network's card comes down");
    let again = core.sync_rank_cards(&[service.public_key()], &[RelayUrl::parse(&url).unwrap()]).await;
    assert_eq!(again, 0, "nothing new the second time");
    core.shutdown().await;
}
