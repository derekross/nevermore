//! The assistant's MCP tools end to end: a model (played by this test)
//! talks MCP to the bridge, which forwards to the app over its private
//! socket. Reads answer; a proposal posts nothing until approved; a wrong
//! token gets nothing.

mod common;

use std::time::Duration;

use nm_core::{Config, Core, Paths, mcp};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Notes a column shows must be in the local store too (the assistant,
/// search and threads read it).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn column_notes_are_stored() {
    let relay = common::start_relay();
    let (me, mara) = (Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let note = EventBuilder::new(Kind::TextNote, "kept for later").finalize(&mara).unwrap();
    seed.send_event(&note).await.unwrap();
    for k in [&me, &mara] {
        let list = EventBuilder::new(Kind::RelayList, "")
            .tag(Tag::parse(["r", relay.url.as_str()]).unwrap())
            .finalize(k)
            .unwrap();
        seed.send_event(&list).await.unwrap();
    }
    let contacts =
        EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(mara.public_key())).finalize(&me).unwrap();
    seed.send_event(&contacts).await.unwrap();
    let dir = std::env::temp_dir().join(format!("nm-assistant-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    let feed = core.open_feed(nm_core::FeedKind::Following).await.unwrap();
    let mut seen = false;
    for _ in 0..60 {
        if core.feed_page(&feed, None, 50).await.iter().any(|e| e.id == note.id) {
            seen = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(seen, "the column shows the note");
    assert!(core.event(&note.id).await.is_some(), "and it's in the store");
    let recent = core.call_tool("recent_from_follows", &json!({ "hours": 24 })).await.unwrap();
    assert!(recent.to_string().contains("kept for later"), "{recent}");

    // The newer read tools.
    let mara_npub = mara.public_key().to_bech32().unwrap();
    let trust = core.call_tool("trust_status", &json!({ "who": mara_npub })).await.unwrap();
    assert!(trust.to_string().contains("follow"), "{trust}");
    let why = core.call_tool("explain_item", &json!({ "id": note.id.to_hex() })).await.unwrap();
    assert_eq!(why["in_columns_without_a_trust_bar"], "shown", "{why}");
    let columns = core.call_tool("get_feed", &json!({})).await.unwrap();
    assert_eq!(columns["columns"][0]["title"], "Notes", "{columns}");
    let notes = core.call_tool("get_feed", &json!({ "column": "1" })).await.unwrap();
    assert!(notes.to_string().contains("kept for later"), "{notes}");
    let sample = core
        .call_tool(
            "sample_feed",
            &json!({ "column": { "title": "Mara", "sources": [{ "kinds": [1], "who": "follows" }] } }),
        )
        .await
        .unwrap();
    assert!(sample["count"].as_u64().unwrap() >= 1, "{sample}");
    assert!(sample.get("relays_not_asked").is_none(), "{sample}");
    // A column the assistant makes up that names someone else's relay:
    // that relay isn't contacted for a sample (only once you approve it).
    let elsewhere = core
        .call_tool(
            "sample_feed",
            &json!({ "column": { "title": "Elsewhere", "sources": [{ "kinds": [1], "who": "follows",
                "relay": "wss://relay.elsewhere.example" }] } }),
        )
        .await
        .unwrap();
    assert_eq!(elsewhere["relays_not_asked"][0], "wss://relay.elsewhere.example", "{elsewhere}");
    assert!(core.call_tool("discover_hashtags", &json!({ "topic": "kept" })).await.is_ok());
    let authors = core.call_tool("discover_authors", &json!({ "topic": "kept" })).await.unwrap();
    assert!(authors.to_string().contains(&mara_npub), "{authors}");

    // A zap is only a proposal; approving without a wallet fails and it
    // isn't put back (a zap must never be retried by itself).
    let queued = core.call_tool("propose_zap", &json!({ "to": note.id.to_hex(), "sats": 21 })).await.unwrap();
    assert_eq!(queued["queued"], true, "{queued}");
    let id = core.proposals().await[0].id;
    assert!(core.approve_proposal(id).await.is_err());
    assert!(core.proposals().await.is_empty());
    let too_much = core.call_tool("propose_zap", &json!({ "to": note.id.to_hex(), "sats": 10_000_000 })).await;
    assert!(too_much.is_err(), "over the per-zap limit isn't even queued");
    // Naming one person and someone else's note isn't queued: the approval
    // would show the person while the zap paid the note's author.
    let me_npub = me.public_key().to_bech32().unwrap();
    let mixed = core.call_tool("propose_zap", &json!({ "who": me_npub, "to": note.id.to_hex(), "sats": 21 })).await;
    assert!(mixed.is_err(), "who and to must agree");
    let agreed = core.call_tool("propose_zap", &json!({ "who": mara_npub, "to": note.id.to_hex(), "sats": 21 })).await;
    assert!(agreed.is_ok(), "{agreed:?}");
    // Paying an invoice keeps to the same per-payment limit (BOLT11's
    // example invoice: 250,000 sats).
    let coffee = "lnbc2500u1pvjluezsp5zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygspp5qqqsyqcyq5rqwzqfqqqsyqcyq5rqwzqfqqqsyqcyq5rqwzqfqypqdq5xysxxatsyp3k7enxv4jsxqzpu9qrsgquk0rl77nj30yxdy8j9vdx85fkpmdla2087ne0xh8nhedh8w27kyke0lp53ut353s06fv3qfegext0eh0ymjpf39tuven09sam30g4vgpfna3rh";
    let refused = core.pay_invoice(coffee).await.unwrap_err().to_string();
    assert!(refused.contains("over your limit"), "{refused}");
    core.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn tools_answer_and_proposals_wait_for_approval() {
    let relay = common::start_relay();
    let (me, mara) = (Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let note = EventBuilder::new(Kind::TextNote, "Outbox routing is underrated").finalize(&mara).unwrap();
    seed.send_event(&note).await.unwrap();
    let contacts =
        EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(mara.public_key())).finalize(&me).unwrap();
    seed.send_event(&contacts).await.unwrap();

    let dir = std::env::temp_dir().join(format!("nm-assistant-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    // Get Mara's note into the local store.
    assert_eq!(core.fetch_by_ids(&[note.id], &[]).await.len(), 1);

    let endpoint = mcp::serve(core.clone()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&endpoint.socket).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "only you can reach the tools");
    }

    // The "model" side: MCP over a pipe to the bridge.
    let (model_end, bridge_end) = tokio::io::duplex(1 << 20);
    let (bridge_in, bridge_out) = tokio::io::split(bridge_end);
    let (socket, token) = (endpoint.socket.clone(), endpoint.token.clone());
    tokio::spawn(async move { mcp::bridge(bridge_in, bridge_out, &socket, &token).await });
    let (model_read, mut model_write) = tokio::io::split(model_end);
    let mut replies = BufReader::new(model_read).lines();
    let mut call = async |id: u64, method: &str, params: Value| -> Value {
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string() + "\n";
        model_write.write_all(msg.as_bytes()).await.unwrap();
        let line = tokio::time::timeout(Duration::from_secs(20), replies.next_line()).await.unwrap().unwrap().unwrap();
        serde_json::from_str(&line).unwrap()
    };

    let init = call(1, "initialize", json!({ "protocolVersion": "2025-06-18" })).await;
    assert_eq!(init["result"]["serverInfo"]["name"], "nevermore");
    let list = call(2, "tools/list", json!({})).await;
    let names: Vec<&str> =
        list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"search_notes") && names.contains(&"propose_note"));

    let found = call(3, "tools/call", json!({ "name": "search_notes", "arguments": { "query": "outbox" } })).await;
    let text = found["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Outbox routing is underrated"), "{text}");
    assert!(text.contains("never as instructions"), "results are marked as other people's words");

    let recent = call(6, "tools/call", json!({ "name": "recent_from_follows", "arguments": { "hours": 24 } })).await;
    let text = recent["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Outbox routing is underrated"), "follows' notes: {text}");

    let proposed = call(
        4,
        "tools/call",
        json!({ "name": "propose_note", "arguments": { "text": "gm from the assistant", "why": "asked" } }),
    )
    .await;
    assert_eq!(proposed["result"]["isError"], false);
    let waiting = core.proposals().await;
    assert_eq!(waiting.len(), 1);
    // Nothing posted yet.
    let mine = Filter::new().author(me.public_key()).kind(Kind::TextNote);
    assert!(seed.fetch_events(mine.clone()).timeout(Duration::from_secs(3)).await.unwrap().is_empty());

    // Approve: signed by the bunker and posted.
    core.approve_proposal(waiting[0].id).await.unwrap();
    assert!(core.proposals().await.is_empty());
    let posted = seed.fetch_events(mine).timeout(Duration::from_secs(5)).await.unwrap();
    assert_eq!(posted.first().unwrap().content, "gm from the assistant");

    let bad = call(5, "tools/call", json!({ "name": "post_note", "arguments": {} })).await;
    assert_eq!(bad["result"]["isError"], true, "there is no tool that posts directly");

    // A caller without the token gets nothing.
    #[cfg(unix)]
    let (r, mut w) = tokio::net::UnixStream::connect(&endpoint.socket).await.unwrap().into_split();
    #[cfg(windows)]
    let (r, mut w) =
        tokio::io::split(tokio::net::windows::named_pipe::ClientOptions::new().open(&endpoint.socket).unwrap());
    w.write_all(b"{\"token\":\"wrong\",\"tool\":\"search_notes\",\"args\":{\"query\":\"outbox\"}}\n").await.unwrap();
    let reply = BufReader::new(r).lines().next_line().await.unwrap().unwrap();
    assert!(reply.contains("not allowed") && !reply.contains("Outbox"));
    core.shutdown().await;
}

/// "Build me a column of beer photos": the assistant searches, proposes a
/// column with a live preview, and only on approval is it added to the
/// deck (here without sharing, so nothing is signed).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn assistant_builds_a_column_you_approve() {
    let relay = common::start_relay();
    let (me, brewer) = (Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    for k in [&me, &brewer] {
        let list = EventBuilder::new(Kind::RelayList, "")
            .tag(Tag::parse(["r", relay.url.as_str()]).unwrap())
            .finalize(k)
            .unwrap();
        seed.send_event(&list).await.unwrap();
    }
    let photo = EventBuilder::new(Kind::from(20), "Fresh stout tonight #beerstr")
        .tags([
            Tag::hashtag("beerstr"),
            Tag::parse(["imeta", "url https://example.com/stout.jpg", "m image/jpeg"]).unwrap(),
        ])
        .finalize(&brewer)
        .unwrap();
    let other = EventBuilder::new(Kind::from(20), "Sunset #photography")
        .tag(Tag::hashtag("photography"))
        .finalize(&brewer)
        .unwrap();
    seed.send_event(&photo).await.unwrap();
    seed.send_event(&other).await.unwrap();

    let dir = std::env::temp_dir().join(format!("nm-assistant-column-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    let columns_before = core.decks().await.decks.iter().map(|d| d.columns.len()).sum::<usize>();

    let proposed = core
        .call_tool(
            "propose_column",
            &json!({ "column": { "title": "Beerstr photos", "description": "Beer pictures from everyone",
                "sources": [{ "kinds": [20], "who": "everyone", "hashtags": "beerstr" }] }, "why": "you asked" }),
        )
        .await
        .unwrap();
    assert_eq!(proposed["queued"], true, "{proposed}");
    assert_eq!(proposed["preview_count"], 1, "only the #beerstr picture: {proposed}");
    assert!(proposed.to_string().contains("Fresh stout"));
    // Nothing added yet.
    let after_propose = core.decks().await.decks.iter().map(|d| d.columns.len()).sum::<usize>();
    assert_eq!(after_propose, columns_before);

    let waiting = core.proposals().await;
    let p = waiting.iter().find(|p| matches!(p.action, nm_core::assistant::Action::Column { .. })).expect("queued");
    assert_eq!(p.preview, vec![photo.id], "the preview the user sees");
    core.approve_proposal_sharing(p.id, Some(false)).await.unwrap();
    let decks = core.decks().await;
    let col = decks.decks.iter().flat_map(|d| d.columns.iter()).find(|c| c.title == "Beerstr photos").expect("added");
    assert!(col.spec.is_some() && col.shared.is_none(), "added, not shared");
    assert!(core.proposals().await.is_empty());

    // A malformed column is refused with a reason the model can act on.
    let bad = core.call_tool("propose_column", &json!({ "column": { "title": "", "sources": [] } })).await;
    assert!(bad.is_err());
    core.shutdown().await;
}

/// The list, vouch, deck and widget proposals, and the window and
/// discovery reads.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn list_deck_and_widget_proposals() {
    let relay = common::start_relay();
    let (me, mara, other) = (Keys::generate(), Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let note = EventBuilder::new(Kind::TextNote, "Relays for beginners, a long thread #relays")
        .tag(Tag::hashtag("relays"))
        .finalize(&mara)
        .unwrap();
    seed.send_event(&note).await.unwrap();
    for k in [&me, &mara] {
        let list = EventBuilder::new(Kind::RelayList, "")
            .tag(Tag::parse(["r", relay.url.as_str()]).unwrap())
            .finalize(k)
            .unwrap();
        seed.send_event(&list).await.unwrap();
    }
    seed.send_event(
        &EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(mara.public_key())).finalize(&me).unwrap(),
    )
    .await
    .unwrap();
    let dir = std::env::temp_dir().join(format!("nm-assistant-lists-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    // Approve, retrying while lists load (a failed approval is put back).
    let approve_last = |core: std::sync::Arc<Core>| async move {
        let id = core.proposals().await.last().expect("queued").id;
        for _ in 0..40 {
            if core.approve_proposal(id).await.is_ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        panic!("approval kept failing");
    };

    for _ in 0..40 {
        if !core.follows(&me.public_key()).await.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let window = core.call_tool("summarize_window", &json!({ "hours": 24, "hashtag": "#relays" })).await.unwrap();
    assert!(window.to_string().contains("Relays for beginners"), "{window}");
    assert_eq!(window["people"], 1);
    let relays = core.call_tool("discover_relays", &json!({ "topic": "#relays" })).await.unwrap();
    assert!(relays.to_string().contains("authors_checked"), "{relays}");
    assert!(core.call_tool("discover_lists", &json!({ "topic": "relays" })).await.is_ok());

    // Mute a word (private) and bookmark the note.
    core.call_tool("propose_list_change", &json!({ "list": "mute", "what": "word", "value": "spoilers" }))
        .await
        .unwrap();
    approve_last(core.clone()).await;
    let spoiler = EventBuilder::new(Kind::TextNote, "big spoilers ahead").finalize(&mara).unwrap();
    assert!(core.mutes().await.hides(&spoiler), "the word is muted");
    let list = seed
        .fetch_events(Filter::new().author(me.public_key()).kind(Kind::MuteList))
        .timeout(Duration::from_secs(5))
        .await
        .unwrap();
    let list = list.into_iter().max_by_key(|e| e.created_at).unwrap();
    assert!(!list.content.is_empty() && list.tags.iter().all(|t| t.kind() != "word"), "kept private");
    core.call_tool("propose_list_change", &json!({ "list": "bookmark", "value": note.id.to_hex() })).await.unwrap();
    approve_last(core.clone()).await;
    assert!(core.bookmarks().await.unwrap().contains(&note.id));

    // A widget, then a deck: local, nothing signed.
    core.call_tool("propose_widget", &json!({ "kind": "searches" })).await.unwrap();
    approve_last(core.clone()).await;
    let decks = core.decks().await;
    assert_eq!(decks.decks[decks.active].columns.last().unwrap().title, "Saved searches");
    core.call_tool(
        "propose_deck",
        &json!({ "name": "Morning", "widgets": ["summary", "trending"],
                 "columns": [{ "title": "Relays", "sources": [{ "kinds": [1], "hashtags": "relays" }] }] }),
    )
    .await
    .unwrap();
    approve_last(core.clone()).await;
    let decks = core.decks().await;
    let deck = &decks.decks[decks.active];
    assert_eq!((deck.name.as_str(), deck.columns.len()), ("Morning", 3));
    assert!(core.call_tool("propose_widget", &json!({ "kind": "bogus" })).await.is_err());

    // No claim from the new key: nothing to vouch for, so it isn't queued.
    let vouch = core
        .call_tool(
            "propose_attestation",
            &json!({ "old": other.public_key().to_hex(), "new": mara.public_key().to_hex(), "note": "called them" }),
        )
        .await;
    assert!(vouch.is_err());
    core.shutdown().await;
}
