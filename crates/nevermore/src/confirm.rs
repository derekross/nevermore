//! `SignConfirm`: sensitive changes (your profile, follow and mute lists,
//! relay lists, deletions) wait here for you to confirm them before they go
//! to your signer. The core decides what needs asking; the dialog shows the
//! plain-language lines and answers.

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
        #[qproperty(bool, pending, READ, NOTIFY = changed)]
        #[qproperty(QString, title, READ, NOTIFY = changed)]
        /// JSON array of lines.
        #[qproperty(QString, lines, READ, NOTIFY = changed)]
        type SignConfirm = super::SignConfirmRust;

        #[qsignal]
        fn changed(self: Pin<&mut SignConfirm>);

        /// Sign it (true) or don't (false).
        #[qinvokable]
        fn answer(self: Pin<&mut SignConfirm>, sign: bool);
    }

    impl cxx_qt::Threading for SignConfirm {}
    impl cxx_qt::Initialize for SignConfirm {}
}

use core::pin::Pin;
use std::collections::VecDeque;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::ConfirmRequest;

use crate::app;

#[derive(Default)]
pub struct SignConfirmRust {
    pending: bool,
    title: QString,
    lines: QString,
    /// The one shown, then any that arrived while it was open.
    queue: VecDeque<ConfirmRequest>,
}

impl qobject::SignConfirm {
    fn show_next(mut self: Pin<&mut Self>) {
        let (pending, title, lines) = match self.queue.front() {
            Some(r) => (true, r.change.title.clone(), serde_json::to_string(&r.change.lines).unwrap_or_default()),
            None => (false, String::new(), "[]".into()),
        };
        let mut r = self.as_mut().rust_mut();
        r.pending = pending;
        r.title = QString::from(&title);
        r.lines = QString::from(&lines);
        self.changed();
    }

    pub fn answer(mut self: Pin<&mut Self>, sign: bool) {
        if let Some(r) = self.as_mut().rust_mut().queue.pop_front() {
            let _ = r.reply.send(sign);
        }
        self.show_next();
    }
}

impl cxx_qt::Initialize for qobject::SignConfirm {
    fn initialize(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ConfirmRequest>();
        core.set_confirmer(tx);
        let qt = self.qt_thread();
        app::spawn(async move {
            while let Some(req) = rx.recv().await {
                let _ = qt.queue(move |mut this| {
                    let first = this.queue.is_empty();
                    this.as_mut().rust_mut().queue.push_back(req);
                    if first {
                        this.show_next();
                    }
                });
            }
        });
    }
}
