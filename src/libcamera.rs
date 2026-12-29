//! Capture through libcamera's `rpicam-still` for the CSI camera modules
//! (Camera Module 2/3, HQ, ...). The ISP, auto-exposure, white balance and
//! autofocus all live in rpicam-apps; we only ask it for one JPEG.
//!
//! On a LicheeRV Nano (SOPHGO SG2002) there is no libcamera: `cvi-still`
//! (`lichee/cvi-still/`) drives the SoC's own ISP and takes the same
//! arguments and gives the same output as the subset of rpicam-still used
//! here, so everything below works with either program ([`set_still`]).

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};

/// One rpicam-still at a time. A second one started while the first holds
/// the camera fails ("pipeline handler in use"), and the first can then be
/// left retrying `unicam: Failed to start media pipeline: -22` forever.
static CAMERA: Mutex<()> = Mutex::new(());

/// How long rpicam-still may take beyond its settle time before it is
/// killed. A full-resolution capture and JPEG encode takes about 12 s on a
/// Zero W; a hung one never finishes and would hold the camera for good.
const HANG_LIMIT: Duration = Duration::from_secs(60);

/// `--csi-hang-limit-s`, in seconds; 0 leaves a hung rpicam-still running so
/// a debugger can be attached to it.
static HANG_LIMIT_S: AtomicU64 = AtomicU64::new(HANG_LIMIT.as_secs());

/// How many of rpicam-still's last stderr lines a hang puts in the log
/// (libcamera's own, at the level `LIBCAMERA_LOG_LEVELS` asks for).
const HANG_LOG_LINES: usize = 40;

/// How long a hung capture gets to exit after SIGTERM before SIGKILL.
/// cvi-still must stop its video pipeline itself: killed outright while
/// streaming, it leaves the SG2002's VI driver stuck until a reboot.
const TERM_GRACE: Duration = Duration::from_secs(3);

/// The still-capture program: `rpicam-still` or `cvi-still`.
static STILL: OnceLock<String> = OnceLock::new();

/// The program capturing stills (default `rpicam-still`).
pub fn still() -> &'static str {
    STILL.get().map_or("rpicam-still", String::as_str)
}

/// Chooses the still-capture program once, at start-up. `auto` takes
/// `rpicam-still` when it is installed, else `cvi-still` when it is; any
/// other value is the program (a name on `PATH` or a path) to run.
pub fn set_still(choice: &str) {
    let program = match choice {
        "auto" => ["rpicam-still", "cvi-still"]
            .into_iter()
            .find(|p| on_path(p))
            .unwrap_or("rpicam-still")
            .to_string(),
        other => other.to_string(),
    };
    let _ = STILL.set(program);
    // A tailvision that was killed mid-capture left its metadata file behind
    // (/tmp is a small RAM disk on the LicheeRV Nano).
    sweep_meta(&std::env::temp_dir(), std::process::id());
}

/// Prefix of the metadata files the still program writes for a capture:
/// `tailvision-meta-<pid>-<seq>.json` in the temp dir.
const META_PREFIX: &str = "tailvision-meta-";

/// Removes the metadata files in `dir` that another tailvision process
/// (an earlier, killed run) left; the files of `own_pid` belong to captures
/// that may be in flight and stay.
fn sweep_meta(dir: &Path, own_pid: u32) -> usize {
    let own = format!("{META_PREFIX}{own_pid}-");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with(META_PREFIX)
            && !name.starts_with(&own)
            && e.file_type().is_ok_and(|t| t.is_file())
            && std::fs::remove_file(e.path()).is_ok()
        {
            removed += 1;
        }
    }
    if removed > 0 {
        tracing::info!(removed, dir = %dir.display(), "removed stale still-capture metadata files");
    }
    removed
}

/// A capture's metadata file, removed when the capture ends however it ends
/// (success, failure, no JPEG, hang killed).
struct MetaFile(PathBuf);

impl Drop for MetaFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Whether `program` names an executable on `PATH`.
/// Whether `program` is an executable file somewhere on PATH.
pub fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            std::fs::metadata(dir.join(program)).is_ok_and(|m| {
                use std::os::unix::fs::PermissionsExt;
                m.is_file() && m.permissions().mode() & 0o111 != 0
            })
        })
    })
}

pub fn set_hang_limit(secs: u64) {
    HANG_LIMIT_S.store(secs, Ordering::Relaxed);
}

/// The hang limit, or `None` when hung runs are left alone.
fn hang_limit() -> Option<Duration> {
    match HANG_LIMIT_S.load(Ordering::Relaxed) {
        0 => None,
        s => Some(Duration::from_secs(s)),
    }
}

/// `settle` plus the hang limit, or `None` when hung runs are left alone.
fn hang_deadline(settle: Duration) -> Option<Duration> {
    hang_limit().map(|l| settle + l)
}

/// Makes the child get SIGTERM when the thread that started it dies, so a
/// tailvision killed outright (SIGKILL, OOM) does not leave the still program
/// running and holding the camera. SIGTERM, not SIGKILL: cvi-still must stop
/// its video pipeline itself (see [`TERM_GRACE`]). The signal follows the
/// spawning *thread*; [`run_camera`] waits on that thread until the child
/// exits, so it only fires when tailvision itself goes away.
pub(crate) fn die_with_parent(cmd: &mut Command) -> &mut Command {
    // SAFETY: getpid is async-signal-safe and runs before the fork.
    let parent = unsafe { libc::getpid() };
    die_with_parent_of(cmd, parent)
}

/// [`die_with_parent`] for a given expected parent pid (a seam for tests).
fn die_with_parent_of(cmd: &mut Command, parent: libc::pid_t) -> &mut Command {
    // SAFETY: the hook runs in the forked child before exec and only calls
    // async-signal-safe functions (prctl, getppid, signal, raise).
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(
                libc::PR_SET_PDEATHSIG,
                libc::SIGTERM as libc::c_ulong,
                0,
                0,
                0,
            ) != 0
            {
                return Err(std::io::Error::last_os_error());
            }
            // The parent died between fork and prctl: nobody will signal us.
            if libc::getppid() != parent {
                // The child still has tailvision's handlers (tokio handles
                // SIGTERM), which would swallow the signal and leave the
                // still program running orphaned: restore the default first.
                libc::signal(libc::SIGTERM, libc::SIG_DFL);
                libc::raise(libc::SIGTERM);
            }
            Ok(())
        })
    }
}

/// Asks `child` to exit (SIGTERM), then kills it if it is still there after
/// [`TERM_GRACE`], and reaps it.
fn stop_child(child: &mut std::process::Child, grace: Duration) {
    if let Ok(pid) = libc::pid_t::try_from(child.id()) {
        // SAFETY: kill(2) on our own child, which has not been reaped yet.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let asked = Instant::now();
        while asked.elapsed() < grace {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs `cmd` holding the camera, killing it after `limit` (never with `None`).
fn run_camera(cmd: &mut Command, limit: Option<Duration>) -> Result<Output> {
    run_camera_grace(cmd, limit, TERM_GRACE)
}

/// [`run_camera`] with the SIGTERM-to-SIGKILL grace period given (a seam for tests).
fn run_camera_grace(cmd: &mut Command, limit: Option<Duration>, grace: Duration) -> Result<Output> {
    let _camera = CAMERA.lock().unwrap_or_else(|e| e.into_inner());
    run_locked(cmd, limit, grace)
}

/// [`run_camera_grace`] for a caller that already holds [`CAMERA`].
fn run_locked(cmd: &mut Command, limit: Option<Duration>, grace: Duration) -> Result<Output> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = die_with_parent(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("run {program}"))?;
    let drain = |mut r: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = r.read_to_end(&mut buf);
            buf
        })
    };
    let stdout = drain(Box::new(child.stdout.take().expect("piped stdout")));
    let stderr = drain(Box::new(child.stderr.take().expect("piped stderr")));
    let started = Instant::now();
    // Without a limit, still say once that a run looks hung and which pid to attach to.
    let mut warned = false;
    let status = loop {
        if let Some(st) = child
            .try_wait()
            .with_context(|| format!("wait for {program}"))?
        {
            break st;
        }
        let elapsed = started.elapsed();
        if let Some(limit) = limit.filter(|l| elapsed >= *l) {
            stop_child(&mut child, grace);
            let err = stderr.join().unwrap_or_default();
            let err = String::from_utf8_lossy(&err);
            let lines: Vec<&str> = err.lines().collect();
            let tail = lines[lines.len().saturating_sub(HANG_LOG_LINES)..].join("\n");
            tracing::warn!(
                pid = child.id(),
                args = ?cmd.get_args().collect::<Vec<_>>(),
                stderr = %tail,
                program = %program,
                "still capture hung and was killed"
            );
            return Err(anyhow!(
                "{program} hung (no frame after {}s) and was killed; the camera is free again",
                limit.as_secs()
            ));
        }
        if limit.is_none() && !warned && elapsed >= HANG_LIMIT {
            tracing::warn!(
                pid = child.id(),
                program = %program,
                "still capture looks hung; left running (--csi-hang-limit-s 0)"
            );
            warned = true;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    Ok(Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Camera settings measured once and then held fixed, so every screenshot
/// comes out the same and the capture needs no settling time. Auto-exposure
/// and auto white balance misjudge a glowing panel in a dark room, and
/// autofocus hunts on low-contrast UIs; locking removes all three problems.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CameraLock {
    /// Lens position in dioptres (AF modules only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens_position: Option<f32>,
    /// Exposure time in microseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shutter_us: Option<u32>,
    /// Analogue gain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<f32>,
    /// White balance gains (red, blue).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub awb_gains: Option<(f32, f32)>,
}

impl CameraLock {
    pub fn is_empty(&self) -> bool {
        *self == CameraLock::default()
    }

    pub(crate) fn args(&self) -> Vec<String> {
        let mut a = Vec::new();
        if let Some(l) = self.lens_position {
            a.extend([
                "--autofocus-mode".into(),
                "manual".into(),
                "--lens-position".into(),
                format!("{l:.2}"),
            ]);
        }
        if let Some(s) = self.shutter_us {
            a.extend(["--shutter".into(), s.to_string()]);
        }
        if let Some(g) = self.gain {
            a.extend(["--gain".into(), format!("{g:.3}")]);
        }
        if let Some((r, b)) = self.awb_gains {
            a.extend(["--awbgains".into(), format!("{r:.3},{b:.3}")]);
        }
        a
    }
}

impl std::fmt::Display for CameraLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts = Vec::new();
        if let Some(l) = self.lens_position {
            parts.push(format!("lens {l:.2} dpt"));
        }
        if let Some(s) = self.shutter_us {
            parts.push(format!("shutter {:.1} ms", s as f32 / 1000.0));
        }
        if let Some(g) = self.gain {
            parts.push(format!("gain {g:.2}"));
        }
        if let Some((r, b)) = self.awb_gains {
            parts.push(format!("awb r{r:.2} b{b:.2}"));
        }
        if parts.is_empty() {
            f.write_str("auto")
        } else {
            f.write_str(&parts.join(", "))
        }
    }
}

#[derive(Debug, Clone)]
pub struct CsiRequest {
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Preview time before the capture, so AE/AWB (and AF) settle.
    pub settle: Duration,
    pub quality: u8,
    /// Ask for an autofocus cycle before the capture (Camera Module 3 and other AF modules only).
    pub autofocus: bool,
    /// Fixed camera settings; when set, no settling is needed and `autofocus` is ignored.
    pub lock: Option<CameraLock>,
    /// Extra arguments appended verbatim (e.g. `--hflip`, `--shutter 20000`).
    pub extra_args: Vec<String>,
}

/// What libcamera found, when rpicam-apps is installed and reports a camera.
#[derive(Debug, Clone)]
pub struct CameraInfo {
    /// First line of `--list-cameras`, e.g. "0 : imx219 [3280x2464 ...] (/base/soc/i2c0mux/i2c@1/imx219@10)".
    pub model: String,
    /// Sensors with a focus motor that libcamera drives.
    pub autofocus: bool,
}

/// Runs `--list-cameras` once (a full sensor power-up on cvi-still) and
/// seeds [`describe`]'s cache with what it printed.
pub fn probe() -> Option<CameraInfo> {
    let out = run_camera(
        Command::new(still()).arg("--list-cameras"),
        hang_deadline(Duration::ZERO),
    );
    *DESCRIBED.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((Instant::now(), describe_text(still(), &out)));
    let out = out.ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() || text.contains("No cameras available") {
        return None;
    }
    let model = text
        .lines()
        .find(|l| l.trim_start().starts_with("0 :"))?
        .trim()
        .to_string();
    let lower = model.to_ascii_lowercase();
    let autofocus = ["imx708", "arducam", "64mp", "16mp", "imx519"]
        .iter()
        .any(|m| lower.contains(m));
    Some(CameraInfo { model, autofocus })
}

/// How long [`describe`] keeps the camera list before asking again. Every
/// `--list-cameras` of cvi-still is a full system init and sensor
/// power-reset (about 1 s), and the setup page asks every 3 s.
const DESCRIBE_TTL: Duration = Duration::from_secs(300);

/// [`describe`]'s last answer and when it was read; [`probe`] seeds it.
static DESCRIBED: Mutex<Option<(Instant, String)>> = Mutex::new(None);

/// Describes the cameras libcamera sees, for the setup page and logs.
/// Blocking, but never waits for the camera: it answers from a cache that
/// is refreshed at most every [`DESCRIBE_TTL`], and only while no capture
/// runs. Call it from a blocking thread (`spawn_blocking`).
pub fn describe() -> String {
    describe_cached(&CAMERA, &DESCRIBED, still(), DESCRIBE_TTL)
}

/// Holds the camera as a capture would: a recording holds it for its whole
/// run, and tests of callers that must not wait on it hold it too.
pub(crate) fn hold_camera() -> std::sync::MutexGuard<'static, ()> {
    CAMERA.lock().unwrap_or_else(|e| e.into_inner())
}

/// Time a long-running camera program (a recording) gets for start-up
/// (sensor power-up, ISP and encoder init) beyond its own run time.
const STREAM_STARTUP: Duration = Duration::from_secs(10);

/// Further margin before a long-running camera program counts as hung.
const STREAM_HANG_MARGIN: Duration = Duration::from_secs(15);

/// How much of a long-running program's stderr is kept (the end of it).
const STREAM_STDERR_KEEP: usize = 32 * 1024;

/// When a recording that should run for `run` is stopped as hung: `run`
/// plus start-up plus a margin, or `None` with `--csi-hang-limit-s 0`.
pub(crate) fn stream_limit(run: Duration) -> Option<Duration> {
    hang_limit().map(|_| run + STREAM_STARTUP + STREAM_HANG_MARGIN)
}

/// The SIGTERM-to-SIGKILL grace of every camera program.
pub(crate) fn term_grace() -> Duration {
    TERM_GRACE
}

/// How a long-running camera program ended.
#[derive(Debug)]
pub(crate) struct StreamEnd {
    /// Its exit status (None if it could not be read).
    pub status: Option<std::process::ExitStatus>,
    /// The end of its stderr.
    pub stderr: String,
    /// It was still running at the limit and was stopped (SIGTERM, then
    /// SIGKILL after the grace).
    pub timed_out: bool,
}

/// Runs a long-running camera program (a recording) holding the camera for
/// its whole run, so stills and [`describe`] do not collide with it.
/// `read` gets the program's stdout on the calling thread (which stays
/// alive, so [`die_with_parent`] keeps working) and returns when the stream
/// ends; when it fails the program is stopped at once. At `limit` (never
/// with `None`) the program gets SIGTERM, and SIGKILL after `grace`; `read`
/// then sees the end of the stream.
pub(crate) fn stream_camera<T>(
    cmd: &mut Command,
    limit: Option<Duration>,
    grace: Duration,
    read: impl FnOnce(&mut dyn Read) -> Result<T>,
) -> Result<(Result<T>, StreamEnd)> {
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::{self, RecvTimeoutError};

    let _camera = CAMERA.lock().unwrap_or_else(|e| e.into_inner());
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = die_with_parent(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("run {program}"))?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut err_pipe = child.stderr.take().expect("piped stderr");
    let stderr = std::thread::spawn(move || {
        let mut keep = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n) = err_pipe.read(&mut buf) {
            if n == 0 {
                break;
            }
            keep.extend_from_slice(&buf[..n]);
            if keep.len() > 2 * STREAM_STDERR_KEEP {
                keep.drain(..keep.len() - STREAM_STDERR_KEEP);
            }
        }
        keep
    });
    // The watchdog only signals: the child is reaped on this thread, after
    // the watchdog is joined, so its pid cannot be reused under it.
    let timed_out = std::sync::Arc::new(AtomicBool::new(false));
    let (cancel, cancelled) = mpsc::channel::<()>();
    let dog = limit
        .zip(libc::pid_t::try_from(child.id()).ok())
        .map(|(limit, pid)| {
            let timed_out = timed_out.clone();
            std::thread::spawn(move || {
                if !matches!(
                    cancelled.recv_timeout(limit),
                    Err(RecvTimeoutError::Timeout)
                ) {
                    return;
                }
                timed_out.store(true, Ordering::Relaxed);
                // SAFETY: kill(2) on our own child, which is not reaped before
                // this thread is joined.
                unsafe { libc::kill(pid, libc::SIGTERM) };
                if matches!(
                    cancelled.recv_timeout(grace),
                    Err(RecvTimeoutError::Timeout)
                ) {
                    // SAFETY: as above.
                    unsafe { libc::kill(pid, libc::SIGKILL) };
                }
            })
        });
    let value = read(&mut stdout);
    drop(stdout);
    let _ = cancel.send(());
    if let Some(dog) = dog {
        let _ = dog.join();
    }
    if value.is_err() {
        stop_child(&mut child, grace);
    } else {
        // The stream ended: the program normally exits with it.
        let ended = Instant::now();
        while ended.elapsed() < grace && matches!(child.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(20));
        }
        if matches!(child.try_wait(), Ok(None)) {
            stop_child(&mut child, grace);
        }
    }
    let status = child.wait().ok();
    let stderr = String::from_utf8_lossy(&stderr.join().unwrap_or_default()).into_owned();
    let timed_out = timed_out.load(Ordering::Relaxed);
    if timed_out {
        let lines: Vec<&str> = stderr.lines().collect();
        tracing::warn!(
            pid = child.id(),
            program = %program,
            stderr = %lines[lines.len().saturating_sub(HANG_LOG_LINES)..].join("\n"),
            "recording ran past its limit and was stopped"
        );
    }
    Ok((
        value,
        StreamEnd {
            status,
            stderr,
            timed_out,
        },
    ))
}

/// What [`describe`] reports for a `--list-cameras` run.
fn describe_text(program: &str, out: &Result<Output>) -> String {
    match out {
        Ok(out) => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        Err(e) => format!("{program} not available: {e:#}"),
    }
}

/// [`describe`] with the camera mutex, its cache, program and time-to-live
/// given (a seam for tests: they pass their own `camera`, so a capture other
/// tests run on [`CAMERA`] at the same time cannot make them see "busy").
fn describe_cached(
    camera: &Mutex<()>,
    cache: &Mutex<Option<(Instant, String)>>,
    program: &str,
    ttl: Duration,
) -> String {
    let cached = cache.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some((at, text)) = &cached
        && at.elapsed() < ttl
    {
        return text.clone();
    }
    // A capture holds the camera: never queue behind it, and never
    // power-cycle the sensor between captures.
    let camera = match camera.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            return cached.map_or_else(
                || format!("{program} busy capturing; camera list not read yet"),
                |(_, text)| text,
            );
        }
    };
    let out = run_locked(
        Command::new(program).arg("--list-cameras"),
        hang_deadline(Duration::ZERO),
        TERM_GRACE,
    );
    drop(camera);
    let text = describe_text(program, &out);
    *cache.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), text.clone()));
    text
}

/// The part of the sensor's pixel array a frame shows, as libcamera reports
/// it (`ScalerCrop`). Small output sizes can come from a cropped sensor mode:
/// on the IMX708, 1536x864 shows only the middle 3072x1728.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScalerCrop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl ScalerCrop {
    /// Parses rpicam-still's `"(768, 432)/3072x1728"`.
    fn parse(s: &str) -> Option<Self> {
        let (pos, size) = s.trim().split_once('/')?;
        let (x, y) = pos
            .trim()
            .strip_prefix('(')?
            .strip_suffix(')')?
            .split_once(',')?;
        let (w, h) = size.trim().split_once('x')?;
        Some(Self {
            x: x.trim().parse().ok()?,
            y: y.trim().parse().ok()?,
            width: w.trim().parse().ok()?,
            height: h.trim().parse().ok()?,
        })
        .filter(|c| c.width > 0 && c.height > 0)
    }
}

/// One frame from rpicam-still.
pub struct Frame {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// The settings the camera used, from its metadata.
    pub lock: Option<CameraLock>,
    pub crop: Option<ScalerCrop>,
}

/// Grabs one JPEG.
pub fn take_jpeg(req: &CsiRequest) -> Result<Frame> {
    capture(req)
}

/// Grabs one JPEG with everything on automatic (and an autofocus cycle when
/// the module has one) and returns the settings the camera converged on, so
/// they can be locked for all later captures.
pub fn calibrate(req: &CsiRequest) -> Result<(CameraLock, Frame)> {
    let auto = CsiRequest {
        lock: None,
        settle: req.settle.max(Duration::from_millis(1500)),
        ..req.clone()
    };
    let frame = capture(&auto)?;
    let lock = frame
        .lock
        .clone()
        .ok_or_else(|| anyhow!("{} produced no metadata", still()))?;
    Ok((lock, frame))
}

fn capture(req: &CsiRequest) -> Result<Frame> {
    capture_with(
        still(),
        &std::env::temp_dir(),
        req,
        hang_limit(),
        TERM_GRACE,
    )
}

/// [`capture`] with the program, the metadata directory, the hang limit
/// (beyond the settle time) and the SIGTERM grace given (a seam for tests).
fn capture_with(
    program: &str,
    meta_dir: &Path,
    req: &CsiRequest,
    hang: Option<Duration>,
    grace: Duration,
) -> Result<Frame> {
    let mut cmd = Command::new(program);
    cmd.args(["--nopreview", "--encoding", "jpg", "--output", "-"]);
    // Locked settings need no convergence time; a short run still lets the
    // sensor deliver a clean frame.
    let settle = if req.lock.as_ref().is_some_and(|l| !l.is_empty()) {
        Duration::from_millis(300)
    } else {
        req.settle
    };
    cmd.args(["--timeout", &settle.as_millis().max(1).to_string()]);
    cmd.args(["--quality", &req.quality.clamp(1, 100).to_string()]);
    if let (Some(w), Some(h)) = (req.width, req.height) {
        cmd.args(["--width", &w.to_string(), "--height", &h.to_string()]);
    }
    match &req.lock {
        Some(l) if !l.is_empty() => {
            cmd.args(l.args());
        }
        _ => {
            if req.autofocus {
                cmd.args(["--autofocus-on-capture"]);
            }
        }
    }
    // Always: the crop tells which part of the sensor the frame shows.
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let meta = MetaFile(meta_dir.join(format!("{META_PREFIX}{}-{seq}.json", std::process::id())));
    cmd.arg("--metadata")
        .arg(meta.0.as_os_str())
        .args(["--metadata-format", "json"]);
    cmd.args(&req.extra_args);
    let out = run_camera_grace(&mut cmd, hang.map(|l| settle + l), grace)?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim();
        return Err(anyhow!("{program} failed: {last}"));
    }
    let jpeg = out.stdout;
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Err(anyhow!("{program} produced no JPEG ({} bytes)", jpeg.len()));
    }
    let (w, h) = jpeg_size(&jpeg).unwrap_or((req.width.unwrap_or(0), req.height.unwrap_or(0)));
    let text = std::fs::read_to_string(&meta.0).ok();
    drop(meta);
    let (lock, crop) = text
        .as_deref()
        .and_then(parse_metadata)
        .map_or((None, None), |(l, c)| (Some(l), c));
    Ok(Frame {
        jpeg,
        width: w,
        height: h,
        lock,
        crop,
    })
}

/// Pulls the converged settings and the sensor crop out of rpicam-still's
/// JSON metadata.
fn parse_metadata(text: &str) -> Option<(CameraLock, Option<ScalerCrop>)> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let crop = v
        .get("ScalerCrop")
        .and_then(|x| x.as_str())
        .and_then(ScalerCrop::parse);
    // f64 -> f32 can overflow to inf, so every converted value is checked.
    let finite = |x: f64| Some(x as f32).filter(|f| f.is_finite());
    let num = |k: &str| v.get(k).and_then(|x| x.as_f64());
    let awb = v
        .get("ColourGains")
        .and_then(|x| x.as_array())
        .and_then(|a| Some((finite(a.first()?.as_f64()?)?, finite(a.get(1)?.as_f64()?)?)));
    let lock = CameraLock {
        lens_position: num("LensPosition").and_then(finite),
        shutter_us: num("ExposureTime")
            .map(f64::round)
            .filter(|x| (0.0..=f64::from(u32::MAX)).contains(x))
            .map(|x| x as u32),
        gain: num("AnalogueGain").and_then(finite),
        awb_gains: awb,
    };
    Some((lock, crop))
}

/// Reads the frame size from the SOF marker without decoding.
fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    while i + 9 < jpeg.len() {
        if jpeg[i] != 0xFF {
            return None;
        }
        let marker = jpeg[i + 1];
        match marker {
            0xFF => {
                i += 1;
                continue;
            }
            0xD8 | 0x01 | 0xD0..=0xD7 => {
                i += 2;
                continue;
            }
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                let h = u16::from_be_bytes([jpeg[i + 5], jpeg[i + 6]]) as u32;
                let w = u16::from_be_bytes([jpeg[i + 7], jpeg[i + 8]]) as u32;
                return Some((w, h));
            }
            _ => {
                let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
                i += 2 + len;
            }
        }
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn parses_metadata_and_builds_args() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (lock, crop) = parse_metadata(
            r#"{"ExposureTime": 19988, "AnalogueGain": 2.5, "ColourGains": [1.81, 1.62], "LensPosition": 4.75, "ColourTemperature": 4800, "ScalerCrop": "(768, 432)/3072x1728"}"#,
        )
        .unwrap();
        assert_eq!(
            crop,
            Some(ScalerCrop {
                x: 768,
                y: 432,
                width: 3072,
                height: 1728
            })
        );
        assert_eq!(ScalerCrop::parse("garbage"), None);
        assert_eq!(lock.shutter_us, Some(19988));
        assert_eq!(lock.lens_position, Some(4.75));
        assert_eq!(lock.awb_gains, Some((1.81, 1.62)));
        let args = lock.args();
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--shutter" && w[1] == "19988")
        );
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--awbgains" && w[1] == "1.810,1.620")
        );
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--lens-position" && w[1] == "4.75")
        );
        assert_eq!(
            lock.to_string(),
            "lens 4.75 dpt, shutter 20.0 ms, gain 2.50, awb r1.81 b1.62"
        );
        assert!(CameraLock::default().is_empty());
        assert!(parse_metadata("not json").is_none());
    }

    #[test]
    fn metadata_drops_non_finite_and_out_of_range() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        for big in ["1e300", "-1e300"] {
            let text = format!(
                r#"{{"LensPosition": {big}, "AnalogueGain": {big}, "ExposureTime": {big}, "ColourGains": [{big}, 1.0]}}"#
            );
            let (lock, _) = parse_metadata(&text).unwrap();
            assert_eq!(lock.lens_position, None);
            assert_eq!(lock.gain, None);
            assert_eq!(lock.shutter_us, None);
            assert_eq!(lock.awb_gains, None);
        }
        let (lock, _) =
            parse_metadata(r#"{"ExposureTime": -5, "ColourGains": [1.0, 1e300]}"#).unwrap();
        assert_eq!(lock.shutter_us, None);
        assert_eq!(lock.awb_gains, None);
        assert!(parse_metadata("").is_none());
        assert!(parse_metadata("{\"LensPosition\": ").is_none());
    }

    #[test]
    fn jpeg_size_edge_cases_terminate() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(jpeg_size(&[]), None);
        // SOF marker cut off before its size fields.
        assert_eq!(
            jpeg_size(&[0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00]),
            None
        );
        let mut fill = vec![0xFF, 0xD8];
        fill.extend(std::iter::repeat_n(0xFF, 4096));
        assert_eq!(jpeg_size(&fill), None);
    }

    #[test]
    fn reads_sof_size() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 80)
            .encode(&[0u8; 12 * 8 * 3], 12, 8, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        assert_eq!(jpeg_size(&jpeg), Some((12, 8)));
        assert_eq!(jpeg_size(&[0xFF, 0xD8, 0xFF]), None);
    }

    use std::path::{Path, PathBuf};

    /// A fake still program: a /bin/sh script in a fresh temp dir.
    struct Fake {
        dir: PathBuf,
        script: PathBuf,
    }

    impl Fake {
        fn new(name: &str, body: &str) -> Self {
            use std::os::unix::fs::PermissionsExt;
            let dir =
                std::env::temp_dir().join(format!("tv-fake-still-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let script = dir.join("still.sh");
            std::fs::write(
                &script,
                format!(
                    "#!/bin/sh\n[ \"$1\" = __probe ] && exit 0\ncd '{}'\n{body}\n",
                    dir.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            // Another test thread may fork while the script is still open for
            // writing, and its child keeps the descriptor until it execs:
            // executing the script meanwhile fails with ETXTBSY. Wait it out
            // once with a no-op probe, so the code under test never sees it.
            for _ in 0..500 {
                match std::process::Command::new(&script).arg("__probe").status() {
                    Ok(_) => break,
                    Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => {
                        std::thread::sleep(std::time::Duration::from_millis(10))
                    }
                    Err(e) => panic!("probe fake still: {e}"),
                }
            }
            Self { dir, script }
        }

        fn cmd(&self) -> Command {
            Command::new(&self.script)
        }

        fn read(&self, f: &str) -> String {
            std::fs::read_to_string(self.dir.join(f)).unwrap_or_default()
        }

        fn pid(&self) -> i32 {
            self.read("pid")
                .trim()
                .parse()
                .expect("script wrote its pid")
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// No process with `pid` exists any more: not running, not a zombie.
    fn gone(pid: i32) -> bool {
        !Path::new(&format!("/proc/{pid}")).exists()
    }

    /// Tests time runs that all queue on the global camera lock, so they take
    /// turns: a test's clock must not include another test's run.
    pub(crate) static TURN: Mutex<()> = Mutex::new(());

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn fake_success_returns_jpeg_and_metadata() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = Fake::new(
            "ok",
            r#"printf '\377\330\377\331' ; echo '{"ExposureTime": 1000}' > meta.json
echo "libcamera noise" >&2"#,
        );
        let out = run_camera_grace(&mut f.cmd(), Some(Duration::from_secs(5)), ms(200)).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, [0xFF, 0xD8, 0xFF, 0xD9]);
        assert_eq!(
            String::from_utf8_lossy(&out.stderr).trim(),
            "libcamera noise"
        );
        let (lock, _) = parse_metadata(&f.read("meta.json")).unwrap();
        assert_eq!(lock.shutter_us, Some(1000));
    }

    #[test]
    fn fake_failure_keeps_stderr_and_status() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = Fake::new("fail", "echo 'ERROR: no camera' >&2; exit 3");
        let out = run_camera_grace(&mut f.cmd(), Some(Duration::from_secs(5)), ms(200)).unwrap();
        assert_eq!(out.status.code(), Some(3));
        assert_eq!(
            String::from_utf8_lossy(&out.stderr).trim(),
            "ERROR: no camera"
        );
        assert!(out.stdout.is_empty());
    }

    #[test]
    fn fake_empty_output_exits_zero_with_nothing() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = Fake::new("empty", "exit 0");
        let out = run_camera_grace(&mut f.cmd(), Some(Duration::from_secs(5)), ms(200)).unwrap();
        assert!(out.status.success());
        assert!(out.stdout.is_empty() && out.stderr.is_empty());
    }

    #[test]
    fn missing_program_is_an_error_not_a_hang() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = Command::new("/nonexistent/tv-still");
        assert!(run_camera_grace(&mut cmd, Some(Duration::from_secs(1)), ms(100)).is_err());
    }

    #[test]
    fn lots_of_stderr_and_stdout_do_not_deadlock() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        // Far beyond the 64 KiB pipe buffer, on both pipes, with stderr first.
        let f = Fake::new(
            "flood",
            "head -c 4000000 /dev/zero >&2; head -c 4000000 /dev/zero; echo done >&2",
        );
        let t = Instant::now();
        let out = run_camera_grace(&mut f.cmd(), Some(Duration::from_secs(10)), ms(200)).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout.len(), 4_000_000);
        assert!(out.stderr.len() > 4_000_000);
        assert!(t.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn hang_that_exits_on_sigterm_is_stopped_without_sigkill() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = Fake::new(
            "term",
            "echo $$ > pid\ntrap 'echo TERM >> events; exit 0' TERM\necho starting >&2\nwhile :; do sleep 0.05; done",
        );
        let t = Instant::now();
        let grace = Duration::from_secs(3);
        let err = run_camera_grace(&mut f.cmd(), Some(ms(400)), grace).unwrap_err();
        let took = t.elapsed();
        assert!(err.to_string().contains("hung"), "{err}");
        assert!(took >= ms(400), "{took:?}");
        assert!(
            took < ms(400) + grace,
            "SIGTERM must end it early: {took:?}"
        );
        assert_eq!(f.read("events").trim(), "TERM");
        assert!(gone(f.pid()), "child left behind");
    }

    #[test]
    fn hang_that_ignores_sigterm_gets_sigkill_after_the_grace() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = Fake::new(
            "kill",
            "echo $$ > pid\ntrap 'echo TERM >> events' TERM\nwhile :; do sleep 0.05; done",
        );
        let (limit, grace) = (ms(300), ms(900));
        let t = Instant::now();
        let err = run_camera_grace(&mut f.cmd(), Some(limit), grace).unwrap_err();
        let took = t.elapsed();
        assert!(err.to_string().contains("killed"), "{err}");
        // SIGTERM at `limit` (it was delivered), SIGKILL only after the grace.
        assert!(took >= limit + grace, "killed too early: {took:?}");
        assert!(took < limit + grace + Duration::from_secs(2), "{took:?}");
        assert!(f.read("events").starts_with("TERM"), "SIGTERM came first");
        assert!(gone(f.pid()), "child left behind or zombie");
    }

    #[test]
    fn hang_ignoring_sigterm_with_empty_trap_is_killed() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = Fake::new(
            "trap",
            "echo $$ > pid\ntrap '' TERM\nwhile :; do sleep 0.05; done",
        );
        let err = run_camera_grace(&mut f.cmd(), Some(ms(200)), ms(500)).unwrap_err();
        assert!(err.to_string().contains("killed"), "{err}");
        assert!(gone(f.pid()));
    }

    #[test]
    fn hung_chatty_run_returns_promptly_and_leaves_nothing() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = Fake::new(
            "chatty",
            "echo $$ > pid\ntrap 'exit 0' TERM\nwhile :; do echo spam >&2; sleep 0.05; done",
        );
        let t = Instant::now();
        assert!(run_camera_grace(&mut f.cmd(), Some(ms(300)), ms(500)).is_err());
        assert!(t.elapsed() < Duration::from_secs(3));
        assert!(gone(f.pid()));
    }

    #[test]
    fn camera_runs_are_serialized() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = Fake::new(
            "serial",
            "echo start >> log\nsleep 0.3\necho end >> log\nprintf x",
        );
        let ths: Vec<_> = (0..3)
            .map(|_| {
                let mut cmd = f.cmd();
                std::thread::spawn(move || {
                    run_camera_grace(&mut cmd, Some(Duration::from_secs(10)), ms(200)).unwrap()
                })
            })
            .collect();
        for t in ths {
            assert!(t.join().unwrap().status.success());
        }
        let log = f.read("log");
        assert_eq!(
            log.lines().collect::<Vec<_>>(),
            ["start", "end", "start", "end", "start", "end"],
            "runs overlapped"
        );
    }

    #[test]
    fn a_killed_run_frees_the_camera_for_the_next_one() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let hang = Fake::new(
            "h",
            "echo $$ > pid\ntrap '' TERM\nwhile :; do sleep 0.05; done",
        );
        let ok = Fake::new("o", "printf ok");
        assert!(run_camera_grace(&mut hang.cmd(), Some(ms(200)), ms(300)).is_err());
        let out = run_camera_grace(&mut ok.cmd(), Some(Duration::from_secs(5)), ms(300)).unwrap();
        assert_eq!(out.stdout, b"ok");
    }

    // ------------------------------------------------ describe() cache

    fn list_cameras_fake(name: &str) -> Fake {
        Fake::new(
            name,
            "echo run >> runs\necho 'Available cameras'\necho '0 : gc4653 [2560x1440]'",
        )
    }

    #[test]
    fn describe_twice_within_the_ttl_runs_the_program_once() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = list_cameras_fake("desc");
        let cache = Mutex::new(None);
        let prog = f.script.to_str().unwrap();
        let a = describe_cached(&Mutex::new(()), &cache, prog, Duration::from_secs(60));
        let b = describe_cached(&Mutex::new(()), &cache, prog, Duration::from_secs(60));
        assert_eq!(a, "Available cameras\n0 : gc4653 [2560x1440]");
        assert_eq!(a, b);
        assert_eq!(f.read("runs").lines().count(), 1, "probed twice");
        // after the TTL it asks again
        let c = describe_cached(&Mutex::new(()), &cache, prog, Duration::ZERO);
        assert_eq!(c, a);
        assert_eq!(f.read("runs").lines().count(), 2);
    }

    #[test]
    fn describe_never_waits_for_a_capture() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = list_cameras_fake("busy");
        let prog = f.script.to_str().unwrap().to_string();
        let stale = std::sync::Arc::new(Mutex::new(Some((
            Instant::now(),
            "cached list".to_string(),
        ))));
        let empty = std::sync::Arc::new(Mutex::new(None));
        let camera_mutex = std::sync::Arc::new(Mutex::new(()));
        // The "capture" holds the camera until both answers are in: there
        // is no wall-clock bound to miss on a loaded machine. A describe
        // that queued behind the capture could only answer after the
        // release, so it would never answer while the camera is held.
        let camera = camera_mutex.lock().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let asker = {
            let (camera_mutex, stale, empty, prog) = (
                camera_mutex.clone(),
                stale.clone(),
                empty.clone(),
                prog.clone(),
            );
            std::thread::spawn(move || {
                // stale (TTL 0) but the camera is busy: the cached text, no run
                let a = describe_cached(&camera_mutex, &stale, &prog, Duration::ZERO);
                // nothing cached yet: says so instead of waiting
                let b = describe_cached(&camera_mutex, &empty, &prog, Duration::ZERO);
                let _ = tx.send((a, b));
            })
        };
        // Generous: only a describe that is blocked on the held camera
        // takes this long; the release below then lets the thread finish.
        let answers = rx.recv_timeout(Duration::from_secs(60));
        drop(camera);
        asker.join().unwrap();
        let (a, b) = answers.expect("describe waited for the camera held by a capture");
        assert_eq!(a, "cached list");
        assert!(b.contains("busy"), "{b}");
        assert_eq!(
            f.read("runs"),
            "",
            "ran the program while the camera was busy"
        );
        // free again: the stale entry is refreshed
        assert!(describe_cached(&camera_mutex, &stale, &prog, Duration::ZERO).contains("gc4653"));
        assert_eq!(f.read("runs").lines().count(), 1);
    }

    #[test]
    fn describe_reports_a_missing_program() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let cache = Mutex::new(None);
        let text = describe_cached(
            &Mutex::new(()),
            &cache,
            "/nonexistent/tv-still",
            Duration::from_secs(60),
        );
        assert!(
            text.starts_with("/nonexistent/tv-still not available"),
            "{text}"
        );
    }

    // ------------------------------------------------ metadata files

    /// The metadata files left in `dir`.
    fn meta_files(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(META_PREFIX))
            .collect()
    }

    /// Writes `$META` into the file after `--metadata`, then runs `rest`.
    fn meta_fake(name: &str, meta: &str, rest: &str) -> Fake {
        Fake::new(
            name,
            &format!(
                "while [ $# -gt 0 ]; do\n  if [ \"$1\" = --metadata ]; then shift; echo '{meta}' > \"$1\"; echo \"$1\" > metapath; fi\n  shift\ndone\n{rest}"
            ),
        )
    }

    fn req() -> CsiRequest {
        CsiRequest {
            width: None,
            height: None,
            settle: ms(1),
            quality: 90,
            autofocus: false,
            lock: None,
            extra_args: vec![],
        }
    }

    #[test]
    fn capture_success_reads_and_removes_the_metadata() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = meta_fake(
            "metaok",
            r#"{"ExposureTime": 1000, "ScalerCrop": "(0, 0)/640x480"}"#,
            r"printf '\377\330\377\331'",
        );
        let frame = capture_with(
            f.script.to_str().unwrap(),
            &f.dir,
            &req(),
            Some(Duration::from_secs(5)),
            ms(200),
        )
        .unwrap();
        assert_eq!(frame.lock.unwrap().shutter_us, Some(1000));
        assert_eq!(frame.crop.unwrap().width, 640);
        assert!(
            f.read("metapath").contains(META_PREFIX),
            "fake saw --metadata"
        );
        assert_eq!(meta_files(&f.dir), Vec::<String>::new());
    }

    #[test]
    fn failing_capture_leaves_no_metadata_file() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = meta_fake("metafail", "{}", "echo 'ERROR: sensor' >&2\nexit 1");
        let err = capture_with(
            f.script.to_str().unwrap(),
            &f.dir,
            &req(),
            Some(Duration::from_secs(5)),
            ms(200),
        )
        .err()
        .unwrap();
        assert!(err.to_string().contains("failed: ERROR: sensor"), "{err}");
        assert!(
            f.read("metapath").contains(META_PREFIX),
            "fake wrote the file"
        );
        assert_eq!(meta_files(&f.dir), Vec::<String>::new());
    }

    #[test]
    fn capture_without_jpeg_leaves_no_metadata_file() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = meta_fake("metanojpeg", "{}", "printf 'not a jpeg'");
        let err = capture_with(
            f.script.to_str().unwrap(),
            &f.dir,
            &req(),
            Some(Duration::from_secs(5)),
            ms(200),
        )
        .err()
        .unwrap();
        assert!(err.to_string().contains("no JPEG"), "{err}");
        assert!(f.read("metapath").contains(META_PREFIX));
        assert_eq!(meta_files(&f.dir), Vec::<String>::new());
    }

    #[test]
    fn hung_capture_leaves_no_metadata_file() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = meta_fake(
            "metahang",
            "{}",
            "echo $$ > pid\ntrap 'exit 0' TERM\nwhile :; do sleep 0.05; done",
        );
        let err = capture_with(
            f.script.to_str().unwrap(),
            &f.dir,
            &req(),
            Some(ms(300)),
            ms(500),
        )
        .err()
        .unwrap();
        assert!(err.to_string().contains("hung"), "{err}");
        assert!(gone(f.pid()));
        assert_eq!(meta_files(&f.dir), Vec::<String>::new());
    }

    /// A capture whose fake program prints `jpeg` (a printf format) as its
    /// stdout; `Ok` length or the error text.
    fn capture_printing(name: &str, jpeg: &str) -> std::result::Result<usize, String> {
        let f = meta_fake(name, "{}", &format!("printf '{jpeg}'"));
        capture_with(
            f.script.to_str().unwrap(),
            &f.dir,
            &req(),
            Some(Duration::from_secs(5)),
            ms(200),
        )
        .map(|frame| frame.jpeg.len())
        .map_err(|e| e.to_string())
    }

    #[test]
    fn jpeg_guard_takes_any_soi_of_four_bytes_or_more_and_nothing_else() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        // Longer than the 4-byte minimum: still a JPEG.
        assert_eq!(capture_printing("jpeg5", r"\377\330\377\331\0"), Ok(5));
        // An SOI alone is too short to be a frame.
        let err = capture_printing("jpeg2", r"\377\330").unwrap_err();
        assert!(err.contains("no JPEG (2 bytes)"), "{err}");
        // Four bytes whose second byte is D8 but with no FF before it.
        let err = capture_printing("jpeg00d8", r"\0\330\1\2").unwrap_err();
        assert!(err.contains("no JPEG (4 bytes)"), "{err}");
        // FF first but no D8 after it.
        let err = capture_printing("jpegff00", r"\377\0\1\2").unwrap_err();
        assert!(err.contains("no JPEG (4 bytes)"), "{err}");
    }

    /// A fake still program that writes its arguments to `args` and prints
    /// a minimal JPEG.
    fn args_fake(name: &str) -> Fake {
        Fake::new(name, r#"echo "$@" > args; printf '\377\330\377\331'"#)
    }

    /// The value after `flag` in a fake's `args` file.
    fn arg_after(args: &str, flag: &str) -> Option<String> {
        let words: Vec<&str> = args.split_whitespace().collect();
        words
            .windows(2)
            .find(|w| w[0] == flag)
            .map(|w| w[1].to_string())
    }

    #[test]
    fn locked_capture_sends_the_lock_and_the_short_settle() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let lock = CameraLock {
            shutter_us: Some(2000),
            awb_gains: Some((1.5, 1.25)),
            ..Default::default()
        };
        assert!(!lock.is_empty());
        let f = args_fake("locked");
        let locked = CsiRequest {
            lock: Some(lock),
            autofocus: true,
            settle: ms(800),
            ..req()
        };
        capture_with(
            f.script.to_str().unwrap(),
            &f.dir,
            &locked,
            Some(Duration::from_secs(5)),
            ms(200),
        )
        .unwrap();
        let args = f.read("args");
        assert_eq!(
            arg_after(&args, "--shutter").as_deref(),
            Some("2000"),
            "{args}"
        );
        assert_eq!(
            arg_after(&args, "--awbgains").as_deref(),
            Some("1.500,1.250"),
            "{args}"
        );
        assert_eq!(
            arg_after(&args, "--timeout").as_deref(),
            Some("300"),
            "a locked capture settles 300 ms: {args}"
        );
        assert!(
            !args.contains("--autofocus-on-capture"),
            "a lock replaces autofocus: {args}"
        );
    }

    #[test]
    fn an_empty_lock_captures_as_if_there_were_none() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = args_fake("emptylock");
        let empty = CsiRequest {
            lock: Some(CameraLock::default()),
            autofocus: true,
            settle: ms(800),
            ..req()
        };
        capture_with(
            f.script.to_str().unwrap(),
            &f.dir,
            &empty,
            Some(Duration::from_secs(5)),
            ms(200),
        )
        .unwrap();
        let args = f.read("args");
        assert_eq!(
            arg_after(&args, "--timeout").as_deref(),
            Some("800"),
            "an empty lock keeps the request's settle: {args}"
        );
        assert!(
            args.contains("--autofocus-on-capture"),
            "an empty lock keeps autofocus: {args}"
        );
        assert!(!args.contains("--shutter"), "{args}");
    }

    #[test]
    fn zero_sized_crops_are_rejected() {
        assert_eq!(ScalerCrop::parse("(0, 0)/0x480"), None);
        assert_eq!(ScalerCrop::parse("(0, 0)/640x0"), None);
        assert_eq!(ScalerCrop::parse("(0, 0)/0x0"), None);
        assert_eq!(
            ScalerCrop::parse("(1, 2)/1x1"),
            Some(ScalerCrop {
                x: 1,
                y: 2,
                width: 1,
                height: 1
            })
        );
    }

    #[test]
    fn jpeg_size_walks_synthetic_markers() {
        // SOF0 with the size fields set and a non-zero precision byte.
        let sof = |w: u16, h: u16| {
            let [h1, h0] = h.to_be_bytes();
            let [w1, w0] = w.to_be_bytes();
            vec![0xFF, 0xC0, 0x00, 0x11, 0x08, h1, h0, w1, w0, 0x03]
        };
        // SOF right after SOI (i == 2): `i * 9` misses it, `jpeg[i - 7]`
        // underflows.
        let a: Vec<u8> = [&[0xFF, 0xD8][..], &sof(64, 48), &[0xFF, 0xD9]].concat();
        assert_eq!(jpeg_size(&a), Some((64, 48)));
        // A width above 255 needs both width bytes.
        let wide: Vec<u8> = [&[0xFF, 0xD8][..], &sof(0x0123, 0x0456), &[0xFF, 0xD9]].concat();
        assert_eq!(jpeg_size(&wide), Some((0x0123, 0x0456)));
        // Two segments skipped by their length before the SOF: the second
        // skip is at i == 8, where `i * 2` and `i + 2` differ.
        let b: Vec<u8> = [
            &[0xFF, 0xD8][..],
            &[0xFF, 0xDB, 0x00, 0x04, 0xA1, 0xA2],
            &[0xFF, 0xE0, 0x00, 0x06, 0x11, 0x22, 0x33, 0x44],
            &sof(64, 48),
            &[0xFF, 0xD9],
        ]
        .concat();
        assert_eq!(jpeg_size(&b), Some((64, 48)));
        // Ends exactly after the SOF's width bytes (i + 9 == len): None.
        assert_eq!(b.len(), 28);
        assert_eq!(jpeg_size(&b[..25]), None);
        // One byte more and the SOF is read.
        assert_eq!(jpeg_size(&b[..26]), Some((64, 48)));
        // A standalone marker (RST0) before the SOF is two bytes long.
        let c: Vec<u8> = [
            &[0xFF, 0xD8][..],
            &[0xFF, 0xDB, 0x00, 0x04, 0xA1, 0xA2],
            &[0xFF, 0xD0],
            &sof(64, 48),
            &[0xFF, 0xD9],
        ]
        .concat();
        assert_eq!(jpeg_size(&c), Some((64, 48)));
        // Fill bytes (FF FF) before a marker are skipped one at a time.
        let d: Vec<u8> = [&[0xFF, 0xD8, 0xFF][..], &sof(64, 48), &[0xFF, 0xD9]].concat();
        assert_eq!(jpeg_size(&d), Some((64, 48)));
        let e: Vec<u8> = [
            &[0xFF, 0xD8][..],
            &[0xFF, 0xDB, 0x00, 0x04, 0xA1, 0xA2],
            &[0xFF, 0xFF, 0xFF],
            &sof(64, 48),
            &[0xFF, 0xD9],
        ]
        .concat();
        assert_eq!(jpeg_size(&e), Some((64, 48)));
        // Short files: never a size, never a panic.
        for n in 0..a.len() - 2 {
            assert_eq!(jpeg_size(&a[..n]), None, "{n} bytes");
        }
    }

    #[test]
    fn on_path_takes_executable_files_only() {
        use std::os::unix::fs::PermissionsExt;
        // `dir.join(program)` is `program` itself when it is absolute, so
        // absolute names test the file check without touching PATH (which
        // other tests' children read).
        let f = Fake::new("onpath", "true");
        let data = f.dir.join("data");
        std::fs::write(&data, "x").unwrap();
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o644)).unwrap();
        let sub = f.dir.join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(std::env::var_os("PATH").is_some(), "tests run with a PATH");
        assert!(on_path(f.script.to_str().unwrap()), "an executable file");
        assert!(!on_path(data.to_str().unwrap()), "a file without x bits");
        assert!(!on_path(sub.to_str().unwrap()), "a directory");
        assert!(!on_path(f.dir.join("missing").to_str().unwrap()));
        assert!(on_path("sh"), "sh is on every PATH");
        assert!(!on_path("tv-no-such-program-on-path"));
    }

    /// Environment variable that turns [`globals_in_a_child_process`] on.
    const GLOBALS_CHILD: &str = "TAILVISION_LIBCAMERA_GLOBALS_CHILD";

    /// The process-wide settings ([`STILL`] is set once per process,
    /// [`HANG_LIMIT_S`] is read by every capture) are tested in a child
    /// process running only [`globals_in_a_child_process`], so no test of
    /// this process (e.g. `web::tests`, which needs `set_still` itself)
    /// sees them change.
    #[test]
    fn still_program_and_hang_limit_globals() {
        run_child_test("globals", "globals_in_a_child_process");
    }

    /// Re-runs this test binary (the mutated one under cargo-mutants) with
    /// only `libcamera::tests::<child>`, [`GLOBALS_CHILD`] set and `TMPDIR`
    /// a private dir, and checks that the child test ran and passed. The
    /// child writes `child-done` into its temp dir as its last step.
    fn run_child_test(name: &str, child: &str) {
        let tmp = Fake::new(name, "true");
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                &format!("libcamera::tests::{child}"),
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(GLOBALS_CHILD, "1")
            .env("TMPDIR", &tmp.dir)
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "child failed:\n{text}");
        assert!(text.contains("1 passed"), "child did not run:\n{text}");
        assert!(
            tmp.dir.join("child-done").exists(),
            "child skipped:\n{text}"
        );
    }

    /// The child half of [`still_program_and_hang_limit_globals`]; a no-op
    /// in an ordinary test run.
    #[test]
    fn globals_in_a_child_process() {
        if std::env::var_os(GLOBALS_CHILD).is_none() {
            return;
        }
        // Defaults before anything is set.
        assert_eq!(still(), "rpicam-still");
        assert_eq!(hang_limit(), Some(HANG_LIMIT));
        assert_eq!(hang_deadline(ms(300)), Some(HANG_LIMIT + ms(300)));

        // set_still picks the program and sweeps other runs' metadata files
        // from the temp dir (the parent's private TMPDIR).
        let tmp = std::env::temp_dir();
        let own = std::process::id();
        let stale = tmp.join(format!("{META_PREFIX}{}-0.json", own.wrapping_add(1)));
        let mine = tmp.join(format!("{META_PREFIX}{own}-0.json"));
        std::fs::write(&stale, "{}").unwrap();
        std::fs::write(&mine, "{}").unwrap();
        set_still("/bin/true");
        assert_eq!(still(), "/bin/true");
        assert!(!stale.exists(), "set_still left a stale metadata file");
        assert!(mine.exists(), "set_still removed this process's file");

        set_hang_limit(7);
        assert_eq!(hang_limit(), Some(Duration::from_secs(7)));
        assert_eq!(
            hang_deadline(ms(250)),
            Some(Duration::from_secs(7) + ms(250))
        );
        set_hang_limit(0);
        assert_eq!(hang_limit(), None);
        assert_eq!(hang_deadline(ms(250)), None);
        std::fs::write(tmp.join("child-done"), "").unwrap();
    }

    /// [`probe`], [`describe`], [`calibrate`] and [`stream_limit`] read the
    /// process-wide program and hang limit, so they run in a child process
    /// (see [`still_program_and_hang_limit_globals`]) whose still program is
    /// a fake.
    #[test]
    fn probe_describe_calibrate_through_the_still_program() {
        run_child_test("probe", "probe_in_a_child_process");
    }

    /// `--list-cameras` output of the fake in [`probe_in_a_child_process`]
    /// in mode `ok`.
    const IMX708_LIST: &str = "Available cameras\n-----------------\n0 : imx708_wide [4608x2592 10-bit RGGB] (/base/soc/i2c0mux/i2c@1/imx708@1a)";

    /// The child half of [`probe_describe_calibrate_through_the_still_program`];
    /// a no-op in an ordinary test run.
    #[test]
    fn probe_in_a_child_process() {
        if std::env::var_os(GLOBALS_CHILD).is_none() {
            return;
        }
        let tmp = std::env::temp_dir();
        // One program per process (`STILL` is set once), so the fake reads
        // what to do from its `mode` file. It records its arguments, writes
        // the metadata file it is given and prints a minimal JPEG.
        let f = Fake::new(
            "still",
            &format!(
                r#"echo "$@" > args
mode=$(cat mode)
if [ "$1" = --list-cameras ]; then
  case "$mode" in
    ok) printf '%s\n' '{}'; exit 0 ;;
    fail) echo '0 : imx708 [4608x2592]'; echo 'ERROR: pipeline handler in use' >&2; exit 1 ;;
    none) echo 'No cameras available!'; echo '0 : imx708 [4608x2592]'; exit 0 ;;
  esac
fi
while [ $# -gt 0 ]; do
  if [ "$1" = --metadata ]; then shift; echo '{{"ExposureTime": 1000, "AnalogueGain": 2.0}}' > "$1"; fi
  shift
done
printf '\377\330\377\331'"#,
                IMX708_LIST.replace('\n', "' '")
            ),
        );
        let mode = |m: &str| std::fs::write(f.dir.join("mode"), m).unwrap();
        set_still(f.script.to_str().unwrap());

        // A camera: its first line and whether it has autofocus.
        mode("ok");
        let info = probe().expect("probe found the fake's camera");
        assert!(info.model.starts_with("0 : imx708_wide"), "{info:?}");
        assert!(info.autofocus, "{info:?}");
        assert_eq!(f.read("args").trim(), "--list-cameras");
        // describe answers with what --list-cameras printed (probe seeded it).
        assert_eq!(describe(), IMX708_LIST);

        // A failing run lists nothing, whatever it printed.
        mode("fail");
        assert!(probe().is_none(), "a failed --list-cameras found a camera");
        // "No cameras available" is no camera, even with a camera line.
        mode("none");
        assert!(probe().is_none(), "\"No cameras available\" found a camera");

        // calibrate captures on automatic: no lock, at least 1.5 s settle.
        mode("ok");
        let req = CsiRequest {
            lock: Some(CameraLock {
                shutter_us: Some(2000),
                ..Default::default()
            }),
            settle: ms(1),
            ..req()
        };
        let (lock, frame) = calibrate(&req).expect("calibrate");
        let args = f.read("args");
        assert_eq!(
            arg_after(&args, "--timeout").as_deref(),
            Some("1500"),
            "calibrate settles 1.5 s: {args}"
        );
        assert!(!args.contains("--shutter"), "calibrate sent a lock: {args}");
        assert_eq!(lock.shutter_us, Some(1000));
        assert_eq!(frame.jpeg, [0xFF, 0xD8, 0xFF, 0xD9]);

        // A recording's hang limit: its run, 10 s start-up and a 15 s margin.
        assert_eq!(
            stream_limit(Duration::from_secs(30)),
            Some(Duration::from_secs(55))
        );
        set_hang_limit(0);
        assert_eq!(stream_limit(Duration::from_secs(30)), None);
        std::fs::write(tmp.join("child-done"), "").unwrap();
    }

    #[test]
    fn camera_programs_get_three_seconds_after_sigterm() {
        assert_eq!(term_grace(), Duration::from_secs(3));
    }

    // ------------------------------------------------ stream_camera

    /// Runs `f` through [`stream_camera`], reading its stdout to the end.
    fn stream(f: &Fake, grace: Duration) -> (Vec<u8>, StreamEnd) {
        let (value, end) = stream_camera(&mut f.cmd(), Some(Duration::from_secs(60)), grace, |r| {
            let mut out = Vec::new();
            r.read_to_end(&mut out)?;
            Ok(out)
        })
        .unwrap();
        (value.unwrap(), end)
    }

    #[test]
    fn stream_keeps_stderr_below_the_cap_whole() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        // 60 000 bytes: below twice the 32 KiB kept, so nothing is dropped.
        let f = Fake::new(
            "streamerr60k",
            "head -c 59995 /dev/zero | tr '\\0' e >&2; echo MARK >&2; printf out",
        );
        let (out, end) = stream(&f, Duration::from_secs(5));
        assert_eq!(out, b"out");
        assert!(!end.timed_out);
        assert_eq!(end.stderr.len(), 60_000);
        assert!(end.stderr.starts_with("eeee"));
        assert!(end.stderr.ends_with("MARK\n"));
    }

    #[test]
    fn stream_keeps_a_stderr_of_exactly_twice_the_cap_whole() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        // Exactly 64 KiB: nothing is trimmed before the last read, however
        // the pipe splits it, so the kept length reaches exactly twice the
        // 32 KiB cap. Trimming only starts above that, so all of it is kept.
        let f = Fake::new(
            "streamerr64k",
            "head -c 65531 /dev/zero | tr '\\0' e >&2; echo MARK >&2",
        );
        let (_, end) = stream(&f, Duration::from_secs(5));
        assert_eq!(end.stderr.len(), 64 * 1024);
        assert!(end.stderr.starts_with("eeee"));
        assert!(end.stderr.ends_with("MARK\n"));
    }

    #[test]
    fn stream_keeps_the_end_of_a_long_stderr() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        // One byte first, read on its own: the later 4 KiB reads then never
        // add up to exactly 64 KiB, so trimming only at `== 64 KiB` would
        // never trim. (A loaded machine may read it together with the rest;
        // the correct code passes either way.)
        let f = Fake::new(
            "streamerr200k",
            "printf x >&2; sleep 0.2\nhead -c 200000 /dev/zero | tr '\\0' e >&2; echo MARK >&2",
        );
        let (_, end) = stream(&f, Duration::from_secs(5));
        let n = end.stderr.len();
        assert!(
            (32 * 1024..=64 * 1024).contains(&n),
            "kept {n} bytes of 200 006"
        );
        assert!(end.stderr.ends_with("eeeeMARK\n"), "the end was dropped");
    }

    #[test]
    fn stream_lets_the_program_exit_by_itself_after_the_stream_ends() {
        use std::os::unix::process::ExitStatusExt;
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        // Closes stdout (the stream ends), then takes 0.2 s to exit 0. The
        // grace is far longer, so only a missing wait would SIGTERM it.
        let f = Fake::new("streamexit", "printf data\nexec >&-\nsleep 0.2\nexit 0");
        let grace = Duration::from_secs(30);
        let t = Instant::now();
        let (out, end) = stream(&f, grace);
        let took = t.elapsed();
        // The wait ends when the program exits, not when the grace is up
        // (half the grace: generous next to the program's 0.2 s).
        assert!(took < grace / 2, "waited out the grace: {took:?}");
        assert_eq!(out, b"data");
        let status = end.status.expect("status");
        assert_eq!(status.signal(), None, "stopped by a signal: {status:?}");
        assert!(status.success(), "{status:?}");
        assert!(!end.timed_out);
    }

    #[test]
    fn stale_metadata_files_of_other_runs_are_swept() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = Fake::new("sweep", "true");
        let own = std::process::id();
        let other = own.wrapping_add(1);
        for n in [
            format!("{META_PREFIX}{other}-0.json"),
            format!("{META_PREFIX}{other}-17.json"),
            format!("{META_PREFIX}{own}-3.json"),
            "unrelated.json".to_string(),
        ] {
            std::fs::write(f.dir.join(n), "{}").unwrap();
        }
        // a directory with the prefix is not ours to delete
        std::fs::create_dir(f.dir.join(format!("{META_PREFIX}dir"))).unwrap();
        assert_eq!(sweep_meta(&f.dir, own), 2);
        let mut left = meta_files(&f.dir);
        left.sort();
        assert_eq!(
            left,
            [
                format!("{META_PREFIX}{own}-3.json"),
                format!("{META_PREFIX}dir")
            ],
            "an in-flight capture of this process keeps its file"
        );
        assert!(f.dir.join("unrelated.json").exists());
        assert_eq!(sweep_meta(&f.dir.join("missing"), own), 0);
    }

    // ------------------------------------------------ parent death

    /// Starts `f` from a short-lived thread and returns it once it is running.
    /// PR_SET_PDEATHSIG follows the thread that forked, so the thread's exit
    /// stands in for tailvision's death (SIGKILL ends every thread): the same
    /// kernel path, without having to kill the test process.
    /// The thread exits only after the script wrote its pid, which it does
    /// after installing its TERM trap.
    fn spawn_from_dying_thread(f: &Fake, hook: bool) -> std::process::Child {
        let mut cmd = f.cmd();
        let pidfile = f.dir.join("pid");
        std::thread::spawn(move || {
            if hook {
                die_with_parent(&mut cmd);
            }
            let child = cmd.stdin(Stdio::null()).spawn().unwrap();
            let up = wait_for(
                || std::fs::read_to_string(&pidfile).is_ok_and(|p| p.ends_with('\n')),
                Duration::from_secs(5),
            );
            assert!(up, "fake still did not start");
            child
        })
        .join()
        .unwrap()
    }

    fn wait_for(mut cond: impl FnMut() -> bool, limit: Duration) -> bool {
        let t = Instant::now();
        while t.elapsed() < limit {
            if cond() {
                return true;
            }
            std::thread::sleep(ms(20));
        }
        cond()
    }

    extern "C" fn swallow_term(_: libc::c_int) {}

    #[test]
    fn orphan_check_kills_the_child_even_when_sigterm_is_handled() {
        use std::os::unix::process::ExitStatusExt;
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: installs a no-op handler, as tokio's SIGTERM handler would
        // be inherited by the forked child; restored below.
        let old = unsafe {
            libc::signal(
                libc::SIGTERM,
                swallow_term as *const () as libc::sighandler_t,
            )
        };
        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        // A parent pid that is not ours: as if the parent died before prctl.
        let wrong = unsafe { libc::getpid() } + 1;
        die_with_parent_of(&mut cmd, wrong);
        let spawned = cmd.stdin(Stdio::null()).spawn();
        unsafe { libc::signal(libc::SIGTERM, old) };
        let mut child = spawned.unwrap();
        let mut status = None;
        wait_for(
            || {
                status = child.try_wait().unwrap();
                status.is_some()
            },
            Duration::from_secs(3),
        );
        if status.is_none() {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(status.and_then(|s| s.signal()), Some(libc::SIGTERM));
    }

    #[test]
    fn still_program_gets_sigterm_when_its_parent_dies() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let body =
            "trap 'echo TERM >> events; exit 0' TERM\necho $$ > pid\nwhile :; do sleep 0.05; done";
        let f = Fake::new("pdeath", body);
        let mut child = spawn_from_dying_thread(&f, true);
        assert!(
            wait_for(|| f.read("events").contains("TERM"), Duration::from_secs(5)),
            "no SIGTERM after the parent thread exited"
        );
        let st = child.wait().unwrap();
        assert!(st.success(), "exited through its TERM trap: {st:?}");

        // Control: without the hook the same program keeps running.
        let g = Fake::new("nodeath", body);
        let mut child = spawn_from_dying_thread(&g, false);
        std::thread::sleep(ms(300));
        assert_eq!(g.read("events"), "");
        assert!(child.try_wait().unwrap().is_none());
        let _ = child.kill();
        let _ = child.wait();
    }
}
