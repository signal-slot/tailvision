//! Capture through libcamera's `rpicam-still` for the CSI camera modules
//! (Camera Module 2/3, HQ, ...). The ISP, auto-exposure, white balance and
//! autofocus all live in rpicam-apps; we only ask it for one JPEG.
//!
//! On a LicheeRV Nano (SOPHGO SG2002) there is no libcamera: `cvi-still`
//! (`lichee/cvi-still/`) drives the SoC's own ISP and takes the same
//! arguments and gives the same output as the subset of rpicam-still used
//! here, so everything below works with either program ([`set_still`]).

use std::io::Read;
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

/// `settle` plus the hang limit, or `None` when hung runs are left alone.
fn hang_deadline(settle: Duration) -> Option<Duration> {
    match HANG_LIMIT_S.load(Ordering::Relaxed) {
        0 => None,
        s => Some(settle + Duration::from_secs(s)),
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
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("run {}", still()))?;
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
            .with_context(|| format!("wait for {}", still()))?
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
                program = still(),
                "still capture hung and was killed"
            );
            return Err(anyhow!(
                "{} hung (no frame after {}s) and was killed; the camera is free again",
                still(),
                limit.as_secs()
            ));
        }
        if limit.is_none() && !warned && elapsed >= HANG_LIMIT {
            tracing::warn!(
                pid = child.id(),
                program = still(),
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

    fn args(&self) -> Vec<String> {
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

pub fn probe() -> Option<CameraInfo> {
    let out = run_camera(
        Command::new(still()).arg("--list-cameras"),
        hang_deadline(Duration::ZERO),
    )
    .ok()?;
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

/// Describes the cameras libcamera sees, for the setup page and logs.
pub fn describe() -> String {
    match run_camera(
        Command::new(still()).arg("--list-cameras"),
        hang_deadline(Duration::ZERO),
    ) {
        Ok(out) => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        Err(e) => format!("{} not available: {e:#}", still()),
    }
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
    let mut cmd = Command::new(still());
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
    let meta_path =
        std::env::temp_dir().join(format!("tailvision-meta-{}-{seq}.json", std::process::id()));
    cmd.args([
        "--metadata",
        &meta_path.to_string_lossy(),
        "--metadata-format",
        "json",
    ]);
    cmd.args(&req.extra_args);
    let out = run_camera(&mut cmd, hang_deadline(settle))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim();
        return Err(anyhow!("{} failed: {last}", still()));
    }
    let jpeg = out.stdout;
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Err(anyhow!(
            "{} produced no JPEG ({} bytes)",
            still(),
            jpeg.len()
        ));
    }
    let (w, h) = jpeg_size(&jpeg).unwrap_or((req.width.unwrap_or(0), req.height.unwrap_or(0)));
    let meta = std::fs::read_to_string(&meta_path).ok();
    let _ = std::fs::remove_file(&meta_path);
    let (lock, crop) = meta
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
    let num = |k: &str| v.get(k).and_then(|x| x.as_f64());
    let awb = v
        .get("ColourGains")
        .and_then(|x| x.as_array())
        .and_then(|a| Some((a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32)));
    let lock = CameraLock {
        lens_position: num("LensPosition").map(|x| x as f32),
        shutter_us: num("ExposureTime").map(|x| x.round() as u32),
        gain: num("AnalogueGain").map(|x| x as f32),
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
mod tests {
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
                format!("#!/bin/sh\ncd '{}'\n{body}\n", dir.display()),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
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
    static TURN: Mutex<()> = Mutex::new(());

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
}
