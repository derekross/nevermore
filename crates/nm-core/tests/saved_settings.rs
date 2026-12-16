//! Settings live in the encrypted database. Files from before that are moved
//! in the first time Nevermore starts, and nothing is written beside the
//! database afterwards.

use nm_core::{Config, Core, Paths};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
async fn old_settings_files_move_into_the_database() {
    let dir = std::env::temp_dir().join(format!("nm-saved-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let me = Keys::generate().public_key();
    std::fs::write(dir.join("accounts.json"), format!(r#"{{"accounts":["{0}"],"active":"{0}"}}"#, me.to_hex()))
        .unwrap();
    std::fs::write(dir.join("prefs.json"), r#"{"pow_bits":12}"#).unwrap();
    std::fs::write(dir.join("relays.json"), r#"{"relays":["wss://relay.example.com"]}"#).unwrap();

    let config = Config { paths: Paths { data: dir.clone() }, relays: vec![], discovery_relays: vec![] };
    let keyring = Keyring::in_memory();
    let core = Core::start(config.clone(), keyring.clone()).await.unwrap();
    assert_eq!(core.prefs().await.pow_bits, 12);
    let accounts = |list: Vec<nm_core::AccountInfo>| list.into_iter().map(|a| a.pubkey).collect::<Vec<_>>();
    assert_eq!(accounts(core.account_list().await), vec![me.to_hex()]);
    assert!(core.relay_list().await.iter().any(|r| r.url.contains("relay.example.com")), "your saved relay is used");
    for old in ["accounts.json", "prefs.json", "relays.json"] {
        assert!(!dir.join(old).exists(), "{old} is gone once it's in the database");
    }

    // A change is saved to the database, and nowhere else.
    let mut prefs = core.prefs().await;
    prefs.pow_bits = 16;
    core.set_prefs(prefs).await.unwrap();
    core.shutdown().await;
    drop(core);
    let beside: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json") || n.ends_with(".tmp"))
        .collect();
    assert!(beside.is_empty(), "no settings files beside the database: {beside:?}");

    let core = Core::start(config, keyring).await.unwrap();
    assert_eq!(core.prefs().await.pow_bits, 16);
    assert_eq!(accounts(core.account_list().await), vec![me.to_hex()]);
    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
}
