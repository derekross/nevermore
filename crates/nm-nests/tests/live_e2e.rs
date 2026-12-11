//! Against Nests' real servers (moq-auth + moq.nostrnests.com): a speaker
//! and a listener, both throwaway keys, on an unannounced room namespace.
//! Nothing is posted to Nostr. Opt-in: NM_NESTS_LIVE=1.

use std::time::Duration;

use nm_nests::room::{JoinOptions, RoomEvent, join};
use nostr::prelude::*;

const SERVER: &str = "https://moq.nostrnests.com:4443";
const AUTH: &str = "https://moq-auth.nostrnests.com";

fn nip98(keys: &Keys) -> String {
    EventBuilder::new(Kind::HttpAuth, "")
        .tags([Tag::parse(["u", &format!("{AUTH}/auth")]).unwrap(), Tag::parse(["method", "POST"]).unwrap()])
        .finalize(keys)
        .unwrap()
        .as_json()
}

#[tokio::test(flavor = "multi_thread")]
async fn heard_through_nests_servers() {
    if std::env::var("NM_NESTS_LIVE").as_deref() != Ok("1") {
        return;
    }
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let host = Keys::generate();
    let listener_key = Keys::generate();
    let d = format!("nevermore-test-{}", &Keys::generate().public_key().to_hex()[..12]);
    let ns = nm_nests::auth::namespace(&host.public_key().to_hex(), &d);

    let speak_token = nm_nests::auth::token(AUTH, &nip98(&host), &ns, true).await.expect("speaking token");
    let listen_token = nm_nests::auth::token(AUTH, &nip98(&listener_key), &ns, false).await.expect("listening token");
    println!("tokens issued ({} / {} bytes)", speak_token.len(), listen_token.len());

    let opts = |token: String, speak: Option<String>| JoinOptions {
        server: SERVER.into(),
        namespace: ns.clone(),
        token,
        speak_as: speak,
        roots: Vec::new(),
    };
    let mut listener = join(opts(listen_token, None)).await.expect("listener joins");
    let talker = join(opts(speak_token, Some(host.public_key().to_hex()))).await.expect("speaker joins");
    let mic = talker.mic.clone().unwrap();
    tokio::spawn(async move {
        for c in 0..500 {
            let chunk: Vec<f32> = (0..480)
                .map(|i| ((c * 480 + i) as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5)
                .collect();
            if mic.send(chunk).await.is_err() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });

    let (mut online, mut samples, mut loud) = (false, 0usize, 0usize);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while tokio::time::Instant::now() < deadline && samples < 48_000 {
        match tokio::time::timeout(Duration::from_secs(5), listener.events.recv()).await {
            Ok(Some(RoomEvent::Speaker { pubkey, online: true })) if pubkey == host.public_key().to_hex() => {
                online = true
            }
            Ok(Some(RoomEvent::Audio { pcm, .. })) => {
                samples += pcm.len();
                if nm_nests::codec::level(&pcm) > 0.2 {
                    loud += pcm.len();
                }
            }
            Ok(Some(RoomEvent::Closed(why))) => panic!("closed: {why}"),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => break,
        }
    }
    println!("announced: {online}, samples: {samples}, loud: {loud}");
    assert!(online, "the speaker was announced by the live relay");
    assert!(samples >= 48_000, "a second of audio came back through the live relay ({samples})");
    assert!(loud > samples / 2, "it's the tone ({loud}/{samples})");
    drop(talker);
}
