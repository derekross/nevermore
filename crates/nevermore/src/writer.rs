//! `Writer`: the article editor's side in Rust: drafts (local, and NIP-37
//! on relays), live preview, publishing.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// [{d, title, summary, saved_at, published_at}]
        #[qproperty(QString, drafts_json, cxx_name = "draftsJson", READ, NOTIFY = changed)]
        /// The draft being edited (ArticleDraft as JSON), after open/edit.
        #[qproperty(QString, draft_json, cxx_name = "draftJson", READ, NOTIFY = loaded)]
        #[qproperty(QString, status, READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        type Writer = super::WriterRust;

        #[qsignal]
        fn changed(self: Pin<&mut Writer>);
        /// A draft was opened: read `draftJson` into the form.
        #[qsignal]
        fn loaded(self: Pin<&mut Writer>);
        /// Saved locally; `d` is the draft's (possibly new) address.
        #[qsignal]
        fn saved(self: Pin<&mut Writer>, d: QString);
        /// Published: open it with this spec.
        #[qsignal]
        fn published(self: Pin<&mut Writer>, spec: QString);

        #[qinvokable]
        fn refresh(self: Pin<&mut Writer>);
        /// Pull drafts saved on your relays from other devices.
        #[qinvokable]
        fn fetch_remote(self: Pin<&mut Writer>);
        #[qinvokable]
        fn open(self: Pin<&mut Writer>, d: &QString);
        /// Edit a published article (an article spec: id or address).
        #[qinvokable]
        fn edit(self: Pin<&mut Writer>, spec: &QString);
        #[qinvokable]
        fn save(self: Pin<&mut Writer>, draft: &QString);
        #[qinvokable]
        fn save_to_relays(self: Pin<&mut Writer>, draft: &QString);
        #[qinvokable]
        fn publish(self: Pin<&mut Writer>, draft: &QString);
        #[qinvokable]
        fn remove(self: Pin<&mut Writer>, d: &QString);
        /// The body rendered like the reader shows it (blocks JSON).
        #[qinvokable]
        fn preview(self: &Writer, markdown: &QString) -> QString;
        /// Upload a picture (a file URL) to your Blossom servers; answers
        /// with `uploaded(url, purpose)`. `purpose` is passed back as is
        /// ("banner" or "inline").
        #[qinvokable]
        fn upload(self: Pin<&mut Writer>, file_url: &QString, purpose: &QString);
        /// Upload the picture on the clipboard, if there is one (false: paste
        /// it as text).
        #[qinvokable]
        #[cxx_name = "pasteImage"]
        fn paste_image(self: Pin<&mut Writer>, purpose: &QString) -> bool;
        #[qsignal]
        fn uploaded(self: Pin<&mut Writer>, url: QString, purpose: QString);
    }

    impl cxx_qt::Threading for Writer {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::writing::ArticleDraft;

use crate::app;

#[derive(Default)]
pub struct WriterRust {
    drafts_json: QString,
    draft_json: QString,
    status: QString,
    busy: bool,
    error: QString,
}

fn parse(draft: &QString) -> Option<ArticleDraft> {
    serde_json::from_str(&draft.to_string()).ok()
}

impl qobject::Writer {
    fn set_status(mut self: Pin<&mut Self>, status: &str, error: &str, busy: bool) {
        {
            let mut r = self.as_mut().rust_mut();
            r.status = QString::from(status);
            r.error = QString::from(error);
            r.busy = busy;
        }
        self.changed();
    }

    pub fn refresh(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let list: Vec<serde_json::Value> = core
                .drafts()
                .await
                .iter()
                .map(|d| {
                    serde_json::json!({ "d": d.d, "title": d.title, "summary": d.summary,
                        "saved_at": d.saved_at, "published_at": d.published_at })
                })
                .collect();
            let json = serde_json::to_string(&list).unwrap_or_default();
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().drafts_json = QString::from(json.as_str());
                this.changed();
            });
        });
    }

    pub fn fetch_remote(mut self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        self.as_mut().set_status("Looking for drafts on your relays…", "", true);
        let qt = self.qt_thread();
        app::spawn(async move {
            let n = core.fetch_relay_drafts().await;
            let _ = qt.queue(move |mut this| {
                let msg = match n {
                    0 => "No newer drafts on your relays.".to_string(),
                    1 => "Found 1 draft.".to_string(),
                    n => format!("Found {n} drafts."),
                };
                this.as_mut().set_status(&msg, "", false);
                this.refresh();
            });
        });
    }

    fn load(self: Pin<&mut Self>, draft: ArticleDraft) {
        let json = serde_json::to_string(&draft).unwrap_or_default();
        let mut this = self;
        this.as_mut().rust_mut().draft_json = QString::from(json.as_str());
        this.as_mut().loaded();
    }

    pub fn open(self: Pin<&mut Self>, d: &QString) {
        let Some(core) = app::core() else { return };
        let d = d.to_string();
        let qt = self.qt_thread();
        app::spawn(async move {
            if let Some(draft) = core.draft(&d).await {
                let _ = qt.queue(move |this| this.load(draft));
            }
        });
    }

    pub fn edit(mut self: Pin<&mut Self>, spec: &QString) {
        let Some(core) = app::core() else { return };
        let Some(at) = nm_core::articles::ArticleRef::parse(&spec.to_string()) else { return };
        self.as_mut().set_status("Opening the article…", "", true);
        let qt = self.qt_thread();
        app::spawn(async move {
            let me = core.account().await;
            let found = core.article(&at).await;
            let _ = qt.queue(move |mut this| match found {
                Some(e) if Some(e.pubkey) == me => {
                    // A local draft of it wins (unsaved edits).
                    let draft = ArticleDraft::from_event(&e);
                    this.as_mut().set_status("", "", false);
                    let d = draft.d.clone();
                    let qt = this.qt_thread();
                    app::spawn(async move {
                        let local = core.draft(&d).await;
                        let _ = qt.queue(move |this| this.load(local.unwrap_or(draft)));
                    });
                }
                Some(_) => this.set_status("", "You can only edit your own articles.", false),
                None => this.set_status("", "Couldn't find the article.", false),
            });
        });
    }

    pub fn save(self: Pin<&mut Self>, draft: &QString) {
        let (Some(core), Some(draft)) = (app::core(), parse(draft)) else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.save_draft(draft).await;
            let _ = qt.queue(move |mut this| match result {
                Ok(d) => {
                    let when = chrono_like_now();
                    this.as_mut().set_status(&format!("Saved on this computer at {when}"), "", false);
                    this.as_mut().saved(QString::from(d.d.as_str()));
                    this.refresh();
                }
                Err(e) => this.set_status("", &e.to_string(), false),
            });
        });
    }

    pub fn save_to_relays(mut self: Pin<&mut Self>, draft: &QString) {
        let (Some(core), Some(draft)) = (app::core(), parse(draft)) else { return };
        self.as_mut().set_status("Encrypting the draft for your relays…", "", true);
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.sync_draft(&draft).await;
            let _ = qt.queue(move |mut this| match result {
                Ok(p) => {
                    // Publishing answers at the first relay's yes, so there's
                    // no count to give: the others are still being sent to.
                    let msg = if p.accepted_by == 0 {
                        "Draft saved here, but no relay has accepted it yet."
                    } else {
                        "Draft saved to your relays (encrypted, only you can read it)."
                    };
                    this.as_mut().set_status(msg, "", false);
                    this.refresh();
                }
                Err(e) => this.set_status("", &e.to_string(), false),
            });
        });
    }

    pub fn publish(mut self: Pin<&mut Self>, draft: &QString) {
        let (Some(core), Some(draft)) = (app::core(), parse(draft)) else { return };
        self.as_mut().set_status("Publishing…", "", true);
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.publish_article(&draft).await;
            let _ = qt.queue(move |mut this| match result {
                Ok(p) => {
                    let spec =
                        format!("30023:{}:{}", p.event.pubkey.to_hex(), p.event.tags.identifier().unwrap_or_default());
                    let msg = if p.accepted_by == 0 {
                        "Saved here, but no relay has accepted it yet."
                    } else {
                        "Published to your relays."
                    };
                    this.as_mut().set_status(msg, "", false);
                    this.as_mut().published(QString::from(spec.as_str()));
                    this.refresh();
                }
                Err(e) => this.set_status("", &e.to_string(), false),
            });
        });
    }

    pub fn remove(self: Pin<&mut Self>, d: &QString) {
        let Some(core) = app::core() else { return };
        let d = d.to_string();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.delete_draft(&d).await;
            let _ = qt.queue(move |mut this| {
                match result {
                    Ok(()) => this.as_mut().set_status("Draft deleted.", "", false),
                    Err(e) => this.as_mut().set_status("", &e.to_string(), false),
                }
                this.refresh();
            });
        });
    }

    pub fn preview(&self, markdown: &QString) -> QString {
        let blocks = crate::markdown::render(&markdown.to_string(), |_| None);
        QString::from(serde_json::to_string(&blocks).unwrap_or_default().as_str())
    }
}

/// Local time as HH:MM, without a date library.
impl qobject::Writer {
    pub fn upload(mut self: Pin<&mut Self>, file_url: &QString, purpose: &QString) {
        let raw = file_url.to_string();
        let path = crate::actions::percent_decode(raw.strip_prefix("file://").unwrap_or(&raw));
        let purpose = purpose.to_string();
        let Some(core) = app::core() else { return };
        if path.is_empty() || self.busy {
            return;
        }
        let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.as_mut().set_status(&format!("Uploading {name}… (your signer may ask)"), "", true);
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = match tokio::fs::read(&path).await {
                Ok(bytes) if bytes.len() <= 100 * 1024 * 1024 => {
                    core.upload(bytes, &name).await.map_err(|e| e.to_string())
                }
                Ok(_) => Err("it's over 100 MB".to_string()),
                Err(e) => Err(format!("couldn't read it: {e}")),
            };
            let _ = qt.queue(move |mut this| match result {
                Ok(up) => {
                    this.as_mut().set_status("Uploaded", "", false);
                    this.as_mut().uploaded(QString::from(up.url.as_str()), QString::from(purpose.as_str()));
                }
                Err(e) => this.set_status("", &format!("Couldn't upload {name}: {e}"), false),
            });
        });
    }

    pub fn paste_image(mut self: Pin<&mut Self>, purpose: &QString) -> bool {
        let Some(data) = app::get().data_dir.clone() else { return false };
        let files: Vec<String> = serde_json::from_str(&crate::clipboard::media(&data)).unwrap_or_default();
        let Some(first) = files.into_iter().next() else { return false };
        if self.busy {
            self.as_mut().set_status("", "Wait for the upload to finish, then paste again", false);
            return true;
        }
        self.as_mut().upload(&QString::from(first.as_str()), purpose);
        true
    }
}

fn chrono_like_now() -> String {
    let now = cxx_qt_lib::QTime::current_time();
    format!("{:02}:{:02}", now.hour(), now.minute())
}
