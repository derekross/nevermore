//! `Vault`: the unlock screen's QML singleton, used only on a computer with
//! no system keyring. Opens (or creates) the passphrase vault and starts the
//! core with it; the passphrase never leaves this process.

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
        /// "unlock" (a vault exists) or "create" (first run).
        #[qproperty(QString, mode, READ, NOTIFY = changed)]
        #[qproperty(QString, error, READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = changed)]
        type Vault = super::VaultRust;

        #[qsignal]
        fn changed(self: Pin<&mut Vault>);
        /// The core is running: load the main window.
        #[qsignal]
        fn unlocked(self: Pin<&mut Vault>);

        #[qinvokable]
        fn unlock(self: Pin<&mut Vault>, passphrase: &QString);
    }

    impl cxx_qt::Threading for Vault {}
}

use core::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use zeroize::Zeroizing;

use crate::app;

pub struct VaultRust {
    mode: QString,
    error: QString,
    busy: bool,
}

impl Default for VaultRust {
    fn default() -> Self {
        Self { mode: QString::from(app::get().vault.unwrap_or("")), error: QString::default(), busy: false }
    }
}

impl qobject::Vault {
    pub fn unlock(mut self: Pin<&mut Self>, passphrase: &QString) {
        if self.busy {
            return;
        }
        let passphrase = Zeroizing::new(passphrase.to_string());
        {
            let mut r = self.as_mut().rust_mut();
            r.busy = true;
            r.error = QString::default();
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        // Key derivation takes a moment and starting the core blocks: off
        // the GUI thread.
        std::thread::spawn(move || {
            let result = app::unlock_vault(&passphrase);
            drop(passphrase);
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().busy = false;
                match result {
                    Ok(()) => {
                        // Before the main window loads anything.
                        if let Some(core) = app::core() {
                            crate::media_cache::apply_proxy(core.network_running());
                        }
                        this.as_mut().changed();
                        this.unlocked();
                    }
                    Err(e) => {
                        this.as_mut().rust_mut().error = QString::from(e.as_str());
                        this.changed();
                    }
                }
            });
        });
    }
}
