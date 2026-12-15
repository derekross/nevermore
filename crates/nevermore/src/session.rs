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
        /// The signed-in account's public key in hex ("" when signed out).
        #[qproperty(QString, hex, READ, NOTIFY = changed)]
        #[qproperty(QString, message, READ, NOTIFY = changed)]
        #[qproperty(QString, connect_link, cxx_name = "connectLink", READ, NOTIFY = changed)]
        /// The connect link as a QR code: an SVG path on a `connectQrSize` grid.
        #[qproperty(QString, connect_qr, cxx_name = "connectQr", READ, NOTIFY = changed)]
        #[qproperty(i32, connect_qr_size, cxx_name = "connectQrSize", READ, NOTIFY = changed)]
        /// Settings data as JSON arrays (see nm_core::AccountInfo / RelayInfo).
        #[qproperty(QString, accounts_json, cxx_name = "accountsJson", READ, NOTIFY = settings_changed)]
        #[qproperty(QString, relays_json, cxx_name = "relaysJson", READ, NOTIFY = settings_changed)]
        /// Your relay lists (nm_core::RelayConfig) as JSON.
        #[qproperty(QString, relay_config_json, cxx_name = "relayConfigJson", READ, NOTIFY = settings_changed)]
        /// The relay-list change in progress: "<list>|<url>", or "".
        #[qproperty(QString, relay_pending, cxx_name = "relayPending", READ, NOTIFY = changed)]
        /// The last relay-list change that failed: "<list>|<why>", or "".
        #[qproperty(QString, relay_error, cxx_name = "relayError", READ, NOTIFY = changed)]
        /// NIP-11 information by relay URL (Settings › Relays).
        #[qproperty(QString, relay_details_json, cxx_name = "relayDetailsJson", READ, NOTIFY = settings_changed)]
        /// NIP-42 sign-in: {"requests": [url], "allowed": [url]}.
        #[qproperty(QString, relay_auth_json, cxx_name = "relayAuthJson", READ, NOTIFY = settings_changed)]
        /// Spell check: {"languages": [...], "setting": "", "active": "en_US"|null}.
        #[qproperty(QString, spell_json, cxx_name = "spellJson", READ, NOTIFY = settings_changed)]
        /// Proxy settings: {"mode": "off"|"all"|"onion", "proxy": "ip:port",
        /// "running": the mode in use since startup}.
        #[qproperty(QString, network_json, cxx_name = "networkJson", READ, NOTIFY = settings_changed)]
        /// Why the last proxy change wasn't saved (empty when it was).
        #[qproperty(QString, network_error, cxx_name = "networkError", READ, NOTIFY = settings_changed)]
        /// Running with the proxy set to "Everything": what can't go
        /// through it (video, voice notes, audio rooms) isn't loaded.
        #[qproperty(bool, proxy_everything, cxx_name = "proxyEverything", READ, NOTIFY = settings_changed)]
        /// Says a relay-list change worked (shown briefly).
        #[qproperty(QString, relay_done, cxx_name = "relayDone", READ, NOTIFY = changed)]
        type Session = super::SessionRust;

        #[qsignal]
        fn changed(self: Pin<&mut Session>);

        #[qsignal]
        #[cxx_name = "settingsChanged"]
        fn settings_changed(self: Pin<&mut Session>);

        /// Reload accounts and relay status into accountsJson / relaysJson.
        #[qinvokable]
        #[cxx_name = "refreshSettings"]
        fn refresh_settings(self: Pin<&mut Session>);

        #[qinvokable]
        #[cxx_name = "switchAccount"]
        fn switch_account(self: Pin<&mut Session>, pubkey_hex: &QString);

        /// Fetch (or read from the day-old cache) what your relays say about
        /// themselves (NIP-11). `refresh` skips the cache.
        #[qinvokable]
        #[cxx_name = "loadRelayDetails"]
        fn load_relay_details(self: Pin<&mut Session>, refresh: bool);
        /// Allow (or stop allowing) a relay to have you sign in (NIP-42).
        #[qinvokable]
        #[cxx_name = "setRelayAuth"]
        fn set_relay_auth(self: Pin<&mut Session>, url: &QString, allow: bool);
        /// Where else to sign in when asked: "allowed", "mine" or "any".
        #[qinvokable]
        #[cxx_name = "setRelayAuthPolicy"]
        fn set_relay_auth_policy(self: Pin<&mut Session>, policy: &QString);
        #[qinvokable]
        #[cxx_name = "loadSpell"]
        fn load_spell(self: Pin<&mut Session>);
        /// "" (the system's language), "off", or a dictionary ("de_DE").
        #[qinvokable]
        #[cxx_name = "setSpellLanguage"]
        fn set_spell_language(self: Pin<&mut Session>, language: &QString);
        /// Save proxy settings (they apply after a restart).
        #[qinvokable]
        #[cxx_name = "setNetwork"]
        fn set_network(self: Pin<&mut Session>, mode: &QString, proxy: &QString);
        #[qinvokable]
        #[cxx_name = "loadNetwork"]
        fn load_network(self: Pin<&mut Session>);

        #[qinvokable]
        #[cxx_name = "addRelay"]
        fn add_relay(self: Pin<&mut Session>, url: &QString);

        #[qinvokable]
        #[cxx_name = "removeRelay"]
        fn remove_relay(self: Pin<&mut Session>, url: &QString);

        /// Add or remove a relay in a list: "outbox", "inbox", "dm",
        /// "search", "broadcast", "indexer".
        #[qinvokable]
        #[cxx_name = "editRelayList"]
        fn edit_relay_list(self: Pin<&mut Session>, list: &QString, url: &QString, add: bool);

        #[qinvokable]
        #[cxx_name = "signInWithBunker"]
        fn sign_in_with_bunker(self: Pin<&mut Session>, link: &QString);

        #[qinvokable]
        #[cxx_name = "startConnect"]
        fn start_connect(self: Pin<&mut Session>);

        /// Stop waiting for a signer; a late approval won't sign in.
        #[qinvokable]
        #[cxx_name = "cancelConnect"]
        fn cancel_connect(self: Pin<&mut Session>);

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
    hex: QString,
    message: QString,
    connect_link: QString,
    connect_qr: QString,
    connect_qr_size: i32,
    pending: Option<tokio::task::AbortHandle>,
    accounts_json: QString,
    relays_json: QString,
    relay_config_json: QString,
    relay_pending: QString,
    relay_details_json: QString,
    relay_auth_json: QString,
    spell_json: QString,
    network_json: QString,
    network_error: QString,
    proxy_everything: bool,
    relay_error: QString,
    relay_done: QString,
}

/// Whether this run sends everything through the proxy (as set when it
/// started: the setting applies after a restart).
pub fn proxy_everything() -> bool {
    use nm_core::network::{NetworkSettings, ProxyMode};
    let running = match app::core() {
        Some(core) => core.network_running().clone(),
        None => match app::get().data_dir.as_deref() {
            Some(dir) => NetworkSettings::load(dir),
            None => return false,
        },
    };
    running.mode == ProxyMode::All && running.address().is_some()
}

impl Default for SessionRust {
    fn default() -> Self {
        Self {
            state: QString::from("starting"),
            npub: QString::default(),
            hex: QString::default(),
            message: QString::default(),
            connect_link: QString::default(),
            connect_qr: QString::default(),
            connect_qr_size: 0,
            pending: None,
            accounts_json: QString::from("[]"),
            relays_json: QString::from("[]"),
            relay_config_json: QString::from("{}"),
            relay_pending: QString::default(),
            relay_details_json: QString::from("{}"),
            relay_auth_json: QString::from("{}"),
            spell_json: QString::from("{}"),
            network_json: QString::from("{}"),
            network_error: QString::default(),
            proxy_everything: proxy_everything(),
            relay_error: QString::default(),
            relay_done: QString::default(),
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
                r.connect_qr = QString::default();
                r.connect_qr_size = 0;
            }
        }
        self.changed();
    }

    fn set_account(mut self: Pin<&mut Self>, account: Option<PublicKey>) {
        let hex = account.map(|a| a.to_hex()).unwrap_or_default();
        self.as_mut().rust_mut().hex = QString::from(hex.as_str());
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
        let handle = app::spawn(async move {
            let result = core.sign_in_with_bunker(&link).await;
            let _ = qt.queue(move |this| match result {
                Ok(account) => this.set_account(Some(account)),
                Err(e) => {
                    let back = this.fallback_state();
                    this.set(back, &e.to_string())
                }
            });
        });
        self.as_mut().rust_mut().pending = Some(handle);
    }

    pub fn start_connect(mut self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let pending = match core.begin_connection() {
            Ok(p) => p,
            Err(e) => return self.set("signedOut", &e.to_string()),
        };
        let link = pending.link();
        {
            let mut r = self.as_mut().rust_mut();
            r.connect_link = QString::from(link.as_str());
            if let Some((path, size)) = crate::qr::svg_path(&link) {
                r.connect_qr = QString::from(path.as_str());
                r.connect_qr_size = size as i32;
            }
        }
        self.as_mut().set("connecting", "Approve Nevermore in your signer.");
        let qt = self.qt_thread();
        let handle = app::spawn(async move {
            let result = core.finish_connection(pending).await;
            let _ = qt.queue(move |this| match result {
                Ok(account) => this.set_account(Some(account)),
                Err(e) => {
                    let back = this.fallback_state();
                    this.set(back, &e.to_string())
                }
            });
        });
        self.as_mut().rust_mut().pending = Some(handle);
    }

    pub fn refresh_settings(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let accounts = serde_json::to_string(&core.account_list().await).unwrap_or_else(|_| "[]".into());
            let relays = serde_json::to_string(&core.relay_list().await).unwrap_or_else(|_| "[]".into());
            let config = serde_json::to_string(&core.relay_config().await).unwrap_or_else(|_| "{}".into());
            let _ = qt.queue(move |mut this| {
                // (Asked every couple of seconds while Settings is open:
                // only say so when something changed.)
                let (accounts, relays, config) =
                    (QString::from(accounts.as_str()), QString::from(relays.as_str()), QString::from(config.as_str()));
                if this.accounts_json == accounts && this.relays_json == relays && this.relay_config_json == config {
                    return;
                }
                {
                    let mut r = this.as_mut().rust_mut();
                    r.accounts_json = accounts;
                    r.relays_json = relays;
                    r.relay_config_json = config;
                }
                this.settings_changed();
            });
        });
    }

    pub fn load_relay_details(self: Pin<&mut Self>, refresh: bool) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            // Your lists (not blocked relays: those are never contacted) and
            // the relays you connect to on purpose.
            let c = core.relay_config().await;
            let mut urls: Vec<String> =
                [c.outbox, c.inbox, c.dm, c.search, c.broadcast, c.indexer].into_iter().flatten().collect();
            urls.extend(core.relay_list().await.into_iter().filter(|r| r.role != "outbox").map(|r| r.url));
            urls.retain(|u| !c.blocked.contains(u));
            let details = core.relay_info(&urls, refresh).await;
            let json = serde_json::to_string(&details).unwrap_or_else(|_| "{}".into());
            let auth = auth_json(&core).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().relay_details_json = QString::from(json.as_str());
                this.as_mut().rust_mut().relay_auth_json = QString::from(auth.as_str());
                this.settings_changed();
            });
        });
    }

    pub fn load_network(mut self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let json = network_json(&core);
        self.as_mut().rust_mut().network_json = QString::from(json.as_str());
        self.settings_changed();
    }

    pub fn set_network(mut self: Pin<&mut Self>, mode: &QString, proxy: &QString) {
        use nm_core::network::{NetworkSettings, ProxyMode};
        let Some(core) = app::core() else { return };
        let mode = match mode.to_string().as_str() {
            "all" => ProxyMode::All,
            "onion" => ProxyMode::Onion,
            _ => ProxyMode::Off,
        };
        let result = core.set_network_settings(NetworkSettings { mode, proxy: proxy.to_string().trim().to_string() });
        let error = result.err().map(|e| e.to_string()).unwrap_or_default();
        let json = network_json(&core);
        {
            let mut r = self.as_mut().rust_mut();
            r.network_error = QString::from(error.as_str());
            r.network_json = QString::from(json.as_str());
        }
        self.settings_changed();
    }

    pub fn set_relay_auth(self: Pin<&mut Self>, url: &QString, allow: bool) {
        let Some(core) = app::core() else { return };
        let url = url.to_string();
        let qt = self.qt_thread();
        app::spawn(async move {
            if let Err(e) = core.set_relay_auth(&url, allow).await {
                tracing::warn!("couldn't change relay sign-in: {e}");
            }
            let auth = auth_json(&core).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().relay_auth_json = QString::from(auth.as_str());
                this.settings_changed();
            });
        });
    }

    pub fn load_spell(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let json = spell_json(&core).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().spell_json = QString::from(json.as_str());
                this.settings_changed();
            });
        });
    }

    pub fn set_spell_language(self: Pin<&mut Self>, language: &QString) {
        let Some(core) = app::core() else { return };
        let language = language.to_string();
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.spell_language = language;
            if let Err(e) = core.set_prefs(prefs).await {
                tracing::warn!("couldn't change the spell check language: {e}");
            }
            let json = spell_json(&core).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().spell_json = QString::from(json.as_str());
                this.settings_changed();
            });
        });
    }

    pub fn set_relay_auth_policy(self: Pin<&mut Self>, policy: &QString) {
        let Some(core) = app::core() else { return };
        let policy = nm_core::relay_auth::Policy::parse(&policy.to_string());
        let qt = self.qt_thread();
        app::spawn(async move {
            let mut prefs = core.prefs().await;
            prefs.auth_policy = policy.as_str().to_string();
            if let Err(e) = core.set_prefs(prefs).await {
                tracing::warn!("couldn't change relay sign-in: {e}");
            }
            let auth = auth_json(&core).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().relay_auth_json = QString::from(auth.as_str());
                this.settings_changed();
            });
        });
    }

    pub fn switch_account(self: Pin<&mut Self>, pubkey_hex: &QString) {
        let Some(core) = app::core() else { return };
        let Ok(account) = PublicKey::from_hex(&pubkey_hex.to_string()) else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.switch_account(&account).await;
            let _ = qt.queue(move |mut this| {
                if let Err(e) = result {
                    this.as_mut().rust_mut().message = QString::from(e.to_string().as_str());
                    this.as_mut().changed();
                }
                this.refresh_settings();
            });
        });
    }

    pub fn edit_relay_list(mut self: Pin<&mut Self>, list: &QString, url: &QString, add: bool) {
        let name = list.to_string();
        let Some(list) = nm_core::RelayList::parse(&name) else { return };
        let url = url.to_string();
        let Some(core) = app::core() else { return };
        if !self.relay_pending.is_empty() {
            return; // one change at a time
        }
        let signs = !matches!(list, nm_core::RelayList::Broadcast | nm_core::RelayList::Indexer);
        {
            let mut r = self.as_mut().rust_mut();
            r.relay_pending = QString::from(format!("{name}|{url}").as_str());
            r.relay_error = QString::default();
            r.relay_done = QString::default();
        }
        self.as_mut().changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.edit_relay_list(list, &url, add).await;
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.relay_pending = QString::default();
                    match &result {
                        Err(e) => r.relay_error = QString::from(format!("{name}|{e}").as_str()),
                        Ok(Some(p)) if p.accepted_by == 0 => {
                            r.relay_done = QString::from(
                                "Saved, but no relay accepted the new list yet. It will be sent again when they're reachable.",
                            )
                        }
                        Ok(_) => {
                            r.relay_done = QString::from(if signs { "Relay list updated" } else { "Saved" });
                        }
                    }
                }
                this.as_mut().changed();
                this.refresh_settings();
            });
        });
    }

    pub fn add_relay(self: Pin<&mut Self>, url: &QString) {
        self.relay_change(url.to_string(), true);
    }

    pub fn remove_relay(self: Pin<&mut Self>, url: &QString) {
        self.relay_change(url.to_string(), false);
    }

    fn relay_change(self: Pin<&mut Self>, url: String, add: bool) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = if add { core.add_user_relay(&url).await } else { core.remove_user_relay(&url).await };
            let _ = qt.queue(move |mut this| {
                let msg = result.err().map(|e| e.to_string()).unwrap_or_default();
                this.as_mut().rust_mut().message = QString::from(msg.as_str());
                this.as_mut().changed();
                this.refresh_settings();
            });
        });
    }

    pub fn cancel_connect(mut self: Pin<&mut Self>) {
        if let Some(handle) = self.as_mut().rust_mut().pending.take() {
            handle.abort();
        }
        let back = self.fallback_state();
        self.set(back, "");
    }

    /// Where to return after a cancelled or failed sign-in: back to the
    /// current account if there is one (adding a second account), else signed out.
    fn fallback_state(&self) -> &'static str {
        if self.npub.is_empty() { "signedOut" } else { "signedIn" }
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
        let Some(core) = app::core() else {
            let e = app::get().start_error().unwrap_or_default();
            return self.set("unavailable", &e);
        };
        // Test mode only: sign in with a throwaway bunker from the environment
        // (never argv). Ignored unless started with --ephemeral.
        if app::get().ephemeral && std::env::args().any(|a| a == "--demo-connect") {
            return self.start_connect();
        }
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
            loop {
                // Falling behind (a burst of events) skips some; it must not end
                // the listening for good.
                let event = match events.recv().await {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                };
                let update = match event {
                    CoreEvent::SignedIn(a) => Some(Some(a)),
                    CoreEvent::SignedOut => Some(None),
                    _ => None,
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

async fn spell_json(core: &std::sync::Arc<nm_core::Core>) -> String {
    serde_json::json!({
        "languages": core.spell_languages(),
        "setting": core.prefs().await.spell_language,
        "active": core.spell_language().await,
        "words": core.prefs().await.spell_words.len(),
    })
    .to_string()
}

async fn auth_json(core: &std::sync::Arc<nm_core::Core>) -> String {
    let prefs = core.prefs().await;
    serde_json::json!({ "requests": core.relay_auth_requests(), "allowed": prefs.auth_relays, "policy": prefs.auth_policy })
        .to_string()
}

/// What the proxy settings show; "running" is what this session started with.
fn network_json(core: &std::sync::Arc<nm_core::Core>) -> String {
    let saved = core.network_settings();
    let running = core.network_running();
    serde_json::json!({ "mode": saved.mode, "proxy": saved.proxy, "running": running.mode, "runningProxy": running.proxy })
        .to_string()
}
