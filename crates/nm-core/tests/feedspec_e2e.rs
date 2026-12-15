//! Custom columns end to end on a local relay: `$contacts`, a follow-set
//! variable (spells 2), a pinned-relay source, and post-filters.

mod common;

use std::time::Duration;

use nm_core::feedspec::{FeedSpec, PostFilters, Query, Replies, Variable, presets};
use nm_core::{Config, Core, FeedKind, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn custom_columns_resolve_variables_and_filter() {
    let relay = common::start_relay();
    let url = relay.url.clone();
    let me = Keys::generate();
    let friend = Keys::generate();
    let curated = Keys::generate();
    let stranger = Keys::generate();

    let seeder = common::client(&url).await;
    let send = |e: Event| {
        let s = seeder.clone();
        async move { s.send_event(&e).await.unwrap() }
    };
    send(EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(friend.public_key())).finalize(&me).unwrap())
        .await;
    for k in [&friend, &curated, &stranger] {
        send(EventBuilder::new(Kind::RelayList, "").tag(Tag::parse(["r", url.as_str()]).unwrap()).finalize(k).unwrap())
            .await;
    }
    // My friend's follow set "rustaceans" contains `curated`.
    send(
        EventBuilder::new(Kind::FollowSet, "")
            .tag(Tag::identifier("rustaceans"))
            .tag(Tag::public_key(curated.public_key()))
            .finalize(&friend)
            .unwrap(),
    )
    .await;
    send(EventBuilder::new(Kind::TextNote, "friend: relay news").finalize(&friend).unwrap()).await;
    send(EventBuilder::new(Kind::TextNote, "friend: free airdrop").finalize(&friend).unwrap()).await;
    send(
        EventBuilder::new(Kind::TextNote, "friend: replying")
            .tag(Tag::parse(["e", &"a".repeat(64), "", "root"]).unwrap())
            .finalize(&friend)
            .unwrap(),
    )
    .await;
    send(EventBuilder::new(Kind::TextNote, "curated: borrow checker").finalize(&curated).unwrap()).await;
    send(EventBuilder::new(Kind::TextNote, "stranger: hello").finalize(&stranger).unwrap()).await;

    let (_bunker, link) = common::start_signer(&me, &url);
    let dir = std::env::temp_dir().join(format!("nm-feedspec-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir.clone() }, relays: vec![url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;

    // 1. Follows (+ me), no replies, no "airdrop".
    let mut spec = presets::notes();
    spec.filters.exclude_words = vec!["airdrop".into()];
    let feed = core.open_feed(FeedKind::Spec(Box::new(spec.clone()))).await.unwrap();
    let page = wait_for(&core, &feed, |p| p.iter().any(|e| e.content == "friend: relay news")).await;
    let texts: Vec<&str> = page.iter().map(|e| e.content.as_str()).collect();
    assert!(texts.contains(&"friend: relay news"), "{texts:?}");
    assert!(
        !texts.iter().any(|t| t.contains("airdrop") || t.contains("replying") || t.starts_with("stranger")),
        "{texts:?}"
    );
    core.close_feed(&feed).await;

    // 2. Everyone in my friend's follow set, via a variable; the source pins
    //    the relay.
    let set = Coordinate::new(Kind::FollowSet, friend.public_key()).identifier("rustaceans");
    let mut list = presets::list(&set);
    list.sources[0].relays = vec![url.to_string()];
    assert_eq!(
        list.variables[0],
        Variable {
            name: "$list".into(),
            extract: "p".into(),
            filter: Query {
                kinds: vec![30000],
                authors: vec![friend.public_key().to_hex()],
                tags: [("d".to_string(), vec!["rustaceans".to_string()])].into_iter().collect(),
                ..Default::default()
            },
        }
    );
    let feed = core.open_feed(FeedKind::Spec(Box::new(list))).await.unwrap();
    let page = wait_for(&core, &feed, |p| p.iter().any(|e| e.content == "curated: borrow checker")).await;
    assert!(page.iter().all(|e| e.pubkey == curated.public_key()), "only the set's members");
    core.close_feed(&feed).await;

    // 3. Only replies, from anyone the relay has (no authors at all).
    let replies = FeedSpec {
        title: "Replies".into(),
        sources: vec![Query { kinds: vec![1], ..Default::default() }],
        filters: PostFilters { replies: Replies::Only, ..Default::default() },
        ..Default::default()
    };
    let feed = core.open_feed(FeedKind::Spec(Box::new(replies))).await.unwrap();
    let page = wait_for(&core, &feed, |p| !p.is_empty()).await;
    assert!(
        page.iter().all(|e| e.content == "friend: replying"),
        "{:?}",
        page.iter().map(|e| &e.content).collect::<Vec<_>>()
    );

    core.close_feed(&feed).await;

    // 4. Decks are saved per account; share a column, import it back, unshare.
    let mut decks = core.decks().await;
    let mut col = nm_core::decks::Column::custom(presets::hashtag("rust"));
    col.title = "Rust".into();
    let col_id = col.id.clone();
    decks.decks[0].columns.push(col);
    core.save_decks(decks).await.unwrap();
    assert_eq!(core.decks().await.decks[0].columns.len(), 5);
    let naddr = core.share_column(&col_id).await.unwrap();
    assert!(naddr.starts_with("naddr1"));
    let shared_d = core.decks().await.column(&col_id).unwrap().shared.clone().unwrap();
    let imported = core.import_column(&naddr).await.unwrap();
    assert_eq!(imported.spec.sources, presets::hashtag("rust").sources);
    assert_eq!(imported.origin.author, me.public_key().to_hex());
    assert!(!imported.origin.keep_in_sync);
    let listed = core.shared_columns(None).await;
    assert!(
        listed.iter().any(|l| l.title == "Rust" && l.naddr.starts_with("naddr1")),
        "my own shared column is listed"
    );
    // Importing by event id still follows the column's address.
    let by_id = nostr_sdk::prelude::Nip19Event::new(checker_id(&url, &me.public_key()).await).to_bech32().unwrap();
    let again = core.import_column(&by_id).await.unwrap();
    assert!(again.origin.address.starts_with("30777:"), "{}", again.origin.address);
    // Sharing again updates the same address.
    assert_eq!(core.share_column(&col_id).await.unwrap().len(), naddr.len());
    assert_eq!(core.decks().await.column(&col_id).unwrap().shared.as_deref(), Some(shared_d.as_str()));

    // A copy kept in sync with its author takes later versions by itself,
    // except one that adds a relay: that waits until you accept it.
    let mut decks = core.decks().await;
    let mut copy = nm_core::decks::Column::custom(imported.spec.clone());
    copy.origin = Some(nm_core::decks::Origin { keep_in_sync: true, ..imported.origin.clone() });
    let copy_id = copy.id.clone();
    decks.decks[0].columns.push(copy);
    core.save_decks(decks).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let mut decks = core.decks().await;
    let original = decks.column_mut(&col_id).unwrap();
    original.title = "Rust, renamed".into();
    original.spec.as_mut().unwrap().title = "Rust, renamed".into();
    core.save_decks(decks).await.unwrap();
    core.share_column(&col_id).await.unwrap();
    assert_eq!(core.sync_imported_columns().await, 1, "a harmless update is taken");
    assert_eq!(core.decks().await.column(&copy_id).unwrap().title, "Rust, renamed");
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let mut decks = core.decks().await;
    let original = decks.column_mut(&col_id).unwrap();
    original.title = "Rust, elsewhere".into();
    original.spec.as_mut().unwrap().title = "Rust, elsewhere".into();
    original.spec.as_mut().unwrap().sources[0].relays = vec!["wss://relay.elsewhere.example".into()];
    core.save_decks(decks).await.unwrap();
    core.share_column(&col_id).await.unwrap();
    assert_eq!(core.sync_imported_columns().await, 1, "noted, not applied");
    let held = core.decks().await.column(&copy_id).unwrap().clone();
    assert_eq!(held.title, "Rust, renamed", "still the version you had");
    assert_eq!(held.origin.as_ref().unwrap().held, vec!["wss://relay.elsewhere.example".to_string()]);
    assert_eq!(core.sync_imported_columns().await, 0, "and it keeps waiting");
    assert!(core.accept_column_update(&copy_id).await);
    let taken = core.decks().await.column(&copy_id).unwrap().clone();
    assert_eq!(taken.title, "Rust, elsewhere");
    assert_eq!(taken.spec.as_ref().unwrap().sources[0].relays, vec!["wss://relay.elsewhere.example".to_string()]);
    assert!(taken.origin.as_ref().unwrap().held.is_empty());
    core.unshare_column(&shared_d).await.unwrap();
    let checker = common::client(&url).await;
    let deletions = checker
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::EventDeletion))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    assert!(
        deletions
            .iter()
            .any(|e| e.tags.iter().any(|t| t.kind() == "a" && t.content().is_some_and(|c| c.ends_with(&shared_d))))
    );

    core.shutdown().await;
}

async fn checker_id(url: &str, me: &PublicKey) -> EventId {
    let c = common::client(url).await;
    let found = c
        .fetch_events(Filter::new().author(*me).kind(Kind::from(30777)))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    found.iter().max_by_key(|e| e.created_at).unwrap().id
}

async fn wait_for(core: &Core, feed: &nm_core::Feed, done: impl Fn(&[Event]) -> bool) -> Vec<Event> {
    for _ in 0..60 {
        let page = core.feed_page(feed, None, 50).await;
        if done(&page) {
            return page;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    core.feed_page(feed, None, 50).await
}

/// A column with a semantic filter keeps on-topic notes only. Needs the
/// model files: NEVERMORE_MODEL_DIR (skipped without).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn semantic_column() {
    let Some(model) = std::env::var_os("NEVERMORE_MODEL_DIR") else { return };
    let relay = common::start_relay();
    let (me, friend) = (Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    for t in [
        "Finally understood lifetimes, the borrow checker was right all along",
        "Sunset over the lake tonight, gorgeous",
        "cargo clippy caught a real bug in my async code today",
        "Sourdough attempt number four",
    ] {
        seed.send_event(&EventBuilder::new(Kind::TextNote, t).finalize(&friend).unwrap()).await.unwrap();
    }
    let dir = std::env::temp_dir().join(format!("nm-semantic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // The model, as if downloaded before.
    let mdir = dir.join("models").join("potion-base-8M-bf8b056");
    std::fs::create_dir_all(&mdir).unwrap();
    for f in ["config.json", "tokenizer.json", "model.safetensors"] {
        std::fs::copy(std::path::Path::new(&model).join(f), mdir.join(f)).unwrap();
    }
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;

    let form = nm_core::colform::ColumnForm {
        title: "Rust".into(),
        sources: vec![nm_core::colform::SourceForm {
            kinds: vec![1],
            who: "people".into(),
            people: friend.public_key().to_bech32().unwrap(),
            ..Default::default()
        }],
        about: "Rust programming: the borrow checker, cargo, async".into(),
        ..Default::default()
    };
    let spec = form.to_spec(None).unwrap();
    assert!(spec.ai.is_some());
    assert_eq!(nm_core::colform::ColumnForm::from_spec(&spec).about, form.about, "round trip");
    let feed = core.open_feed(FeedKind::Spec(Box::new(spec))).await.unwrap();
    let page = wait_for(&core, &feed, |p| p.len() >= 2).await;
    let texts: Vec<&str> = page.iter().map(|e| e.content.as_str()).collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(texts.iter().all(|t| t.contains("borrow") || t.contains("cargo")), "{texts:?}");
    core.shutdown().await;
}

/// The model downloads once, matches its pinned hashes and loads.
/// Downloads ~30 MB: only with NEVERMORE_TEST_DOWNLOAD=1.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "downloads the model; run with --ignored"]
async fn semantic_model_downloads() {
    if std::env::var_os("NEVERMORE_TEST_DOWNLOAD").is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("nm-model-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir.clone() }, relays: vec![], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    assert!(core.embedder().await.is_none());
    let m = core.ensure_embedder().await.expect("downloaded and verified");
    assert_eq!(m.dim(), 256);
    core.shutdown().await;
    // Tampering is noticed: a changed model isn't used.
    let other = dir.with_extension("tampered");
    let mdir = other.join("models").join("potion-base-8M-bf8b056");
    std::fs::create_dir_all(&mdir).unwrap();
    for f in ["config.json", "tokenizer.json", "model.safetensors"] {
        std::fs::copy(dir.join("models").join("potion-base-8M-bf8b056").join(f), mdir.join(f)).unwrap();
    }
    std::fs::write(mdir.join("config.json"), b"{}").unwrap();
    let config = Config { paths: Paths { data: other.clone() }, relays: vec![], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    assert!(core.embedder().await.is_none(), "a changed file isn't loaded");
    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&other).ok();
}

/// A relay a column reads from that sends mostly floods (the same long post
/// from many keys) is dropped for the session; your own relay isn't, even
/// when it carries the same floods.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn flooding_relays_are_dropped_but_yours_stay() {
    let own = common::start_relay();
    let noisy = common::start_relay();
    let me = Keys::generate();
    let flood = "Buy the amazing token today, it will go up a hundred times by friday, do not miss out on this!";
    for relay in [&own, &noisy] {
        let seed = common::client(&relay.url).await;
        for i in 0..30 {
            let k = Keys::generate();
            let text = if i % 5 == 0 { format!("an ordinary note number {i}") } else { flood.to_string() };
            seed.send_event(&EventBuilder::new(Kind::TextNote, text).finalize(&k).unwrap()).await.unwrap();
        }
    }
    let dir = std::env::temp_dir().join(format!("nm-noisy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![own.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &own.url);
    common::sign_in(&core, &link).await;

    let column = |url: &str| -> FeedSpec {
        serde_json::from_value(serde_json::json!({
            "title": "Everyone", "sources": [{ "kinds": [1], "relays": [url] }],
        }))
        .unwrap()
    };
    let _own_feed = core.open_feed(FeedKind::Spec(Box::new(column(own.url.as_str())))).await;
    let _noisy_feed = core.open_feed(FeedKind::Spec(Box::new(column(noisy.url.as_str())))).await;
    let mut dropped = Vec::new();
    for _ in 0..60 {
        dropped = core.noisy_relays().await;
        if !dropped.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let urls: Vec<&str> = dropped.iter().map(|(u, _)| u.trim_end_matches('/')).collect();
    assert_eq!(urls, vec![noisy.url.as_str().trim_end_matches('/')], "{dropped:?}");
    assert!(!core.relay_is_usable(&RelayUrl::parse(&noisy.url).unwrap()).await, "refused for the session");
    core.forgive_relay(noisy.url.as_str()).await;
    assert!(core.noisy_relays().await.is_empty());
    assert!(core.relay_is_usable(&RelayUrl::parse(&noisy.url).unwrap()).await, "usable again");
    core.shutdown().await;
}
