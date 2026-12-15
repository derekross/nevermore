//! `Rsvp`: answers to one calendar event (NIP-52), and answering it.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// {accepted, tentative, declined, mine}
        #[qproperty(QString, counts_json, cxx_name = "countsJson", READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        type Rsvp = super::RsvpRust;

        #[qsignal]
        fn changed(self: Pin<&mut Rsvp>);
        #[qinvokable]
        fn load(self: Pin<&mut Rsvp>, id: &QString);
        /// "accepted" | "tentative" | "declined"
        #[qinvokable]
        fn answer(self: Pin<&mut Rsvp>, id: &QString, status: &QString);
    }

    impl cxx_qt::Threading for Rsvp {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::nostr_sdk::prelude::*;

use crate::app;

#[derive(Default)]
pub struct RsvpRust {
    counts_json: QString,
    busy: bool,
    error: QString,
}

impl qobject::Rsvp {
    fn finish(self: Pin<&mut Self>, event: Event, error: String) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let counts = core.rsvps(&event).await;
            let json = serde_json::to_string(&counts).unwrap_or_default();
            let _ = qt.queue(move |mut this| {
                let mut r = this.as_mut().rust_mut();
                r.counts_json = QString::from(json.as_str());
                r.busy = false;
                r.error = QString::from(error.as_str());
                this.changed();
            });
        });
    }

    pub fn load(mut self: Pin<&mut Self>, id: &QString) {
        let Ok(id) = EventId::from_hex(&id.to_string()) else { return };
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            // Only for a calendar event (a recycled card can ask about the note it
            // was just handed, before it knows that note's kind).
            if let Some(e) = core.event(&id).await
                && matches!(e.kind.as_u16(), 31922 | 31923)
            {
                let _ = qt.queue(move |this| this.finish(e, String::new()));
            }
        });
    }

    pub fn answer(mut self: Pin<&mut Self>, id: &QString, status: &QString) {
        let Ok(id) = EventId::from_hex(&id.to_string()) else { return };
        let status = status.to_string();
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let Some(e) = core.event(&id).await else { return };
            let error = match core.rsvp(&e, &status).await {
                Ok(_) => String::new(),
                Err(err) => err.to_string(),
            };
            let _ = qt.queue(move |this| this.finish(e, error));
        });
    }
}
