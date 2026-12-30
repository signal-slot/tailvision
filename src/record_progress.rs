// SPDX-License-Identifier: MIT
//! MCP progress notifications while a recording runs.
//!
//! A `record` call can take up to 60 s plus analysis. A client that sent a
//! `progressToken` gets `notifications/progress` so it does not time out and
//! can show where the recording is. [`Progress::phase`] is synchronous and
//! never blocks: updates are throttled to about two per second, pushed into a
//! small bounded channel and sent by a separate task. When the channel is
//! full an intermediate update is dropped; the final [`Phase::Done`] is never
//! dropped.
//!
//! The sending side is the [`ProgressSink`] trait so tests use a fake sink;
//! [`RmcpSink`] is the real one.
//!
//! Time comes from an injectable clock (`Progress::with_parts`) because the
//! crate's tokio has no `test-util`, so `start_paused` is unavailable.

#![allow(dead_code)]

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rmcp::model::{ProgressNotificationParam, ProgressToken};
use rmcp::service::{Peer, RequestContext, RoleServer};
use tokio::sync::mpsc;

/// Minimum spacing between two non-final notifications.
pub const MIN_INTERVAL: Duration = Duration::from_millis(500);
/// Updates waiting for the sender task. One slot is kept free for `Done`.
const QUEUE: usize = 4;

/// Where a recording is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Recording {
        s_done: u32,
        s_total: u32,
    },
    Finishing,
    Analysing {
        frames_done: u32,
        frames_total: u32,
    },
    /// A screenshot call is running; the camera work has no known length.
    Working {
        s_elapsed: u32,
    },
    Done,
}

impl Phase {
    /// Short message text, e.g. `recording 7/15 s`.
    pub fn message(&self) -> String {
        match *self {
            Phase::Starting => "starting".into(),
            Phase::Recording { s_done, s_total } => format!("recording {s_done}/{s_total} s"),
            Phase::Finishing => "finishing".into(),
            Phase::Analysing {
                frames_done,
                frames_total,
            } => format!("analysing {frames_done}/{frames_total} frames"),
            Phase::Working { s_elapsed } => format!("working {s_elapsed} s"),
            Phase::Done => "done".into(),
        }
    }
}

/// One notification to send.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub progress: f64,
    pub total: f64,
    pub message: String,
}

/// Boxed future returned by a sink.
pub type SendFuture<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// Delivers updates to the client. Errors are the sink's to swallow: progress
/// is best effort.
pub trait ProgressSink: Send + Sync + 'static {
    fn send(&self, update: Update) -> SendFuture<'_>;
}

/// Sink that sends `notifications/progress` to one peer and token.
pub struct RmcpSink {
    peer: Peer<RoleServer>,
    token: ProgressToken,
}

impl RmcpSink {
    pub fn new(peer: Peer<RoleServer>, token: ProgressToken) -> Self {
        Self { peer, token }
    }
}

impl ProgressSink for RmcpSink {
    fn send(&self, u: Update) -> SendFuture<'_> {
        Box::pin(async move {
            let mut p = ProgressNotificationParam::new(self.token.clone(), u.progress);
            p.total = Some(u.total);
            p.message = Some(u.message);
            if let Err(e) = self.peer.notify_progress(p).await {
                tracing::debug!("progress notification failed: {e}");
            }
        })
    }
}

type Clock = Arc<dyn Fn() -> Duration + Send + Sync>;

struct Inner {
    tx: mpsc::Sender<Update>,
    clock: Clock,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    last_sent: Option<Duration>,
    last_progress: f64,
    finished: bool,
}

/// Throttled, non-blocking progress reporter. Cheap to clone.
#[derive(Clone)]
pub struct Progress(Option<Arc<Inner>>);

impl Progress {
    /// Reporter that sends nothing (the client gave no progress token).
    pub fn none() -> Self {
        Progress(None)
    }

    /// Reporter for a request: real notifications if the client sent a
    /// progress token, otherwise [`Progress::none`]. Needs a tokio runtime.
    pub fn from_context(ctx: &RequestContext<RoleServer>) -> Self {
        match ctx.meta.get_progress_token() {
            Some(token) => Self::new(RmcpSink::new(ctx.peer.clone(), token)),
            None => Self::none(),
        }
    }

    /// Reporter over any sink, with the real clock. Needs a tokio runtime.
    pub fn new(sink: impl ProgressSink) -> Self {
        let start = Instant::now();
        Self::with_parts(Arc::new(sink), Arc::new(move || start.elapsed()))
    }

    /// Reporter over a sink with an explicit monotonic clock (time since any
    /// fixed origin). Needs a tokio runtime.
    pub fn with_parts(sink: Arc<dyn ProgressSink>, clock: Clock) -> Self {
        let (tx, mut rx) = mpsc::channel::<Update>(QUEUE);
        tokio::spawn(async move {
            // Ends when the last Progress clone is dropped and the queue is drained.
            while let Some(u) = rx.recv().await {
                sink.send(u).await;
            }
        });
        Progress(Some(Arc::new(Inner {
            tx,
            clock,
            state: Mutex::new(State::default()),
        })))
    }

    /// Report a phase. `done`/`total` are the overall progress counters sent
    /// as `progress`/`total`; the text comes from `phase`. Never blocks and
    /// never panics; may drop the update (throttled or queue full), except
    /// [`Phase::Done`], which is always delivered (once).
    pub fn phase(&self, phase: Phase, done: u32, total: u32) {
        let Some(inner) = &self.0 else { return };
        let is_done = phase == Phase::Done;
        let now = (inner.clock)();
        let mut st = inner.state.lock().unwrap_or_else(|e| e.into_inner());
        if st.finished {
            return;
        }
        if !is_done
            && st
                .last_sent
                .is_some_and(|t| now.saturating_sub(t) < MIN_INTERVAL)
        {
            return;
        }
        // Progress must increase with every notification and never exceed
        // total. The final update is exactly total, even when the previous
        // one already reported total.
        let total_f = f64::from(total.max(done));
        let mut progress = f64::from(done);
        if is_done {
            progress = total_f;
        } else if progress <= st.last_progress && st.last_sent.is_some() {
            progress = st.last_progress + 0.001;
            if progress >= total_f {
                return;
            }
        }
        let update = Update {
            progress,
            total: total_f,
            message: phase.message(),
        };
        if is_done {
            st.finished = true;
            st.last_progress = progress;
            drop(st);
            if let Err(mpsc::error::TrySendError::Full(u)) = inner.tx.try_send(update) {
                // Queue is full: hand the final update to a task so the caller still never waits.
                let tx = inner.tx.clone();
                tokio::spawn(async move {
                    let _ = tx.send(u).await;
                });
            }
            return;
        }
        // Keep one slot for Done.
        if inner.tx.capacity() <= 1 {
            return;
        }
        if inner.tx.try_send(update).is_ok() {
            st.last_sent = Some(now);
            st.last_progress = progress;
        }
    }
}

/// Run `fut`, reporting [`Phase::Working`] at once and then every `every`
/// while it is pending, and [`Phase::Done`] when it finishes (Ok or Err).
/// With [`Progress::none`] it only awaits `fut`. Progress is elapsed seconds
/// against a total that stays ahead of it, so it only reaches total on Done.
pub async fn with_heartbeat<F: Future>(progress: &Progress, every: Duration, fut: F) -> F::Output {
    if progress.0.is_none() {
        return fut.await;
    }
    let every_s = u32::try_from(every.as_secs()).unwrap_or(u32::MAX).max(1);
    let start = Instant::now();
    let elapsed = || u32::try_from(start.elapsed().as_secs()).unwrap_or(u32::MAX);
    let beat = || {
        let s = elapsed();
        progress.phase(
            Phase::Working { s_elapsed: s },
            s,
            s.saturating_add(every_s),
        );
    };
    tokio::pin!(fut);
    beat();
    let out = loop {
        tokio::select! {
            out = &mut fut => break out,
            _ = tokio::time::sleep(every) => beat(),
        }
    };
    let total = elapsed().saturating_add(every_s);
    progress.phase(Phase::Done, total, total);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::sync::Notify;

    #[derive(Clone, Default)]
    struct Fake {
        got: Arc<Mutex<Vec<Update>>>,
        gate: Option<Arc<Notify>>,
    }

    impl ProgressSink for Fake {
        fn send(&self, u: Update) -> SendFuture<'_> {
            Box::pin(async move {
                if let Some(g) = &self.gate {
                    g.notified().await;
                }
                self.got.lock().unwrap().push(u);
            })
        }
    }

    fn fake_clock() -> (Arc<AtomicU64>, Clock) {
        let ms = Arc::new(AtomicU64::new(0));
        let m = ms.clone();
        (
            ms,
            Arc::new(move || Duration::from_millis(m.load(Ordering::SeqCst))),
        )
    }

    async fn settle(f: &Fake, n: usize) {
        for _ in 0..400 {
            if f.got.lock().unwrap().len() >= n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    fn rec(s: u32) -> Phase {
        Phase::Recording {
            s_done: s,
            s_total: 15,
        }
    }

    #[tokio::test]
    async fn throttles_to_two_per_second() {
        let f = Fake::default();
        let (ms, clock) = fake_clock();
        let p = Progress::with_parts(Arc::new(f.clone()), clock);
        // 10 updates per second for 3 s.
        for i in 0..30u32 {
            ms.store(u64::from(i) * 100, Ordering::SeqCst);
            p.phase(rec(i / 10), i / 10, 15);
            tokio::task::yield_now().await;
        }
        p.phase(Phase::Done, 15, 15);
        settle(&f, 7).await;
        let got = f.got.lock().unwrap().clone();
        // t=0,500,...,2500 -> 6 updates, plus Done.
        assert_eq!(got.len(), 7, "{got:?}");
        assert_eq!(got[0].message, "recording 0/15 s");
        assert_eq!(got.last().unwrap().message, "done");
        assert!(got.windows(2).all(|w| w[1].progress > w[0].progress));
    }

    #[tokio::test]
    async fn done_is_sent_even_right_after_an_update() {
        let f = Fake::default();
        let (_ms, clock) = fake_clock();
        let p = Progress::with_parts(Arc::new(f.clone()), clock);
        p.phase(Phase::Starting, 0, 10);
        p.phase(Phase::Done, 10, 10); // same instant
        p.phase(Phase::Done, 10, 10); // duplicate ignored
        settle(&f, 2).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        let got = f.got.lock().unwrap().clone();
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[1].message, "done");
        assert_eq!(got[1].progress, 10.0);
    }

    #[tokio::test]
    async fn messages_are_short() {
        assert_eq!(rec(7).message(), "recording 7/15 s");
        assert_eq!(
            Phase::Analysing {
                frames_done: 420,
                frames_total: 840
            }
            .message(),
            "analysing 420/840 frames"
        );
    }

    #[tokio::test]
    async fn no_token_sends_nothing() {
        let p = Progress::none();
        p.phase(Phase::Starting, 0, 1);
        p.phase(rec(1), 1, 15);
        p.phase(Phase::Done, 1, 1);
        // Nothing to observe, and it must not panic or need a runtime task.
        assert!(p.0.is_none());
    }

    #[tokio::test]
    async fn slow_sink_does_not_block_phase() {
        let gate = Arc::new(Notify::new());
        let f = Fake {
            gate: Some(gate.clone()),
            ..Default::default()
        };
        let (ms, clock) = fake_clock();
        let p = Progress::with_parts(Arc::new(f.clone()), clock);
        let start = Instant::now();
        // Sink is stuck on the first update; keep reporting well past the queue size.
        for i in 0..200u32 {
            ms.store(u64::from(i) * 600, Ordering::SeqCst);
            p.phase(rec(i), i, 200);
            tokio::task::yield_now().await;
        }
        p.phase(Phase::Done, 200, 200);
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(f.got.lock().unwrap().is_empty());
        // Release the sink: queued updates drain and Done arrives last.
        for _ in 0..50 {
            gate.notify_one();
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let got = f.got.lock().unwrap().clone();
        assert!(got.len() <= 2 + QUEUE, "{got:?}");
        assert_eq!(got.last().unwrap().message, "done");
    }

    #[tokio::test]
    async fn progress_values_are_exact_unless_they_would_not_increase() {
        let f = Fake::default();
        let (ms, clock) = fake_clock();
        let p = Progress::with_parts(Arc::new(f.clone()), clock);
        // First update: nothing sent before, so no bump even at 0.
        p.phase(Phase::Starting, 0, 10);
        ms.store(600, Ordering::SeqCst);
        p.phase(rec(3), 3, 10); // increasing: sent as is
        ms.store(1200, Ordering::SeqCst);
        p.phase(rec(3), 3, 10); // not increasing: bumped
        settle(&f, 3).await;
        let got: Vec<f64> = f.got.lock().unwrap().iter().map(|u| u.progress).collect();
        assert_eq!(got, vec![0.0, 3.0, 3.001]);
    }

    #[tokio::test]
    async fn update_exactly_one_interval_later_is_sent() {
        let f = Fake::default();
        let (ms, clock) = fake_clock();
        let p = Progress::with_parts(Arc::new(f.clone()), clock);
        p.phase(rec(1), 1, 15);
        ms.store(MIN_INTERVAL.as_millis() as u64 - 1, Ordering::SeqCst);
        p.phase(rec(2), 2, 15); // one ms short: throttled
        ms.store(MIN_INTERVAL.as_millis() as u64, Ordering::SeqCst);
        p.phase(rec(3), 3, 15); // exactly the interval: sent
        settle(&f, 2).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        let got: Vec<String> = f
            .got
            .lock()
            .unwrap()
            .iter()
            .map(|u| u.message.clone())
            .collect();
        assert_eq!(got, vec!["recording 1/15 s", "recording 3/15 s"]);
    }

    // ---- screenshot_progress: heartbeat around the camera await ----

    fn hb_progress(f: &Fake) -> (Arc<AtomicU64>, Progress) {
        let (ms, clock) = fake_clock();
        (ms, Progress::with_parts(Arc::new(f.clone()), clock))
    }

    /// Advances the fake clock 600 ms per real 5 ms so the throttle never hides a beat.
    fn drive(ms: Arc<AtomicU64>) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            loop {
                ms.fetch_add(600, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
    }

    #[tokio::test]
    async fn screenshot_progress_first_notification_before_work_ends() {
        let f = Fake::default();
        let (_ms, p) = hb_progress(&f);
        let probe = f.clone();
        let out = with_heartbeat(&p, Duration::from_millis(20), async move {
            settle(&probe, 1).await;
            probe.got.lock().unwrap().len()
        })
        .await;
        assert_eq!(
            out, 1,
            "first notification must arrive while work is pending"
        );
        assert_eq!(f.got.lock().unwrap()[0].message, "working 0 s");
    }

    #[tokio::test]
    async fn screenshot_progress_repeats_and_strictly_increases() {
        let f = Fake::default();
        let (ms, p) = hb_progress(&f);
        let d = drive(ms);
        let probe = f.clone();
        with_heartbeat(&p, Duration::from_millis(20), async move {
            settle(&probe, 4).await;
        })
        .await;
        d.abort();
        settle(&f, 5).await;
        let got = f.got.lock().unwrap().clone();
        assert!(got.len() >= 5, "{got:?}");
        for w in got.windows(2) {
            assert!(w[1].progress > w[0].progress, "{got:?}");
        }
        for u in &got[..got.len() - 1] {
            assert!(u.progress < u.total, "{u:?}");
        }
    }

    #[tokio::test]
    async fn screenshot_progress_done_once_after_ok_and_err() {
        for ok in [true, false] {
            let f = Fake::default();
            let (_ms, p) = hb_progress(&f);
            let r: Result<u8, &str> = with_heartbeat(&p, Duration::from_millis(20), async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                if ok { Ok(7) } else { Err("boom") }
            })
            .await;
            assert_eq!(r.is_ok(), ok);
            // A later phase call must not produce a second Done.
            p.phase(Phase::Done, 1, 1);
            settle(&f, 99).await;
            let got = f.got.lock().unwrap().clone();
            let dones = got.iter().filter(|u| u.message == "done").count();
            assert_eq!(dones, 1, "{got:?}");
            assert_eq!(got.last().unwrap().message, "done");
            assert_eq!(got.last().unwrap().progress, got.last().unwrap().total);
        }
    }

    #[tokio::test]
    async fn screenshot_progress_none_sends_nothing_and_passes_through() {
        let out = with_heartbeat(&Progress::none(), Duration::from_millis(5), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            42
        })
        .await;
        assert_eq!(out, 42);
    }
}
