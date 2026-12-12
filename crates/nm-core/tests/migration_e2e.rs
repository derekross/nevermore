//! "I've been compromised", from the new key: look up the old key, post a
//! claim, ask mutuals to vouch, copy the profile and adopt follows in
//! batches, without losing anything the new key already had.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn compromised_wizard() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let (old, new, friend, acquaintance, kept) =
        (Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate());
    let extra: Vec<Keys> = (0..170).map(|_| Keys::generate()).collect();
    let seed = common::client(&url).await;
    let send = |e: Event| {
        let seed = seed.clone();
        async move { seed.send_event(&e).await.unwrap() }
    };
    send(
        EventBuilder::new(
            Kind::Metadata,
            r#"{"name":"raven","about":"old me","shape":"🐦","website":"https://x.example"}"#,
        )
        .finalize(&old)
        .unwrap(),
    )
    .await;
    // The old key follows the friend (who follows back), an acquaintance
    // (who doesn't), and 170 more.
    let mut follows = vec![Tag::public_key(friend.public_key()), Tag::public_key(acquaintance.public_key())];
    follows.extend(extra.iter().map(|k| Tag::public_key(k.public_key())));
    send(EventBuilder::new(Kind::ContactList, "").tags(follows).finalize(&old).unwrap()).await;
    send(EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(old.public_key())).finalize(&friend).unwrap())
        .await;
    // The friend says they verify key migrations (kind 11871, with the
    // stray comma some clients write).
    send(
        EventBuilder::new(Kind::from(11871), "ask me")
            .tags([Tag::parse(["k", "1,"]).unwrap(), Tag::parse(["k", "30402"]).unwrap()])
            .finalize(&friend)
            .unwrap(),
    )
    .await;
    // The new key already has a name and one follow, with a relay map in content.
    send(EventBuilder::new(Kind::Metadata, r#"{"name":"raven (new)"}"#).finalize(&new).unwrap()).await;
    send(
        EventBuilder::new(Kind::ContactList, "{\"wss://r.example\":{}}")
            .tags([Tag::public_key(kept.public_key()), Tag::parse(["t", "nostr"]).unwrap()])
            .finalize(&new)
            .unwrap(),
    )
    .await;

    let dir = std::env::temp_dir().join(format!("nm-migration-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&new, &url);
    common::sign_in(&core, &link).await;

    let acct = core.old_account(&old.public_key()).await.unwrap();
    assert_eq!(acct.name, "raven");
    assert_eq!(acct.follows, 172);
    assert_eq!(acct.to_follow, 172);
    assert_eq!(acct.friends.len(), 1, "only the mutual: {:?}", acct.friends);
    assert_eq!(acct.friends[0].pubkey, friend.public_key().to_hex());
    assert!(acct.friends[0].verifies, "their 11871 says so");
    assert!(acct.claim.is_none());
    let about = core.profile_about(&friend.public_key(), false).await;
    assert_eq!(about.verifies, vec!["key migrations".to_string(), "listings".to_string()]);
    assert_eq!(about.verifies_note, "ask me");

    // Declaring your own: on, then off; other kinds would be kept.
    assert!(!core.verifies_migrations().await);
    core.set_verifies_migrations(true).await.unwrap();
    assert!(core.verifies_migrations().await);
    core.set_verifies_migrations(false).await.unwrap();
    assert!(!core.verifies_migrations().await);

    // Asking before there's a claim is refused.
    assert!(core.request_vouches(&old.public_key(), &[friend.public_key()]).await.is_err());
    core.claim_migration(&old.public_key(), "my old key was compromised", None).await.unwrap();
    core.request_vouches(&old.public_key(), &[friend.public_key()]).await.unwrap();
    let acct = core.old_account(&old.public_key()).await.unwrap();
    assert!(acct.claim.is_some());
    assert_eq!(acct.asked, vec![friend.public_key().to_hex()]);
    // The friend can find it as a notification.
    let reqs = seed
        .fetch_events(Filter::new().kind(Kind::from(31872)).pubkey(friend.public_key()))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(reqs.len(), 1);
    assert!(reqs.first().unwrap().tags.event_ids().next().is_some(), "points at the claim");

    // Profile: missing fields filled, the new name kept.
    let mut ok = false;
    for _ in 0..30 {
        if core.copy_old_profile(&old.public_key()).await.is_ok() {
            ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(ok, "profile copied once lists loaded");
    let p = seed
        .fetch_events(Filter::new().author(new.public_key()).kind(Kind::Metadata))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let p: serde_json::Value =
        serde_json::from_str(&p.into_iter().max_by_key(|e| e.created_at).unwrap().content).unwrap();
    assert_eq!(p["name"], "raven (new)");
    assert_eq!(p["about"], "old me");
    assert_eq!(p["shape"], "🐦");

    // Follows, in batches; the existing follow, tag and content survive.
    let (added, left) = core.adopt_follows(&old.public_key()).await.unwrap();
    assert_eq!((added, left), (150, 22));
    let (added, left) = core.adopt_follows(&old.public_key()).await.unwrap();
    assert_eq!((added, left), (22, 0));
    assert_eq!(core.adopt_follows(&old.public_key()).await.unwrap(), (0, 0));
    let list = seed
        .fetch_events(Filter::new().author(new.public_key()).kind(Kind::ContactList))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let list = list.into_iter().max_by_key(|e| e.created_at).unwrap();
    assert_eq!(list.content, "{\"wss://r.example\":{}}");
    assert!(list.tags.iter().any(|t| t.kind() == "t"));
    let ps: Vec<PublicKey> = list.tags.public_keys().collect();
    assert_eq!(ps.len(), 173);
    assert!(ps.contains(&kept.public_key()));
    assert!(!ps.contains(&old.public_key()), "never follows the compromised key");
    core.shutdown().await;
}
