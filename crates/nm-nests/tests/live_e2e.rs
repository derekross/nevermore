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
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        for c in 0..500 {
            tick.tick().await;
            let chunk: Vec<f32> = (0..480)
                .map(|i| ((c * 480 + i) as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5)
                .collect();
            if mic.send(chunk).await.is_err() {
                break;
            }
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

/// For the browser interop check (packaging/dev/nests-web-interop): speak a
/// tone on Nests' servers for a while and write the namespace and a listen
/// token to $NM_NESTS_HANDOFF. Opt-in: NM_NESTS_LIVE=speaker.
#[tokio::test(flavor = "multi_thread")]
async fn speaker_for_browser() {
    if std::env::var("NM_NESTS_LIVE").as_deref() != Ok("speaker") {
        return;
    }
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let host = Keys::generate();
    let d = format!("nevermore-web-{}", &Keys::generate().public_key().to_hex()[..12]);
    let ns = nm_nests::auth::namespace(&host.public_key().to_hex(), &d);
    let speak = nm_nests::auth::token(AUTH, &nip98(&host), &ns, true).await.expect("speaking token");
    let listen = nm_nests::auth::token(AUTH, &nip98(&Keys::generate()), &ns, false).await.expect("listening token");
    let talker = join(JoinOptions {
        server: SERVER.into(),
        namespace: ns.clone(),
        token: speak,
        speak_as: Some(host.public_key().to_hex()),
        roots: Vec::new(),
    })
    .await
    .expect("speaker joins");
    let handoff = std::env::var("NM_NESTS_HANDOFF").expect("NM_NESTS_HANDOFF");
    std::fs::write(
        &handoff,
        serde_json::json!({"namespace": ns, "token": listen, "speaker": host.public_key().to_hex()}).to_string(),
    )
    .unwrap();
    println!("speaking in {ns}");
    let mic = talker.mic.clone().unwrap();
    let secs: u64 = std::env::var("NM_NESTS_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    // A fixed-rate clock, like a real microphone (sleep() drifts slow).
    let mut tick = tokio::time::interval(Duration::from_millis(10));
    for c in 0..(secs * 100) as usize {
        tick.tick().await;
        let chunk: Vec<f32> =
            (0..480).map(|i| ((c * 480 + i) as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5).collect();
        if mic.send(chunk).await.is_err() {
            break;
        }
    }
    drop(talker);
}

/// The other direction (packaging/dev/nests-web-interop): the Nests web
/// client's publisher speaks; Nevermore listens. Writes the namespace and a
/// speaking token for a throwaway host key to $NM_NESTS_HANDOFF, then waits
/// for that key's broadcast. Opt-in: NM_NESTS_LIVE=listener.
#[tokio::test(flavor = "multi_thread")]
async fn listener_for_browser() {
    if std::env::var("NM_NESTS_LIVE").as_deref() != Ok("listener") {
        return;
    }
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let host = Keys::generate();
    let d = format!("nevermore-web-{}", &Keys::generate().public_key().to_hex()[..12]);
    let ns = nm_nests::auth::namespace(&host.public_key().to_hex(), &d);
    let speak = nm_nests::auth::token(AUTH, &nip98(&host), &ns, true).await.expect("speaking token");
    let listen = nm_nests::auth::token(AUTH, &nip98(&Keys::generate()), &ns, false).await.expect("listening token");
    let mut listener = join(JoinOptions {
        server: SERVER.into(),
        namespace: ns.clone(),
        token: listen,
        speak_as: None,
        roots: Vec::new(),
    })
    .await
    .expect("listener joins");
    let handoff = std::env::var("NM_NESTS_HANDOFF").expect("NM_NESTS_HANDOFF");
    std::fs::write(
        &handoff,
        serde_json::json!({"namespace": ns, "token": speak, "speaker": host.public_key().to_hex()}).to_string(),
    )
    .unwrap();
    let who = host.public_key().to_hex();
    let (mut online, mut samples, mut loud) = (false, 0usize, 0usize);
    let (mut trace, mut pcm_all) = (Vec::new(), Vec::new());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(90);
    // Three seconds of the browser's tone.
    while tokio::time::Instant::now() < deadline && samples < 3 * 48_000 {
        match tokio::time::timeout(Duration::from_secs(60), listener.events.recv()).await {
            Ok(Some(RoomEvent::Speaker { pubkey, online: true })) if pubkey == who => online = true,
            Ok(Some(RoomEvent::Audio { pcm, .. })) => {
                samples += pcm.len();
                pcm_all.extend_from_slice(&pcm);
                trace.push(format!("{}:{:.2}", pcm.len(), nm_nests::codec::level(&pcm)));
                // Chromium's mic noise suppression fades a steady tone to
                // about a fifth, so "sound" here is anything above silence.
                if nm_nests::codec::level(&pcm) > 0.01 {
                    loud += pcm.len();
                }
            }
            Ok(Some(RoomEvent::Closed(why))) => panic!("closed: {why}"),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => break,
        }
    }
    println!("web speaker announced: {online}, samples: {samples}, loud: {loud}");
    if std::env::var("NM_NESTS_TRACE").is_ok() {
        println!("trace: {}", trace.join(" "));
    }
    assert!(online, "the web client's broadcast was announced");
    assert!(samples >= 3 * 48_000, "three seconds of audio from the web client ({samples})");
    // The pitch, from zero crossings over the last two seconds.
    let tail = &pcm_all[pcm_all.len() - 2 * 48_000..];
    let crossings = tail.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    let hz = crossings as f64 / 2.0 / 2.0;
    println!("pitch: {hz:.0} Hz");
    assert!(loud > samples * 9 / 10, "sound in every frame, no gaps ({loud}/{samples})");
    assert!((hz - 440.0).abs() < 10.0, "it's the 440 Hz tone ({hz:.0} Hz)");
}
