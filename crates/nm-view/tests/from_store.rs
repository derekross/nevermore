//! What's already stored shows at once, whatever the relays do: quoted
//! notes, reposted notes and what a reply answers are there with the first
//! rows, and one note nobody has doesn't hold up the others.
//!
//! The relay here takes requests and never finishes answering them (no
//! EOSE), like the slow ones in real life.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use nm_core::nostr_sdk::prelude::*;
use nm_core::{Config, Core, FeedKind, Paths};
use nm_keyring::Keyring;
use nm_store::nostr_database::NostrDatabase;
use nm_view::column::{self, Sink, Update};
use nm_view::state::Rows;
use tokio_tungstenite::tungstenite::Message;

/// Signs as the device's signer app would.
#[derive(Debug)]
struct Device(Keys);

impl nm_signer::DeviceSigner for Device {
    fn sign_event(&self, _: String, unsigned: String) -> nm_signer::DeviceAnswer<'_> {
        Box::pin(async move {
            let unsigned = UnsignedEvent::from_json(unsigned).map_err(|e| e.to_string())?;
            Ok(unsigned.finalize(&self.0).map_err(|e| e.to_string())?.as_json())
        })
    }
    fn nip44_encrypt(&self, _: String, _: String, _: String) -> nm_signer::DeviceAnswer<'_> {
        Box::pin(async { Err("no".into()) })
    }
    fn nip44_decrypt(&self, _: String, _: String, _: String) -> nm_signer::DeviceAnswer<'_> {
        Box::pin(async { Err("no".into()) })
    }
    fn nip04_decrypt(&self, _: String, _: String, _: String) -> nm_signer::DeviceAnswer<'_> {
        Box::pin(async { Err("no".into()) })
    }
}

/// A relay that sends the events it has by id or address, and never says it's done.
async fn slow_relay(has: Vec<Event>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let has: Arc<HashMap<String, String>> = Arc::new(has.iter().map(|e| (e.id.to_hex(), e.as_json())).collect());
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let has = has.clone();
            tokio::spawn(async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(tcp).await else { return };
                while let Some(Ok(message)) = ws.next().await {
                    let Message::Text(text) = message else { continue };
                    let Ok(serde_json::Value::Array(req)) = serde_json::from_str(text.as_str()) else { continue };
                    if req.first().and_then(|v| v.as_str()) != Some("REQ") {
                        continue;
                    }
                    let mut answers = Vec::new();
                    for id in req[2..].iter().filter_map(|f: &serde_json::Value| f["ids"].as_array()).flatten() {
                        if let Some(event) = id.as_str().and_then(|id| has.get(id)) {
                            answers.push(format!("[\"EVENT\",{},{event}]", req[1]));
                        }
                    }
                    for d in req[2..].iter().filter_map(|f: &serde_json::Value| f["#d"].as_array()).flatten() {
                        let tag = format!("[\"d\",{d}]");
                        let events = has.values().filter(|e| e.contains(&tag));
                        answers.extend(events.map(|event| format!("[\"EVENT\",{},{event}]", req[1])));
                    }
                    for answer in answers {
                        if ws.send(Message::Text(answer.into())).await.is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });
    url
}

/// A column as an app holds it.
#[derive(Clone)]
struct Column {
    rows: Arc<Mutex<Rows>>,
    began: Instant,
    first: Arc<Mutex<Option<(Duration, usize)>>>,
}

/// Quotes, reposts and answered notes still showing "Loading…".
fn loading(rows: &Rows) -> usize {
    rows.rows()
        .iter()
        .map(|r| {
            r.quoted.iter().filter(|(_, q)| q.is_none()).count()
                + r.articles.iter().filter(|(_, a)| a.is_none()).count()
                + r.context.iter().filter(|c| c.found.is_none()).count()
                + usize::from(r.waits_for_original())
        })
        .sum()
}

impl Sink for Column {
    fn send(&self, batch: Vec<Update>) -> bool {
        let mut rows = self.rows.lock().unwrap();
        for update in batch {
            rows.apply(update);
        }
        let mut first = self.first.lock().unwrap();
        if first.is_none() && !rows.rows().is_empty() {
            *first = Some((self.began.elapsed(), loading(&rows)));
        }
        true
    }
}

impl Column {
    fn open(core: &Arc<Core>, kind: FeedKind) -> Self {
        let ascending = matches!(kind, FeedKind::Thread(_));
        let column =
            Self { rows: Arc::new(Mutex::new(Rows::new(ascending))), began: Instant::now(), first: Default::default() };
        let (older, older_rx) = tokio::sync::mpsc::unbounded_channel();
        let (core, sink) = (core.clone(), column.clone());
        tokio::spawn(async move {
            let _older = older;
            column::feed(core, kind, None, sink, older_rx).await
        });
        column
    }

    /// How long until `done`, or `None` if it isn't within 15 s.
    async fn until(&self, done: impl Fn(&Rows) -> bool) -> Option<Duration> {
        while self.began.elapsed() < Duration::from_secs(15) {
            if done(&self.rows.lock().unwrap()) {
                return Some(self.began.elapsed());
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        None
    }

    /// When the first rows showed, and how much of them was still loading.
    fn first(&self) -> (Duration, usize) {
        self.first.lock().unwrap().expect("rows were shown")
    }
}

struct Scene {
    core: Arc<Core>,
    dir: std::path::PathBuf,
    friend: Keys,
    now: u64,
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Scene {
    async fn new(name: &str, relay: String) -> Self {
        let dir = std::env::temp_dir().join(format!("nm-view-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = Config { paths: Paths { data: dir.clone() }, relays: vec![relay], discovery_relays: vec![] };
        let core = Core::start(config, Keyring::in_memory()).await.unwrap();
        let (me, friend) = (Keys::generate(), Keys::generate());
        let follows =
            EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(friend.public_key())).finalize(&me).unwrap();
        core.store().save_event(&follows).await.unwrap();
        core.set_device_signer(Arc::new(Device(me.clone())));
        core.sign_in_with_device(me.public_key()).await.unwrap();
        Self { core, dir, friend, now: Timestamp::now().as_secs() }
    }

    fn note(&self, text: &str, ago: u64, tags: Vec<Tag>) -> Event {
        self.event(Kind::TextNote, text, ago, tags)
    }

    fn event(&self, kind: Kind, text: &str, ago: u64, tags: Vec<Tag>) -> Event {
        EventBuilder::new(kind, text)
            .tags(tags)
            .custom_created_at(Timestamp::from_secs(self.now - ago))
            .finalize(&self.friend)
            .unwrap()
    }

    fn quoting(&self, quoted: &Event, ago: u64) -> Event {
        self.note(&format!("look {ago} nostr:{}", quoted.id.to_bech32().unwrap()), ago, vec![])
    }

    async fn save(&self, events: &[Event]) {
        for e in events {
            self.core.store().save_event(e).await.unwrap();
        }
    }
}

fn article(by: &Keys, title: &str) -> Event {
    EventBuilder::new(Kind::LongFormTextNote, "# Body")
        .tags([Tag::identifier("post"), Tag::parse(["title", title]).unwrap()])
        .finalize(by)
        .unwrap()
}

fn answers(parent: &Event) -> Vec<Tag> {
    vec![Tag::parse(["e", &parent.id.to_hex(), "", "root"]).unwrap()]
}

/// A Following column where 60 notes quote or repost stored notes, and one
/// quotes a note no relay has.
#[tokio::test(flavor = "multi_thread")]
async fn stored_notes_show_with_the_first_rows() {
    let scene = Scene::new("stored", slow_relay(vec![]).await).await;
    let mut events = Vec::new();
    for i in 0..60u64 {
        let original = scene.note(&format!("original {i}"), 90_000 + i, vec![]);
        events.push(if i % 3 == 0 {
            // A repost that only names its original.
            scene.event(Kind::Repost, "", 100 + i, vec![Tag::event(original.id)])
        } else {
            scene.quoting(&original, 100 + i)
        });
        events.push(original);
    }
    let article = article(&scene.friend, "Stored article");
    let link = nm_core::articles::article_address(&article).to_bech32().unwrap();
    events.push(scene.note(&format!("read nostr:{link}"), 40, vec![]));
    events.push(article);
    let lost = scene.note("nobody has this", 95_000, vec![]);
    events.push(scene.quoting(&lost, 50));
    scene.save(&events).await;

    let column = Column::open(&scene.core, FeedKind::Following);
    let filled = column.until(|r| r.rows().len() >= 122 && loading(r) <= 1).await;
    let (first, waiting) = column.first();
    println!("first rows after {first:?} with {waiting} still loading; all but the lost one after {filled:?}");
    assert_eq!(waiting, 1, "only the note nobody has is still loading when rows first show");
    assert!(filled.expect("stored notes fill in") < Duration::from_secs(3));
}

/// A quoted note that isn't stored shows as soon as a relay sends it,
/// without waiting for every relay to finish, and so does what a reposted
/// note itself quotes.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_shows_when_it_lands() {
    let keys = Keys::generate();
    let made = |text: String| EventBuilder::new(Kind::TextNote, text).finalize(&keys).unwrap();
    let quoted = made("on the relay".into());
    let inner = made("quoted by the reposted note".into());
    let reposted = made(format!("see nostr:{}", inner.id.to_bech32().unwrap()));
    let lost = made("nobody has this".into());
    let linked = article(&keys, "Article on the relay");
    let link = nm_core::articles::article_address(&linked).to_bech32().unwrap();
    let relay = slow_relay(vec![quoted.clone(), inner.clone(), reposted.clone(), linked.clone()]).await;
    let scene = Scene::new("lands", relay).await;
    scene
        .save(&[
            scene.quoting(&quoted, 10),
            scene.quoting(&lost, 20),
            scene.event(Kind::Repost, "", 30, vec![Tag::event(reposted.id)]),
            scene.note(&format!("read nostr:{link}"), 40, vec![]),
        ])
        .await;
    let column = Column::open(&scene.core, FeedKind::Following);
    let landed = column.until(|r| r.rows().len() == 4 && loading(r) == 1).await;
    println!("landed after {landed:?}");
    let cards: Vec<String> =
        column.rows.lock().unwrap().rows().iter().flat_map(|r| r.articles.clone()).filter_map(|a| a.1).collect();
    assert!(cards.len() == 1 && cards[0].contains("Article on the relay"), "{cards:?}");
    assert!(landed.expect("they land") < Duration::from_secs(2), "the slow relay held it up");

    // Another column's lookup isn't held up by the one still out.
    let second = Column::open(&scene.core, FeedKind::Following);
    second.until(|r| r.rows().len() == 4).await.unwrap();
    assert_eq!(second.first().1, 1, "what landed was stored");
}

/// Opening a stored thread whose root nobody has: the notes we do have
/// show at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_stored_thread_opens_at_once() {
    let scene = Scene::new("thread", slow_relay(vec![]).await).await;
    let root = scene.note("lost root", 500, vec![]);
    let middle = scene.note("middle", 400, answers(&root));
    let opened = scene.note("opened", 300, answers(&middle));
    let reply = scene.note("reply", 200, answers(&opened));
    scene.save(&[middle, opened.clone(), reply]).await;
    let column = Column::open(&scene.core, FeedKind::Thread(opened.id));
    let shown = column.until(|r| r.rows().len() == 3).await;
    println!("thread shown after {shown:?}");
    assert!(shown.expect("the stored part shows") < Duration::from_secs(2));
}
