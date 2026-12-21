//! One gate for every lookup sent to relays.
//!
//! A lookup is a request that is opened, answered and closed. Left to
//! themselves they went out as fast as the app thought of them: a fresh
//! sign-in sent a thousand in half a minute and had a hundred open at once
//! on one relay, and the relays answered "too many concurrent REQs",
//! "too many subscriptions" and "rate-limited" within seconds. So only a
//! few are open at a time and the rest wait their turn; and when one of
//! your relays says to slow down, everything waits a moment.
//!
//! The columns' live subscriptions don't pass through here: they are few
//! and stay open.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::time::Instant;

use tokio::sync::{Semaphore, SemaphorePermit};

/// Lookups someone is waiting on (a thread, a quoted note) open at once.
const OPEN_AT_ONCE: usize = 6;
/// Background lookups (profiles, counts, deletions) open at once. They have
/// their own turnstile so a pile of them never holds up the first kind.
const QUIET_AT_ONCE: usize = 3;
/// How long to hold off when a relay says to slow down without saying for
/// how long; twice as long each time it says so again soon after.
const FIRST_PAUSE: Duration = Duration::from_secs(2);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// Said again within this long, it counts as "again".
const AGAIN_WITHIN: Duration = Duration::from_secs(90);

#[derive(Default)]
struct Pause {
    until: Option<Instant>,
    /// When a relay last asked, and how many times running.
    last: Option<Instant>,
    running: u32,
}

pub(crate) struct Gate {
    open: Semaphore,
    quiet: Semaphore,
    pause: Mutex<Pause>,
    /// Lookups let through, and times a relay said to slow down (for the log).
    pub(crate) sent: AtomicU64,
    pub(crate) slowed: AtomicU64,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            open: Semaphore::new(OPEN_AT_ONCE),
            quiet: Semaphore::new(QUIET_AT_ONCE),
            pause: Default::default(),
            sent: Default::default(),
            slowed: Default::default(),
        }
    }
}

impl Gate {
    /// Wait for a turn. The lookup is counted as open until what this
    /// returns is dropped.
    pub(crate) async fn enter(&self, quietly: bool) -> SemaphorePermit<'_> {
        let turnstile = if quietly { &self.quiet } else { &self.open };
        let turn = turnstile.acquire().await.expect("the gate is never closed");
        loop {
            let until = self.pause.lock().expect("not poisoned").until;
            match until.and_then(|u| u.checked_duration_since(Instant::now())) {
                Some(left) if !left.is_zero() => tokio::time::sleep(left).await,
                _ => break,
            }
        }
        self.sent.fetch_add(1, Ordering::Relaxed);
        turn
    }

    /// One of your relays said to slow down: nothing new goes out for
    /// `wait` (what the relay asked for), or for a while that doubles each
    /// time it has to say so again.
    pub(crate) fn slow_down(&self, wait: Option<Duration>) {
        self.slowed.fetch_add(1, Ordering::Relaxed);
        let now = Instant::now();
        let mut p = self.pause.lock().expect("not poisoned");
        p.running = if p.last.is_some_and(|l| now.duration_since(l) < AGAIN_WITHIN) { p.running + 1 } else { 0 };
        p.last = Some(now);
        let ours = (FIRST_PAUSE * 2u32.saturating_pow(p.running.min(5))).min(LONGEST_PAUSE);
        // What the relay asked for, and a little more each time it repeats.
        let wait = wait.map_or(ours, |w| w.max(Duration::from_millis(500)).max(ours / 2)).min(LONGEST_PAUSE);
        let until = now + wait;
        if p.until.is_none_or(|u| u < until) {
            p.until = Some(until);
        }
    }
}

/// Is a relay's message (a NOTICE, or why it closed a request) telling us
/// we ask too much?
pub(crate) fn says_slow_down(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    ["rate-limit", "rate limit", "ratelimit", "too many", "slow down", "throttl", "too fast"]
        .iter()
        .any(|w| m.contains(w))
}

/// "retry in 509ms" / "retry in 3s", as some relays put it.
pub(crate) fn retry_after(message: &str) -> Option<Duration> {
    let m = message.to_ascii_lowercase();
    let rest = m.split("retry in ").nth(1)?.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: u64 = digits.parse().ok()?;
    let unit = rest[digits.len()..].trim_start();
    if unit.starts_with("ms") {
        Some(Duration::from_millis(n))
    } else if unit.starts_with('s') {
        Some(Duration::from_secs(n.min(300)))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_a_relay_say_slow_down() {
        assert!(says_slow_down("ERROR: too many concurrent REQs"));
        assert!(says_slow_down("error: too many subscriptions"));
        assert!(says_slow_down(
            "ERROR: rate-limited: read bandwidth budget exhausted (1048570 bytes/min per IP) (retry in 509ms)"
        ));
        assert!(!says_slow_down("auth-required: authenticate with AUTH before subscribing"));
        assert!(!says_slow_down("restricted: this relay does not accept REQs"));
    }

    #[test]
    fn reads_how_long_to_wait() {
        assert_eq!(retry_after("rate-limited: budget exhausted (retry in 509ms)"), Some(Duration::from_millis(509)));
        assert_eq!(retry_after("rate-limited: retry in 3s"), Some(Duration::from_secs(3)));
        assert_eq!(retry_after("too many concurrent REQs"), None);
    }

    #[tokio::test(start_paused = true)]
    async fn only_a_few_are_open_at_once() {
        let gate = Gate::default();
        let mut held = Vec::new();
        for _ in 0..OPEN_AT_ONCE {
            held.push(gate.enter(false).await);
        }
        // The next waits until one is done.
        assert!(tokio::time::timeout(Duration::from_secs(5), gate.enter(false)).await.is_err());
        // The quiet kind has turns of its own.
        let quiet = tokio::time::timeout(Duration::from_secs(1), gate.enter(true)).await;
        assert!(quiet.is_ok());
        held.pop();
        assert!(tokio::time::timeout(Duration::from_secs(1), gate.enter(false)).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn waits_when_told_to_slow_down() {
        let gate = Gate::default();
        gate.slow_down(Some(Duration::from_secs(3)));
        let started = Instant::now();
        let _turn = gate.enter(false).await;
        assert!(started.elapsed() >= Duration::from_secs(3));
        // Told again straight away: longer than the first time.
        gate.slow_down(None);
        let started = Instant::now();
        let _next = gate.enter(false).await;
        assert!(started.elapsed() >= FIRST_PAUSE * 2);
    }
}
