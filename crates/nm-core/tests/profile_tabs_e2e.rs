//! Profile tabs on a local relay: which tabs show, followers, following, About.

mod common;

use std::time::{Duration, Instant};

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn profile_tabs_followers_and_about() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let me = Keys::generate();
    let mara = Keys::generate();
    let otto = Keys::generate();
    let seeder = common::client(&url).await;
    let send = |e: Event| {
        let s = seeder.clone();
        async move { s.send_event(&e).await.unwrap() }
    };
    for k in [&me, &mara, &otto] {
        send(EventBuilder::new(Kind::RelayList, "").tag(Tag::parse(["r", url.as_str()]).unwrap()).finalize(k).unwrap())
            .await;
    }
    send(EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(mara.public_key())).finalize(&me).unwrap()).await;
    send(EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(mara.public_key())).finalize(&otto).unwrap())
        .await;
    send(
        EventBuilder::new(Kind::ContactList, "")
            .tag(Tag::public_key(otto.public_key()))
            .tag(Tag::public_key(me.public_key()))
            .finalize(&mara)
            .unwrap(),
    )
    .await;
    send(
        EventBuilder::new(Kind::from(30617), "")
            .tag(Tag::identifier("relay"))
            .tag(Tag::parse(["name", "relay"]).unwrap())
            .finalize(&mara)
            .unwrap(),
    )
    .await;

    let (_bunker, link) = common::start_signer(&me, &url);
    let dir = std::env::temp_dir().join(format!("nm-ptabs-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir.clone() }, relays: vec![url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;
    let pk = mara.public_key();

    let t = Instant::now();
    let tabs = core.profile_tabs(&pk).await;
    eprintln!("tabs in {:?}: {tabs:?}", t.elapsed());
    assert!(tabs.contains(&"builder".to_string()) && !tabs.contains(&"market".to_string()));

    let t = Instant::now();
    let (followers, capped) = core.profile_followers(&pk).await;
    eprintln!("followers in {:?}", t.elapsed());
    let keys: Vec<&str> = followers.iter().map(|r| r.pubkey.as_str()).collect();
    assert!(
        keys.contains(&otto.public_key().to_hex().as_str()) && keys.contains(&me.public_key().to_hex().as_str()),
        "{keys:?}"
    );
    assert!(!capped);

    let following = core.profile_following(&pk).await;
    assert_eq!(following.len(), 2);
    assert!(following.iter().any(|r| r.pubkey == me.public_key().to_hex()));

    let t = Instant::now();
    let about = core.profile_about(&pk, true).await;
    eprintln!("about in {:?}", t.elapsed());
    assert_eq!(about.relation, "follow");
    assert!(about.follows_you);
    assert_eq!(about.following_count, 2);
    assert_eq!(about.write_relays.len(), 1);
    assert!(t.elapsed() < Duration::from_secs(5), "About should be quick on a responsive relay");
    core.shutdown().await;
}
