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
        #[qproperty(QString, backend, READ, NOTIFY = changed)]
        type Assistant = super::AssistantRust;

        #[qsignal]
        fn changed(self: Pin<&mut Assistant>);
        #[qinvokable]
        fn ask(self: Pin<&mut Assistant>, question: &QString);
        #[qinvokable]
        fn approve(self: Pin<&mut Assistant>, id: i32);
        #[qinvokable]
        fn reject(self: Pin<&mut Assistant>, id: i32);
        #[qinvokable]
        fn clear(self: Pin<&mut Assistant>);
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
    backend: QString,
}

fn chat_json() -> String {
    let chat = CHAT.lock().map(|c| c.clone()).unwrap_or_default();
    let list: Vec<serde_json::Value> = chat
        .iter()
        .map(|(role, text)| {
            // Answers are Markdown from the model; shown through the same
            // safe renderer as articles (no raw HTML, web/nostr links only).
            let html = if role == "assistant" {
                crate::markdown::render(text, |_| None)
                    .into_iter()
                    .map(|b| match b {
                        crate::markdown::Block::Html { html } => html,
                        crate::markdown::Block::Image { url, .. } => crate::content::escape(&url),
                    })
                    .collect::<Vec<_>>()
                    .join("<br>")
            } else {
                crate::content::escape(text).replace('\n', "<br>")
            };
            serde_json::json!({ "role": role, "html": html })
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
            let mut events = core.subscribe();
            while let Ok(ev) = events.recv().await {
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
                                    .unwrap_or_else(|| crate::rows::short_npub(&e.pubkey));
                                format!("{who}: {}", nm_core::decks::clip(&e.content, 200))
                            }
                            None => "a note that isn't stored here".into(),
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
                                .unwrap_or_else(|| crate::rows::short_npub(&pk)),
                            None => pubkey.clone(),
                        };
                        (name, String::new())
                    }
                };
                out.push(serde_json::json!({ "id": p.id, "title": p.action.describe(), "detail": detail,
                    "to_text": to_text, "why": p.why }));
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
        let q = question.to_string();
        if q.trim().is_empty() || self.busy {
            return;
        }
        let Some(core) = app::core() else { return };
        self.as_mut().push("you", q.trim());
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let endpoint = match ENDPOINT.get() {
                Some(e) => Ok(e.clone()),
                None => nm_core::mcp::serve(core.clone()).map(|e| ENDPOINT.get_or_init(|| e).clone()),
            };
            // Earlier turns go along so follow-up questions make sense.
            let history: String = CHAT
                .lock()
                .map(|c| {
                    let n = c.len().saturating_sub(1);
                    c[..n]
                        .iter()
                        .rev()
                        .take(6)
                        .rev()
                        .map(|(r, t)| format!("{r}: {}\n", nm_core::decks::clip(t, 800)))
                        .collect()
                })
                .unwrap_or_default();
            let question = if history.is_empty() { q } else { format!("Conversation so far:\n{history}\nNow: {q}") };
            let result = match endpoint {
                Ok(_) => ask(&core, &question).await,
                Err(e) => Err(nm_core::CoreError::Publish(format!("couldn't start the assistant's tools: {e}"))),
            };
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().busy = false;
                match result {
                    Ok(answer) => this.as_mut().push("assistant", &answer),
                    Err(e) => this.as_mut().push("error", &e.to_string()),
                }
                this.load_proposals();
            });
        });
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

    pub fn reject(self: Pin<&mut Self>, id: i32) {
        let Some(core) = app::core() else { return };
        app::spawn(async move { core.reject_proposal(id as u64).await });
    }

    pub fn clear(mut self: Pin<&mut Self>) {
        if let Ok(mut c) = CHAT.lock() {
            c.clear();
        }
        self.as_mut().rust_mut().chat_json = QString::from("[]");
        self.changed();
    }
}

/// Ask the assistant one question with Nevermore's tools (starting the tool
/// server the first time).
pub async fn ask(core: &std::sync::Arc<nm_core::Core>, question: &str) -> Result<String, nm_core::CoreError> {
    let ep = match ENDPOINT.get() {
        Some(e) => e.clone(),
        None => nm_core::mcp::serve(core.clone())
            .map(|e| ENDPOINT.get_or_init(|| e).clone())
            .map_err(|e| nm_core::CoreError::Publish(format!("couldn't start the assistant's tools: {e}")))?,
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
