// SPDX-License-Identifier: MIT
//! The Pi record path (`rpicam-vid`) under the same contract as the
//! LicheeRV one, tested on the host with a stand-in `rpicam-vid` script.
//!
//! `tests/record_backend_parity.rs` covers the happy path (core fields,
//! 2 s at 30 fps); the unit tests in `src/record/rpicam_tests.rs` call the
//! recorder function directly. This file drives the real server route
//! (`GET /record.mp4`) and covers what an agent sees when the Pi cannot do
//! what was asked:
//! - the stand-in exits non-zero: the reply names the failure;
//! - `rpicam-vid` is not on `PATH`: the reply says the Pi cannot record
//!   without it;
//! - the stand-in writes fewer frames than requested: the stored report
//!   states the real frame count, duration and fps (not the requested ones);
//! - the MP4 holds the requested seconds, and the stand-in was asked for
//!   exactly that many.
//!
//! All recordings use `analyse=0&crop=0` (no still capture, no glitch
//! analysis: the camera-less host cannot serve them) and tiny 64x48 frames.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[path = "support/paths.rs"]
mod paths;

use serde_json::Value;

#[path = "../src/mp4_probe.rs"]
mod mp4_probe;

/// 30 frames of 64x48 Annex-B H.264 (GOP 15).
const CLIP: &[u8] = include_bytes!("fixtures/mp4/clip_64x48_30f_gop15.h264");

/// Why this test cannot run here, or `None`. The tests need the server
/// binary at the path baked in at build time (absent when the test
/// executable was copied to another machine, as on a board run) and, for
/// the stand-in script, `sh`, `cat` and `awk` on the real `PATH`.
/// A missing prerequisite skips with a reason; the contract assertions are
/// never weakened.
fn missing_prerequisite(tools: &[&str]) -> Option<String> {
    let bin_buf = paths::tailvision_bin();
    let bin = bin_buf.as_path();
    if !bin.is_file() {
        return Some(format!("server binary {} does not exist", bin.display()));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    for t in tools {
        if !std::env::split_paths(&path).any(|d| d.join(t).is_file()) {
            return Some(format!("`{t}` is not on PATH"));
        }
    }
    None
}

macro_rules! skip_unless_runnable {
    ($($tool:expr),*) => {
        if let Some(why) = missing_prerequisite(&[$($tool),*]) {
            eprintln!("SKIPPED {}: {why}", module_path!());
            return;
        }
    };
}

fn tmp_root(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let d = std::env::temp_dir().join(format!(
        "tv-picontract-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A script named `rpicam-vid` in `dir`. `body` runs after `-t` (ms) and
/// `--framerate` are parsed into `$t` and `$f`, and every argument is
/// appended to `args` in `dir`. Frames go to fd 3, timestamps to fd 4.
fn write_stand_in(dir: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("clip.bin"), CLIP).unwrap();
    let script = dir.join("rpicam-vid");
    std::fs::write(
        &script,
        format!(
            r##"#!/bin/sh
cd '{dir}' || exit 1
printf '%s\n' "$@" > args
t=2000; f=30
while [ $# -gt 0 ]; do
    case "$1" in
        -t) t=$2 ;;
        --framerate) f=$2 ;;
    esac
    shift
done
{body}
"##,
            dir = dir.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Writes `n` frames (a multiple of 30) at `f` fps, then exits 0.
fn emit(n: &str) -> String {
    format!(
        r##"n={n}
i=0
while [ "$i" -lt $((n/30)) ]; do cat clip.bin >&3; i=$((i+1)); done
echo "# timecode format v2" >&4
awk -v n="$n" -v f="$f" 'BEGIN{{for(i=0;i<n;i++) printf "%.3f\n", i*1000/f}}' >&4
exit 0"##
    )
}

/// Reads `mcp_key` from `<state>/config.json`, retrying until the file exists,
/// parses and has the key. The listener check is not proof the server wrote
/// it: the port is picked by bind-and-drop, so another process can take it
/// and answer the connect before this server has stored its key.
fn read_key(state: &Path, within: Duration) -> Result<String, String> {
    let file = state.join("config.json");
    let until = Instant::now() + within;
    loop {
        let last = match std::fs::read(&file) {
            Err(e) => format!("read: {e}"),
            Ok(b) => match serde_json::from_slice::<Value>(&b) {
                Err(e) => format!("parse: {e}"),
                Ok(v) => match v["mcp_key"].as_str() {
                    Some(k) if !k.is_empty() => return Ok(k.to_string()),
                    _ => "no mcp_key in it".to_string(),
                },
            },
        };
        if Instant::now() >= until {
            return Err(format!(
                "no access key in {} after {within:?} ({last})",
                file.display()
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn key_read_waits_for_a_late_and_partial_config() {
    let dir = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("pi-key-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("config.json");
    let w = std::thread::spawn({
        let f = f.clone();
        move || {
            std::thread::sleep(Duration::from_millis(100));
            std::fs::write(&f, b"{\"mcp_k").unwrap();
            std::thread::sleep(Duration::from_millis(100));
            std::fs::write(&f, br#"{"mcp_key":"abc"}"#).unwrap();
        }
    });
    let got = read_key(&dir, Duration::from_secs(10));
    w.join().unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(got.as_deref(), Ok("abc"));
}

#[test]
fn key_read_gives_up_with_a_clear_message() {
    let dir = Path::new("/nonexistent-tailvision-state");
    let e = read_key(dir, Duration::from_millis(100)).unwrap_err();
    assert!(
        e.contains("no access key in") && e.contains("config.json"),
        "{e}"
    );
}

/// A port nobody listens on right now. Another process can still take it
/// before the server binds; `Server::start_with` retries for that.
fn free_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

/// True when `127.0.0.1:port` answers as tailvision: the setup page refuses
/// a loopback peer with a message only this server sends.
fn is_tailvision(port: u16) -> bool {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else {
        return false;
    };
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let req =
        format!("GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if s.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut all = Vec::new();
    let _ = s.read_to_end(&mut all);
    all.starts_with(b"HTTP/1.1 403")
        && String::from_utf8_lossy(&all).contains("The setup page is reachable from")
}

struct Server {
    child: Child,
    port: u16,
    state: PathBuf,
    record_dir: PathBuf,
    log: PathBuf,
}

impl Server {
    /// `path` is the whole `PATH` the server runs with.
    fn start(root: &Path, path: &str) -> Server {
        Server::start_with(root, path, free_port)
    }

    /// Starts the server on the port `pick` returns, and again on a fresh
    /// one when it did not come up as ours (the port was taken between the
    /// pick and the bind: it exited, or something else answers there).
    fn start_with(root: &Path, path: &str, mut pick: impl FnMut() -> u16) -> Server {
        let mut last = String::new();
        for attempt in 1..=5 {
            match Server::try_start(root, path, pick()) {
                Ok(s) => return s,
                Err(e) => last = format!("attempt {attempt}: {e}"),
            }
        }
        panic!("the server did not start in 5 tries; {last}");
    }

    fn try_start(root: &Path, path: &str, port: u16) -> Result<Server, String> {
        let state = root.join("state");
        let record_dir = root.join("recordings");
        let log = root.join("server.log");
        // The Pi route is chosen by board and needs the Pi's encoder node:
        // name a Pi and give it a fake hardware root holding /dev/video11,
        // so the host (no device tree, or another board's) does not decide.
        let hw = root.join("hw");
        std::fs::create_dir_all(hw.join("dev")).unwrap();
        std::fs::write(hw.join("dev/video11"), b"").unwrap();
        // A failed earlier try may have left its files behind.
        std::fs::remove_dir_all(&state).ok();
        let logf = std::fs::File::create(&log).unwrap();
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
        s.wait_listening()?;
        Ok(s)
    }

    /// Waits until OUR server answers on the port: the child is still alive,
    /// it has stored its key, and the port answers as tailvision. A
    /// listener someone else bound on the port cannot pass that.
    fn wait_listening(&mut self) -> Result<(), String> {
        let until = Instant::now() + Duration::from_secs(30);
        while Instant::now() < until {
            if let Ok(Some(st)) = self.child.try_wait() {
                return Err(format!(
                    "the server exited ({st}) while starting:\n{}",
                    self.log_tail()
                ));
            }
            if read_key(&self.state, Duration::from_millis(0)).is_ok() && is_tailvision(self.port) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        Err(format!(
            "the server did not start listening:\n{}",
            self.log_tail()
        ))
    }

    fn key(&self) -> String {
        read_key(&self.state, Duration::from_secs(30)).unwrap_or_else(|e| {
            panic!("{e}\nserver log:\n{}", self.log_tail());
        })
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

    fn get(&self, path: &str) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let port = self.port;
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        write!(
            s,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\n\
             Accept: */*\r\nConnection: close\r\n\r\n",
            self.key()
        )
        .unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        let sep = all
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("HTTP header end");
        let head = String::from_utf8_lossy(&all[..sep]).to_string();
        let mut lines = head.lines();
        let status = lines
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|c| c.parse().ok())
            .expect("status line");
        let headers = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
            .collect();
        (status, headers, all[sep + 4..].to_vec())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The first port picked is already taken (by a listener that accepts, as a
/// stranger's would): the start must retry on a fresh port, not return early
/// against that listener or fail.
#[test]
fn start_survives_a_port_taken_before_the_server_binds() {
    let root = tmp_root("taken-port");
    let pi = root.join("pi-bin");
    std::fs::create_dir_all(&pi).unwrap();
    write_stand_in(&pi, &emit("1"));
    let squatter = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = squatter.local_addr().unwrap().port();
    let mut picks = vec![taken];
    let mut asked = 0;
    let server = Server::start_with(&root, &path_with(&pi), || {
        asked += 1;
        picks.pop().unwrap_or_else(free_port)
    });
    assert_ne!(server.port, taken);
    assert!(asked >= 2, "the taken port was not retried: asked {asked}");
    drop(squatter);
}

fn path_with(dir: &Path) -> String {
    format!(
        "{}:{}",
        dir.display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

/// A successful recording: the MP4 path and its stored report.
fn recorded(server: &Server, query: &str) -> (PathBuf, Value) {
    let (status, headers, body) = server.get(query);
    assert_eq!(
        status,
        200,
        "{query}: {}\n{}",
        String::from_utf8_lossy(&body),
        server.log_tail()
    );
    let id = headers
        .iter()
        .find(|(k, _)| k == "x-tailvision-recording")
        .map(|(_, v)| v.trim_matches('"').to_string())
        .expect("x-tailvision-recording header");
    let dir = server.record_dir.join(id);
    let report: Value =
        serde_json::from_slice(&std::fs::read(dir.join("report.json")).unwrap()).unwrap();
    (dir.join("video.mp4"), report)
}

#[test]
fn record_pi_stand_in_exiting_non_zero_names_the_failure() {
    skip_unless_runnable!("sh");
    let root = tmp_root("fail");
    let pi = root.join("pi");
    write_stand_in(
        &pi,
        "echo 'ERROR: *** no cameras available ***' >&2\nexit 3",
    );
    let server = Server::start(&root, &path_with(&pi));
    let (status, _, body) = server.get("/record.mp4?seconds=1&fps=30&crop=0&analyse=0");
    let text = String::from_utf8_lossy(&body).to_string();
    assert_ne!(
        status, 200,
        "a failed recording must not look like success: {text}"
    );
    assert!(
        text.contains("no cameras available"),
        "the reply must carry rpicam-vid's own message: {text}"
    );
    assert!(
        text.contains("no video recorded") || text.contains("rpicam-vid"),
        "the reply must say the recording failed: {text}"
    );
    // Nothing that looks like a finished recording is left behind.
    let mp4s = walk(&server.record_dir)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "mp4"))
        .count();
    assert_eq!(mp4s, 0, "a failed recording left an MP4");
    drop(server);
    let _ = std::fs::remove_dir_all(&root);
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

#[test]
fn record_pi_without_rpicam_vid_on_path_says_the_pi_cannot_record() {
    skip_unless_runnable!();
    let root = tmp_root("missing");
    // A PATH that holds no rpicam-vid (nor libcamera-vid) at all.
    let empty = root.join("empty-bin");
    std::fs::create_dir_all(&empty).unwrap();
    let server = Server::start(&root, empty.to_str().unwrap());
    let (status, _, body) = server.get("/record.mp4?seconds=1&fps=30&crop=0&analyse=0");
    let text = String::from_utf8_lossy(&body).to_string();
    assert_ne!(
        status, 200,
        "recording cannot succeed without rpicam-vid: {text}"
    );
    let lower = text.to_lowercase();
    assert!(
        lower.contains("rpicam-vid"),
        "must name the missing program: {text}"
    );
    assert!(
        lower.contains("cannot record")
            || lower.contains("needs")
            || lower.contains("not installed"),
        "must say the Pi cannot record without it: {text}"
    );
    drop(server);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn record_pi_short_stand_in_reports_the_real_duration_and_fps() {
    skip_unless_runnable!("sh", "cat", "awk");
    let root = tmp_root("short");
    let pi = root.join("pi");
    // Asked for 4 s at 30 fps (120 frames); delivers 30 frames, at 30 fps,
    // so one second of video.
    write_stand_in(&pi, &emit("30"));
    let server = Server::start(&root, &path_with(&pi));
    let (mp4, report) = recorded(&server, "/record.mp4?seconds=4&fps=30&crop=0&analyse=0");
    let end = &report["end"];
    assert_eq!(end["frames"].as_u64(), Some(30), "real frame count: {end}");
    let p = mp4_probe::probe(&mp4).expect("probe");
    assert_eq!(p.sample_count, 30, "the MP4 holds what arrived");
    assert!(
        (p.duration_s - 1.0).abs() <= 0.1,
        "the MP4 is {} s, not the requested 4 s",
        p.duration_s
    );
    assert!(
        (p.avg_fps - 30.0).abs() <= 0.6,
        "measured fps {} should be the real one",
        p.avg_fps
    );
    // The stored report states the real numbers next to the request, so an
    // agent can see 4 s were asked for and 1 s arrived.
    let mp4_report = &report["mp4"];
    let dur_s = mp4_report["duration_us"].as_f64().expect("mp4.duration_us") / 1e6;
    assert!(
        (dur_s - 1.0).abs() <= 0.1,
        "reported duration {dur_s} s, real 1 s"
    );
    let fps = mp4_report["avg_fps"].as_f64().expect("mp4.avg_fps");
    assert!((fps - 30.0).abs() <= 0.6, "reported fps {fps}");
    assert_eq!(report["request"]["seconds"].as_f64(), Some(4.0));
    drop(server);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn record_pi_mp4_has_the_requested_seconds() {
    skip_unless_runnable!("sh", "cat", "awk");
    let root = tmp_root("seconds");
    let pi = root.join("pi");
    write_stand_in(&pi, &emit("$((t*f/1000))"));
    let server = Server::start(&root, &path_with(&pi));
    let (mp4, report) = recorded(&server, "/record.mp4?seconds=3&fps=20&crop=0&analyse=0");
    // The stand-in was asked for exactly 3 s at 20 fps.
    let args = std::fs::read_to_string(pi.join("args")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    let after = |k: &str| {
        args.iter()
            .position(|a| *a == k)
            .and_then(|i| args.get(i + 1))
            .copied()
    };
    assert_eq!(after("-t"), Some("3000"), "rpicam-vid args: {args:?}");
    assert!(
        after("--framerate")
            .is_some_and(|v| v.parse::<f64>().is_ok_and(|v| (v - 20.0).abs() < 0.01)),
        "rpicam-vid args: {args:?}"
    );
    let p = mp4_probe::probe(&mp4).expect("probe");
    assert_eq!(p.codec, "avc1");
    assert_eq!(p.sample_count, 60, "3 s at 20 fps");
    assert!(
        (p.duration_s - 3.0).abs() <= 0.1,
        "MP4 is {} s",
        p.duration_s
    );
    assert!((p.avg_fps - 20.0).abs() <= 0.4, "MP4 is {} fps", p.avg_fps);
    assert_eq!(report["end"]["frames"].as_u64(), Some(60));
    drop(server);
    let _ = std::fs::remove_dir_all(&root);
}
