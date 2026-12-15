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

    // A host who signed their own stream is who they say. A stranger's
    // stream that names them as host is only the stranger's word.
    assert!(core.host_confirmed(&found).await);
    let stranger = Keys::generate();
    let spoof = EventBuilder::new(Kind::from(30311), "")
        .tags([
            Tag::identifier("s9"),
            Tag::parse(["status", "live"]).unwrap(),
            Tag::parse(["p", &host.public_key().to_hex(), "", "host"]).unwrap(),
        ])
        .finalize(&stranger)
        .unwrap();
    assert_eq!(nm_core::live::host(&spoof), host.public_key(), "names the host");
    assert!(!core.host_confirmed(&spoof).await, "but that isn't taken on trust");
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

/// A stream's goal (target read; a receipt that doesn't hold together adds
/// nothing), raids and clips in the chat, and rooms hosted on the audio
/// server from your kind 10112 list.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn goals_raids_clips_and_your_audio_server() {
    let relay = common::start_relay();
    let (me, host) = (Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let goal = EventBuilder::new(Kind::from(9041), "New mic")
        .tag(Tag::parse(["amount", "21000000"]).unwrap())
        .finalize(&host)
        .unwrap();
    seed.send_event(&goal).await.unwrap();
    let forged = EventBuilder::new(Kind::ZapReceipt, "")
        .tags([Tag::event(goal.id), Tag::parse(["bolt11", "lnbc1fake"]).unwrap()])
        .finalize(&Keys::generate())
        .unwrap();
    seed.send_event(&forged).await.unwrap();
    // One that does hold together (a real signed request, an invoice for
    // the amount) but is signed by a key that's nobody's wallet service:
    // anyone can make these, so it doesn't fill the goal either.
    let request = EventBuilder::new(Kind::ZapRequest, "")
        .tags([Tag::public_key(host.public_key()), Tag::event(goal.id), Tag::parse(["amount", "10000000"]).unwrap()])
        .finalize(&Keys::generate())
        .unwrap();
    let made_up = EventBuilder::new(Kind::ZapReceipt, "")
        .tags([
            Tag::public_key(host.public_key()),
            Tag::event(goal.id),
            Tag::parse(["bolt11", "lnbc100u1pmadeup"]).unwrap(),
            Tag::parse(["description", &request.as_json()]).unwrap(),
        ])
        .finalize(&Keys::generate())
        .unwrap();
    assert!(nm_core::zaps::check_receipt(&made_up).is_ok(), "it holds together");
    seed.send_event(&made_up).await.unwrap();
    let stream = EventBuilder::new(Kind::from(30311), "")
        .tags([
            Tag::identifier("s2"),
            Tag::parse(["title", "Goal stream"]).unwrap(),
            Tag::parse(["status", "live"]).unwrap(),
            Tag::parse(["relays", relay.url.as_str()]).unwrap(),
            Tag::parse(["goal", &goal.id.to_hex()]).unwrap(),
        ])
        .finalize(&host)
        .unwrap();
    seed.send_event(&stream).await.unwrap();
    let at = format!("30311:{}:s2", host.public_key().to_hex());
    for (kind, tags) in [
        (1313, vec![Tag::parse(["r", "https://clips.test/a.mp4"]).unwrap(), Tag::parse(["title", "Nice"]).unwrap()]),
        (1312, vec![Tag::parse(["a", &format!("30311:{}:next", host.public_key().to_hex()), "", "mention"]).unwrap()]),
    ] {
        let e = EventBuilder::new(Kind::from(kind), "")
            .tag(Tag::parse(["a", &at, relay.url.as_str(), "root"]).unwrap())
            .tags(tags)
            .finalize(&host)
            .unwrap();
        seed.send_event(&e).await.unwrap();
    }
    seed.send_event(
        &EventBuilder::new(Kind::from(10112), "")
            .tag(Tag::parse(["server", "https://moq.audio.test:4443"]).unwrap())
            .finalize(&me)
            .unwrap(),
    )
    .await
    .unwrap();

    let dir = std::env::temp_dir().join(format!("nm-live-goal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;

    let found = core.live_event(&nm_core::live::parse_address(&at).unwrap()).await.expect("stream found");
    let g = core.stream_goal(&found).await.expect("goal found");
    assert_eq!((g.description.as_str(), g.target_sats, g.raised_sats), ("New mic", 21_000, 0));
    let chat = core.live_chat(&found).await;
    let kinds: Vec<u16> = chat.iter().map(|e| e.kind.as_u16()).collect();
    assert!(kinds.contains(&1312) && kinds.contains(&1313), "{kinds:?}");

    let (room, _) = core.create_room("Test room", "", &Default::default()).await.unwrap();
    assert_eq!(room.server, "https://moq.audio.test:4443");
    assert_eq!(room.auth, "https://moq-auth.audio.test");
    assert!(room.auth_matches_server());
    assert!(room.is_live());

    // Planned for an hour from now, with a cover and hashtags; then live.
    let later = Timestamp::now().as_secs() + 3600;
    let options = nm_core::nests::RoomOptions {
        image: "https://img.test/cover.jpg".into(),
        hashtags: "#Nostr, music".into(),
        starts: Some(later),
    };
    let (planned, published) = core.create_room("Later room", "", &options).await.unwrap();
    assert_eq!((planned.status.as_str(), planned.starts), ("planned", later));
    assert_eq!(planned.image, "https://img.test/cover.jpg");
    let tags: Vec<String> = published.event.tags.hashtags().map(String::from).collect();
    assert_eq!(tags, ["nostr", "music"]);
    core.edit_room(&planned.address, Some("live"), None).await.unwrap();
    let (now_live, _) = core.room(&planned.address).await.unwrap();
    assert!(now_live.is_live());
    assert!(now_live.starts < later, "going live starts it now");
    // A start time that has already passed is refused.
    let past = nm_core::nests::RoomOptions { starts: Some(1_000), ..Default::default() };
    assert!(core.create_room("Old room", "", &past).await.is_err());
    core.shutdown().await;
}
