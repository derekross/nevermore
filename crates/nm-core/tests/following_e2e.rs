//! Sign in, load the contact list, open the Following feed, and receive a
//! followed author's notes, all against a local `nak serve` relay with
//! throwaway keys. Ignored by default: `cargo test -p nm-core -- --ignored`.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, CoreEvent, FeedKind, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn following_feed_receives_followed_notes() {
    let relay = common::start_relay();
    let url = relay.url.clone();

    let me = Keys::generate();
    let friend = Keys::generate();
    let stranger = Keys::generate();

    // Seed the relay: my follows, the friend's relay list, and some notes.
    let seeder = Client::default();
    seeder.add_relay(url.as_str()).await.unwrap();
    seeder.connect().await;
    let publish = |e: Event| {
        let seeder = seeder.clone();
        async move { seeder.send_event(&e).await.unwrap() }
    };
    publish(EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(friend.public_key())).finalize(&me).unwrap())
        .await;
    publish(
        EventBuilder::new(Kind::RelayList, "").tag(Tag::parse(["r", url.as_str()]).unwrap()).finalize(&friend).unwrap(),
    )
    .await;
    publish(EventBuilder::new(Kind::TextNote, "from my friend").finalize(&friend).unwrap()).await;
    publish(EventBuilder::new(Kind::TextNote, "from a stranger").finalize(&stranger).unwrap()).await;

    let (_bunker, link) = common::start_signer(&me, &url);

    let dir = std::env::temp_dir().join(format!("nm-core-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir.clone() }, relays: vec![url.clone()], discovery_relays: vec![] };
    let keyring = Keyring::in_memory();
    let core = Core::start(config, keyring.clone()).await.unwrap();
    let mut events = core.subscribe();

    let account = common::sign_in(&core, &link).await;
    assert_eq!(account, me.public_key());

    let feed = core.open_feed(FeedKind::Following).await.unwrap();
    assert!(
        feed.filters[0].authors.as_ref().unwrap().contains(&friend.public_key()),
        "follows came from the contact list"
    );

    // The friend's note arrives through the live pipeline...
    let got = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(CoreEvent::Stored(batch)) = events.recv().await
                && batch.iter().any(|e| e.content == "from my friend")
            {
                return true;
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(got, "friend's note reached the UI event stream");

    // ...and is in the encrypted store, without the stranger's note.
    let page = core.feed_page(&feed, None, 50).await;
    assert!(page.iter().any(|e| e.content == "from my friend"));
    assert!(!page.iter().any(|e| e.content == "from a stranger"));
    assert!(page.iter().all(|e| feed.matches(e)));

    // Notifications: a follow is never "outside your network", and a stranger
    // is collapsed only when "only from my network" is on.
    use nm_core::nm_trust::verdict::Verdict;
    core.refresh_trust().await;
    let friend_reply =
        EventBuilder::new(Kind::TextNote, "nice").tag(Tag::public_key(me.public_key())).finalize(&friend).unwrap();
    let stranger_reply = EventBuilder::new(Kind::TextNote, "buy my coin")
        .tag(Tag::public_key(me.public_key()))
        .finalize(&stranger)
        .unwrap();
    let policy = FeedKind::Notifications.policy();
    assert_eq!(core.judge(&friend_reply, policy, None).await, Verdict::Show);
    assert_eq!(core.judge(&stranger_reply, policy, None).await, Verdict::Show, "default: notifications from everyone");
    let mut prefs = core.prefs().await;
    prefs.notifications_network_only = true;
    core.set_prefs(prefs).await.unwrap();
    assert_eq!(core.judge(&friend_reply, policy, None).await, Verdict::Show, "follows are always in network");
    assert!(matches!(core.judge(&stranger_reply, policy, None).await, Verdict::Collapse(_)));

    core.shutdown().await;
    drop(core);

    // Offline: restart against a relay that doesn't exist. The account comes
    // back from the saved signer connection (no network needed until the
    // first signature) and the feed still shows what was stored.
    let offline = Config {
        paths: Paths { data: dir.clone() },
        relays: vec!["ws://127.0.0.1:1".into()],
        discovery_relays: vec![],
    };
    let core = Core::start(offline, keyring).await.unwrap();
    let restored = tokio::time::timeout(Duration::from_secs(5), core.restore_session()).await;
    assert_eq!(restored.expect("restore must not wait for the network").unwrap(), Some(me.public_key()));
    let feed = core.open_feed(FeedKind::Following).await.unwrap();
    let page = core.feed_page(&feed, None, 50).await;
    assert!(page.iter().any(|e| e.content == "from my friend"), "saved notes are readable offline");

    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
}
