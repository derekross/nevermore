//! A passphrase vault: where secrets live when this computer has no system
//! keyring (a bare window manager without Secret Service). Never plaintext.
//!
//! `vault.json` in the data folder holds the secrets encrypted with
//! ChaCha20-Poly1305 under a key derived from your passphrase with scrypt
//! (log_n 17, r 8, p 1: ~128 MiB, about half a second). The passphrase and
//! derived key stay only in memory, zeroed when dropped. Every write uses a
//! fresh nonce and replaces the file atomically.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use zeroize::Zeroizing;

use crate::KeyringError;

const LOG_N: u8 = 17;
const FILE: &str = "vault.json";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect()
}

fn random<const N: usize>() -> Result<[u8; N], KeyringError> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| KeyringError::Random)?;
    Ok(b)
}

fn derive(passphrase: &str, salt: &[u8], log_n: u8) -> Result<Zeroizing<[u8; 32]>, KeyringError> {
    let params = scrypt::Params::new(log_n, 8, 1).map_err(|_| KeyringError::Damaged("vault parameters"))?;
    let mut key = Zeroizing::new([0u8; 32]);
    scrypt::scrypt(passphrase.as_bytes(), salt, &params, key.as_mut())
        .map_err(|_| KeyringError::Damaged("vault key"))?;
    Ok(key)
}

/// The file's fields: scrypt log_n, then (from hex) salt, nonce and the
/// ciphertext of the secrets.
type FileFields = (u8, Vec<u8>, Vec<u8>, Vec<u8>);

fn parse_file(text: &str) -> Option<FileFields> {
    let field = |name: &str| -> Option<String> {
        let start = text.find(&format!("\"{name}\""))?;
        let rest = &text[start + name.len() + 2..];
        let rest = rest[rest.find(':')? + 1..].trim_start();
        if let Some(r) = rest.strip_prefix('"') {
            Some(r[..r.find('"')?].to_string())
        } else {
            Some(rest.chars().take_while(|c| c.is_ascii_digit()).collect())
        }
    };
    let log_n = field("log_n")?.parse().ok()?;
    Some((log_n, unhex(&field("salt")?)?, unhex(&field("nonce")?)?, unhex(&field("data")?)?))
}

type Secrets = BTreeMap<String, Zeroizing<Vec<u8>>>;

fn encode(secrets: &Secrets) -> Zeroizing<String> {
    let mut out = String::new();
    for (k, v) in secrets {
        out.push_str(k);
        out.push('=');
        out.push_str(&hex(v));
        out.push('\n');
    }
    Zeroizing::new(out)
}

fn decode(text: &str) -> Option<Secrets> {
    let mut map = Secrets::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let (k, v) = line.split_once('=')?;
        map.insert(k.to_string(), Zeroizing::new(unhex(v)?));
    }
    Some(map)
}

pub(crate) struct Vault {
    path: PathBuf,
    salt: Vec<u8>,
    log_n: u8,
    key: Zeroizing<[u8; 32]>,
    secrets: Mutex<Secrets>,
}

impl Vault {
    pub fn exists(dir: &Path) -> bool {
        dir.join(FILE).exists()
    }

    /// Open the vault in `dir` with `passphrase`, or create it there.
    pub fn open(dir: &Path, passphrase: &str) -> Result<Self, KeyringError> {
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let (log_n, salt, nonce, data) = parse_file(&text).ok_or(KeyringError::Damaged("vault file"))?;
                if !(10..=20).contains(&log_n) || nonce.len() != 12 {
                    return Err(KeyringError::Damaged("vault file"));
                }
                let key = derive(passphrase, &salt, log_n)?;
                let plain = ChaCha20Poly1305::new(Key::from_slice(key.as_ref()))
                    .decrypt(Nonce::from_slice(&nonce), data.as_ref())
                    .map_err(|_| KeyringError::WrongPassphrase)?;
                let plain = Zeroizing::new(plain);
                let text = std::str::from_utf8(&plain).map_err(|_| KeyringError::Damaged("vault contents"))?;
                let secrets = decode(text).ok_or(KeyringError::Damaged("vault contents"))?;
                Ok(Self { path, salt, log_n, key, secrets: Mutex::new(secrets) })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if passphrase.chars().count() < 8 {
                    return Err(KeyringError::WeakPassphrase);
                }
                let salt = random::<16>()?.to_vec();
                let key = derive(passphrase, &salt, LOG_N)?;
                let vault = Self { path, salt, log_n: LOG_N, key, secrets: Mutex::new(Secrets::new()) };
                vault.save(&Secrets::new())?;
                Ok(vault)
            }
            Err(_) => Err(KeyringError::Unavailable),
        }
    }

    fn save(&self, secrets: &Secrets) -> Result<(), KeyringError> {
        let nonce = random::<12>()?;
        let plain = encode(secrets);
        let data = ChaCha20Poly1305::new(Key::from_slice(self.key.as_ref()))
            .encrypt(Nonce::from_slice(&nonce), plain.as_bytes())
            .map_err(|_| KeyringError::Damaged("vault encryption"))?;
        let text = format!(
            "{{\n  \"v\": 1,\n  \"log_n\": {},\n  \"salt\": \"{}\",\n  \"nonce\": \"{}\",\n  \"data\": \"{}\"\n}}\n",
            self.log_n,
            hex(&self.salt),
            hex(&nonce),
            hex(&data)
        );
        // Written beside the vault, private from the first byte, and on
        // disk before it takes the vault's place: a power cut must leave
        // either the old vault or the new one, never an empty file (it
        // holds the database key and every signer connection).
        let tmp = self.path.with_extension("json.tmp");
        let _ = std::fs::remove_file(&tmp);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp).map_err(|_| KeyringError::Unavailable)?;
        std::io::Write::write_all(&mut file, text.as_bytes()).map_err(|_| KeyringError::Unavailable)?;
        file.sync_all().map_err(|_| KeyringError::Unavailable)?;
        drop(file);
        restrict(&tmp);
        std::fs::rename(&tmp, &self.path).map_err(|_| KeyringError::Unavailable)?;
        // The rename itself, too (best effort: not every filesystem can).
        if let Some(dir) = self.path.parent().and_then(|d| std::fs::File::open(d).ok()) {
            let _ = dir.sync_all();
        }
        Ok(())
    }
}

#[cfg(unix)]
fn restrict(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}
#[cfg(not(unix))]
fn restrict(_: &Path) {}

impl crate::Backend for Vault {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, KeyringError> {
        Ok(self.secrets.lock().map_err(|_| KeyringError::Unavailable)?.get(name).cloned())
    }
    fn set(&self, name: &str, value: &[u8]) -> Result<(), KeyringError> {
        let mut secrets = self.secrets.lock().map_err(|_| KeyringError::Unavailable)?;
        secrets.insert(name.into(), Zeroizing::new(value.to_vec()));
        self.save(&secrets)
    }
    fn delete(&self, name: &str) -> Result<(), KeyringError> {
        let mut secrets = self.secrets.lock().map_err(|_| KeyringError::Unavailable)?;
        if secrets.remove(name).is_some() {
            self.save(&secrets)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Backend;

    #[test]
    fn secrets_survive_reopening_and_need_the_passphrase() {
        let dir = std::env::temp_dir().join(format!("nm-vault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(matches!(Vault::open(&dir, "short"), Err(KeyringError::WeakPassphrase)));
        let v = Vault::open(&dir, "correct horse battery").unwrap();
        v.set("database-key", &[7u8; 32]).unwrap();
        v.set("wallet-connection", b"nostr+walletconnect://x").unwrap();
        v.delete("wallet-connection").unwrap();
        drop(v);

        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(!text.contains("database-key") && !text.contains("0707"), "nothing readable on disk");
        assert!(matches!(Vault::open(&dir, "wrong passphrase!"), Err(KeyringError::WrongPassphrase)));
        let v = Vault::open(&dir, "correct horse battery").unwrap();
        assert_eq!(v.get("database-key").unwrap().unwrap().as_slice(), &[7u8; 32]);
        assert!(v.get("wallet-connection").unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
