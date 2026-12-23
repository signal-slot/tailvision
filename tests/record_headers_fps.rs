// SPDX-License-Identifier: MIT
//! c3: the frame rate that `GET /record.mp4` claims (headers, report.json)
//! is the frame rate of the MP4 it returns.
//!
//! Same host set-up as `record_fake_e2e.rs`: `--camera csi`, `--csi-still`
//! a symlink named `cvi-still` to `fake_cvi_still`, `--csi-args` for the
//! fake. The MP4 is parsed here with a small reader of its own (mvhd, mdhd,
//! stts), not with `mp4_probe`, so the check does not share code with the
//! writer's own reader.
//!
//! What the fake does with fps: it honours `--framerate` up to its mode
//! limit (56.02 fps wide, 120.12 fps fast), stamping frames at exactly
//! 1/fps. The server passes the requested fps through, so 30 and 50 come
//! back as asked. The record reply text is MCP-only (not reachable over
//! HTTP); the HTTP equivalents checked here are the headers and
//! report.json. Cases the record-wire item is expected to change (extra
//! report fields, caps/preflight wording, sidecar files) are not asserted.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_tailvision");
const FAKE: &str = env!("CARGO_BIN_EXE_fake_cvi_still");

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
    fn num(&self, name: &str) -> f64 {
        self.header(name)
            .unwrap_or_else(|| panic!("no {name} header in {:?}", self.headers))
            .parse()
            .unwrap_or_else(|e| panic!("{name}: {e}"))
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
        // Recording is chosen by board and needs its encoder node: name a
        // LicheeRV Nano and give it a fake hardware root with the VENC node,
        // as record_fake_e2e.rs does, so the host does not decide.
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
                        break;
                    }
                    panic!("tailvision exited early ({st}):\n{log}");
                }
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

/// A per-test directory. Under the compile-time `CARGO_TARGET_TMPDIR` when
/// that exists at run time (a host run); otherwise under
/// `std::env::temp_dir()` (which honours TMPDIR), where the guard removes
/// it on drop, panic or not. The compile-time path is never created.
struct WorkDir {
    path: PathBuf,
    own: bool,
}

impl std::ops::Deref for WorkDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if self.own {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

fn work_dir(tag: &str) -> WorkDir {
    let baked = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let own = !baked.is_dir();
    let base = if own {
        std::env::temp_dir()
    } else {
        baked.to_path_buf()
    };
    let path = base.join(format!("record-headers-fps-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    WorkDir { path, own }
}

// ---- a minimal MP4 reader: mvhd, mdhd, stts, stsz ------------------------

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}
fn be64(b: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(b[at..at + 8].try_into().unwrap())
}

/// Payload of the first box `name` found inside `data` (top level only).
fn find_box<'a>(data: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    let mut at = 0;
    while at + 8 <= data.len() {
        let mut size = be32(data, at) as u64;
        let mut head = 8;
        if size == 1 {
            size = be64(data, at + 8);
            head = 16;
        } else if size == 0 {
            size = (data.len() - at) as u64;
        }
        let end = at.checked_add(size as usize)?;
        if size < head as u64 || end > data.len() {
            return None;
        }
        if &data[at + 4..at + 8] == name {
            return Some(&data[at + head..end]);
        }
        at = end;
    }
    None
}

fn path<'a>(data: &'a [u8], names: &[&[u8; 4]]) -> &'a [u8] {
    let mut cur = data;
    for n in names {
        cur = find_box(cur, n)
            .unwrap_or_else(|| panic!("no {} box", String::from_utf8_lossy(&n[..])));
    }
    cur
}

/// (timescale, duration) of an mvhd/mdhd payload.
fn timescale_duration(p: &[u8]) -> (u32, u64) {
    if p[0] == 1 {
        (be32(p, 20), be64(p, 24))
    } else {
        (be32(p, 12), u64::from(be32(p, 16)))
    }
}

struct Mp4Fps {
    movie_s: f64,
    media_s: f64,
    /// Sum of stts deltas, in seconds.
    stts_s: f64,
    samples: u64,
    /// Mean fps from stts: samples / stts duration.
    mean_fps: f64,
    min_delta_s: f64,
    max_delta_s: f64,
}

fn read_mp4(bytes: &[u8]) -> Mp4Fps {
    let moov = find_box(bytes, b"moov").expect("moov");
    let (mts, mdur) = timescale_duration(path(moov, &[b"mvhd"]));
    let mdia = path(moov, &[b"trak", b"mdia"]);
    let (ts, dur) = timescale_duration(path(mdia, &[b"mdhd"]));
    let stbl = path(mdia, &[b"minf", b"stbl"]);
    let stts = path(stbl, &[b"stts"]);
    let n = be32(stts, 4) as usize;
    let (mut samples, mut ticks) = (0u64, 0u64);
    let (mut lo, mut hi) = (u64::MAX, 0u64);
    for i in 0..n {
        let count = u64::from(be32(stts, 8 + 8 * i));
        let delta = u64::from(be32(stts, 12 + 8 * i));
        samples += count;
        ticks += count * delta;
        if count > 0 {
            lo = lo.min(delta);
            hi = hi.max(delta);
        }
    }
    let stsz = path(stbl, &[b"stsz"]);
    let stsz_n = u64::from(be32(stsz, 8));
    let stsz_n = if be32(stsz, 4) == 0 {
        stsz_n
    } else {
        be32(stsz, 8).into()
    };
    assert_eq!(samples, stsz_n, "stts and stsz disagree on the frame count");
    let ts = f64::from(ts);
    Mp4Fps {
        movie_s: mdur as f64 / f64::from(mts),
        media_s: dur as f64 / ts,
        stts_s: ticks as f64 / ts,
        samples,
        // The last sample's duration is part of stts, so frames / time is
        // the rate a player sees.
        mean_fps: samples as f64 / (ticks as f64 / ts),
        min_delta_s: lo as f64 / ts,
        max_delta_s: hi as f64 / ts,
    }
}

// ---- the cases ------------------------------------------------------------

/// Record `seconds` at `fps` and check headers, report.json and the MP4
/// against each other. Returns the MP4's mean fps.
fn record_and_check(tag: &str, fps: u32, seconds: u32) -> f64 {
    let dir = work_dir(tag);
    let server = Server::start(&dir, "--fake-fast");
    let key = server.key();
    let r = get(
        server.port,
        &format!("/record.mp4?seconds={seconds}&fps={fps}"),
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
    assert_eq!(r.header("content-type"), Some("video/mp4"));
    let m = read_mp4(&r.body);

    let h_fps = r.num("x-tailvision-fps");
    let h_dur = r.num("x-tailvision-duration");
    let h_frames = r.num("x-tailvision-frames");
    let dropped = r.num("x-tailvision-dropped");
    let want = f64::from(fps);
    let period = 1.0 / want;
    let what = format!("{fps} fps, {seconds} s: headers {:?}", r.headers);

    // Headers vs MP4, within 2 %.
    assert!(
        (h_fps - m.mean_fps).abs() <= 0.02 * m.mean_fps,
        "header fps {h_fps} vs MP4 mean {:.3}: {what}",
        m.mean_fps
    );
    // The headers vs what was asked (the fake reaches 56 fps wide).
    assert!(
        (h_fps - want).abs() <= 0.02 * want,
        "header fps {h_fps} vs requested {want}: {what}"
    );
    assert!(
        (m.mean_fps - want).abs() <= 0.02 * want,
        "MP4 mean fps {:.3} vs requested {want}: {what}",
        m.mean_fps
    );
    // Frame count and duration.
    assert_eq!(h_frames as u64, m.samples, "{what}");
    assert!(
        (h_dur - m.stts_s).abs() <= period,
        "duration header: {what}"
    );
    assert!(
        (m.stts_s - f64::from(seconds)).abs() <= period,
        "MP4 lasts {:.3} s, asked {seconds} s: {what}",
        m.stts_s
    );
    assert!(
        (m.media_s - m.stts_s).abs() <= period,
        "mdhd vs stts: {what}"
    );
    assert!(
        (m.movie_s - m.stts_s).abs() <= period,
        "mvhd vs stts: {what}"
    );
    // No drops were injected, and the timing is constant at 1/fps.
    assert_eq!(dropped, 0.0, "{what}");
    assert!(
        (m.min_delta_s - period).abs() <= 0.1 * period
            && (m.max_delta_s - period).abs() <= 0.1 * period,
        "frame deltas {:.5}..{:.5} s vs period {period:.5}: {what}",
        m.min_delta_s,
        m.max_delta_s
    );

    // report.json: whichever fps/duration it names must agree as well.
    let id = r
        .header("x-tailvision-recording")
        .expect("recording id")
        .to_string();
    let rec_dir = server.dir.join("recordings").join(id);
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(rec_dir.join("report.json")).unwrap()).unwrap();
    let mut seen = 0;
    for (ptr, name) in [
        ("/info/fps", "info.fps"),
        ("/info/measured_fps", "info.measured_fps"),
        ("/glitch/fps", "glitch.fps"),
    ] {
        if let Some(v) = report.pointer(ptr).and_then(|v| v.as_f64()) {
            seen += 1;
            assert!(
                (v - m.mean_fps).abs() <= 0.02 * m.mean_fps,
                "report {name} {v} vs MP4 {:.3}",
                m.mean_fps
            );
        }
    }
    eprintln!(
        "fps {fps}: MP4 mean {:.3} fps, {:.3} s, {} frames; header {h_fps}; report fps fields seen: {seen}",
        m.mean_fps, m.stts_s, m.samples
    );
    m.mean_fps
}

#[test]
fn fps_30_matches_headers_and_mp4() {
    let f = record_and_check("fps30", 30, 6);
    assert!((f - 30.0).abs() < 0.6);
}

#[test]
fn fps_50_matches_headers_and_mp4() {
    // Above the wide mode's 56 fps limit the fake would clamp; 50 is
    // inside it, so the rate asked is the rate delivered.
    let f = record_and_check("fps50", 50, 6);
    assert!((f - 50.0).abs() < 1.0);
}
