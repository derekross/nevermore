//! Opus: 20 ms of 48 kHz mono in, a packet out, and back.

use crate::{Error, FRAME, Result, SAMPLE_RATE};

pub struct Encoder(opus::Encoder);

impl Encoder {
    pub fn new() -> Result<Self> {
        let mut e = opus::Encoder::new(SAMPLE_RATE, opus::Channels::Mono, opus::Application::Voip)
            .map_err(|e| Error::Audio(e.to_string()))?;
        let _ = e.set_bitrate(opus::Bitrate::Bits(32_000));
        Ok(Self(e))
    }

    /// One frame ([`FRAME`] samples, -1..1) → one packet.
    pub fn encode(&mut self, pcm: &[f32]) -> Result<Vec<u8>> {
        debug_assert_eq!(pcm.len(), FRAME);
        self.0.encode_vec_float(pcm, 1500).map_err(|e| Error::Audio(e.to_string()))
    }
}

pub struct Decoder {
    inner: opus::Decoder,
    channels: usize,
    buf: Vec<f32>,
}

impl Decoder {
    /// Opus always decodes at 48 kHz here; `channels` is the stream's.
    pub fn new(channels: u32) -> Result<Self> {
        let ch = if channels >= 2 { opus::Channels::Stereo } else { opus::Channels::Mono };
        let inner = opus::Decoder::new(SAMPLE_RATE, ch).map_err(|e| Error::Audio(e.to_string()))?;
        let channels = if channels >= 2 { 2 } else { 1 };
        Ok(Self { inner, channels, buf: vec![0.0; 5760 * 2] })
    }

    /// A packet → mono samples (stereo is averaged).
    pub fn decode(&mut self, packet: &[u8]) -> Result<Vec<f32>> {
        let n = self.inner.decode_float(packet, &mut self.buf, false).map_err(|e| Error::Audio(e.to_string()))?;
        Ok(if self.channels == 2 {
            self.buf[..n * 2].chunks(2).map(|s| (s[0] + s[1]) * 0.5).collect()
        } else {
            self.buf[..n].to_vec()
        })
    }
}

/// Loudness of a chunk (RMS), for the speaking indicator.
pub fn level(pcm: &[f32]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    (pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_a_tone() {
        let mut enc = Encoder::new().unwrap();
        let mut dec = Decoder::new(1).unwrap();
        let mut out = Vec::new();
        for f in 0..25 {
            let pcm: Vec<f32> = (0..FRAME)
                .map(|i| ((f * FRAME + i) as f32 * 440.0 * std::f32::consts::TAU / SAMPLE_RATE as f32).sin() * 0.5)
                .collect();
            out.extend(dec.decode(&enc.encode(&pcm).unwrap()).unwrap());
        }
        assert_eq!(out.len(), 25 * FRAME);
        // After the codec settles, the tone is there (~0.35 RMS for 0.5 amplitude).
        let l = level(&out[FRAME * 5..]);
        assert!(l > 0.2 && l < 0.5, "level {l}");
    }
}
