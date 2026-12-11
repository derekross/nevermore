//! A 10,000-note Following column: open it, then scroll all the way back
//! (store pages, topped up from the relay when thin). Every note must
//! arrive, in order, and each page must come back quickly.
//! Ignored by default: `cargo test -p nm-core --test perf_e2e -- --ignored --nocapture`.

mod common;

use std::collections::HashSet;
use std::time::{Duration, Instant};

use nm_core::{Config, Core, FeedKind, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

const NOTES: usize = 10_000;
const FRIENDS: usize = 50;
const PAGE: usize = 200;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn ten_thousand_note_column() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let me = Keys::generate();
    let friends: Vec<Keys> = (0..FRIENDS).map(|_| Keys::generate()).collect();

    let seeder = common::client(&url).await;
    seeder
        .send_event(
            &EventBuilder::new(Kind::ContactList, "")
                .tags(friends.iter().map(|f| Tag::public_key(f.public_key())))
                .finalize(&me)
                .unwrap(),
        )
        .await
        .unwrap();
    for f in &friends {
        let list =
            EventBuilder::new(Kind::RelayList, "").tag(Tag::parse(["r", url.as_str()]).unwrap()).finalize(f).unwrap();
        seeder.send_event(&list).await.unwrap();
    }
    let now = Timestamp::now().as_secs();
    let started = Instant::now();
    let notes: Vec<Event> = (0..NOTES)
        .map(|i| {
            EventBuilder::new(Kind::TextNote, format!("note {i}: relays, #nostr and https://example.com/{i}"))
                .custom_created_at(Timestamp::from_secs(now - 30 * i as u64))
                .finalize(&friends[i % FRIENDS])
                .unwrap()
        })
        .collect();
    for chunk in notes.chunks(500) {
        let mut sends = tokio::task::JoinSet::new();
        for e in chunk {
            let e = e.clone();
            let c = seeder.clone();
            sends.spawn(async move { c.send_event(&e).await.map(|_| ()) });
        }
        while let Some(r) = sends.join_next().await {
            r.unwrap().unwrap();
        }
    }
    println!("seeded {NOTES} notes in {:?}", started.elapsed());

    let (_bunker, link) = common::start_signer(&me, &url);
    let dir = std::env::temp_dir().join(format!("nm-core-perf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir.clone() }, relays: vec![url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;
    // Wait for the contact list so the feed knows who to show.
    for _ in 0..50 {
        if !core.follows(&me.public_key()).await.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let feed = core.open_feed(FeedKind::Following).await.unwrap();
    // The live subscription starts in the background (outbox lookups first).
    let waited = Instant::now();
    while core.feed_page(&feed, None, 1).await.is_empty() && waited.elapsed() < Duration::from_secs(30) {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    println!("first notes arrived after {:?}", waited.elapsed());

    let t = Instant::now();
    let first = core.feed_page(&feed, None, 300).await;
    let first_ms = t.elapsed().as_millis();
    println!("first page: {} notes in {first_ms} ms", first.len());
    assert!(!first.is_empty());

    let mut seen: HashSet<EventId> = first.iter().map(|e| e.id).collect();
    let mut oldest = first.last().unwrap().created_at;
    let mut store_ms = Vec::new();
    let mut relay_pages = 0;
    let all = Instant::now();
    loop {
        let t = Instant::now();
        let mut page = core.feed_page(&feed, Some(oldest), PAGE).await;
        store_ms.push(t.elapsed().as_millis());
        page.retain(|e| !seen.contains(&e.id));
        if page.len() < PAGE / 4 {
            relay_pages += 1;
            core.fetch_older(&feed, oldest).await;
            page = core.feed_page(&feed, Some(oldest), PAGE).await;
            page.retain(|e| !seen.contains(&e.id));
        }
        if page.is_empty() {
            break;
        }
        // Newest first within the page, and older than what came before.
        assert!(page.windows(2).all(|w| w[0].created_at >= w[1].created_at));
        assert!(page[0].created_at <= oldest);
        oldest = page.last().unwrap().created_at;
        seen.extend(page.iter().map(|e| e.id));
    }
    store_ms.sort();
    let p50 = store_ms[store_ms.len() / 2];
    let p95 = store_ms[store_ms.len() * 95 / 100];
    println!(
        "scrolled back through {} notes in {:?} ({} store pages: p50 {p50} ms, p95 {p95} ms; {relay_pages} relay top-ups)",
        seen.len(),
        all.elapsed(),
        store_ms.len()
    );
    assert_eq!(seen.len(), NOTES, "every note arrives");
    assert!(first_ms < 1500, "first page took {first_ms} ms");
    assert!(p95 < 1000, "store pages p95 {p95} ms");
    let _ = std::fs::remove_dir_all(&dir);
}
