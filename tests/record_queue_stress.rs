// SPDX-License-Identifier: MIT
//! Stress test of the bounded frame queue: a paced producer (the stream
//! reader at 56-120 fps) against a consumer (the glitch analysis) with random
//! stalls. Checked: the producer never blocks (policy: `push` returns at once,
//! dropping the newest frame when full), the drop count and list are exact,
//! frame order is kept, live frames stay bounded, and shutdown cannot hang.
//! Timing-based, but every assertion is an invariant or has wide margins; the
//! consumer's first stall is fixed so that drops are certain.

#[path = "../src/record_queue.rs"]
mod record_queue;

use record_queue::{FrameQueue, Pushed};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// A frame payload that counts how many are alive at once.
struct Frame {
    live: Arc<AtomicUsize>,
    peak: Arc<AtomicUsize>,
    _pixels: [u8; 64],
}

impl Frame {
    fn new(live: &Arc<AtomicUsize>, peak: &Arc<AtomicUsize>) -> Frame {
        let n = live.fetch_add(1, Ordering::SeqCst) + 1;
        peak.fetch_max(n, Ordering::SeqCst);
        Frame {
            live: live.clone(),
            peak: peak.clone(),
            _pixels: [0; 64],
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        self.live.fetch_sub(1, Ordering::SeqCst);
        let _ = &self.peak;
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

struct Outcome {
    accepted: Vec<u64>,
    dropped: Vec<u64>,
    max_push: Duration,
    consumed: Vec<u64>,
    peak_live: usize,
    max_len_seen: usize,
}

/// Run one scenario; panics (via the timeout) if shutdown deadlocks.
fn run(fps: u32, cap: usize, frames: u64, seed: u64, spike_ms: u64) -> Outcome {
    let q = Arc::new(FrameQueue::new(cap));
    let live = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));

    let consumer = {
        let q = q.clone();
        thread::spawn(move || {
            let mut rng = Rng(seed);
            let mut got = Vec::new();
            let mut first = true;
            while let Some((n, frame)) = q.pop() {
                let ms = if first {
                    first = false;
                    spike_ms // guaranteed stall: the queue must overflow
                } else {
                    match rng.next() % 20 {
                        0 => 40 + rng.next() % 80, // random spike
                        1..=9 => 8,                // slower than the frame rate
                        _ => 2,
                    }
                };
                thread::sleep(Duration::from_millis(ms));
                got.push(n);
                drop(frame);
            }
            got
        })
    };

    let sampler_stop = Arc::new(AtomicUsize::new(0));
    let sampler = {
        let q = q.clone();
        let stop = sampler_stop.clone();
        thread::spawn(move || {
            let mut m = 0;
            while stop.load(Ordering::SeqCst) == 0 {
                m = m.max(q.len());
                thread::sleep(Duration::from_millis(1));
            }
            m
        })
    };

    let (tx, rx) = mpsc::channel();
    let producer = {
        let q = q.clone();
        let (live, peak) = (live.clone(), peak.clone());
        thread::spawn(move || {
            let period = Duration::from_secs_f64(1.0 / fps as f64);
            let start = Instant::now();
            let (mut acc, mut drp) = (Vec::new(), Vec::new());
            let mut max_push = Duration::ZERO;
            for n in 0..frames {
                let due = start + period * n as u32;
                if let Some(w) = due.checked_duration_since(Instant::now()) {
                    thread::sleep(w);
                }
                let frame = Frame::new(&live, &peak);
                let t = Instant::now();
                let r = q.push(n, frame);
                max_push = max_push.max(t.elapsed());
                match r {
                    Pushed::Accepted => acc.push(n),
                    Pushed::Dropped => drp.push(n),
                    Pushed::Closed => panic!("closed early"),
                }
            }
            q.close();
            tx.send((acc, drp, max_push)).unwrap();
        })
    };

    let (accepted, dropped, max_push) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("producer stuck: push blocked or deadlocked");
    producer.join().unwrap();
    // The consumer must drain and end after close, within a bounded time.
    let (ctx, crx) = mpsc::channel();
    thread::spawn(move || ctx.send(consumer.join().unwrap()).unwrap());
    let consumed = crx
        .recv_timeout(Duration::from_secs(10))
        .expect("consumer did not finish after close");
    sampler_stop.store(1, Ordering::SeqCst);
    let max_len_seen = sampler.join().unwrap();
    assert_eq!(live.load(Ordering::SeqCst), 0, "frames leaked");
    let peak_live = peak.load(Ordering::SeqCst);
    let s = q.stats();
    assert_eq!(s.pushed as usize, accepted.len(), "pushed counter");
    assert_eq!(s.dropped as usize, dropped.len(), "drop count is exact");
    assert_eq!(s.dropped_unlisted, 0);
    assert_eq!(s.dropped_frames, dropped, "dropped frame numbers, in order");
    assert!(s.max_depth <= q.capacity(), "depth {} > cap", s.max_depth);
    Outcome {
        accepted,
        dropped,
        max_push,
        consumed,
        peak_live,
        max_len_seen,
    }
}

fn check(o: &Outcome, cap: usize, frames: u64) {
    // Policy: push never waits for the consumer (a 40-120 ms stall must not show).
    assert!(
        o.max_push < Duration::from_millis(30),
        "push blocked {:?}",
        o.max_push
    );
    // Every frame is either consumed or dropped, exactly once.
    assert_eq!(o.accepted.len() + o.dropped.len(), frames as usize);
    assert_eq!(
        o.consumed, o.accepted,
        "order preserved, nothing lost or invented"
    );
    assert!(o.consumed.windows(2).all(|w| w[0] < w[1]));
    let mut all: Vec<u64> = o.consumed.iter().chain(&o.dropped).copied().collect();
    all.sort();
    assert_eq!(all, (0..frames).collect::<Vec<_>>());
    // Memory: waiting frames <= cap, plus one in the consumer, one in the producer.
    assert!(o.max_len_seen <= cap);
    assert!(o.peak_live <= cap + 2, "peak live frames {}", o.peak_live);
}

#[test]
fn stress_56_fps_default_depth() {
    let o = run(56, 8, 112, 0x9e3779b97f4a7c15, 400);
    assert!(
        !o.dropped.is_empty(),
        "the fixed 400 ms stall must overflow 8 slots"
    );
    check(&o, 8, 112);
}

#[test]
fn stress_120_fps_small_queue() {
    let o = run(120, 8, 240, 0x1234_5678_9abc_def1, 300);
    assert!(!o.dropped.is_empty());
    check(&o, 8, 240);
}

#[test]
fn stress_90_fps_large_queue() {
    let o = run(90, 32, 180, 42, 500);
    check(&o, 32, 180);
}

#[test]
fn fast_consumer_drops_nothing() {
    let q = Arc::new(FrameQueue::new(8));
    let c = {
        let q = q.clone();
        thread::spawn(move || {
            let mut v = Vec::new();
            while let Some((n, _)) = q.pop() {
                v.push(n);
            }
            v
        })
    };
    for n in 0..100u64 {
        assert_eq!(q.push(n, ()), Pushed::Accepted);
        thread::sleep(Duration::from_millis(2));
    }
    q.close();
    assert_eq!(c.join().unwrap(), (0..100).collect::<Vec<_>>());
    assert_eq!(q.stats().dropped, 0);
}

#[test]
fn shutdown_with_blocked_and_busy_consumers() {
    // Several consumers parked in pop() must all wake on close, none hang.
    let q = Arc::new(FrameQueue::<u8>::new(8));
    let (tx, rx) = mpsc::channel();
    for _ in 0..3 {
        let (q, tx) = (q.clone(), tx.clone());
        thread::spawn(move || tx.send(q.pop()).unwrap());
    }
    thread::sleep(Duration::from_millis(50));
    q.close();
    for _ in 0..3 {
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), None);
    }
    // Close while full: queued frames still drain, pushes after close are not drops.
    let q = FrameQueue::new(8);
    for n in 0..12u64 {
        q.push(n, n);
    }
    q.close();
    assert_eq!(q.push(99, 99), Pushed::Closed);
    let mut n = 0;
    while q.pop().is_some() {
        n += 1;
    }
    assert_eq!(n, 8);
    let s = q.stats();
    assert_eq!((s.pushed, s.dropped), (8, 4));
}
