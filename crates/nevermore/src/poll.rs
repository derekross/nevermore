//! `Poll`: results of one NIP-88 poll, and voting in it.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// {counts: {id: n}, voters, mine: [id], ended}
        #[qproperty(QString, tally_json, cxx_name = "tallyJson", READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        type Poll = super::PollRust;

        #[qsignal]
        fn changed(self: Pin<&mut Poll>);
        #[qinvokable]
        fn load(self: Pin<&mut Poll>, id: &QString);
        /// `choices`: option ids, comma separated.
        #[qinvokable]
        fn vote(self: Pin<&mut Poll>, id: &QString, choices: &QString);
    }

    impl cxx_qt::Threading for Poll {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::nostr_sdk::prelude::*;

use crate::app;

#[derive(Default)]
pub struct PollRust {
    tally_json: QString,
    busy: bool,
    error: QString,
}

impl qobject::Poll {
    fn finish(self: Pin<&mut Self>, poll: Event, error: String) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let t = core.poll_tally(&poll).await;
            let json = serde_json::to_string(&t).unwrap_or_default();
            let _ = qt.queue(move |mut this| {
                let mut r = this.as_mut().rust_mut();
                r.tally_json = QString::from(json.as_str());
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
            // Only for a poll (a recycled card can ask about the note it
            // was just handed, before it knows that note's kind).
            if let Some(poll) = core.event(&id).await
                && poll.kind.as_u16() == 1068
            {
                let _ = qt.queue(move |this| this.finish(poll, String::new()));
            }
        });
    }

    pub fn vote(mut self: Pin<&mut Self>, id: &QString, choices: &QString) {
        let Ok(id) = EventId::from_hex(&id.to_string()) else { return };
        let picked: Vec<String> =
            choices.to_string().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let Some(poll) = core.event(&id).await else { return };
            let error = match core.vote(&poll, &picked).await {
                Ok(_) => String::new(),
                Err(e) => e.to_string(),
            };
            let _ = qt.queue(move |this| this.finish(poll, error));
        });
    }
}
