//! Typing `@ma` suggests Mara from the local store (muted people never),
//! and a note that mentions her carries a `p` tag so she's notified.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths, PowChoice};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn mentions_suggest_and_tag() {
    let relay = common::start_relay();
    let (me, mara, mark) = (Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    for (k, json) in [
        (&mara, r#"{"name":"mara","display_name":"Mara Quill","about":"relays"}"#),
        (&mark, r#"{"name":"Mark Tone","about":"music"}"#),
    ] {
        seed.send_event(&EventBuilder::new(Kind::Metadata, json).finalize(k).unwrap()).await.unwrap();
    }

    let dir = std::env::temp_dir().join(format!("nm-mentions-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;

    // Nothing stored yet and relays not allowed: no suggestions, no network.
    assert!(core.mention_candidates("ma", 6, false).await.is_empty());
    // Once their profiles are stored, they're suggested.
    core.ensure_profiles(&[mara.public_key(), mark.public_key()]).await;
    let found = core.mention_candidates("@ma", 6, false).await;
    let names: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Mara Quill", "Mark Tone"], "both start with ma");
    assert!(core.mention_candidates("relays", 6, false).await.is_empty(), "bios aren't matched");

    core.set_muted(nm_core::MuteItem::Person(mark.public_key()), true, false).await.unwrap();
    let found = core.mention_candidates("ma", 6, false).await;
    assert_eq!(found.len(), 1, "muted people aren't suggested");
    let uri = found[0].uri.clone();
    assert!(uri.starts_with("nostr:nprofile1"));

    let text = format!("Great chat with {uri} about relays");
    core.post_note(&text, PowChoice::Off, nm_core::pow::MiningJob::new()).await.unwrap();
    let mine = Filter::new().author(me.public_key()).kind(Kind::TextNote);
    let posted = seed.fetch_events(mine).timeout(Duration::from_secs(5)).await.unwrap();
    let note = posted.first().expect("posted");
    assert!(
        note.tags.iter().any(|t| t.kind() == "p" && t.content() == Some(mara.public_key().to_hex().as_str())),
        "mentioned people are tagged: {:?}",
        note.tags
    );
    core.shutdown().await;
}
