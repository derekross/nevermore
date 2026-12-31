//! `Constellation`: your web of trust as a picture. What is drawn comes from
//! nm-view; turning, zooming and drawing are in ConstellationView.qml.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The picture (`nm_view::constellation::sky`); "" until it's there.
        #[qproperty(QString, sky_json, cxx_name = "skyJson", READ, NOTIFY = sky_changed)]
        /// The selected person (`nm_view::constellation::standing`), or "".
        #[qproperty(QString, person_json, cxx_name = "personJson", READ, NOTIFY = person_changed)]
        /// People found by name.
        #[qproperty(QString, found_json, cxx_name = "foundJson", READ, NOTIFY = found_changed)]
        /// What the last refresh changed (`nm_view::constellation::changes`), or "".
        #[qproperty(QString, changes_json, cxx_name = "changesJson", READ, NOTIFY = changes_changed)]
        type Constellation = super::ConstellationRust;

        #[qsignal]
        #[cxx_name = "skyChanged"]
        fn sky_changed(self: Pin<&mut Constellation>);
        #[qsignal]
        #[cxx_name = "personChanged"]
        fn person_changed(self: Pin<&mut Constellation>);
        #[qsignal]
        #[cxx_name = "foundChanged"]
        fn found_changed(self: Pin<&mut Constellation>);
        #[qsignal]
        #[cxx_name = "changesChanged"]
        fn changes_changed(self: Pin<&mut Constellation>);

        /// Show the picture, and keep it current until `close`.
        #[qinvokable]
        fn open(self: Pin<&mut Constellation>);
        #[qinvokable]
        fn close(self: Pin<&mut Constellation>);
        /// Look someone up ("" for nobody). They're drawn if they weren't.
        #[qinvokable]
        fn select(self: Pin<&mut Constellation>, pubkey_hex: &QString);
        /// Where to put a picture that is about to be posted, or
        /// "" when there's nowhere.
        #[qinvokable]
        #[cxx_name = "pictureFile"]
        fn picture_file(self: &Constellation) -> QString;
        #[qinvokable]
        fn find(self: Pin<&mut Constellation>, name: &QString);
    }

    impl cxx_qt::Threading for Constellation {}
    impl cxx_qt::Initialize for Constellation {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::CoreEvent;
use nm_core::nostr_sdk::prelude::*;
use nm_view::constellation as view;

use crate::app;

#[derive(Default)]
pub struct ConstellationRust {
    sky_json: QString,
    person_json: QString,
    found_json: QString,
    changes_json: QString,
    shown: bool,
    selected: Option<PublicKey>,
    /// Someone who is drawn though they weren't picked: the last one looked up.
    include: Option<PublicKey>,
    /// Newer requests win: an answer to an older one is dropped.
    sky_run: u64,
    person_run: u64,
    find_run: u64,
}

impl cxx_qt::Initialize for qobject::Constellation {
    /// While it's open, the picture follows the web of trust: a new ranking,
    /// follows arriving, mutes.
    fn initialize(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut events = core.subscribe();
            loop {
                let account_changed = match events.recv().await {
                    Ok(CoreEvent::TrustUpdated) => false,
                    Ok(CoreEvent::SignedIn(_) | CoreEvent::SignedOut) => true,
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                };
                let ok = qt.queue(move |mut this| {
                    if account_changed {
                        // Nothing of the last account's stays.
                        this.as_mut().rust_mut().include = None;
                        this.as_mut().set_sky(QString::default());
                        this.as_mut().set_changes(QString::default());
                        this.as_mut().select(&QString::default());
                        this.as_mut().find(&QString::default());
                    }
                    if this.shown {
                        this.load();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        });
    }
}

impl qobject::Constellation {
    fn set_sky(mut self: Pin<&mut Self>, json: QString) {
        if self.sky_json != json {
            self.as_mut().rust_mut().sky_json = json;
            self.sky_changed();
        }
    }

    fn set_changes(mut self: Pin<&mut Self>, json: QString) {
        if self.changes_json != json {
            self.as_mut().rust_mut().changes_json = json;
            self.changes_changed();
        }
    }

    fn load(mut self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().sky_run += 1;
        let (run, include) = (self.sky_run, self.include);
        let qt = self.qt_thread();
        app::spawn(async move {
            // Names may still be arriving: look again a few times while
            // anyone is shown by key.
            for wait in [0, 3, 8, 15] {
                tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                let json = view::sky(&core, include).await.to_string();
                let changes = match view::changes(&core).await {
                    v if v.is_null() => String::new(),
                    v => v.to_string(),
                };
                let unnamed = [&json, &changes].iter().any(|j| j.contains("\"name\":\"npub1"));
                let (tx, rx) = tokio::sync::oneshot::channel();
                let ok = qt.queue(move |mut this| {
                    let current = this.shown && this.sky_run == run;
                    if current {
                        this.as_mut().set_sky(QString::from(json.as_str()));
                        this.set_changes(QString::from(changes.as_str()));
                    }
                    let _ = tx.send(current);
                });
                if ok.is_err() || !unnamed || !rx.await.unwrap_or(false) {
                    break;
                }
            }
        });
    }

    pub fn open(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().shown = true;
        self.load();
    }

    pub fn close(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().shown = false;
        self.as_mut().rust_mut().include = None;
        self.as_mut().select(&QString::default());
        self.find(&QString::default());
    }

    pub fn select(mut self: Pin<&mut Self>, pubkey_hex: &QString) {
        let hex = pubkey_hex.to_string();
        let pk = PublicKey::from_hex(&hex).ok();
        {
            let mut r = self.as_mut().rust_mut();
            r.selected = pk;
            r.person_run += 1;
            r.person_json = QString::default();
        }
        self.as_mut().person_changed();
        let (Some(pk), Some(core)) = (pk, app::core()) else { return };
        if !self.sky_json.to_string().contains(&hex) {
            self.as_mut().rust_mut().include = Some(pk);
            self.as_mut().load();
        }
        let run = self.person_run;
        let qt = self.qt_thread();
        app::spawn(async move {
            let json = match view::standing(&core, &pk).await {
                Ok(v) => v.to_string(),
                Err(e) => return tracing::warn!("couldn't look someone up in the web of trust: {e}"),
            };
            let _ = qt.queue(move |mut this| {
                if this.person_run == run {
                    this.as_mut().rust_mut().person_json = QString::from(json.as_str());
                    this.person_changed();
                }
            });
        });
    }

    // Beside pasted pictures, which go after a day (clipboard.rs).
    pub fn picture_file(&self) -> QString {
        let Some(data) = &app::get().data_dir else { return QString::default() };
        let dir = data.join("pasted");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            tracing::warn!("nowhere to put the picture: {e}");
            return QString::default();
        }
        QString::from(dir.join(format!("web-of-trust-{}.png", Timestamp::now().as_secs())).to_string_lossy().as_ref())
    }

    pub fn find(mut self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        self.as_mut().rust_mut().find_run += 1;
        let run = self.find_run;
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let json = if name.trim().is_empty() { "[]".into() } else { view::find(&core, &name).await.to_string() };
            let _ = qt.queue(move |mut this| {
                if this.find_run == run {
                    this.as_mut().rust_mut().found_json = QString::from(json.as_str());
                    this.found_changed();
                }
            });
        });
    }
}
