// SPDX-License-Identifier: MIT
//! Bounded frame queue between the stream reader and the glitch analysis.
//!
//! The reader must never block: when the queue is full the *newest* analysis
//! frame is dropped (the video itself is untouched), counted, and its frame
//! number remembered. record-core wires this in.
#![allow(dead_code)] // record-core wires this in.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard};

/// Smallest sensible capacity (analysis spikes must not block the reader).
pub const MIN_CAPACITY: usize = 8;
/// At most this many dropped frame numbers are remembered.
pub const MAX_DROPPED_LISTED: usize = 256;

/// Result of [`FrameQueue::push`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pushed {
    /// Queued.
    Accepted,
    /// Queue full: this frame was dropped and counted.
    Dropped,
    /// Queue closed: the frame was ignored (not counted as a drop).
    Closed,
}

/// Snapshot of the queue counters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueueStats {
    /// Frames accepted into the queue.
    pub pushed: u64,
    /// Frames dropped because the queue was full.
    pub dropped: u64,
    /// Largest number of frames ever waiting at once.
    pub max_depth: usize,
    /// Frame numbers of the first `MAX_DROPPED_LISTED` drops, in order.
    pub dropped_frames: Vec<u64>,
    /// Drops beyond the list cap (not listed).
    pub dropped_unlisted: u64,
}

struct Inner<T> {
    q: VecDeque<(u64, T)>,
    closed: bool,
    stats: QueueStats,
}

/// Bounded multi-thread queue; `push` never blocks, `pop` blocks.
pub struct FrameQueue<T> {
    cap: usize,
    inner: Mutex<Inner<T>>,
    cv: Condvar,
}

impl<T> FrameQueue<T> {
    /// `capacity` is raised to at least [`MIN_CAPACITY`].
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(MIN_CAPACITY);
        FrameQueue {
            cap,
            inner: Mutex::new(Inner {
                q: VecDeque::with_capacity(cap),
                closed: false,
                stats: QueueStats::default(),
            }),
            cv: Condvar::new(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.cap
    }

    fn lock(&self) -> MutexGuard<'_, Inner<T>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Offer a frame. Never blocks; drops (and counts) it when full.
    pub fn push(&self, frame_no: u64, item: T) -> Pushed {
        let mut g = self.lock();
        if g.closed {
            return Pushed::Closed;
        }
        if g.q.len() >= self.cap {
            g.stats.dropped += 1;
            if g.stats.dropped_frames.len() < MAX_DROPPED_LISTED {
                g.stats.dropped_frames.push(frame_no);
            } else {
                g.stats.dropped_unlisted += 1;
            }
            return Pushed::Dropped;
        }
        g.q.push_back((frame_no, item));
        g.stats.pushed += 1;
        let depth = g.q.len();
        if depth > g.stats.max_depth {
            g.stats.max_depth = depth;
        }
        drop(g);
        self.cv.notify_one();
        Pushed::Accepted
    }

    /// Wait for the next frame. `None` once closed *and* drained.
    pub fn pop(&self) -> Option<(u64, T)> {
        let mut g = self.lock();
        loop {
            if let Some(x) = g.q.pop_front() {
                return Some(x);
            }
            if g.closed {
                return None;
            }
            g = self.cv.wait(g).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// End of stream: queued frames can still be popped, then `pop` returns `None`.
    pub fn close(&self) {
        self.lock().closed = true;
        self.cv.notify_all();
    }

    /// Frames currently waiting.
    pub fn len(&self) -> usize {
        self.lock().q.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn stats(&self) -> QueueStats {
        self.lock().stats.clone()
    }
}

/// Analyse every n-th video frame: 1 up to ~90 fps, 2 above (the SG2002
/// finder needs ~7 ms per frame on average).
pub fn analyse_every_nth(fps: f64) -> u32 {
    if fps > 90.0 { 2 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    #[test]
    fn full_queue_drops_newest_and_counts() {
        let q = FrameQueue::new(8);
        for i in 0..8 {
            assert_eq!(q.push(i, i), Pushed::Accepted);
        }
        assert_eq!(q.push(8, 8), Pushed::Dropped);
        assert_eq!(q.push(9, 9), Pushed::Dropped);
        let s = q.stats();
        assert_eq!((s.pushed, s.dropped, s.max_depth), (8, 2, 8));
        assert_eq!(s.dropped_frames, vec![8, 9]);
        assert_eq!(q.pop(), Some((0, 0))); // oldest kept, newest dropped
        assert_eq!(q.push(10, 10), Pushed::Accepted);
    }

    #[test]
    fn capacity_has_a_floor() {
        assert_eq!(FrameQueue::<u8>::new(1).capacity(), MIN_CAPACITY);
        assert_eq!(FrameQueue::<u8>::new(20).capacity(), 20);
    }

    #[test]
    fn close_drains_then_ends() {
        let q = FrameQueue::new(8);
        q.push(1, "a");
        q.push(2, "b");
        q.close();
        assert_eq!(q.push(3, "c"), Pushed::Closed);
        assert_eq!(q.pop(), Some((1, "a")));
        assert_eq!(q.pop(), Some((2, "b")));
        assert_eq!(q.pop(), None);
        assert_eq!(q.pop(), None);
        let s = q.stats();
        assert_eq!((s.pushed, s.dropped), (2, 0));
    }

    #[test]
    fn dropped_list_is_capped() {
        let q = FrameQueue::new(8);
        let total = 8 + MAX_DROPPED_LISTED as u64 + 10;
        for i in 0..total {
            q.push(i, ());
        }
        let s = q.stats();
        assert_eq!(s.dropped, MAX_DROPPED_LISTED as u64 + 10);
        assert_eq!(s.dropped_frames.len(), MAX_DROPPED_LISTED);
        assert_eq!(s.dropped_unlisted, 10);
        assert_eq!(s.dropped_frames[0], 8);
    }

    #[test]
    fn slow_consumer_never_blocks_producer() {
        let q = Arc::new(FrameQueue::new(8));
        let c = {
            let q = q.clone();
            thread::spawn(move || {
                let mut got = Vec::new();
                while let Some((n, _)) = q.pop() {
                    thread::sleep(Duration::from_millis(5));
                    got.push(n);
                }
                got
            })
        };
        let t0 = Instant::now();
        for i in 0..200u64 {
            q.push(i, ());
        }
        // 200 pushes against a 5 ms consumer must be near-instant.
        assert!(t0.elapsed() < Duration::from_millis(200));
        q.close();
        let got = c.join().unwrap();
        let s = q.stats();
        assert!(s.dropped > 0);
        assert_eq!(s.pushed + s.dropped, 200);
        assert_eq!(got.len() as u64, s.pushed);
        assert!(got.windows(2).all(|w| w[0] < w[1]));
        // every frame is either analysed or listed as dropped
        let mut all: Vec<u64> = got.into_iter().chain(s.dropped_frames).collect();
        all.sort();
        assert_eq!(all, (0..200).collect::<Vec<_>>());
    }

    #[test]
    fn pop_wakes_on_push_and_close() {
        let q = Arc::new(FrameQueue::new(8));
        let c = {
            let q = q.clone();
            thread::spawn(move || (q.pop(), q.pop()))
        };
        thread::sleep(Duration::from_millis(30));
        q.push(7, 70u32);
        thread::sleep(Duration::from_millis(30));
        q.close();
        assert_eq!(c.join().unwrap(), (Some((7, 70)), None));
    }

    #[test]
    fn every_nth() {
        assert_eq!(analyse_every_nth(30.0), 1);
        assert_eq!(analyse_every_nth(60.0), 1);
        assert_eq!(analyse_every_nth(90.0), 1);
        assert_eq!(analyse_every_nth(120.0), 2);
    }

    #[test]
    fn len_and_is_empty_track_the_queue() {
        let q = FrameQueue::new(8);
        assert_eq!(q.len(), 0);
        assert!(q.is_empty());
        q.push(1, ());
        q.push(2, ());
        assert_eq!(q.len(), 2);
        assert!(!q.is_empty());
        q.pop();
        assert_eq!(q.len(), 1);
        q.pop();
        assert_eq!((q.len(), q.is_empty()), (0, true));
    }

    #[test]
    fn stats_start_empty_and_max_depth_is_the_high_water_mark() {
        let q = FrameQueue::new(8);
        assert_eq!(q.stats(), QueueStats::default());
        for i in 0..5 {
            q.push(i, ());
        }
        for _ in 0..3 {
            q.pop();
        }
        q.push(5, ());
        let s = q.stats();
        // Depth peaked at 5 even though only 3 are waiting now.
        assert_eq!((s.pushed, s.dropped, s.max_depth), (6, 0, 5));
        assert!(s.dropped_frames.is_empty());
        assert_eq!(s.dropped_unlisted, 0);
    }

    #[test]
    fn analyse_every_nth_switches_just_above_90() {
        assert_eq!(analyse_every_nth(90.0), 1);
        assert_eq!(analyse_every_nth(90.5), 2);
        assert_eq!(analyse_every_nth(0.0), 1);
    }
}
