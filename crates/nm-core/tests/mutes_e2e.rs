//! Mutes and reports on a local relay, through `nak bunker` (real NIP-44
//! encryption). The point: editing a mute list never loses entries, public or
//! private. Ignored by default: `cargo test -p nm-core -- --ignored`.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, MuteItem, Paths, ReportKind};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

async fn newest_mute_list(c: &Client, me: &PublicKey) -> Event {
    let found =
        c.fetch_events(Filter::new().author(*me).kind(Kind::MuteList)).timeout(Duration::from_secs(5)).await.unwrap();
    found.into_iter().max_by_key(|e| e.created_at).expect("a mute list on the relay")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn mute_edits_preserve_public_and_private_entries() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let (a, b) = (Keys::generate().public_key(), Keys::generate().public_key());

    // An existing list: `a` muted publicly, the word "spoiler" muted privately.
    let private_json = r#"[["word","spoiler"]]"#;
    let ciphertext = nip44::encrypt(me.secret_key(), &me.public_key(), private_json, nip44::Version::V2).unwrap();
    let existing = EventBuilder::new(Kind::MuteList, ciphertext.clone())
        .tag(Tag::public_key(a))
        .custom_created_at(Timestamp::now() - Duration::from_secs(60))
        .finalize(&me)
        .unwrap();
    let seeder = common::client(&relay.url).await;
    seeder.send_event(&existing).await.unwrap();
    // Bookmarks: one public note, one private note.
    let (pub_note, priv_note, new_note) = (
        EventId::from_hex(&"1".repeat(64)).unwrap(),
        EventId::from_hex(&"2".repeat(64)).unwrap(),
        EventId::from_hex(&"3".repeat(64)).unwrap(),
    );
    let bm_private = format!(r#"[["e","{}"]]"#, priv_note.to_hex());
    let bm_cipher = nip44::encrypt(me.secret_key(), &me.public_key(), &bm_private, nip44::Version::V2).unwrap();
    let bookmarks = EventBuilder::new(Kind::Bookmarks, bm_cipher)
        .tag(Tag::event(pub_note))
        .custom_created_at(Timestamp::now() - Duration::from_secs(60))
        .finalize(&me)
        .unwrap();
    seeder.send_event(&bookmarks).await.unwrap();

    let (_bunker, link) = common::start_signer(&me, &relay.url);
    let dir = std::env::temp_dir().join(format!("nm-mutes-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config =
        Config { paths: Paths { data: dir.clone() }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;
    tokio::time::sleep(Duration::from_secs(2)).await; // lists load in the background

    let mutes = core.mutes().await;
    assert!(mutes.people.contains(&a));
    assert!(mutes.words.contains(&"spoiler".to_string()), "private part was decrypted");

    // 1. Mute `b` publicly: `a` stays, and the private ciphertext is untouched.
    core.set_muted(MuteItem::Person(b), true, false).await.unwrap();
    let list = newest_mute_list(&seeder, &me.public_key()).await;
    let people: Vec<PublicKey> = list.tags.public_keys().collect();
    assert!(people.contains(&a) && people.contains(&b));
    assert_eq!(list.content, ciphertext, "private part unchanged byte-for-byte");

    // 2. Mute a word privately: both private words survive.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    core.set_muted(MuteItem::Word("airdrop".into()), true, true).await.unwrap();
    let list = newest_mute_list(&seeder, &me.public_key()).await;
    let plain = nip44::decrypt(me.secret_key(), &me.public_key(), &list.content).unwrap();
    assert!(plain.contains("spoiler") && plain.contains("airdrop"), "got {plain}");
    assert_eq!(list.tags.public_keys().count(), 2, "public part unchanged");

    // 3. Unmute `a`: only `a` goes.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    core.set_muted(MuteItem::Person(a), false, false).await.unwrap();
    let list = newest_mute_list(&seeder, &me.public_key()).await;
    let people: Vec<PublicKey> = list.tags.public_keys().collect();
    assert_eq!(people, vec![b]);
    let plain = nip44::decrypt(me.secret_key(), &me.public_key(), &list.content).unwrap();
    assert!(plain.contains("spoiler") && plain.contains("airdrop"));

    // 5. Bookmarks: a private bookmark keeps both existing entries.
    let marked = core.bookmarks().await.unwrap();
    assert!(marked.contains(&pub_note) && marked.contains(&priv_note), "existing bookmarks loaded");
    core.set_bookmarked(new_note, true, true).await.unwrap();
    let list = seeder
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::Bookmarks))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap()
        .into_iter()
        .max_by_key(|e| e.created_at)
        .unwrap();
    assert_eq!(list.tags.event_ids().collect::<Vec<_>>(), vec![pub_note], "public part untouched");
    let plain = nip44::decrypt(me.secret_key(), &me.public_key(), &list.content).unwrap();
    assert!(plain.contains(&priv_note.to_hex()) && plain.contains(&new_note.to_hex()));

    // 4. A report lands with NIP-56 tags.
    let report = core.report(&b, None, ReportKind::Spam, "bot").await.unwrap();
    assert_eq!(report.event.kind, Kind::Reporting);
    assert!(report.event.tags.iter().any(|t| t.as_slice() == ["p", &b.to_hex(), "spam"]));

    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
}
