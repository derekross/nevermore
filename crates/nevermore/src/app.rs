//! Process-wide state shared by the QML-facing objects: the tokio runtime and
//! the core. QObjects run on the GUI thread; anything slow runs on this
//! runtime and comes back through `qt_thread().queue()`.

use std::sync::{Arc, OnceLock};

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;

pub struct App {
    pub runtime: tokio::runtime::Runtime,
    /// Started with --ephemeral (test mode: nothing persists).
    pub ephemeral: bool,
    /// The data folder (known even before the core starts).
    pub data_dir: Option<std::path::PathBuf>,
    /// The core, once started.
    core: OnceLock<Arc<Core>>,
    /// Why the core couldn't start (shown on the sign-in screen).
    error: std::sync::Mutex<String>,
    /// No system keyring: "unlock" (a vault exists) or "create" (first run),
    /// asked before the main window loads.
    pub vault: Option<&'static str>,
    config: std::sync::Mutex<Option<Config>>,
}

static APP: OnceLock<App> = OnceLock::new();

/// Start the runtime and the core. Call once, before QML loads.
pub fn init() {
    APP.get_or_init(|| {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("nevermore-core")
            .enable_all()
            .build()
            .expect("tokio runtime");
        // --ephemeral: throwaway data folder and an in-memory keyring, for
        // trying things out and for tests. Nothing persists.
        let ephemeral = std::env::args().any(|a| a == "--ephemeral");
        let paths = if ephemeral {
            let dir = std::env::temp_dir().join(format!("nevermore-ephemeral-{}", std::process::id()));
            Some(Paths { data: dir })
        } else {
            Paths::default_for_user()
        };
        if let Some(p) = &paths {
            crate::clipboard::tidy(&p.data);
        }
        let app = App {
            runtime,
            ephemeral,
            data_dir: paths.as_ref().map(|p| p.data.clone()),
            core: OnceLock::new(),
            error: std::sync::Mutex::new(String::new()),
            vault: None,
            config: std::sync::Mutex::new(None),
        };
        let Some(paths) = paths else {
            app.set_error("Couldn't find a data directory for Nevermore.".into());
            return app;
        };
        let mut config = Config::new(paths.clone());
        // Test mode only: point at specific relays (e.g. a local nak relay).
        if ephemeral && let Some(list) = std::env::args().find_map(|a| a.strip_prefix("--relays=").map(str::to_owned)) {
            config.relays = list.split(',').map(str::to_owned).collect();
            config.discovery_relays.clear();
        }
        let keyring = if ephemeral {
            Keyring::in_memory()
        } else if Keyring::system_available() {
            Keyring::system()
        } else if Keyring::vault_exists(&paths.data) {
            // No system keyring: secrets are in the passphrase vault.
            *app.config.lock().unwrap() = Some(config);
            return App { vault: Some(if Keyring::vault_exists(&paths.data) { "unlock" } else { "create" }), ..app };
        } else if !paths.data.join("events.db").exists() {
            // First run without a keyring: offer a vault. (Not when there's
            // already a database: its key is in a keyring that isn't
            // running right now, and a new vault couldn't open it.)
            *app.config.lock().unwrap() = Some(config);
            return App { vault: Some("create"), ..app };
        } else {
            Keyring::system()
        };
        let started = app.runtime.block_on(Core::start(config, keyring));
        match started {
            Ok(core) => {
                let _ = app.core.set(core);
            }
            Err(e) => app.set_error(e.to_string()),
        }
        app
    });
}

impl App {
    fn set_error(&self, e: String) {
        tracing::error!("core didn't start: {e}");
        if let Ok(mut err) = self.error.lock() {
            *err = e;
        }
    }

    /// Why the core isn't running, if it isn't.
    pub fn start_error(&self) -> Option<String> {
        if self.core.get().is_some() {
            return None;
        }
        Some(self.error.lock().map(|e| e.clone()).unwrap_or_default())
    }
}

/// Open (or create) the passphrase vault and start the core with it.
pub fn unlock_vault(passphrase: &str) -> Result<(), String> {
    let app = get();
    let dir = app.data_dir.clone().ok_or("no data folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let keyring = Keyring::vault(&dir, passphrase).map_err(|e| e.to_string())?;
    let config = app.config.lock().map_err(|_| "busy")?.take().ok_or("already started")?;
    match app.runtime.block_on(Core::start(config.clone(), keyring)) {
        Ok(core) => {
            let _ = app.core.set(core);
            Ok(())
        }
        Err(e) => {
            *app.config.lock().map_err(|_| "busy")? = Some(config);
            Err(e.to_string())
        }
    }
}

pub fn get() -> &'static App {
    APP.get().expect("app::init runs before QML loads")
}

/// The core, if it started.
pub fn core() -> Option<Arc<Core>> {
    get().core.get().cloned()
}

/// Wait for a short piece of core work (a setting saved) from the interface.
pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    get().runtime.block_on(future)
}

pub fn spawn<F>(future: F) -> tokio::task::AbortHandle
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    get().runtime.spawn(future).abort_handle()
}
