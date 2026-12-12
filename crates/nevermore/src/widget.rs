//! `Widget`: one widget column's data (people to follow, live now, your
//! week, trending, read later, summary).

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, kind, READ, NOTIFY = changed)]
        /// The widget's data, shaped by kind.
        #[qproperty(QString, data_json, cxx_name = "dataJson", READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        type Widget = super::WidgetRust;

        #[qsignal]
        fn changed(self: Pin<&mut Widget>);
        #[qinvokable]
        fn load(self: Pin<&mut Widget>, kind: &QString);
        /// Fetch again; for the summary, ask the assistant for a new one.
        #[qinvokable]
        fn refresh(self: Pin<&mut Widget>);
    }

    impl cxx_qt::Threading for Widget {}
    impl cxx_qt::Initialize for Widget {}
}

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::Core;
use nm_core::nostr_sdk::prelude::*;
use serde_json::{Value, json};

use crate::app;

#[derive(Default)]
pub struct WidgetRust {
    kind: QString,
    data_json: QString,
    busy: bool,
    error: QString,
}

const SUMMARY_QUESTION: &str = "Summarize what happened among the people I follow in the last 12 hours, for a \
quick morning read: the main topics and conversations, anything notable or surprising, and links (nostr: \
links) to the two or three notes most worth reading. Use recent_from_follows. Keep it under 200 words, as a \
few short paragraphs or bullets. Don't propose any actions.";

/// Who people are: name, picture, shape.
async fn people(core: &Arc<Core>, pks: &[PublicKey]) -> HashMap<PublicKey, (String, String, String)> {
    core.fetch_missing_profiles(pks.to_vec());
    core.profiles(pks)
        .await
        .iter()
        .map(|p| {
            let picture = Metadata::from_json(&p.content)
                .ok()
                .and_then(|m| m.picture)
                .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
                .unwrap_or_default();
            (
                p.pubkey,
                (nm_core::display_name(p).unwrap_or_default(), picture, nm_core::avatar_shape(p).unwrap_or_default()),
            )
        })
        .collect()
}

fn person(who: &HashMap<PublicKey, (String, String, String)>, pk: &PublicKey) -> Value {
    let w = who.get(pk).cloned().unwrap_or_default();
    let name = if w.0.is_empty() { crate::rows::short_npub(pk) } else { w.0 };
    json!({ "pubkey": pk.to_hex(), "name": name, "picture": w.1, "shape": w.2 })
}

fn snippet(e: &Event) -> String {
    let t: String = e.content.split_whitespace().collect::<Vec<_>>().join(" ");
    nm_core::decks::clip(&t, 160)
}

async fn compute(core: &Arc<Core>, kind: &str, fresh: bool) -> Result<Value, String> {
    match kind {
        "people" => {
            let s = core.suggest_people(12).await;
            let pks: Vec<PublicKey> = s.iter().filter_map(|x| PublicKey::from_hex(&x.pubkey).ok()).collect();
            let who = people(core, &pks).await;
            Ok(json!(
                s.iter()
                    .zip(&pks)
                    .map(|(x, pk)| {
                        let mut p = person(&who, pk);
                        p["followed_by"] = json!(x.followed_by);
                        p
                    })
                    .collect::<Vec<_>>()
            ))
        }
        "live" => {
            let l = core.live_now().await;
            let pks: Vec<PublicKey> = l.iter().filter_map(|x| PublicKey::from_hex(&x.host).ok()).collect();
            let who = people(core, &pks).await;
            Ok(json!(
                l.iter()
                    .zip(&pks)
                    .map(|(x, pk)| json!({
                        "address": x.address, "title": x.title, "image": x.image, "viewers": x.viewers,
                        "room": x.room, "host": person(&who, pk),
                    }))
                    .collect::<Vec<_>>()
            ))
        }
        "stats" => {
            let w = core.my_week().await;
            let best = match w.best.as_deref().and_then(|h| EventId::from_hex(h).ok()) {
                Some(id) => core.event(&id).await.map(|e| json!({ "id": e.id.to_hex(), "text": snippet(&e) })),
                None => None,
            };
            Ok(json!({
                "notes": w.notes, "replies": w.replies, "reactions": w.reactions, "reposts": w.reposts,
                "zaps": w.zaps, "sats": w.sats, "best": best,
            }))
        }
        "trending" => {
            let t = core.trending(24).await;
            let mut notes = Vec::new();
            let mut authors = Vec::new();
            let mut events = Vec::new();
            for (id, n) in &t.notes {
                if let Ok(id) = EventId::from_hex(id)
                    && let Some(e) = core.event(&id).await
                {
                    authors.push(e.pubkey);
                    events.push((e, *n));
                }
            }
            let who = people(core, &authors).await;
            for (e, n) in events {
                notes.push(
                    json!({ "id": e.id.to_hex(), "text": snippet(&e), "by": person(&who, &e.pubkey), "count": n }),
                );
            }
            Ok(json!({ "hashtags": t.hashtags, "notes": notes }))
        }
        "readlater" => {
            let list = core.read_later().await;
            let pks: Vec<PublicKey> = list.iter().map(|e| e.pubkey).collect();
            let who = people(core, &pks).await;
            Ok(json!(list
                .iter()
                .map(|e| {
                    let t = |n: &str| e.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap_or("").to_string();
                    json!({
                        "id": e.id.to_hex(), "title": if t("title").is_empty() { "Untitled article".into() } else { t("title") },
                        "summary": nm_core::decks::clip(&t("summary"), 200), "by": person(&who, &e.pubkey),
                        "minutes": crate::markdown::reading_minutes(&e.content),
                    })
                })
                .collect::<Vec<_>>()))
        }
        "searches" => {
            let list = core.saved_searches().await;
            let pks: Vec<PublicKey> = list.iter().filter_map(|s| s.newest.as_ref().map(|e| e.pubkey)).collect();
            let who = people(core, &pks).await;
            Ok(json!(list
                .iter()
                .map(|s| json!({
                    "query": s.query, "column": s.column, "today": s.today,
                    "newest": s.newest.as_ref().map(|e| json!({ "id": e.id.to_hex(), "text": snippet(e), "by": person(&who, &e.pubkey) })),
                }))
                .collect::<Vec<_>>()))
        }
        "summary" => {
            // Kept until you ask for a new one (asking uses your assistant).
            let me = core.account().await.map(|m| m.to_hex()).unwrap_or_default();
            let scope = format!("widgets:{me}");
            if !fresh
                && let Ok(Some(cached)) = core.store().get_value(&scope, "summary").await
                && let Ok(v) = serde_json::from_str::<Value>(&cached)
            {
                return Ok(v);
            }
            if !fresh {
                return Ok(json!({ "html": "", "at": 0 }));
            }
            let answer = crate::assistant::ask(core, SUMMARY_QUESTION).await.map_err(|e| e.to_string())?;
            let html: String = crate::markdown::render(&answer, |_| None)
                .into_iter()
                .map(|b| match b {
                    crate::markdown::Block::Html { html } => html,
                    crate::markdown::Block::Image { url, .. } => crate::content::escape(&url),
                })
                .collect();
            let v = json!({ "html": html, "at": Timestamp::now().as_secs() });
            let _ = core.store().set_value(&scope, "summary", &v.to_string()).await;
            Ok(v)
        }
        other => Err(format!("unknown widget: {other}")),
    }
}

impl cxx_qt::Initialize for qobject::Widget {
    /// People to follow come from the web of trust, which fills in after
    /// start: show them again when it does.
    fn initialize(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut events = core.subscribe();
            while let Ok(ev) = events.recv().await {
                if matches!(ev, nm_core::CoreEvent::TrustUpdated) {
                    let ok = qt.queue(|this| {
                        if this.kind.to_string() == "people" && !this.busy {
                            this.run(false);
                        }
                    });
                    if ok.is_err() {
                        break;
                    }
                }
            }
        });
    }
}

impl qobject::Widget {
    fn run(mut self: Pin<&mut Self>, fresh: bool) {
        let Some(core) = app::core() else { return };
        let kind = self.kind.to_string();
        {
            let mut r = self.as_mut().rust_mut();
            r.busy = true;
            r.error = QString::default();
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            // Names may still be arriving: render again a few times while
            // anyone is shown by key.
            let waits: &[u64] = if kind == "summary" { &[0] } else { &[0, 3, 8, 15] };
            for (round, wait) in waits.iter().enumerate() {
                tokio::time::sleep(std::time::Duration::from_secs(*wait)).await;
                let result = compute(&core, &kind, fresh && round == 0).await;
                let unnamed = result.as_ref().is_ok_and(|v| v.to_string().contains("\"name\":\"npub1"));
                let k = kind.clone();
                let _ = qt.queue(move |mut this| {
                    if this.kind.to_string() != k {
                        return;
                    }
                    let mut r = this.as_mut().rust_mut();
                    r.busy = false;
                    match result {
                        Ok(v) => r.data_json = QString::from(v.to_string().as_str()),
                        Err(e) => r.error = QString::from(e.as_str()),
                    }
                    this.changed();
                });
                if !unnamed {
                    break;
                }
            }
        });
    }

    pub fn load(mut self: Pin<&mut Self>, kind: &QString) {
        self.as_mut().rust_mut().kind = kind.clone();
        self.run(false);
    }

    pub fn refresh(self: Pin<&mut Self>) {
        self.run(true);
    }
}
