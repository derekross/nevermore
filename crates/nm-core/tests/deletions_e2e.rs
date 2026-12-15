//! Deletions (NIP-09) through a real signer and relay: deleting your own
//! note, a deleted note not coming back, someone else's deletion found by
//! looking up the notes shown, and a stranger unable to delete anything.

mod common;

use std::time::Duration;

use nm_core::pow::MiningJob;
use nm_core::{Config, Core, Paths, PostExtras, PowChoice};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn deleting_and_seeing_deletions() {
    let relay = common::start_relay();
    let (me, bob, mallory) = (Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let dir = std::env::temp_dir().join(format!("nm-deletions-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    let on_relay = |filter: Filter| {
        let seed = seed.clone();
        async move {
            seed.fetch_events(filter).timeout(Duration::from_secs(5)).await.unwrap().into_iter().collect::<Vec<Event>>()
        }
    };

    // My note, then deleting it.
    core.post("this was a mistake", &[], &PostExtras::default(), PowChoice::Off, MiningJob::new()).await.unwrap();
    let mine = on_relay(Filter::new().author(me.public_key()).kind(Kind::TextNote)).await;
    let mine = mine.first().cloned().expect("posted");
    assert!(core.event(&mine.id).await.is_some());
    core.delete_own(&[mine.id]).await.unwrap();
    assert!(core.event(&mine.id).await.is_none(), "gone from the store at once");
    let deletion = on_relay(Filter::new().author(me.public_key()).kind(Kind::EventDeletion)).await;
    let deletion = deletion.first().cloned().expect("deletion published");
    let tags: Vec<Vec<String>> = deletion.tags.iter().map(|t| t.as_slice().to_vec()).collect();
    assert!(tags.contains(&vec!["e".into(), mine.id.to_hex()]), "{tags:?}");
    assert!(tags.contains(&vec!["k".into(), "1".into()]), "{tags:?}");
    assert!(tags.contains(&vec!["p".into(), me.public_key().to_hex()]), "{tags:?}");

    // A relay handing it back doesn't bring it back.
    let _ = seed.send_event(&mine).await;
    core.fetch_by_ids(&[mine.id], &[]).await;
    assert!(core.event(&mine.id).await.is_none(), "a deleted note stays deleted");

    // Someone else's note can't be deleted by me.
    let theirs = EventBuilder::new(Kind::TextNote, "bob's note").finalize(&bob).unwrap();
    seed.send_event(&theirs).await.unwrap();
    core.fetch_by_ids(&[theirs.id], &[]).await;
    assert!(core.event(&theirs.id).await.is_some());
    assert!(core.delete_own(&[theirs.id]).await.is_err());

    // A stranger's deletion of Bob's note is ignored...
    let forged = EventBuilder::new(Kind::EventDeletion, "").tags([Tag::event(theirs.id)]).finalize(&mallory).unwrap();
    seed.send_event(&forged).await.unwrap();
    core.look_up_deletions(vec![theirs.id], Vec::new(), None).await;
    assert!(core.event(&theirs.id).await.is_some(), "only the author can delete");

    // ...and Bob's own is found by looking up the note, and applied.
    let real = EventBuilder::new(Kind::EventDeletion, "").tags([Tag::event(theirs.id)]).finalize(&bob).unwrap();
    seed.send_event(&real).await.unwrap();
    core.look_up_deletions(vec![theirs.id], Vec::new(), None).await;
    assert!(core.event(&theirs.id).await.is_none(), "the author's deletion applies");
}
