//! `NoteDrafts`: note drafts for QML (NIP-37). Saved here while typing,
//! one encrypted copy on your relays when the composer closes.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        /// [NoteDraft as JSON], most recent first.
        #[qproperty(QString, list_json, cxx_name = "listJson", READ, NOTIFY = changed)]
        #[qproperty(i32, count, READ, NOTIFY = changed)]
        /// Looking for drafts on your relays.
        #[qproperty(bool, fetching, READ, NOTIFY = changed)]
        type NoteDrafts = super::NoteDraftsRust;

        #[qsignal]
        fn changed(self: Pin<&mut NoteDrafts>);
        /// Saving to relays (or deleting there) didn't work.
        #[qsignal]
        fn failed(self: Pin<&mut NoteDrafts>, message: QString);

        /// Read the list again (after signing in, or switching account).
        #[qinvokable]
        fn refresh(self: Pin<&mut NoteDrafts>);
        /// A new draft's address.
        #[qinvokable]
        #[cxx_name = "newId"]
        fn new_id(self: &NoteDrafts) -> QString;
        /// Save here only (no signer requests).
        #[qinvokable]
        fn save(self: Pin<&mut NoteDrafts>, draft: &QString);
        /// Save here and one encrypted copy on your relays.
        #[qinvokable]
        fn sync(self: Pin<&mut NoteDrafts>, draft: &QString);
        /// Delete it here and on your relays (posted or discarded).
        #[qinvokable]
        fn remove(self: Pin<&mut NoteDrafts>, d: &QString);
        /// Pick up drafts saved on your relays from other devices or apps.
        #[qinvokable]
        #[cxx_name = "fetchRemote"]
        fn fetch_remote(self: Pin<&mut NoteDrafts>);
    }

    impl cxx_qt::Threading for NoteDrafts {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::note_drafts::NoteDraft;

use crate::app;

#[derive(Default)]
pub struct NoteDraftsRust {
    list_json: QString,
    count: i32,
    fetching: bool,
}

fn parse(draft: &QString) -> Option<NoteDraft> {
    serde_json::from_str(&draft.to_string()).ok()
}

impl qobject::NoteDrafts {
    pub fn refresh(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let list = core.note_drafts().await;
            let n = list.len() as i32;
            let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.list_json = QString::from(json.as_str());
                    r.count = n;
                }
                this.changed();
            });
        });
    }

    pub fn new_id(&self) -> QString {
        QString::from(&nm_core::nostr_sdk::prelude::Keys::generate().public_key().to_hex()[..16])
    }

    pub fn save(self: Pin<&mut Self>, draft: &QString) {
        let (Some(core), Some(draft)) = (app::core(), parse(draft)) else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let _ = core.save_note_draft(draft).await;
            let _ = qt.queue(|this| this.refresh());
        });
    }

    pub fn sync(self: Pin<&mut Self>, draft: &QString) {
        let (Some(core), Some(draft)) = (app::core(), parse(draft)) else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.sync_note_draft(draft).await;
            let _ = qt.queue(move |mut this| {
                if let Err(e) = result {
                    this.as_mut().failed(QString::from(
                        format!("Draft kept here; couldn't save it to your relays: {e}").as_str(),
                    ));
                }
                this.refresh();
            });
        });
    }

    pub fn remove(self: Pin<&mut Self>, d: &QString) {
        let Some(core) = app::core() else { return };
        let d = d.to_string();
        if d.is_empty() {
            return;
        }
        let qt = self.qt_thread();
        app::spawn(async move {
            // Gone from the list at once; the relay copy is blanked after.
            let _ = core.forget_note_draft(&d).await;
            let _ = qt.queue(|this| this.refresh());
            if let Err(e) = core.delete_note_draft(&d).await {
                let _ = qt.queue(move |mut this| {
                    this.as_mut()
                        .failed(QString::from(format!("Couldn't delete the draft on your relays: {e}").as_str()));
                });
            }
        });
    }

    pub fn fetch_remote(mut self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        if self.fetching {
            return;
        }
        self.as_mut().rust_mut().fetching = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            core.fetch_relay_note_drafts().await;
            let _ = qt.queue(|mut this| {
                this.as_mut().rust_mut().fetching = false;
                this.refresh();
            });
        });
    }
}
