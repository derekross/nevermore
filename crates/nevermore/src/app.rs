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
    /// The core, or why it couldn't start (shown on the sign-in screen).
    pub core: Result<Arc<Core>, String>,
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
        let (paths, keyring) = if ephemeral {
            let dir = std::env::temp_dir().join(format!("nevermore-ephemeral-{}", std::process::id()));
            (Some(Paths { data: dir }), Keyring::in_memory())
        } else {
            (Paths::default_for_user(), Keyring::system())
        };
        let core = match paths {
            None => Err("Couldn't find a data directory for Nevermore.".to_string()),
            Some(paths) => {
                let mut config = Config::new(paths);
                // Test mode only: point at specific relays (e.g. a local nak relay).
                if ephemeral
                    && let Some(list) = std::env::args().find_map(|a| a.strip_prefix("--relays=").map(str::to_owned))
                {
                    config.relays = list.split(',').map(str::to_owned).collect();
                    config.discovery_relays.clear();
                }
                runtime.block_on(Core::start(config, keyring)).map_err(|e| e.to_string())
            }
        };
        if let Err(e) = &core {
            tracing::error!("core didn't start: {e}");
        }
        App { runtime, ephemeral, core }
    });
}

pub fn get() -> &'static App {
    APP.get().expect("app::init runs before QML loads")
}

/// The core, if it started.
pub fn core() -> Option<Arc<Core>> {
    get().core.as_ref().ok().cloned()
}

pub fn spawn<F>(future: F) -> tokio::task::AbortHandle
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    get().runtime.spawn(future).abort_handle()
}
