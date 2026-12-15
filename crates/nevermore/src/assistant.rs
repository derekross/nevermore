//! `Assistant`: ask questions (answered by Claude Code / OpenCode using
//! Nevermore's tools) and approve or reject what it proposes.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// [{role: "you"|"assistant"|"error", html}]
        #[qproperty(QString, chat_json, cxx_name = "chatJson", READ, NOTIFY = changed)]
        /// [{id, title, detail, why, to_text}]
        #[qproperty(QString, proposals_json, cxx_name = "proposalsJson", READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        /// What the assistant is doing right now, e.g. "Searching notes".
        #[qproperty(QString, status, READ, NOTIFY = changed)]
        #[qproperty(QString, backend, READ, NOTIFY = changed)]
        type Assistant = super::AssistantRust;

        #[qsignal]
        fn changed(self: Pin<&mut Assistant>);
        #[qinvokable]
        fn ask(self: Pin<&mut Assistant>, question: &QString);
        #[qinvokable]
        fn approve(self: Pin<&mut Assistant>, id: i32);
        /// Approve a proposed column; `share` also publishes it.
        #[qinvokable]
        #[cxx_name = "approveColumn"]
        fn approve_column(self: Pin<&mut Assistant>, id: i32, share: bool);
        #[qinvokable]
        fn reject(self: Pin<&mut Assistant>, id: i32);
        #[qinvokable]
        fn clear(self: Pin<&mut Assistant>);
        /// Stop the answer being written.
        #[qinvokable]
        fn stop(self: Pin<&mut Assistant>);
    }

    impl cxx_qt::Threading for Assistant {}
    impl cxx_qt::Initialize for Assistant {}
}

use std::pin::Pin;
use std::sync::OnceLock;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::CoreEvent;
use nm_core::assistant::Action;
use nm_core::nostr_sdk::prelude::*;

use crate::app;

/// The app's tool socket, started on first use.
static ENDPOINT: OnceLock<nm_core::mcp::Endpoint> = OnceLock::new();
/// The conversation, shared by every Assistant view in the app.
static CHAT: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

#[derive(Default)]
pub struct AssistantRust {
    chat_json: QString,
    proposals_json: QString,
    busy: bool,
    status: QString,
    backend: QString,
}

/// The open conversation (one process, kept between questions).
static CONVERSATION: std::sync::LazyLock<tokio::sync::Mutex<Option<nm_core::conversation::Conversation>>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(None));
/// The answer being written, so Stop can end it.
static TURN: std::sync::Mutex<Option<tokio::task::AbortHandle>> = std::sync::Mutex::new(None);
/// A conversation left alone this long starts afresh (with a recap).
const IDLE: std::time::Duration = std::time::Duration::from_secs(20 * 60);

/// What a tool call looks like to the person waiting.
fn tool_status(name: &str) -> String {
    match name {
        "search_notes" => "Searching notes".into(),
        "search_nostr" => "Searching Nostr".into(),
        "propose_column" => "Building a column preview".into(),
        "find_people" => "Looking for people".into(),
        "get_profile" => "Reading a profile".into(),
        "get_thread" => "Reading a thread".into(),
        "get_feed" | "read_column" => "Reading a column".into(),
        "trust_status" => "Checking trust".into(),
        "explain_item" => "Working out why a note shows".into(),
        "sample_feed" => "Trying a column".into(),
        "summarize_window" => "Reading what your network posted".into(),
        "query_dvm" => "Asking a discovery service".into(),
        "discover_hashtags" | "discover_authors" | "discover_lists" | "discover_relays" => {
            "Looking around Nostr".into()
        }
        n if n.starts_with("propose_") => "Preparing something for your approval".into(),
        n => format!("Using {}", n.replace('_', " ")),
    }
}

/// Notes the answers point to, as cards (looked up when an answer ends).
static NOTES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<EventId, serde_json::Value>>> =
    std::sync::LazyLock::new(Default::default);

/// Markdown from the model, through the same safe renderer as articles (no
/// raw HTML, web/nostr links only).
fn answer_html(md: &str) -> String {
    crate::markdown::render(md, |_| None)
        .into_iter()
        .map(|b| match b {
            crate::markdown::Block::Html { html } => html,
            crate::markdown::Block::Image { url, .. } => crate::content::escape(&url),
        })
        .collect::<Vec<_>>()
        .join("<br>")
}

/// The notes a line of an answer refers to (`nostr:note1…`, `nostr:nevent1…`).
fn note_refs(line: &str) -> Vec<(EventId, Vec<RelayUrl>)> {
    if !line.contains("nostr:") {
        return Vec::new();
    }
    crate::content::parse_with_emoji(line, &Default::default()).quotes
}

/// An answer in pieces: text, then a card for each note right after the line
/// that mentions it. The reference itself doesn't show in the text (as in
/// notes, a quoted note is its card).
fn answer_parts(md: &str, cards: &std::collections::HashMap<EventId, serde_json::Value>) -> Vec<serde_json::Value> {
    let mut parts = Vec::new();
    let mut chunk = String::new();
    let mut in_fence = false;
    let mut shown: Vec<EventId> = Vec::new();
    for line in md.split_inclusive('\n') {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            in_fence = !in_fence;
        }
        chunk.push_str(line);
        let refs = if in_fence { Vec::new() } else { note_refs(line) };
        let new: Vec<EventId> = refs.into_iter().map(|(id, _)| id).filter(|id| !shown.contains(id)).collect();
        if new.is_empty() {
            continue;
        }
        let html = answer_html(&chunk);
        if !html.trim().is_empty() {
            parts.push(serde_json::json!({ "html": html }));
        }
        chunk.clear();
        for id in new {
            let card =
                cards.get(&id).cloned().unwrap_or_else(|| serde_json::json!({ "id": id.to_hex(), "loading": true }));
            parts.push(serde_json::json!({ "note": card }));
            shown.push(id);
        }
    }
    let html = answer_html(&chunk);
    if !html.trim().is_empty() {
        parts.push(serde_json::json!({ "html": html }));
    }
    parts
}

fn chat_json() -> String {
    let chat = CHAT.lock().map(|c| c.clone()).unwrap_or_default();
    let cards = NOTES.lock().map(|n| n.clone()).unwrap_or_default();
    let list: Vec<serde_json::Value> = chat
        .iter()
        .map(|(role, text)| {
            if role == "assistant" {
                let parts = answer_parts(text, &cards);
                let html = parts.iter().filter_map(|p| p["html"].as_str()).collect::<Vec<_>>().join("<br>");
                let has = !parts.is_empty();
                serde_json::json!({ "role": role, "html": if has && html.is_empty() { " ".into() } else { html }, "parts": parts })
            } else {
                serde_json::json!({ "role": role, "html": crate::content::escape(text).replace('\n', "<br>") })
            }
        })
        .collect();
    serde_json::to_string(&list).unwrap_or_default()
}

impl cxx_qt::Initialize for qobject::Assistant {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().chat_json = QString::from(chat_json().as_str());
        self.as_mut().load_proposals();
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let name = {
                let p = core.prefs().await;
                nm_core::ai::Backend::choose(&p.ai_backend, &p.ai_model)
                    .map(|b| b.name().to_string())
                    .unwrap_or_default()
            };
            let qt2 = qt.clone();
            let _ = qt2.queue(move |mut this| {
                this.as_mut().rust_mut().backend = QString::from(name.as_str());
                this.changed();
            });
            // Test mode only (screenshots): a proposed column, as if the
            // assistant had asked for one.
            if app::get().ephemeral && std::env::args().any(|a| a == "--demo-column") {
                let core = core.clone();
                app::spawn(async move {
                    while core.account().await.is_none() {
                        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    let args = serde_json::json!({ "column": { "title": "Nostr talk", "description": "Notes tagged #nostr from everyone",
                        "sources": [{ "kinds": [1], "who": "everyone", "hashtags": "nostr" }] },
                        "why": "You asked for a column about Nostr itself." });
                    if let Err(e) = core.call_tool("propose_column", &args).await {
                        tracing::warn!("demo column: {e}");
                    }
                });
            }
            let mut events = core.subscribe();
            loop {
                // Falling behind (a burst of events) skips some; it must not end
                // the listening for good.
                let ev = match events.recv().await {
                    Ok(ev) => ev,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                };
                if matches!(ev, CoreEvent::Proposals) && qt.queue(|this| this.load_proposals()).is_err() {
                    break;
                }
            }
        });
    }
}

impl qobject::Assistant {
    fn load_proposals(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let list = core.proposals().await;
            let mut out = Vec::new();
            for p in list {
                // What to be careful about: shown on its own line, in full,
                // so nothing someone else wrote (a long name, a note full
                // of line breaks) can push it out of view.
                let warning = match &p.action {
                    Action::Zap { warning, .. } => warning.clone(),
                    Action::Vouch { .. } => "Only approve if you checked with them yourself (a call, in person). Your vouch tells your followers it's really them.".to_string(),
                    _ => String::new(),
                };
                let (detail, to_text) = match &p.action {
                    Action::Note { text } => (text.clone(), String::new()),
                    Action::Reply { to, text } | Action::React { to, reaction: text } => {
                        let parent = match EventId::from_hex(to) {
                            Ok(id) => core.event(&id).await,
                            Err(_) => None,
                        };
                        let about = match parent {
                            Some(e) => {
                                let who = core
                                    .profiles(&[e.pubkey])
                                    .await
                                    .first()
                                    .and_then(nm_core::display_name)
                                    .map(|n| crate::rows::one_line(&n, 40))
                                    .unwrap_or_else(|| crate::rows::short_npub(&e.pubkey));
                                format!("To {who}: {}", crate::rows::one_line(&e.content, 200))
                            }
                            None => "To a note that isn't stored here".into(),
                        };
                        (text.clone(), about)
                    }
                    Action::Follow { pubkey } | Action::Unfollow { pubkey } => {
                        let name = match PublicKey::from_hex(pubkey).ok() {
                            Some(pk) => core
                                .profiles(&[pk])
                                .await
                                .first()
                                .and_then(nm_core::display_name)
                                .map(|n| crate::rows::one_line(&n, 40))
                                .unwrap_or_else(|| crate::rows::short_npub(&pk)),
                            None => pubkey.clone(),
                        };
                        (name, String::new())
                    }
                    Action::Mute { what, value, .. } => {
                        let shown = match what.as_str() {
                            "person" => match PublicKey::from_hex(value).ok() {
                                Some(pk) => core
                                    .profiles(&[pk])
                                    .await
                                    .first()
                                    .and_then(nm_core::display_name)
                                    .map(|n| crate::rows::one_line(&n, 40))
                                    .unwrap_or_else(|| crate::rows::short_npub(&pk)),
                                None => value.clone(),
                            },
                            "thread" => match EventId::from_hex(value).ok() {
                                Some(id) => match core.event(&id).await {
                                    Some(e) => crate::rows::one_line(&e.content, 160),
                                    None => "a thread that isn't stored here".into(),
                                },
                                None => value.clone(),
                            },
                            _ => value.clone(),
                        };
                        (shown, "Kept private: only you can see it in your mute list.".to_string())
                    }
                    Action::Bookmark { id, .. } => {
                        let about = match EventId::from_hex(id).ok() {
                            Some(id) => match core.event(&id).await {
                                Some(e) => crate::rows::one_line(&e.content, 200),
                                None => "a note that isn't stored here".into(),
                            },
                            None => id.clone(),
                        };
                        (about, String::new())
                    }
                    Action::Vouch { old, new, note } => {
                        let name = |hex: &str| {
                            let core = core.clone();
                            let hex = hex.to_string();
                            async move {
                                match PublicKey::from_hex(&hex).ok() {
                                    Some(pk) => core
                                        .profiles(&[pk])
                                        .await
                                        .first()
                                        .and_then(nm_core::display_name)
                                        .map(|n| crate::rows::one_line(&n, 40))
                                        .unwrap_or_else(|| crate::rows::short_npub(&pk)),
                                    None => hex,
                                }
                            }
                        };
                        let (o, n) = (name(old).await, name(new).await);
                        (note.clone(), format!("That {o} moved to the new key {n}."))
                    }
                    Action::Deck { columns, widgets, .. } => {
                        let mut parts: Vec<String> = columns.iter().map(|c| c.title.clone()).collect();
                        parts.extend(widgets.iter().map(|w| nm_core::assistant::widget_title(w).to_string()));
                        (parts.join(", "), "A new deck on this computer; nothing is posted.".to_string())
                    }
                    Action::Widget { .. } => (String::new(), "Added to the deck you're looking at.".to_string()),
                    Action::Zap { recipient, event, sats, message, warning } => {
                        // Who is actually paid: worked out the way the zap
                        // itself does (a note's zap split goes to others).
                        let event_id = event.as_deref().and_then(|e| EventId::from_hex(e).ok());
                        let mut names = Vec::new();
                        if let Ok(pk) = PublicKey::from_hex(recipient) {
                            let target = nm_core::ZapTarget {
                                recipient: pk,
                                event: event_id,
                                sats: *sats,
                                message: String::new(),
                            };
                            let parts = core.zap_recipients(&target).await;
                            let split = parts.len() > 1 || parts.first().is_some_and(|(p, _)| *p != pk);
                            for (who, share) in parts {
                                let name = core
                                    .profiles(&[who])
                                    .await
                                    .first()
                                    .and_then(nm_core::display_name)
                                    .map(|n| crate::rows::one_line(&n, 40))
                                    .map(|n| crate::rows::one_line(&n, 40))
                                    .unwrap_or_else(|| crate::rows::short_npub(&who));
                                names.push(if split { format!("{name} ({share} sats)") } else { name });
                            }
                            if split {
                                names.push("as the note's zap split says".to_string());
                            }
                        }
                        let name = if names.is_empty() { recipient.clone() } else { names.join(", ") };
                        let about = match event_id {
                            Some(id) => match core.event(&id).await {
                                Some(e) => {
                                    format!("To {name}, for: {}", crate::rows::one_line(&e.content, 160))
                                }
                                None => format!("To {name}, for a note"),
                            },
                            None => format!("To {name}"),
                        };
                        // (The warning is shown by itself, below.)
                        let _ = warning;
                        (message.clone(), about)
                    }
                    Action::Column { form, .. } => {
                        // What it would show now, so you can judge it.
                        let mut items = Vec::new();
                        for id in p.preview.iter().take(12) {
                            let Some(e) = core.event(id).await else { continue };
                            let who = core
                                .profiles(&[e.pubkey])
                                .await
                                .first()
                                .and_then(nm_core::display_name)
                                .map(|n| crate::rows::one_line(&n, 40))
                                .unwrap_or_else(|| crate::rows::short_npub(&e.pubkey));
                            items.push(serde_json::json!({ "id": e.id.to_hex(), "author": who,
                                "text": crate::rows::one_line(&e.content, 240), "at": e.created_at.as_secs() }));
                        }
                        let sources: Vec<String> = form.sources.iter().map(nm_core::colform::describe_source).collect();
                        out.push(serde_json::json!({ "id": p.id, "kind": "column", "title": p.action.describe(),
                            "detail": form.description, "sources": sources, "preview": items, "to_text": "", "why": p.why,
                            "warning": "" }));
                        continue;
                    }
                };
                out.push(
                    serde_json::json!({ "id": p.id, "kind": "action", "title": p.action.describe(), "detail": detail,
                    "to_text": to_text, "why": p.why, "warning": warning }),
                );
            }
            let json = serde_json::to_string(&out).unwrap_or_default();
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().proposals_json = QString::from(json.as_str());
                this.changed();
            });
        });
    }

    fn push(mut self: Pin<&mut Self>, role: &str, text: &str) {
        if let Ok(mut c) = CHAT.lock() {
            c.push((role.to_string(), text.to_string()));
            let excess = c.len().saturating_sub(60);
            c.drain(..excess);
        }
        self.as_mut().rust_mut().chat_json = QString::from(chat_json().as_str());
        self.changed();
    }

    pub fn ask(mut self: Pin<&mut Self>, question: &QString) {
        let q = question.to_string().trim().to_string();
        if q.is_empty() || self.busy {
            return;
        }
        let Some(core) = app::core() else { return };
        // Earlier turns, in case the conversation has to start afresh.
        let recap: String = CHAT
            .lock()
            .map(|c| {
                let kept: Vec<&(String, String)> = c.iter().filter(|(r, t)| r != "error" && !t.is_empty()).collect();
                kept[kept.len().saturating_sub(8)..]
                    .iter()
                    .map(|(r, t)| format!("{r}: {}\n", nm_core::decks::clip(t, 800)))
                    .collect()
            })
            .unwrap_or_default();
        // Busy before anything is announced, so nothing can ask twice.
        {
            let mut r = self.as_mut().rust_mut();
            r.busy = true;
            r.status = QString::from("Thinking");
        }
        self.as_mut().push("you", &q);
        self.as_mut().push("assistant", "");
        let qt = self.qt_thread();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<nm_core::conversation::AskEvent>();
        // Show the answer as it arrives, a few times a second.
        let shown = qt.clone();
        app::spawn(async move {
            let mut open = true;
            while open {
                let mut text = String::new();
                let mut tool = None;
                match rx.recv().await {
                    Some(e) => apply(e, &mut text, &mut tool),
                    None => break,
                }
                tokio::time::sleep(std::time::Duration::from_millis(60)).await;
                loop {
                    match rx.try_recv() {
                        Ok(e) => apply(e, &mut text, &mut tool),
                        Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                        Err(_) => {
                            open = false;
                            break;
                        }
                    }
                }
                let _ = shown.queue(move |mut this| {
                    if let Some(t) = tool {
                        this.as_mut().rust_mut().status = QString::from(t.as_str());
                    } else if !text.is_empty() {
                        this.as_mut().rust_mut().status = QString::from("Writing");
                    }
                    if !text.is_empty() {
                        this.as_mut().append(&text);
                    } else {
                        this.as_mut().changed();
                    }
                });
            }
        });
        let task = app::spawn(async move {
            let result = async {
                let endpoint = match ENDPOINT.get() {
                    Some(e) => e.clone(),
                    None => nm_core::mcp::serve(core.clone())
                        .map(|e| ENDPOINT.get_or_init(|| e).clone())
                        .map_err(|e| nm_core::CoreError::Publish(format!("couldn't start Lenore's tools: {e}")))?,
                };
                let wanted = {
                    let p = core.prefs().await;
                    nm_core::ai::Backend::choose(&p.ai_backend, &p.ai_model)
                };
                let mut slot = CONVERSATION.lock().await;
                let reuse =
                    slot.take().filter(|c| c.last_used.elapsed() < IDLE && wanted.as_ref().is_some_and(|w| c.is(w)));
                let (mut conv, question) = match reuse {
                    Some(c) => (c, q),
                    None => {
                        let c = core.open_conversation(&endpoint, &[bridge_exe(), "--mcp-bridge".into()]).await?;
                        let question = if recap.is_empty() {
                            q
                        } else {
                            format!("Earlier in this conversation:\n{recap}\nNow: {q}")
                        };
                        (c, question)
                    }
                };
                drop(slot);
                conv.ask(&question, |e| {
                    let _ = tx.send(e);
                })
                .await?;
                // Kept for the next question.
                *CONVERSATION.lock().await = Some(conv);
                Ok::<(), nm_core::CoreError>(())
            }
            .await;
            drop(tx);
            // Let the last of the answer land first.
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().finish(result.err().map(|e| e.to_string()));
                this.load_proposals();
            });
        });
        if let Ok(mut t) = TURN.lock() {
            *t = Some(task);
        }
    }

    /// More of the answer being written.
    fn append(mut self: Pin<&mut Self>, text: &str) {
        if let Ok(mut c) = CHAT.lock()
            && let Some(last) = c.last_mut()
            && last.0 == "assistant"
        {
            last.1.push_str(text);
        }
        self.as_mut().rust_mut().chat_json = QString::from(chat_json().as_str());
        self.changed();
    }

    /// The turn ended: tidy up the answer, or say what went wrong.
    fn finish(mut self: Pin<&mut Self>, error: Option<String>) {
        if let Ok(mut c) = CHAT.lock() {
            let empty = c.last().is_some_and(|l| l.0 == "assistant" && l.1.trim().is_empty());
            if empty {
                c.pop();
            }
            if let Some(e) = &error {
                c.push(("error".into(), e.clone()));
            } else if empty {
                c.push(("error".into(), "No answer came back. Try asking again.".into()));
            }
        }
        if let Ok(mut t) = TURN.lock() {
            *t = None;
        }
        {
            let mut r = self.as_mut().rust_mut();
            r.busy = false;
            r.status = QString::default();
            r.chat_json = QString::from(chat_json().as_str());
        }
        self.as_mut().changed();
        self.load_notes();
    }

    /// Cards for the notes the last answer refers to. An answer that gave a
    /// bare hex id for a note gets a proper reference first.
    fn load_notes(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let Some(answer) = CHAT.lock().ok().and_then(|c| c.last().filter(|l| l.0 == "assistant").map(|l| l.1.clone()))
        else {
            return;
        };
        let qt = self.qt_thread();
        app::spawn(async move {
            let fixed = crate::widget::hex_to_references(&core, &answer).await;
            let known = NOTES.lock().map(|n| n.keys().copied().collect::<Vec<_>>()).unwrap_or_default();
            let refs: Vec<(EventId, Vec<RelayUrl>)> =
                fixed.lines().flat_map(note_refs).filter(|(id, _)| !known.contains(id)).collect();
            let mut cards = Vec::new();
            if !refs.is_empty() {
                let ids: Vec<EventId> = refs.iter().map(|(id, _)| *id).take(20).collect();
                let hints: Vec<RelayUrl> = refs.iter().flat_map(|(_, h)| h.iter().cloned()).collect();
                let events = core.fetch_by_ids(&ids, &hints).await;
                let authors: Vec<PublicKey> = events.iter().map(|e| e.pubkey).collect();
                let who = crate::widget::people(&core, &authors).await;
                let trusted = crate::widget::trusted_set(&core).await;
                cards = events.iter().map(|e| (e.id, crate::widget::note_card(e, &who, &trusted))).collect();
                // Not found anywhere: say so on the card rather than loading forever.
                for id in &ids {
                    if !events.iter().any(|e| e.id == *id) {
                        cards.push((*id, serde_json::json!({ "id": id.to_hex(), "missing": true })));
                    }
                }
            }
            if fixed == answer && cards.is_empty() {
                return;
            }
            let _ = qt.queue(move |mut this| {
                if let Ok(mut c) = CHAT.lock()
                    && let Some(last) = c.iter_mut().rev().find(|l| l.0 == "assistant" && l.1 == answer)
                {
                    last.1 = fixed;
                }
                if let Ok(mut n) = NOTES.lock() {
                    if n.len() > 300 {
                        n.clear();
                    }
                    n.extend(cards);
                }
                this.as_mut().rust_mut().chat_json = QString::from(chat_json().as_str());
                this.changed();
            });
        });
    }

    pub fn stop(mut self: Pin<&mut Self>) {
        if !self.busy {
            return;
        }
        let handle = TURN.lock().ok().and_then(|mut t| t.take());
        let Some(handle) = handle else { return };
        // The conversation was taken out for this turn: ending the task ends
        // the program too. The next question starts afresh with a recap.
        handle.abort();
        if let Ok(mut c) = CHAT.lock()
            && let Some(last) = c.last_mut()
            && last.0 == "assistant"
        {
            if last.1.trim().is_empty() {
                c.pop();
            } else {
                last.1.push_str("\n\n*(stopped)*");
            }
        }
        {
            let mut r = self.as_mut().rust_mut();
            r.busy = false;
            r.status = QString::default();
            r.chat_json = QString::from(chat_json().as_str());
        }
        self.changed();
    }

    pub fn approve(self: Pin<&mut Self>, id: i32) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.approve_proposal(id as u64).await;
            let _ = qt.queue(move |mut this| {
                match result {
                    Ok(()) => this.as_mut().push("assistant", "Done: approved and signed."),
                    Err(e) => this.as_mut().push("error", &format!("Couldn't do it: {e}")),
                }
                this.load_proposals();
            });
        });
    }

    pub fn approve_column(self: Pin<&mut Self>, id: i32, share: bool) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.approve_proposal_sharing(id as u64, Some(share)).await;
            let _ = qt.queue(move |mut this| {
                match result {
                    Ok(()) if share => this.as_mut().push("assistant", "Added to your deck and shared."),
                    Ok(()) => this.as_mut().push("assistant", "Added to your deck."),
                    Err(e) => this.as_mut().push("error", &format!("Couldn't do it: {e}")),
                }
                this.load_proposals();
            });
        });
    }

    pub fn reject(self: Pin<&mut Self>, id: i32) {
        let Some(core) = app::core() else { return };
        app::spawn(async move { core.reject_proposal(id as u64).await });
    }

    pub fn clear(mut self: Pin<&mut Self>) {
        if self.busy {
            self.as_mut().stop();
        }
        if let Ok(mut c) = CHAT.lock() {
            c.clear();
        }
        // A new conversation, not just a clean screen.
        app::spawn(async { *CONVERSATION.lock().await = None });
        self.as_mut().rust_mut().chat_json = QString::from("[]");
        self.changed();
    }
}

fn apply(e: nm_core::conversation::AskEvent, text: &mut String, tool: &mut Option<String>) {
    match e {
        nm_core::conversation::AskEvent::Text(t) => text.push_str(&t),
        nm_core::conversation::AskEvent::Tool(name) => *tool = Some(tool_status(&name)),
    }
}

/// Ask the assistant one question with Nevermore's tools (starting the tool
/// server the first time).
pub async fn ask(core: &std::sync::Arc<nm_core::Core>, question: &str) -> Result<String, nm_core::CoreError> {
    let ep = match ENDPOINT.get() {
        Some(e) => e.clone(),
        None => nm_core::mcp::serve(core.clone())
            .map(|e| ENDPOINT.get_or_init(|| e).clone())
            .map_err(|e| nm_core::CoreError::Publish(format!("couldn't start Lenore's tools: {e}")))?,
    };
    core.ask_assistant(&ep, &[bridge_exe(), "--mcp-bridge".into()], question).await
}

/// This program, for the assistant to start as its tool bridge. If the file
/// was replaced while running (a rebuild or an upgrade), its old path no
/// longer exists and the assistant would get no tools: on Linux, point at the
/// running binary itself instead.
fn bridge_exe() -> String {
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    #[cfg(target_os = "linux")]
    if exe.ends_with(" (deleted)") || !std::path::Path::new(&exe).exists() {
        return format!("/proc/{}/exe", std::process::id());
    }
    exe
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nevent(n: u8) -> (EventId, String) {
        let id = EventId::from_byte_array([n; 32]);
        (id, Nip19Event::new(id).to_bech32().unwrap())
    }

    #[test]
    fn a_card_follows_the_line_that_mentions_a_note() {
        let (a, na) = nevent(1);
        let (b, nb) = nevent(2);
        let md = format!("Worth reading:\n\n1. Mara on relays nostr:{na}\n2. Jun on zaps nostr:{nb}\n\nThat's all.");
        let mut cards = std::collections::HashMap::new();
        cards.insert(a, serde_json::json!({ "id": a.to_hex(), "text": "relays!" }));
        let parts = answer_parts(&md, &cards);
        let kinds: Vec<&str> = parts.iter().map(|p| if p.get("note").is_some() { "note" } else { "text" }).collect();
        assert_eq!(kinds, ["text", "note", "text", "note", "text"]);
        assert_eq!(parts[1]["note"]["text"], "relays!");
        // Not looked up yet: a placeholder that says it's loading.
        assert_eq!(parts[3]["note"]["id"], b.to_hex());
        assert_eq!(parts[3]["note"]["loading"], true);
        // The reference itself isn't in the text, and the list keeps its numbering.
        let text: String = parts.iter().filter_map(|p| p["html"].as_str()).collect();
        assert!(!text.contains("nevent1"), "{text}");
        assert!(text.contains("start=\"2\""), "{text}");
    }

    #[test]
    fn notes_in_code_and_repeats_get_no_extra_card() {
        let (_, na) = nevent(3);
        let md = format!("```\nnostr:{na}\n```\nSee nostr:{na} and again nostr:{na}");
        let parts = answer_parts(&md, &Default::default());
        assert_eq!(parts.iter().filter(|p| p.get("note").is_some()).count(), 1);
    }

    #[test]
    fn an_answer_without_notes_is_one_text_part() {
        let parts = answer_parts("Just **words** here.", &Default::default());
        assert_eq!(parts.len(), 1);
        assert!(
            parts[0]["html"].as_str().unwrap().contains("<b>words</b>")
                || parts[0]["html"].as_str().unwrap().contains("<strong>words</strong>")
        );
    }
}
