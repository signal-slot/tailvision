// SPDX-License-Identifier: MIT
//! The Pi record path keeps full-frame exposure at every frame rate.
//!
//! For each frame rate the Pi path accepts (and for rates above its ceiling,
//! which are clamped), `rpicam-vid` must be started with:
//! - `--framerate` equal to the rate actually used (the clamp, if any),
//! - `--shutter` (exposure) covering the frame interval: no shorter than
//!   1/fps minus a small readout margin and never longer than the interval,
//! - a picture size inside the IMX708 mode table (16:9, no larger than the
//!   2304x1296 binned mode that carries rates up to 56 fps) and no `--mode`
//!   that the table does not list.
//!
//! The reply's info must say `requested_fps` and `fps_clamped` truthfully.
//!
//! The crate has no lib target, so this drives the real route — the server's
//! `GET /record.mp4`, which calls `record::record()` — against a stand-in
//! `rpicam-vid` script (modelled on the one in `record_backend_parity.rs`)
//! that writes the arguments it got to a file, streams the 64x48 fixture
//! clip to fd 3 and timestamps to fd 4. `analyse=0&crop=0` selects the
//! video-only route, so no encoder device and no still capture are needed.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[path = "support/paths.rs"]
mod paths;

use serde_json::Value;

const CLIP: &[u8] = include_bytes!("fixtures/mp4/clip_64x48_30f_gop15.h264");

/// Highest rate of the Pi path: the IMX708's 2304x1296 binned mode.
const PI_MAX_FPS: f64 = 56.0;
/// Rate used when none is asked for: the fastest mode.
const PI_DEFAULT_FPS: f64 = PI_MAX_FPS;
/// Readout margin an exposure may fall short of the frame interval by (µs).
const READOUT_MARGIN_US: f64 = 1000.0;
/// IMX708 modes (width, height, max fps) as in `record_caps::PI_IMX708`.
const IMX708_MODES: [(u32, u32, f64); 3] =
    [(1536, 864, 120.0), (2304, 1296, 56.0), (4608, 2592, 14.0)];
/// `--mode` strings the table allows: `W:H:bit-depth:packing`.
const IMX708_MODE_SIZES: [(u32, u32); 3] = [(1536, 864), (2304, 1296), (4608, 2592)];

/// A unique directory under the temp dir, removed on drop (also when the
/// test panics early).
struct TempDir {
    path: PathBuf,
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn tmp_root(tag: &str) -> TempDir {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let d = std::env::temp_dir().join(format!("tv-pimodes-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    TempDir { path: d }
}

/// A `rpicam-vid` that logs its arguments (one per line) to `args.txt`.
fn write_fake_rpicam_vid(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("clip.bin"), CLIP).unwrap();
    let script = dir.join("rpicam-vid");
    std::fs::write(
        &script,
        format!(
            r##"#!/bin/sh
cd '{dir}' || exit 1
: > args.tmp
f=30
while [ $# -gt 0 ]; do
    printf '%s\n' "$1" >> args.tmp
    case "$1" in
        --framerate) f=$2 ;;
    esac
    shift
done
mv args.tmp args.txt
cat clip.bin >&3
echo "# timecode format v2" >&4
awk -v f="$f" 'BEGIN{{for(i=0;i<30;i++) printf "%.3f\n", i*1000/f}}' >&4
exit 0
"##,
            dir = dir.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
}

struct Server {
    child: Child,
    port: u16,
    state: PathBuf,
    record_dir: PathBuf,
    log: PathBuf,
}

impl Server {
    fn start(root: &Path, path_prepend: &Path) -> Server {
        let state = root.join("state");
        let record_dir = root.join("recordings");
        let log = root.join("server.log");
        // The Pi route is chosen by board and needs the Pi's encoder node:
        // name a Pi and give it a fake hardware root holding /dev/video11,
        // so the host (no device tree, or another board's) does not decide.
        let hw = root.join("hw");
        std::fs::create_dir_all(hw.join("dev")).unwrap();
        std::fs::write(hw.join("dev/video11"), b"").unwrap();
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let logf = std::fs::File::create(&log).unwrap();
        let path = format!(
            "{}:{}",
            path_prepend.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let child = Command::new(paths::tailvision_bin())
            .args([
                "--camera",
                "csi",
                "--state-dir",
                state.to_str().unwrap(),
                "--record-dir",
                record_dir.to_str().unwrap(),
                "--bind",
                format!("127.0.0.1:{port}").as_str(),
                "--no-hotspot",
                "--no-led",
                "--status-file",
                "",
            ])
            .env("RUST_LOG", "error")
            .env("PATH", path)
            .env("TAILVISION_DT_MODEL", "Raspberry Pi Zero 2 W Rev 1.0")
            .env("TAILVISION_HW_ROOT", &hw)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(logf))
            .spawn()
            .unwrap();
        let mut s = Server {
            child,
            port,
            state,
            record_dir,
            log,
        };
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            if let Ok(Some(_)) = s.child.try_wait() {
                panic!("the server exited while starting:\n{}", s.log_tail());
            }
            assert!(
                Instant::now() < until,
                "server not listening:\n{}",
                s.log_tail()
            );
            std::thread::sleep(Duration::from_millis(25));
        }
        s
    }

    fn key(&self) -> String {
        let cfg: Value =
            serde_json::from_slice(&std::fs::read(self.state.join("config.json")).unwrap())
                .expect("config.json");
        cfg["mcp_key"].as_str().expect("access key").to_string()
    }

    fn log_tail(&self) -> String {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .rev()
            .take(20)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// GET with a bearer token: (status, recording id header, body text).
fn get(port: u16, path: &str, bearer: &str) -> (u16, Option<String>, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {bearer}\r\n\
         Accept: */*\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut all = Vec::new();
    s.read_to_end(&mut all).unwrap();
    let sep = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&all[..sep]).to_string();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .unwrap();
    let id = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("x-tailvision-recording"))
        .map(|(_, v)| v.trim().trim_matches('"').to_string());
    (
        status,
        id,
        String::from_utf8_lossy(&all[sep + 4..]).to_string(),
    )
}

/// What one recording asked of rpicam-vid and what it reported.
struct Run {
    args: Vec<String>,
    info: Value,
}

impl Run {
    fn value(&self, key: &str) -> Option<&str> {
        let i = self.args.iter().position(|a| a == key)?;
        self.args.get(i + 1).map(String::as_str)
    }
    fn num(&self, key: &str) -> f64 {
        self.value(key)
            .unwrap_or_else(|| panic!("no {key} in {:?}", self.args))
            .parse()
            .unwrap_or_else(|_| panic!("{key} is not a number in {:?}", self.args))
    }
}

/// Servers start one at a time and run one at a time: the tests share the
/// machine's CPU and a loaded start-up can miss its listening deadline.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Rig {
    _turn: std::sync::MutexGuard<'static, ()>,
    server: Server,
    pi_dir: PathBuf,
    bearer: String,
    // Last: dropped after the server has been killed.
    _root: TempDir,
}

impl Rig {
    fn new(tag: &str) -> Rig {
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let root = tmp_root(tag);
        let pi_dir = root.path.join("fake-pi");
        write_fake_rpicam_vid(&pi_dir);
        let server = Server::start(&root.path, &pi_dir);
        let bearer = server.key();
        Rig {
            _turn: turn,
            server,
            pi_dir,
            bearer,
            _root: root,
        }
    }

    /// Records with `fps` (None = not asked) and returns the arguments.
    fn record(&self, fps: Option<&str>) -> Run {
        let _ = std::fs::remove_file(self.pi_dir.join("args.txt"));
        let q = match fps {
            Some(f) => format!("/record.mp4?seconds=1&fps={f}&crop=0&analyse=0"),
            None => "/record.mp4?seconds=1&crop=0&analyse=0".to_string(),
        };
        let (status, id, body) = get(self.server.port, &q, &self.bearer);
        assert_eq!(status, 200, "GET {q}: {body}\n{}", self.server.log_tail());
        let id = id.expect("x-tailvision-recording header");
        let args: Vec<String> = std::fs::read_to_string(self.pi_dir.join("args.txt"))
            .expect("the stand-in rpicam-vid did not run")
            .lines()
            .map(str::to_string)
            .collect();
        let dir = self.server.record_dir.join(id);
        let report: Value =
            serde_json::from_slice(&std::fs::read(dir.join("report.json")).unwrap()).unwrap();
        Run {
            args,
            info: report["info"].clone(),
        }
    }
}

/// Checks the arguments and the reported info for a recording that asked
/// for `requested` (None = nothing) and should run at `expect`.
fn check(run: &Run, requested: Option<f64>, expect: f64, clamped: bool) {
    let what = format!("requested {requested:?}: args {:?}", run.args);
    // The rate on the command line is the one used.
    let fr = run.num("--framerate");
    assert!((fr - expect).abs() < 0.01, "{what}: --framerate {fr}");

    // Exposure: --shutter covers the frame interval.
    let interval = 1e6 / expect;
    let shutter = run.num("--shutter");
    assert!(
        shutter >= interval - READOUT_MARGIN_US,
        "{what}: --shutter {shutter} us is shorter than the {interval:.0} us interval minus {READOUT_MARGIN_US} us"
    );
    assert!(
        shutter <= interval,
        "{what}: --shutter {shutter} us is longer than the frame interval {interval:.0} us"
    );

    // Size and mode agree with the IMX708 table.
    let (w, h) = (run.num("--width") as u32, run.num("--height") as u32);
    assert!(w % 2 == 0 && h % 2 == 0, "{what}: odd size {w}x{h}");
    assert!(
        (f64::from(w) / f64::from(h) - 16.0 / 9.0).abs() < 0.02,
        "{what}: {w}x{h} is not 16:9 (the sensor's field of view)"
    );
    let fits = IMX708_MODES
        .iter()
        .filter(|&&(mw, mh, mf)| w <= mw && h <= mh && expect <= mf)
        .count();
    assert!(
        fits > 0,
        "{what}: no IMX708 mode holds {w}x{h} at {expect} fps"
    );
    // The widest-FOV mode that carries this rate is the 2304x1296 one.
    assert!(
        w <= 2304 && h <= 1296,
        "{what}: {w}x{h} needs a mode below {PI_MAX_FPS} fps"
    );
    if let Some(m) = run.value("--mode") {
        let mut p = m.split(':');
        let mw: u32 = p.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        let mh: u32 = p.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        assert!(
            IMX708_MODE_SIZES.contains(&(mw, mh)),
            "{what}: --mode {m} is not in the IMX708 table"
        );
        let max = IMX708_MODES
            .iter()
            .find(|&&(a, b, _)| (a, b) == (mw, mh))
            .map_or(0.0, |m| m.2);
        assert!(expect <= max, "{what}: --mode {m} cannot do {expect} fps");
        assert!(w <= mw && h <= mh, "{what}: {w}x{h} larger than --mode {m}");
    }

    // The reply says what was asked and whether it was clamped.
    let i = &run.info;
    assert_eq!(i["fps_clamped"].as_bool(), Some(clamped), "{what}: {i}");
    match requested {
        Some(r) => assert!(
            (i["requested_fps"].as_f64().expect("requested_fps") - r).abs() < 0.01,
            "{what}: requested_fps {i}"
        ),
        None => assert!(i["requested_fps"].is_null(), "{what}: {i}"),
    }
    assert!(
        (i["fps"].as_f64().unwrap() - expect).abs() < 0.01,
        "{what}: info.fps {i}"
    );
    assert!(
        (i["max_fps"].as_f64().unwrap() - PI_MAX_FPS).abs() < 0.01,
        "{what}: info.max_fps {i}"
    );
    let period = i["frame_period_us"].as_f64().unwrap();
    assert!((period - interval).abs() <= 1.0, "{what}: period {period}");
    let exp = i["exposure_us"].as_f64().expect("exposure_us");
    assert!(
        exp >= interval - READOUT_MARGIN_US && exp <= interval,
        "{what}: info.exposure_us {exp} vs interval {interval:.0}"
    );
    assert!(
        (exp - shutter).abs() <= 1.0,
        "{what}: info.exposure_us {exp} disagrees with --shutter {shutter}"
    );
}

#[test]
fn every_accepted_fps_keeps_full_frame_exposure() {
    let rig = Rig::new("accepted");
    for f in [1.0, 10.0, 24.0, 30.0, 45.0, 50.0, 56.0] {
        let run = rig.record(Some(&f.to_string()));
        check(&run, Some(f), f, false);
    }
}

#[test]
fn fractional_fps_keeps_full_frame_exposure() {
    let rig = Rig::new("fractional");
    let run = rig.record(Some("29.97"));
    check(&run, Some(29.97), 29.97, false);
}

#[test]
fn fps_above_the_ceiling_is_clamped_and_reported() {
    let rig = Rig::new("clamp");
    for f in [56.5, 60.0, 120.0, 240.0] {
        let run = rig.record(Some(&f.to_string()));
        // Exposure follows the clamped rate, not the asked one.
        check(&run, Some(f), PI_MAX_FPS, true);
    }
}

#[test]
fn no_fps_uses_the_pi_default_with_full_frame_exposure() {
    let rig = Rig::new("default");
    let run = rig.record(None);
    check(&run, None, PI_DEFAULT_FPS, false);
}
