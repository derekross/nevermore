//! `LinkPreview`: one link's preview card for QML (title, site, picture),
//! and YouTube playback through yt-dlp.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, url, READ, WRITE, NOTIFY = changed)]
        #[qproperty(QString, site, READ, NOTIFY = changed)]
        #[qproperty(QString, title, READ, NOTIFY = changed)]
        #[qproperty(QString, description, READ, NOTIFY = changed)]
        #[qproperty(QString, image, READ, NOTIFY = changed)]
        #[qproperty(bool, youtube, READ, NOTIFY = changed)]
        /// A song or episode (Wavlake, Fountain, OnlyBoosts) that plays in the card: its audio.
        #[qproperty(QString, audio, READ, NOTIFY = changed)]
        /// An album's tracks, in order: [{title, audio}]. "" for anything else.
        #[qproperty(QString, tracks, READ, NOTIFY = changed)]
        /// "", "loading", "ready", "none" (no preview available).
        #[qproperty(QString, state, READ, NOTIFY = changed)]
        /// A playable stream for a YouTube link, once resolved.
        #[qproperty(QString, stream, READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        type LinkPreview = super::LinkPreviewRust;

        #[qsignal]
        fn changed(self: Pin<&mut LinkPreview>);
        /// Fetch the preview (contacts the site).
        #[qinvokable]
        fn load(self: Pin<&mut LinkPreview>);
        /// Forget the preview (the card now shows another link).
        #[qinvokable]
        fn clear(self: Pin<&mut LinkPreview>);
        /// Resolve the YouTube stream for the in-app player.
        #[qinvokable]
        fn play(self: Pin<&mut LinkPreview>);
    }

    impl cxx_qt::Threading for LinkPreview {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

use crate::app;

#[derive(Default)]
pub struct LinkPreviewRust {
    url: QString,
    site: QString,
    title: QString,
    description: QString,
    image: QString,
    youtube: bool,
    audio: QString,
    tracks: QString,
    state: QString,
    stream: QString,
    error: QString,
    /// The link the current state belongs to (cards are reused for others).
    loaded_for: String,
}

impl qobject::LinkPreview {
    pub fn clear(mut self: Pin<&mut Self>) {
        let url = self.url.to_string();
        {
            let mut r = self.as_mut().rust_mut();
            let keep_url = std::mem::take(&mut r.url);
            *r = LinkPreviewRust { url: keep_url, loaded_for: url, ..Default::default() };
        }
        self.changed();
    }

    pub fn load(mut self: Pin<&mut Self>) {
        let url = self.url.to_string();
        if self.loaded_for != url {
            self.as_mut().clear();
        }
        if url.is_empty() || !self.state.is_empty() {
            return;
        }
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().youtube = nm_core::links::youtube_id(&url).is_some();
        self.as_mut().rust_mut().state = QString::from("loading");
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let found = core.link_preview(&url).await;
            let _ = qt.queue(move |mut this| {
                if this.url.to_string() != url {
                    return;
                }
                {
                    let mut r = this.as_mut().rust_mut();
                    match found {
                        Some(p) => {
                            r.site = QString::from(&p.site);
                            r.title = QString::from(&p.title);
                            r.description = QString::from(&p.description);
                            r.image = QString::from(&p.image);
                            r.youtube = p.youtube;
                            r.audio = QString::from(&p.audio);
                            if !p.tracks.is_empty() {
                                r.tracks = QString::from(&serde_json::to_string(&p.tracks).unwrap_or_default());
                            }
                            r.state = QString::from("ready");
                        }
                        None => r.state = QString::from("none"),
                    }
                }
                this.changed();
            });
        });
    }

    pub fn play(mut self: Pin<&mut Self>) {
        let url = self.url.to_string();
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().error = QString::default();
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.youtube_stream(&url).await;
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    match result {
                        Ok(s) => r.stream = QString::from(&s),
                        Err(e) => r.error = QString::from(&e.to_string()),
                    }
                }
                this.changed();
            });
        });
    }
}
