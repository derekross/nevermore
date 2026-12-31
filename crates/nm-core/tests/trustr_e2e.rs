//! TrustR end to end on a local relay, with a stand-in for its GrapeRank
//! service: the request, the paged result, a refresh that fails, a restart
//! in the middle, another account, and turning it off.
//! Ignored by default: `cargo test -p nm-core -- --ignored`.

mod common;

use std::sync::Arc;
use std::time::Duration;

use nm_core::nm_trust::provider::{LOCAL, TRUSTR};
use nm_core::nm_trust::verdict::{Policy, Verdict};
use nm_core::trustr::{KIND_REQUEST, KIND_RESULT, Service, Status};
use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

fn service(k: &Keys, url: &str) -> Service {
    Service {
        key: k.public_key(),
        topics: k.public_key(),
        relays: vec![RelayUrl::parse(url).unwrap()],
        look: Duration::from_millis(200),
        // Longer than a busy computer takes to start a second app and signer.
        pickup: Duration::from_secs(60),
        quiet: Duration::from_secs(60),
        settle: Duration::from_secs(5),
        day: 86_400,
    }
}

async fn requests(relay: &Client) -> Vec<Event> {
    let mut all: Vec<Event> = relay
        .fetch_events(Filter::new().kind(Kind::from(KIND_REQUEST)))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap()
        .into_iter()
        .collect();
    all.sort_by_key(|e| e.created_at);
    all
}

/// The first request not among `known`.
async fn next_request(relay: &Client, known: &[EventId]) -> Event {
    for _ in 0..300 {
        if let Some(e) = requests(relay).await.into_iter().find(|e| !known.contains(&e.id)) {
            return e;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("no request arrived");
}

async fn say(relay: &Client, k: &Keys, request: &Event, status: &str, text: &str) {
    let e = EventBuilder::new(Kind::from(7000), text)
        .tags([Tag::event(request.id), Tag::parse(["status", status]).unwrap()])
        .finalize(k)
        .unwrap();
    relay.send_event(&e).await.unwrap();
}

/// One person a page.
async fn answer(relay: &Client, k: &Keys, request: &Event, who: &[(PublicKey, &str)]) {
    let name = request.tags.identifier().unwrap().to_string();
    let names: Vec<String> =
        (0..who.len()).map(|i| if i == 0 { name.clone() } else { format!("{name}:{}", i + 1) }).collect();
    for (i, (pk, rank)) in who.iter().enumerate() {
        let e = EventBuilder::new(Kind::from(KIND_RESULT), "")
            .tags([
                Tag::event(request.id),
                Tag::identifier(&names[i]),
                Tag::parse(["v", &format!("total:{}", who.len())]).unwrap(),
                Tag::parse(["v", &format!("page:{}", i + 1), &serde_json::to_string(&names).unwrap()]).unwrap(),
                Tag::parse(["p", &pk.to_hex(), rank]).unwrap(),
            ])
            .finalize(k)
            .unwrap();
        relay.send_event(&e).await.unwrap();
    }
}

async fn until(core: &Arc<Core>, what: &str, done: impl Fn(&Status) -> bool) -> Status {
    for _ in 0..300 {
        let s = core.trustr_status().await;
        if done(&s) {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("{what}: {:?}", core.trustr_status().await);
}

async fn start(dir: &std::path::Path, url: &str, keyring: Keyring, k: &Keys) -> Arc<Core> {
    let config =
        Config { paths: Paths { data: dir.to_path_buf() }, relays: vec![url.to_string()], discovery_relays: vec![] };
    let core = Core::start(config, keyring).await.unwrap();
    core.set_trustr_service(service(k, url));
    core
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn asks_reads_refreshes_and_forgets() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let (me, other, friend, trustr) = (Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate());
    let (known, unknown) = (Keys::generate(), Keys::generate());
    let seed = common::client(&url).await;
    for k in [&me, &other] {
        let e = EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(friend.public_key())).finalize(k).unwrap();
        seed.send_event(&e).await.unwrap();
    }
    let dir = std::env::temp_dir().join(format!("nm-trustr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let core = start(&dir, &url, Keyring::in_memory(), &trustr).await;
    let (_bunker, link) = common::start_signer(&me, &url);
    common::sign_in(&core, &link).await;
    core.refresh_trust().await;

    let policy = Policy { min_rank: 5, network_rule: false };
    let note = |k: &Keys| EventBuilder::new(Kind::TextNote, "hello").finalize(k).unwrap();
    let shown = |k: &Keys| {
        let (core, e) = (core.clone(), note(k));
        async move { core.judge(&e, policy, None).await == Verdict::Show }
    };
    assert!(!shown(&known).await, "nobody has ranked them yet");

    // Said no in the app: nothing is signed or sent.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<nm_core::ConfirmRequest>();
    core.set_confirmer(tx);
    let answers = Arc::new(std::sync::Mutex::new(vec![true, true, true, false]));
    let say_yes = answers.clone();
    tokio::spawn(async move {
        while let Some(r) = rx.recv().await {
            let yes = say_yes.lock().unwrap().pop().unwrap_or(true);
            let _ = r.reply.send(yes);
        }
    });
    assert!(matches!(core.ask_trustr().await, Err(nm_core::CoreError::Cancelled)));
    assert!(requests(&seed).await.is_empty());
    let s = core.trustr_status().await;
    assert!(!s.working && !s.waiting && s.error.is_empty(), "{s:?}");

    // Yes: sent, and its progress is told.
    core.ask_trustr().await.unwrap();
    assert!(core.ask_trustr().await.is_err(), "one at a time");
    let first = next_request(&seed, &[]).await;
    assert_eq!(first.pubkey, me.public_key());
    say(&seed, &trustr, &first, "info", "Interpreter nostr-3 DOS 1: 273 actors, 128 events fetched").await;
    until(&core, "progress", |s| s.step == "Reading follows from 273 people").await;

    // Forgeries don't count: another key, and a stranger's request that
    // took the same name (stored in the same place on the relay).
    let forger = Keys::generate();
    answer(&seed, &forger, &first, &[(unknown.public_key(), "1.0")]).await;
    let theirs = EventBuilder::new(Kind::from(KIND_REQUEST), "")
        .tag(Tag::identifier(first.tags.identifier().unwrap()))
        .finalize(&forger)
        .unwrap();
    answer(&seed, &trustr, &theirs, &[(unknown.public_key(), "1.0")]).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    // The real one is newer.
    answer(&seed, &trustr, &first, &[(known.public_key(), "0.42"), (friend.public_key(), "0.05")]).await;
    say(&seed, &trustr, &first, "success", "Request 1234: Completed successfully (2 page(s), 2 rankings)").await;
    let s = until(&core, "the ranking", |s| s.on && !s.working).await;
    assert_eq!((s.people, s.stale, s.waiting, s.error.as_str()), (2, false, false, ""));
    let card = core.trust_card(&known.public_key()).await;
    assert_eq!((card.rank, card.source), (42, TRUSTR));
    assert_eq!(core.trust_card(&friend.public_key()).await.source, LOCAL, "your own network speaks for follows");
    assert!(shown(&known).await);
    assert!(!shown(&unknown).await, "the forgeries changed nothing");

    // A refresh that fails keeps the ranking.
    core.ask_trustr().await.unwrap();
    let second = next_request(&seed, &[first.id]).await;
    assert_ne!(first.tags.identifier(), second.tags.identifier(), "each request has its own name");
    say(&seed, &trustr, &second, "error", "out of memory").await;
    let s = until(&core, "the failure", |s| !s.error.is_empty()).await;
    assert!(s.error.contains("out of memory") && s.on && !s.waiting, "{s:?}");
    assert!(shown(&known).await);

    // Nor does one that TrustR calls done with most people not scored.
    core.ask_trustr().await.unwrap();
    let third = next_request(&seed, &[first.id, second.id]).await;
    let stalled = "Calculator iteration: DOS 1: 2 converged, 90 calculating, avg rank 0.0000";
    say(&seed, &trustr, &third, "info", stalled).await;
    answer(&seed, &trustr, &third, &[(unknown.public_key(), "0.05")]).await;
    say(&seed, &trustr, &third, "success", "Request 1234: Completed successfully (1 page(s), 1 rankings)").await;
    let s = until(&core, "the short ranking", |s| s.error.contains("stopped before")).await;
    assert!(s.on && s.people == 2 && !s.waiting, "{s:?}");
    assert!(shown(&known).await && !shown(&unknown).await);

    // Another account: not judged by yours, and yours is back afterwards.
    let (_bunker2, link2) = common::start_signer(&other, &url);
    common::sign_in(&core, &link2).await;
    core.refresh_trust().await;
    assert!(!core.trustr_status().await.on);
    assert!(!shown(&known).await);
    core.switch_account(&me.public_key()).await.unwrap();
    until(&core, "back on your account", |s| s.on).await;
    assert!(shown(&known).await);

    // Turned off: forgotten here.
    core.stop_trustr().await.unwrap();
    assert_eq!(core.trustr_status().await, Status::default());
    assert!(!shown(&known).await);
    core.refresh_trust().await;
    assert!(!core.trustr_status().await.on, "and not back from the store");
    core.shutdown().await;
}

/// Refreshing by itself: only once allowed and due, without Nevermore's own
/// question, not again right after a failure, and with a request another
/// device sent instead of a second one.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn refreshes_by_itself_when_due() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let (me, trustr, known) = (Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&url).await;
    let folder = |n: &str| {
        let dir = std::env::temp_dir().join(format!("nm-trustr-auto-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    };
    let core = start(&folder("a"), &url, Keyring::in_memory(), &trustr).await;
    // A "day" of two seconds: a week is fourteen.
    let short = Service { day: 2, ..service(&trustr, &url) };
    core.set_trustr_service(short.clone());
    let (bunker, link) = common::start_signer(&me, &url);
    common::sign_in(&core, &link).await;
    core.refresh_trust().await;
    // Nevermore's question, if it's ever asked, is counted.
    let asked = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<nm_core::ConfirmRequest>();
    core.set_confirmer(tx);
    let count = asked.clone();
    tokio::spawn(async move {
        while let Some(r) = rx.recv().await {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let _ = r.reply.send(true);
        }
    });
    let done = "Request 1: Completed successfully (1 page(s), 1 rankings)";

    core.ask_trustr().await.unwrap();
    let first = next_request(&seed, &[]).await;
    answer(&seed, &trustr, &first, &[(known.public_key(), "0.5")]).await;
    say(&seed, &trustr, &first, "success", done).await;
    let made = until(&core, "the first ranking", |s| s.on && !s.working).await.at;

    // Old enough, but nobody allowed it.
    tokio::time::sleep(Duration::from_secs(15)).await;
    core.tick_trustr().await;
    assert_eq!(requests(&seed).await.len(), 1);

    // Allowed, and due: sent without a question.
    core.set_trustr_auto(Some(7)).await.unwrap();
    let second = next_request(&seed, &[first.id]).await;
    let s = core.trustr_status().await;
    assert!(s.auto && s.every_days == 7 && s.on, "{s:?}");
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1, "only the first, by hand");
    let log = core.safety_report().await.signatures;
    assert!(log.iter().any(|l| l.summary.starts_with("automatic refresh")), "{log:?}");

    // It fails: the old ranking stays, and it isn't tried again at once.
    say(&seed, &trustr, &second, "error", "busy").await;
    until(&core, "the failure", |s| s.error.contains("busy")).await;
    core.set_trustr_service(Service { day: 60, ..short.clone() });
    core.tick_trustr().await;
    assert_eq!(requests(&seed).await.len(), 2);
    assert!(core.trustr_status().await.on);

    // Another device, due as well, finds a request sent after that failure
    // and waits for its result instead of sending its own.
    core.set_trustr_auto(None).await.unwrap();
    // Requests are dated in whole seconds, and the newest is the one used.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    core.ask_trustr().await.unwrap();
    let third = next_request(&seed, &[first.id, second.id]).await;
    let phone = start(&folder("b"), &url, Keyring::in_memory(), &trustr).await;
    // Two signers for one key would both answer; this device has signed all it will.
    drop(bunker);
    let (_bunker2, link2) = common::start_signer(&me, &url);
    common::sign_in(&phone, &link2).await;
    phone.refresh_trust().await;
    phone.set_trustr_auto(Some(7)).await.unwrap();
    until(&phone, "the other device's request", |s| s.working).await;
    answer(&seed, &trustr, &third, &[(known.public_key(), "0.7")]).await;
    say(&seed, &trustr, &third, "success", done).await;
    let s = until(&phone, "its ranking", |s| s.on && !s.working).await;
    assert!(s.at > made && s.next > s.at, "{s:?}");
    assert_eq!(phone.trust_card(&known.public_key()).await.rank, 70);
    until(&core, "the same here", |s| s.at > made && !s.working).await;
    assert_eq!(requests(&seed).await.len(), 3, "nothing was sent twice");

    // Turned off: the schedule goes with it.
    phone.stop_trustr().await.unwrap();
    assert_eq!(phone.trustr_status().await, Status::default());
    core.shutdown().await;
    phone.shutdown().await;
}

/// TrustR takes minutes: closing Nevermore meanwhile loses nothing, and
/// nothing is signed twice.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_request_outlives_a_restart() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let (me, trustr, known) = (Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&url).await;
    let dir = std::env::temp_dir().join(format!("nm-trustr-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let core = start(&dir, &url, Keyring::in_memory(), &trustr).await;
    let (_bunker, link) = common::start_signer(&me, &url);
    common::sign_in(&core, &link).await;
    core.ask_trustr().await.unwrap();
    let request = next_request(&seed, &[]).await;
    // Starting the session over: the wait is called off, and picked up from
    // what was saved.
    core.switch_account(&me.public_key()).await.unwrap();
    // Finished while nobody was looking, and its notes are gone.
    answer(&seed, &trustr, &request, &[(known.public_key(), "0.9")]).await;
    let s = until(&core, "the ranking after all", |s| s.on).await;
    assert_eq!(s.people, 1);
    assert_eq!(requests(&seed).await.len(), 1, "asked once");

    // Nobody answers: it says so, and there's nothing left to wait for.
    core.set_trustr_service(Service { pickup: Duration::from_secs(3), ..service(&trustr, &url) });
    core.ask_trustr().await.unwrap();
    let s = until(&core, "no answer", |s| !s.error.is_empty()).await;
    assert!(s.error.contains("didn't pick up") && s.on && !s.waiting, "{s:?}");
    core.shutdown().await;
}

/// Everyone ranked alike, five hundred a page.
async fn answer_many(relay: &Client, k: &Keys, request: &Event, who: &[PublicKey]) {
    let name = request.tags.identifier().unwrap().to_string();
    let pages: Vec<&[PublicKey]> = who.chunks(500).collect();
    let names: Vec<String> =
        (0..pages.len()).map(|i| if i == 0 { name.clone() } else { format!("{name}:{}", i + 1) }).collect();
    for (i, page) in pages.iter().enumerate() {
        let mut tags = vec![
            Tag::event(request.id),
            Tag::identifier(&names[i]),
            Tag::parse(["v", &format!("total:{}", who.len())]).unwrap(),
            Tag::parse(["v", &format!("page:{}", i + 1), &serde_json::to_string(&names).unwrap()]).unwrap(),
        ];
        tags.extend(page.iter().map(|p| Tag::parse(["p", &p.to_hex(), "0.5"]).unwrap()));
        let e = EventBuilder::new(Kind::from(KIND_RESULT), "").tags(tags).finalize(k).unwrap();
        let sent = relay.send_event(&e).await.unwrap();
        assert!(!sent.success.is_empty(), "{:?}", sent.failed);
    }
}

/// A refresh can be called off, or come back suspiciously small, without
/// losing the ranking; and the schedule survives turning TrustR off and on,
/// and wakes with the app.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_ranking_and_its_schedule_survive() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let (me, trustr) = (Keys::generate(), Keys::generate());
    let people: Vec<PublicKey> = (0..120).map(|_| Keys::generate().public_key()).collect();
    let seed = common::client(&url).await;
    let dir = std::env::temp_dir().join(format!("nm-trustr-survive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let core = start(&dir, &url, Keyring::in_memory(), &trustr).await;
    let (_bunker, link) = common::start_signer(&me, &url);
    common::sign_in(&core, &link).await;
    core.refresh_trust().await;
    let mut known: Vec<EventId> = vec![];
    // Worded in a way that says nothing about how far it got.
    let done = "Request 1: Completed successfully";

    core.ask_trustr().await.unwrap();
    let r = next_request(&seed, &known).await;
    known.push(r.id);
    answer_many(&seed, &trustr, &r, &people).await;
    say(&seed, &trustr, &r, "success", done).await;
    until(&core, "the ranking", |s| s.on && s.people == 120 && !s.working).await;

    // Called off: nothing to wait for, and a late result changes nothing.
    core.ask_trustr().await.unwrap();
    let r = next_request(&seed, &known).await;
    known.push(r.id);
    core.cancel_trustr().await.unwrap();
    let s = core.trustr_status().await;
    assert!(s.on && s.people == 120 && !s.working && !s.waiting && s.error.is_empty(), "{s:?}");
    answer_many(&seed, &trustr, &r, &people[..110]).await;
    say(&seed, &trustr, &r, "success", done).await;
    core.check_trustr().await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(core.trustr_status().await.people, 120);

    // "Done", with a fraction of the people: refused.
    core.ask_trustr().await.unwrap();
    let r = next_request(&seed, &known).await;
    known.push(r.id);
    answer_many(&seed, &trustr, &r, &people[..40]).await;
    say(&seed, &trustr, &r, "success", done).await;
    let s = until(&core, "the small ranking", |s| !s.error.is_empty()).await;
    assert!(s.error.contains("only 40 people") && s.people == 120 && !s.waiting, "{s:?}");

    // Still the old one after starting over.
    core.switch_account(&me.public_key()).await.unwrap();
    until(&core, "the ranking from the store", |s| s.on && s.people == 120).await;

    // Off and on again in one session: the smaller one is fine now, and the
    // schedule runs without a restart.
    core.stop_trustr().await.unwrap();
    core.ask_trustr().await.unwrap();
    let r = next_request(&seed, &known).await;
    known.push(r.id);
    answer_many(&seed, &trustr, &r, &people[..40]).await;
    say(&seed, &trustr, &r, "success", done).await;
    until(&core, "the new ranking", |s| s.on && s.people == 40 && !s.working).await;
    core.set_trustr_auto(Some(7)).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(requests(&seed).await.len(), known.len(), "not due yet");

    // It falls due while the app is off the screen, and goes out on return.
    core.set_away(true);
    core.set_trustr_service(Service { day: 1, ..service(&trustr, &url) });
    tokio::time::sleep(Duration::from_secs(8)).await;
    core.tick_trustr().await;
    assert_eq!(requests(&seed).await.len(), known.len(), "nothing while away");
    core.set_away(false);
    let r = next_request(&seed, &known).await;
    core.set_trustr_service(service(&trustr, &url));

    // Called off, the schedule stays but doesn't start again at once.
    until(&core, "the refresh", |s| s.working).await;
    core.cancel_trustr().await.unwrap();
    core.tick_trustr().await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let s = core.trustr_status().await;
    assert!(s.auto && s.on && s.people == 40 && !s.working && !s.waiting, "{s:?}");
    known.push(r.id);
    assert_eq!(requests(&seed).await.len(), known.len());
    core.shutdown().await;
}

/// Turned off while the saved ranking is still being read (just after
/// opening Nevermore or switching accounts): it doesn't come back.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn turned_off_while_loading_stays_off() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let (me, trustr) = (Keys::generate(), Keys::generate());
    let people: Vec<PublicKey> = (0..3000).map(|_| Keys::generate().public_key()).collect();
    let seed = common::client(&url).await;
    let dir = std::env::temp_dir().join(format!("nm-trustr-off-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let core = start(&dir, &url, Keyring::in_memory(), &trustr).await;
    let (_bunker, link) = common::start_signer(&me, &url);
    common::sign_in(&core, &link).await;
    let mut known: Vec<EventId> = vec![];
    for wait in [0, 2, 5, 10, 15, 20, 30, 40, 60, 80] {
        core.ask_trustr().await.unwrap();
        let r = next_request(&seed, &known).await;
        known.push(r.id);
        answer_many(&seed, &trustr, &r, &people).await;
        say(&seed, &trustr, &r, "success", "Request 1: Completed successfully").await;
        until(&core, "the ranking", |s| s.on && !s.working).await;
        core.switch_account(&me.public_key()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(wait)).await;
        core.stop_trustr().await.unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert!(!core.trustr_status().await.on, "back after {wait} ms");
    }
    core.shutdown().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// The ranking is there as soon as Nevermore opens: it doesn't wait for
/// relays, which may be slow or not there at all.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_saved_ranking_needs_no_relays() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let (me, known, trustr) = (Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&url).await;
    let dir = std::env::temp_dir().join(format!("nm-trustr-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let keyring = Keyring::in_memory();
    let (_bunker, link) = common::start_signer(&me, &url);
    let core = start(&dir, &url, keyring.clone(), &trustr).await;
    common::sign_in(&core, &link).await;
    core.ask_trustr().await.unwrap();
    let request = next_request(&seed, &[]).await;
    answer(&seed, &trustr, &request, &[(known.public_key(), "0.9")]).await;
    say(&seed, &trustr, &request, "success", "Request 1: Completed successfully").await;
    until(&core, "the ranking", |s| s.on && !s.working).await;
    core.shutdown().await;
    drop(core);

    // Takes connections and never says a word.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let nowhere = format!("ws://{}", silent.local_addr().unwrap());
    let core = start(&dir, &nowhere, keyring, &trustr).await;
    let opened = std::time::Instant::now();
    core.restore_session().await.unwrap();
    until(&core, "the ranking at once", |s| s.on && s.people == 1).await;
    assert!(opened.elapsed() < Duration::from_secs(4), "{:?}", opened.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn the_picture_follows_the_ranking() {
    use nm_core::constellation::Ring;
    let relay = common::start_relay();
    let url = relay.url.clone();
    let [me, a, b, c, far, trustr] = std::array::from_fn(|_| Keys::generate());
    let seed = common::client(&url).await;
    let follow = |who: &[&Keys]| {
        EventBuilder::new(Kind::ContactList, "").tags(who.iter().map(|k| Tag::public_key(k.public_key())))
    };
    let named = |n: &str| EventBuilder::new(Kind::Metadata, format!(r#"{{"name":"{n}"}}"#));
    for e in [
        follow(&[&a, &b]).finalize(&me).unwrap(),
        follow(&[&c, &b]).finalize(&a).unwrap(),
        // A stranger's list says nothing about who you know.
        follow(&[&c]).finalize(&far).unwrap(),
        named("Corvin").finalize(&c).unwrap(),
        named("Corvina").finalize(&trustr).unwrap(),
    ] {
        seed.send_event(&e).await.unwrap();
    }
    let dir = std::env::temp_dir().join(format!("nm-trustr-sky-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (_bunker, link) = common::start_signer(&me, &url);
    let core = start(&dir, &url, Keyring::in_memory(), &trustr).await;
    assert!(core.constellation(None).await.is_none(), "nobody is signed in");
    common::sign_in(&core, &link).await;
    // The lists are still arriving.
    for _ in 0..40 {
        core.refresh_trust().await;
        if core.constellation(None).await.is_some_and(|s| s.follows_of_follows > 0) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let sky = core.constellation(None).await.unwrap();
    assert_eq!((sky.follows, sky.follows_of_follows, sky.further, sky.ranked_at), (2, 1, 0, None));
    let s = core.standing(&c.public_key()).await.unwrap();
    assert_eq!((s.ring, s.followed_by), (Some(Ring::FollowOfFollow), vec![a.public_key()]));
    let s = core.standing(&b.public_key()).await.unwrap();
    assert_eq!((s.ring, s.score, s.followed_by), (Some(Ring::Follow), None, vec![a.public_key()]), "not you yourself");
    assert_eq!(core.standing(&far.public_key()).await.unwrap().ring, None);

    core.ask_trustr().await.unwrap();
    let request = next_request(&seed, &[]).await;
    answer(&seed, &trustr, &request, &[(c.public_key(), "0.9"), (far.public_key(), "0.2")]).await;
    say(&seed, &trustr, &request, "success", "Request 1: Completed successfully").await;
    until(&core, "the ranking", |s| s.on && !s.working).await;
    let sky = core.constellation(None).await.unwrap();
    assert_eq!((sky.follows, sky.follows_of_follows, sky.further), (2, 1, 1));
    assert!(sky.ranked_at.is_some());
    let s = core.standing(&far.public_key()).await.unwrap();
    assert_eq!((s.ring, s.score), (Some(Ring::Further), Some(20)));

    // By name, only people in your web.
    core.ensure_profiles(&[c.public_key(), trustr.public_key()]).await;
    let found: Vec<PublicKey> = core.find_in_web("corv", 6).await.iter().map(|p| p.pubkey).collect();
    assert_eq!(found, [c.public_key()]);

    // What a refresh changes, once there is one to compare.
    assert!(core.web_changes().await.is_none(), "the first ranking");
    // Rankings are told apart by when they were made, in seconds.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    core.ask_trustr().await.unwrap();
    let second = next_request(&seed, &[request.id]).await;
    answer(&seed, &trustr, &second, &[(c.public_key(), "0.6"), (b.public_key(), "0.8")]).await;
    say(&seed, &trustr, &second, "success", "Request 1: Completed successfully").await;
    until(&core, "the second ranking", |s| s.at > sky.ranked_at.unwrap() && !s.working).await;
    let check = |got: nm_core::changes::Changes| {
        assert!(got.now > got.before);
        assert_eq!(got.newcomers, [(b.public_key(), 80)]);
        assert_eq!(got.gone, [(far.public_key(), 20)]);
        assert_eq!(got.movers, [(c.public_key(), 90, 60)]);
    };
    check(core.web_changes().await.unwrap());
    core.switch_account(&me.public_key()).await.unwrap();
    until(&core, "the ranking from the store", |s| s.on).await;
    check(core.web_changes().await.unwrap());

    core.stop_trustr().await.unwrap();
    assert!(core.web_changes().await.is_none());
    assert_eq!(core.constellation(None).await.unwrap().further, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_column_of_people_beyond_your_follows() {
    use nm_core::{CoreError, FeedKind, FeedSpec};
    let relay = common::start_relay();
    let url = relay.url.clone();
    // You follow `friend`, who follows `near` and muted `bad`. TrustR ranks
    // them all, and `far`; nobody ranked `noise`.
    let [me, friend, near, far, bad, noise, trustr] = std::array::from_fn(|_| Keys::generate());
    let seed = common::client(&url).await;
    let list = |kind: Kind, who: &[&Keys]| {
        EventBuilder::new(kind, "").tags(who.iter().map(|k| Tag::public_key(k.public_key())))
    };
    let mut events = vec![
        list(Kind::ContactList, &[&friend]).finalize(&me).unwrap(),
        list(Kind::ContactList, &[&near]).finalize(&friend).unwrap(),
        list(Kind::MuteList, &[&bad]).finalize(&friend).unwrap(),
    ];
    for (k, name) in [(&friend, "friend"), (&near, "near"), (&far, "far"), (&bad, "bad"), (&noise, "noise")] {
        events.push(EventBuilder::new(Kind::TextNote, name).finalize(k).unwrap());
        events.push(
            EventBuilder::new(Kind::TextNote, format!("{name} #rust")).tag(Tag::hashtag("rust")).finalize(k).unwrap(),
        );
    }
    for e in &events {
        seed.send_event(e).await.unwrap();
    }
    let dir = std::env::temp_dir().join(format!("nm-trustr-column-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (_bunker, link) = common::start_signer(&me, &url);
    let core = start(&dir, &url, Keyring::in_memory(), &trustr).await;
    common::sign_in(&core, &link).await;
    for _ in 0..40 {
        core.refresh_trust().await;
        if core.standing(&bad.public_key()).await.unwrap().flagged_by == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    let column = |extra: &str| {
        let json = format!(r#"{{"title":"New voices","sources":[{{"kinds":[1],"authors":["$trustr"]{extra}}}]}}"#);
        FeedKind::Spec(Box::new(FeedSpec::from_json(&json).unwrap()))
    };
    assert!(matches!(core.open_feed(column("")).await, Err(CoreError::NoRanking)), "TrustR is off");

    core.ask_trustr().await.unwrap();
    let request = next_request(&seed, &[]).await;
    let ranked = [(&friend, "1"), (&near, "0.9"), (&far, "0.5"), (&bad, "0.8")].map(|(k, r)| (k.public_key(), r));
    answer(&seed, &trustr, &request, &ranked).await;
    say(&seed, &trustr, &request, "success", "Request 1: Completed successfully").await;
    until(&core, "the ranking", |s| s.on && !s.working).await;

    for (extra, expect) in [
        ("", vec!["far", "far #rust", "near", "near #rust"]),
        // Everyone is asked; only ranked people are kept.
        (r##","tags":{"t":["rust"]}"##, vec!["far #rust", "near #rust"]),
    ] {
        let feed = core.open_feed(column(extra)).await.unwrap();
        let mut got: Vec<String> = Vec::new();
        for _ in 0..40 {
            got = core.feed_page(&feed, None, 50).await.into_iter().map(|e| e.content).collect();
            got.sort();
            if got.len() >= expect.len() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        assert_eq!(got, expect);
        // The same for a note that arrives while it's open.
        for (k, fits) in [(&near, true), (&noise, false), (&bad, false), (&friend, false)] {
            let e = EventBuilder::new(Kind::TextNote, "live #rust").tag(Tag::hashtag("rust")).finalize(k).unwrap();
            assert_eq!(feed.matches(&e), fits);
        }
        core.close_feed(&feed).await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What an app holds of a column.
#[derive(Clone)]
struct Shown(Arc<std::sync::Mutex<nm_view::state::Rows>>);

impl nm_view::column::Sink for Shown {
    fn send(&self, batch: Vec<nm_view::column::Update>) -> bool {
        let mut rows = self.0.lock().unwrap();
        batch.into_iter().for_each(|u| rows.apply(u));
        true
    }
}

impl Shown {
    async fn until(&self, what: &str, status: &str, texts: &[&str]) {
        let mut last = (String::new(), Vec::new());
        for _ in 0..100 {
            {
                let rows = self.0.lock().unwrap();
                let mut now: Vec<String> = rows.rows().iter().map(|r| r.text.clone()).collect();
                now.sort();
                last = (rows.status.clone(), now);
            }
            if last.0.starts_with(status) && last.1 == texts {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("{what}: {last:?}");
    }
}

/// Opened while TrustR is off, a column says so, fills by itself once there's
/// a ranking, changes with the next one, and says so again when it's off.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn an_open_column_follows_the_ranking() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let [me, one, two, trustr] = std::array::from_fn(|_| Keys::generate());
    let seed = common::client(&url).await;
    for (k, name) in [(&one, "one"), (&two, "two")] {
        seed.send_event(&EventBuilder::new(Kind::TextNote, name).finalize(k).unwrap()).await.unwrap();
    }
    let dir = std::env::temp_dir().join(format!("nm-trustr-follows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (_bunker, link) = common::start_signer(&me, &url);
    let core = start(&dir, &url, Keyring::in_memory(), &trustr).await;
    common::sign_in(&core, &link).await;
    core.refresh_trust().await;

    let spec = nm_core::FeedSpec::from_json(r#"{"title":"New","sources":[{"kinds":[1],"authors":["$trustr"]}]}"#);
    let kind = nm_core::FeedKind::Spec(Box::new(spec.unwrap()));
    let shown = Shown(Arc::new(std::sync::Mutex::new(nm_view::state::Rows::new(false))));
    let (_older, older_rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(nm_view::column::feed(core.clone(), kind, None, shown.clone(), older_rx));
    shown.until("off", "TrustR is off", &[]).await;

    let mut known = Vec::new();
    for (who, texts) in [(vec![&one], vec!["one"]), (vec![&two], vec!["two"])] {
        core.ask_trustr().await.unwrap();
        let request = next_request(&seed, &known).await;
        known.push(request.id);
        let ranked: Vec<_> = who.iter().map(|k| (k.public_key(), "0.9")).collect();
        answer(&seed, &trustr, &request, &ranked).await;
        say(&seed, &trustr, &request, "success", "Request 1: Completed successfully").await;
        shown.until("ranked", "", &texts).await;
        until(&core, "done", |s| !s.working).await;
        // Rankings are told apart by when they were made, in seconds.
        tokio::time::sleep(Duration::from_millis(1100)).await;
    }
    core.stop_trustr().await.unwrap();
    shown.until("off again", "TrustR is off", &[]).await;
    core.shutdown().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// Someone else's rankings: listed once each, only whole ones from TrustR's
/// key; notes in the ranking's order; and nobody's trust changes.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_published_ranking_fills_a_column_and_nothing_else() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let [me, author, trustr, forger, a, b] = std::array::from_fn(|_| Keys::generate());
    let seed = common::client(&url).await;
    let mut notes = Vec::new();
    for (k, text, at) in [(&a, "first", 1_000), (&b, "second", 3_000), (&a, "third", 2_000)] {
        let at = Timestamp::now() - Duration::from_secs(at);
        let e = EventBuilder::new(Kind::TextNote, text).custom_created_at(at).finalize(k).unwrap();
        seed.send_event(&e).await.unwrap();
        notes.push(e);
    }
    let ask = |d: &str, title: &str, at: u64| {
        EventBuilder::new(Kind::from(KIND_REQUEST), "")
            .custom_created_at(Timestamp::now() - Duration::from_secs(at))
            .tags([
                Tag::identifier(d),
                Tag::public_key(trustr.public_key()),
                Tag::parse(["option", "context", title]).unwrap(),
            ])
            .finalize(&author)
            .unwrap()
    };
    let (people, empty, forged) = (ask("p1", "People", 50), ask("p2", "People", 10), ask("f", "Forged", 5));
    let (topic, broken) = (ask("t", "Topic", 30), ask("x", "Broken", 20));
    for e in [&people, &empty, &forged, &topic, &broken] {
        seed.send_event(e).await.unwrap();
    }
    answer(&seed, &trustr, &people, &[(b.public_key(), "0.4"), (a.public_key(), "0.9")]).await;
    answer(&seed, &forger, &forged, &[(a.public_key(), "1")]).await;
    // Topic results: rows of notes, two a page, and only a total.
    let page = |request: &Event, d: &str, total: &str, rows: &[(&Event, &str)]| {
        let mut tags = vec![
            Tag::identifier(d),
            Tag::event(request.id),
            Tag::parse(["total", total]).unwrap(),
            Tag::parse(["page-size", "2"]).unwrap(),
        ];
        tags.extend(rows.iter().map(|(n, s)| Tag::parse(["e", &n.id.to_hex(), s, "1"]).unwrap()));
        EventBuilder::new(Kind::from(KIND_RESULT), "").tags(tags).finalize(&trustr).unwrap()
    };
    for e in [
        page(&topic, "t", "3", &[(&notes[2], "1.0"), (&notes[0], "0.9")]),
        page(&topic, "t:2", "3", &[(&notes[1], "0.2")]),
        page(&broken, "x", "3", &[(&notes[0], "1.0"), (&notes[1], "0.5")]),
    ] {
        seed.send_event(&e).await.unwrap();
    }

    let dir = std::env::temp_dir().join(format!("nm-published-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let core = start(&dir, &url, Keyring::in_memory(), &trustr).await;
    let (_bunker, link) = common::start_signer(&me, &url);
    common::sign_in(&core, &link).await;
    core.refresh_trust().await;

    let list = core.published_rankings().await.unwrap();
    let found = |t: &str| list.iter().find(|l| l.title == t);
    assert!(found("Forged").is_none(), "another key signed it");
    let listed = found("People").expect("the newest try has no result: the one before it counts");
    assert_eq!((listed.request, listed.size, listed.notes, listed.author), (people.id, 2, false, author.public_key()));
    assert_eq!(found("Topic").map(|l| (l.size, l.notes)), Some((3, true)));

    let spec = |id: &EventId, sort| nm_core::FeedSpec {
        title: "Ranked".into(),
        sources: vec![nm_core::feedspec::Query {
            kinds: vec![1],
            authors: vec![nm_core::published::variable(id)],
            ..Default::default()
        }],
        sort,
        ..Default::default()
    };
    use nm_core::feedspec::Sort;
    let by_people = spec(&people.id, Sort::Recent);
    let sources = core.spec_filters(&me.public_key(), &by_people).await.unwrap();
    let authors = sources[0].filter.authors.clone().unwrap();
    assert_eq!(authors.len(), 2);
    assert!(authors.contains(&a.public_key()) && authors.contains(&b.public_key()));

    let by_notes = spec(&topic.id, Sort::Top);
    let sources = core.spec_filters(&me.public_key(), &by_notes).await.unwrap();
    assert_eq!(sources[0].filter.ids.as_ref().map(|i| i.len()), Some(3));
    let places = core.arrange(&by_notes, &notes).await;
    let mut order: Vec<&Event> = notes.iter().collect();
    order.sort_by_key(|e| std::cmp::Reverse(places[&e.id]));
    assert_eq!(order.iter().map(|e| e.content.as_str()).collect::<Vec<_>>(), ["third", "first", "second"]);

    let broken = core.spec_filters(&me.public_key(), &spec(&broken.id, Sort::Top)).await;
    assert!(matches!(broken, Err(nm_core::CoreError::RankingGone)), "a page is missing");
    assert!(
        !core.published_rankings().await.unwrap().iter().any(|l| l.title == "Broken"),
        "and it's not offered again"
    );

    // It says nothing about who you trust, and nothing was asked of TrustR.
    assert_eq!(core.score(&a.public_key()).await.rank, core.score(&Keys::generate().public_key()).await.rank);
    assert!(core.trustr_ranking_at(&me.public_key()).await.is_none());
    assert_eq!(requests(&seed).await.len(), 5);

    // Kept: still there once the relay is gone.
    drop(relay);
    assert!(core.spec_filters(&me.public_key(), &by_people).await.is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}
