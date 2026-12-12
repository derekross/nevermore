//! Columns pinned to another saved account: its notifications and follows,
//! while the active account stays the one that signs.
//! Run with `cargo test -p nm-core --test pin_e2e -- --ignored` (needs nak).

mod common;

use std::time::Duration;

use nm_core::{Config, Core, FeedKind, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_pinned_column_shows_the_other_accounts_view() {
    let relay = common::start_relay();
    let (work, personal, mara, stranger) = (Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    // Mara mentions the work account; someone else mentions the personal one.
    let to_work = EventBuilder::new(Kind::TextNote, "hey work account")
        .tag(Tag::public_key(work.public_key()))
        .finalize(&mara)
        .unwrap();
    let to_personal = EventBuilder::new(Kind::TextNote, "hey personal account")
        .tag(Tag::public_key(personal.public_key()))
        .finalize(&stranger)
        .unwrap();
    seed.send_event(&to_work).await.unwrap();
    seed.send_event(&to_personal).await.unwrap();
    // The work account follows Mara.
    seed.send_event(
        &EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(mara.public_key())).finalize(&work).unwrap(),
    )
    .await
    .unwrap();
    let mara_note = EventBuilder::new(Kind::TextNote, "Mara's own note").finalize(&mara).unwrap();
    seed.send_event(&mara_note).await.unwrap();

    let dir = std::env::temp_dir().join(format!("nm-pin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_b1, link1) = common::start_signer(&work, &relay.url);
    common::sign_in(&core, &link1).await;
    let (_b2, link2) = common::start_signer(&personal, &relay.url);
    common::sign_in(&core, &link2).await;
    assert_eq!(core.account().await, Some(personal.public_key()), "personal is active");

    let wait_for = |feed: nm_core::Feed, want: EventId| {
        let core = core.clone();
        async move {
            for _ in 0..60 {
                let page = core.feed_page(&feed, None, 50).await;
                if page.iter().any(|e| e.id == want) {
                    return page;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            core.feed_page(&feed, None, 50).await
        }
    };

    // Pinned to work: work's notifications, not personal's.
    let pinned = core.open_feed_as(FeedKind::Notifications, Some(work.public_key())).await.unwrap();
    let page = wait_for(pinned, to_work.id).await;
    assert!(page.iter().any(|e| e.id == to_work.id), "work's mention shows");
    assert!(!page.iter().any(|e| e.id == to_personal.id), "personal's mention doesn't");

    // Unpinned: the active account's.
    let mine = core.open_feed(FeedKind::Notifications).await.unwrap();
    let page = wait_for(mine, to_personal.id).await;
    assert!(page.iter().any(|e| e.id == to_personal.id));
    assert!(!page.iter().any(|e| e.id == to_work.id));

    // Following, as work: Mara's note.
    let following = core.open_feed_as(FeedKind::Following, Some(work.public_key())).await.unwrap();
    let page = wait_for(following, mara_note.id).await;
    assert!(page.iter().any(|e| e.id == mara_note.id), "work follows Mara");

    // Not a saved account: falls back to the active one.
    let other = core.open_feed_as(FeedKind::Notifications, Some(stranger.public_key())).await.unwrap();
    let page = wait_for(other, to_personal.id).await;
    assert!(!page.iter().any(|e| e.id == to_work.id));
    core.shutdown().await;
}
