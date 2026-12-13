//! Speakers and microphone (cpal). Streams live on their own thread (cpal
//! streams can't move between threads); dropping the handle stops them.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use tokio::sync::mpsc;

use crate::{Error, Result, SAMPLE_RATE};

/// Start playing a speaker once this much is buffered (jitter), and never
/// hold more than the cap (drop the oldest: stay live).
const JITTER: usize = SAMPLE_RATE as usize * 150 / 1000;
const CAP: usize = SAMPLE_RATE as usize;

#[derive(Default)]
struct Mixer {
    queues: HashMap<String, (VecDeque<f32>, bool)>,
    volume: f32,
}

impl Mixer {
    fn push(&mut self, who: &str, pcm: &[f32]) {
        let (q, _) = self.queues.entry(who.to_string()).or_default();
        q.extend(pcm);
        while q.len() > CAP {
            q.pop_front();
        }
    }

    /// The next 48 kHz sample, all speakers summed.
    fn next(&mut self) -> f32 {
        let mut sum = 0.0;
        for (q, playing) in self.queues.values_mut() {
            if !*playing && q.len() >= JITTER {
                *playing = true;
            }
            if *playing {
                match q.pop_front() {
                    Some(s) => sum += s,
                    None => *playing = false,
                }
            }
        }
        (sum * self.volume).clamp(-1.0, 1.0)
    }
}

/// Output: push decoded audio per speaker; it's mixed and played.
pub struct Speakers {
    mixer: Arc<Mutex<Mixer>>,
    stop: Arc<AtomicBool>,
}

impl Speakers {
    pub fn open() -> Result<Self> {
        let mixer = Arc::new(Mutex::new(Mixer { volume: 1.0, ..Default::default() }));
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (m, s) = (mixer.clone(), stop.clone());
        std::thread::Builder::new()
            .name("nests-out".into())
            .spawn(move || {
                let stream = (|| -> Result<cpal::Stream> {
                    let device = cpal::default_host()
                        .default_output_device()
                        .ok_or_else(|| Error::Audio("no speakers or headphones found".into()))?;
                    let config = device.default_output_config().map_err(|e| Error::Audio(e.to_string()))?;
                    let rate = config.sample_rate().0 as f64;
                    let channels = config.channels() as usize;
                    let step = SAMPLE_RATE as f64 / rate;
                    // Linear resampling from 48 kHz to the device rate.
                    let (mut pos, mut a, mut b) = (0.0f64, 0.0f32, 0.0f32);
                    let mut fill = move |out: &mut [f32]| {
                        let mut mixer = m.lock().unwrap_or_else(|p| p.into_inner());
                        for frame in out.chunks_mut(channels) {
                            while pos >= 1.0 {
                                a = b;
                                b = mixer.next();
                                pos -= 1.0;
                            }
                            let v = a + (b - a) * pos as f32;
                            pos += step;
                            frame.fill(v);
                        }
                    };
                    let err = |e| tracing::warn!("speaker stream: {e}");
                    let stream = match config.sample_format() {
                        cpal::SampleFormat::F32 => {
                            device.build_output_stream(&config.into(), move |out: &mut [f32], _| fill(out), err, None)
                        }
                        cpal::SampleFormat::I16 => {
                            let mut tmp = Vec::new();
                            device.build_output_stream(
                                &config.into(),
                                move |out: &mut [i16], _| {
                                    tmp.resize(out.len(), 0.0);
                                    fill(&mut tmp);
                                    for (o, s) in out.iter_mut().zip(&tmp) {
                                        *o = (s * i16::MAX as f32) as i16;
                                    }
                                },
                                err,
                                None,
                            )
                        }
                        f => return Err(Error::Audio(format!("unsupported speaker format {f:?}"))),
                    }
                    .map_err(|e| Error::Audio(e.to_string()))?;
                    stream.play().map_err(|e| Error::Audio(e.to_string()))?;
                    Ok(stream)
                })();
                let ok = stream.is_ok();
                let _ = ready_tx.send(stream.as_ref().map(|_| ()).map_err(|e| e.to_string()));
                if ok {
                    while !s.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
                drop(stream);
            })
            .map_err(|e| Error::Audio(e.to_string()))?;
        ready_rx.recv().map_err(|e| Error::Audio(e.to_string()))?.map_err(Error::Audio)?;
        Ok(Self { mixer, stop })
    }

    pub fn push(&self, who: &str, pcm: &[f32]) {
        if let Ok(mut m) = self.mixer.lock() {
            m.push(who, pcm);
        }
    }

    pub fn set_volume(&self, v: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            m.volume = v.clamp(0.0, 2.0);
        }
    }

    pub fn forget(&self, who: &str) {
        if let Ok(mut m) = self.mixer.lock() {
            m.queues.remove(who);
        }
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Input: the default microphone, as 48 kHz mono chunks. Open only while
/// you're speaking; muting drops samples before they leave this computer.
pub struct Microphone {
    stop: Arc<AtomicBool>,
    pub muted: Arc<AtomicBool>,
    /// The loudest the microphone heard since last read (RMS, f32 bits),
    /// muted or not: read it with `take_level`.
    level: Arc<AtomicU32>,
}

impl Microphone {
    pub fn open(out: mpsc::Sender<Vec<f32>>) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let muted = Arc::new(AtomicBool::new(false));
        let level = Arc::new(AtomicU32::new(0));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (s, mu, lv) = (stop.clone(), muted.clone(), level.clone());
        std::thread::Builder::new()
            .name("nests-in".into())
            .spawn(move || {
                let stream = (|| -> Result<cpal::Stream> {
                    let device = cpal::default_host()
                        .default_input_device()
                        .ok_or_else(|| Error::Audio("no microphone found".into()))?;
                    let config = device.default_input_config().map_err(|e| Error::Audio(e.to_string()))?;
                    let rate = config.sample_rate().0 as f64;
                    let channels = config.channels() as usize;
                    let step = rate / SAMPLE_RATE as f64;
                    let (mut pos, mut last) = (0.0f64, 0.0f32);
                    let mut take = move |input: &[f32]| {
                        let mono: Vec<f32> =
                            input.chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect();
                        // Linear resampling from the device rate to 48 kHz.
                        let mut out = Vec::with_capacity((mono.len() as f64 / step) as usize + 2);
                        while pos < mono.len() as f64 {
                            let i = pos.floor() as usize;
                            let prev = if i == 0 { last } else { mono[i - 1] };
                            let frac = (pos - pos.floor()) as f32;
                            out.push(prev + (mono[i] - prev) * frac);
                            pos += step;
                        }
                        pos -= mono.len() as f64;
                        if let Some(l) = mono.last() {
                            last = *l;
                        }
                        // Non-negative floats order like their bits.
                        lv.fetch_max(crate::codec::level(&mono).to_bits(), Ordering::Relaxed);
                        if mu.load(Ordering::Relaxed) {
                            out.iter_mut().for_each(|s| *s = 0.0);
                        }
                        out
                    };
                    let out2 = out.clone();
                    let err = |e| tracing::warn!("microphone stream: {e}");
                    let stream = match config.sample_format() {
                        cpal::SampleFormat::F32 => device.build_input_stream(
                            &config.into(),
                            move |input: &[f32], _| {
                                let _ = out2.try_send(take(input));
                            },
                            err,
                            None,
                        ),
                        cpal::SampleFormat::I16 => device.build_input_stream(
                            &config.into(),
                            move |input: &[i16], _| {
                                let f: Vec<f32> = input.iter().map(|s| *s as f32 / i16::MAX as f32).collect();
                                let _ = out2.try_send(take(&f));
                            },
                            err,
                            None,
                        ),
                        f => return Err(Error::Audio(format!("unsupported microphone format {f:?}"))),
                    }
                    .map_err(|e| Error::Audio(e.to_string()))?;
                    stream.play().map_err(|e| Error::Audio(e.to_string()))?;
                    Ok(stream)
                })();
                let ok = stream.is_ok();
                let _ = ready_tx.send(stream.as_ref().map(|_| ()).map_err(|e| e.to_string()));
                if ok {
                    while !s.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
                drop(stream);
            })
            .map_err(|e| Error::Audio(e.to_string()))?;
        ready_rx.recv().map_err(|e| Error::Audio(e.to_string()))?.map_err(Error::Audio)?;
        Ok(Self { stop, muted, level })
    }

    /// The loudest level heard since the last call (0 when silent).
    pub fn take_level(&self) -> f32 {
        f32::from_bits(self.level.swap(0, Ordering::Relaxed))
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_waits_for_jitter_then_sums_and_caps() {
        let mut m = Mixer { volume: 1.0, ..Default::default() };
        m.push("a", &vec![0.25; JITTER - 1]);
        assert_eq!(m.next(), 0.0, "not enough buffered yet");
        m.push("a", &[0.25, 0.25]);
        m.push("b", &vec![0.5; JITTER]);
        assert_eq!(m.next(), 0.75);
        m.push("c", &vec![0.9; CAP + 100]);
        assert_eq!(m.queues["c"].0.len(), CAP, "stays live");
    }
}
