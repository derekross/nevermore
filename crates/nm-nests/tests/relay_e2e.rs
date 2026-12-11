//! Two clients in one room on a local moq-relay: one speaks a tone, the
//! other hears it. Needs a moq-relay binary: NM_MOQ_RELAY=/path/to/moq-relay
//! (skipped without) and openssl for a throwaway certificate.

use std::process::{Child, Command};
use std::time::Duration;

use nm_nests::room::{JoinOptions, RoomEvent, join};

struct Relay(Child, std::path::PathBuf);
impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn start_relay(bin: &str) -> (Relay, String, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("nm-moq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (ca, ca_key, cert, key, csr, ext) = (
        dir.join("ca.pem"),
        dir.join("ca.key"),
        dir.join("cert.pem"),
        dir.join("key.pem"),
        dir.join("leaf.csr"),
        dir.join("leaf.ext"),
    );
    std::fs::write(&ext, "subjectAltName=IP:127.0.0.1,DNS:localhost\nbasicConstraints=CA:FALSE\n").unwrap();
    let run = |args: &[&std::ffi::OsStr]| Command::new("openssl").args(args).output().unwrap().status.success();
    let os = |s: &str| std::ffi::OsString::from(s);
    // A throwaway CA, and a leaf for 127.0.0.1 signed by it.
    let ok = run(&[
        &os("req"),
        &os("-x509"),
        &os("-newkey"),
        &os("ec"),
        &os("-pkeyopt"),
        &os("ec_paramgen_curve:prime256v1"),
        &os("-nodes"),
        &os("-days"),
        &os("2"),
        &os("-subj"),
        &os("/CN=nm-test-ca"),
        &os("-keyout"),
        ca_key.as_os_str(),
        &os("-out"),
        ca.as_os_str(),
    ]) && run(&[
        &os("req"),
        &os("-newkey"),
        &os("ec"),
        &os("-pkeyopt"),
        &os("ec_paramgen_curve:prime256v1"),
        &os("-nodes"),
        &os("-subj"),
        &os("/CN=localhost"),
        &os("-keyout"),
        key.as_os_str(),
        &os("-out"),
        csr.as_os_str(),
    ]) && run(&[
        &os("x509"),
        &os("-req"),
        &os("-in"),
        csr.as_os_str(),
        &os("-CA"),
        ca.as_os_str(),
        &os("-CAkey"),
        ca_key.as_os_str(),
        &os("-CAcreateserial"),
        &os("-days"),
        &os("2"),
        &os("-extfile"),
        ext.as_os_str(),
        &os("-out"),
        cert.as_os_str(),
    ]);
    assert!(ok, "openssl made a certificate");
    let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = Command::new(bin)
        .arg("--listen")
        .arg(format!("127.0.0.1:{port}"))
        .arg("--listen-tls-cert")
        .arg(&cert)
        .arg("--listen-tls-key")
        .arg(&key)
        .args(["--auth-public", ""])
        .stdout(std::process::Stdio::null())
        .stderr(std::fs::File::create(dir.join("relay.log")).unwrap())
        .spawn()
        .expect("moq-relay runs");
    std::thread::sleep(Duration::from_millis(800));
    (Relay(child, dir.clone()), format!("https://127.0.0.1:{port}"), ca)
}

#[tokio::test(flavor = "multi_thread")]
async fn speaker_is_heard() {
    let Ok(bin) = std::env::var("NM_MOQ_RELAY") else { return };
    let (_relay, server, cert) = start_relay(&bin);
    let ns = nm_nests::auth::namespace(&"ab".repeat(32), "test-room");
    let speaker = "cd".repeat(32);
    let opts = |speak: Option<String>| JoinOptions {
        server: server.clone(),
        namespace: ns.clone(),
        token: String::new(),
        speak_as: speak,
        roots: vec![cert.clone()],
    };

    let mut listener = join(opts(None)).await.expect("listener joins");
    let talker = join(opts(Some(speaker.clone()))).await.expect("speaker joins");
    let mic = talker.mic.clone().unwrap();
    // Four seconds of a 440 Hz tone, in 10 ms chunks, in real time.
    tokio::spawn(async move {
        for c in 0..400 {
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
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while tokio::time::Instant::now() < deadline && samples < 48_000 {
        match tokio::time::timeout(Duration::from_secs(3), listener.events.recv()).await {
            Ok(Some(RoomEvent::Speaker { pubkey, online: true })) => {
                assert_eq!(pubkey, speaker);
                online = true;
            }
            Ok(Some(RoomEvent::Audio { pubkey, pcm })) => {
                assert_eq!(pubkey, speaker);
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
    assert!(online, "the speaker was announced");
    assert!(samples >= 48_000, "a second of audio arrived ({samples} samples)");
    assert!(loud > samples / 2, "it's the tone, not silence ({loud}/{samples})");
    drop(talker);
}
