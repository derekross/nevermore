//! The composer's other kinds, through a real signer and relay: a note with
//! a content warning and a custom emoji, a poll (NIP-88) and a calendar
//! event (NIP-52).

mod common;

use std::time::Duration;

use nm_core::pow::MiningJob;
use nm_core::{Config, Core, EventDraft, Paths, PollDraft, PostExtras, PowChoice};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

fn tag<'a>(e: &'a Event, name: &str) -> Vec<&'a [String]> {
    e.tags.iter().map(|t| t.as_slice()).filter(|s| s.first().map(String::as_str) == Some(name)).collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn notes_polls_and_events_publish() {
    let relay = common::start_relay();
    let me = Keys::generate();
    let seed = common::client(&relay.url).await;
    let dir = std::env::temp_dir().join(format!("nm-compose-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    let fetch = |kind: u16| {
        let seed = seed.clone();
        let author = me.public_key();
        async move {
            seed.fetch_events(Filter::new().author(author).kind(Kind::from(kind)))
                .timeout(Duration::from_secs(5))
                .await
                .unwrap()
                .first()
                .cloned()
                .expect("published")
        }
    };

    // A note: the warning, and only the emoji that's actually used.
    let extras = PostExtras {
        content_warning: Some("spoilers".into()),
        emoji: vec![
            ("raven".into(), "https://example.com/raven.png".into()),
            ("unused".into(), "https://example.com/unused.png".into()),
        ],
    };
    core.post("The ending :raven:", &[], &extras, PowChoice::Off, MiningJob::new()).await.unwrap();
    let note = fetch(1).await;
    assert_eq!(tag(&note, "content-warning")[0][1], "spoilers");
    let emoji = tag(&note, "emoji");
    assert_eq!(emoji.len(), 1, "only used emoji are tagged: {emoji:?}");
    assert_eq!(emoji[0][1], "raven");

    // A poll: options, single choice, an end time.
    let poll = PollDraft {
        question: "Best time to meet?".into(),
        options: vec!["Friday".into(), " ".into(), "Saturday".into()],
        multiple: false,
        hours: Some(24),
        extras: PostExtras::default(),
    };
    core.create_poll(&poll).await.unwrap();
    let p = fetch(1068).await;
    assert_eq!(p.content, "Best time to meet?");
    let options: Vec<&str> = tag(&p, "option").iter().map(|o| o[2].as_str()).collect();
    assert_eq!(options, ["Friday", "Saturday"], "blank options are dropped");
    assert_eq!(tag(&p, "polltype")[0][1], "singlechoice");
    let ends: u64 = tag(&p, "endsAt")[0][1].parse().unwrap();
    assert!(ends > Timestamp::now().as_secs() + 23 * 3600);

    // A timed event, and an all-day one.
    let start = Timestamp::now().as_secs() + 86400;
    let timed = EventDraft {
        title: "Nostr meetup".into(),
        description: "Bring a laptop".into(),
        all_day: false,
        start: start.to_string(),
        end: (start + 7200).to_string(),
        tz: "America/New_York".into(),
        location: "The Raven Cafe".into(),
        ..Default::default()
    };
    core.create_calendar_event(&timed).await.unwrap();
    let ev = fetch(31923).await;
    assert_eq!(tag(&ev, "title")[0][1], "Nostr meetup");
    assert_eq!(tag(&ev, "start")[0][1], start.to_string());
    assert_eq!(tag(&ev, "start_tzid")[0][1], "America/New_York");
    assert_eq!(tag(&ev, "location")[0][1], "The Raven Cafe");
    assert!(!tag(&ev, "d").is_empty());

    let day = EventDraft {
        title: "Conference".into(),
        all_day: true,
        start: "2027-03-01".into(),
        end: "2027-03-02".into(),
        ..Default::default()
    };
    core.create_calendar_event(&day).await.unwrap();
    let d = fetch(31922).await;
    assert_eq!(tag(&d, "start")[0][1], "2027-03-01");
    // A backwards range is refused before anything is signed.
    let bad = EventDraft { end: "2027-02-01".into(), ..day };
    assert!(core.create_calendar_event(&bad).await.is_err());
    core.shutdown().await;
}
