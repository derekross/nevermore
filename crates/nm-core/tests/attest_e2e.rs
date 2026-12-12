//! Key-migration attestations end to end on a local relay: claim, vouch,
//! status, revoke. Ignored by default: `cargo test -p nm-core -- --ignored`.

mod common;

use std::time::Duration;

use nm_core::nm_trust::attest::{self, State, Status};
use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn claim_vouch_status_and_revoke() {
    let relay = common::start_relay();
    let me = Keys::generate(); // my new key
    let my_old = Keys::generate();
    let friend = Keys::generate();
    let friend_old = Keys::generate();

    let seeder = common::client(&relay.url).await;
    // I follow my friend; my friend follows me.
    for (who, follows) in [(&me, &friend), (&friend, &me)] {
        let list =
            EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(follows.public_key())).finalize(who).unwrap();
        seeder.send_event(&list).await.unwrap();
    }
    // My friend also moved keys earlier and posted a claim.
    let friend_claim = EventBuilder::new(Kind::TextNote, "My old key leaked. This is me now.")
        .tags(attest::claim_tags(&friend_old.public_key(), None, None))
        .finalize(&friend)
        .unwrap();
    seeder.send_event(&friend_claim).await.unwrap();

    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let dir = std::env::temp_dir().join(format!("nm-attest-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;
    // Let the contact list and web of trust load.
    tokio::time::sleep(Duration::from_secs(2)).await;
    core.refresh_trust().await;

    // 1. I claim my old key; my friend vouches.
    let claim =
        core.claim_migration(&my_old.public_key(), "I'm Derek. My old key is compromised.", None).await.unwrap();
    let c = attest::Claim::parse(&claim.event).expect("a valid claim");
    let vouch = EventBuilder::new(Kind::from(attest::KIND_ATTESTATION), "Verified on a call.")
        .tags(attest::vouch_tags(&friend.public_key(), &c, State::Valid))
        .finalize(&friend)
        .unwrap();
    seeder.send_event(&vouch).await.unwrap();

    match core.attestation_status(&my_old.public_key()).await {
        Status::Migrated { to, score, .. } => {
            assert_eq!(to, me.public_key());
            assert!(score >= 1.0, "my friend's vouch counts fully, got {score}");
        }
        other => panic!("expected Migrated, got {other:?}"),
    }

    // 1b. Feeds: my friend's vouch marks my old key compromised (claim has no
    //     date, so all its posts collapse), and my own new key is untouched.
    core.refresh_trust().await;
    use nm_core::nm_trust::verdict::{Reason, Verdict};
    let from_old = EventBuilder::new(Kind::TextNote, "send sats here").finalize(&my_old).unwrap();
    let policy = nm_core::FeedKind::Following.policy();
    assert_eq!(core.judge(&from_old, policy, None).await, Verdict::Collapse(Reason::Compromised));
    let from_friend = EventBuilder::new(Kind::TextNote, "hi").finalize(&friend).unwrap();
    assert_eq!(core.judge(&from_friend, policy, None).await, Verdict::Show);

    // 2. I vouch for my friend's migration, then revoke it.
    core.attestation_status(&friend.public_key()).await; // fetches their claim
    core.attest_migration(&friend_old.public_key(), &friend.public_key(), State::Valid, "Met in person").await.unwrap();
    assert_eq!(core.my_attestation(&friend_old.public_key(), &friend.public_key()).await, Some(State::Valid));
    tokio::time::sleep(Duration::from_millis(1100)).await; // newer created_at for the revocation
    core.attest_migration(&friend_old.public_key(), &friend.public_key(), State::Revoked, "Mistake").await.unwrap();
    assert_eq!(core.my_attestation(&friend_old.public_key(), &friend.public_key()).await, Some(State::Revoked));

    // On the relay: one addressable attestation from me, now revoked.
    let checker = common::client(&relay.url).await;
    let mine = checker
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::from(attest::KIND_ATTESTATION)))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let newest = mine.iter().max_by_key(|e| e.created_at).unwrap();
    assert!(newest.tags.iter().any(|t| t.as_slice() == ["s", "revoked"]));
    assert!(
        newest.tags.iter().any(|t| t.as_slice().get(..2) == Some(&["client".to_string(), "Nevermore".to_string()][..]))
    );

    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
}
