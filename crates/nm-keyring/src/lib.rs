//! Nevermore's secrets, kept only in the OS keyring.
//!
//! What lives here: the 32-byte key that encrypts the local database, each
//! account's remote-signer connection (`bunker://…` URI and the client
//! transport key), and the wallet connection (`nostr+walletconnect://…`).
//! Nothing here is ever written to a config file, a log, or a command line.
//!
//! Backend errors from the keyring crate can carry raw secret bytes, so they
//! are converted to plain messages at this boundary and never passed on.

use std::collections::HashMap;
use std::sync::Mutex;

use zeroize::Zeroizing;

mod vault;

const SERVICE: &str = "nevermore";

/// A named secret. Account-scoped secrets use the account's hex pubkey.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Secret {
    /// Encrypts the local event database.
    DatabaseKey,
    /// The `bunker://` URI (with its connection secret) for an account.
    SignerConnection { account: String },
    /// The client transport key used to talk to that account's signer.
    SignerClientKey { account: String },
    /// An account's NIP-47 wallet connection URI (each account has its
    /// own wallet: another account on this computer can't spend from it).
    WalletConnection { account: String },
}

impl Secret {
    fn name(&self) -> String {
        match self {
            Secret::DatabaseKey => "database-key".into(),
            Secret::SignerConnection { account } => format!("signer-connection:{account}"),
            Secret::SignerClientKey { account } => format!("signer-client-key:{account}"),
            Secret::WalletConnection { account } => format!("wallet-connection:{account}"),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum KeyringError {
    #[error(
        "no system keyring is available. Nevermore stores its secrets only in the keyring \
         (Secret Service on Linux, e.g. gnome-keyring). Start or unlock it and try again."
    )]
    Unavailable,
    #[error("the system keyring refused access; it may be locked")]
    Locked,
    #[error("a keyring entry for Nevermore is damaged: {0}")]
    Damaged(&'static str),
    #[error("could not generate random bytes")]
    Random,
    #[error("that passphrase doesn't open this computer's Nevermore vault")]
    WrongPassphrase,
    #[error("choose a passphrase of at least 8 characters")]
    WeakPassphrase,
}

fn map(e: keyring::Error) -> KeyringError {
    use keyring::Error as E;
    match e {
        E::NoStorageAccess(_) => KeyringError::Locked,
        E::NoDefaultStore | E::PlatformFailure(_) => KeyringError::Unavailable,
        E::BadEncoding(_) | E::BadDataFormat(..) => KeyringError::Damaged("unreadable value"),
        _ => KeyringError::Unavailable,
    }
}

trait Backend: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, KeyringError>;
    fn set(&self, name: &str, value: &[u8]) -> Result<(), KeyringError>;
    fn delete(&self, name: &str) -> Result<(), KeyringError>;
}

struct OsBackend;

impl Backend for OsBackend {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, KeyringError> {
        let entry = keyring::Entry::new(SERVICE, name).map_err(map)?;
        match entry.get_secret() {
            Ok(v) => Ok(Some(Zeroizing::new(v))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(map(e)),
        }
    }
    fn set(&self, name: &str, value: &[u8]) -> Result<(), KeyringError> {
        keyring::Entry::new(SERVICE, name).map_err(map)?.set_secret(value).map_err(map)
    }
    fn delete(&self, name: &str) -> Result<(), KeyringError> {
        match keyring::Entry::new(SERVICE, name).map_err(map)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(map(e)),
        }
    }
}

#[derive(Default)]
struct MemoryBackend(Mutex<HashMap<String, Zeroizing<Vec<u8>>>>);

impl Backend for MemoryBackend {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, KeyringError> {
        Ok(self.0.lock().unwrap().get(name).cloned())
    }
    fn set(&self, name: &str, value: &[u8]) -> Result<(), KeyringError> {
        self.0.lock().unwrap().insert(name.into(), Zeroizing::new(value.to_vec()));
        Ok(())
    }
    fn delete(&self, name: &str) -> Result<(), KeyringError> {
        self.0.lock().unwrap().remove(name);
        Ok(())
    }
}

/// A place the platform keeps secrets, for systems the `keyring` crate
/// doesn't reach (the Android Keystore, through the app's Kotlin side).
/// Errors must not carry secret bytes.
pub trait SecretStore: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, KeyringError>;
    fn set(&self, name: &str, value: &[u8]) -> Result<(), KeyringError>;
    fn delete(&self, name: &str) -> Result<(), KeyringError>;
}

struct PlatformBackend(std::sync::Arc<dyn SecretStore>);

impl Backend for PlatformBackend {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, KeyringError> {
        Ok(self.0.get(name)?.map(Zeroizing::new))
    }
    fn set(&self, name: &str, value: &[u8]) -> Result<(), KeyringError> {
        self.0.set(name, value)
    }
    fn delete(&self, name: &str) -> Result<(), KeyringError> {
        self.0.delete(name)
    }
}

/// Access to Nevermore's secrets.
#[derive(Clone)]
pub struct Keyring {
    backend: std::sync::Arc<dyn Backend>,
}

impl std::fmt::Debug for Keyring {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keyring")
    }
}

impl Keyring {
    /// The OS keyring (Secret Service, macOS Keychain, Windows Credential Manager).
    pub fn system() -> Self {
        Self { backend: std::sync::Arc::new(OsBackend) }
    }

    /// Is the OS keyring there to use? (A bare window manager may have no
    /// Secret Service running.)
    pub fn system_available() -> bool {
        !matches!(OsBackend.get("database-key"), Err(KeyringError::Unavailable))
    }

    /// Has this computer a passphrase vault (made when there was no system
    /// keyring)?
    pub fn vault_exists(data_dir: &std::path::Path) -> bool {
        vault::Vault::exists(data_dir)
    }

    /// Secrets in a passphrase-encrypted vault in `data_dir`, created there
    /// the first time. Only for computers without a system keyring.
    pub fn vault(data_dir: &std::path::Path, passphrase: &str) -> Result<Self, KeyringError> {
        Ok(Self { backend: std::sync::Arc::new(vault::Vault::open(data_dir, passphrase)?) })
    }

    /// Secrets kept by the platform the app runs on (see [`SecretStore`]).
    pub fn platform(store: std::sync::Arc<dyn SecretStore>) -> Self {
        Self { backend: std::sync::Arc::new(PlatformBackend(store)) }
    }

    /// A keyring that lives only in memory. For tests. Clones share it.
    pub fn in_memory() -> Self {
        Self { backend: std::sync::Arc::new(MemoryBackend::default()) }
    }

    /// The database key, created on first use.
    pub fn database_key(&self) -> Result<Zeroizing<[u8; 32]>, KeyringError> {
        let name = Secret::DatabaseKey.name();
        if let Some(bytes) = self.backend.get(&name)? {
            let key: [u8; 32] =
                bytes.as_slice().try_into().map_err(|_| KeyringError::Damaged("database key has the wrong length"))?;
            return Ok(Zeroizing::new(key));
        }
        let mut key = Zeroizing::new([0u8; 32]);
        getrandom::fill(key.as_mut()).map_err(|_| KeyringError::Random)?;
        self.backend.set(&name, key.as_ref())?;
        Ok(key)
    }

    /// Store a text secret (a URI or a hex key).
    pub fn put(&self, secret: &Secret, value: &str) -> Result<(), KeyringError> {
        self.backend.set(&secret.name(), value.as_bytes())
    }

    /// Read a text secret, if present.
    pub fn get(&self, secret: &Secret) -> Result<Option<Zeroizing<String>>, KeyringError> {
        match self.backend.get(&secret.name())? {
            None => Ok(None),
            Some(bytes) => {
                let s = std::str::from_utf8(&bytes).map_err(|_| KeyringError::Damaged("secret is not text"))?;
                Ok(Some(Zeroizing::new(s.to_owned())))
            }
        }
    }

    /// Remove a secret. Removing one that doesn't exist is not an error.
    pub fn delete(&self, secret: &Secret) -> Result<(), KeyringError> {
        self.backend.delete(&secret.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_key_is_created_once_and_reused() {
        let k = Keyring::in_memory();
        let first = k.database_key().unwrap();
        let second = k.database_key().unwrap();
        assert_eq!(*first, *second);
        assert_ne!(*first, [0u8; 32]);
    }

    #[test]
    fn text_secrets_round_trip_and_delete() {
        let k = Keyring::in_memory();
        let s = Secret::SignerConnection { account: "abc".into() };
        assert!(k.get(&s).unwrap().is_none());
        k.put(&s, "bunker://pubkey?relay=wss://relay.example&secret=x").unwrap();
        assert_eq!(k.get(&s).unwrap().unwrap().as_str(), "bunker://pubkey?relay=wss://relay.example&secret=x");
        k.delete(&s).unwrap();
        k.delete(&s).unwrap();
        assert!(k.get(&s).unwrap().is_none());
    }

    #[test]
    fn debug_output_never_shows_secrets() {
        let k = Keyring::in_memory();
        k.put(&Secret::WalletConnection { account: "aa".into() }, "nostr+walletconnect://secret").unwrap();
        assert_eq!(format!("{k:?}"), "Keyring");
    }

    #[test]
    fn each_account_has_its_own_wallet() {
        let k = Keyring::in_memory();
        let (mine, theirs) =
            (Secret::WalletConnection { account: "aa".into() }, Secret::WalletConnection { account: "bb".into() });
        k.put(&mine, "nostr+walletconnect://mine").unwrap();
        assert!(k.get(&theirs).unwrap().is_none(), "another account finds no wallet");
        k.delete(&theirs).unwrap();
        assert_eq!(k.get(&mine).unwrap().as_deref().map(|s| s.as_str()), Some("nostr+walletconnect://mine"));
    }
}
