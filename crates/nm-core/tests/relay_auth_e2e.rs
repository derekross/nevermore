//! NIP-42: a relay that requires sign-in gets nothing until you allow it,
//! then your posts reach it (signed in through your signer).
//! Ignored by default: `cargo test -p nm-core -- --ignored`.

mod common;

use std::time::Duration;

use nm_core::pow::MiningJob;
use nm_core::{Config, Core, Paths, PowChoice};
use nm_keyring::Keyring;
use nostr_sdk::prelude::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn relays_get_your_sign_in_only_when_allowed() {
    let open = common::start_relay();
    let locked = common::start_relay_with(&["--auth", "--eager-auth"]);
    let me = Keys::generate();
    let (_bunker, link) = common::start_signer(&me, &open.url);

    let dir = std::env::temp_dir().join(format!("nm-auth-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config {
        paths: Paths { data: dir.clone() },
        relays: vec![open.url.clone(), locked.url.clone()],
        discovery_relays: vec![],
    };
    let core = Core::start(config, Keyring::in_memory()).await.unwrap();
    common::sign_in(&core, &link).await;

    // Someone else, signed in to the locked relay, checks what's there.
    let checker = Client::builder().authenticator(SignerAuthenticator::new(Keys::generate())).build();
    checker.add_relay(locked.url.as_str()).await.unwrap();
    checker.connect().await;
    let on_locked = |id: EventId| {
        let checker = checker.clone();
        async move {
            checker
                .fetch_events(Filter::new().id(id))
                .timeout(Duration::from_secs(5))
                .await
                .map(|evs| evs.into_iter().any(|e| e.id == id))
                .unwrap_or(false)
        }
    };

    let first = core.post_note("before allowing", PowChoice::Off, MiningJob::new()).await.unwrap();
    assert!(!on_locked(first.event.id).await, "not signed in, so the locked relay refused it");
    let key = locked.url.trim_end_matches('/').to_string();
    assert!(core.relay_auth_requests().contains(&key), "the request is remembered: {:?}", core.relay_auth_requests());

    core.set_relay_auth(&locked.url, true).await.unwrap();
    assert!(core.relay_auth_requests().is_empty());
    // Signing in happens when the relay asks again, which takes a moment
    // (longer on a slow CI machine): try a few posts before giving up.
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let reached = loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let second = core.post_note("after allowing", PowChoice::Off, MiningJob::new()).await.unwrap();
        if on_locked(second.event.id).await {
            break true;
        }
        if std::time::Instant::now() > deadline {
            break false;
        }
    };
    assert!(reached, "signed in, so it reached the locked relay");
    let _ = std::fs::remove_dir_all(&dir);
}
