//! A voice note's waveform (NIP-A0 `imeta waveform`): the recording decoded
//! and reduced to a row of loudness bars, 0–100.

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// How many bars a waveform has.
pub const BARS: usize = 64;

/// Bars (0–100) and the duration in seconds, or `None` if the audio can't be
/// read. `ext` is a hint ("m4a", "mp3", "wav").
pub fn waveform(bytes: Vec<u8>, ext: &str) -> Option<(Vec<u8>, f64)> {
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(ext);
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .ok()?;
    let mut format = probed.format;
    let track = format.default_track()?.clone();
    let rate = track.codec_params.sample_rate? as f64;
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).ok()?;
    // Mean square per 10 ms window, mono.
    let window = (rate / 100.0).max(1.0) as usize;
    let (mut energies, mut acc, mut n, mut total) = (Vec::new(), 0f64, 0usize, 0usize);
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track.id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else { continue };
        let spec = *decoded.spec();
        let channels = spec.channels.count().max(1);
        let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buf.copy_interleaved_ref(decoded);
        for frame in buf.samples().chunks(channels) {
            let v = frame.iter().sum::<f32>() as f64 / channels as f64;
            acc += v * v;
            n += 1;
            total += 1;
            if n == window {
                energies.push(acc / n as f64);
                acc = 0.0;
                n = 0;
            }
            // Ten minutes is far past any voice note: stop reading.
            if total > rate as usize * 600 {
                break;
            }
        }
    }
    if energies.is_empty() {
        return None;
    }
    let seconds = total as f64 / rate;
    // Group windows into bars; loudness as RMS, scaled to the loudest bar.
    let len = energies.len();
    let rms: Vec<f64> = (0..BARS)
        .map(|i| {
            let (a, b) = (i * len / BARS, ((i + 1) * len / BARS).max(i * len / BARS + 1).min(len));
            let c = &energies[a.min(len - 1)..b.max(a.min(len - 1) + 1)];
            (c.iter().sum::<f64>() / c.len() as f64).sqrt()
        })
        .collect();
    let peak = rms.iter().cloned().fold(0.0, f64::max);
    let bars = rms.iter().map(|r| if peak > 0.0 { ((r / peak) * 100.0).round() as u8 } else { 0 }).collect();
    Some((bars, seconds))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_wav_has_a_shape() {
        // One second quiet, one second loud, 8 kHz mono 16-bit.
        let rate = 8000u32;
        let mut pcm = Vec::new();
        for i in 0..rate * 2 {
            let amp = if i < rate { 1000.0 } else { 20000.0 };
            let v = ((i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * amp) as i16;
            pcm.extend_from_slice(&v.to_le_bytes());
        }
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(&pcm);
        let (bars, secs) = super::waveform(wav, "wav").unwrap();
        assert!((secs - 2.0).abs() < 0.05, "{secs}");
        assert_eq!(bars.len(), super::BARS);
        assert!(bars[..20].iter().all(|b| *b < 15) && bars[40..].iter().all(|b| *b > 85), "{bars:?}");
        assert!(super::waveform(b"not audio".to_vec(), "m4a").is_none());
    }
}
