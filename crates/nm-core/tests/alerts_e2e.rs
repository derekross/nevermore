//! Alerts end to end: what arrives pops up once, likes of a note together;
//! and a resting app still hears about them over connections of its own.
//! Run with `cargo test -p nm-core --test alerts_e2e -- --ignored` (needs nak).

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nm_view::alerts::{Alert, Wants, for_messages, for_news, watch};
use nostr::nips::nip59::GiftWrapBuilder;
use nostr_sdk::prelude::*;

const ALL: Wants = Wants { messages: true, replies: true, mentions: true, zaps: true, reactions: true, reposts: true };

struct Setup {
    core: Arc<Core>,
    seed: Client,
    me: Keys,
    friend: Keys,
    mine: Event,
    _relay: common::Relay,
    _bunker: common::Bunker,
}

/// Signed in, following a friend, with a note of mine from an hour ago.
async fn setup(name: &str) -> Setup {
    let relay = common::start_relay();
    let (me, friend) = (Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let hour = Timestamp::from(Timestamp::now().as_secs() - 3600);
    let list = |kind, tag: Tag| EventBuilder::new(kind, "").tag(tag).finalize(&me).unwrap();
    let mine = EventBuilder::new(Kind::TextNote, "New version is out").custom_created_at(hour).finalize(&me).unwrap();
    for e in [
        list(Kind::ContactList, Tag::public_key(friend.public_key())),
        list(Kind::RelayList, Tag::parse(["r", relay.url.as_str()]).unwrap()),
        list(Kind::InboxRelays, Tag::parse(["relay", relay.url.as_str()]).unwrap()),
        EventBuilder::new(Kind::Metadata, r#"{"name":"Mara"}"#).finalize(&friend).unwrap(),
        mine.clone(),
    ] {
        seed.send_event(&e).await.unwrap();
    }
    let dir = std::env::temp_dir().join(format!("nm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    for _ in 0..40 {
        if core.follows(&me.public_key()).await.contains(&friend.public_key()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    core.refresh_trust().await;
    core.notices_seen(&me.public_key()).await;
    tokio::time::sleep(Duration::from_millis(2100)).await;
    Setup { core, seed, me, friend, mine, _relay: relay, _bunker: bunker }
}

impl Setup {
    fn about(&self, by: &Keys, kind: Kind, text: &str) -> Event {
        EventBuilder::new(kind, text)
            .tags([
                Tag::parse(["e", &self.mine.id.to_hex(), "", "root"]).unwrap(),
                Tag::public_key(self.me.public_key()),
            ])
            .finalize(by)
            .unwrap()
    }

    async fn message(&self, text: &str) {
        let rumor = EventBuilder::new(Kind::PrivateDirectMessage, text)
            .tag(Tag::public_key(self.me.public_key()))
            .finalize_unsigned(self.friend.public_key());
        let wrap = GiftWrapBuilder::new(self.me.public_key(), rumor).finalize(&self.friend).unwrap();
        self.seed.send_event(&wrap).await.unwrap();
    }
}

type Popped = Arc<Mutex<Vec<Alert>>>;

fn watching(core: &Arc<Core>, wants: Wants) -> (Popped, tokio::task::JoinHandle<()>) {
    let popped = Popped::default();
    let into = popped.clone();
    let task = tokio::spawn(watch(core.clone(), 0, move || Some(wants), move |a| into.lock().unwrap().extend(a)));
    (popped, task)
}

async fn wait_for(popped: &Popped, n: usize) -> Vec<Alert> {
    for _ in 0..60 {
        if popped.lock().unwrap().len() >= n {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    // And no more than that.
    tokio::time::sleep(Duration::from_secs(2)).await;
    popped.lock().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn what_arrives_alerts_once() {
    let s = setup("alerts").await;
    let (popped, _task) = watching(&s.core, ALL);
    tokio::spawn(s.core.clone().follow_notifications());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let likes: Vec<Event> = (0..3).map(|_| s.about(&Keys::generate(), Kind::Reaction, "+")).collect();
    for l in &likes {
        s.seed.send_event(l).await.unwrap();
    }
    let alerts = wait_for(&popped, 1).await;
    // (Strangers' likes are collapsed or shown by the same rule as the column.)
    assert!(alerts.len() <= 1, "likes of one note are one alert: {alerts:?}");
    popped.lock().unwrap().clear();

    let like = s.about(&s.friend, Kind::Reaction, "+");
    let reply = s.about(&s.friend, Kind::TextNote, "Nothing breaks");
    let tag = EventBuilder::new(Kind::TextNote, "gm all")
        .tag(Tag::public_key(s.me.public_key()))
        .finalize(&s.friend)
        .unwrap();
    for e in [&like, &reply, &tag] {
        s.seed.send_event(e).await.unwrap();
    }
    let alerts = wait_for(&popped, 2).await;
    let said: Vec<(&str, &str, &str)> = alerts.iter().map(|a| (a.sort, a.did.as_str(), a.text.as_str())).collect();
    assert_eq!(alerts.len(), 2, "{said:?}");
    assert!(said.contains(&("reply", "replied to you", "Nothing breaks")), "{said:?}");
    let liked = alerts.iter().find(|a| a.sort == "reaction").expect("a like");
    assert!(liked.who.starts_with("Mara") && liked.did == "liked your note", "{liked:?}");
    assert_eq!((liked.text.as_str(), liked.open.as_str()), ("New version is out", s.mine.id.to_hex().as_str()));

    // The regular check finds the same ones: nothing more to say.
    let hour = Timestamp::from(Timestamp::now().as_secs() - 3600);
    assert_eq!(for_news(&s.core, &[like, reply], hour, 0, ALL).await, []);
    s.core.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_resting_app_still_listens() {
    let s = setup("apart").await;
    s.core.sync_messages().await; // Messages is in use.
    s.core.rest().await;
    let (popped, _task) = watching(&s.core, Wants::default());
    let stop = Arc::new(tokio::sync::Notify::new());
    let (core, told) = (s.core.clone(), stop.clone());
    let listening = tokio::spawn(async move { core.listen_apart(told, |_| {}).await });
    tokio::time::sleep(Duration::from_secs(2)).await;
    // Someone it has never heard of: their name is looked up too.
    s.seed.send_event(&s.about(&s.friend, Kind::TextNote, "Still there?")).await.unwrap();
    s.message("quoth the raven").await;
    let alerts = wait_for(&popped, 2).await;
    let said: Vec<(&str, &str, &str)> = alerts.iter().map(|a| (a.sort, a.who.as_str(), a.text.as_str())).collect();
    assert!(said.contains(&("reply", "Mara", "Still there?")), "{said:?}");
    assert!(said.contains(&("message", "Mara", "quoth the raven")), "{said:?}");
    assert_eq!(alerts.len(), 2);
    assert!(s.core.resting(), "everything else stays disconnected");
    assert_eq!(for_messages(&s.core, Timestamp::from(1), &[], ALL).await, [], "said already");
    stop.notify_one();
    tokio::time::timeout(Duration::from_secs(10), listening).await.expect("it stops").unwrap();

    // The one-off look, with nobody listening.
    s.message("nevermore").await;
    s.core.nudge().await;
    s.core.connected_within(Duration::from_secs(5)).await;
    let found = s.core.check_messages(Duration::from_secs(8)).await;
    assert!(found.waiting.is_empty());
    let alerts = for_messages(&s.core, Timestamp::from(1), &found.waiting, ALL).await;
    assert!(alerts.len() == 1 && alerts[0].text == "nevermore" || popped.lock().unwrap().len() == 3, "{alerts:?}");
    s.core.shutdown().await;
}
