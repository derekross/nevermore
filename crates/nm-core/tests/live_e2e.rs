//! Live streams: chat sent from Nevermore lands on the stream's relays and
//! shows up in its chat.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn chat_round_trip() {
    let relay = common::start_relay();
    let (me, host) = (Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let stream = EventBuilder::new(Kind::from(30311), "")
        .tags([
            Tag::identifier("s1"),
            Tag::parse(["title", "Test stream"]).unwrap(),
            Tag::parse(["status", "live"]).unwrap(),
            Tag::parse(["streaming", "https://cdn.test/live.m3u8"]).unwrap(),
            Tag::parse(["relays", relay.url.as_str()]).unwrap(),
        ])
        .finalize(&host)
        .unwrap();
    seed.send_event(&stream).await.unwrap();
    let at = format!("30311:{}:s1", host.public_key().to_hex());
    let hello = EventBuilder::new(Kind::from(1311), "hello stream")
        .tag(Tag::parse(["a", &at, relay.url.as_str(), "root"]).unwrap())
        .finalize(&host)
        .unwrap();
    seed.send_event(&hello).await.unwrap();

    let dir = std::env::temp_dir().join(format!("nm-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;

    let found = core.live_event(&nm_core::live::parse_address(&at).unwrap()).await.expect("stream found");
    assert_eq!(found.id, stream.id);
    let chat = core.live_chat(&found).await;
    assert!(chat.iter().any(|e| e.content == "hello stream"), "{chat:?}");

    let sent = core.send_live_chat(&found, "  watching!  ").await.unwrap();
    assert_eq!(sent.event.content, "watching!");
    assert!(sent.event.tags.iter().any(|t| t.kind() == "a" && t.content() == Some(at.as_str())));
    let back = seed
        .fetch_events(Filter::new().kind(Kind::from(1311)).author(me.public_key()))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(back.len(), 1, "the message reached the stream's relay");
    assert!(core.send_live_chat(&found, "   ").await.is_err(), "empty messages are refused");
    core.shutdown().await;
}

/// Answering a calendar event, then changing your mind: one answer counts.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn rsvp_and_change_answer() {
    let relay = common::start_relay();
    let (me, host) = (Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let meetup = EventBuilder::new(Kind::from(31923), "come along")
        .tags([
            Tag::identifier("m1"),
            Tag::parse(["title", "Meetup"]).unwrap(),
            Tag::parse(["start", "1900000000"]).unwrap(),
        ])
        .finalize(&host)
        .unwrap();
    seed.send_event(&meetup).await.unwrap();
    let dir = std::env::temp_dir().join(format!("nm-rsvp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;

    let first = core.rsvp(&meetup, "tentative").await.unwrap();
    assert!(first.event.tags.iter().any(|t| t.kind() == "status" && t.content() == Some("tentative")));
    let r = core.rsvps(&meetup).await;
    assert_eq!((r.tentative, r.mine.as_deref()), (1, Some("tentative")));
    let second = core.rsvp(&meetup, "accepted").await.unwrap();
    assert_eq!(first.event.tags.identifier(), second.event.tags.identifier(), "the same answer, replaced");
    let r = core.rsvps(&meetup).await;
    assert_eq!((r.accepted, r.tentative, r.mine.as_deref()), (1, 0, Some("accepted")));
    assert!(core.rsvp(&meetup, "sure").await.is_err());
    core.shutdown().await;
}
