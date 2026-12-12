//! Counts under a note: replies (NIP-10 and NIP-22), reposts, reactions
//! (one per person, "-" not counted), muted people left out, and your own
//! reaction known so it can be taken back.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn notes_show_what_happened_to_them() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let (mara, otto, ines, troll) = (Keys::generate(), Keys::generate(), Keys::generate(), Keys::generate());
    let note = EventBuilder::new(Kind::TextNote, "Moved my follow list today").finalize(&mara).unwrap();
    let e = |id: EventId| Tag::event(id);
    let p = Tag::public_key(mara.public_key());
    let mut events = vec![note.clone()];
    // Reactions: two people, one twice (counts once), a dislike, and a troll.
    for (who, what) in [(&otto, "🔥"), (&otto, "🔥"), (&ines, "+"), (&ines, "-"), (&troll, "🤡")] {
        events.push(EventBuilder::new(Kind::Reaction, what).tags([e(note.id), p.clone()]).finalize(who).unwrap());
    }
    events.push(EventBuilder::new(Kind::Repost, "").tags([e(note.id), p.clone()]).finalize(&otto).unwrap());
    // Replies: a NIP-10 kind 1, a NIP-22 comment, and a reply to a reply
    // (not direct, so not counted here).
    let reply = EventBuilder::new(Kind::TextNote, "Which relays?")
        .tags([Tag::parse(["e", &note.id.to_hex(), "", "root"]).unwrap(), p.clone()])
        .finalize(&ines)
        .unwrap();
    let comment = EventBuilder::new(Kind::Comment, "Nice")
        .tags([
            Tag::parse(["E", &note.id.to_hex(), "", &mara.public_key().to_hex()]).unwrap(),
            Tag::parse(["K", "1"]).unwrap(),
            Tag::parse(["P", &mara.public_key().to_hex()]).unwrap(),
            Tag::parse(["e", &note.id.to_hex(), "", &mara.public_key().to_hex()]).unwrap(),
            Tag::parse(["k", "1"]).unwrap(),
            p.clone(),
        ])
        .finalize(&otto)
        .unwrap();
    let deeper = EventBuilder::new(Kind::TextNote, "A few")
        .tags([
            Tag::parse(["e", &note.id.to_hex(), "", "root"]).unwrap(),
            Tag::parse(["e", &reply.id.to_hex(), "", "reply"]).unwrap(),
        ])
        .finalize(&mara)
        .unwrap();
    events.extend([reply, comment, deeper]);
    let c = common::client(&relay.url).await;
    for ev in &events {
        c.send_event(ev).await.unwrap();
    }

    let dir = std::env::temp_dir().join(format!("nm-engagement-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;

    core.fetch_by_ids(&[note.id], &[]).await;
    core.fetch_engagement(&[note.id]).await;
    let n = core.engagement(&[note.id]).await[&note.id].clone();
    assert_eq!(n.replies, 2, "the kind 1 reply and the comment; not the reply to a reply");
    assert_eq!(n.reposts, 1);
    assert_eq!(n.reactions, 3, "Otto once, Ines's like, the troll; not the dislike: {n:?}");
    assert!(n.top.iter().any(|t| t.0 == "🔥" && t.1 == 1), "Otto's two 🔥 count once: {:?}", n.top);
    assert!(n.top.iter().any(|t| t.0 == "❤️"), "a \"+\" shows as ❤️");
    assert!(n.mine.is_none());

    // Muting the troll takes their reaction out.
    core.set_muted(nm_core::MuteItem::Person(troll.public_key()), true, false).await.unwrap();
    let n = core.engagement(&[note.id]).await[&note.id].clone();
    assert_eq!(n.reactions, 2, "muted people don't count");

    // Your own reaction is known, and taking it back removes it.
    core.react(&note.id, "🤙").await.unwrap();
    let n = core.engagement(&[note.id]).await[&note.id].clone();
    let (face, mine) = n.mine.clone().expect("your reaction");
    assert_eq!(face, "🤙");
    assert_eq!(n.reactions, 3);
    core.unreact(&mine).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let n = core.engagement(&[note.id]).await[&note.id].clone();
    assert!(n.mine.is_none(), "taken back");
    assert_eq!(n.reactions, 2);
    core.shutdown().await;
}

/// Columns sorted by engagement rank busy notes above quiet ones, and a
/// minimum-zap filter leaves out notes nobody zapped.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn sorted_columns_rank_by_engagement() {
    let relay = common::start_relay();
    let (mara, otto, ines) = (Keys::generate(), Keys::generate(), Keys::generate());
    let busy = EventBuilder::new(Kind::TextNote, "Busy note").finalize(&mara).unwrap();
    let quiet = EventBuilder::new(Kind::TextNote, "Quiet note").finalize(&mara).unwrap();
    let mut events = vec![busy.clone(), quiet.clone()];
    for who in [&otto, &ines] {
        events.push(
            EventBuilder::new(Kind::Reaction, "+")
                .tags([Tag::event(busy.id), Tag::public_key(mara.public_key())])
                .finalize(who)
                .unwrap(),
        );
    }
    let c = common::client(&relay.url).await;
    for ev in &events {
        c.send_event(ev).await.unwrap();
    }
    let dir = std::env::temp_dir().join(format!("nm-arrange-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    core.fetch_by_ids(&[busy.id, quiet.id], &[]).await;
    core.fetch_engagement(&[busy.id, quiet.id]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    let mut spec = nm_core::FeedSpec { sort: nm_core::feedspec::Sort::Top, ..Default::default() };
    let repost = EventBuilder::new(Kind::Repost, "")
        .tags([Tag::event(busy.id), Tag::public_key(mara.public_key())])
        .finalize(&otto)
        .unwrap();
    let notes = [busy.clone(), quiet.clone(), repost.clone()];
    let ranks = core.arrange(&spec, &notes).await;
    assert!(ranks[&busy.id] > ranks[&quiet.id], "{ranks:?}");
    assert!(!ranks.contains_key(&repost.id), "a note shows once in a ranked column");

    spec.filters.min_zap_sats = 1;
    assert!(core.arrange(&spec, &notes).await.is_empty(), "nobody zapped either note");
}
