//! Nevermore's core for the Android app.
//!
//! The Kotlin side sees one object, [`Mobile`], and plain records. Everything
//! Nostr (relays, the encrypted store, signing, feeds) stays in `nm-core`,
//! the same code the desktop app runs.

use std::path::PathBuf;
use std::sync::Arc;

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MobileError {
    #[error("{0}")]
    Failed(String),
}

pub(crate) fn failed(e: impl std::fmt::Display) -> MobileError {
    // The core files many refusals under "couldn't publish": say just what
    // went wrong, as a sentence.
    let text = e.to_string();
    let text = text.strip_prefix("couldn't publish: ").unwrap_or(&text);
    let mut chars = text.chars();
    let said = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    };
    MobileError::Failed(said)
}

/// Where the app keeps secrets: the Android Keystore, implemented in Kotlin.
/// A failure is reported as `MobileError` with no secret in its text.
#[uniffi::export(with_foreign)]
pub trait SecretStore: Send + Sync {
    fn get(&self, name: String) -> Result<Option<Vec<u8>>, MobileError>;
    fn set(&self, name: String, value: Vec<u8>) -> Result<(), MobileError>;
    fn delete(&self, name: String) -> Result<(), MobileError>;
}

struct Secrets(Arc<dyn SecretStore>);

impl nm_keyring::SecretStore for Secrets {
    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, nm_keyring::KeyringError> {
        self.0.get(name.to_owned()).map_err(|_| nm_keyring::KeyringError::Unavailable)
    }
    fn set(&self, name: &str, value: &[u8]) -> Result<(), nm_keyring::KeyringError> {
        self.0.set(name.to_owned(), value.to_vec()).map_err(|_| nm_keyring::KeyringError::Unavailable)
    }
    fn delete(&self, name: &str) -> Result<(), nm_keyring::KeyringError> {
        self.0.delete(name.to_owned()).map_err(|_| nm_keyring::KeyringError::Unavailable)
    }
}

mod actions;
mod article;
mod column;
mod compose;
mod decks;
mod drafts;
mod interact;
mod messages;
mod notify;
mod prefs;
mod room;
mod settings;
mod signer;
mod stream;
mod wallet;
mod web;

pub use actions::*;
pub use article::*;
pub use column::*;
pub use compose::*;
pub use decks::*;
pub use drafts::*;
pub use interact::*;
pub use messages::*;
pub use notify::*;
pub use prefs::*;
pub use room::*;
pub use settings::*;
pub use signer::*;
pub use stream::*;
pub use wallet::*;

/// Run `work` on the core's own threads and wait for it.
///
/// An exported async function otherwise runs on whichever thread Kotlin
/// called it from, usually the main one, and Android forbids network
/// there: checking a web server's certificate can need a lookup, which
/// fails every HTTPS request made that way. Anything that may reach the
/// web (uploads, GIFs, link previews, zaps) goes through here.
pub(crate) async fn away<T, F>(work: F) -> Result<T, MobileError>
where
    F: std::future::Future<Output = Result<T, MobileError>> + Send + 'static,
    T: Send + 'static,
{
    tokio::spawn(work).await.map_err(|_| MobileError::Failed("That stopped unexpectedly".into()))?
}

#[derive(uniffi::Object)]
pub struct Mobile {
    pub(crate) core: Arc<Core>,
    /// The starting deck of an account that hasn't saved any yet (see
    /// `decks::current`), with the account it's for.
    pub(crate) starting_decks: tokio::sync::Mutex<Option<(String, nm_core::decks::Decks)>>,
    /// Counts the times decks arrived from another device.
    pub(crate) synced: tokio::sync::watch::Sender<u64>,
}

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Open the store in `data_dir` and connect. An empty `relays` means the
    /// usual ones.
    #[uniffi::constructor]
    pub async fn start(
        data_dir: String,
        relays: Vec<String>,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Arc<Self>, MobileError> {
        nm_core::install_tls_provider();
        // Message attachments you open are decrypted into a folder of the
        // app's own, emptied at each start and at sign-out.
        nm_core::dms::keep_opened_files_in(PathBuf::from(&data_dir).join("opened-files"));
        let mut config = Config::new(Paths { data: PathBuf::from(data_dir) });
        if !relays.is_empty() {
            config.relays = relays;
            config.discovery_relays.clear();
        }
        let keyring = Keyring::platform(Arc::new(Secrets(secrets)));
        let core = Core::start(config, keyring).await.map_err(failed)?;
        // A phone remakes its connections every time you come back to it.
        core.set_lean(true);
        let (synced, _) = tokio::sync::watch::channel(0u64);
        let (count, mut events) = (synced.clone(), core.subscribe());
        tokio::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(nm_core::CoreEvent::Synced) => count.send_modify(|n| *n += 1),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    _ => {}
                }
            }
        });
        Ok(Arc::new(Self { core, starting_decks: Default::default(), synced }))
    }

    /// The account from last time, if its signer still answers.
    pub async fn restore_session(&self) -> Result<Option<String>, MobileError> {
        Ok(self.core.restore_session().await.map_err(failed)?.map(|pk| pk.to_hex()))
    }

    /// The same for background work (a notification check, a reply from
    /// the shade): the signer is reconnected and nothing else is fetched.
    pub async fn restore_session_quietly(&self) -> Result<Option<String>, MobileError> {
        Ok(self.core.restore_session_quietly().await.map_err(failed)?.map(|pk| pk.to_hex()))
    }

    /// Sign in with a `bunker://` link. Returns the account's public key (hex).
    pub async fn sign_in_with_bunker(&self, link: String) -> Result<String, MobileError> {
        let pk = self.core.sign_in_with_bunker(&link).await.map_err(failed)?;
        Ok(pk.to_hex())
    }

    /// The signed-in account (hex), if any.
    pub async fn account(&self) -> Option<String> {
        self.core.account().await.map(|pk| pk.to_hex())
    }

    pub async fn sign_out(&self) -> Result<(), MobileError> {
        self.core.sign_out().await.map_err(failed)
    }

    /// The account's decks, as synced from its other devices.
    pub async fn decks(&self) -> Decks {
        crate::decks::shown(&self.current_decks().await)
    }

    /// Open a column (a `Column.feed`). `listener.changed()` is called
    /// whenever its rows change; read them with `OpenColumn.snapshot()`.
    /// `utc_offset`:
    /// seconds east of UTC, so a day of notifications is one of yours.
    /// (Async so it runs on the core's runtime, where the column's tasks live.)
    pub async fn open_column(
        &self,
        feed: String,
        listener: Arc<dyn ColumnListener>,
        utc_offset: i64,
    ) -> Result<Arc<OpenColumn>, MobileError> {
        OpenColumn::open(self.core.clone(), &feed, listener, utc_offset)
    }

    /// Notifications since you last looked (stops at 100). From this phone's
    /// store: instant.
    pub async fn unread_notices(&self) -> u32 {
        self.core.unread_notices().await as u32
    }

    /// The same, after asking the relays what's new: nothing else brings
    /// notifications in while their column is closed.
    pub async fn check_unread_notices(&self) -> u32 {
        if let Some(me) = self.core.account().await {
            let since = self.core.notices_seen(&me).await;
            self.core.news_since(since, std::time::Duration::from_secs(8)).await;
        }
        self.core.unread_notices().await as u32
    }
}

/// Called once from `Native.init(context)` before anything else: hands the
/// app's context to the code that needs the JVM (certificate checking).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_app_nevermore_Native_init(
    raw_env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
    context: jni::sys::jobject,
) -> jni::sys::jboolean {
    let mut env = unsafe { jni::EnvUnowned::from_raw(raw_env) };
    let done = env
        .with_env(|env| {
            let context = unsafe { jni::objects::JObject::from_raw(env, context) };
            rustls_platform_verifier::android::init_with_env(env, context)
        })
        .into_outcome();
    matches!(done, jni::Outcome::Ok(())) as jni::sys::jboolean
}
