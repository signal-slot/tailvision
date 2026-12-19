// SPDX-License-Identifier: MIT
//! One camera user at a time: a recording (up to 60 s) or a short still.
//!
//! Stills may wait a little for another still to finish but fail fast, with a
//! plain message, while a recording runs. A recording reserves the camera at
//! once (new stills are refused from then on) and waits for in-flight stills.
//! The reservation is kept clean even when the wait is cancelled (task abort,
//! select!), so a dropped `record()` future never wedges the camera.

#![allow(dead_code)]

use std::fmt;
use std::sync::{Arc, Mutex as StdMutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::{Mutex, OwnedMutexGuard};

/// Why the camera could not be taken. `Display` is the text for the tool reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Busy {
    /// A recording is running (or about to start).
    Recording {
        /// Seconds left, `None` while the recording still waits for stills.
        left: Option<u32>,
        /// Wall-clock start as `HH:MM:SS`, UTC.
        started: Option<String>,
    },
    /// Another recording is running or pending.
    AnotherRecording,
    /// A still is running and did not finish in time.
    Still,
}

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Busy::Recording {
                left: Some(l),
                started: Some(s),
            } => write!(f, "camera busy: recording, {l} s left (started {s} UTC)"),
            Busy::Recording { .. } => write!(f, "camera busy: a recording is about to start"),
            Busy::AnotherRecording => write!(f, "camera busy: another recording is running"),
            Busy::Still => write!(f, "camera busy: a still capture is running"),
        }
    }
}

impl std::error::Error for Busy {}

/// What the camera is doing now, for `/status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CameraState {
    Idle,
    Still,
    Recording {
        seconds_left: Option<u32>,
        started_utc: Option<String>,
    },
}

#[derive(Debug)]
struct Rec {
    seconds: u32,
    /// Set once the recording owns the camera.
    active: Option<(Instant, SystemTime)>,
}

#[derive(Default, Debug)]
struct State {
    rec: Option<Rec>,
    stills: u32,
}

struct Inner {
    /// The physical camera: held by exactly one still or recording.
    cam: Arc<Mutex<()>>,
    state: StdMutex<State>,
}

#[derive(Clone)]
pub struct CameraLock(Arc<Inner>);

impl Default for CameraLock {
    fn default() -> Self {
        Self::new()
    }
}

fn utc_hms(t: SystemTime) -> String {
    let s = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
}

/// Seconds left of a recording of `seconds` that began `elapsed` ago (rounded up).
fn remaining(seconds: u32, elapsed: Duration) -> u32 {
    let total = Duration::from_secs(seconds.into());
    let left = total.saturating_sub(elapsed);
    left.as_secs() as u32 + u32::from(left.subsec_nanos() > 0)
}

impl State {
    fn busy_recording(&self) -> Option<Busy> {
        let r = self.rec.as_ref()?;
        Some(match r.active {
            Some((at, wall)) => Busy::Recording {
                left: Some(remaining(r.seconds, at.elapsed())),
                started: Some(utc_hms(wall)),
            },
            None => Busy::Recording {
                left: None,
                started: None,
            },
        })
    }
}

impl CameraLock {
    pub fn new() -> Self {
        Self(Arc::new(Inner {
            cam: Arc::new(Mutex::new(())),
            state: StdMutex::new(State::default()),
        }))
    }

    fn st(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Take the camera for a still. Waits up to `wait` for another still;
    /// fails at once while a recording runs or is pending.
    pub async fn still(&self, wait: Duration) -> Result<StillGuard, Busy> {
        if let Some(b) = self.st().busy_recording() {
            return Err(b);
        }
        let g = match self.0.cam.clone().try_lock_owned() {
            Ok(g) => g,
            Err(_) => tokio::time::timeout(wait, self.0.cam.clone().lock_owned())
                .await
                .map_err(|_| Busy::Still)?,
        };
        // A recording may have reserved the camera while we waited.
        let mut st = self.st();
        if let Some(b) = st.busy_recording() {
            return Err(b);
        }
        st.stills += 1;
        drop(st);
        Ok(StillGuard {
            lock: self.clone(),
            _g: g,
        })
    }

    /// Start a recording of `seconds` if the camera is free right now.
    pub fn try_record(&self, seconds: u32) -> Result<RecordGuard, Busy> {
        let mut st = self.st();
        if st.rec.is_some() {
            return Err(Busy::AnotherRecording);
        }
        let g = self
            .0
            .cam
            .clone()
            .try_lock_owned()
            .map_err(|_| Busy::Still)?;
        st.rec = Some(Rec {
            seconds,
            active: Some((Instant::now(), SystemTime::now())),
        });
        drop(st);
        Ok(RecordGuard {
            lock: self.clone(),
            _g: g,
        })
    }

    /// Like [`try_record`](Self::try_record) but waits up to `wait` for
    /// in-flight stills. New stills are refused while it waits. Cancellation
    /// (dropping this future, a panic while it waits) never leaks the
    /// reservation: the camera is free for the next user again.
    pub async fn record(&self, seconds: u32, wait: Duration) -> Result<RecordGuard, Busy> {
        {
            let mut st = self.st();
            if st.rec.is_some() {
                return Err(Busy::AnotherRecording);
            }
            st.rec = Some(Rec {
                seconds,
                active: None,
            });
        }
        // Clears the reservation if this future is dropped at the await below
        // (task abort, select!) or gives up before the RecordGuard exists.
        let mut reservation = Reservation {
            lock: self.clone(),
            armed: true,
        };
        let g = match tokio::time::timeout(wait, self.0.cam.clone().lock_owned()).await {
            Ok(g) => g,
            Err(_) => return Err(Busy::Still),
        };
        // The camera is ours: become the running recording. Setting `active`
        // and disarming happen with no await in between, so once the guard
        // exists the state always matches it.
        {
            let mut st = self.st();
            if let Some(r) = st.rec.as_mut() {
                r.active = Some((Instant::now(), SystemTime::now()));
            }
        }
        reservation.disarm();
        Ok(RecordGuard {
            lock: self.clone(),
            _g: g,
        })
    }

    pub fn status(&self) -> CameraState {
        let st = self.st();
        if let Some(r) = &st.rec {
            return CameraState::Recording {
                seconds_left: r.active.map(|(at, _)| remaining(r.seconds, at.elapsed())),
                started_utc: r.active.map(|(_, w)| utc_hms(w)),
            };
        }
        if st.stills > 0 {
            CameraState::Still
        } else {
            CameraState::Idle
        }
    }
}

/// Clears a recording reservation that never became a [`RecordGuard`]; see
/// [`CameraLock::record`].
struct Reservation {
    lock: CameraLock,
    armed: bool,
}

impl Reservation {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if self.armed {
            self.lock.st().rec = None;
        }
    }
}

/// Holds the camera for one still; released on drop.
pub struct StillGuard {
    lock: CameraLock,
    _g: OwnedMutexGuard<()>,
}

impl Drop for StillGuard {
    fn drop(&mut self) {
        let mut st = self.lock.st();
        st.stills = st.stills.saturating_sub(1);
    }
}

/// Holds the camera for one recording; released on drop.
pub struct RecordGuard {
    lock: CameraLock,
    _g: OwnedMutexGuard<()>,
}

impl Drop for RecordGuard {
    fn drop(&mut self) {
        self.lock.st().rec = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Duration = Duration::from_millis(200);

    #[tokio::test]
    async fn still_fails_fast_during_recording() {
        let l = CameraLock::new();
        let _r = l.try_record(12).unwrap();
        let t = Instant::now();
        let e = l.still(Duration::from_secs(5)).await.err().unwrap();
        assert!(t.elapsed() < Duration::from_secs(1));
        let m = e.to_string();
        assert!(
            m.starts_with("camera busy: recording, 12 s left (started "),
            "{m}"
        );
        assert!(m.ends_with(" UTC)"), "{m}");
    }

    #[tokio::test]
    async fn recording_waits_for_still() {
        let l = CameraLock::new();
        let s = l.still(W).await.unwrap();
        assert_eq!(l.status(), CameraState::Still);
        assert_eq!(l.try_record(5).err(), Some(Busy::Still));
        let l2 = l.clone();
        let h = tokio::spawn(async move { l2.record(5, Duration::from_secs(5)).await.map(|_| ()) });
        tokio::time::sleep(Duration::from_millis(50)).await;
        // New stills are refused while the recording waits.
        assert!(matches!(
            l.still(W).await,
            Err(Busy::Recording { left: None, .. })
        ));
        assert!(!h.is_finished());
        drop(s);
        h.await.unwrap().unwrap();
        assert_eq!(l.status(), CameraState::Idle);
    }

    #[tokio::test]
    async fn record_gives_up_when_still_hangs() {
        let l = CameraLock::new();
        let _s = l.still(W).await.unwrap();
        assert_eq!(
            l.record(5, Duration::from_millis(50)).await.err(),
            Some(Busy::Still)
        );
        // The reservation is gone again.
        assert!(l.still(Duration::from_millis(10)).await.is_err()); // still busy, not recording
        assert_eq!(l.status(), CameraState::Still);
    }

    #[tokio::test]
    async fn cancelled_record_releases_reservation() {
        let l = CameraLock::new();
        let s = l.still(W).await.unwrap(); // keeps the camera busy
        let l2 = l.clone();
        let h =
            tokio::spawn(async move { l2.record(5, Duration::from_secs(60)).await.map(|_| ()) });
        tokio::time::sleep(Duration::from_millis(50)).await;
        // The recording has reserved the camera and waits for the still.
        assert!(matches!(
            l.status(),
            CameraState::Recording {
                seconds_left: None,
                started_utc: None
            }
        ));
        h.abort();
        // Awaiting the handle means the record future was dropped.
        let err = h.await.unwrap_err();
        assert!(err.is_cancelled());
        drop(s);
        assert_eq!(l.status(), CameraState::Idle);
        drop(l.try_record(1).unwrap());
        assert_eq!(l.status(), CameraState::Idle);
    }

    #[tokio::test]
    async fn stills_queue_up() {
        let l = CameraLock::new();
        let s = l.still(W).await.unwrap();
        assert_eq!(
            l.still(Duration::from_millis(30)).await.err(),
            Some(Busy::Still)
        );
        let l2 = l.clone();
        let h = tokio::spawn(async move { l2.still(Duration::from_secs(5)).await.map(|_| ()) });
        tokio::time::sleep(Duration::from_millis(30)).await;
        drop(s);
        h.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn two_recordings_exclude() {
        let l = CameraLock::new();
        let r = l.try_record(3).unwrap();
        assert_eq!(l.try_record(3).err(), Some(Busy::AnotherRecording));
        let e = l.record(3, W).await.err().unwrap();
        assert_eq!(e.to_string(), "camera busy: another recording is running");
        assert!(matches!(l.status(), CameraState::Recording { .. }));
        drop(r);
        assert!(l.try_record(3).is_ok());
    }

    #[tokio::test]
    async fn release_on_drop_and_panic() {
        let l = CameraLock::new();
        drop(l.try_record(1).unwrap());
        drop(l.still(W).await.unwrap());
        assert_eq!(l.status(), CameraState::Idle);
        let l2 = l.clone();
        let r = tokio::spawn(async move {
            let _g = l2.try_record(9).unwrap();
            panic!("boom");
        })
        .await;
        assert!(r.is_err());
        assert_eq!(l.status(), CameraState::Idle);
        let l3 = l.clone();
        let r = tokio::spawn(async move {
            let _g = l3.still(W).await.unwrap();
            panic!("boom");
        })
        .await;
        assert!(r.is_err());
        assert_eq!(l.status(), CameraState::Idle);
        assert!(l.try_record(1).is_ok());
    }

    #[test]
    fn remaining_text() {
        assert_eq!(remaining(12, Duration::ZERO), 12);
        assert_eq!(remaining(12, Duration::from_millis(1500)), 11);
        assert_eq!(remaining(12, Duration::from_secs(12)), 0);
        assert_eq!(remaining(12, Duration::from_secs(99)), 0);
        assert_eq!(
            utc_hms(UNIX_EPOCH + Duration::from_secs(8 * 3600 + 31 * 60 + 5)),
            "08:31:05"
        );
        let b = Busy::Recording {
            left: Some(12),
            started: Some("08:31:05".into()),
        };
        assert_eq!(
            b.to_string(),
            "camera busy: recording, 12 s left (started 08:31:05 UTC)"
        );
    }
}
