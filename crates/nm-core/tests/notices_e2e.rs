//! Notifications: who a zap is from, what counts on the bell, and that each
//! account keeps its own place.
//! Run with `cargo test -p nm-core --test notices_e2e -- --ignored` (needs nak).

mod common;

use std::sync::Arc;
use std::time::Duration;

use nm_core::nm_trust::verdict::Verdict;
use nm_core::{Config, Core, FeedKind, Paths};
use nm_keyring::Keyring;
use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;

async fn start(name: &str, relay: &str) -> Arc<Core> {
    let dir = std::env::temp_dir().join(format!("nm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.to_string()], discovery_relays: vec![] };
    Core::start(config, Keyring::in_memory()).await.unwrap()
}

/// A zap receipt that holds together: signed by a wallet service, with the
/// zapper's signed request inside.
fn zap(zapper: &Keys, to: PublicKey) -> Event {
    let request = EventBuilder::new(Kind::ZapRequest, "well said").tag(Tag::public_key(to)).finalize(zapper).unwrap();
    EventBuilder::new(Kind::ZapReceipt, "")
        .tags([
            Tag::public_key(to),
            Tag::parse(["bolt11", "lnbc100n1pxyz"]).unwrap(),
            Tag::parse(["description", &request.as_json()]).unwrap(),
        ])
        .finalize(&Keys::generate())
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_zap_is_judged_by_who_sent_it() {
    let relay = common::start_relay();
    let (me, friend, stranger) = (Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let follows = EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(friend.public_key()));
    seed.send_event(&follows.finalize(&me).unwrap()).await.unwrap();
    let core = start("zapjudge", &relay.url).await;
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    for _ in 0..40 {
        if core.follows(&me.public_key()).await.contains(&friend.public_key()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    core.refresh_trust().await;
    let mut prefs = core.prefs().await;
    prefs.notifications_network_only = true;
    core.set_prefs(prefs).await.unwrap();

    let policy = FeedKind::Notifications.policy();
    let (from_friend, from_stranger) = (zap(&friend, me.public_key()), zap(&stranger, me.public_key()));
    assert_eq!(core.judge(&from_friend, policy, None).await, Verdict::Show, "a friend's zap is in your network");
    assert!(matches!(core.judge(&from_stranger, policy, None).await, Verdict::Collapse(_)));

    let mutes = nm_core::Mutes { people: [friend.public_key()].into(), ..Default::default() };
    assert!(mutes.hides(&from_friend), "muting someone mutes their zaps");
    assert!(!mutes.hides(&from_stranger));
    core.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn the_bell_leaves_out_zaps_that_are_not_genuine() {
    let relay = common::start_relay();
    let (me, stranger) = (Keys::generate(), Keys::generate());
    let core = start("zapbell", &relay.url).await;
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    // No lightning address: nobody can have paid this account.
    core.store()
        .save_event(&EventBuilder::new(Kind::Metadata, r#"{"name":"me"}"#).finalize(&me).unwrap())
        .await
        .unwrap();
    core.store().set_value(&format!("notices:{}", me.public_key().to_hex()), "seen", "1").await.unwrap();
    core.store().save_event(&zap(&stranger, me.public_key())).await.unwrap();
    assert_eq!(core.unread_notices().await, 0, "a forged zap isn't news");
    core.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn each_account_keeps_its_own_place() {
    let relay = common::start_relay();
    let (work, home, friend) = (Keys::generate(), Keys::generate(), Keys::generate());
    let core = start("seen", &relay.url).await;
    let (_b1, link1) = common::start_signer(&work, &relay.url);
    common::sign_in(&core, &link1).await;
    let (_b2, link2) = common::start_signer(&home, &relay.url);
    common::sign_in(&core, &link2).await;
    let (work, home) = (work.public_key(), home.public_key());
    for pk in [work, home] {
        // The first look ever starts from now; go back a little for the test.
        assert!(core.notices_seen(&pk).await.as_secs() + 5 > Timestamp::now().as_secs());
        let back = (Timestamp::now().as_secs() - 600).to_string();
        core.store().set_value(&format!("notices:{}", pk.to_hex()), "seen", &back).await.unwrap();
        let npub = pk.to_bech32().unwrap();
        let note = |text: String, at: u64| {
            EventBuilder::new(Kind::TextNote, text)
                .tag(Tag::public_key(pk))
                .custom_created_at(Timestamp::from(at))
                .finalize(&friend)
                .unwrap()
        };
        let now = Timestamp::now().as_secs();
        core.store().save_event(&note(format!("hey nostr:{npub}"), now - 60)).await.unwrap();
        core.store().save_event(&note("everyone at once".into(), now - 50)).await.unwrap();
        core.store().save_event(&note(format!("from tomorrow, nostr:{npub}"), now + 86_400)).await.unwrap();
    }
    assert_eq!(core.unread_notices().await, 1, "the mention; not the bare tag, nor the one from the future");
    core.mark_notices_seen(&home, Timestamp::from(Timestamp::now().as_secs() + 86_400)).await;
    assert!(core.notices_seen(&home).await <= Timestamp::now(), "never past now");
    assert_eq!(core.unread_notices().await, 0);
    core.mark_notices_seen(&home, Timestamp::from(5)).await;
    assert_eq!(core.unread_notices().await, 0, "never backwards");
    core.switch_account(&work).await.unwrap();
    assert_eq!(core.unread_notices().await, 1, "looking at one account's leaves the other's");
    core.shutdown().await;
}
