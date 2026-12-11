//! Publish through the whole pipeline against a local relay: note with proof
//! of work, reply, reaction, repost. Checks what actually landed on the relay.
//! Ignored by default: `cargo test -p nm-core -- --ignored`.

mod common;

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
    assert!(n.tags.iter().any(|t| t.as_slice() == ["client", "Nevermore"]), "client tag");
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

    // Every signature is in the audit log.
    let log = core.store().audit_log(10).await.unwrap();
    assert_eq!(log.iter().filter(|e| e.outcome == "signed").count(), 4);

    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
}
