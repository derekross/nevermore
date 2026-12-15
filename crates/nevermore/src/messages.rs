//! `Messages`: private messages for QML: conversations, one open
//! conversation, sending. Text is shown as escaped rich text with links;
//! nothing in a message loads by itself.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// [{id, people: [{pubkey, name, picture, shape}], title, last_text, last_at, last_mine, count, request}]
        #[qproperty(QString, conversations_json, cxx_name = "conversationsJson", READ, NOTIFY = changed)]
        /// The open conversation's id ("" = none).
        #[qproperty(QString, current, READ, NOTIFY = changed)]
        /// Its title (names) and whether it's a request.
        #[qproperty(QString, title, READ, NOTIFY = changed)]
        /// Who's in the open conversation (not you): [{pubkey, name, picture, shape}].
        #[qproperty(QString, people_json, cxx_name = "peopleJson", READ, NOTIFY = changed)]
        #[qproperty(bool, request, READ, NOTIFY = changed)]
        /// [{id, sender, name, mine, html, at, file_url, file_type}], oldest first.
        #[qproperty(QString, messages_json, cxx_name = "messagesJson", READ, NOTIFY = changed)]
        /// "Opening messages… 12 of 80", or "".
        #[qproperty(QString, progress, READ, NOTIFY = changed)]
        #[qproperty(bool, syncing, READ, NOTIFY = changed)]
        #[qproperty(bool, sending, READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        #[qproperty(i32, request_count, cxx_name = "requestCount", READ, NOTIFY = changed)]
        /// Conversations with something you haven't seen (requests don't count).
        #[qproperty(i32, unread_count, cxx_name = "unreadCount", READ, NOTIFY = changed)]
        type Messages = super::MessagesRust;

        #[qsignal]
        fn changed(self: Pin<&mut Messages>);
        #[qsignal]
        fn sent(self: Pin<&mut Messages>);
        /// Fetch and open new messages.
        #[qinvokable]
        fn sync(self: Pin<&mut Messages>);
        /// At startup: sync only if Messages was used before on this account
        /// (opening messages asks your signer), else just count.
        #[qinvokable]
        fn start(self: Pin<&mut Messages>);
        /// Show a conversation (its id: the people in it).
        #[qinvokable]
        fn open(self: Pin<&mut Messages>, conversation: &QString);
        /// Mark every conversation read.
        #[qinvokable]
        #[cxx_name = "markAllRead"]
        fn mark_all_read(self: Pin<&mut Messages>);
        #[qinvokable]
        fn send(self: Pin<&mut Messages>, text: &QString);
        /// Send a file (a file:// URL or path). Recordings made in the private
        /// folder are deleted once sent.
        #[qinvokable]
        #[cxx_name = "sendFile"]
        fn send_file(self: Pin<&mut Messages>, url: &QString);
        /// Decrypt a file message; `fileOpened` follows with a local URL.
        #[qinvokable]
        #[cxx_name = "openFile"]
        fn open_file(self: Pin<&mut Messages>, id: &QString);
        /// Where to record a voice message (a private folder in memory).
        #[qinvokable]
        #[cxx_name = "recordingUrl"]
        fn recording_url(self: &Messages) -> QString;
        #[qsignal]
        #[cxx_name = "fileOpened"]
        fn file_opened(self: Pin<&mut Messages>, id: QString, url: QString);
    }

    impl cxx_qt::Threading for Messages {}
    impl cxx_qt::Initialize for Messages {}
}

use std::collections::HashMap;
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::CoreEvent;
use nm_core::nostr_sdk::prelude::*;

use crate::app;

#[derive(Default)]
pub struct MessagesRust {
    conversations_json: QString,
    current: QString,
    title: QString,
    people_json: QString,
    request: bool,
    messages_json: QString,
    progress: QString,
    syncing: bool,
    sending: bool,
    error: QString,
    request_count: i32,
    unread_count: i32,
    /// Re-renders left while profiles are still arriving.
    retries: u8,
}

type Who = HashMap<PublicKey, (String, String, String)>;

async fn people_info(core: &std::sync::Arc<nm_core::Core>, people: &[PublicKey]) -> Who {
    core.fetch_missing_profiles(people.to_vec());
    core.profiles(people)
        .await
        .iter()
        .map(|p| {
            let name = nm_core::display_name(p).unwrap_or_default();
            let picture = Metadata::from_json(&p.content)
                .ok()
                .and_then(|m| m.picture)
                .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
                .unwrap_or_default();
            (p.pubkey, (name, picture, nm_core::avatar_shape(p).unwrap_or_default()))
        })
        .collect()
}

fn name_of(who: &Who, pk: &PublicKey) -> String {
    who.get(pk).map(|w| w.0.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| crate::rows::short_npub(pk))
}

fn title_for(who: &Who, people: &[PublicKey]) -> String {
    match people {
        [] => "Notes to yourself".into(),
        [one] => name_of(who, one),
        many => many.iter().map(|p| name_of(who, p)).collect::<Vec<_>>().join(", "),
    }
}

impl cxx_qt::Initialize for qobject::Messages {
    fn initialize(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut events = core.subscribe();
            loop {
                // Falling behind (a burst of events) skips some; it must not end
                // the listening for good.
                let ev = match events.recv().await {
                    Ok(ev) => ev,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                };
                if let CoreEvent::Messages { opened, total } = ev {
                    let ok = qt.queue(move |mut this| {
                        let text = if total > 0 && opened < total {
                            format!("Opening messages… {opened} of {total}")
                        } else {
                            String::new()
                        };
                        this.as_mut().rust_mut().progress = QString::from(text.as_str());
                        this.as_mut().changed();
                        this.as_mut().reload();
                    });
                    if ok.is_err() {
                        break;
                    }
                }
            }
        });
    }
}

impl qobject::Messages {
    pub fn mark_all_read(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            core.mark_all_conversations_read().await;
            let _ = qt.queue(|this| this.reload());
        });
    }

    /// Reload the list and the open conversation from the store.
    fn reload(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let current = self.current.to_string();
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut convs = core.conversations().await;
            // Looking at a conversation reads it.
            if let Some(c) = convs.iter_mut().find(|c| c.id == current) {
                if c.unread {
                    core.mark_conversation_read(&c.id, c.last_at).await;
                }
                c.unread = false;
            }
            let mut people: Vec<PublicKey> =
                convs.iter().flat_map(|c| c.people.iter().filter_map(|h| PublicKey::from_hex(h).ok())).collect();
            let current_people = nm_core::dms::conversation_people(&current);
            people.extend(current_people.iter().copied());
            let me = core.account().await;
            people.extend(me);
            people.sort();
            people.dedup();
            let who = people_info(&core, &people).await;
            // Pictures load by themselves only for you and people you
            // follow (someone you once answered isn't someone you follow).
            let near = crate::widget::trusted_set(&core).await;
            let list: Vec<serde_json::Value> = convs
                .iter()
                .map(|c| {
                    let ps: Vec<PublicKey> = c.people.iter().filter_map(|h| PublicKey::from_hex(h).ok()).collect();
                    let shown: Vec<PublicKey> = ps.iter().copied().filter(|p| Some(*p) != me).collect();
                    serde_json::json!({
                        "id": c.id,
                        "people": shown.iter().map(|p| {
                            let w = who.get(p).cloned().unwrap_or_default();
                            serde_json::json!({ "pubkey": p.to_hex(), "name": name_of(&who, p), "picture": w.1, "shape": w.2,
                                "followed": near.contains(p) })
                        }).collect::<Vec<_>>(),
                        "title": title_for(&who, &shown),
                        "last_text": c.last_text,
                        "last_at": c.last_at,
                        "last_mine": c.last_mine,
                        "count": c.count,
                        "request": c.request,
                        "unread": c.unread,
                    })
                })
                .collect();
            let requests = convs.iter().filter(|c| c.request).count() as i32;
            let unread = convs.iter().filter(|c| c.unread).count() as i32;
            let missing = people.iter().any(|p| who.get(p).is_none_or(|w| w.0.is_empty()));
            let (messages, title, request, members) = if current.is_empty() {
                (Vec::new(), String::new(), false, Vec::new())
            } else {
                let msgs = core.messages(&current, 500).await;
                let shown: Vec<PublicKey> = current_people.iter().copied().filter(|p| Some(*p) != me).collect();
                let request = convs.iter().find(|c| c.id == current).is_some_and(|c| c.request);
                let names: HashMap<PublicKey, String> = who.iter().map(|(k, v)| (*k, v.0.clone())).collect();
                let msgs: Vec<serde_json::Value> = msgs
                    .iter()
                    .map(|m| {
                        let sender = PublicKey::from_hex(&m.sender).ok();
                        let c = crate::content::parse_with_emoji(&m.text, &Default::default());
                        // Images in messages are links: nothing loads by itself.
                        let mut html = crate::content::to_styled(
                            &c.segs,
                            |k| names.get(k).cloned().filter(|n| !n.is_empty()),
                            false,
                        );
                        for img in &c.images {
                            if !html.is_empty() {
                                html.push_str("<br>");
                            }
                            html.push_str(&format!(
                                "<a href=\"{0}\" style=\"color:#010203;text-decoration:none\">🖼 {0}</a>",
                                crate::content::escape(img)
                            ));
                        }
                        serde_json::json!({
                            "id": m.id,
                            "sender": m.sender,
                            "name": sender.map(|s| name_of(&who, &s)).unwrap_or_default(),
                            "mine": m.mine,
                            "html": html,
                            "invoices": c.invoices,
                            "at": m.at,
                            "file_url": m.file_url,
                            "file_type": m.file_type,
                        })
                    })
                    .collect();
                let members: Vec<serde_json::Value> = shown
                    .iter()
                    .map(|p| {
                        let w = who.get(p).cloned().unwrap_or_default();
                        serde_json::json!({ "pubkey": p.to_hex(), "name": name_of(&who, p), "picture": w.1, "shape": w.2,
                                "followed": near.contains(p) })
                    })
                    .collect();
                (msgs, title_for(&who, &shown), request, members)
            };
            let _ = qt.queue(move |mut this| {
                if this.current.to_string() != current {
                    return;
                }
                {
                    let mut r = this.as_mut().rust_mut();
                    r.conversations_json = QString::from(serde_json::to_string(&list).unwrap_or_default().as_str());
                    r.messages_json = QString::from(serde_json::to_string(&messages).unwrap_or_default().as_str());
                    r.request_count = requests;
                    r.unread_count = unread;
                    if !title.is_empty() {
                        r.title = QString::from(title.as_str());
                    }
                    r.request = request;
                    r.people_json = QString::from(serde_json::to_string(&members).unwrap_or_default().as_str());
                }
                this.as_mut().changed();
                // Names still on their way: look again shortly (a few times).
                if missing && this.retries < 4 {
                    this.as_mut().rust_mut().retries += 1;
                    let qt = this.qt_thread();
                    app::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                        let _ = qt.queue(|this| this.reload());
                    });
                }
            });
        });
    }

    pub fn sync(mut self: Pin<&mut Self>) {
        if self.syncing {
            return;
        }
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().syncing = true;
        self.as_mut().changed();
        self.as_mut().reload();
        let qt = self.qt_thread();
        app::spawn(async move {
            core.sync_messages().await;
            let _ = qt.queue(|mut this| {
                this.as_mut().rust_mut().syncing = false;
                this.as_mut().rust_mut().progress = QString::default();
                this.as_mut().changed();
                this.reload();
            });
        });
    }

    pub fn start(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let in_use = core.messages_in_use().await;
            let _ = qt.queue(move |this| if in_use { this.sync() } else { this.reload() });
        });
    }

    pub fn open(mut self: Pin<&mut Self>, conversation: &QString) {
        // Accept a conversation id, a hex key or an npub.
        let raw = conversation.to_string();
        let id = match PublicKey::parse(raw.trim_start_matches("nostr:")) {
            Ok(pk) => pk.to_hex(),
            Err(_) => raw,
        };
        {
            let mut r = self.as_mut().rust_mut();
            r.current = QString::from(id.as_str());
            r.messages_json = QString::from("[]");
            r.title = QString::default();
            r.people_json = QString::from("[]");
            r.error = QString::default();
            r.retries = 0;
        }
        self.as_mut().changed();
        self.reload();
    }

    pub fn send(mut self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        let current = self.current.to_string();
        let to = nm_core::dms::conversation_people(&current);
        if text.trim().is_empty() || current.is_empty() || self.sending {
            return;
        }
        let Some(core) = app::core() else { return };
        {
            let mut r = self.as_mut().rust_mut();
            r.sending = true;
            r.error = QString::default();
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.send_message(&to, &text).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().sending = false;
                match result {
                    Ok(_) => this.as_mut().sent(),
                    Err(e) => this.as_mut().rust_mut().error = QString::from(e.to_string().as_str()),
                }
                this.as_mut().changed();
                this.reload();
            });
        });
    }

    pub fn send_file(mut self: Pin<&mut Self>, url: &QString) {
        let raw = url.to_string();
        let path = std::path::PathBuf::from(raw.strip_prefix("file://").unwrap_or(&raw));
        let current = self.current.to_string();
        let to = nm_core::dms::conversation_people(&current);
        if current.is_empty() || self.sending {
            return;
        }
        let Some(core) = app::core() else { return };
        {
            let mut r = self.as_mut().rust_mut();
            r.sending = true;
            r.error = QString::default();
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let result = match tokio::fs::read(&path).await {
                Ok(bytes) => core.send_file(&to, bytes, &name).await,
                Err(e) => Err(nm_core::CoreError::Publish(format!("couldn't read the file: {e}"))),
            };
            // A voice recording isn't kept once it's sent.
            if result.is_ok() && in_private_dir(&path) {
                let _ = tokio::fs::remove_file(&path).await;
            }
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().sending = false;
                match result {
                    Ok(_) => this.as_mut().sent(),
                    Err(e) => this.as_mut().rust_mut().error = QString::from(e.to_string().as_str()),
                }
                this.as_mut().changed();
                this.reload();
            });
        });
    }

    pub fn open_file(mut self: Pin<&mut Self>, id: &QString) {
        let Some(core) = app::core() else { return };
        let id = id.to_string();
        let current = self.current.to_string();
        self.as_mut().rust_mut().error = QString::default();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.open_dm_file(&current, &id).await;
            let _ = qt.queue(move |mut this| match result {
                Ok(path) => {
                    let url = format!("file://{}", path.display());
                    this.as_mut().file_opened(QString::from(id.as_str()), QString::from(url.as_str()));
                }
                Err(e) => {
                    this.as_mut().rust_mut().error = QString::from(e.to_string().as_str());
                    this.changed();
                }
            });
        });
    }

    pub fn recording_url(&self) -> QString {
        new_recording_url("ogg")
    }
}

/// A fresh file URL in the private folder to record into.
pub(crate) fn new_recording_url(ext: &str) -> QString {
    {
        let Some(dir) = private_dir() else { return QString::default() };
        let _ = std::fs::create_dir_all(&dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        let n: u64 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or_default();
        QString::from(format!("file://{}/voice-{n}.{ext}", dir.display()).as_str())
    }
}

/// The private folder for opened files and recordings (in memory).
pub(crate) fn private_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| std::path::PathBuf::from(d).join("nevermore-files"))
}

/// Whether a path really is inside the private folder: as the filesystem
/// resolves it (so "nevermore-files/../x" and links out of it don't pass).
pub(crate) fn in_private_dir(path: &std::path::Path) -> bool {
    let (Some(dir), Ok(path)) = (private_dir().and_then(|d| d.canonicalize().ok()), path.canonicalize()) else {
        return false;
    };
    path.starts_with(dir)
}
