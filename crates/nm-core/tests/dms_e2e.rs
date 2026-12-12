//! Private messages end to end: a stranger writes (with rust-nostr's own
//! NIP-59), it arrives as a request; you answer through your bunker; they
//! open your answer with rust-nostr; a forged message is refused.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr::nips::nip44;
use nostr::nips::nip59::{GiftWrapBuilder, UnwrappedGift};
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn messages_round_trip() {
    let relay = common::start_relay();
    let (me, stranger) = (Keys::generate(), Keys::generate());
    let theirs = common::client(&relay.url).await;
    // Both have DM relays (kind 10050).
    for k in [&me, &stranger] {
        let list = EventBuilder::new(Kind::InboxRelays, "")
            .tag(Tag::parse(["relay", relay.url.as_str()]).unwrap())
            .finalize(k)
            .unwrap();
        theirs.send_event(&list).await.unwrap();
    }
    // The stranger writes, wrapped by rust-nostr.
    let rumor = EventBuilder::new(Kind::PrivateDirectMessage, "hello from a stranger")
        .tag(Tag::public_key(me.public_key()))
        .finalize_unsigned(stranger.public_key());
    let wrap = GiftWrapBuilder::new(me.public_key(), rumor).finalize(&stranger).unwrap();
    let out = theirs.send_event(&wrap).await.unwrap();
    assert!(!out.success.is_empty(), "relay didn't take the wrap: {:?}", out.failed);
    // A forged one: sealed by the stranger, claiming to be from someone else.
    let liar = Keys::generate();
    let fake_rumor = EventBuilder::new(Kind::PrivateDirectMessage, "I'm someone else")
        .tag(Tag::public_key(me.public_key()))
        .finalize_unsigned(liar.public_key());
    let seal_content =
        nip44::encrypt(stranger.secret_key(), &me.public_key(), fake_rumor.as_json(), nip44::Version::V2).unwrap();
    let seal = EventBuilder::new(Kind::Seal, seal_content).finalize(&stranger).unwrap();
    let once = Keys::generate();
    let forged = EventBuilder::new(
        Kind::GiftWrap,
        nip44::encrypt(once.secret_key(), &me.public_key(), seal.as_json(), nip44::Version::V2).unwrap(),
    )
    .tag(Tag::public_key(me.public_key()))
    .finalize(&once)
    .unwrap();
    let out = theirs.send_event(&forged).await.unwrap();
    assert!(!out.success.is_empty(), "relay didn't take the forged: {:?}", out.failed);

    let dir = std::env::temp_dir().join(format!("nm-dms-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    // Signing in fetches the account's lists; give the web of trust a moment.
    tokio::time::sleep(Duration::from_secs(2)).await;

    let added = tokio::time::timeout(Duration::from_secs(60), core.sync_messages()).await.unwrap();
    assert_eq!(added, 1, "the genuine message, not the forged one");
    let convs = core.conversations().await;
    assert_eq!(convs.len(), 1);
    assert_eq!(convs[0].people, vec![stranger.public_key().to_hex()]);
    assert_eq!(convs[0].last_text, "hello from a stranger");
    let msgs = core.messages(&convs[0].id, 50).await;
    assert_eq!(msgs.len(), 1);
    assert!(!msgs[0].mine);
    // Opening again doesn't ask the signer again or duplicate anything.
    assert_eq!(core.sync_messages().await, 0);

    // Answer.
    let sent = core.send_message(&[stranger.public_key()], "hi back").await.unwrap();
    assert_eq!(sent, 1);
    let convs = core.conversations().await;
    assert_eq!(core.messages(&convs[0].id, 50).await.len(), 2, "your copy is kept");
    assert!(!convs[0].request, "answered conversations aren't requests");
    assert!(!convs[0].unread, "requests and your own last message aren't unread");

    // They answer: unread until you look.
    let again = EventBuilder::new(Kind::PrivateDirectMessage, "thanks!")
        .tag(Tag::public_key(me.public_key()))
        .custom_created_at(Timestamp::now() + 5)
        .finalize_unsigned(stranger.public_key());
    theirs.send_event(&GiftWrapBuilder::new(me.public_key(), again).finalize(&stranger).unwrap()).await.unwrap();
    // It arrives live (the subscription opened by the sync above), or the
    // next sync picks it up: either way it's there once, and only once.
    let mut arrived = 0;
    for _ in 0..20 {
        core.sync_messages().await;
        arrived = core.messages(&core.conversations().await[0].id, 50).await.len();
        if arrived >= 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_eq!(arrived, 3, "the answer arrived, once");
    let convs = core.conversations().await;
    assert!(convs[0].unread);
    assert!(core.messages_in_use().await, "Messages was used: it syncs at startup from now on");
    core.mark_conversation_read(&convs[0].id, convs[0].last_at).await;
    assert!(!core.conversations().await[0].unread);
    assert_eq!(core.mark_all_conversations_read().await, 0, "nothing left unread");

    // Another one, then "Mark all read".
    let more = EventBuilder::new(Kind::PrivateDirectMessage, "one more")
        .tag(Tag::public_key(me.public_key()))
        .custom_created_at(Timestamp::now() + 10)
        .finalize_unsigned(stranger.public_key());
    theirs.send_event(&GiftWrapBuilder::new(me.public_key(), more).finalize(&stranger).unwrap()).await.unwrap();
    for _ in 0..20 {
        core.sync_messages().await;
        if core.conversations().await[0].unread {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(core.conversations().await[0].unread);
    assert_eq!(core.mark_all_conversations_read().await, 1);
    assert!(!core.conversations().await[0].unread);

    // The stranger opens the answer with rust-nostr.
    let mine = theirs
        .fetch_events(Filter::new().kind(Kind::GiftWrap).pubkey(stranger.public_key()))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let opened: Vec<UnwrappedGift> = {
        let mut v = Vec::new();
        for w in mine.iter() {
            if let Ok(u) = UnwrappedGift::from_gift_wrap(&stranger, w) {
                v.push(u);
            }
        }
        v
    };
    assert_eq!(opened.len(), 1, "only your answer is to them");
    assert_eq!(opened[0].sender, me.public_key());
    assert_eq!(opened[0].rumor.content, "hi back");
    // Wraps don't reveal the sender.
    assert!(mine.iter().all(|w| w.pubkey != me.public_key()));
    core.shutdown().await;
}
