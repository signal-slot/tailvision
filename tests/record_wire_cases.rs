// SPDX-License-Identifier: MIT
//! The record path with its helpers wired in, end to end on the host: the
//! real tailvision binary records through the MCP `record` tool and GET
//! /record.mp4 with stand-ins for the recorder programs.
//!
//! * LicheeRV: `src/bin/fake_cvi_still.rs` linked as `<tmp>/bin/cvi-still`
//!   and given as `--csi-still` (record-fake-e2e's recipe).
//! * Raspberry Pi: a /bin/sh `rpicam-vid` on `PATH` that writes the 64x48
//!   fixture clip to fd 3 and its timestamps to fd 4 (the video-only route,
//!   `analyse=false`, which needs no V4L2 encoder).
//!
//! The board comes from `TAILVISION_DT_MODEL`, the encoder's device nodes
//! from a fake tree named by `TAILVISION_HW_ROOT` (record_caps'
//! `hw_encoder_present`). The saved camera lock (2 ms, gain 1.0 in
//! config.json) is far darker than full-frame exposure, so the exposure
//! plan must warn that the picture will be overexposed. The stand-ins'
//! H.264 is 64x48 while the mode claims more, so the SPS check must say so.

#[path = "../src/record_meta.rs"]
#[allow(dead_code)]
mod record_meta;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use record_meta::RecordMeta;

#[path = "support/paths.rs"]
mod paths;

fn clip() -> std::path::PathBuf {
    paths::repo("tests/fixtures/mp4/clip_64x48_30f_gop15.h264")
}

const LICHEE: &str = "LicheeRv Nano";
const PI: &str = "Raspberry Pi Zero 2 W";
/// A model that matches no board (a non-empty value wins over the device tree).
const NO_BOARD: &str = "Acme Generic Host";
/// The saved lock: a short shutter at gain 1.0.
const CONFIG: &str = r#"{"camera_lock":{"shutter_us":2000,"gain":1.0}}"#;

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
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
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

/// The JSON-RPC answer with `id` in a JSON or SSE body.
fn rpc_answer(body: &str, id: u64) -> serde_json::Value {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(body.trim()) {
        return v;
    }
    body.lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .filter_map(|d| serde_json::from_str::<serde_json::Value>(d.trim()).ok())
        .find(|v| v["id"] == id)
        .unwrap_or_else(|| panic!("no JSON-RPC answer {id} in {body:?}"))
}

/// How a test server is set up.
struct Setup<'a> {
    /// `TAILVISION_DT_MODEL`; None leaves the host's own device tree.
    model: Option<&'a str>,
    /// Device nodes created under the fake `TAILVISION_HW_ROOT`.
    nodes: &'a [&'a str],
    /// `--csi-still`: the fake cvi-still (LicheeRV) or the default.
    cvi: bool,
    csi_args: &'a str,
}

/// The server; Drop kills and reaps it and removes its directory.
struct Server {
    child: Child,
    port: u16,
    dir: PathBuf,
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
    let path = base.join(format!("record-wire-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    WorkDir { path, own }
}

/// A stand-in rpicam-vid in `<dir>/bin`: the fixture clip to fd 3, 30
/// timestamps at 30 fps to fd 4.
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
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\ncat '{}' >&3\nprintf '{pts}' >&4\n",
            dir.join("rpicam-vid.args").display(),
            clip().display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl Server {
    fn start(dir: &Path, s: &Setup) -> Server {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let hw = dir.join("hw");
        for n in s.nodes {
            let p = hw.join(n);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::write(dir.join("state").join("config.json"), CONFIG).unwrap();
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
            let mut cmd = Command::new(paths::tailvision_bin());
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
                .arg(format!("--csi-args={}", s.csi_args))
                .env("PATH", &path)
                .env("TAILVISION_HW_ROOT", &hw)
                .env_remove("TAILVISION_DT_MODEL")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::from(
                    std::fs::File::create(dir.join("tailvision.log")).unwrap(),
                ));
            if let Some(m) = s.model {
                cmd.env("TAILVISION_DT_MODEL", m);
            }
            if s.cvi {
                let still = bin.join("cvi-still");
                if !still.exists() {
                    std::os::unix::fs::symlink(paths::fake_cvi_still_bin(), &still).unwrap();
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
            .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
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

    /// Calls the MCP `record` tool with `args`; returns (is_error, text).
    fn record_tool(&self, args: &str) -> (bool, String) {
        let auth = format!("Bearer {}", self.key());
        let base = [
            ("Authorization", auth.as_str()),
            ("Accept", "application/json, text/event-stream"),
            ("Content-Type", "application/json"),
        ];
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"record_wire","version":"0"}}}"#;
        let r = request(self.port, "POST", "/mcp", &base, init);
        assert_eq!(r.status, 200, "{}", r.body);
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
        assert_eq!(r.status, 202, "{}", r.body);
        let call = format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"record","arguments":{args}}}}}"#
        );
        let r = request(self.port, "POST", "/mcp", &h, &call);
        assert_eq!(r.status, 200, "{}\nlog:\n{}", r.body, self.log());
        let v = rpc_answer(&r.body, 2);
        if let Some(e) = v.get("error") {
            return (true, e["message"].as_str().unwrap_or_default().to_string());
        }
        let res = &v["result"];
        let text = res["content"]
            .as_array()
            .expect("content")
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        (res["isError"] == true, text)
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

/// What every successful reply must carry, and the sidecar beside the MP4.
fn check_recording(srv: &Server, text: &str, board: &str) -> (PathBuf, RecordMeta) {
    for want in [
        // exposure_plan: describe() on the camera line, its warning
        "full-frame plan: exposure ",
        "warning: exposure: the image will be overexposed",
        // h264_sps: the stand-in stream is 64x48, the mode claims more
        "warning: encoder stream differs from the mode: size 64x48 != claimed",
        // record_meta: the sidecar is named
        "/video.json",
    ] {
        assert!(text.contains(want), "missing {want:?} in:\n{text}");
    }
    let id = recording_id(text);
    let rec_dir = srv.dir.join("recordings").join(&id);
    assert!(rec_dir.join("video.mp4").is_file());
    let side = rec_dir.join("video.json");
    let meta = RecordMeta::read(&side).unwrap_or_else(|e| panic!("{}: {e}", side.display()));
    assert_eq!(meta.version, 1);
    assert_eq!(meta.board, board);
    assert_eq!(meta.mp4, "video.mp4");
    assert_eq!((meta.width, meta.height), (64, 48));
    assert!(meta.frames > 0);
    assert!(meta.duration_s > 0.0);
    assert!(meta.started_utc.ends_with('Z'), "{}", meta.started_utc);
    assert!(
        meta.notes.iter().any(|n| n.contains("overexposed")),
        "{:?}",
        meta.notes
    );
    // No temp file left behind.
    let leftovers: Vec<_> = std::fs::read_dir(&rec_dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".tmp") || n.ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    // The sidecar is served like report.json.
    let r = srv.get(&format!("/recordings/{id}/video.json"));
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.header("content-type"), Some("application/json"));
    (rec_dir, meta)
}

#[test]
fn lichee_record_reply_carries_exposure_sps_and_sidecar() {
    let dir = work_dir("lichee");
    // A recording a crashed tailvision left half-written: startup removes
    // the partial file and its emptied directory, nothing else.
    let stale = dir.join("recordings").join("20260101-000000-000");
    std::fs::create_dir_all(&stale).unwrap();
    std::fs::write(stale.join("video.mp4.part"), b"partial").unwrap();
    let kept = dir.join("recordings").join("20260101-000000-001");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("video.mp4"), b"done").unwrap();

    let srv = Server::start(
        &dir,
        &Setup {
            model: Some(LICHEE),
            nodes: &["dev/cvi_vc_enc0"],
            cvi: true,
            csi_args: "--fake-fast --fake-glitch black@1.0",
        },
    );
    assert!(!stale.exists(), "partial recording left:\n{}", srv.log());
    assert!(kept.join("video.mp4").is_file());

    // fps 30 pins the full 2304x1296 mode; the default is the fastest mode.
    let (err, text) = srv.record_tool(r#"{"seconds":2,"fps":30}"#);
    assert!(!err, "{text}\nlog:\n{}", srv.log());
    let (rec_dir, meta) = check_recording(&srv, &text, "LicheeRvNano");
    assert!(
        text.contains("/video.scores.csv"),
        "score CSV not named:\n{text}"
    );
    // The fake: 30 fps (2 s), the 1536x864 frame it claims, the analysed
    // whole frame (its still is no JPEG, so no screen was found).
    assert_eq!(meta.sensor_mode, "2304x1296");
    assert!((meta.fps_nominal - 30.0).abs() < 0.01, "{meta:?}");
    assert_eq!(meta.frames, 60);
    assert_eq!(meta.exposure_us, Some(33_333 - 640));
    assert!(meta.region.is_some());
    assert!(!meta.events.is_empty(), "{meta:?}");
    let ev = &meta.events[0];
    assert!((ev.t_s - 1.0).abs() < 0.05, "{ev:?}");
    // The top event's contact sheet, then its four-panel still.
    assert_eq!(
        ev.stills,
        vec!["sheet-1.jpg".to_string(), "glitch-1.jpg".to_string()]
    );
    assert!(meta.baseline.is_some());

    // The score CSV: a header and one row per analysed frame.
    let csv = std::fs::read_to_string(rec_dir.join("video.scores.csv")).unwrap();
    let mut lines = csv.lines();
    assert_eq!(
        lines.next(),
        Some("frame,t_ms,dropped_before,mean_luma,mean_abs_diff,event")
    );
    assert_eq!(lines.count(), 60);
    let r = srv.get(&format!(
        "/recordings/{}/video.scores.csv",
        rec_dir.file_name().unwrap().to_string_lossy()
    ));
    assert_eq!(r.status, 200);
    assert_eq!(r.header("content-type"), Some("text/csv"));

    // report.json names the new files and the scene-motion state.
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(rec_dir.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["sidecar"], "video.json");
    assert_eq!(report["scores_csv"], "video.scores.csv");
    assert!(report["exposure_plan"].as_str().is_some());
    assert!(
        report["scene_motion"]["not_checked"].is_string(),
        "{report}"
    );
}

#[test]
fn pi_record_reply_carries_exposure_sps_and_sidecar() {
    let dir = work_dir("pi");
    fake_rpicam_vid(&dir);
    let srv = Server::start(
        &dir,
        &Setup {
            model: Some(PI),
            nodes: &["dev/video11"],
            cvi: false,
            csi_args: "",
        },
    );
    // fps 30 pins the mode; the default is the fastest one (56 fps).
    let (err, text) = srv.record_tool(r#"{"seconds":1,"fps":30,"analyse":false}"#);
    assert!(!err, "{text}\nlog:\n{}", srv.log());
    let (_, meta) = check_recording(&srv, &text, "RaspberryPi");
    assert!(text.contains("glitch analysis: none"), "{text}");
    // No analysis on the video-only route: no score CSV, no events.
    assert!(!text.contains("video.scores.csv"), "{text}");
    assert!(meta.events.is_empty() && meta.baseline.is_none());
    assert_eq!(meta.frames, 30);
    assert!((meta.fps_nominal - 30.0).abs() < 0.01, "{meta:?}");
    let args = std::fs::read_to_string(dir.join("rpicam-vid.args")).unwrap();
    assert!(args.lines().any(|l| l == "h264"), "{args}");
}

#[test]
fn caps_refusals_are_plain_in_the_tool_reply_and_the_http_error() {
    // A LicheeRV whose VENC driver is not loaded.
    let wd_no_venc = work_dir("no-venc");
    let srv = Server::start(
        &wd_no_venc,
        &Setup {
            model: Some(LICHEE),
            nodes: &[],
            cvi: true,
            csi_args: "--fake-fast",
        },
    );
    let (err, text) = srv.record_tool(r#"{"seconds":1}"#);
    assert!(err, "{text}");
    assert!(
        text.contains("it has no hardware H.264 encoder here"),
        "{text}"
    );
    let r = srv.get("/record.mp4?seconds=1");
    assert!(r.status >= 400, "{}", r.status);
    assert!(
        r.body.contains("it has no hardware H.264 encoder here"),
        "{}",
        r.body
    );
    assert!(!srv.dir.join("recordings").read_dir().is_ok_and(|mut d| {
        d.any(|e| e.is_ok_and(|e| e.file_type().is_ok_and(|t| t.is_dir())))
    }));
    drop(srv);

    // A host that is no known board.
    let wd_no_board = work_dir("no-board");
    let srv = Server::start(
        &wd_no_board,
        &Setup {
            model: Some(NO_BOARD),
            nodes: &["dev/cvi_vc_enc0"],
            cvi: true,
            csi_args: "--fake-fast",
        },
    );
    let r = srv.get("/record.mp4?seconds=1");
    assert!(r.status >= 400, "{}", r.status);
    assert!(
        r.body
            .contains("could not tell which board it is running on"),
        "{}",
        r.body
    );
    drop(srv);

    // A Pi without rpicam-vid.
    let wd_no_vid = work_dir("no-vid");
    let srv = Server::start(
        &wd_no_vid,
        &Setup {
            model: Some(PI),
            nodes: &["dev/video11"],
            cvi: false,
            csi_args: "",
        },
    );
    let (err, text) = srv.record_tool(r#"{"seconds":1,"fps":30,"analyse":false}"#);
    assert!(err, "{text}");
    assert!(
        text.contains("the rpicam-vid program is not installed"),
        "{text}"
    );
}

/// Regression guard for 99cdb0d. The "no known board" step used to leave
/// `TAILVISION_DT_MODEL` unset, so the server read the host's real
/// /proc/device-tree/model: on a LicheeRV Nano or a Pi that is a known board
/// and the reply was that board's message, not the unknown-board one. A host
/// cannot fake /proc/device-tree, so this checks the step's setup instead: no
/// `Setup` may leave the model to the device tree, and the unknown-board step
/// must pass a model naming neither a Pi nor a LicheeRV Nano.
#[test]
fn no_known_board_step_does_not_depend_on_the_host_device_tree() {
    let src = std::fs::read_to_string(Path::new(file!()).file_name().map_or_else(
        || PathBuf::from(file!()),
        |n| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(n),
    ))
    .expect("read this test file");
    // Built from pieces so this test's own text is not matched.
    let unset = ["model:", " None"].concat();
    let marker = ["A host that is no", " known board."].concat();

    let unpinned: Vec<usize> = src
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with(&unset))
        .map(|(i, _)| i + 1)
        .collect();
    assert!(
        unpinned.is_empty(),
        "Setup leaves the model to the host's /proc/device-tree/model (a known board \
         on a LicheeRV Nano or Pi) at line(s) {unpinned:?}; pass a model no board matches"
    );

    let at = src
        .find(&format!("// {marker}"))
        .expect("the unknown-board step");
    let step = &src[at..];
    let setup = &step[step.find("model:").expect("the step's Setup")..];
    assert!(
        setup.starts_with("model: Some(NO_BOARD)"),
        "the unknown-board step must use NO_BOARD, got: {}",
        setup.lines().next().unwrap_or("")
    );

    // The model the step passes, read from the const so a missing or a
    // known-board value fails here and not at compile time.
    let decl = ["const NO_BOARD", ": &str = \""].concat();
    let model = src.find(&decl).map(|i| {
        let rest = &src[i + decl.len()..];
        rest[..rest.find('"').unwrap_or(0)].to_ascii_lowercase()
    });
    let model = model.expect("a NO_BOARD const naming the model the step passes");
    assert!(
        !model.is_empty(),
        "an empty model falls back to the device tree"
    );
    assert!(
        !model.contains("raspberry pi")
            && !model.contains("licheerv nano")
            && !model.contains("licheervnano"),
        "NO_BOARD {model:?} names a known board"
    );
}
