// SPDX-License-Identifier: MIT
//! End to end on the host: the real tailvision binary records through
//! `GET /record.mp4` with `src/bin/fake_cvi_still.rs` standing in for
//! cvi-still, and the glitch finder finds the glitches the fake injects.
//!
//! How the recorder is swapped: tailvision picks the LicheeRV recorder when
//! the still program (`--csi-still`) ends in `cvi-still`
//! (`record::select`), so the test links `<tmp>/bin/cvi-still` to the fake
//! and passes that path, with `TAILVISION_DT_MODEL` naming a LicheeRV Nano
//! and `TAILVISION_HW_ROOT` a fake tree holding its VENC node (record_caps
//! checks both), and `--camera csi` (the fake answers no
//! `--list-cameras`). `--csi-args` reach the recorder's command line
//! (`Plan::extra_args`), which is how the fake's `--fake-glitch`,
//! `--fake-drop` and `--fake-fast` get in. The fake's still capture is no
//! JPEG, so the screen is not found and the whole frame is analysed (a
//! warning in report.json). State and recordings live under
//! `CARGO_TARGET_TMPDIR` (on disk, not tmpfs) when that compile-time path
//! exists at run time; otherwise (an executable run on another machine, as
//! root on a board) under `std::env::temp_dir()`, which honours TMPDIR, and
//! the per-test dir is removed on drop, passing or panicking. The
//! compile-time path is never created.

#![allow(dead_code)]

#[path = "../src/mp4_probe.rs"]
mod mp4_probe;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_tailvision");
const FAKE: &str = env!("CARGO_BIN_EXE_fake_cvi_still");

/// Injected glitches: (kind given to the fake, second).
const GLITCHES: [(&str, f64); 3] = [("black", 2.0), ("flash", 5.5), ("tear", 8.1)];
/// Frames the fake leaves out, and from which second.
const DROP: (u32, f64) = (3, 4.0);

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Resp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn dechunk(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(p) = rest.windows(2).position(|w| w == b"\r\n") {
        let size = std::str::from_utf8(&rest[..p])
            .ok()
            .and_then(|s| usize::from_str_radix(s.split(';').next().unwrap().trim(), 16).ok())
            .unwrap_or(0);
        rest = &rest[p + 2..];
        if size == 0 || rest.len() < size {
            out.extend_from_slice(&rest[..rest.len().min(size)]);
            break;
        }
        out.extend_from_slice(&rest[..size]);
        rest = rest.get(size + 2..).unwrap_or(&[]);
    }
    out
}

/// One HTTP/1.1 GET with `Connection: close`, read to EOF.
fn get(port: u16, path: &str, key: &str, timeout: Duration) -> Resp {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.set_read_timeout(Some(timeout)).unwrap();
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
         Authorization: Bearer {key}\r\n\r\n"
    );
    s.write_all(req.as_bytes()).unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).expect("read the answer");
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no header end in {:?}", String::from_utf8_lossy(&raw)));
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .expect("status line");
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let mut body = raw[split + 4..].to_vec();
    if headers.iter().any(|(k, v)| {
        k.eq_ignore_ascii_case("transfer-encoding") && v.eq_ignore_ascii_case("chunked")
    }) {
        body = dechunk(&body);
    }
    Resp {
        status,
        headers,
        body,
    }
}

/// The server; Drop kills and reaps it and removes its directory.
struct Server {
    child: Child,
    port: u16,
    dir: PathBuf,
}

impl Server {
    fn start(dir: &Path, csi_args: &str) -> Server {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let still = bin.join("cvi-still");
        std::os::unix::fs::symlink(FAKE, &still).expect("link cvi-still to the fake");
        // record_caps wants a LicheeRV Nano with its VENC node: name the
        // board and give it a fake device tree.
        let hw = dir.join("hw");
        std::fs::create_dir_all(hw.join("dev")).unwrap();
        std::fs::write(hw.join("dev/cvi_vc_enc0"), b"").unwrap();
        for _ in 0..5 {
            let port = {
                let l = TcpListener::bind("127.0.0.1:0").unwrap();
                l.local_addr().unwrap().port()
            };
            let mut child = Command::new(BIN)
                .arg("--bind")
                .arg(format!("127.0.0.1:{port}"))
                .arg("--state-dir")
                .arg(dir.join("state"))
                .arg("--record-dir")
                .arg(dir.join("recordings"))
                .args(["--no-hotspot", "--no-led", "--no-gadget"])
                .args(["--status-file", ""])
                .arg("--hotspot-password-file")
                .arg(dir.join("hotspot-password"))
                .arg("--wifi-country-file")
                .arg(dir.join("wifi-country"))
                .args(["--wifi-iface", "tvtest-nonexistent0"])
                .arg("--device")
                .arg(dir.join("no-video-device"))
                .args(["--camera", "csi", "--csi-settle-ms", "100"])
                .arg("--csi-still")
                .arg(&still)
                .arg(format!("--csi-args={csi_args}"))
                .env("TAILVISION_DT_MODEL", "LicheeRv Nano")
                .env("TAILVISION_HW_ROOT", &hw)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::from(
                    std::fs::File::create(dir.join("tailvision.log")).unwrap(),
                ))
                .spawn()
                .expect("spawn tailvision");
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                if let Some(st) = child.try_wait().unwrap() {
                    let log =
                        std::fs::read_to_string(dir.join("tailvision.log")).unwrap_or_default();
                    if log.contains("Address already in use") {
                        break; // lost the port race: retry
                    }
                    panic!("tailvision exited early ({st}):\n{log}");
                }
                // config.json is written before the bind, so it proves the
                // listener on this port is ours.
                if TcpStream::connect(("127.0.0.1", port)).is_ok()
                    && dir.join("state").join("config.json").is_file()
                    && child.try_wait().unwrap().is_none()
                {
                    return Server {
                        child,
                        port,
                        dir: dir.to_path_buf(),
                    };
                }
                assert!(Instant::now() < deadline, "tailvision never listened");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        panic!("could not get a free port");
    }

    fn key(&self) -> String {
        let path = self.dir.join("state").join("config.json");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let key = std::fs::read_to_string(&path)
                .ok()
                .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
                .and_then(|v| v["mcp_key"].as_str().map(str::to_string));
            if let Some(k) = key {
                return k;
            }
            assert!(
                Instant::now() < deadline,
                "no mcp_key in {}",
                path.display()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("tailvision.log")).unwrap_or_default()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

/// Base directory for the per-test dirs: the compile-time
/// `CARGO_TARGET_TMPDIR` when it exists at run time (on disk, not tmpfs),
/// else `std::env::temp_dir()` (honours TMPDIR), e.g. for an executable run
/// on a board. The compile-time path is never created.
fn base_dir() -> (PathBuf, bool) {
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    if target.is_dir() {
        (target, false)
    } else {
        (std::env::temp_dir(), true)
    }
}

/// The per-test directory. In the TMPDIR fallback it is removed on drop,
/// whether the test passed or panicked; under CARGO_TARGET_TMPDIR a failing
/// run keeps it for inspection (the `Server` drop handles the passing case).
struct WorkDir {
    path: PathBuf,
    cleanup: bool,
}

impl std::ops::Deref for WorkDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if self.cleanup {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

fn work_dir(tag: &str) -> WorkDir {
    let (base, cleanup) = base_dir();
    let dir = base.join(format!("record-fake-e2e-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    WorkDir { path: dir, cleanup }
}

#[test]
fn record_mp4_finds_the_injected_glitches() {
    let glitch_arg = GLITCHES
        .iter()
        .map(|(k, t)| format!("{k}@{t}"))
        .collect::<Vec<_>>()
        .join(",");
    let csi_args = format!(
        "--fake-fast --fake-glitch {glitch_arg} --fake-drop {}@{}",
        DROP.0, DROP.1
    );
    let wd = work_dir("glitches");
    let server = Server::start(&wd, &csi_args);
    let key = server.key();
    let r = get(
        server.port,
        "/record.mp4?seconds=10&fps=30",
        &key,
        Duration::from_secs(90),
    );
    assert_eq!(
        r.status,
        200,
        "body: {}\nlog:\n{}",
        String::from_utf8_lossy(&r.body),
        server.log()
    );
    let num = |name: &str| -> f64 {
        r.header(name)
            .unwrap_or_else(|| panic!("no {name} header in {:?}", r.headers))
            .parse()
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    assert_eq!(r.header("content-type"), Some("video/mp4"));
    let id = r
        .header("x-tailvision-recording")
        .expect("recording id")
        .to_string();
    let rec_dir = server.dir.join("recordings").join(&id);

    // The MP4 the client got parses, lasts about 10 s, and its frame rate
    // is the one the headers name.
    let got = server.dir.join("got.mp4");
    std::fs::write(&got, &r.body).unwrap();
    let m = mp4_probe::probe(&got).unwrap_or_else(|e| panic!("downloaded MP4: {e}"));
    assert_eq!(m.codec, "avc1", "{m:?}");
    assert!((m.duration_s - 10.0).abs() < 0.2, "duration {m:?}");
    let fps = num("x-tailvision-fps");
    assert!((m.avg_fps - fps).abs() < 0.05, "fps header {fps} vs {m:?}");
    assert!((fps - 30.0 * 297.0 / 300.0).abs() < 0.2, "fps header {fps}");
    assert!((num("x-tailvision-duration") - m.duration_s).abs() < 0.01);
    assert_eq!(num("x-tailvision-frames") as u32, m.sample_count);
    assert_eq!(num("x-tailvision-size") as usize, r.body.len());
    assert_eq!(std::fs::read(rec_dir.join("video.mp4")).unwrap(), r.body);

    // The dropped frames stay a gap in time (variable frame timing), not a
    // retimed constant rate.
    assert_eq!(
        num("x-tailvision-dropped") as u32,
        DROP.0,
        "{:?}",
        r.headers
    );
    assert_eq!(m.sample_count, 300 - DROP.0, "{m:?}");
    let period = 1.0 / 30.0;
    assert!((m.min_frame_delta_s - period).abs() < 0.002, "{m:?}");
    let gap = period * f64::from(DROP.0 + 1);
    assert!((m.max_frame_delta_s - gap).abs() < 0.002, "{m:?}");

    if let Some(f) = ffprobe(&got) {
        assert_eq!(f["codec_name"], "h264", "{f}");
        let n: u32 = f["nb_frames"].as_str().unwrap().parse().unwrap();
        assert_eq!(n, m.sample_count, "{f}");
        let d: f64 = f["duration"].as_str().unwrap().parse().unwrap();
        assert!((d - m.duration_s).abs() < 0.1, "{f}");
    } else {
        eprintln!("ffprobe not on PATH: checked with mp4_probe only");
    }

    // report.json: the three injected glitches, at their times, with kinds
    // that fit; anything else it lists is below the glitch line.
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(rec_dir.join("report.json")).unwrap()).unwrap();
    let pretty = serde_json::to_string_pretty(&report).unwrap();
    let g = &report["glitch"];
    assert_eq!(g["dropped"].as_u64(), Some(u64::from(DROP.0)), "{pretty}");
    let height = report["info"]["analysis"][5]
        .as_f64()
        .expect("analysis height") as f32;
    let events = g["events"].as_array().expect("events");
    assert_eq!(num("x-tailvision-glitch-events") as usize, events.len());
    let mut found = vec![false; GLITCHES.len()];
    for e in events {
        let t = e["t_s"].as_f64().unwrap();
        let class = e["class"].as_str().unwrap();
        let bright = e["brightness_delta"].as_f64().unwrap();
        let what = format!("event at {t:.3} s ({class}): {e}");
        let Some(k) = GLITCHES
            .iter()
            .position(|(_, at)| (t - at).abs() < 1.5 * period)
        else {
            assert_eq!(e["glitch"], false, "unexpected glitch, {what}");
            continue;
        };
        assert!(!found[k], "two events for {:?}: {what}", GLITCHES[k]);
        found[k] = true;
        assert_eq!(e["glitch"], true, "{what}");
        assert_eq!(e["frames"], 1, "one-frame event, {what}");
        assert!(e["score"].as_f64().unwrap() >= g["glitch_threshold"].as_f64().unwrap());
        match GLITCHES[k].0 {
            "black" => {
                assert!(matches!(class, "black" | "dip"), "{what}");
                assert!(bright < 0.0, "{what}");
            }
            "flash" => {
                assert!(matches!(class, "blank" | "rise"), "{what}");
                assert!(bright > 0.0, "{what}");
            }
            "tear" => {
                // The fake shifts the lower half; over its grey background
                // only the moving bar changes, so the classifier may call it
                // local rather than tear: it must sit in the lower half.
                assert!(
                    matches!(class, "tear" | "shift" | "band" | "local"),
                    "{what}"
                );
                let rows = e["rows_affected"].as_f64().unwrap();
                assert!(rows <= 0.6, "{what}");
                let y = e["bbox"][1].as_f64().unwrap() as f32;
                assert!(
                    y >= 0.4 * height,
                    "change starts at row {y} of {height}: {what}"
                );
            }
            _ => unreachable!(),
        }
        // Its still: before / glitch / after, a JPEG beside the report.
        let still = e["still"].as_str().expect("still name");
        let jpg = std::fs::read(rec_dir.join(still)).unwrap();
        assert!(jpg.starts_with(&[0xFF, 0xD8]), "{still} is no JPEG");
    }
    for (k, hit) in found.iter().enumerate() {
        assert!(hit, "no event for {:?}:\n{pretty}", GLITCHES[k]);
    }
}

/// ffprobe's first video stream (codec, frames, duration), when ffprobe is on PATH.
fn ffprobe(path: &Path) -> Option<serde_json::Value> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-count_frames"])
        .args(["-show_entries", "stream=codec_name,nb_frames,duration"])
        .args(["-of", "json"])
        .arg(path)
        .output()
        .ok()?;
    assert!(
        out.status.success(),
        "ffprobe: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    Some(v["streams"][0].clone())
}
