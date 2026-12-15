//! `Live`: one live stream (or audio room): its details, video URL and chat.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// "loading" | "ready" | "missing"
        #[qproperty(QString, state, READ, NOTIFY = changed)]
        #[qproperty(QString, title, READ, NOTIFY = changed)]
        #[qproperty(QString, summary, READ, NOTIFY = changed)]
        #[qproperty(QString, image, READ, NOTIFY = changed)]
        /// "live" | "planned" | "ended"
        #[qproperty(QString, status, READ, NOTIFY = changed)]
        #[qproperty(QString, stream_url, cxx_name = "streamUrl", READ, NOTIFY = changed)]
        #[qproperty(QString, host, READ, NOTIFY = changed)]
        #[qproperty(QString, host_pubkey, cxx_name = "hostPubkey", READ, NOTIFY = changed)]
        /// Who published the stream, when that's a stranger naming someone
        /// else as host (empty when the host is confirmed).
        #[qproperty(QString, published_by, cxx_name = "publishedBy", READ, NOTIFY = changed)]
        #[qproperty(QString, event_id, cxx_name = "eventId", READ, NOTIFY = changed)]
        #[qproperty(i32, viewers, READ, NOTIFY = changed)]
        #[qproperty(bool, room, READ, NOTIFY = changed)]
        /// For audio rooms: where to listen on the web.
        #[qproperty(QString, web_url, cxx_name = "webUrl", READ, NOTIFY = changed)]
        /// `naddr1…` for sharing: the stream or room's address, with up to
        /// two of the relays it names.
        #[qproperty(QString, naddr, READ, NOTIFY = changed)]
        /// [{id, name, pubkey, html, sats}]
        #[qproperty(QString, chat_json, cxx_name = "chatJson", READ, NOTIFY = changed)]
        #[qproperty(bool, trusted, READ, NOTIFY = changed)]
        /// The stream's zap goal (NIP-75): what for, target and raised, in sats.
        #[qproperty(QString, goal, READ, NOTIFY = changed)]
        #[qproperty(i32, goal_target, cxx_name = "goalTarget", READ, NOTIFY = changed)]
        #[qproperty(i32, goal_raised, cxx_name = "goalRaised", READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        type Live = super::LiveRust;

        #[qsignal]
        fn changed(self: Pin<&mut Live>);
        #[qsignal]
        fn sent(self: Pin<&mut Live>);
        #[qinvokable]
        fn load(self: Pin<&mut Live>, spec: &QString);
        #[qinvokable]
        fn send(self: Pin<&mut Live>, text: &QString);
    }

    impl cxx_qt::Threading for Live {}
}

use std::collections::HashMap;
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::CoreEvent;
use nm_core::nostr_sdk::prelude::*;

use crate::app;

#[derive(Default)]
pub struct LiveRust {
    state: QString,
    title: QString,
    summary: QString,
    image: QString,
    status: QString,
    stream_url: QString,
    host: QString,
    host_pubkey: QString,
    published_by: QString,
    event_id: QString,
    viewers: i32,
    room: bool,
    web_url: QString,
    naddr: QString,
    chat_json: QString,
    trusted: bool,
    goal: QString,
    goal_target: i32,
    goal_raised: i32,
    error: QString,
    stream: Option<Event>,
}

fn coordinate(e: &Event) -> Coordinate {
    Coordinate::new(e.kind, e.pubkey).identifier(e.tags.identifier().unwrap_or_default())
}

/// The stream or room's `naddr`, with up to two relays from its `relays` tag
/// so other apps can find it.
pub(crate) fn share_address(e: &Event) -> String {
    let relays: Vec<RelayUrl> = e
        .tags
        .iter()
        .find(|t| t.kind() == "relays")
        .map(|t| t.as_slice().iter().skip(1).filter_map(|u| RelayUrl::parse(u).ok()).take(2).collect())
        .unwrap_or_default();
    Nip19Coordinate::new(coordinate(e), relays).to_bech32().unwrap_or_default()
}

fn tag(e: &Event, n: &str) -> String {
    e.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap_or("").to_string()
}

async fn chat_json(core: &std::sync::Arc<nm_core::Core>, chat: &[Event]) -> String {
    let mut authors: Vec<PublicKey> = chat.iter().map(chat_author).collect();
    authors.sort();
    authors.dedup();
    core.fetch_missing_profiles(authors.clone());
    let names: HashMap<PublicKey, String> =
        core.profiles(&authors).await.iter().filter_map(|p| nm_core::display_name(p).map(|n| (p.pubkey, n))).collect();
    let mut out = Vec::new();
    for e in chat.iter().rev().take(300).rev() {
        // Spam and mutes apply to chat too.
        if !matches!(core.judge(e, Default::default(), None).await, nm_core::nm_trust::verdict::Verdict::Show) {
            continue;
        }
        let who = chat_author(e);
        let (html, sats) = if e.kind == Kind::ZapReceipt {
            // Genuine zaps only: signed by the recipient's wallet service
            // (looked up: you opened this stream), or, if that can't be
            // reached, by a wallet service known from elsewhere. Anything
            // else is left out: it could be anyone's made-up receipt.
            let Some(facts) = core.zap_counted(e, true).await else { continue };
            let comment = tag(e, "description");
            let comment = Event::from_json(&comment).map(|r| r.content).unwrap_or_default();
            (crate::content::escape(&comment), facts.msats / 1000)
        } else if e.kind.as_u16() == 1312 {
            // A raid: the host sends viewers on to another stream.
            let to =
                e.tags.iter().find(|t| t.kind() == "a" && t.as_slice().get(3).map(String::as_str) == Some("mention"));
            let link = to
                .and_then(|t| t.content())
                .map(|c| crate::content::anchor(&format!("live:{c}"), "the next stream", crate::content::LINK_STYLE))
                .unwrap_or_else(|| "another stream".into());
            let note = crate::content::escape(e.content.trim());
            (format!("↗ raiding {link}{}", if note.is_empty() { String::new() } else { format!(": {note}") }), 0)
        } else if e.kind.as_u16() == 1313 {
            // A clip of the stream.
            let url = tag(e, "r");
            let title = match tag(e, "title") {
                t if t.trim().is_empty() => "a clip".to_string(),
                t => t,
            };
            // The title is the clipper's own words: the link says where it
            // really goes.
            let title = crate::rows::one_line(&title, 80);
            let host = nm_core::nostr_sdk::prelude::Url::parse(&url)
                .ok()
                .filter(|u| u.scheme() == "https")
                .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()));
            let link = match host {
                Some(host) => format!(
                    "{} ({})",
                    crate::content::anchor(&url, &title, crate::content::LINK_STYLE),
                    crate::content::escape(&host)
                ),
                None => crate::content::escape(&title),
            };
            (format!("🎬 clipped {link}"), 0)
        } else {
            let c = crate::content::parse_with_emoji(&e.content, &crate::content::emoji_tags(e));
            (crate::content::to_styled(&c.segs, |k| names.get(k).cloned(), false), 0)
        };
        if e.kind == Kind::ZapReceipt && sats == 0 {
            continue; // a receipt that doesn't hold together
        }
        out.push(serde_json::json!({
            "id": e.id.to_hex(),
            "pubkey": who.to_hex(),
            "name": names.get(&who).cloned().unwrap_or_else(|| crate::rows::short_npub(&who)),
            "html": html,
            "sats": sats,
        }));
    }
    serde_json::to_string(&out).unwrap_or_default()
}

/// Zaps are signed by the wallet service: the zapper is the request's author.
fn chat_author(e: &Event) -> PublicKey {
    if e.kind == Kind::ZapReceipt {
        return Event::from_json(tag(e, "description")).map(|r| r.pubkey).unwrap_or(e.pubkey);
    }
    e.pubkey
}

impl qobject::Live {
    pub fn load(mut self: Pin<&mut Self>, spec: &QString) {
        let Some(at) = nm_core::live::parse_address(&spec.to_string()) else {
            self.as_mut().rust_mut().state = QString::from("missing");
            self.changed();
            return;
        };
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().state = QString::from("loading");
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let Some(e) = core.live_event(&at).await else {
                let _ = qt.queue(|mut this| {
                    this.as_mut().rust_mut().state = QString::from("missing");
                    this.changed();
                });
                return;
            };
            let host = nm_core::live::host(&e);
            let host_name = core
                .profiles(&[host])
                .await
                .first()
                .and_then(nm_core::display_name)
                .unwrap_or_else(|| crate::rows::short_npub(&host));
            let me = core.account().await;
            // The video loads by itself only for you and people you follow,
            // and only when the host really is them (not just named by a
            // stranger who published the stream).
            let confirmed = core.host_confirmed(&e).await;
            let trusted = confirmed
                && match me {
                    Some(m) if m == host => true,
                    Some(m) => core.follows(&m).await.contains(&host),
                    None => false,
                };
            let published_by = if confirmed {
                String::new()
            } else {
                core.profiles(&[e.pubkey])
                    .await
                    .first()
                    .and_then(nm_core::display_name)
                    .map(|n| crate::rows::one_line(&n, 40))
                    .unwrap_or_else(|| crate::rows::short_npub(&e.pubkey))
            };
            let room = e.kind.as_u16() == 30312;
            let naddr = share_address(&e);
            // Rooms open in Nests; streams on zap.stream.
            let web = Nip19Coordinate::new(coordinate(&e), Vec::<RelayUrl>::new())
                .to_bech32()
                .map(|n| if room { format!("https://nostrnests.com/{n}") } else { format!("https://zap.stream/{n}") })
                .unwrap_or_default();
            let (chat, goal) = tokio::join!(core.live_chat(&e), core.stream_goal(&e));
            let chat_text = chat_json(&core, &chat).await;
            let stream = e.clone();
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.title = QString::from(tag(&e, "title").as_str());
                    r.summary = QString::from(tag(&e, "summary").as_str());
                    let img = tag(&e, "image");
                    r.image = QString::from(if img.starts_with("https://") || img.starts_with("http://") {
                        img.as_str()
                    } else {
                        ""
                    });
                    let status = match tag(&e, "status").as_str() {
                        "live" | "open" => "live",
                        "ended" | "closed" => "ended",
                        _ => "planned",
                    };
                    r.status = QString::from(status);
                    r.stream_url = QString::from(nm_core::live::stream_url(&e).unwrap_or_default().as_str());
                    r.host = QString::from(host_name.as_str());
                    r.host_pubkey = QString::from(host.to_hex().as_str());
                    r.published_by = QString::from(published_by.as_str());
                    r.event_id = QString::from(e.id.to_hex().as_str());
                    r.viewers = tag(&e, "current_participants").parse().unwrap_or(0);
                    r.room = room;
                    r.web_url = QString::from(web.as_str());
                    r.naddr = QString::from(naddr.as_str());
                    r.chat_json = QString::from(chat_text.as_str());
                    r.trusted = trusted;
                    let clamp = |n: u64| n.min(i32::MAX as u64) as i32;
                    match &goal {
                        Some(g) => {
                            r.goal = QString::from(if g.description.is_empty() {
                                "Zap goal"
                            } else {
                                g.description.as_str()
                            });
                            r.goal_target = clamp(g.target_sats);
                            r.goal_raised = clamp(g.raised_sats);
                        }
                        None => {
                            r.goal = QString::default();
                            r.goal_target = 0;
                            r.goal_raised = 0;
                        }
                    }
                    r.state = QString::from("ready");
                    r.stream = Some(stream.clone());
                }
                this.as_mut().changed();
                this.follow_chat(stream, chat);
            });
        });
    }

    /// New chat and zaps as they arrive.
    fn follow_chat(self: Pin<&mut Self>, stream: Event, mut chat: Vec<Event>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        let a = Coordinate::new(stream.kind, stream.pubkey)
            .identifier(stream.tags.identifier().unwrap_or_default())
            .to_string();
        app::spawn(async move {
            // Names fill in as profiles arrive: render again a few times.
            for wait in [1500u64, 4000] {
                tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
                let text = chat_json(&core, &chat).await;
                let host = nm_core::live::host(&stream);
                let host_name = core.profiles(&[host]).await.first().and_then(nm_core::display_name);
                let id = stream.id;
                let _ = qt.queue(move |mut this| {
                    if this.stream.as_ref().map(|s| s.id) == Some(id) {
                        this.as_mut().rust_mut().chat_json = QString::from(text.as_str());
                        if let Some(n) = host_name {
                            this.as_mut().rust_mut().host = QString::from(n.as_str());
                        }
                        this.changed();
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
                let CoreEvent::Stored(batch) = ev else { continue };
                let new: Vec<Event> = batch
                    .into_iter()
                    .filter(|e| matches!(e.kind.as_u16(), 1311 | 1312 | 1313 | 9735))
                    .filter(|e| e.tags.iter().any(|t| t.kind() == "a" && t.content() == Some(a.as_str())))
                    .filter(|e| !chat.iter().any(|c| c.id == e.id))
                    .collect();
                if new.is_empty() {
                    continue;
                }
                chat.extend(new);
                chat.sort_by_key(|e| e.created_at);
                let text = chat_json(&core, &chat).await;
                let id = stream.id;
                let ok = qt.queue(move |mut this| {
                    if this.stream.as_ref().map(|s| s.id) == Some(id) {
                        this.as_mut().rust_mut().chat_json = QString::from(text.as_str());
                        this.changed();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        });
    }

    pub fn send(mut self: Pin<&mut Self>, text: &QString) {
        let (Some(core), Some(stream)) = (app::core(), self.stream.clone()) else { return };
        let text = text.to_string();
        self.as_mut().rust_mut().error = QString::default();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.send_live_chat(&stream, &text).await;
            let _ = qt.queue(move |mut this| match result {
                Ok(_) => this.as_mut().sent(),
                Err(e) => {
                    this.as_mut().rust_mut().error = QString::from(e.to_string().as_str());
                    this.changed();
                }
            });
        });
    }
}
