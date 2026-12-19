//! Publish through the whole pipeline against a local relay: note with proof
//! of work, reply, reaction, repost. Checks what actually landed on the relay.
//! Ignored by default: `cargo test -p nm-core -- --ignored`.

mod common;

use std::sync::Arc;
use std::time::Duration;

use nm_core::pow::{MiningJob, pow_of};
use nm_core::{Config, Core, Paths, PowChoice};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn publish_note_reply_reaction_repost() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let friend = Keys::generate();

    let seeder = common::client(&relay.url).await;
    let friends_note = EventBuilder::new(Kind::TextNote, "a note to reply to").finalize(&friend).unwrap();
    seeder.send_event(&friends_note).await.unwrap();

    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let dir = std::env::temp_dir().join(format!("nm-publish-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;

    // Get the friend's note into the local store (as a feed would).
    core.client().fetch_events(Filter::new().id(friends_note.id)).timeout(Duration::from_secs(5)).await.unwrap();

    let note = core.post_note("hello from nevermore", PowChoice::Bits(10), MiningJob::new()).await.unwrap();
    assert!(note.accepted_by >= 1, "relay accepted the note");
    let reply = core.reply(&friends_note.id, "nice", &[], PowChoice::Bits(12), MiningJob::new()).await.unwrap();
    let like = core.react(&friends_note.id, "+").await.unwrap();
    let repost = core.repost(&friends_note.id).await.unwrap();

    // What's actually on the relay?
    let checker = common::client(&relay.url).await;
    let mine =
        checker.fetch_events(Filter::new().author(me.public_key())).timeout(Duration::from_secs(5)).await.unwrap();
    let by_id = |id: EventId| mine.iter().find(|e| e.id == id).cloned().expect("event on relay");

    let n = by_id(note.event.id);
    assert!(
        n.tags.iter().any(|t| t.as_slice().get(..2) == Some(&["client".to_string(), "Nevermore".to_string()][..])),
        "client tag"
    );
    assert!(pow_of(&n) >= 10, "proof of work survived signing");

    // Replies are always NIP-22 comments, also to kind 1 notes.
    let r = by_id(reply.event.id);
    assert_eq!(r.kind, Kind::Comment);
    assert!(pow_of(&r) >= 12, "replies keep their proof of work: {}", pow_of(&r));
    let has = |tag: &[&str]| {
        r.tags.iter().any(|t| t.as_slice().iter().map(String::as_str).take(tag.len()).eq(tag.iter().copied()))
    };
    let note_hex = friends_note.id.to_hex();
    assert!(has(&["E", &note_hex]), "root scope is the note");
    assert!(has(&["e", &note_hex]), "parent is the note");
    assert!(has(&["K", "1"]) && has(&["k", "1"]), "kinds of root and parent");
    assert!(r.tags.public_keys().any(|pk| pk == friend.public_key()), "reply tags the author");

    assert_eq!(by_id(like.event.id).kind, Kind::Reaction);
    assert_eq!(by_id(repost.event.id).kind, Kind::Repost);

    // What you did shows on the note when you come back to it.
    let seen = core.engagement(&[friends_note.id]).await;
    let on_note = &seen[&friends_note.id];
    assert!(on_note.mine.is_some(), "your like shows: {on_note:?}");
    assert!(on_note.reposted, "your repost shows: {on_note:?}");

    // Every signature is in the audit log.
    let log = core.store().audit_log(10).await.unwrap();
    assert_eq!(log.iter().filter(|e| e.outcome == "signed").count(), 4);

    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
}

/// A sensitive change (renaming yourself) waits for confirmation: declined,
/// nothing is signed or sent; confirmed, it publishes. A plain note never asks.
/// A note you see through a repost is on screen but not in the store (the
/// repost carries it), and one a relay has is not in the store either:
/// replying, reacting and reposting still work.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn acting_on_a_note_that_is_not_in_the_store() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let friend = Keys::generate();
    let other = Keys::generate();

    // Carried by a repost, and on no relay at all.
    let carried = EventBuilder::new(Kind::TextNote, "seen through a repost").finalize(&other).unwrap();
    let repost = EventBuilder::new(Kind::Repost, carried.as_json())
        .tag(Tag::event(carried.id))
        .tag(Tag::public_key(other.public_key()))
        .finalize(&friend)
        .unwrap();
    // On the relay only.
    let distant = EventBuilder::new(Kind::TextNote, "only on a relay").finalize(&other).unwrap();
    let seeder = common::client(&relay.url).await;
    seeder.send_event(&repost).await.unwrap();
    seeder.send_event(&distant).await.unwrap();

    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let dir = std::env::temp_dir().join(format!("nm-publish-e2e-unstored-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;

    // Only the repost reaches the store (as a feed would bring it).
    core.client().fetch_events(Filter::new().id(repost.id)).timeout(Duration::from_secs(5)).await.unwrap();
    assert!(core.event(&carried.id).await.is_none() && core.event(&distant.id).await.is_none());

    core.react(&carried.id, "+").await.expect("react to a note carried by a repost");
    assert!(core.event(&carried.id).await.is_some(), "kept once found");
    core.reply(&carried.id, "nice", &[], PowChoice::Off, MiningJob::new()).await.expect("reply to it");
    core.repost(&carried.id).await.expect("repost it");

    core.react(&distant.id, "+").await.expect("react to a note only a relay has");

    // One nobody has is still an error.
    let nowhere = EventBuilder::new(Kind::TextNote, "nowhere").finalize(&other).unwrap();
    assert!(core.react(&nowhere.id, "+").await.is_err());

    core.shutdown().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn sensitive_changes_wait_for_confirmation() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let seeder = common::client(&relay.url).await;
    seeder.send_event(&EventBuilder::new(Kind::Metadata, r#"{"name":"raven"}"#).finalize(&me).unwrap()).await.unwrap();

    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let dir = std::env::temp_dir().join(format!("nm-confirm-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<nm_core::ConfirmRequest>();
    core.set_confirmer(tx);
    let answers = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = answers.clone();
    tokio::spawn(async move {
        let mut first = true;
        while let Some(req) = rx.recv().await {
            seen.lock().unwrap().push(req.change.lines.join("; "));
            let _ = req.reply.send(!first);
            first = false;
        }
    });

    let rename = |name: &str| {
        let mut m = serde_json::Map::new();
        m.insert("name".into(), name.into());
        m
    };
    // Your profile has to load from relays before it can be edited.
    let mut declined = core.update_profile(rename("Not raven")).await;
    for _ in 0..20 {
        if !matches!(&declined, Err(nm_core::CoreError::Publish(m)) if m.contains("hasn't loaded")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        declined = core.update_profile(rename("Not raven")).await;
    }
    assert!(matches!(declined, Err(nm_core::CoreError::Cancelled)), "{declined:?}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let on_relay = seeder
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::Metadata))
        .timeout(Duration::from_secs(3))
        .await
        .unwrap();
    assert!(on_relay.iter().all(|e| e.content.contains("\"raven\"")), "nothing sent when declined");

    core.update_profile(rename("Raven")).await.unwrap();
    let asked = answers.lock().unwrap().clone();
    assert_eq!(asked.len(), 2);
    assert!(asked[1].contains("Name: “raven” → “Raven”"), "{asked:?}");

    core.publish(EventBuilder::new(Kind::TextNote, "gm"), PowChoice::Off, MiningJob::default()).await.unwrap();
    assert_eq!(answers.lock().unwrap().len(), 2, "notes don't ask");

    // The audit log (Settings › Safety) shows all three, newest first.
    let log = core.safety_report().await.signatures;
    let outcomes: Vec<&str> = log.iter().map(|s| s.outcome.as_str()).collect();
    assert_eq!(outcomes[..3], ["signed", "signed", "cancelled"], "{log:?}");
    assert!(log[1].summary.starts_with("Your profile: Name:"), "{:?}", log[1].summary);
}

/// Broadcast: someone's note, exactly as signed, reaches every relay in
/// your lists; a private message is refused.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn broadcast_sends_the_event_as_is_to_your_relays() {
    let (a, b) = (common::start_relay(), common::start_relay());
    let (me, mara) = (Keys::generate(), Keys::generate());
    let seed = common::client(&a.url).await;
    let note = EventBuilder::new(Kind::TextNote, "worth spreading").finalize(&mara).unwrap();
    seed.send_event(&note).await.unwrap();
    let dm = EventBuilder::new(Kind::GiftWrap, "sealed").finalize(&mara).unwrap();
    seed.send_event(&dm).await.unwrap();
    seed.send_event(
        &EventBuilder::new(Kind::RelayList, "")
            .tags([Tag::parse(["r", a.url.as_str()]).unwrap(), Tag::parse(["r", b.url.as_str(), "read"]).unwrap()])
            .finalize(&me)
            .unwrap(),
    )
    .await
    .unwrap();
    let dir = std::env::temp_dir().join(format!("nm-broadcast-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![a.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &a.url);
    common::sign_in(&core, &link).await;
    for _ in 0..40 {
        if core.relay_config().await.inbox.len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    let (accepted, asked) = core.broadcast_event(&note.id).await.unwrap();
    assert_eq!((accepted, asked), (2, 2));
    let on_b = common::client(&b.url).await;
    let got = on_b.fetch_events(Filter::new().id(note.id)).timeout(Duration::from_secs(5)).await.unwrap();
    assert_eq!(got.into_iter().next().map(|e| e.sig), Some(note.sig), "the same signed event");
    assert!(core.broadcast_event(&dm.id).await.is_err(), "gift wraps are never broadcast");
    let json = core.event_json(&note.id).await.unwrap();
    assert!(json.contains("worth spreading") && json.contains(&note.id.to_hex()));
    core.shutdown().await;
}

/// A post answers when the first relay has it: a relay that never answers
/// must not hold it up (it used to, for as long as that relay's timeout).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_dead_relay_does_not_hold_up_a_post() {
    let relay = common::start_relay();
    // Takes the connection and then says nothing, like a relay that's hung.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_url = format!("ws://127.0.0.1:{}", silent.local_addr().unwrap().port());
    let me = Keys::generate();

    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let dir = std::env::temp_dir().join(format!("nm-publish-fast-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config {
        paths: Paths { data: dir.clone() },
        relays: vec![relay.url.clone(), silent_url.clone()],
        discovery_relays: vec![],
    };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;

    let started = std::time::Instant::now();
    let note = core.post_note("quick", PowChoice::Off, MiningJob::new()).await.unwrap();
    let took = started.elapsed();
    assert_eq!(note.accepted_by, 1, "the live relay took it");
    assert!(took < Duration::from_secs(4), "answered after {took:?}");

    // Sending the same event the old way waits out the silent relay.
    let started = std::time::Instant::now();
    let _ = tokio::time::timeout(Duration::from_secs(15), core.client().send_event(&note.event)).await;
    eprintln!("first acceptance: {took:?}; every relay: {:?}", started.elapsed());

    // Nor does an earlier post that's still waiting on that relay: its send
    // holds the pool's relay list, and a relay being added meanwhile makes
    // everything after it queue (posts took seconds this way).
    let again = core.post_note("first", PowChoice::Off, MiningJob::new()).await.unwrap();
    assert_eq!(again.accepted_by, 1);
    let client = core.client().clone();
    tokio::spawn(async move {
        let _ = client.add_relay("ws://127.0.0.1:9").await;
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let started = std::time::Instant::now();
    let behind = core.post_note("second", PowChoice::Off, MiningJob::new()).await.unwrap();
    let took = started.elapsed();
    eprintln!("a post behind a waiting one: {took:?}");
    assert_eq!(behind.accepted_by, 1);
    assert!(took < Duration::from_secs(2), "answered after {took:?}");

    let checker = common::client(&relay.url).await;
    let found = checker.fetch_events(Filter::new().id(note.event.id)).timeout(Duration::from_secs(5)).await.unwrap();
    assert_eq!(found.len(), 1, "it's on the relay");
    drop(silent);
    let _ = std::fs::remove_dir_all(&dir);
}

/// After the device slept, the connections are made afresh and what was
/// subscribed to keeps arriving.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn waking_reconnects_and_subscriptions_carry_on() {
    let relay = common::start_relay();
    let friend = Keys::generate();
    let dir = std::env::temp_dir().join(format!("nm-wake-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    core.client().subscribe(Filter::new().author(friend.public_key()).kind(Kind::TextNote)).await.unwrap();

    // The relay library compares whole seconds when deciding what to ask for
    // again, so the subscription has to be at least a second old.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    core.wake().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let url = RelayUrl::parse(&relay.url).unwrap();
    let status = core.client().relay(&url).await.unwrap().expect("still there").status();
    assert_eq!(status, RelayStatus::Connected, "connected again");

    let seeder = common::client(&relay.url).await;
    let note = EventBuilder::new(Kind::TextNote, "while you were asleep").finalize(&friend).unwrap();
    seeder.send_event(&note).await.unwrap();
    let mut found = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if core.event(&note.id).await.is_some() {
            found = true;
            break;
        }
    }
    assert!(found, "the subscription from before still delivers");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Resting (the phone's app off screen) disconnects and stays that way;
/// waking brings the relay and its subscription back; and the background
/// check's "what's new since" asks once and gets only what's newer.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn resting_stays_disconnected_until_woken() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let friend = Keys::generate();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let dir = std::env::temp_dir().join(format!("nm-rest-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;
    core.client().subscribe(Filter::new().author(friend.public_key()).kind(Kind::TextNote)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let url = RelayUrl::parse(&relay.url).unwrap();
    let status = || async { core.client().relay(&url).await.unwrap().expect("still there").status() };

    core.rest().await;
    assert!(core.resting());
    // Longer than the watch's tick, which must leave a resting relay alone.
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert_ne!(status().await, RelayStatus::Connected, "still disconnected while resting");

    // Things that happen meanwhile: a note from a friend, and two mentions.
    let seeder = common::client(&relay.url).await;
    let note = EventBuilder::new(Kind::TextNote, "while you rested").finalize(&friend).unwrap();
    seeder.send_event(&note).await.unwrap();
    let old = EventBuilder::new(Kind::TextNote, "an old mention")
        .tag(Tag::public_key(me.public_key()))
        .custom_created_at(Timestamp::from(Timestamp::now().as_secs() - 3600))
        .finalize(&friend)
        .unwrap();
    let new = EventBuilder::new(Kind::TextNote, "a new mention")
        .tag(Tag::public_key(me.public_key()))
        .finalize(&friend)
        .unwrap();
    seeder.send_event(&old).await.unwrap();
    seeder.send_event(&new).await.unwrap();

    // Asking for what's new wakes it.
    core.nudge().await;
    assert!(!core.resting());
    assert!(core.connected_within(Duration::from_secs(10)).await, "connected again");
    let since = Timestamp::from(Timestamp::now().as_secs() - 600);
    let found = core.notifications_since(since, Duration::from_secs(5)).await;
    let ids: Vec<EventId> = found.iter().map(|e| e.id).collect();
    assert!(ids.contains(&new.id), "the new mention is found");
    assert!(!ids.contains(&old.id), "the one from before `since` is not");

    let mut arrived = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if core.event(&note.id).await.is_some() {
            arrived = true;
            break;
        }
    }
    assert!(arrived, "the subscription from before resting delivers what was missed");
    core.shutdown().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// A relay reached through a pipe that can go dead: connections made before
/// `freeze` stay open but carry nothing more, as after a phone slept. With
/// `down`, new connections are taken and ignored too (no network yet).
struct Pipe {
    url: String,
    frozen_below: Arc<std::sync::atomic::AtomicU64>,
    down: Arc<std::sync::atomic::AtomicBool>,
    /// New connections are dropped at once (no route: fails straight away).
    refuse: Arc<std::sync::atomic::AtomicBool>,
    next: Arc<std::sync::atomic::AtomicU64>,
}

impl Pipe {
    async fn to(relay_url: &str) -> Self {
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let target = relay_url.trim_start_matches("ws://").to_string();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let frozen_below = Arc::new(AtomicU64::new(0));
        let down = Arc::new(AtomicBool::new(false));
        let next = Arc::new(AtomicU64::new(1));
        let refuse = Arc::new(AtomicBool::new(false));
        let refusing = refuse.clone();
        let (frozen, is_down, counter) = (frozen_below.clone(), down.clone(), next.clone());
        tokio::spawn(async move {
            loop {
                let Ok((client, _)) = listener.accept().await else { break };
                let n = counter.fetch_add(1, Ordering::SeqCst);
                if refusing.load(Ordering::SeqCst) {
                    drop(client);
                    continue;
                }
                let (frozen, is_down, target) = (frozen.clone(), is_down.clone(), target.clone());
                tokio::spawn(async move {
                    let dead = move || n < frozen.load(Ordering::SeqCst);
                    if is_down.load(Ordering::SeqCst) {
                        // Held open, never answered.
                        tokio::time::sleep(Duration::from_secs(600)).await;
                        drop(client);
                        return;
                    }
                    let Ok(server) = tokio::net::TcpStream::connect(&target).await else { return };
                    let (mut cr, mut cw) = client.into_split();
                    let (mut sr, mut sw) = server.into_split();
                    let d = dead.clone();
                    let up = tokio::spawn(async move {
                        let mut buf = [0u8; 8192];
                        while let Ok(n) = cr.read(&mut buf).await {
                            if d() {
                                tokio::time::sleep(Duration::from_secs(600)).await;
                            }
                            if n == 0 || sw.write_all(&buf[..n]).await.is_err() {
                                break;
                            }
                        }
                    });
                    let mut buf = [0u8; 8192];
                    while let Ok(n) = sr.read(&mut buf).await {
                        if dead() {
                            tokio::time::sleep(Duration::from_secs(600)).await;
                        }
                        if n == 0 || cw.write_all(&buf[..n]).await.is_err() {
                            break;
                        }
                    }
                    up.abort();
                });
            }
        });
        Self { url, frozen_below, down, refuse, next }
    }

    /// Every connection so far goes dead.
    fn freeze(&self) {
        use std::sync::atomic::Ordering;
        self.frozen_below.store(self.next.load(Ordering::SeqCst), Ordering::SeqCst);
    }
}

/// Starts a core that talks to a relay through a pipe, subscribed to a friend.
async fn core_through_pipe(name: &str) -> (common::Relay, Pipe, Arc<Core>, Keys, std::path::PathBuf) {
    let relay = common::start_relay();
    let pipe = Pipe::to(&relay.url).await;
    let friend = Keys::generate();
    let dir = std::env::temp_dir().join(format!("nm-{name}-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![pipe.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    core.client().subscribe(Filter::new().author(friend.public_key()).kind(Kind::TextNote)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    (relay, pipe, core, friend, dir)
}

/// How long until a note posted now reaches the core.
async fn arrives(core: &Arc<Core>, relay: &str, friend: &Keys, within: Duration) -> Option<Duration> {
    let seeder = common::client(relay).await;
    let note =
        EventBuilder::new(Kind::TextNote, format!("news {}", Timestamp::now().as_secs())).finalize(friend).unwrap();
    seeder.send_event(&note).await.unwrap();
    let started = std::time::Instant::now();
    while started.elapsed() < within {
        if core.event(&note.id).await.is_some() {
            return Some(started.elapsed());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    None
}

/// The real case: the connection is still "open" but dead, so nothing
/// answers the goodbye either. New notes must still arrive in seconds.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn waking_from_a_dead_connection_is_quick() {
    let (relay, pipe, core, friend, dir) = core_through_pipe("wake-dead").await;
    pipe.freeze();
    let started = std::time::Instant::now();
    core.wake().await;
    let took = arrives(&core, &relay.url, &friend, Duration::from_secs(90)).await;
    eprintln!("dead connection: wake + arrival {:?} (arrival {took:?})", started.elapsed());
    assert!(took.is_some_and(|t| t < Duration::from_secs(6)), "took {took:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The network isn't back yet when the app wakes: the first attempts go
/// nowhere. Once it is back, catching up must not wait out a long retry.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn waking_before_the_network_is_back_is_quick() {
    use std::sync::atomic::Ordering;
    let (relay, pipe, core, friend, dir) = core_through_pipe("wake-nonet").await;
    pipe.freeze();
    pipe.down.store(true, Ordering::SeqCst);
    core.wake().await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    pipe.down.store(false, Ordering::SeqCst);
    let took = arrives(&core, &relay.url, &friend, Duration::from_secs(90)).await;
    eprintln!("network back after 3s: arrival {took:?}");
    assert!(took.is_some_and(|t| t < Duration::from_secs(8)), "took {took:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// No network for a good while after waking (every attempt fails at once),
/// several things asking for a wake meanwhile. When it's back, so are we.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn waking_through_a_long_outage_still_comes_back() {
    use std::sync::atomic::Ordering;
    let (relay, pipe, core, friend, dir) = core_through_pipe("wake-outage").await;
    pipe.freeze();
    pipe.refuse.store(true, Ordering::SeqCst);
    for _ in 0..5 {
        core.wake().await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    pipe.refuse.store(false, Ordering::SeqCst);
    // Nothing says the network is back: the relay has to get there itself.
    let took = arrives(&core, &relay.url, &friend, Duration::from_secs(120)).await;
    eprintln!("after a 25s outage: arrival {took:?}");
    assert!(took.is_some_and(|t| t < Duration::from_secs(20)), "took {took:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
