//! The real audio stack (cpal → ALSA → PipeWire), pointed at a silent
//! virtual device by the caller (PIPEWIRE_NODE), so nothing is heard and no
//! microphone is opened. Opt-in: NM_AUDIO_TEST=speakers or =mic.
//! The script in packaging/dev/audio-device-test.sh sets it all up.

use std::time::Duration;

#[test]
fn speakers_play() {
    if std::env::var("NM_AUDIO_TEST").as_deref() != Ok("speakers") {
        return;
    }
    let speakers = nm_nests::device::Speakers::open().expect("an output device");
    // Two seconds of a 440 Hz tone from one "speaker", in 20 ms frames.
    for c in 0..100 {
        let frame: Vec<f32> =
            (0..960).map(|i| ((c * 960 + i) as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5).collect();
        speakers.push("tone", &frame);
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(500));
}

#[tokio::test(flavor = "multi_thread")]
async fn microphone_captures() {
    if std::env::var("NM_AUDIO_TEST").as_deref() != Ok("mic") {
        return;
    }
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);
    let mic = nm_nests::device::Microphone::open(tx).expect("an input device");
    let (mut samples, mut loud) = (0usize, 0usize);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
    while samples < 48_000 && tokio::time::Instant::now() < deadline {
        if let Ok(Some(chunk)) = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
            samples += chunk.len();
            if nm_nests::codec::level(&chunk) > 0.1 {
                loud += chunk.len();
            }
        }
    }
    println!("captured {samples} samples, {loud} loud");
    assert!(samples >= 48_000, "a second of 48 kHz mono arrived ({samples})");
    assert!(loud > samples / 2, "it heard the tone ({loud}/{samples})");
    // Muting stops sound reaching the room.
    mic.muted.store(true, std::sync::atomic::Ordering::Relaxed);
    tokio::time::sleep(Duration::from_millis(300)).await;
    while rx.try_recv().is_ok() {}
    let mut muted_loud = 0;
    for _ in 0..10 {
        if let Ok(Some(c)) = tokio::time::timeout(Duration::from_millis(500), rx.recv()).await
            && nm_nests::codec::level(&c) > 0.1
        {
            muted_loud += 1;
        }
    }
    assert_eq!(muted_loud, 0, "nothing loud while muted");
}
