//! Settings kept on this computer (your accounts, preferences, relays, proxy
//! and today's zap spending): in the encrypted database, so a copy of the
//! disk doesn't say who uses Nevermore here or how.
//!
//! They used to be JSON files beside the database. One that's still there is
//! moved in the first time it's read, and then removed.

use std::path::Path;

use nm_store::Store;
use serde::{Serialize, de::DeserializeOwned};

use crate::CoreError;

const SCOPE: &str = "settings";

/// A saved setting, if there is one. (`name` is also the old file's: `name`.json.)
pub(crate) async fn read<T: DeserializeOwned + Serialize>(store: &Store, dir: &Path, name: &str) -> Option<T> {
    let old = dir.join(format!("{name}.json"));
    match store.value(SCOPE, name).await {
        Ok(Some(text)) => {
            // The database has it: a file left behind says nothing new.
            let _ = std::fs::remove_file(&old);
            serde_json::from_str(&text).ok()
        }
        Ok(None) => {
            let value: T = serde_json::from_str(&std::fs::read_to_string(&old).ok()?).ok()?;
            match write(store, name, &value).await {
                Ok(()) => {
                    let _ = std::fs::remove_file(&old);
                }
                Err(e) => tracing::warn!("couldn't move {name}.json into the database: {e}"),
            }
            Some(value)
        }
        Err(e) => {
            tracing::warn!("couldn't read the saved {name}: {e}");
            None
        }
    }
}

pub(crate) async fn write<T: Serialize>(store: &Store, name: &str, value: &T) -> Result<(), CoreError> {
    let text = serde_json::to_string(value).map_err(|e| CoreError::Publish(e.to_string()))?;
    store.set_value(SCOPE, name, &text).await.map_err(|e| CoreError::Publish(format!("couldn't save your {name}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_file_from_before_moves_into_the_database() {
        let dir = std::env::temp_dir().join(format!("nm-saved-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open_in_memory(&[7; 32]).unwrap();
        assert_eq!(read::<Vec<String>>(&store, &dir, "things").await, None);

        std::fs::write(dir.join("things.json"), r#"["old"]"#).unwrap();
        assert_eq!(read::<Vec<String>>(&store, &dir, "things").await, Some(vec!["old".to_string()]));
        assert!(!dir.join("things.json").exists(), "the file is gone once it's in the database");
        assert_eq!(read::<Vec<String>>(&store, &dir, "things").await, Some(vec!["old".to_string()]));

        // The database wins over a file that turns up later (a restored backup).
        write(&store, "things", &vec!["new".to_string()]).await.unwrap();
        std::fs::write(dir.join("things.json"), r#"["stale"]"#).unwrap();
        assert_eq!(read::<Vec<String>>(&store, &dir, "things").await, Some(vec!["new".to_string()]));
        assert!(!dir.join("things.json").exists());

        // One that can't be read is left where it is.
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        assert_eq!(read::<Vec<String>>(&store, &dir, "broken").await, None);
        assert!(dir.join("broken.json").exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}
