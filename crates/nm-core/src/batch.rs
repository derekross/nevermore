//! Lookups gathered into batches.
//!
//! A column asks for the profile of each note's author as the notes
//! arrive, a thread asks for each quoted note, and so on: a request each,
//! many for the same thing, and again a moment later for what wasn't
//! found. Here everything asked for within a short while goes out as one
//! request; what is already being asked for isn't asked for twice; and
//! what wasn't found isn't asked for again straight away.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::hash::Hash;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::time::Instant;

/// How long a batch gathers before it goes out.
const GATHER: Duration = Duration::from_millis(150);
/// The most in one request.
const MOST: usize = 200;
/// What wasn't found isn't asked for again for this long, times the number
/// of times it has been missed (up to `LONGEST_MISS`).
const AFTER_A_MISS: Duration = Duration::from_secs(120);
const LONGEST_MISS: Duration = Duration::from_secs(600);
/// How many misses are remembered before the oldest half is forgotten.
const MISSES_KEPT: usize = 20_000;
/// The longest anyone waits here for their answer.
const LONGEST_WAIT: Duration = Duration::from_secs(25);

struct State<K> {
    /// Asked for, not sent yet.
    gathering: HashSet<K>,
    /// Sent, not answered yet.
    out: HashSet<K>,
    /// Not found: when, and how many times.
    missed: HashMap<K, (Instant, u32)>,
    /// Is something already set to send what's gathering?
    sending: bool,
}

pub(crate) struct Batch<K> {
    state: Mutex<State<K>>,
    /// Counts batches answered, to wake whoever is waiting.
    answered: tokio::sync::watch::Sender<u64>,
    /// Whether a miss is remembered. (Not for things that change, like how
    /// many replies a note has: nothing found now says nothing about later.)
    remember_misses: bool,
    /// How many requests may be out together. What's asked for meanwhile
    /// gathers until there's room.
    room: Arc<tokio::sync::Semaphore>,
}

impl<K: Copy + Eq + Hash + Send + 'static> Batch<K> {
    pub(crate) fn new(remember_misses: bool, at_once: usize) -> Self {
        Self {
            state: Mutex::new(State {
                gathering: HashSet::new(),
                out: HashSet::new(),
                missed: HashMap::new(),
                sending: false,
            }),
            answered: tokio::sync::watch::channel(0).0,
            remember_misses,
            room: Arc::new(tokio::sync::Semaphore::new(at_once)),
        }
    }

    /// Forget that these weren't found (there's somewhere new to look).
    pub(crate) fn forget(&self, keys: &[K]) {
        let mut s = self.state.lock().expect("not poisoned");
        for k in keys {
            s.missed.remove(k);
        }
    }

    /// A request was answered: remember what it didn't find, and wake
    /// whoever is waiting.
    fn note(&self, batch: &[K], found: &HashSet<K>) {
        {
            let mut s = self.state.lock().expect("not poisoned");
            let now = Instant::now();
            for k in batch {
                s.out.remove(k);
                if found.contains(k) {
                    s.missed.remove(k);
                } else if self.remember_misses {
                    let times = s.missed.get(k).map_or(0, |m| m.1) + 1;
                    s.missed.insert(*k, (now, times));
                }
            }
            if s.missed.len() > MISSES_KEPT {
                let mut ages: Vec<Instant> = s.missed.values().map(|m| m.0).collect();
                ages.sort();
                let middle = ages[ages.len() / 2];
                s.missed.retain(|_, m| m.0 > middle);
            }
        }
        self.answered.send_modify(|n| *n += 1);
    }

    /// Look these up, along with whatever else is asked for in the next
    /// moment, and return when they've been answered (found or not).
    /// `run` sends one request for a batch and says which it found.
    pub(crate) async fn ask<F, Fut>(self: &Arc<Self>, keys: Vec<K>, run: F)
    where
        F: Fn(Vec<K>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = HashSet<K>> + Send + 'static,
    {
        let mut answered = self.answered.subscribe();
        let (mine, send) = {
            let mut s = self.state.lock().expect("not poisoned");
            let now = Instant::now();
            let mine: Vec<K> = keys
                .into_iter()
                .filter(|k| {
                    s.missed
                        .get(k)
                        .is_none_or(|(at, times)| now.duration_since(*at) >= (AFTER_A_MISS * *times).min(LONGEST_MISS))
                })
                .collect();
            for k in &mine {
                if !s.out.contains(k) {
                    s.gathering.insert(*k);
                }
            }
            let send = !s.gathering.is_empty() && !s.sending;
            if send {
                s.sending = true;
            }
            (mine, send)
        };
        if mine.is_empty() {
            return;
        }
        if send {
            let me = self.clone();
            let run = Arc::new(run);
            tokio::spawn(async move {
                tokio::time::sleep(GATHER).await;
                loop {
                    let room = me.room.clone().acquire_owned().await.expect("never closed");
                    let batch: Vec<K> = {
                        let mut s = me.state.lock().expect("not poisoned");
                        let batch: Vec<K> = s.gathering.iter().take(MOST).copied().collect();
                        if batch.is_empty() {
                            s.sending = false;
                            break;
                        }
                        for k in &batch {
                            s.gathering.remove(k);
                            s.out.insert(*k);
                        }
                        batch
                    };
                    let (me, run) = (me.clone(), run.clone());
                    tokio::spawn(async move {
                        let found = run(batch.clone()).await;
                        me.note(&batch, &found);
                        drop(room);
                    });
                }
            });
        }
        let give_up = Instant::now() + LONGEST_WAIT;
        loop {
            {
                let s = self.state.lock().expect("not poisoned");
                if mine.iter().all(|k| !s.gathering.contains(k) && !s.out.contains(k)) {
                    return;
                }
            }
            if tokio::time::timeout_at(give_up, answered.changed()).await.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn runner(
        requests: Arc<AtomicUsize>,
        asked: Arc<Mutex<Vec<u32>>>,
        find: fn(u32) -> bool,
    ) -> impl Fn(Vec<u32>) -> std::pin::Pin<Box<dyn Future<Output = HashSet<u32>> + Send>> + Send + Sync + 'static {
        move |batch: Vec<u32>| {
            let (requests, asked) = (requests.clone(), asked.clone());
            Box::pin(async move {
                requests.fetch_add(1, Ordering::Relaxed);
                asked.lock().unwrap().extend(batch.iter().copied());
                tokio::time::sleep(Duration::from_millis(50)).await;
                batch.into_iter().filter(|k| find(*k)).collect()
            })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn many_asks_make_one_request() {
        let batch = Arc::new(Batch::<u32>::new(true, 1));
        let (requests, asked) = (Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(Vec::new())));
        let mut waiting = Vec::new();
        for i in 0..50u32 {
            let (batch, run) = (batch.clone(), runner(requests.clone(), asked.clone(), |_| true));
            // Each asks for its own and for one everybody asks for.
            waiting.push(tokio::spawn(async move { batch.ask(vec![i, 1000], run).await }));
        }
        for w in waiting {
            w.await.unwrap();
        }
        assert_eq!(requests.load(Ordering::Relaxed), 1);
        let mut asked = asked.lock().unwrap().clone();
        asked.sort();
        assert_eq!(asked.len(), 51, "each thing once, however many asked for it");
    }

    #[tokio::test(start_paused = true)]
    async fn a_miss_is_not_asked_for_again_straight_away() {
        let batch = Arc::new(Batch::<u32>::new(true, 1));
        let (requests, asked) = (Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(Vec::new())));
        batch.ask(vec![1, 2], runner(requests.clone(), asked.clone(), |k| k == 1)).await;
        batch.ask(vec![2], runner(requests.clone(), asked.clone(), |k| k == 1)).await;
        assert_eq!(requests.load(Ordering::Relaxed), 1, "2 wasn't found a moment ago");
        tokio::time::sleep(AFTER_A_MISS + Duration::from_secs(1)).await;
        batch.ask(vec![2], runner(requests.clone(), asked.clone(), |k| k == 1)).await;
        assert_eq!(requests.load(Ordering::Relaxed), 2, "later it's worth another try");
    }

    #[tokio::test(start_paused = true)]
    async fn what_changes_is_asked_for_each_time() {
        let batch = Arc::new(Batch::<u32>::new(false, 1));
        let (requests, asked) = (Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(Vec::new())));
        batch.ask(vec![7], runner(requests.clone(), asked.clone(), |_| false)).await;
        batch.ask(vec![7], runner(requests.clone(), asked.clone(), |_| false)).await;
        assert_eq!(requests.load(Ordering::Relaxed), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_big_pile_goes_out_in_pieces() {
        let batch = Arc::new(Batch::<u32>::new(true, 1));
        let (requests, asked) = (Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(Vec::new())));
        batch.ask((0..450).collect(), runner(requests.clone(), asked.clone(), |_| true)).await;
        assert_eq!(requests.load(Ordering::Relaxed), 3);
        assert_eq!(asked.lock().unwrap().len(), 450);
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_one_does_not_hold_up_the_next() {
        let batch = Arc::new(Batch::<u32>::new(true, 2));
        let run = |batch: Vec<u32>| async move {
            tokio::time::sleep(Duration::from_secs(if batch.contains(&1) { 8 } else { 1 })).await;
            batch.into_iter().collect::<HashSet<u32>>()
        };
        let slow = tokio::spawn({
            let batch = batch.clone();
            async move { batch.ask(vec![1], run).await }
        });
        tokio::time::sleep(Duration::from_secs(1)).await;
        let began = Instant::now();
        batch.ask(vec![2], run).await;
        assert!(began.elapsed() < Duration::from_secs(2), "answered while the first is still out");
        slow.await.unwrap();
    }
}
