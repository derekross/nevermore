//! Sign in, load the contact list, open the Following feed, and receive a
//! followed author's notes, all against a local `nak serve` relay with
//! throwaway keys. Ignored by default: `cargo test -p nm-core -- --ignored`.

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use nm_core::{Config, Core, CoreEvent, FeedKind, Paths};
use nm_keyring::Keyring;
use nostr_connect::prelude::{
    NostrConnectKeys, NostrConnectRemoteSigner, NostrConnectRequest, NostrConnectSignerActions,
};
use nostr_sdk::prelude::*;

struct Relay(Child);
impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[allow(clippy::zombie_processes)] // reaped in Relay::drop
fn start_relay(port: u16) -> Relay {
    let child = Command::new("nak")
        .args(["serve", "--hostname", "127.0.0.1", "--port", &port.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(std::env::temp_dir().join(format!("nak-{port}.log"))).unwrap())
        .spawn()
        .expect("nak must be installed for this test");
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Relay(child);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("nak relay didn't start on port {port}");
}

/// Ask the OS for a free port.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

struct ApproveAll;
impl NostrConnectSignerActions for ApproveAll {
    fn approve(&self, _pk: &PublicKey, _req: &NostrConnectRequest) -> bool {
        true
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs nak; run with --ignored"]
async fn following_feed_receives_followed_notes() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_default())
        .with_test_writer()
        .try_init();
    let port = free_port();
    let _relay = start_relay(port);
    let url = format!("ws://127.0.0.1:{port}");

    let me = Keys::generate();
    let friend = Keys::generate();
    let stranger = Keys::generate();

    // Seed the relay: my follows, the friend's relay list, and some notes.
    let seeder = Client::default();
    seeder.add_relay(url.as_str()).await.unwrap();
    seeder.connect().await;
    let publish = |e: Event| {
        let seeder = seeder.clone();
        async move { seeder.send_event(&e).await.unwrap() }
    };
    publish(EventBuilder::new(Kind::ContactList, "").tag(Tag::public_key(friend.public_key())).finalize(&me).unwrap())
        .await;
    publish(
        EventBuilder::new(Kind::RelayList, "").tag(Tag::parse(["r", url.as_str()]).unwrap()).finalize(&friend).unwrap(),
    )
    .await;
    publish(EventBuilder::new(Kind::TextNote, "from my friend").finalize(&friend).unwrap()).await;
    publish(EventBuilder::new(Kind::TextNote, "from a stranger").finalize(&stranger).unwrap()).await;

    // Stand-in for Opal, holding the throwaway "me" key.
    let remote =
        NostrConnectRemoteSigner::new(NostrConnectKeys::new(Keys::generate(), me.clone()), [url.as_str()], None, None)
            .unwrap();
    let link = remote.bunker_uri().to_string();
    tokio::spawn(async move {
        if let Err(e) = remote.serve(ApproveAll).await {
            eprintln!("remote signer stopped: {e}");
        }
    });
    tokio::time::sleep(Duration::from_millis(1500)).await;

    let dir = std::env::temp_dir().join(format!("nm-core-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = Config { paths: Paths { data: dir.clone() }, relays: vec![url.clone()], discovery_relays: vec![] };
    let keyring = Keyring::in_memory();
    let core = Core::start(config, keyring.clone()).await.unwrap();
    let mut events = core.subscribe();

    // Retry: the stand-in signer may miss a request sent before it subscribed.
    let mut account = None;
    for _ in 0..3 {
        if let Ok(Ok(a)) = tokio::time::timeout(Duration::from_secs(8), core.sign_in_with_bunker(&link)).await {
            account = Some(a);
            break;
        }
    }
    let account = account.expect("signed in within three tries");
    assert_eq!(account, me.public_key());

    let feed = core.open_feed(FeedKind::Following).await.unwrap();
    assert!(feed.filter.authors.as_ref().unwrap().contains(&friend.public_key()), "follows came from the contact list");

    // The friend's note arrives through the live pipeline...
    let got = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(CoreEvent::Stored(batch)) = events.recv().await
                && batch.iter().any(|e| e.content == "from my friend")
            {
                return true;
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(got, "friend's note reached the UI event stream");

    // ...and is in the encrypted store, without the stranger's note.
    let page = core.feed_page(&feed, None, 50).await;
    assert!(page.iter().any(|e| e.content == "from my friend"));
    assert!(!page.iter().any(|e| e.content == "from a stranger"));
    assert!(page.iter().all(|e| feed.matches(e)));

    core.shutdown().await;
    drop(core);

    // Offline: restart against a relay that doesn't exist. The account comes
    // back from the saved signer connection (no network needed until the
    // first signature) and the feed still shows what was stored.
    let offline = Config {
        paths: Paths { data: dir.clone() },
        relays: vec!["ws://127.0.0.1:1".into()],
        discovery_relays: vec![],
    };
    let core = Core::start(offline, keyring).await.unwrap();
    let restored = tokio::time::timeout(Duration::from_secs(5), core.restore_session()).await;
    assert_eq!(restored.expect("restore must not wait for the network").unwrap(), Some(me.public_key()));
    let feed = core.open_feed(FeedKind::Following).await.unwrap();
    let page = core.feed_page(&feed, None, 50).await;
    assert!(page.iter().any(|e| e.content == "from my friend"), "saved notes are readable offline");

    core.shutdown().await;
    std::fs::remove_dir_all(&dir).ok();
}
