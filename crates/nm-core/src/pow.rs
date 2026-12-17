//! NIP-13 proof of work: measure it on incoming events, mine it on outgoing
//! ones. Mining happens before the event goes to the remote signer, so the
//! signer must sign it unchanged (Opal does; `nm_signer` checks).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use nostr_sdk::prelude::*;
use sha2::{Digest, Sha256};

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

/// The text an event's id is the hash of, cut around the nonce's digits:
/// they are all that changes between attempts. Building the whole event and
/// its JSON again for every attempt was most of the work of mining; this
/// way an attempt is one hash, resumed from after the unchanging start.
struct Preimage {
    /// The hash so far, of everything before the digits.
    head: Sha256,
    /// What follows the digits: the target, then the content.
    tail: Vec<u8>,
}

impl Preimage {
    /// `None` if the text doesn't come out as expected (checked against the
    /// real id of one attempt), and then mining goes the slow, sure way.
    fn of(unsigned: &UnsignedEvent, target: u8) -> Option<Self> {
        let placeholder = u64::MAX;
        let probe = with_nonce(unsigned, placeholder, target);
        let whole =
            serde_json::json!([0, probe.pubkey, probe.created_at, probe.kind, probe.tags, probe.content]).to_string();
        let tail = format!("\",\"{target}\"]],{}]", serde_json::to_string(&probe.content).ok()?);
        let before = whole.strip_suffix(&tail)?.strip_suffix(&placeholder.to_string())?;
        let mut head = Sha256::new();
        head.update(before.as_bytes());
        let made = Self { head, tail: tail.into_bytes() };
        let check = 7u64;
        (made.id(check)[..] == with_nonce(unsigned, check, target).compute_id().as_bytes()[..]).then_some(made)
    }

    fn id(&self, nonce: u64) -> [u8; 32] {
        // The digits, written without allocating.
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        let mut n = nonce;
        loop {
            at -= 1;
            digits[at] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        let mut h = self.head.clone();
        h.update(&digits[at..]);
        h.update(&self.tail);
        h.finalize().into()
    }
}

/// Mine `unsigned` to `target` leading zero bits using every core but one.
/// Blocking; run it off the async runtime. `None` if cancelled.
pub fn mine(unsigned: &UnsignedEvent, target: u8, job: &MiningJob) -> Option<UnsignedEvent> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).saturating_sub(1).max(1);
    let found: Arc<std::sync::Mutex<Option<UnsignedEvent>>> = Arc::default();
    let done = Arc::new(AtomicBool::new(false));
    let fast = Preimage::of(unsigned, target);
    let fast = fast.as_ref();
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (found, done, job) = (found.clone(), done.clone(), job.clone());
            scope.spawn(move || {
                let mut nonce = t as u64;
                let mut local = 0u64;
                while !done.load(Ordering::Relaxed) && !job.is_cancelled() {
                    let hit = match fast {
                        Some(p) => leading_zero_bits(&p.id(nonce)) >= target,
                        None => {
                            leading_zero_bits(with_nonce(unsigned, nonce, target).compute_id().as_bytes()) >= target
                        }
                    };
                    local += 1;
                    if local == 1024 {
                        job.hashes.fetch_add(local, Ordering::Relaxed);
                        local = 0;
                    }
                    if hit {
                        // The event itself, with its id worked out the usual way.
                        let mut c = with_nonce(unsigned, nonce, target);
                        let id = c.compute_id();
                        if leading_zero_bits(id.as_bytes()) >= target {
                            c.id = Some(id);
                            let mut slot = found.lock().unwrap();
                            if slot.is_none() {
                                *slot = Some(c);
                            }
                            done.store(true, Ordering::Relaxed);
                            break;
                        }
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

    #[test]
    fn the_quick_way_gives_the_same_ids() {
        // Awkward content and tags: quotes, newlines, emoji, an old nonce.
        let unsigned = EventBuilder::new(Kind::TextNote, "say \"hi\"\n\u{1F426}\u{200d} \\ <tab>\t ok")
            .tags([Tag::hashtag("raven"), Tag::parse(["nonce", "5", "3"]).unwrap()])
            .finalize_unsigned(Keys::generate().public_key());
        let fast = Preimage::of(&unsigned, 21).expect("the text splits around the nonce");
        for nonce in [0, 1, 9, 10, 12345, u64::MAX - 1, u64::MAX] {
            assert_eq!(fast.id(nonce)[..], with_nonce(&unsigned, nonce, 21).compute_id().as_bytes()[..], "{nonce}");
        }
    }

    /// Prints the speed: `cargo test -p nm-core --release pow::tests::speed -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn speed() {
        eprintln!("{:.0} hashes a second, all threads", measure_rate(1500));
        // One thread, each way, on the same event.
        let unsigned = EventBuilder::new(Kind::TextNote, "measuring proof-of-work speed")
            .finalize_unsigned(Keys::generate().public_key());
        let fast = Preimage::of(&unsigned, 21).unwrap();
        let per_second = |attempt: &dyn Fn(u64)| {
            let (start, mut n) = (Instant::now(), 0u64);
            while start.elapsed().as_millis() < 1000 {
                attempt(n);
                n += 1;
            }
            n
        };
        let quick = per_second(&|n| _ = std::hint::black_box(fast.id(n)));
        let slow = per_second(&|n| _ = std::hint::black_box(with_nonce(&unsigned, n, 21).compute_id()));
        eprintln!("one thread: {quick} a second, {slow} the old way ({:.1}x)", quick as f64 / slow as f64);
    }
}
