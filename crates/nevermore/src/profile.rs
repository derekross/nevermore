//! `Nav` resolves links to columns; `Profile` backs a profile header.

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
        type Nav = super::NavRust;

        /// `nostr:`/bech32 or `hashtag:` link → a column spec:
        /// "profile:<hex>", "thread:<hex>", "hashtag:<tag>", "secret" (a
        /// secret key was shared; never used), or "" if not understood.
        #[qinvokable]
        fn resolve(self: &Nav, link: &QString) -> QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, pubkey, READ, NOTIFY = changed)]
        #[qproperty(QString, npub, READ, NOTIFY = changed)]
        #[qproperty(QString, name, READ, NOTIFY = changed)]
        #[qproperty(QString, about, READ, NOTIFY = changed)]
        #[qproperty(QString, picture, READ, NOTIFY = changed)]
        #[qproperty(QString, nip05, READ, NOTIFY = changed)]
        #[qproperty(QString, website, READ, NOTIFY = changed)]
        #[qproperty(bool, followed, READ, NOTIFY = changed)]
        #[qproperty(bool, is_me, cxx_name = "isMe", READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        type Profile = super::ProfileRust;

        #[qsignal]
        fn changed(self: Pin<&mut Profile>);

        /// Load a profile by hex pubkey and keep it up to date.
        #[qinvokable]
        fn load(self: Pin<&mut Profile>, pubkey_hex: &QString);

        #[qinvokable]
        #[cxx_name = "toggleFollow"]
        fn toggle_follow(self: Pin<&mut Profile>);
    }

    impl cxx_qt::Threading for Profile {}
}

use core::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::nostr_sdk::prelude::*;
use nm_core::{CoreEvent, LinkTarget, resolve_link};
use tokio::sync::broadcast::error::RecvError;

use crate::app;

#[derive(Default)]
pub struct NavRust;

impl qobject::Nav {
    pub fn resolve(&self, link: &QString) -> QString {
        let link = link.to_string();
        if let Some(tag) = link.strip_prefix("hashtag:") {
            return QString::from(format!("hashtag:{}", tag.to_lowercase()).as_str());
        }
        let spec = match resolve_link(&link) {
            Some(LinkTarget::Profile { pubkey, .. }) => format!("profile:{}", pubkey.to_hex()),
            Some(LinkTarget::Event { id, .. }) => format!("thread:{}", id.to_hex()),
            Some(LinkTarget::SecretKey) => "secret".into(),
            // Articles and other addresses open in M4.
            Some(LinkTarget::Address(_)) | None => String::new(),
        };
        QString::from(spec.as_str())
    }
}

#[derive(Default)]
pub struct ProfileRust {
    pubkey: QString,
    npub: QString,
    name: QString,
    about: QString,
    picture: QString,
    nip05: QString,
    website: QString,
    followed: bool,
    is_me: bool,
    busy: bool,
    task: Option<tokio::task::AbortHandle>,
}

/// Only http(s) URLs reach QML image sources and links.
fn web_url(s: Option<String>) -> String {
    s.filter(|u| u.starts_with("https://") || u.starts_with("http://")).unwrap_or_default()
}

impl qobject::Profile {
    fn apply(mut self: Pin<&mut Self>, profile: Option<Event>, followed: Option<bool>, is_me: bool) {
        {
            let mut r = self.as_mut().rust_mut();
            if let Some(p) = profile {
                let meta = Metadata::from_json(&p.content).unwrap_or_default();
                let name = nm_core::display_name(&p).unwrap_or_default();
                r.name = QString::from(name.as_str());
                let about: String = meta.about.unwrap_or_default().chars().take(2000).collect();
                r.about = QString::from(about.as_str());
                r.picture = QString::from(web_url(meta.picture).as_str());
                r.website = QString::from(web_url(meta.website).as_str());
                r.nip05 = QString::from(meta.nip05.unwrap_or_default().chars().take(100).collect::<String>().as_str());
            }
            if let Some(f) = followed {
                r.followed = f;
            }
            r.is_me = is_me;
        }
        self.changed();
    }

    pub fn load(mut self: Pin<&mut Self>, pubkey_hex: &QString) {
        let Ok(pk) = PublicKey::from_hex(&pubkey_hex.to_string()) else { return };
        let Some(core) = app::core() else { return };
        if let Some(old) = self.as_mut().rust_mut().task.take() {
            old.abort();
        }
        {
            let mut r = self.as_mut().rust_mut();
            r.pubkey = QString::from(pk.to_hex().as_str());
            r.npub = QString::from(pk.to_bech32().unwrap_or_default().as_str());
            r.name = QString::default();
            r.about = QString::default();
            r.picture = QString::default();
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        let handle = app::spawn(async move {
            let mut events = core.subscribe();
            let me = core.account().await;
            let followed = match me {
                Some(me) => core.follows(&me).await.contains(&pk),
                None => false,
            };
            let profile = core.profiles(&[pk]).await.into_iter().next();
            let is_me = me == Some(pk);
            if qt.queue(move |this| this.apply(profile, Some(followed), is_me)).is_err() {
                return;
            }
            loop {
                match events.recv().await {
                    Ok(CoreEvent::Stored(batch)) => {
                        let newest = batch
                            .into_iter()
                            .filter(|e| e.kind == Kind::Metadata && e.pubkey == pk)
                            .max_by_key(|e| e.created_at);
                        let mine = me.is_some();
                        if let Some(p) = newest
                            && qt.queue(move |this| this.apply(Some(p), None, is_me && mine)).is_err()
                        {
                            break;
                        }
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                }
            }
        });
        self.as_mut().rust_mut().task = Some(handle);
    }

    pub fn toggle_follow(mut self: Pin<&mut Self>) {
        if self.busy {
            return;
        }
        let Ok(pk) = PublicKey::from_hex(&self.pubkey.to_string()) else { return };
        let Some(core) = app::core() else { return };
        let follow = !self.followed;
        self.as_mut().rust_mut().busy = true;
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.set_following(&pk, follow).await;
            if let Err(e) = &result {
                tracing::warn!("follow change failed: {e}");
            }
            let ok = result.is_ok();
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.busy = false;
                    if ok {
                        r.followed = follow;
                    }
                }
                this.as_mut().changed();
            });
        });
    }
}
