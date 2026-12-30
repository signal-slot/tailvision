//! Video recording on the Raspberry Pi through rpicam-apps' `rpicam-vid`
//! (`libcamera-vid` on older Raspberry Pi OS releases).
//!
//! [`Recorder::start`] takes the camera (the same lock as a still capture,
//! [`crate::libcamera::hold_camera`], so a still and a recording never run
//! at once), starts rpicam-vid for one recording and hands back its frames:
//! H.264 access units in Annex-B form from the Pi's hardware encoder, each
//! paired with the presentation timestamp rpicam-vid wrote for it, or raw
//! YUV420 frames for analysis (encoding those is someone else's job).
//!
//! rpicam-vid writes the video to `/dev/fd/3` and the timestamps
//! (`--save-pts`, `# timecode format v2` then one millisecond value per
//! line) to `/dev/fd/4`: two pipes, nothing on disk, nothing held in RAM
//! beyond a small queue. Both pipes are read by their own threads, so
//! rpicam-vid never blocks on one while tailvision waits on the other.
//!
//! The frame at index `i` takes the `i`-th timestamp. A frame the camera
//! dropped leaves a gap in the timestamps, not a missing line, and the gap is
//! kept ([`Frame::dropped_before`] counts it).
//!
//! Stopping early sends SIGINT, on which rpicam-vid ends its recording
//! cleanly and flushes what it still has; only a program that is still there
//! after [`STOP_GRACE`] gets SIGKILL.
//!
//! Nothing here muxes MP4 or looks at the pictures.

// Parts (Output::H264 options, pid, finish) serve callers other than the
// recording engine and the tests.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};

use crate::libcamera::{die_with_parent, hold_camera, on_path};

/// What a board without rpicam-apps says when asked to record.
pub const MISSING: &str = "recording needs rpicam-vid (rpicam-apps), which is not installed \
     on this board (Raspberry Pi OS: sudo apt install rpicam-apps)";

/// The longest recording asked for at once.
pub const MAX_DURATION: Duration = Duration::from_secs(60);

/// The shortest recording asked for at once.
pub const MIN_DURATION: Duration = Duration::from_millis(100);

/// How long rpicam-vid gets to end after SIGINT before SIGKILL. Ending means
/// draining the encoder and closing its outputs, a few frames' worth.
pub const STOP_GRACE: Duration = Duration::from_secs(3);

/// How long rpicam-vid may run beyond the recording's duration before it is
/// taken for hung and stopped: camera start-up (sensor mode switch, AGC/AWB
/// convergence) takes a second or two on a Zero.
pub const START_SLACK: Duration = Duration::from_secs(15);

/// How many of rpicam-vid's last stderr lines an error carries.
const STDERR_LINES: usize = 40;

/// Frames read but not yet paired with their timestamp may hold at most
/// this much; beyond it the oldest is handed out with an estimated time.
/// rpicam-vid writes the timestamp file through stdio, so its lines can
/// arrive in bursts behind the video (`--flush` is asked for, but not every
/// version flushes the timestamp file with it).
const MAX_PENDING_BYTES: usize = 8 << 20;

/// How many frames (or end markers) the reader threads queue for the
/// consumer before they, and through the pipe rpicam-vid, wait for it.
const QUEUE: usize = 64;

/// The output rpicam-vid produces.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// H.264 from the Pi's hardware encoder (`--codec h264 --inline`, High
    /// profile), with SPS/PPS before every IDR.
    H264 {
        /// Frames between IDR frames (`--intra`); `None` takes one second.
        intra: Option<u32>,
        /// Bits per second (`--bitrate`); `None` leaves rpicam-vid's default.
        bitrate: Option<u32>,
    },
    /// Raw YUV420 (I420) frames, `width * height * 3 / 2` bytes each, for an
    /// analysis path that encodes on its own. The width must be a multiple
    /// of 64 so the frames carry no row padding.
    Yuv420,
}

/// One recording's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct VidOptions {
    /// How long to record (`-t`), [`MIN_DURATION`]..=[`MAX_DURATION`].
    pub duration: Duration,
    pub width: u32,
    pub height: u32,
    /// Frames per second asked of the sensor (`--framerate`).
    pub fps: f64,
    pub output: Output,
    /// Expose for the whole frame interval (`--shutter` = 1e6 / fps µs) so
    /// consecutive exposures leave no gap a one-frame event could fall into;
    /// auto-exposure then only moves the gain. `false` leaves exposure to AE.
    pub full_frame_exposure: bool,
    /// `--flicker-period` in µs (10000 for 50 Hz lighting, 8333 for 60 Hz).
    pub flicker_period_us: Option<u32>,
    /// `--mode`, e.g. `1536:864:10:P` for the IMX708's binned 120 fps mode.
    pub sensor_mode: Option<String>,
    /// More arguments, appended last (lens position, white balance, ...).
    pub extra_args: Vec<String>,
}

impl VidOptions {
    /// Microseconds per frame at the requested rate.
    pub fn frame_interval_us(&self) -> u32 {
        (1e6 / self.fps).floor() as u32
    }

    fn check(&self) -> Result<()> {
        if !(MIN_DURATION..=MAX_DURATION).contains(&self.duration) {
            bail!(
                "recording length {:.1} s is outside {:.1}..={} s",
                self.duration.as_secs_f64(),
                MIN_DURATION.as_secs_f64(),
                MAX_DURATION.as_secs()
            );
        }
        if !(self.fps.is_finite() && self.fps >= 1.0 && self.fps <= 240.0) {
            bail!("frame rate {} is outside 1..=240 fps", self.fps);
        }
        if self.width < 64
            || self.height < 64
            || !self.width.is_multiple_of(2)
            || !self.height.is_multiple_of(2)
        {
            bail!(
                "frame size {}x{} must be even and at least 64x64",
                self.width,
                self.height
            );
        }
        match self.output {
            Output::H264 { .. } => {
                h264_level(self.width, self.height, self.fps)?;
            }
            Output::Yuv420 => {
                if !self.width.is_multiple_of(64) {
                    bail!(
                        "raw YUV420 recording needs a width that is a multiple of 64 (got {})",
                        self.width
                    );
                }
            }
        }
        Ok(())
    }

    /// rpicam-vid's arguments for this recording: video to `/dev/fd/3`,
    /// timestamps to `/dev/fd/4`.
    pub fn args(&self) -> Result<Vec<String>> {
        self.check()?;
        let mut a: Vec<String> = Vec::new();
        let mut push = |k: &str, v: String| {
            a.push(k.to_string());
            a.push(v);
        };
        push("-t", self.duration.as_millis().to_string());
        push("--width", self.width.to_string());
        push("--height", self.height.to_string());
        push("--framerate", fmt_fps(self.fps));
        match &self.output {
            Output::H264 { intra, bitrate } => {
                push("--codec", "h264".into());
                push("--profile", "high".into());
                push(
                    "--level",
                    h264_level(self.width, self.height, self.fps)?.into(),
                );
                let gop = intra.unwrap_or_else(|| self.fps.round().max(1.0) as u32);
                push("--intra", gop.max(1).to_string());
                if let Some(b) = bitrate {
                    push("--bitrate", b.to_string());
                }
            }
            Output::Yuv420 => push("--codec", "yuv420".into()),
        }
        if self.full_frame_exposure {
            push("--shutter", self.frame_interval_us().to_string());
        }
        push("--denoise", "off".into());
        if let Some(p) = self.flicker_period_us {
            push("--flicker-period", format!("{p}us"));
        }
        if let Some(m) = &self.sensor_mode {
            push("--mode", m.clone());
        }
        push("-o", "/dev/fd/3".into());
        push("--save-pts", "/dev/fd/4".into());
        if matches!(self.output, Output::H264 { .. }) {
            a.push("--inline".into());
        }
        a.push("--flush".into());
        a.push("--nopreview".into());
        a.extend(self.extra_args.iter().cloned());
        Ok(a)
    }
}

/// `30`, `29.97`, `120`: no trailing zeros.
fn fmt_fps(fps: f64) -> String {
    let s = format!("{fps:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The H.264 level for `width`x`height` at `fps`: 4.2 above 30 fps or above
/// level 4.1's macroblock rate, else 4.1. Beyond 4.2 (1080p60) the Pi's
/// encoder cannot go, and that is an error.
pub fn h264_level(width: u32, height: u32, fps: f64) -> Result<&'static str> {
    let mbs = u64::from(width.div_ceil(16)) * u64::from(height.div_ceil(16));
    let rate = mbs as f64 * fps;
    // Levels 4 to 4.2: MaxFS 8192 macroblocks; MaxMBPS 245760 (4.1), 522240 (4.2).
    if mbs > 8192 || rate > 522_240.0 {
        bail!(
            "{width}x{height} at {} fps is beyond H.264 level 4.2, the Pi encoder's limit \
             (at most 1920x1080 and 1080p60's macroblock rate)",
            fmt_fps(fps)
        );
    }
    Ok(if fps > 30.0 || rate > 245_760.0 {
        "4.2"
    } else {
        "4.1"
    })
}

/// The recording program on this board: `rpicam-vid`, else `libcamera-vid`
/// (the older name), else the error [`MISSING`].
pub fn program() -> Result<&'static str> {
    pick_program(on_path)
}

/// [`program`] with the PATH lookup given (a seam for the tests).
fn pick_program(has: impl Fn(&str) -> bool) -> Result<&'static str> {
    ["rpicam-vid", "libcamera-vid"]
        .into_iter()
        .find(|p| has(p))
        .ok_or_else(|| anyhow!(MISSING))
}

/// `program` names an executable: on `PATH`, or as a path.
fn runnable(program: &str) -> bool {
    if program.contains('/') {
        std::fs::metadata(program).is_ok_and(|m| {
            use std::os::unix::fs::PermissionsExt;
            m.is_file() && m.permissions().mode() & 0o111 != 0
        })
    } else {
        on_path(program)
    }
}

/// One frame of the recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// 0, 1, 2, ... in the order rpicam-vid produced them.
    pub index: u64,
    /// One Annex-B access unit (start codes included; SPS/PPS before an IDR
    /// travel with it), or one raw YUV420 frame.
    pub data: Vec<u8>,
    /// Presentation time in milliseconds, from rpicam-vid's timestamp file
    /// (0 at the first frame).
    pub pts_ms: f64,
    /// The timestamp file had no line for this frame (it ended early, or lagged
    /// beyond [`MAX_PENDING_BYTES`]): `pts_ms` is extrapolated at the
    /// requested frame rate.
    pub pts_estimated: bool,
    /// Frames the camera dropped just before this one, from the gap between
    /// its timestamp and the previous one's.
    pub dropped_before: u32,
    /// An IDR access unit (always true for raw frames).
    pub keyframe: bool,
}

/// How a recording ended.
#[derive(Debug, Clone)]
pub struct Exit {
    pub status: ExitStatus,
    /// [`Recorder::stop`] (or [`Recorder::finish`] before the end) asked it to.
    pub stopped: bool,
    /// It was still running [`START_SLACK`] past its duration and was stopped.
    pub hung: bool,
    /// It ignored SIGINT for [`STOP_GRACE`] and was killed; the end of the
    /// video may be missing.
    pub killed: bool,
    /// rpicam-vid's last stderr lines.
    pub stderr_tail: String,
}

enum Event {
    Data(Vec<u8>),
    DataEnd(Option<String>),
    Pts(f64),
    PtsEnd,
}

/// A running rpicam-vid recording. Iterate it for the frames, then call
/// [`Recorder::finish`]. Dropping it stops the recording.
pub struct Recorder {
    program: String,
    pid: u32,
    interval_ms: f64,
    raw: bool,
    slack: Duration,
    events: Option<mpsc::Receiver<Event>>,
    readers: Vec<JoinHandle<()>>,
    stop_tx: Option<mpsc::Sender<()>>,
    keeper: Option<JoinHandle<Exit>>,
    pending: VecDeque<(u64, Vec<u8>, bool)>,
    pending_bytes: usize,
    pts: VecDeque<f64>,
    skip_pts: u64,
    data_done: bool,
    pts_done: bool,
    read_error: Option<String>,
    next_index: u64,
    last_real: Option<(u64, f64)>,
    stop_requested: bool,
}

/// Timing knobs (seams for the tests).
#[derive(Debug, Clone, Copy)]
struct Timing {
    grace: Duration,
    slack: Duration,
}

const TIMING: Timing = Timing {
    grace: STOP_GRACE,
    slack: START_SLACK,
};

impl Recorder {
    /// Starts a recording with this board's rpicam-vid. Waits for a still
    /// capture in progress to finish first; holds the camera until the
    /// recording has ended and rpicam-vid is reaped.
    pub fn start(opts: &VidOptions) -> Result<Self> {
        Self::start_with(program()?, opts, TIMING)
    }

    /// [`Recorder::start`] with the program given and its own SIGINT grace
    /// and overrun slack (the recording engine's settings).
    pub(crate) fn start_program(
        program: &str,
        opts: &VidOptions,
        grace: Duration,
        slack: Duration,
    ) -> Result<Self> {
        Self::start_with(program, opts, Timing { grace, slack })
    }

    fn start_with(program: &str, opts: &VidOptions, timing: Timing) -> Result<Self> {
        if !runnable(program) {
            return Err(anyhow!(MISSING)).context(format!("{program} not found"));
        }
        let args = opts.args()?;
        let (video_r, video_w) = pipe()?;
        let (pts_r, pts_w) = pipe()?;
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let deadline = opts.duration + timing.slack;
        let prog = program.to_string();
        let keeper = std::thread::Builder::new()
            .name("rpicam-vid".into())
            .spawn(move || {
                keep(
                    &prog,
                    &args,
                    video_w,
                    pts_w,
                    ready_tx,
                    stop_rx,
                    deadline,
                    timing.grace,
                )
            })
            .context("start the recording thread")?;
        let pid = match ready_rx.recv() {
            Ok(Ok(pid)) => pid,
            Ok(Err(e)) => {
                let _ = keeper.join();
                return Err(e);
            }
            Err(_) => {
                let _ = keeper.join();
                bail!("the recording thread ended before starting {program}");
            }
        };
        let (tx, rx) = mpsc::sync_channel(QUEUE);
        let mut readers = Vec::new();
        let video = File::from(video_r);
        let tx_v = tx.clone();
        readers.push(match opts.output {
            Output::H264 { .. } => std::thread::spawn(move || read_h264(video, tx_v)),
            Output::Yuv420 => {
                let size = (opts.width * opts.height * 3 / 2) as usize;
                std::thread::spawn(move || read_raw(video, size, tx_v))
            }
        });
        let pts = File::from(pts_r);
        readers.push(std::thread::spawn(move || read_pts(pts, tx)));
        Ok(Self {
            program: program.to_string(),
            pid,
            interval_ms: 1000.0 / opts.fps,
            raw: opts.output == Output::Yuv420,
            slack: timing.slack,
            events: Some(rx),
            readers,
            stop_tx: Some(stop_tx),
            keeper: Some(keeper),
            pending: VecDeque::new(),
            pending_bytes: 0,
            pts: VecDeque::new(),
            skip_pts: 0,
            data_done: false,
            pts_done: false,
            read_error: None,
            next_index: 0,
            last_real: None,
            stop_requested: false,
        })
    }

    /// The process id of the running program.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Asks rpicam-vid to end the recording now (SIGINT, SIGKILL after
    /// [`STOP_GRACE`]). Keep iterating afterwards for the frames it flushes.
    pub fn stop(&mut self) {
        self.stop_requested = true;
        if let Some(tx) = &self.stop_tx {
            let _ = tx.send(());
        }
    }

    /// Waits for rpicam-vid to exit and frees the camera. Stops it first
    /// when its video has not ended yet (frames not yet read are dropped).
    /// An error when it failed or hung, with its last stderr lines.
    pub fn finish(mut self) -> Result<Exit> {
        let exit = self.shut_down().context("the recording thread panicked")?;
        if exit.hung {
            bail!(
                "{} hung (still running {:.1} s after the recording should have ended) and was {}; \
                 the camera is free again. stderr: {}",
                self.program,
                self.slack.as_secs_f64(),
                if exit.killed { "killed" } else { "stopped" },
                exit.stderr_tail
            );
        }
        if !exit.stopped && !exit.status.success() {
            bail!(
                "{} failed ({}): {}",
                self.program,
                exit.status,
                exit.stderr_tail
            );
        }
        if let Some(e) = &self.read_error {
            bail!("reading {}'s video failed: {e}", self.program);
        }
        Ok(exit)
    }

    /// Like [`Recorder::finish`], but hands back how it ended (`None` when
    /// the recording thread panicked) and the video read error, if any,
    /// instead of turning a failure or a hang into an error.
    pub(crate) fn end(mut self) -> (Option<Exit>, Option<String>) {
        let exit = self.shut_down();
        (exit, self.read_error.take())
    }

    fn shut_down(&mut self) -> Option<Exit> {
        let keeper = self.keeper.take()?;
        if !self.data_done || self.stop_requested {
            self.stop();
        }
        // Readers blocked on a full queue see it gone and close their pipes.
        self.events = None;
        for r in self.readers.drain(..) {
            let _ = r.join();
        }
        // The sender stays until the keeper is done: its going away means "stop".
        let exit = keeper.join().ok();
        self.stop_tx = None;
        exit
    }

    fn take(&mut self, ev: Event) {
        match ev {
            Event::Data(d) => {
                self.pending_bytes += d.len();
                let key = self.raw || is_keyframe(&d);
                self.pending.push_back((self.next_index, d, key));
                self.next_index += 1;
            }
            Event::DataEnd(err) => {
                self.data_done = true;
                if err.is_some() {
                    self.read_error = err;
                }
            }
            Event::Pts(p) => {
                if self.skip_pts > 0 {
                    self.skip_pts -= 1;
                } else {
                    self.pts.push_back(p);
                }
            }
            Event::PtsEnd => self.pts_done = true,
        }
    }

    fn frame(&mut self, pts: Option<f64>) -> Frame {
        let (index, data, keyframe) = self.pending.pop_front().expect("a pending frame");
        self.pending_bytes -= data.len();
        let (pts_ms, dropped_before) = match (pts, self.last_real) {
            (Some(p), Some((li, lp))) => {
                let slots = ((p - lp) / self.interval_ms).round() as i64;
                let dropped = (slots - (index - li) as i64).max(0);
                (p, u32::try_from(dropped).unwrap_or(u32::MAX))
            }
            (Some(p), None) => (p, 0),
            (None, Some((li, lp))) => (lp + (index - li) as f64 * self.interval_ms, 0),
            (None, None) => (index as f64 * self.interval_ms, 0),
        };
        if let Some(p) = pts {
            self.last_real = Some((index, p));
        }
        Frame {
            index,
            data,
            pts_ms,
            pts_estimated: pts.is_none(),
            dropped_before,
            keyframe,
        }
    }
}

fn is_keyframe(au: &[u8]) -> bool {
    nal_types(au).any(|t| t == 5)
}

impl Iterator for Recorder {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        loop {
            if !self.pending.is_empty() {
                if let Some(p) = self.pts.pop_front() {
                    return Some(self.frame(Some(p)));
                }
                if self.pts_done {
                    return Some(self.frame(None));
                }
                if self.pending_bytes > MAX_PENDING_BYTES {
                    // Its line will still come; it belongs to this frame.
                    self.skip_pts += 1;
                    return Some(self.frame(None));
                }
            } else if self.data_done {
                return None;
            }
            let ev = self.events.as_ref()?.recv();
            match ev {
                Ok(ev) => self.take(ev),
                Err(_) => {
                    self.data_done = true;
                    self.pts_done = true;
                }
            }
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// A pipe, both ends close-on-exec: (read, write).
fn pipe() -> Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe2 fills both entries on success.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(std::io::Error::last_os_error()).context("pipe for rpicam-vid");
    }
    // SAFETY: both are fresh descriptors nobody else owns.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// The recording thread: holds the camera, starts the program, waits for it
/// (stopping it on request or when it overruns `deadline`), reaps it, and
/// only then lets the camera go. The program is spawned here, not by the
/// caller, because its parent-death signal follows the spawning thread.
#[allow(clippy::too_many_arguments)]
fn keep(
    program: &str,
    args: &[String],
    video_w: OwnedFd,
    pts_w: OwnedFd,
    ready: mpsc::Sender<Result<u32>>,
    stop: mpsc::Receiver<()>,
    deadline: Duration,
    grace: Duration,
) -> Exit {
    let _camera = hold_camera();
    let (vfd, pfd) = (video_w.as_raw_fd(), pts_w.as_raw_fd());
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    die_with_parent(&mut cmd);
    // SAFETY: runs in the child before exec; fcntl and dup2 are
    // async-signal-safe. The copies above 10 keep 3 and 4 from being
    // overwritten while they are still needed; dup2 clears close-on-exec.
    unsafe {
        cmd.pre_exec(move || {
            let v = libc::fcntl(vfd, libc::F_DUPFD_CLOEXEC, 10);
            let p = libc::fcntl(pfd, libc::F_DUPFD_CLOEXEC, 10);
            if v < 0 || p < 0 || libc::dup2(v, 3) < 0 || libc::dup2(p, 4) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let spawned = cmd.spawn();
    // Only the child may hold the write ends now, or the readers never see EOF.
    drop(video_w);
    drop(pts_w);
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            let _ = ready.send(Err(anyhow!(e).context(format!("run {program}"))));
            return Exit {
                status: ExitStatus::default(),
                stopped: false,
                hung: false,
                killed: false,
                stderr_tail: String::new(),
            };
        }
    };
    let _ = ready.send(Ok(child.id()));
    let stderr = child.stderr.take().map(|e| {
        std::thread::spawn(move || {
            let mut tail = VecDeque::new();
            for line in BufReader::new(e).lines().map_while(Result::ok) {
                if tail.len() == STDERR_LINES {
                    tail.pop_front();
                }
                tail.push_back(line);
            }
            Vec::from(tail).join("\n")
        })
    });
    let started = Instant::now();
    let (mut stopped, mut hung) = (false, false);
    let (status, killed) = loop {
        match child.try_wait() {
            Ok(Some(st)) => break (st, false),
            Ok(None) => {}
            Err(_) => break interrupt(&mut child, grace),
        }
        if started.elapsed() >= deadline {
            hung = true;
            tracing::warn!(pid = child.id(), program, "recording overran; stopping it");
            break interrupt(&mut child, grace);
        }
        match stop.recv_timeout(Duration::from_millis(50)) {
            // A request, or the handle went away: stop either way.
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                stopped = true;
                break interrupt(&mut child, grace);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    };
    let stderr_tail = stderr.and_then(|t| t.join().ok()).unwrap_or_default();
    if killed {
        tracing::warn!(program, "recording ignored SIGINT and was killed");
    }
    Exit {
        status,
        stopped,
        hung,
        killed,
        stderr_tail,
    }
}

/// SIGINT (rpicam-vid's "end the recording"), then SIGKILL if it is still
/// there after `grace`; reaps it. Returns its status and whether it was killed.
fn interrupt(child: &mut std::process::Child, grace: Duration) -> (ExitStatus, bool) {
    if let Ok(pid) = libc::pid_t::try_from(child.id()) {
        // SAFETY: kill(2) on our own child, not reaped yet.
        unsafe { libc::kill(pid, libc::SIGINT) };
        let asked = Instant::now();
        while asked.elapsed() < grace {
            if let Ok(Some(st)) = child.try_wait() {
                return (st, false);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let _ = child.kill();
    (child.wait().unwrap_or_default(), true)
}

fn read_h264(mut r: File, tx: mpsc::SyncSender<Event>) {
    let mut split = AuSplitter::default();
    let mut buf = vec![0u8; 64 << 10];
    let err = loop {
        match r.read(&mut buf) {
            Ok(0) => break None,
            Ok(n) => {
                for au in split.push(&buf[..n]) {
                    if tx.send(Event::Data(au)).is_err() {
                        return;
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => break Some(e.to_string()),
        }
    };
    for au in split.finish() {
        if tx.send(Event::Data(au)).is_err() {
            return;
        }
    }
    let _ = tx.send(Event::DataEnd(err));
}

fn read_raw(mut r: File, size: usize, tx: mpsc::SyncSender<Event>) {
    let err = loop {
        let mut frame = vec![0u8; size];
        let mut got = 0;
        let err = loop {
            match r.read(&mut frame[got..]) {
                Ok(0) => break None,
                Ok(n) => {
                    got += n;
                    if got == size {
                        break None;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => break Some(e.to_string()),
            }
        };
        if got == size {
            if tx.send(Event::Data(frame)).is_err() {
                return;
            }
            continue;
        }
        if got > 0 && err.is_none() {
            break Some(format!(
                "the stream ended inside a frame ({got} of {size} bytes)"
            ));
        }
        break err;
    };
    let _ = tx.send(Event::DataEnd(err));
}

fn read_pts(r: File, tx: mpsc::SyncSender<Event>) {
    for line in BufReader::new(r).lines().map_while(Result::ok) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line.parse::<f64>() {
            Ok(p) if p.is_finite() => {
                if tx.send(Event::Pts(p)).is_err() {
                    return;
                }
            }
            _ => tracing::warn!(line, "rpicam-vid timestamp line not understood"),
        }
    }
    let _ = tx.send(Event::PtsEnd);
}

/// The NAL unit types in an Annex-B buffer.
pub(crate) fn nal_types(buf: &[u8]) -> impl Iterator<Item = u8> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        let p = find_start(buf, i)?;
        i = p + 3;
        buf.get(p + 3).map(|h| h & 0x1f)
    })
}

/// The index of the next `00 00 01` at or after `from`.
fn find_start(buf: &[u8], from: usize) -> Option<usize> {
    if buf.len() < 3 {
        return None;
    }
    (from..buf.len() - 2).find(|&i| buf[i] == 0 && buf[i + 1] == 0 && buf[i + 2] == 1)
}

/// Splits an Annex-B byte stream, arriving in arbitrary pieces, into access
/// units: a new one begins at an AUD, SEI, SPS, PPS (types 6 to 9, 14 to 18)
/// or at a slice whose `first_mb_in_slice` is 0, once the current one has a
/// slice. Bytes before the first start code are dropped.
#[derive(Default)]
struct AuSplitter {
    /// Unprocessed bytes; once synced, a NAL unit starts at 0.
    buf: Vec<u8>,
    /// Where the current NAL unit's header byte is, once synced.
    hdr: Option<usize>,
    au: Vec<u8>,
    au_has_slice: bool,
}

impl AuSplitter {
    fn push(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let hdr = match self.hdr {
                Some(h) => h,
                None => {
                    let Some(p) = find_start(&self.buf, 0) else {
                        // Keep a possible partial (4-byte) start code.
                        let keep = self.buf.len().min(3);
                        self.buf.drain(..self.buf.len() - keep);
                        return out;
                    };
                    // A 4-byte start code's leading zero belongs to it.
                    let from = if p > 0 && self.buf[p - 1] == 0 {
                        p - 1
                    } else {
                        p
                    };
                    self.buf.drain(..from);
                    let h = p - from + 3;
                    self.hdr = Some(h);
                    h
                }
            };
            if self.buf.len() <= hdr {
                return out;
            }
            let Some(next) = find_start(&self.buf, hdr + 1) else {
                return out;
            };
            // Zeros before the next 00 00 01 are its 4-byte start code (or
            // trailing zeros), not this NAL's payload.
            let mut end = next;
            while end > hdr + 1 && self.buf[end - 1] == 0 {
                end -= 1;
            }
            let nal: Vec<u8> = self.buf.drain(..end).collect();
            self.hdr = Some(next - end + 3);
            if let Some(au) = self.add(nal, hdr) {
                out.push(au);
            }
        }
    }

    /// The access units still held, at the end of the stream (the last one,
    /// and the one before it when the last NAL unit started a new one).
    fn finish(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        if let Some(hdr) = self.hdr.take()
            && self.buf.len() > hdr
        {
            let nal = std::mem::take(&mut self.buf);
            out.extend(self.add(nal, hdr));
        }
        if self.au_has_slice {
            self.au_has_slice = false;
            out.push(std::mem::take(&mut self.au));
        }
        out
    }

    /// Adds one NAL unit (start code included, header at `hdr`); returns the
    /// access unit it completed, if it starts the next one.
    fn add(&mut self, nal: Vec<u8>, hdr: usize) -> Option<Vec<u8>> {
        let t = nal[hdr] & 0x1f;
        let slice = matches!(t, 1 | 5);
        let starts_au = match t {
            6..=9 | 14..=18 => true,
            1 | 5 => nal.get(hdr + 1).is_some_and(|b| b & 0x80 != 0),
            _ => false,
        };
        let done = if starts_au && self.au_has_slice {
            self.au_has_slice = false;
            Some(std::mem::take(&mut self.au))
        } else {
            None
        };
        self.au.extend_from_slice(&nal);
        self.au_has_slice |= slice;
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// The libcamera tests time runs that queue on the camera lock; a
    /// recording holds it too, so all of them take turns.
    fn turn() -> std::sync::MutexGuard<'static, ()> {
        crate::libcamera::tests::TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A stand-in rpicam-vid: a /bin/sh script in a fresh temp dir that
    /// records its arguments and pid, then runs `body`.
    struct Fake {
        dir: PathBuf,
        script: PathBuf,
    }

    impl Fake {
        fn new(name: &str, body: &str) -> Self {
            use std::os::unix::fs::PermissionsExt;
            let dir =
                std::env::temp_dir().join(format!("tv-fake-vid-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let script = dir.join("rpicam-vid");
            std::fs::write(
                &script,
                format!(
                    "#!/bin/sh\ncd '{}'\necho $$ > pid\nprintf '%s\\n' \"$@\" > args\n{body}\n",
                    dir.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            Self { dir, script }
        }

        fn program(&self) -> &str {
            self.script.to_str().unwrap()
        }

        fn read(&self, f: &str) -> String {
            std::fs::read_to_string(self.dir.join(f)).unwrap_or_default()
        }

        /// Waits until the script has installed its INT trap (it writes
        /// `trapped` right after), so a stop cannot hit the default action.
        fn wait_trapped(&self) {
            let give_up = Instant::now() + Duration::from_secs(10);
            while !self.dir.join("trapped").exists() {
                assert!(
                    Instant::now() < give_up,
                    "the fake rpicam-vid never installed its INT trap"
                );
                std::thread::sleep(ms(5));
            }
        }

        fn args(&self) -> Vec<String> {
            self.read("args").lines().map(String::from).collect()
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// `printf` octal escapes for `bytes`.
    fn oct(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("\\{b:03o}")).collect()
    }

    fn gone(pid: u32) -> bool {
        !Path::new(&format!("/proc/{pid}")).exists()
    }

    fn opts(output: Output) -> VidOptions {
        VidOptions {
            duration: Duration::from_secs(2),
            width: 1280,
            height: 720,
            fps: 50.0,
            output,
            full_frame_exposure: true,
            flicker_period_us: Some(10000),
            sensor_mode: None,
            extra_args: vec![],
        }
    }

    fn h264() -> Output {
        Output::H264 {
            intra: None,
            bitrate: None,
        }
    }

    const TIMING_FAST: Timing = Timing {
        grace: Duration::from_millis(800),
        slack: Duration::from_secs(10),
    };

    /// Access units of a fake stream: an IDR with SPS/PPS (4-byte start
    /// codes), P slices with 3- and 4-byte start codes, one carrying an
    /// emulation-prevented `00 00 03`, one led by an SEI, one with two slices.
    fn aus() -> Vec<Vec<u8>> {
        vec![
            [
                &[0, 0, 0, 1, 0x67, 0x64, 0x00, 0x1f][..],
                &[0, 0, 0, 1, 0x68, 0xee, 0x3c, 0x80],
                &[0, 0, 0, 1, 0x65, 0x88, 0x84, 0x00, 0x11],
            ]
            .concat(),
            vec![0, 0, 0, 1, 0x41, 0x9a, 0x01],
            vec![0, 0, 1, 0x41, 0x9a, 0x02],
            vec![0, 0, 0, 1, 0x41, 0x9a, 0x03, 0x00, 0x00, 0x03, 0x01, 0x07],
            [
                &[0, 0, 0, 1, 0x06, 0x05, 0xff][..],
                &[0, 0, 0, 1, 0x41, 0x9a, 0x04],
            ]
            .concat(),
            [
                &[0, 0, 0, 1, 0x41, 0x9a, 0x05][..],
                &[0, 0, 1, 0x41, 0x40, 0x06],
            ]
            .concat(),
        ]
    }

    /// The fake's timestamps: 50 fps, the frame at 100 ms dropped.
    const PTS: [f64; 6] = [0.0, 20.0, 40.0, 80.0, 100.0, 120.0];

    /// Shell that writes the stream to fd 3 in uneven pieces (one splits a
    /// start code) and the timestamps to fd 4 after the video, as a stdio
    /// buffer flushed at exit would.
    fn stream_body() -> String {
        let all: Vec<u8> = aus().concat();
        let mut s = String::new();
        for chunk in [&all[..6], &all[6..19], &all[19..30], &all[30..]] {
            s += &format!("printf '{}' >&3\nsleep 0.02\n", oct(chunk));
        }
        s += "printf '# timecode format v2\\n' >&4\n";
        for p in PTS {
            s += &format!("printf '{p:.3}\\n' >&4\n");
        }
        s
    }

    #[test]
    fn builds_the_arguments() {
        let a = opts(h264()).args().unwrap();
        let pair = |k: &str| {
            a.windows(2)
                .find(|w| w[0] == k)
                .map(|w| w[1].clone())
                .unwrap_or_else(|| panic!("{k} missing in {a:?}"))
        };
        assert_eq!(pair("-t"), "2000");
        assert_eq!(pair("--width"), "1280");
        assert_eq!(pair("--height"), "720");
        assert_eq!(pair("--framerate"), "50");
        assert_eq!(pair("--codec"), "h264");
        assert_eq!(pair("--profile"), "high");
        assert_eq!(pair("--level"), "4.2");
        assert_eq!(pair("--intra"), "50");
        assert_eq!(pair("--shutter"), "20000");
        assert_eq!(pair("--denoise"), "off");
        assert_eq!(pair("--flicker-period"), "10000us");
        assert_eq!(pair("-o"), "/dev/fd/3");
        assert_eq!(pair("--save-pts"), "/dev/fd/4");
        for flag in ["--inline", "--nopreview", "--flush"] {
            assert!(a.iter().any(|x| x == flag), "{flag} missing");
        }
        assert!(!a.iter().any(|x| x == "--bitrate" || x == "--mode"));

        // Auto-exposure, 30 fps, a bitrate, a GOP, a sensor mode, extras last.
        let mut o = opts(Output::H264 {
            intra: Some(15),
            bitrate: Some(4_000_000),
        });
        o.fps = 30.0;
        o.full_frame_exposure = false;
        o.flicker_period_us = None;
        o.sensor_mode = Some("1536:864:10:P".into());
        o.extra_args = vec!["--lens-position".into(), "4.75".into()];
        let a = o.args().unwrap();
        assert!(
            !a.iter()
                .any(|x| x == "--shutter" || x == "--flicker-period")
        );
        let at = |k: &str| a.iter().position(|x| x == k).unwrap();
        assert_eq!(a[at("--level") + 1], "4.1");
        assert_eq!(a[at("--intra") + 1], "15");
        assert_eq!(a[at("--bitrate") + 1], "4000000");
        assert_eq!(a[at("--mode") + 1], "1536:864:10:P");
        assert_eq!(a[a.len() - 2..], ["--lens-position", "4.75"]);

        // 120 fps rounds the shutter down to fit the interval.
        let mut o = opts(h264());
        o.fps = 120.0;
        let a = o.args().unwrap();
        assert_eq!(
            a[a.iter().position(|x| x == "--shutter").unwrap() + 1],
            "8333"
        );
        assert_eq!(a[a.iter().position(|x| x == "--level").unwrap() + 1], "4.2");

        // Raw frames: no encoder options.
        let mut o = opts(Output::Yuv420);
        o.width = 1280;
        let a = o.args().unwrap();
        assert_eq!(
            a[a.iter().position(|x| x == "--codec").unwrap() + 1],
            "yuv420"
        );
        assert!(
            !a.iter()
                .any(|x| x == "--inline" || x == "--level" || x == "--intra")
        );
    }

    #[test]
    fn rejects_what_the_pi_cannot_record() {
        let mut o = opts(h264());
        o.width = 1920;
        o.height = 1080;
        o.fps = 60.0;
        assert!(o.args().is_ok(), "1080p60 is level 4.2");
        o.fps = 90.0;
        assert!(o.args().unwrap_err().to_string().contains("level 4.2"));
        // The IMX708's binned 120 fps mode is raw-only: too many macroblocks a second.
        o.width = 1536;
        o.height = 864;
        o.fps = 120.0;
        assert!(o.args().is_err());
        o.output = Output::Yuv420;
        assert!(o.args().is_ok());
        let mut o = opts(h264());
        o.duration = Duration::from_secs(61);
        assert!(o.args().is_err());
        o.duration = ms(10);
        assert!(o.args().is_err());
        let mut o = opts(h264());
        o.fps = 0.0;
        assert!(o.args().is_err());
        let mut o = opts(Output::Yuv420);
        o.width = 1000;
        assert!(o.args().unwrap_err().to_string().contains("multiple of 64"));
        assert_eq!(fmt_fps(29.97), "29.97");
        assert_eq!(fmt_fps(120.0), "120");
    }

    #[test]
    fn splits_access_units_fed_byte_by_byte() {
        let want = aus();
        let all = want.concat();
        for step in [1, 2, 5, 64, all.len()] {
            let mut s = AuSplitter::default();
            let mut got = Vec::new();
            // Garbage before the first start code is dropped.
            got.extend(s.push(&[0x12, 0x34]));
            for c in all.chunks(step) {
                got.extend(s.push(c));
            }
            got.extend(s.finish());
            assert_eq!(got, want, "step {step}");
        }
        assert!(is_keyframe(&want[0]));
        assert!(!is_keyframe(&want[1]));
    }

    #[test]
    fn pairs_access_units_with_timestamps_and_keeps_the_gap() {
        let _turn = turn();
        let f = Fake::new("pair", &stream_body());
        let mut rec = Recorder::start_with(f.program(), &opts(h264()), TIMING_FAST).unwrap();
        let frames: Vec<Frame> = rec.by_ref().collect();
        let exit = rec.finish().unwrap();
        assert!(exit.status.success() && !exit.stopped && !exit.killed && !exit.hung);

        assert_eq!(f.args(), opts(h264()).args().unwrap(), "arguments as built");
        assert_eq!(
            frames.iter().map(|f| &f.data).collect::<Vec<_>>(),
            aus().iter().collect::<Vec<_>>()
        );
        assert_eq!(frames.iter().map(|f| f.pts_ms).collect::<Vec<_>>(), PTS);
        assert_eq!(
            frames.iter().map(|f| f.index).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5]
        );
        assert_eq!(
            frames.iter().map(|f| f.dropped_before).collect::<Vec<_>>(),
            [0, 0, 0, 1, 0, 0],
            "the frame at 60 ms was dropped"
        );
        assert!(frames.iter().all(|f| !f.pts_estimated));
        assert_eq!(
            frames.iter().map(|f| f.keyframe).collect::<Vec<_>>(),
            [true, false, false, false, false, false]
        );
    }

    #[test]
    fn missing_timestamps_are_estimated_and_marked() {
        let _turn = turn();
        let all = aus().concat();
        let f = Fake::new(
            "short-pts",
            &format!(
                "printf '{}' >&3\nprintf '# timecode format v2\\n0.000\\n20.000\\n' >&4",
                oct(&all)
            ),
        );
        let mut rec = Recorder::start_with(f.program(), &opts(h264()), TIMING_FAST).unwrap();
        let frames: Vec<Frame> = rec.by_ref().collect();
        rec.finish().unwrap();
        assert_eq!(frames.len(), 6);
        assert!(!frames[1].pts_estimated && frames[2].pts_estimated);
        assert_eq!(frames[5].pts_ms, 100.0);
    }

    #[test]
    fn raw_yuv420_frames_come_whole() {
        let _turn = turn();
        let mut o = opts(Output::Yuv420);
        o.width = 64;
        o.height = 64;
        let size = 64 * 64 * 3 / 2;
        let f = Fake::new(
            "yuv",
            &format!(
                "head -c {size} /dev/zero >&3\nhead -c {size} /dev/zero | tr '\\000' 'y' >&3\n\
                 printf '# timecode format v2\\n0.000\\n20.000\\n' >&4"
            ),
        );
        let mut rec = Recorder::start_with(f.program(), &o, TIMING_FAST).unwrap();
        let frames: Vec<Frame> = rec.by_ref().collect();
        rec.finish().unwrap();
        assert_eq!(frames.len(), 2);
        assert!(frames.iter().all(|f| f.data.len() == size && f.keyframe));
        assert!(frames[1].data.iter().all(|&b| b == b'y'));
        assert_eq!(frames[1].pts_ms, 20.0);
        assert!(f.args().windows(2).any(|w| w == ["--codec", "yuv420"]));
    }

    #[test]
    fn stop_sends_sigint_and_keeps_the_flushed_tail() {
        let _turn = turn();
        let a = aus();
        let f = Fake::new(
            "sigint",
            &format!(
                "trap 'echo INT >> events; printf \"{}\" >&3; printf \"20.000\\n\" >&4; exit 0' INT\n\
                 echo > trapped\n\
                 printf '{}' >&3\nprintf '# timecode format v2\\n0.000\\n' >&4\n\
                 while :; do sleep 0.05; done",
                oct(&a[1]),
                oct(&a[0])
            ),
        );
        let mut o = opts(h264());
        o.duration = Duration::from_secs(30);
        let mut rec = Recorder::start_with(f.program(), &o, TIMING_FAST).unwrap();
        let pid = rec.pid();
        // The first access unit is only complete once the next one starts:
        // it comes with the flushed tail.
        f.wait_trapped();
        std::thread::sleep(ms(200));
        let t = Instant::now();
        rec.stop();
        let frames: Vec<Frame> = rec.by_ref().collect();
        let exit = rec.finish().unwrap();
        assert!(
            t.elapsed() < TIMING_FAST.grace,
            "SIGINT must end it: {:?}",
            t.elapsed()
        );
        assert!(exit.stopped && !exit.killed);
        assert_eq!(f.read("events").trim(), "INT");
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1].data, a[1], "the tail written on SIGINT arrived");
        assert_eq!(frames[1].pts_ms, 20.0);
        assert!(gone(pid));
    }

    #[test]
    fn ignoring_sigint_gets_sigkill_after_the_grace() {
        let _turn = turn();
        let f = Fake::new(
            "sigkill",
            "trap 'echo INT >> events' INT\necho > trapped\nwhile :; do sleep 0.05; done",
        );
        let mut o = opts(h264());
        o.duration = Duration::from_secs(30);
        let mut rec = Recorder::start_with(f.program(), &o, TIMING_FAST).unwrap();
        let pid = rec.pid();
        f.wait_trapped();
        let t = Instant::now();
        rec.stop();
        assert_eq!(rec.by_ref().count(), 0);
        let exit = rec.finish().unwrap();
        assert!(t.elapsed() >= TIMING_FAST.grace, "killed too early");
        assert!(exit.killed && exit.stopped);
        assert!(f.read("events").starts_with("INT"), "SIGINT came first");
        assert!(gone(pid));
    }

    #[test]
    fn an_overrun_is_stopped_and_reported() {
        let _turn = turn();
        let f = Fake::new(
            "hung",
            "trap 'exit 0' INT\necho > trapped\nwhile :; do sleep 0.05; done",
        );
        let mut o = opts(h264());
        o.duration = ms(200);
        let timing = Timing {
            grace: ms(500),
            slack: ms(300),
        };
        let t = Instant::now();
        let mut rec = Recorder::start_with(f.program(), &o, timing).unwrap();
        let pid = rec.pid();
        assert_eq!(rec.by_ref().count(), 0);
        let err = rec.finish().unwrap_err().to_string();
        assert!(err.contains("hung"), "{err}");
        assert!(t.elapsed() < Duration::from_secs(3));
        assert!(gone(pid));
    }

    #[test]
    fn a_failing_program_is_an_error_with_its_stderr() {
        let _turn = turn();
        let f = Fake::new("fail", "echo 'ERROR: no cameras available' >&2\nexit 1");
        let mut rec = Recorder::start_with(f.program(), &opts(h264()), TIMING_FAST).unwrap();
        assert_eq!(rec.by_ref().count(), 0);
        let err = rec.finish().unwrap_err().to_string();
        assert!(err.contains("no cameras available"), "{err}");
    }

    #[test]
    fn a_missing_program_says_recording_needs_rpicam_vid() {
        let _turn = turn();
        let err = Recorder::start_with("/nonexistent/rpicam-vid", &opts(h264()), TIMING_FAST)
            .err()
            .expect("no program, no recording");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("recording needs rpicam-vid (rpicam-apps)"),
            "{msg}"
        );
        assert!(!runnable("tv-no-such-recorder"));
    }

    /// Waits (generously) until another thread has raised `flag`.
    fn wait_for_flag(flag: &AtomicBool, what: &str) {
        let give_up = Instant::now() + Duration::from_secs(30);
        while !flag.load(Ordering::SeqCst) {
            assert!(Instant::now() < give_up, "{what}");
            std::thread::sleep(ms(2));
        }
    }

    #[test]
    fn the_camera_is_held_for_the_whole_recording() {
        let _turn = turn();
        let f = Fake::new(
            "lock",
            "trap 'exit 0' INT\necho > trapped\nwhile :; do sleep 0.05; done",
        );
        let mut o = opts(h264());
        o.duration = Duration::from_secs(30);
        let mut rec = Recorder::start_with(f.program(), &o, TIMING_FAST).unwrap();
        f.wait_trapped();
        let got = Arc::new(AtomicBool::new(false));
        let trying = Arc::new(AtomicBool::new(false));
        let still = {
            let (got, trying) = (got.clone(), trying.clone());
            std::thread::spawn(move || {
                trying.store(true, Ordering::SeqCst);
                let _camera = hold_camera();
                got.store(true, Ordering::SeqCst);
            })
        };
        // Give the still a real chance to take the camera: wait until it is
        // on its way (a loaded host may not have scheduled it within a fixed
        // sleep), then keep watching for a while.
        wait_for_flag(&trying, "the still thread never started");
        std::thread::sleep(ms(300));
        assert!(
            !got.load(Ordering::SeqCst),
            "a still got the camera mid-recording"
        );
        rec.stop();
        rec.finish().unwrap();
        still.join().unwrap();
        assert!(got.load(Ordering::SeqCst));

        // And a recording waits for a still that holds the camera.
        let f = Fake::new("wait", &stream_body());
        let camera = hold_camera();
        let started = Arc::new(AtomicBool::new(false));
        let trying = Arc::new(AtomicBool::new(false));
        let rec = {
            let (started, trying) = (started.clone(), trying.clone());
            let program = f.program().to_string();
            std::thread::spawn(move || {
                trying.store(true, Ordering::SeqCst);
                let r = Recorder::start_with(&program, &opts(h264()), TIMING_FAST);
                started.store(true, Ordering::SeqCst);
                r.map(|mut r| {
                    let n = r.by_ref().count();
                    r.finish().map(|_| n)
                })
            })
        };
        wait_for_flag(&trying, "the recording thread never started");
        std::thread::sleep(ms(300));
        assert!(
            !started.load(Ordering::SeqCst),
            "recorded while a still ran"
        );
        assert!(
            f.read("pid").is_empty(),
            "started the program while a still ran"
        );
        drop(camera);
        assert_eq!(rec.join().unwrap().unwrap().unwrap(), 6);
    }

    #[test]
    fn dropping_the_recorder_stops_the_program() {
        let _turn = turn();
        let f = Fake::new(
            "drop",
            "trap 'echo INT >> events; exit 0' INT\necho > trapped\nwhile :; do sleep 0.05; done",
        );
        let mut o = opts(h264());
        o.duration = Duration::from_secs(30);
        let rec = Recorder::start_with(f.program(), &o, TIMING_FAST).unwrap();
        let pid = rec.pid();
        f.wait_trapped();
        drop(rec);
        assert!(gone(pid));
        assert_eq!(f.read("events").trim(), "INT");
    }

    // ---- Gap tests from the first mutation measurement (docs/mutants/rpicam_vid.md) ----

    fn fail(o: &VidOptions) -> String {
        o.args()
            .expect_err("these options must be refused")
            .to_string()
    }

    #[test]
    fn the_duration_and_rate_limits_are_inclusive() {
        let mut o = opts(h264());
        o.duration = MIN_DURATION;
        assert!(o.args().is_ok(), "the shortest recording is allowed");
        o.duration = MIN_DURATION - Duration::from_millis(1);
        assert!(fail(&o).contains("recording length"));
        o.duration = MAX_DURATION;
        assert!(o.args().is_ok(), "the longest recording is allowed");
        o.duration = MAX_DURATION + Duration::from_millis(1);
        assert!(fail(&o).contains("recording length"));

        let mut o = opts(h264());
        o.fps = 1.0;
        assert!(o.args().is_ok(), "1 fps is the slowest rate");
        o.fps = 0.99;
        assert!(fail(&o).contains("frame rate"));
        // 240 fps only fits raw frames (no H.264 level reaches it).
        let mut o = opts(Output::Yuv420);
        o.fps = 240.0;
        assert!(o.args().is_ok(), "240 fps is the fastest rate");
        o.fps = 240.5;
        assert!(fail(&o).contains("frame rate"));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            o.fps = bad;
            assert!(fail(&o).contains("frame rate"), "{bad}");
        }
    }

    #[test]
    fn the_frame_size_must_be_even_and_at_least_64() {
        let size = |w, h| {
            let mut o = opts(h264());
            o.width = w;
            o.height = h;
            o
        };
        assert!(size(64, 64).args().is_ok(), "64x64 is the smallest size");
        for (w, h) in [(62, 64), (64, 62), (0, 64), (64, 0)] {
            assert!(fail(&size(w, h)).contains("at least 64x64"), "{w}x{h}");
        }
        for (w, h) in [(1281, 720), (1280, 721), (65, 64), (64, 65)] {
            assert!(fail(&size(w, h)).contains("must be even"), "{w}x{h}");
        }
    }

    #[test]
    fn the_level_steps_up_above_30_fps_and_the_level_4_1_macroblock_rate() {
        // 1280x720: 3600 macroblocks, far below either rate limit.
        assert_eq!(h264_level(1280, 720, 30.0).unwrap(), "4.1");
        assert_eq!(h264_level(1280, 720, 30.5).unwrap(), "4.2");
        assert_eq!(h264_level(1280, 720, 31.0).unwrap(), "4.2");
        assert_eq!(h264_level(1280, 720, 1.0).unwrap(), "4.1");
        // 1920x1080: 8160 macroblocks, 30 fps is 244 800/s (4.1), 31 fps is above it.
        assert_eq!(h264_level(1920, 1080, 30.0).unwrap(), "4.1");
        assert_eq!(h264_level(1920, 1080, 60.0).unwrap(), "4.2");
        // The macroblock rate alone steps the level up: 2160x720 is 135x45
        // = 6075 macroblocks, 40 fps is 243 000/s.
        assert_eq!(h264_level(2160, 720, 40.0).unwrap(), "4.2");
        // The edges are inclusive: 8192 macroblocks (2048x1024) and the
        // level 4.1 rate (8192 x 30 = 245 760/s) are 4.1, the level 4.2 rate
        // (1080p at 64 fps = 522 240/s) is 4.2; a macroblock or a hair more fails.
        assert_eq!(h264_level(2048, 1024, 30.0).unwrap(), "4.1");
        assert_eq!(h264_level(1920, 1080, 64.0).unwrap(), "4.2");
        assert!(h264_level(1920, 1080, 64.01).is_err());
        assert!(h264_level(2064, 1024, 1.0).is_err(), "8256 macroblocks");
        assert!(h264_level(2048, 1040, 1.0).is_err(), "8320 macroblocks");
    }

    #[test]
    fn the_program_is_rpicam_vid_then_libcamera_vid_then_missing() {
        assert_eq!(pick_program(|_| true).unwrap(), "rpicam-vid");
        assert_eq!(
            pick_program(|p| p == "libcamera-vid").unwrap(),
            "libcamera-vid"
        );
        assert_eq!(pick_program(|p| p == "rpicam-vid").unwrap(), "rpicam-vid");
        assert_eq!(pick_program(|_| false).unwrap_err().to_string(), MISSING);
    }

    #[test]
    fn runnable_takes_an_executable_file_with_any_execute_bit() {
        use std::os::unix::fs::PermissionsExt;
        let f = Fake::new("runnable", "true");
        let mode = |name: &str, mode: u32| {
            let p = f.dir.join(name);
            std::fs::write(&p, "x").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
            runnable(p.to_str().unwrap())
        };
        assert!(runnable(f.program()), "0755");
        assert!(mode("x-only", 0o111), "execute bits and nothing else");
        assert!(mode("x-other", 0o601 | 0o004), "execute for others only");
        assert!(!mode("data", 0o644), "no execute bit");
        assert!(
            !runnable(f.dir.to_str().unwrap()),
            "a directory (it has x bits)"
        );
        assert!(
            !runnable(f.dir.join("none").to_str().unwrap()),
            "no such file"
        );
    }

    /// A recorder fed by hand, without a program: the events the reader
    /// threads would send go in through the returned sender.
    fn bare(raw: bool, fps: f64) -> (Recorder, mpsc::SyncSender<Event>) {
        let (tx, rx) = mpsc::sync_channel(QUEUE);
        let rec = Recorder {
            program: "bare".into(),
            pid: 0,
            interval_ms: 1000.0 / fps,
            raw,
            slack: Duration::ZERO,
            events: Some(rx),
            readers: Vec::new(),
            stop_tx: None,
            keeper: None,
            pending: VecDeque::new(),
            pending_bytes: 0,
            pts: VecDeque::new(),
            skip_pts: 0,
            data_done: false,
            pts_done: false,
            read_error: None,
            next_index: 0,
            last_real: None,
            stop_requested: false,
        };
        (rec, tx)
    }

    #[test]
    fn frames_without_any_timestamp_are_spaced_by_the_frame_interval() {
        let (mut rec, tx) = bare(true, 50.0);
        for _ in 0..4 {
            tx.send(Event::Data(vec![7; 10])).unwrap();
        }
        tx.send(Event::DataEnd(None)).unwrap();
        tx.send(Event::PtsEnd).unwrap();
        let frames: Vec<Frame> = rec.by_ref().collect();
        assert_eq!(
            frames.iter().map(|f| f.pts_ms).collect::<Vec<_>>(),
            [0.0, 20.0, 40.0, 60.0]
        );
        assert!(frames.iter().all(|f| f.pts_estimated && f.keyframe));
        assert_eq!(frames.iter().map(|f| f.dropped_before).sum::<u32>(), 0);
        assert_eq!(rec.pending_bytes, 0, "every frame's bytes were given back");
    }

    #[test]
    fn frames_after_the_last_timestamp_extend_from_it() {
        let (mut rec, tx) = bare(true, 50.0);
        for _ in 0..4 {
            tx.send(Event::Data(vec![7; 10])).unwrap();
        }
        tx.send(Event::DataEnd(None)).unwrap();
        tx.send(Event::Pts(100.0)).unwrap();
        tx.send(Event::Pts(120.0)).unwrap();
        tx.send(Event::PtsEnd).unwrap();
        let frames: Vec<Frame> = rec.by_ref().collect();
        assert_eq!(
            frames.iter().map(|f| f.pts_ms).collect::<Vec<_>>(),
            [100.0, 120.0, 140.0, 160.0]
        );
        assert_eq!(
            frames.iter().map(|f| f.pts_estimated).collect::<Vec<_>>(),
            [false, false, true, true]
        );
        assert_eq!(rec.pending_bytes, 0);
    }

    #[test]
    fn a_dropped_frame_is_counted_from_the_timestamp_gap() {
        let (mut rec, tx) = bare(true, 50.0);
        for _ in 0..4 {
            tx.send(Event::Data(vec![7; 10])).unwrap();
        }
        tx.send(Event::DataEnd(None)).unwrap();
        // 20 ms apart, then two frames missing (100 -> 160), then on time.
        for p in [0.0, 20.0, 80.0, 100.0] {
            tx.send(Event::Pts(p)).unwrap();
        }
        tx.send(Event::PtsEnd).unwrap();
        let frames: Vec<Frame> = rec.by_ref().collect();
        assert_eq!(
            frames.iter().map(|f| f.dropped_before).collect::<Vec<_>>(),
            [0, 0, 2, 0]
        );
        // A timestamp that runs backwards never makes a negative count.
        let (mut rec, tx) = bare(true, 50.0);
        for _ in 0..2 {
            tx.send(Event::Data(vec![7; 10])).unwrap();
        }
        tx.send(Event::DataEnd(None)).unwrap();
        tx.send(Event::Pts(100.0)).unwrap();
        tx.send(Event::Pts(100.0)).unwrap();
        tx.send(Event::PtsEnd).unwrap();
        let frames: Vec<Frame> = rec.by_ref().collect();
        assert_eq!(frames[1].dropped_before, 0);
    }

    #[test]
    fn a_lagging_timestamp_file_hands_out_estimated_frames_past_the_pending_limit() {
        // Nine 1.3 MB frames: from the 7th on the pending bytes pass the limit
        // (8 MiB), so frames 0 to 2 leave with estimated times and their
        // timestamp lines, arriving later, are skipped, not shifted onto
        // the frames after them.
        let big = 1_300_000;
        assert!(6 * big <= MAX_PENDING_BYTES && 7 * big > MAX_PENDING_BYTES);
        let (mut rec, tx) = bare(true, 50.0);
        for _ in 0..9 {
            tx.send(Event::Data(vec![1; big])).unwrap();
        }
        tx.send(Event::DataEnd(None)).unwrap();
        for i in 0..9 {
            tx.send(Event::Pts(f64::from(i) * 20.0)).unwrap();
        }
        tx.send(Event::PtsEnd).unwrap();
        let frames: Vec<Frame> = rec.by_ref().collect();
        assert_eq!(frames.len(), 9);
        assert_eq!(
            frames.iter().map(|f| f.pts_estimated).collect::<Vec<_>>(),
            [true, true, true, false, false, false, false, false, false]
        );
        assert_eq!(
            frames.iter().map(|f| f.pts_ms).collect::<Vec<_>>(),
            [0.0, 20.0, 40.0, 60.0, 80.0, 100.0, 120.0, 140.0, 160.0]
        );
        assert_eq!(rec.skip_pts, 0, "every skipped line was skipped");
        assert_eq!(rec.pending_bytes, 0);
    }

    #[test]
    fn exactly_the_pending_limit_still_waits_for_the_timestamp() {
        let (mut rec, tx) = bare(true, 50.0);
        tx.send(Event::Data(vec![1; MAX_PENDING_BYTES])).unwrap();
        tx.send(Event::Pts(5.0)).unwrap();
        tx.send(Event::PtsEnd).unwrap();
        tx.send(Event::DataEnd(None)).unwrap();
        let f = rec.next().unwrap();
        assert_eq!((f.pts_ms, f.pts_estimated), (5.0, false));
        assert!(rec.next().is_none());
    }

    /// A stand-in whose raw 64x64 stream ends in the middle of a frame.
    fn truncated_raw(name: &str) -> (Fake, VidOptions) {
        let mut o = opts(Output::Yuv420);
        o.width = 64;
        o.height = 64;
        let size = 64 * 64 * 3 / 2;
        let f = Fake::new(
            name,
            &format!(
                "head -c {size} /dev/zero >&3\nhead -c 10 /dev/zero >&3\n\
                 printf '# timecode format v2\\n0.000\\n' >&4"
            ),
        );
        (f, o)
    }

    #[test]
    fn end_hands_back_how_it_ended_and_the_video_read_error() {
        let _turn = turn();
        let (f, o) = truncated_raw("end-err");
        let mut rec = Recorder::start_with(f.program(), &o, TIMING_FAST).unwrap();
        assert_eq!(rec.by_ref().count(), 1, "the whole frame arrives");
        let (exit, err) = rec.end();
        assert!(exit.expect("the recording thread ended").status.success());
        assert_eq!(
            err.as_deref(),
            Some("the stream ended inside a frame (10 of 6144 bytes)")
        );

        let f = Fake::new("end-ok", &stream_body());
        let mut rec = Recorder::start_with(f.program(), &opts(h264()), TIMING_FAST).unwrap();
        assert_eq!(rec.by_ref().count(), 6);
        let (exit, err) = rec.end();
        let exit = exit.expect("the recording thread ended");
        assert!(exit.status.success() && !exit.stopped && !exit.hung);
        assert_eq!(err, None);
    }

    #[test]
    fn finish_reports_a_video_read_error() {
        let _turn = turn();
        let (f, o) = truncated_raw("finish-err");
        let mut rec = Recorder::start_with(f.program(), &o, TIMING_FAST).unwrap();
        assert_eq!(rec.by_ref().count(), 1);
        let err = rec.finish().unwrap_err().to_string();
        assert!(err.contains("video failed"), "{err}");
        assert!(err.contains("10 of 6144 bytes"), "{err}");
    }

    /// What a reader thread sent, as text: `data:<len>`, `pts:<ms>`,
    /// `data-end:<error>`, `pts-end`.
    fn describe(ev: &Event) -> String {
        match ev {
            Event::Data(d) => format!("data:{}", d.len()),
            Event::Pts(p) => format!("pts:{p}"),
            Event::DataEnd(e) => format!("data-end:{}", e.as_deref().unwrap_or("")),
            Event::PtsEnd => "pts-end".into(),
        }
    }

    /// Runs `reader` on a thread against a pipe that gets `chunks` (a pause
    /// between them), then EOF; returns everything it sent.
    fn read_through(
        reader: impl FnOnce(File, mpsc::SyncSender<Event>) + Send + 'static,
        chunks: &[&[u8]],
    ) -> Vec<String> {
        use std::io::Write;
        let (r, w) = pipe().unwrap();
        let (tx, rx) = mpsc::sync_channel(QUEUE);
        let t = std::thread::spawn(move || reader(File::from(r), tx));
        let mut w = File::from(w);
        for c in chunks {
            w.write_all(c).unwrap();
            std::thread::sleep(ms(5));
        }
        drop(w);
        t.join().unwrap();
        rx.try_iter().map(|e| describe(&e)).collect()
    }

    #[test]
    fn raw_frames_are_cut_from_a_stream_that_arrives_in_pieces() {
        let got = read_through(
            |r, tx| read_raw(r, 6, tx),
            &[b"abcd", b"efghij", b"klmnopqr"],
        );
        assert_eq!(got, ["data:6", "data:6", "data:6", "data-end:"]);
        // A stream that stops mid-frame says so, after the whole frames.
        let got = read_through(|r, tx| read_raw(r, 6, tx), &[b"abcdefgh"]);
        assert_eq!(
            got,
            [
                "data:6",
                "data-end:the stream ended inside a frame (2 of 6 bytes)"
            ]
        );
        // And one that ends on a frame boundary, or at once, is clean.
        assert_eq!(read_through(|r, tx| read_raw(r, 6, tx), &[]), ["data-end:"]);
    }

    #[test]
    fn timestamp_lines_are_read_leniently() {
        let got = read_through(
            read_pts,
            &[
                b"# timecode format v2\n0.000\n",
                b"  20.5 \n\nabc\nNaN\ninf\n-inf\n",
                b"40",
            ],
        );
        assert_eq!(got, ["pts:0", "pts:20.5", "pts:40", "pts-end"]);
    }

    /// Wakes the thread `tid` out of a blocking read with a signal that has
    /// a handler installed without SA_RESTART, so its `read` fails with EINTR.
    fn interrupt_read(tid: libc::pid_t) {
        extern "C" fn nothing(_: libc::c_int) {}
        // SAFETY: a plain sigaction call with a handler that does nothing.
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = nothing as extern "C" fn(libc::c_int) as libc::sighandler_t;
            libc::sigemptyset(&mut sa.sa_mask);
            sa.sa_flags = 0;
            assert_eq!(libc::sigaction(libc::SIGUSR1, &sa, std::ptr::null_mut()), 0);
        }
        // Until it sleeps in `read` (state S), a signal would only run the handler.
        let stat = format!("/proc/self/task/{tid}/stat");
        let give_up = Instant::now() + Duration::from_secs(20);
        loop {
            let s = std::fs::read_to_string(&stat).unwrap_or_default();
            if s.rsplit(") ").next().is_some_and(|r| r.starts_with('S')) {
                break;
            }
            assert!(Instant::now() < give_up, "the reader never blocked");
            std::thread::sleep(ms(2));
        }
        // SAFETY: tgkill to a thread of this process.
        let r = unsafe {
            libc::syscall(
                libc::SYS_tgkill,
                std::process::id() as libc::pid_t,
                tid,
                libc::SIGUSR1,
            )
        };
        assert_eq!(r, 0);
        std::thread::sleep(ms(50));
    }

    /// `reader` against a pipe: interrupted once while it waits, then fed `data`.
    fn read_interrupted(
        reader: impl FnOnce(File, mpsc::SyncSender<Event>) + Send + 'static,
        data: &[u8],
    ) -> Vec<String> {
        use std::io::Write;
        let (r, w) = pipe().unwrap();
        let (tx, rx) = mpsc::sync_channel(QUEUE);
        let (tid_tx, tid_rx) = mpsc::channel();
        let t = std::thread::spawn(move || {
            // SAFETY: gettid has no preconditions.
            let _ = tid_tx.send(unsafe { libc::gettid() });
            reader(File::from(r), tx);
        });
        interrupt_read(tid_rx.recv().unwrap());
        let mut w = File::from(w);
        w.write_all(data).unwrap();
        drop(w);
        t.join().unwrap();
        rx.try_iter().map(|e| describe(&e)).collect()
    }

    #[test]
    fn an_interrupted_read_is_retried_not_reported() {
        let n = aus()[0].len();
        let two: Vec<u8> = aus()[..2].concat();
        assert_eq!(
            read_interrupted(read_h264, &two),
            [format!("data:{n}"), "data:7".into(), "data-end:".into()]
        );
        assert_eq!(
            read_interrupted(|r, tx| read_raw(r, 6, tx), b"abcdefghijkl"),
            ["data:6", "data:6", "data-end:"]
        );
    }

    #[test]
    fn the_board_program_is_what_the_path_lookup_finds() {
        let found = pick_program(on_path);
        match program() {
            Ok(p) => assert_eq!(p, found.unwrap()),
            Err(e) => assert_eq!(e.to_string(), found.unwrap_err().to_string()),
        }
    }

    #[test]
    fn the_pid_is_the_programs() {
        let _turn = turn();
        let f = Fake::new(
            "pid",
            "trap 'exit 0' INT\necho > trapped\nwhile :; do sleep 0.05; done",
        );
        let mut o = opts(h264());
        o.duration = Duration::from_secs(30);
        let mut rec = Recorder::start_with(f.program(), &o, TIMING_FAST).unwrap();
        let give_up = Instant::now() + Duration::from_secs(20);
        while f.read("pid").trim().is_empty() {
            assert!(Instant::now() < give_up, "the program never started");
            std::thread::sleep(ms(10));
        }
        assert_eq!(rec.pid().to_string(), f.read("pid").trim());
        assert!(rec.pid() > 1);
        rec.stop();
        rec.finish().unwrap();
    }

    #[test]
    fn an_error_carries_the_last_40_stderr_lines() {
        let _turn = turn();
        let f = Fake::new(
            "stderr",
            "i=1\nwhile [ $i -le 100 ]; do printf 'l-%03d\\n' $i >&2; i=$((i+1)); done\nexit 3",
        );
        let mut rec = Recorder::start_with(f.program(), &opts(h264()), TIMING_FAST).unwrap();
        assert_eq!(rec.by_ref().count(), 0);
        let err = rec.finish().unwrap_err().to_string();
        assert!(err.contains("l-100"), "{err}");
        assert!(err.contains("l-061"), "{err}");
        assert!(!err.contains("l-060"), "{err}");
        assert!(!err.contains("l-001"), "{err}");
    }

    /// `reader` on the write end of a pipe: its `read` fails with EBADF.
    fn read_fails(reader: impl FnOnce(File, mpsc::SyncSender<Event>) + Send + 'static) -> String {
        let (_r, w) = pipe().unwrap();
        let (tx, rx) = mpsc::sync_channel(QUEUE);
        std::thread::spawn(move || reader(File::from(w), tx));
        let ev = rx
            .recv_timeout(Duration::from_secs(20))
            .expect("a read error ends the reader, it is not retried");
        describe(&ev)
    }

    #[test]
    fn a_failing_read_ends_the_video_with_its_error() {
        let want = "data-end:Bad file descriptor (os error 9)";
        assert_eq!(read_fails(read_h264), want);
        assert_eq!(read_fails(|r, tx| read_raw(r, 6, tx)), want);
    }

    #[test]
    fn nal_types_come_from_the_byte_after_each_start_code() {
        let a = aus();
        assert_eq!(nal_types(&a[0]).collect::<Vec<_>>(), [7, 8, 5]);
        assert_eq!(nal_types(&a[4]).collect::<Vec<_>>(), [6, 1]);
        assert_eq!(nal_types(&[0, 0, 1]).count(), 0, "no header byte");
        assert_eq!(
            nal_types(&[0, 0, 1, 0x65, 0, 0, 1]).collect::<Vec<_>>(),
            [5]
        );
        assert_eq!(nal_types(&[]).count(), 0);
    }

    #[test]
    fn find_start_looks_from_the_given_index() {
        assert_eq!(find_start(&[], 0), None);
        assert_eq!(find_start(&[0, 1], 0), None);
        assert_eq!(find_start(&[0, 0, 1], 0), Some(0));
        assert_eq!(find_start(&[0, 0, 0, 1], 0), Some(1));
        assert_eq!(find_start(&[0, 0, 1, 0, 0, 1], 1), Some(3));
        assert_eq!(find_start(&[0, 0, 1], 1), None);
        assert_eq!(find_start(&[5, 0, 0, 1, 9], 2), None);
    }

    fn split_all(bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut s = AuSplitter::default();
        let mut out = s.push(bytes);
        out.extend(s.finish());
        out
    }

    #[test]
    fn the_stream_may_start_with_a_short_start_code_or_garbage() {
        let p1 = [0, 0, 0, 1, 0x41, 0x9a, 0x01];
        let p2 = [0, 0, 1, 0x41, 0x9a, 0x02];
        // A 3-byte start code at the very first byte.
        assert_eq!(
            split_all(&[&p2[..], &p1[..]].concat()),
            [p2.to_vec(), p1.to_vec()]
        );
        // Garbage that does not end in a zero, then a 3-byte start code.
        assert_eq!(
            split_all(&[&[0x12][..], &p2[..], &p1[..]].concat()),
            [p2.to_vec(), p1.to_vec()]
        );
        // Garbage, then a 4-byte start code: the zero in front belongs to it,
        // and the first NAL unit's type is read from the right byte.
        assert_eq!(
            split_all(&[&[0x12][..], &p1[..], &p1[..]].concat()),
            [p1.to_vec(), p1.to_vec()]
        );
        assert_eq!(
            split_all(&[&[0x12, 0x34][..], &p1[..], &p2[..]].concat()),
            [p1.to_vec(), p2.to_vec()]
        );
    }

    #[test]
    fn a_zero_header_byte_before_a_start_code_does_not_reach_into_the_start_code() {
        // 00 00 01 | 00 (a NAL unit of type 0) | 00 00 01 41 9a 01
        let bytes = [0, 0, 1, 0, 0, 0, 1, 0x41, 0x9a, 0x01];
        assert_eq!(split_all(&bytes), [bytes.to_vec()]);
        // A start code is not looked for in the header byte itself.
        let bytes = [0, 0, 1, 0, 0, 1, 0x41, 0x9a];
        assert_eq!(split_all(&bytes), Vec::<Vec<u8>>::new());
    }

    #[test]
    fn a_stream_ending_right_after_a_start_code_loses_only_that() {
        let mut s = AuSplitter::default();
        let mut out = s.push(&[0, 0, 1, 0x41, 0x9a, 0x01, 0, 0, 1]);
        out.extend(s.finish());
        assert_eq!(out, [vec![0, 0, 1, 0x41, 0x9a, 0x01]]);
    }
}
