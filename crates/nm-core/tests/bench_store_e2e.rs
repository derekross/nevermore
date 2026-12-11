//! The performance benchmark behind docs/PERFORMANCE.md. A store sized like
//! a real account (1,000 follows, 100k notes, 170k reactions and replies,
//! one viral note), then the reads a screen of columns makes, alone and
//! while relays are writing.
//! `cargo test --release -p nm-core --test bench_store_e2e -- --ignored --nocapture`

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use nm_core::{Config, Core, FeedKind, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

const FOLLOWS: usize = 1_000;
const NOTES: usize = 100_000;
const REACTIONS: usize = 150_000;
const VIRAL_REACTIONS: usize = 20_000;
const VIRAL_REPLIES: usize = 2_000;

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

/// Sign many events on every core.
fn sign_all(jobs: Vec<(EventBuilder, Keys)>) -> Vec<Event> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let chunk = jobs.len().div_ceil(threads).max(1);
    let mut jobs = jobs;
    let mut parts = Vec::new();
    while !jobs.is_empty() {
        let rest = jobs.split_off(chunk.min(jobs.len()));
        parts.push(std::mem::replace(&mut jobs, rest));
    }
    std::thread::scope(|s| {
        let handles: Vec<_> = parts
            .into_iter()
            .map(|p| s.spawn(move || p.into_iter().map(|(b, k)| b.finalize(&k).unwrap()).collect::<Vec<_>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// Save like relays do: one event at a time from many tasks.
async fn ingest(core: &Arc<Core>, events: Vec<Event>) -> Duration {
    let t = Instant::now();
    let events = Arc::new(events);
    let tasks = 16;
    let mut set = tokio::task::JoinSet::new();
    for w in 0..tasks {
        let (core, events) = (core.clone(), events.clone());
        set.spawn(async move {
            for e in events.iter().skip(w).step_by(tasks) {
                core.store().save_event(e).await.unwrap();
            }
        });
    }
    while set.join_next().await.is_some() {}
    t.elapsed()
}

fn react(note: &Event, what: &str) -> EventBuilder {
    EventBuilder::new(Kind::Reaction, what).tags([Tag::event(note.id), Tag::public_key(note.pubkey)])
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.0)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "benchmark; needs nak; run with --ignored --nocapture"]
async fn store_benchmark() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let follows: Vec<Keys> = (0..FOLLOWS).map(|_| Keys::generate()).collect();
    let dir = std::env::temp_dir().join(format!("nm-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;

    // --- Seed ---
    let now = Timestamp::now().as_secs();
    let mut rng = Lcg(7);
    let mut jobs: Vec<(EventBuilder, Keys)> = Vec::new();
    jobs.push((
        EventBuilder::new(Kind::ContactList, "").tags(follows.iter().map(|f| Tag::public_key(f.public_key()))),
        me.clone(),
    ));
    for (i, f) in follows.iter().enumerate() {
        jobs.push((EventBuilder::new(Kind::Metadata, format!(r#"{{"name":"friend{i}","about":"bench"}}"#)), f.clone()));
    }
    let viral = EventBuilder::new(Kind::TextNote, "The viral one")
        .custom_created_at(Timestamp::from_secs(now - 60))
        .finalize(&me)
        .unwrap();
    for i in 0..NOTES {
        let text = format!("note {i}: relays, outbox and #nostr https://example.com/{i}.jpg");
        jobs.push((
            EventBuilder::new(Kind::TextNote, text).custom_created_at(Timestamp::from_secs(now - 20 * i as u64)),
            follows[i % FOLLOWS].clone(),
        ));
    }
    let seeded = Instant::now();
    let mut events = sign_all(jobs);
    events.push(viral.clone());
    let notes: Vec<Event> = events.iter().filter(|e| e.kind == Kind::TextNote).cloned().collect();
    let mut jobs: Vec<(EventBuilder, Keys)> = Vec::new();
    for i in 0..REACTIONS {
        // Most reactions go to recent notes, as in real feeds.
        let skew = rng.next(notes.len()) + 1;
        let n = &notes[rng.next(skew)];
        let who = follows[rng.next(FOLLOWS)].clone();
        let at = Timestamp::from_secs(n.created_at.as_secs() + 1 + (i % 600) as u64);
        let b = if i % 6 == 0 {
            EventBuilder::new(Kind::TextNote, "agreed")
                .tags([Tag::parse(["e", &n.id.to_hex(), "", "root"]).unwrap(), Tag::public_key(n.pubkey)])
        } else {
            react(n, "+")
        }
        .custom_created_at(at);
        jobs.push((b, who));
    }
    for i in 0..VIRAL_REACTIONS + VIRAL_REPLIES {
        let who = Keys::generate();
        let b = if i < VIRAL_REPLIES {
            EventBuilder::new(Kind::TextNote, "wow")
                .tags([Tag::parse(["e", &viral.id.to_hex(), "", "root"]).unwrap(), Tag::public_key(me.public_key())])
        } else {
            react(&viral, if i % 3 == 0 { "🔥" } else { "+" })
        };
        jobs.push((b, who));
    }
    events.extend(sign_all(jobs));
    println!("signed {} events in {:?}", events.len(), seeded.elapsed());
    let total = events.len();
    let took = ingest(&core, events).await;
    println!("INGEST {total} events one at a time: {took:?} ({:.0}/s)", total as f64 / took.as_secs_f64());

    // --- Reads ---
    for kind in [FeedKind::Following, FeedKind::Conversations, FeedKind::Notifications] {
        let feed = core.open_feed(kind.clone()).await.unwrap();
        let t = Instant::now();
        let page = core.feed_page(&feed, None, 300).await;
        let read = t.elapsed();
        let t = Instant::now();
        let policy = kind.policy();
        for e in &page {
            let _ = core.judge(e, policy, None).await;
        }
        println!("FEED {kind:?}: {} rows read in {}, judged in {}", page.len(), ms(read), ms(t.elapsed()));
    }

    let recent: Vec<EventId> = notes.iter().take(19).map(|e| e.id).chain([viral.id]).collect();
    let t = Instant::now();
    let counts = core.engagement(&recent).await;
    println!(
        "COUNTS 20 notes incl. viral: {} (viral: {} reactions, {} replies)",
        ms(t.elapsed()),
        counts[&viral.id].reactions,
        counts[&viral.id].replies
    );
    let t = Instant::now();
    let _ = core.engagement(&recent[..19]).await;
    println!("COUNTS 19 ordinary notes: {}", ms(t.elapsed()));

    let authors: Vec<PublicKey> = follows.iter().take(300).map(|k| k.public_key()).collect();
    let t = Instant::now();
    let p = core.profiles(&authors).await;
    println!("PROFILES 300: {} found in {}", p.len(), ms(t.elapsed()));

    // Reads while relays write.
    let feed = core.open_feed(FeedKind::Following).await.unwrap();
    let burst: Vec<Event> = sign_all(
        (0..5_000)
            .map(|i| (EventBuilder::new(Kind::TextNote, format!("live {i}")), follows[i % FOLLOWS].clone()))
            .collect(),
    );
    let writer = {
        let core = core.clone();
        tokio::spawn(async move { ingest(&core, burst).await })
    };
    let mut lat = Vec::new();
    while !writer.is_finished() {
        let t = Instant::now();
        let _ = core.feed_page(&feed, None, 50).await;
        let _ = core.engagement(&recent[..19]).await;
        lat.push(t.elapsed());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let wrote = writer.await.unwrap();
    lat.sort();
    if !lat.is_empty() {
        println!(
            "UNDER WRITES (5,000 events in {wrote:?}): page+counts p50 {}, p95 {}, max {} over {} reads",
            ms(lat[lat.len() / 2]),
            ms(lat[lat.len() * 95 / 100]),
            ms(*lat.last().unwrap()),
            lat.len()
        );
    }
    core.shutdown().await;
    let _ = std::fs::remove_dir_all(&dir);
}
