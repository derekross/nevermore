//! NIP-13 proof of work: measure it on incoming events, mine it on outgoing
//! ones. Mining happens before the event goes to the remote signer, so the
//! signer must sign it unchanged (Opal does; `nm_signer` checks).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use nostr_sdk::prelude::*;

/// Leading zero bits of a 32-byte id.
pub fn leading_zero_bits(id: &[u8]) -> u8 {
    let mut bits = 0u8;
    for byte in id {
        if *byte == 0 {
            bits += 8;
        } else {
            bits += byte.leading_zeros() as u8;
            break;
        }
    }
    bits
}

/// The proof of work an event can claim: its id's leading zero bits, but
/// never more than the target committed in its `["nonce", n, target]` tag.
/// Without a commitment it counts as zero, so lucky ids don't qualify.
pub fn pow_of(event: &Event) -> u8 {
    let committed = event
        .tags
        .iter()
        .find(|t| t.kind() == "nonce")
        .and_then(|t| t.as_slice().get(2))
        .and_then(|v| v.parse::<u8>().ok());
    match committed {
        Some(target) => leading_zero_bits(event.id.as_bytes()).min(target),
        None => 0,
    }
}

/// A running (or finished) mining job: cancel it, or read its progress.
#[derive(Debug, Clone, Default)]
pub struct MiningJob {
    cancel: Arc<AtomicBool>,
    hashes: Arc<AtomicU64>,
}

impl MiningJob {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    /// Hashes tried so far, across all threads.
    pub fn hashes(&self) -> u64 {
        self.hashes.load(Ordering::Relaxed)
    }
}

fn with_nonce(base: &UnsignedEvent, nonce: u64, target: u8) -> UnsignedEvent {
    let mut e = base.clone();
    let mut tags: Vec<Tag> = e.tags.iter().filter(|t| t.kind() != "nonce").cloned().collect();
    tags.push(Tag::parse(["nonce", &nonce.to_string(), &target.to_string()]).expect("valid nonce tag"));
    e.tags = Tags::from_list(tags);
    e.id = None;
    e
}

/// Mine `unsigned` to `target` leading zero bits using every core but one.
/// Blocking; run it off the async runtime. `None` if cancelled.
pub fn mine(unsigned: &UnsignedEvent, target: u8, job: &MiningJob) -> Option<UnsignedEvent> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).saturating_sub(1).max(1);
    let found: Arc<std::sync::Mutex<Option<UnsignedEvent>>> = Arc::default();
    let done = Arc::new(AtomicBool::new(false));
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (found, done, job) = (found.clone(), done.clone(), job.clone());
            scope.spawn(move || {
                let mut nonce = t as u64;
                let mut local = 0u64;
                while !done.load(Ordering::Relaxed) && !job.is_cancelled() {
                    let candidate = with_nonce(unsigned, nonce, target);
                    let id = candidate.compute_id();
                    local += 1;
                    if local == 1024 {
                        job.hashes.fetch_add(local, Ordering::Relaxed);
                        local = 0;
                    }
                    if leading_zero_bits(id.as_bytes()) >= target {
                        let mut slot = found.lock().unwrap();
                        if slot.is_none() {
                            let mut c = candidate;
                            c.id = Some(id);
                            *slot = Some(c);
                        }
                        done.store(true, Ordering::Relaxed);
                        break;
                    }
                    nonce += threads as u64;
                }
                job.hashes.fetch_add(local, Ordering::Relaxed);
            });
        }
    });
    if job.is_cancelled() {
        return None;
    }
    found.lock().unwrap().take()
}

/// Hashes per second on this machine, measured for about `ms` milliseconds.
pub fn measure_rate(ms: u64) -> f64 {
    let probe = EventBuilder::new(Kind::TextNote, "measuring proof-of-work speed")
        .finalize_unsigned(Keys::generate().public_key());
    let job = MiningJob::new();
    let start = Instant::now();
    let watcher = job.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(ms));
        watcher.cancel();
    });
    let _ = mine(&probe, 64, &job); // unreachable target: runs until cancelled
    job.hashes() as f64 / start.elapsed().as_secs_f64()
}

/// Expected seconds to reach `bits` at `rate` hashes per second.
pub fn estimate_seconds(bits: u8, rate: f64) -> f64 {
    if rate <= 0.0 {
        return f64::INFINITY;
    }
    2f64.powi(bits as i32) / rate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_leading_zero_bits() {
        assert_eq!(leading_zero_bits(&[0, 0, 0x0f, 0xff]), 20);
        assert_eq!(leading_zero_bits(&[0x80]), 0);
        assert_eq!(leading_zero_bits(&[0x01]), 7);
    }

    #[test]
    fn mines_signs_and_keeps_the_proof() {
        let keys = Keys::generate();
        let unsigned = EventBuilder::new(Kind::TextNote, "hello").finalize_unsigned(keys.public_key());
        let mined = mine(&unsigned, 12, &MiningJob::new()).expect("mined");
        let event = mined.finalize(&keys).unwrap();
        assert!(event.verify().is_ok());
        assert!(pow_of(&event) >= 12);
        assert_eq!(pow_of(&event), 12, "capped at the committed target");
    }

    #[test]
    fn uncommitted_ids_count_as_zero() {
        let keys = Keys::generate();
        let e = EventBuilder::new(Kind::TextNote, "no nonce").finalize(&keys).unwrap();
        assert_eq!(pow_of(&e), 0);
    }

    #[test]
    fn cancelling_stops_mining() {
        let unsigned = EventBuilder::new(Kind::TextNote, "x").finalize_unsigned(Keys::generate().public_key());
        let job = MiningJob::new();
        let j = job.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            j.cancel();
        });
        assert!(mine(&unsigned, 64, &job).is_none());
        assert!(job.hashes() > 0);
    }
}
