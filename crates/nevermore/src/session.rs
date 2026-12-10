//! `Session`: sign-in state for QML. Signing in only ever goes through a
//! remote signer (bunker:// or nostrconnect://); there is no secret-key field.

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
        // "starting" | "unavailable" | "signedOut" | "connecting" | "signedIn"
        #[qproperty(QString, state, READ, NOTIFY = changed)]
        #[qproperty(QString, npub, READ, NOTIFY = changed)]
        #[qproperty(QString, message, READ, NOTIFY = changed)]
        #[qproperty(QString, connect_link, cxx_name = "connectLink", READ, NOTIFY = changed)]
        type Session = super::SessionRust;

        #[qsignal]
        fn changed(self: Pin<&mut Session>);

        #[qinvokable]
        #[cxx_name = "signInWithBunker"]
        fn sign_in_with_bunker(self: Pin<&mut Session>, link: &QString);

        #[qinvokable]
        #[cxx_name = "startConnect"]
        fn start_connect(self: Pin<&mut Session>);

        #[qinvokable]
        #[cxx_name = "signOut"]
        fn sign_out(self: Pin<&mut Session>);
    }

    impl cxx_qt::Threading for Session {}
    impl cxx_qt::Initialize for Session {}
}

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::CoreEvent;
use nm_core::nostr_sdk::prelude::{PublicKey, ToBech32};

use crate::app;

pub struct SessionRust {
    state: QString,
    npub: QString,
    message: QString,
    connect_link: QString,
}

impl Default for SessionRust {
    fn default() -> Self {
        Self {
            state: QString::from("starting"),
            npub: QString::default(),
            message: QString::default(),
            connect_link: QString::default(),
        }
    }
}

impl qobject::Session {
    fn set(mut self: Pin<&mut Self>, state: &str, message: &str) {
        {
            let mut r = self.as_mut().rust_mut();
            r.state = QString::from(state);
            r.message = QString::from(message);
            if state != "connecting" {
                r.connect_link = QString::default();
            }
        }
        self.changed();
    }

    fn set_account(mut self: Pin<&mut Self>, account: Option<PublicKey>) {
        let npub = account.and_then(|a| a.to_bech32().ok()).unwrap_or_default();
        self.as_mut().rust_mut().npub = QString::from(npub.as_str());
        match account {
            Some(_) => self.set("signedIn", ""),
            None => self.set("signedOut", ""),
        }
    }

    pub fn sign_in_with_bunker(mut self: Pin<&mut Self>, link: &QString) {
        let Some(core) = app::core() else { return };
        let link = link.to_string();
        self.as_mut().set("connecting", "Waiting for your signer to approve…");
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.sign_in_with_bunker(&link).await;
            let _ = qt.queue(move |this| match result {
                Ok(account) => this.set_account(Some(account)),
                Err(e) => this.set("signedOut", &e.to_string()),
            });
        });
    }

    pub fn start_connect(mut self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let pending = match core.begin_connection() {
            Ok(p) => p,
            Err(e) => return self.set("signedOut", &e.to_string()),
        };
        self.as_mut().rust_mut().connect_link = QString::from(pending.link().as_str());
        self.as_mut().set("connecting", "Approve Nevermore in your signer.");
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.finish_connection(pending).await;
            let _ = qt.queue(move |this| match result {
                Ok(account) => this.set_account(Some(account)),
                Err(e) => this.set("signedOut", &e.to_string()),
            });
        });
    }

    pub fn sign_out(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.sign_out().await;
            let _ = qt.queue(move |this| match result {
                Ok(()) => this.set_account(None),
                Err(e) => this.set("signedIn", &e.to_string()),
            });
        });
    }
}

impl cxx_qt::Initialize for qobject::Session {
    fn initialize(self: Pin<&mut Self>) {
        let core = match &app::get().core {
            Ok(core) => core.clone(),
            Err(e) => return self.set("unavailable", e),
        };
        // Test mode only: sign in with a throwaway bunker from the environment
        // (never argv). Ignored unless started with --ephemeral.
        if app::get().ephemeral
            && let Ok(link) = std::env::var("NEVERMORE_TEST_BUNKER")
        {
            return self.sign_in_with_bunker(&QString::from(link.as_str()));
        }
        let qt = self.qt_thread();
        // Reconnect the last account, then follow sign-in/out from anywhere.
        app::spawn(async move {
            let mut events = core.subscribe();
            let restored = core.restore_session().await;
            let _ = qt.queue(move |this| match restored {
                Ok(account) => this.set_account(account),
                Err(e) => this.set("signedOut", &format!("Couldn't reconnect to your signer: {e}")),
            });
            while let Ok(event) = events.recv().await {
                let update = match event {
                    CoreEvent::SignedIn(a) => Some(Some(a)),
                    CoreEvent::SignedOut => Some(None),
                    CoreEvent::Stored(_) => None,
                };
                if let Some(account) = update
                    && qt.queue(move |this| this.set_account(account)).is_err()
                {
                    break;
                }
            }
        });
    }
}
