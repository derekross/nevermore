//! Widget data: people to follow, trending, your week, live now.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn widgets_from_the_network() {
    let relay = common::start_relay();
    let (me, a, b, c) = (Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let react = |to: &Event, k: &Keys| {
        EventBuilder::new(Kind::Reaction, "+")
            .tags([Tag::event(to.id), Tag::public_key(to.pubkey)])
            .finalize(k)
            .unwrap()
    };
    let send = |e: Event| {
        let seed = seed.clone();
        async move { seed.send_event(&e).await.unwrap() }
    };
    let contacts = |k: &Keys, who: &[&Keys]| {
        EventBuilder::new(Kind::ContactList, "")
            .tags(who.iter().map(|w| Tag::public_key(w.public_key())))
            .finalize(k)
            .unwrap()
    };
    send(contacts(&me, &[&a, &b])).await;
    send(contacts(&a, &[&b, &c])).await;
    send(contacts(&b, &[&a, &c])).await;
    for k in [&a, &b] {
        send(EventBuilder::new(Kind::TextNote, "borrowing again #rust").tag(Tag::hashtag("rust")).finalize(k).unwrap())
            .await;
    }
    let mine = EventBuilder::new(Kind::TextNote, "my note").finalize(&me).unwrap();
    send(mine.clone()).await;
    let passed = EventBuilder::new(Kind::TextNote, "worth reading").finalize(&c).unwrap();
    send(passed.clone()).await;
    for k in [&a, &b] {
        send(react(&passed, k)).await;
    }
    send(react(&mine, &a)).await;
    let stream = EventBuilder::new(Kind::from(30311), "")
        .tags([Tag::identifier("s"), Tag::parse(["title", "On air"]).unwrap(), Tag::parse(["status", "live"]).unwrap()])
        .finalize(&a)
        .unwrap();
    send(stream).await;

    let dir = std::env::temp_dir().join(format!("nm-widgets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    // Your contact list arrives with sign-in; then the graph.
    for _ in 0..40 {
        if !core.follows(&me.public_key()).await.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    core.refresh_trust().await;

    let people = core.suggest_people(10).await;
    assert_eq!(people.len(), 1, "{people:?}");
    assert_eq!((people[0].pubkey.as_str(), people[0].followed_by), (c.public_key().to_hex().as_str(), 2));

    let t = core.trending(24).await;
    assert!(t.hashtags.iter().any(|(h, n)| h == "rust" && *n == 2), "{:?}", t.hashtags);
    assert!(t.notes.iter().any(|(id, n)| *id == passed.id.to_hex() && *n == 2), "{:?}", t.notes);

    let w = core.my_week().await;
    assert_eq!((w.notes, w.reactions), (1, 1));
    assert_eq!(w.best.as_deref(), Some(mine.id.to_hex().as_str()));

    let live = core.live_now().await;
    assert!(live.iter().any(|l| l.title == "On air"), "{live:?}");
    tokio::time::sleep(Duration::from_millis(10)).await;
    core.shutdown().await;
}
