//! Column rules judged by a local LLM: a fake OpenAI-compatible server
//! answers like a model would; notes that don't fit leave the column.
//! Run with `cargo test -p nm-core --test classify_e2e -- --ignored` (needs nak).

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use nm_core::feedspec::{FeedSpec, Query};
use nm_core::{Config, Core, FeedKind, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A fake local model: "true" for posts that mention code, else "false".
async fn fake_model(calls: Arc<AtomicUsize>) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let calls = calls.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    let n = sock.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf);
                    let Some(head_end) = text.find("\r\n\r\n") else { continue };
                    let len = text[..head_end]
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if buf.len() >= head_end + 4 + len {
                        break;
                    }
                }
                calls.fetch_add(1, Ordering::SeqCst);
                let text = String::from_utf8_lossy(&buf).to_string();
                let body: serde_json::Value =
                    serde_json::from_str(&text[text.find("\r\n\r\n").unwrap() + 4..]).unwrap();
                let prompt =
                    body.pointer("/messages/1/content").and_then(|c| c.as_str()).unwrap_or_default().to_string();
                let verdicts: Vec<bool> = prompt
                    .split("<post ")
                    .skip(1)
                    .map(|p| p.split("</post").next().unwrap_or("").contains("code"))
                    .collect();
                let answer = serde_json::json!({"choices": [{"message": {"role": "assistant",
                    "content": format!("Here you go: {}", serde_json::to_string(&verdicts).unwrap())}}]});
                let out = answer.to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{out}",
                    out.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    port
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn a_local_model_rule_keeps_only_fitting_notes() {
    let relay = common::start_relay();
    let (me, mara) = (Keys::generate(), Keys::generate());
    let seed = common::client(&relay.url).await;
    let mut ids = Vec::new();
    for text in ["Pushed new code for the relay pool today", "lol this meme", "Reviewing code all afternoon"] {
        let e = EventBuilder::new(Kind::TextNote, text).tag(Tag::hashtag("ruletest")).finalize(&mara).unwrap();
        seed.send_event(&e).await.unwrap();
        ids.push(e.id);
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let port = fake_model(calls.clone()).await;
    let dir = std::env::temp_dir().join(format!("nm-classify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir }, relays: vec![relay.url.clone()], discovery_relays: vec![] };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    let (_bunker, link) = common::start_signer(&me, &relay.url);
    common::sign_in(&core, &link).await;
    let mut prefs = core.prefs().await;
    prefs.classifier_url = format!("http://127.0.0.1:{port}/v1");
    prefs.classifier_model = "fake".into();
    core.set_prefs(prefs).await.unwrap();

    let spec = FeedSpec {
        title: "Code talk".into(),
        sources: vec![Query {
            kinds: vec![1],
            tags: BTreeMap::from([("t".to_string(), vec!["ruletest".to_string()])]),
            ..Default::default()
        }],
        rule: Some("only posts about code".into()),
        ..Default::default()
    };
    let feed = core.open_feed(FeedKind::Spec(Box::new(spec))).await.unwrap();
    assert!(feed.wants_local_models());

    // Before verdicts, everything shows (nothing waits on the model).
    let mut shown = Vec::new();
    for _ in 0..40 {
        shown = core.feed_page(&feed, None, 50).await;
        if shown.len() == 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_eq!(shown.len(), 3, "unjudged notes show");

    // Then the meme leaves.
    let mut kept = Vec::new();
    for _ in 0..40 {
        kept = core.feed_page(&feed, None, 50).await.into_iter().map(|e| e.id).collect();
        if kept.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    kept.sort();
    let mut want = vec![ids[0], ids[2]];
    want.sort();
    assert_eq!(kept, want);
    // Notes can reach the model in more than one batch (the third may still be
    // unjudged, and shown, when the meme leaves): wait for the asks to settle.
    let mut asked = calls.load(Ordering::SeqCst);
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(600)).await;
        let now = calls.load(Ordering::SeqCst);
        if now == asked {
            break;
        }
        asked = now;
    }
    assert!(asked >= 1);
    // Verdicts are reused.
    let _ = core.feed_page(&feed, None, 50).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(calls.load(Ordering::SeqCst), asked, "no second ask for judged notes");
    core.shutdown().await;
}
