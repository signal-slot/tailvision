// SPDX-License-Identifier: MIT
//! The `record` reply as an agent reads it, end to end on the host with the
//! real tailvision binary and the recorder stand-ins:
//!
//! * events listed worst first (score descending), each with its frame
//!   number, time, raw score next to the p95 baseline, how many frames it
//!   lasts, its kind and the affected box (`- frame N t=Xs score S (Rx p95)
//!   K frame(s) kind box x,y wxh`), the same order in report.json and the
//!   sidecar;
//! * a contact sheet (`sheet-N.jpg`, the frames before, during and after the
//!   event) for each of the top events, in the reply as an image and on the
//!   recordings route, a JPEG under the size cap;
//! * a backend that hands over no analysis frames says plainly that there
//!   are no stills.
//!
//! LicheeRV: `src/bin/fake_cvi_still.rs` as `cvi-still` with injected
//! black, flash and tear frames. Raspberry Pi: a /bin/sh `rpicam-vid` on
//! `PATH`. With analysis asked for, the Pi route needs the Pi's V4L2 encoder
//! (`/dev/video11`, opened for real), which a host does not have, so it
//! falls back to rpicam-vid's own H.264 and no raw frames reach tailvision:
//! the reply must say so. The Pi analysis route with an injected glitch and
//! its sheets is covered by the unit test
//! `record_rpicam_analysis_route_finds_the_glitch_and_keeps_the_gap`
//! (src/record/rpicam_tests.rs), which can give the recorder a fake encoder.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_tailvision");
const FAKE_CVI: &str = env!("CARGO_BIN_EXE_fake_cvi_still");
const CLIP: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/mp4/clip_64x48_30f_gop15.h264"
);
const LICHEE: &str = "LicheeRv Nano";
const PI: &str = "Raspberry Pi Zero 2 W";

/// Events that get a sheet (src/record/mod.rs `SHEET_EVENTS`).
const SHEET_EVENTS: usize = 3;
/// Largest sheet (src/record/mod.rs `SHEET_MAX_BYTES`), at most
/// contact_sheet::DEFAULT_MAX_BYTES (120 KiB).
const SHEET_MAX_BYTES: usize = 40 * 1024;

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

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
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

/// One HTTP/1.1 request, `Connection: close`, read to EOF.
fn request(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Resp {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(90))).unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).unwrap();
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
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

/// The JSON-RPC answer with `id` in a JSON or SSE body.
fn rpc_answer(body: &str, id: u64) -> Value {
    if let Ok(v) = serde_json::from_str::<Value>(body.trim()) {
        return v;
    }
    body.lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
        .find(|v| v["id"] == id)
        .unwrap_or_else(|| panic!("no JSON-RPC answer {id} in {body:?}"))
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
    let path = base.join(format!("record-report-wire-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    WorkDir { path, own }
}

/// A stand-in rpicam-vid in `<dir>/bin`: the fixture clip to fd 3, 30
/// timestamps at 30 fps to fd 4, its arguments to `<dir>/rpicam-vid.args`.
fn fake_rpicam_vid(dir: &Path) {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let mut pts = String::from("# timecode format v2\\n");
    for i in 0..30 {
        pts += &format!("{:.3}\\n", f64::from(i) * 1000.0 / 30.0);
    }
    let script = bin.join("rpicam-vid");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\ncat '{CLIP}' >&3\nprintf '{pts}' >&4\n",
            dir.join("rpicam-vid.args").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// What the `record` tool returned.
struct Reply {
    is_error: bool,
    text: String,
    /// (mime type, bytes) of the image blocks.
    images: Vec<(String, Vec<u8>)>,
}

/// The server; Drop kills and reaps it and removes its directory.
struct Server {
    child: Child,
    port: u16,
    dir: PathBuf,
}

impl Server {
    /// `cvi_args`: Some(--csi-args) runs the fake cvi-still (LicheeRV).
    fn start(dir: &Path, model: &str, node: &str, cvi_args: Option<&str>) -> Server {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let hw = dir.join("hw");
        let p = hw.join(node);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "").unwrap();
        std::fs::create_dir_all(dir.join("state")).unwrap();
        let path = format!(
            "{}:{}",
            bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        for _ in 0..5 {
            let port = {
                let l = TcpListener::bind("127.0.0.1:0").unwrap();
                l.local_addr().unwrap().port()
            };
            let mut cmd = Command::new(BIN);
            cmd.arg("--bind")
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
                .arg(format!("--csi-args={}", cvi_args.unwrap_or("")))
                .env("PATH", &path)
                .env("TAILVISION_HW_ROOT", &hw)
                .env("TAILVISION_DT_MODEL", model)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::from(
                    std::fs::File::create(dir.join("tailvision.log")).unwrap(),
                ));
            if cvi_args.is_some() {
                let still = bin.join("cvi-still");
                if !still.exists() {
                    std::os::unix::fs::symlink(FAKE_CVI, &still).unwrap();
                }
                cmd.arg("--csi-still").arg(&still);
            }
            let mut child = cmd.spawn().expect("spawn tailvision");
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
                if TcpStream::connect(("127.0.0.1", port)).is_ok()
                    && child.try_wait().unwrap().is_none()
                    && Self::key_of(dir).is_some()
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

    fn key_of(dir: &Path) -> Option<String> {
        std::fs::read_to_string(dir.join("state").join("config.json"))
            .ok()
            .and_then(|c| serde_json::from_str::<Value>(&c).ok())
            .and_then(|v| v["mcp_key"].as_str().map(str::to_string))
    }

    fn key(&self) -> String {
        Self::key_of(&self.dir).expect("mcp_key")
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("tailvision.log")).unwrap_or_default()
    }

    fn get(&self, path: &str) -> Resp {
        let auth = format!("Bearer {}", self.key());
        request(self.port, "GET", path, &[("Authorization", &auth)], "")
    }

    /// Calls the MCP `record` tool with `args`.
    fn record_tool(&self, args: &str) -> Reply {
        let auth = format!("Bearer {}", self.key());
        let base = [
            ("Authorization", auth.as_str()),
            ("Accept", "application/json, text/event-stream"),
            ("Content-Type", "application/json"),
        ];
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"record_report_wire","version":"0"}}}"#;
        let r = request(self.port, "POST", "/mcp", &base, init);
        assert_eq!(r.status, 200, "{}", r.text());
        let sid = r.header("mcp-session-id").expect("session").to_string();
        let mut h = base.to_vec();
        h.push(("Mcp-Session-Id", sid.as_str()));
        let r = request(
            self.port,
            "POST",
            "/mcp",
            &h,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        );
        assert_eq!(r.status, 202, "{}", r.text());
        let call = format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"record","arguments":{args}}}}}"#
        );
        let r = request(self.port, "POST", "/mcp", &h, &call);
        assert_eq!(r.status, 200, "{}\nlog:\n{}", r.text(), self.log());
        let v = rpc_answer(&r.text(), 2);
        if let Some(e) = v.get("error") {
            return Reply {
                is_error: true,
                text: e["message"].as_str().unwrap_or_default().to_string(),
                images: Vec::new(),
            };
        }
        let res = &v["result"];
        let content = res["content"].as_array().expect("content");
        let text = content
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let images = content
            .iter()
            .filter(|c| c["type"] == "image")
            .map(|c| {
                let data = base64::engine::general_purpose::STANDARD
                    .decode(c["data"].as_str().expect("image data"))
                    .expect("base64 image");
                (c["mimeType"].as_str().unwrap_or_default().to_string(), data)
            })
            .collect();
        Reply {
            is_error: res["isError"] == true,
            text,
            images,
        }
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

/// The recording id named in a reply's `files:` line.
fn recording_id(text: &str) -> String {
    let files = text
        .lines()
        .find_map(|l| l.strip_prefix("files: "))
        .unwrap_or_else(|| panic!("no files line in:\n{text}"));
    files.split('/').next().unwrap().to_string()
}

/// One `- frame N t=Xs score S (Rx p95) ...` line of the reply.
#[derive(Debug)]
struct Line {
    frame: u32,
    t_s: f64,
    score: f64,
    ratio: f64,
    text: String,
}

fn event_lines(text: &str) -> Vec<Line> {
    text.lines()
        .filter(|l| l.starts_with("- frame "))
        .map(|l| {
            let word = |after: &str| {
                l.split(after)
                    .nth(1)
                    .and_then(|r| r.split([' ', 's', 'x']).next())
                    .unwrap_or_else(|| panic!("no {after:?} in {l}"))
                    .to_string()
            };
            Line {
                frame: word("- frame ").parse().unwrap(),
                t_s: word(" t=").parse().unwrap(),
                score: word(" score ").parse().unwrap(),
                ratio: word(" (").parse().unwrap(),
                text: l.to_string(),
            }
        })
        .collect()
}

/// A JPEG or PNG that decodes, not larger than `max` bytes.
fn check_image(what: &str, bytes: &[u8], max: usize) -> (u32, u32) {
    assert!(
        bytes.starts_with(&[0xFF, 0xD8]) || bytes.starts_with(b"\x89PNG"),
        "{what}: neither JPEG nor PNG"
    );
    assert!(bytes.len() <= max, "{what}: {} bytes > {max}", bytes.len());
    let img = image::load_from_memory(bytes).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(img.width() > 0 && img.height() > 0, "{what}");
    (img.width(), img.height())
}

fn sorted_desc(v: &[f64]) -> bool {
    v.windows(2).all(|w| w[0] >= w[1])
}

#[test]
fn lichee_reply_lists_events_worst_first_with_frames_box_and_sheets() {
    let dir = work_dir("lichee");
    // Three one-frame glitches of different strength in 3 s at 30 fps.
    let srv = Server::start(
        &dir,
        LICHEE,
        "dev/cvi_vc_enc0",
        Some("--fake-fast --fake-glitch tear@0.7,black@1.4,flash@2.1"),
    );
    let reply = srv.record_tool(r#"{"seconds":3}"#);
    assert!(!reply.is_error, "{}\nlog:\n{}", reply.text, srv.log());
    let text = &reply.text;
    let id = recording_id(text);
    let rec_dir = srv.dir.join("recordings").join(&id);

    // The text: worst first, each line complete.
    let lines = event_lines(text);
    assert!(lines.len() >= 2, "{text}");
    assert!(
        sorted_desc(&lines.iter().map(|l| l.score).collect::<Vec<_>>()),
        "events not worst first:\n{text}"
    );
    let p95: f64 = text
        .lines()
        .find_map(|l| {
            l.split(" p95 ")
                .nth(1)
                .filter(|_| l.starts_with("Analysis region"))
        })
        .unwrap_or_else(|| panic!("no baseline line in:\n{text}"))
        .trim()
        .parse()
        .unwrap();
    for l in &lines {
        assert!(
            l.text.contains(" frame ") || l.text.contains(" frames ") || l.text.contains("lasting"),
            "no duration: {}",
            l.text
        );
        assert!(l.text.contains(" box "), "no area box: {}", l.text);
        if p95 > 0.0 {
            // The raw score and its ratio to the baseline, both shown.
            assert!(
                (l.score / p95 - l.ratio).abs() <= 0.01 * l.ratio.max(1.0) + 0.01,
                "{} vs p95 {p95}",
                l.text
            );
        }
    }
    // The black and the flash frame are found, at their times.
    for t in [1.4, 2.1] {
        assert!(
            lines.iter().any(|l| (l.t_s - t).abs() < 0.05),
            "no event at {t} s:\n{text}"
        );
    }

    // report.json: the same order, frames and box per event, and the reply
    // JSON with the same events.
    let report: Value =
        serde_json::from_slice(&std::fs::read(rec_dir.join("report.json")).unwrap()).unwrap();
    let ev = report["glitch"]["events"].as_array().expect("events");
    assert_eq!(ev.len(), lines.len(), "{report}");
    let scores: Vec<f64> = ev.iter().map(|e| e["score"].as_f64().unwrap()).collect();
    assert!(sorted_desc(&scores), "{scores:?}");
    for (e, l) in ev.iter().zip(&lines) {
        assert_eq!(e["seq"], l.frame, "{e}");
        assert!(e["lasts_frames"].as_u64().is_some(), "{e}");
        let b = e["area_box"].as_array().expect("area_box");
        assert_eq!(b.len(), 4, "{e}");
        assert!(
            b[2].as_u64().unwrap() > 0 && b[3].as_u64().unwrap() > 0,
            "{e}"
        );
    }
    let rev = report["reply"]["analysis"]["events"]
        .as_array()
        .expect("reply events");
    assert_eq!(rev.len(), ev.len());
    for (r, e) in rev.iter().zip(ev) {
        assert_eq!(r["frame"], e["seq"]);
        assert!(r["frames"].as_u64().is_some());
        assert_eq!(r["area_box"], e["area_box"]);
    }

    // The sidecar: same order, area and stills per event.
    let side: Value =
        serde_json::from_slice(&std::fs::read(rec_dir.join("video.json")).unwrap()).unwrap();
    let sev = side["events"].as_array().expect("sidecar events");
    assert_eq!(sev.len(), ev.len());
    for (i, (s, e)) in sev.iter().zip(ev).enumerate() {
        assert_eq!(s["frame"], e["seq"]);
        assert_eq!(s["area"], e["area_box"]);
        let stills: Vec<&str> = s["stills"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(stills.contains(&format!("glitch-{}.jpg", i + 1).as_str()));
        if i < SHEET_EVENTS {
            assert_eq!(stills[0], format!("sheet-{}.jpg", i + 1), "{s}");
        } else {
            assert!(!stills.iter().any(|n| n.starts_with("sheet-")), "{s}");
        }
    }

    // A sheet per top event: named in the text, in the reply as an image,
    // served on the recordings route; JPEG under the cap.
    let top = ev.len().min(SHEET_EVENTS);
    assert_eq!(reply.images.len(), top, "{text}");
    for (i, (mime, data)) in reply.images.iter().enumerate() {
        assert_eq!(mime, "image/jpeg");
        check_image(&format!("reply image {}", i + 1), data, SHEET_MAX_BYTES);
    }
    for i in 1..=top {
        let name = format!("sheet-{i}.jpg");
        assert!(
            text.contains(&format!("  still: {id}/{name}")),
            "{name} not named:\n{text}"
        );
        let on_disk = std::fs::read(rec_dir.join(&name)).unwrap();
        let (w, h) = check_image(&name, &on_disk, SHEET_MAX_BYTES);
        // Before, glitch and after side by side (at least three tiles).
        assert!(w >= h, "{name}: {w}x{h}");
        let r = srv.get(&format!("/recordings/{id}/{name}"));
        assert_eq!(r.status, 200, "{}", r.text());
        assert_eq!(r.header("content-type"), Some("image/jpeg"));
        assert_eq!(r.body, on_disk);
    }
    assert!(!rec_dir.join(format!("sheet-{}.jpg", top + 1)).exists());
    // The reply's image caption names the event and the sheet's URL.
    assert!(
        text.contains("event 1 (") || reply.images.is_empty(),
        "{text}"
    );
}

#[test]
fn lichee_reply_without_events_has_no_sheets() {
    let dir = work_dir("quiet");
    let srv = Server::start(&dir, LICHEE, "dev/cvi_vc_enc0", Some("--fake-fast"));
    let reply = srv.record_tool(r#"{"seconds":2}"#);
    assert!(!reply.is_error, "{}\nlog:\n{}", reply.text, srv.log());
    let id = recording_id(&reply.text);
    let rec_dir = srv.dir.join("recordings").join(&id);
    let report: Value =
        serde_json::from_slice(&std::fs::read(rec_dir.join("report.json")).unwrap()).unwrap();
    let n = report["glitch"]["events"].as_array().map_or(0, Vec::len);
    // The moving bar may give weak events; whatever there is, the sheets
    // follow the events.
    assert_eq!(reply.images.len(), n.min(SHEET_EVENTS), "{}", reply.text);
    if n == 0 {
        assert!(reply.text.contains("No glitch found"), "{}", reply.text);
        assert!(!rec_dir.join("sheet-1.jpg").exists());
    }
}

#[test]
fn pi_without_analysis_frames_says_there_are_no_stills() {
    if Path::new("/dev/video11").exists() {
        eprintln!("skipped: this host has a /dev/video11, the Pi route would try it");
        return;
    }
    let dir = work_dir("pi");
    fake_rpicam_vid(&dir);
    let srv = Server::start(&dir, PI, "dev/video11", None);
    let reply = srv.record_tool(r#"{"seconds":1}"#);
    assert!(!reply.is_error, "{}\nlog:\n{}", reply.text, srv.log());
    let text = &reply.text;
    // rpicam-vid encoded the video itself: no raw frames, no analysis.
    let args = std::fs::read_to_string(dir.join("rpicam-vid.args")).unwrap();
    assert!(args.lines().any(|l| l == "h264"), "{args}");
    assert!(text.contains("glitch analysis: none"), "{text}");
    assert!(
        text.contains("event stills: none:") && text.contains("no analysis frames"),
        "the missing stills are not stated plainly:\n{text}"
    );
    assert!(
        text.contains("V4L2 H.264 encoder could not be used"),
        "the reason is not named:\n{text}"
    );
    assert!(reply.images.is_empty());
    let id = recording_id(text);
    let report: Value = serde_json::from_slice(
        &std::fs::read(srv.dir.join("recordings").join(&id).join("report.json")).unwrap(),
    )
    .unwrap();
    assert!(report["glitch"].is_null());
    assert!(
        report["sheet_notes"][0]
            .as_str()
            .is_some_and(|n| n.contains("no analysis frames")),
        "{report}"
    );
}
