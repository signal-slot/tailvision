// SPDX-License-Identifier: MIT
//! Host regression test of tailvision's network surface.
//!
//! Runs the real binary on loopback with a temporary state dir. No camera,
//! no wlan0, no USB gadget, no root and nothing beyond 127.0.0.1 is needed.
//! Left out because it cannot run on a host: anything that needs a frame
//! (the camera is absent, so /shot.jpg is only checked at the auth gate),
//! the hotspot, the LED, the gadget (touch/keyboard tools fail by design),
//! and the Tailscale/hotspot client classes (loopback is always "other").

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[path = "support/paths.rs"]
mod paths;

/// A board model the code does not know: not a LicheeRV, so nothing selects
/// the real `/usr/bin/cvi-still`.
const NO_BOARD: &str = "Acme Generic Host";

/// The current MCP tools (the #[tool] fns in src/main.rs), sorted.
const TOOLS: [&str; 9] = [
    "calibrate_camera",
    "capture_debug",
    "list_formats",
    "press_key",
    "record",
    "swipe",
    "take_screenshot",
    "tap",
    "type_text",
];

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

/// Minimal HTTP/1.1 client: one request, `Connection: close`, read to EOF.
fn request(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Resp {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\n");
    // the listener's address, unless the caller sends its own Host
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
        req.push_str(&format!("Host: 127.0.0.1:{port}\r\n"));
    }
    req.push_str(&format!(
        "Connection: close\r\nContent-Length: {}\r\n",
        body.len()
    ));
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

/// The first JSON-RPC message with an `id` in a JSON or SSE body.
fn rpc_json(body: &str) -> serde_json::Value {
    if let Ok(v) = serde_json::from_str(body.trim()) {
        return v;
    }
    body.lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .filter_map(|d| serde_json::from_str::<serde_json::Value>(d.trim()).ok())
        .find(|v| v.get("id").is_some())
        .unwrap_or_else(|| panic!("no JSON-RPC answer in {body:?}"))
}

/// The server process; Drop kills and reaps it even when a test panics.
struct Server {
    child: Child,
    port: u16,
    dir: PathBuf,
    /// Declared last so it removes `dir` after Drop for Server has killed the child.
    _guard: DirGuard,
}

/// Removes its directory on drop, so every early-failure path cleans up.
struct DirGuard(PathBuf);

impl Drop for DirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Server {
    fn start(tag: &str) -> Server {
        Server::start_with(tag, &[])
    }

    /// Like `start`, with extra command-line arguments.
    fn start_with(tag: &str, extra: &[&str]) -> Server {
        Server::start_env(tag, extra, &[])
    }

    /// Like `start_with`, with environment variables set after the default
    /// board model (so they may replace it).
    fn start_env(tag: &str, extra: &[&str], env: &[(&str, &std::ffi::OsStr)]) -> Server {
        let dir =
            std::env::temp_dir().join(format!("tailvision-http-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let guard = DirGuard(dir.clone());
        // Never the real camera: the fake cvi-still, named as `--csi-still`,
        // and a board model that is no LicheeRV (as record_wire_cases does).
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let still = bin.join("cvi-still");
        std::os::unix::fs::symlink(paths::fake_cvi_still_bin(), &still).unwrap();
        for _ in 0..5 {
            let port = {
                let l = TcpListener::bind("127.0.0.1:0").unwrap();
                l.local_addr().unwrap().port()
            };
            let mut child = Command::new(paths::tailvision_bin())
                .arg("--bind")
                .arg(format!("127.0.0.1:{port}"))
                .arg("--state-dir")
                .arg(dir.join("state"))
                .args(["--no-hotspot", "--no-led", "--no-gadget"])
                .args(["--status-file", ""])
                .arg("--hotspot-password-file")
                .arg(dir.join("hotspot-password"))
                .arg("--wifi-country-file")
                .arg(dir.join("wifi-country"))
                .args(["--wifi-iface", "tvtest-nonexistent0"])
                .arg("--device")
                .arg(dir.join("no-video-device"))
                .arg("--csi-still")
                .arg(&still)
                .env("TAILVISION_DT_MODEL", NO_BOARD)
                .envs(env.iter().copied())
                .args(extra)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("spawn tailvision");
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                if let Some(st) = child.try_wait().unwrap() {
                    let mut err = String::new();
                    if let Some(mut e) = child.stderr.take() {
                        let _ = e.read_to_string(&mut err);
                    }
                    let mut out = String::new();
                    if let Some(mut o) = child.stdout.take() {
                        let _ = o.read_to_string(&mut out);
                    }
                    if (err.contains("bind") || out.contains("bind")) && !err.is_empty() {
                        break; // lost the port race: retry
                    }
                    panic!("tailvision exited early ({st}):\n{err}\n{out}");
                }
                // A connect alone is not proof: the port was probed free and
                // released, so another process may answer on it while our child
                // is about to fail its bind. Our own child writes config.json
                // before it binds, so require that file and a live child.
                if TcpStream::connect(("127.0.0.1", port)).is_ok()
                    && dir.join("state").join("config.json").is_file()
                    && child.try_wait().unwrap().is_none()
                {
                    return Server {
                        child,
                        port,
                        dir,
                        _guard: guard,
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
                "no mcp_key in {} after 5 s",
                path.display()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn get(&self, path: &str) -> Resp {
        request(self.port, "GET", path, &[], "")
    }

    fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn run_cli(arg: &str) -> String {
    let out = Command::new(paths::tailvision_bin())
        .arg(arg)
        .output()
        .expect("run");
    assert!(out.status.success(), "{arg} exited {}", out.status);
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn help_and_version_exit_zero() {
    assert!(run_cli("--help").contains("--bind"));
    assert!(run_cli("--version").contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn http_gate_and_mcp_tools() {
    let srv = Server::start("surface");
    let key = srv.key();
    assert!(!key.is_empty());

    // Loopback is neither the hotspot nor the tailnet: setup page and API are refused.
    assert_eq!(srv.get("/").status, 403);
    assert_eq!(srv.get("/api/state").status, 403);

    // Image and MCP endpoints demand the key.
    for p in [
        "/shot.jpg",
        "/debug.jpg",
        "/record.mp4",
        "/record.mp4?seconds=2",
        "/recordings/20260101-120000-123/video.mp4",
        "/recordings/20260101-120000-123/report.json",
        "/recordings/20260101-120000-123/glitch-1.jpg",
        "/recordings/../etc/passwd",
        "/recordings/x/%2e%2e/y",
    ] {
        let r = srv.get(p);
        assert_eq!(r.status, 401, "{p}");
        assert_eq!(r.header("www-authenticate"), Some("Bearer"), "{p}");
    }
    let r = request(srv.port, "POST", "/mcp", &[], "{}");
    assert_eq!(r.status, 401);
    // A wrong key is no better.
    let r = request(
        srv.port,
        "POST",
        "/mcp",
        &[("Authorization", "Bearer wrong")],
        "{}",
    );
    assert_eq!(r.status, 401);
    // The query key passes the gate; no camera, so any answer but 401 will do.
    let r = srv.get(&format!("/shot.jpg?key={key}"));
    assert_ne!(r.status, 401);

    // MCP over streamable HTTP: initialize, initialized, tools/list.
    let auth = format!("Bearer {key}");
    let base = [
        ("Authorization", auth.as_str()),
        ("Accept", "application/json, text/event-stream"),
        ("Content-Type", "application/json"),
    ];
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"http_surface","version":"0"}}}"#;
    let r = request(srv.port, "POST", "/mcp", &base, init);
    assert_eq!(r.status, 200, "{}", r.body);
    let v = rpc_json(&r.body);
    assert_eq!(v["result"]["serverInfo"]["name"], "tailvision");
    let sid = r
        .header("mcp-session-id")
        .expect("Mcp-Session-Id")
        .to_string();

    let mut with_sid = base.to_vec();
    with_sid.push(("Mcp-Session-Id", sid.as_str()));
    let r = request(
        srv.port,
        "POST",
        "/mcp",
        &with_sid,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    );
    assert_eq!(r.status, 202, "{}", r.body);

    let r = request(
        srv.port,
        "POST",
        "/mcp",
        &with_sid,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
    );
    assert_eq!(r.status, 200, "{}", r.body);
    let v = rpc_json(&r.body);
    let mut names: Vec<&str> = v["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(names, TOOLS);

    // The record tool's options.
    let r = request(
        srv.port,
        "POST",
        "/mcp",
        &with_sid,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
    );
    let v = rpc_json(&r.body);
    let rec = v["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "record")
        .expect("record tool");
    for p in [
        "seconds",
        "fps",
        "crop",
        "full_exposure",
        "analyse",
        "screen",
        "region",
        "reuse_detection",
        "manual_corners",
        "min_area_ratio",
    ] {
        assert!(
            rec["inputSchema"]["properties"].get(p).is_some(),
            "record lacks {p}: {}",
            rec["inputSchema"]
        );
    }

    // With the key: the recordings routes refuse traversal and odd names
    // (404), and a missing recording is a 404, not a 500.
    let bearer = [("Authorization", auth.as_str())];
    for p in [
        "/recordings/20260101-120000-123/nothing.txt",
        "/recordings/20260101-120000-123/video.mp4",
        "/recordings/..%2f..%2fetc/video.mp4",
        "/recordings/%2e%2e/video.mp4",
        "/recordings/latest/video.mp4",
        "/recordings/20260101-120000-123/glitch-x.jpg",
        "/recordings/20260101-120000-123/..%2fvideo.mp4",
    ] {
        let r = request(srv.port, "GET", p, &bearer, "");
        assert_eq!(r.status, 404, "{p}");
    }
    // Bad options: an error, not a recording.
    let r = request(srv.port, "GET", "/record.mp4?seconds=zero", &bearer, "");
    assert_eq!(r.status, 500, "{}", r.body);
}

/// Initializes an MCP session with the Bearer key and returns a caller for
/// tools/call that answers the parsed JSON-RPC reply.
fn mcp_session(srv: &Server) -> impl Fn(&str, &str) -> serde_json::Value + '_ {
    let auth = format!("Bearer {}", srv.key());
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"http_surface","version":"0"}}}"#;
    let hdrs = |sid: Option<&str>| {
        let mut h = vec![
            ("Authorization".to_string(), auth.clone()),
            (
                "Accept".to_string(),
                "application/json, text/event-stream".to_string(),
            ),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        if let Some(s) = sid {
            h.push(("Mcp-Session-Id".to_string(), s.to_string()));
        }
        h
    };
    let call = |h: &[(String, String)], port: u16, body: &str| {
        let hs: Vec<(&str, &str)> = h.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        request(port, "POST", "/mcp", &hs, body)
    };
    let r = call(&hdrs(None), srv.port, init);
    assert_eq!(r.status, 200, "{}", r.body);
    let sid = r
        .header("mcp-session-id")
        .expect("Mcp-Session-Id")
        .to_string();
    let h = hdrs(Some(&sid));
    let r = call(
        &h,
        srv.port,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    );
    assert_eq!(r.status, 202, "{}", r.body);
    let port = srv.port;
    move |name: &str, args: &str| {
        let body = format!(
            r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"{name}","arguments":{args}}}}}"#
        );
        let r = call(&h, port, &body);
        assert_eq!(r.status, 200, "{name}: {}", r.body);
        rpc_json(&r.body)
    }
}

/// A tool that fails while running (no camera, no gadget) answers with a
/// CallToolResult with isError=true and the text, not a JSON-RPC error: the
/// model has to see why. The harness has --no-gadget and no camera.
#[test]
fn tool_failures_are_is_error_results() {
    let srv = Server::start("toolfail");
    let call = mcp_session(&srv);
    for (name, args) in [
        ("list_formats", "{}"),
        ("take_screenshot", "{}"),
        ("capture_debug", "{}"),
        ("calibrate_camera", "{}"),
        ("tap", r#"{"x":1,"y":1}"#),
        ("swipe", r#"{"x1":1,"y1":1,"x2":2,"y2":2}"#),
        ("type_text", r#"{"text":"a"}"#),
        ("press_key", r#"{"key":"enter"}"#),
    ] {
        let v = call(name, args);
        assert!(v.get("error").is_none(), "{name}: protocol error {v}");
        assert_eq!(v["result"]["isError"], true, "{name}: {v}");
        let text = v["result"]["content"][0]["text"].as_str().unwrap_or("");
        assert!(!text.is_empty(), "{name}: no text in {v}");
    }
}

/// press_key checks the key and modifiers before the gadget: the harness has
/// --no-gadget, yet a bad key is still an argument error.
#[test]
fn press_key_unknown_key_is_reported_before_the_gadget() {
    let srv = Server::start("keyorder");
    let call = mcp_session(&srv);
    let v = call("press_key", r#"{"key":"banana"}"#);
    assert_eq!(v["error"]["code"], -32602, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("banana"),
        "{v}"
    );
    let v = call("press_key", r#"{"key":"enter","modifiers":"hyper"}"#);
    assert_eq!(v["error"]["code"], -32602, "{v}");
    let v = call("press_key", r#"{"key":"enter"}"#);
    assert_eq!(v["result"]["isError"], true, "{v}");
}

/// Wrong arguments stay JSON-RPC invalid_params (-32602).
#[test]
fn wrong_arguments_stay_invalid_params() {
    let srv = Server::start("badargs");
    let call = mcp_session(&srv);
    for (name, args) in [
        (
            "take_screenshot",
            r#"{"manual_corners":[[0,0],[1,1],[2,2]]}"#,
        ),
        ("capture_debug", r#"{"manual_corners":[[0,0]]}"#),
        ("record", r#"{"seconds":0}"#),
    ] {
        let v = call(name, args);
        assert_eq!(v["error"]["code"], -32602, "{name}: {v}");
    }
}

/// The text of a failed tool call (isError result) or "" when it did not fail.
fn failure_text(v: &serde_json::Value) -> String {
    if v["result"]["isError"] == true {
        v["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    }
}

/// S11: the gadget tools without a gadget fail with the reason. A mutant that
/// returns an empty success is not an error.
#[test]
fn gadget_tools_without_a_gadget_say_so() {
    let srv = Server::start("nogadget");
    let call = mcp_session(&srv);
    for (name, args) in [
        ("tap", r#"{"x":1,"y":1}"#),
        ("swipe", r#"{"x1":1,"y1":1,"x2":2,"y2":2}"#),
        ("type_text", r#"{"text":"a"}"#),
        ("press_key", r#"{"key":"a"}"#),
    ] {
        let v = call(name, args);
        assert!(
            failure_text(&v).contains("USB gadget is not active"),
            "{name}: {v}"
        );
    }
}

/// S12: capture_debug and list_formats name the missing device.
#[test]
fn capture_debug_and_list_formats_name_the_device() {
    let srv = Server::start("devname");
    let call = mcp_session(&srv);
    for name in ["capture_debug", "list_formats"] {
        let v = call(name, "{}");
        assert!(failure_text(&v).contains("no-video-device"), "{name}: {v}");
    }
}

/// S13: calibration needs the CSI camera; lock=false clears the lock.
#[test]
fn calibrate_camera_on_uvc() {
    let srv = Server::start_with("calibuvc", &["--camera", "uvc"]);
    let call = mcp_session(&srv);
    let v = call("calibrate_camera", "{}");
    assert!(
        failure_text(&v).contains("calibration needs the CSI camera"),
        "{v}"
    );
    let v = call("calibrate_camera", r#"{"lock":false}"#);
    assert!(v["result"]["isError"] != true, "{v}");
    assert!(
        v["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("camera back to automatic focus, exposure and white balance"),
        "{v}"
    );
}

/// S14: /screen.jpg and /debug.jpg report a failed capture as a 500 with the
/// reason; a bad query parameter is named; the key is required.
#[test]
fn screen_and_debug_jpg_failures() {
    let srv = Server::start("screenfail");
    let bearer = [("Authorization", format!("Bearer {}", srv.key()))];
    let bearer: Vec<(&str, &str)> = bearer.iter().map(|(a, b)| (*a, b.as_str())).collect();
    assert_eq!(srv.get("/screen.jpg").status, 401);
    for p in ["/screen.jpg", "/debug.jpg"] {
        let r = request(srv.port, "GET", p, &bearer, "");
        assert_eq!(r.status, 500, "{p}: {}", r.body);
        assert!(
            r.header("content-type")
                .unwrap_or("")
                .starts_with("text/plain"),
            "{p}"
        );
        assert!(r.body.contains("no-video-device"), "{p}: {}", r.body);
        let r = request(srv.port, "GET", &format!("{p}?w=wide"), &bearer, "");
        assert_eq!(r.status, 500, "{p}: {}", r.body);
        assert!(r.body.contains("query parameter w"), "{p}: {}", r.body);
    }
}

/// S18: `--camera csi` selects the CSI backend even with no module; uvc and
/// auto without a module stay on V4L2.
#[test]
fn camera_choice_selects_the_backend() {
    for (mode, csi) in [("csi", true), ("uvc", false), ("auto", false)] {
        let srv = Server::start_with(&format!("cam-{mode}"), &["--camera", mode]);
        let call = mcp_session(&srv);
        let v = call("calibrate_camera", "{}");
        let t = failure_text(&v);
        assert!(!t.is_empty(), "{mode}: {v}");
        assert_eq!(
            t.contains("calibration needs the CSI camera"),
            !csi,
            "{mode}: {t}"
        );
    }
}

/// F3 (docs/host-audit.md section 4): a `Host` that is not the unit's is
/// refused before the key is looked at, `/mcp` included (rmcp's own Host
/// check is off in main.rs), and every answer carries the anti-framing and
/// referrer headers.
#[test]
fn host_allow_list_and_security_headers() {
    let srv = Server::start("host");
    let key = srv.key();
    let auth = format!("Bearer {key}");
    let mcp = |host: &str| {
        request(
            srv.port,
            "POST",
            "/mcp",
            &[
                ("Host", host),
                ("Authorization", auth.as_str()),
                ("Accept", "application/json, text/event-stream"),
                ("Content-Type", "application/json"),
            ],
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"http_surface","version":"0"}}}"#,
        )
    };
    let headers_ok = |r: &Resp, what: &str| {
        assert_eq!(r.header("x-frame-options"), Some("DENY"), "{what}");
        assert_eq!(
            r.header("content-security-policy"),
            Some("frame-ancestors 'none'"),
            "{what}"
        );
        assert_eq!(r.header("referrer-policy"), Some("no-referrer"), "{what}");
    };

    // a foreign name, with a valid key: refused
    let r = mcp("evil.example");
    assert_eq!(r.status, 421, "{}", r.body);
    headers_ok(&r, "/mcp evil.example");
    let r = request(
        srv.port,
        "GET",
        "/mcp",
        &[("Host", "evil.example"), ("Authorization", auth.as_str())],
        "",
    );
    assert_eq!(r.status, 421, "{}", r.body);

    // the unit's own address: MCP works and carries the headers
    let own = format!("127.0.0.1:{}", srv.port);
    let r = mcp(&own);
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(
        rpc_json(&r.body)["result"]["serverInfo"]["name"],
        "tailvision"
    );
    headers_ok(&r, "/mcp own host");
    let r = request(
        srv.port,
        "GET",
        "/mcp",
        &[("Host", own.as_str()), ("Authorization", auth.as_str())],
        "",
    );
    assert_ne!(r.status, 421);
    assert_ne!(r.status, 401);
    headers_ok(&r, "GET /mcp own host");

    // /shot.jpg: the Host check comes before the key check
    for extra in [vec![], vec![("Authorization", auth.as_str())]] {
        let mut h = vec![("Host", "evil.example:80")];
        h.extend(extra);
        let r = request(srv.port, "GET", "/shot.jpg", &h, "");
        assert_eq!(r.status, 421, "{}", r.body);
        headers_ok(&r, "/shot.jpg evil.example");
    }
    let r = srv.get(&format!("/shot.jpg?key={key}"));
    assert_ne!(r.status, 421);
    headers_ok(&r, "/shot.jpg own host");
    // rejections at the key gate carry them too
    let r = srv.get("/debug.jpg");
    assert_eq!(r.status, 401);
    headers_ok(&r, "401");

    // a body-less setup POST without JSON type or X-Tailvision is refused;
    // web::harden (outermost in main) answers 415 before require_key's 403
    let r = request(srv.port, "POST", "/api/go-online", &[], "");
    assert_eq!(r.status, 415, "{}", r.body);
    assert!(r.body.contains("X-Tailvision"), "{}", r.body);
}

/// The setup page's CSP (docs/host-audit.md section 4, 'Setup page'):
/// `script-src` lists the SHA-256 of every inline `<script>` of
/// src/setup.html, so nothing else runs on the page, and `frame-ancestors
/// 'none'` stays. Loopback is refused the page itself (403), but every
/// answer at `/` carries the page's policy, so the binary's policy is
/// checked here against the page as it is in the tree.
#[test]
fn setup_page_csp_hashes_its_inline_scripts() {
    use base64::Engine as _;
    use sha2::Digest as _;
    const PAGE: &str = include_str!("../src/setup.html");
    // the text between each `<script>` and its `</script>`
    let scripts: Vec<&str> = PAGE
        .split("<script>")
        .skip(1)
        .map(|rest| rest.split("</script>").next().unwrap())
        .collect();
    assert!(!scripts.is_empty(), "setup.html has no inline <script>");
    assert!(
        !PAGE.contains("<script "),
        "a <script> with attributes: extend this test"
    );

    let srv = Server::start("csp");
    let r = srv.get("/");
    assert_eq!(r.status, 403, "{}", r.body);
    let csp = r
        .header("content-security-policy")
        .unwrap_or_else(|| panic!("no CSP on /: {:?}", r.headers));
    let directives: Vec<&str> = csp.split(';').map(str::trim).collect();
    assert!(directives.contains(&"frame-ancestors 'none'"), "{csp}");
    assert!(directives.contains(&"object-src 'none'"), "{csp}");
    assert!(directives.contains(&"base-uri 'none'"), "{csp}");
    let script_src = directives
        .iter()
        .find_map(|d| d.strip_prefix("script-src "))
        .unwrap_or_else(|| panic!("no script-src: {csp}"));
    let sources: Vec<&str> = script_src.split_whitespace().collect();
    for s in &scripts {
        let hash = base64::engine::general_purpose::STANDARD
            .encode(sha2::Sha256::digest(s.as_bytes()).as_slice());
        let want = format!("'sha256-{hash}'");
        assert!(sources.contains(&want.as_str()), "{want} not in {csp}");
    }
    assert_eq!(sources.len(), scripts.len(), "extra script sources: {csp}");
    assert!(!csp.contains("unsafe-"), "{csp}");
    assert_eq!(r.header("x-frame-options"), Some("DENY"));
    assert_eq!(r.header("referrer-policy"), Some("no-referrer"));

    // other paths keep the plain anti-framing policy
    assert_eq!(
        srv.get("/api/state").header("content-security-policy"),
        Some("frame-ancestors 'none'")
    );
}

#[test]
fn process_is_reaped() {
    let mut srv = Server::start("reap");
    let pid = srv.pid();
    assert!(Path::new(&format!("/proc/{pid}")).exists());
    srv.child.kill().unwrap();
    srv.child.wait().unwrap();
    assert!(srv.child.try_wait().unwrap().is_some());
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
}

/// Reads from `s` until EOF or a reset, at most until `deadline`. True when
/// the server closed the connection in time (any answer before it is fine).
fn closed_by(s: &mut TcpStream, deadline: Instant) -> bool {
    let mut buf = [0u8; 4096];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        s.set_read_timeout(Some(left)).unwrap();
        match s.read(&mut buf) {
            Ok(0) => return true,
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => return true,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return false;
            }
            Err(e) => panic!("read: {e}"),
        }
    }
}

/// Silent or half-open peers must not hold a connection (and its fd) forever
/// (docs/mcp-client-check.md section 4.3): header and body reads time out
/// after --http-read-timeout. An open MCP SSE stream is not a read and must
/// stay open well past that timeout.
#[test]
fn silent_connections_are_closed_and_server_still_serves() {
    const TIMEOUT: Duration = Duration::from_secs(1);
    const MARGIN: Duration = Duration::from_secs(3);
    let srv = Server::start_with("readtimeout", &["--http-read-timeout", "1"]);
    let port = srv.port;
    let key = srv.key();
    let auth = format!("Bearer {key}");

    // An MCP session with its standalone SSE GET stream, opened first.
    let base = [
        ("Authorization", auth.as_str()),
        ("Accept", "application/json, text/event-stream"),
        ("Content-Type", "application/json"),
    ];
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"http_surface","version":"0"}}}"#;
    let r = request(port, "POST", "/mcp", &base, init);
    assert_eq!(r.status, 200, "{}", r.body);
    let sid = r
        .header("mcp-session-id")
        .expect("Mcp-Session-Id")
        .to_string();
    let mut with_sid = base.to_vec();
    with_sid.push(("Mcp-Session-Id", sid.as_str()));
    let r = request(
        port,
        "POST",
        "/mcp",
        &with_sid,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    );
    assert_eq!(r.status, 202, "{}", r.body);
    let mut sse = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        sse,
        "GET /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: {auth}\r\n\
         Accept: text/event-stream\r\nMcp-Session-Id: {sid}\r\n\r\n"
    )
    .unwrap();
    let sse_opened = Instant::now();
    sse.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        assert_eq!(
            sse.read(&mut b).expect("SSE response head"),
            1,
            "SSE closed"
        );
        head.push(b[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    assert!(head.starts_with("HTTP/1.1 200"), "SSE GET: {head}");

    // Silent peers: nothing at all, half the headers, half the body.
    let mut silent: Vec<(&str, TcpStream)> = Vec::new();
    for _ in 0..3 {
        silent.push((
            "nothing sent",
            TcpStream::connect(("127.0.0.1", port)).unwrap(),
        ));
    }
    let mut half_head = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        half_head,
        "GET /shot.jpg HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
    )
    .unwrap();
    silent.push(("half the headers", half_head));
    let mut half_body = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        half_body,
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: {auth}\r\n\
         Accept: application/json, text/event-stream\r\nContent-Type: application/json\r\n\
         Mcp-Session-Id: {sid}\r\nContent-Length: 200\r\n\r\n{{\"jsonrpc\":\"2.0\",\"id\":5,"
    )
    .unwrap();
    silent.push(("half the body", half_body));
    let opened = Instant::now();
    for (what, s) in &mut silent {
        assert!(
            closed_by(s, opened + TIMEOUT + MARGIN),
            "silent connection ({what}) still open after {:?}",
            TIMEOUT + MARGIN
        );
    }

    // The server still serves a new client.
    let r = request(port, "POST", "/mcp", &[], "{}");
    assert_eq!(
        r.status, 401,
        "new client after the silent ones: {}",
        r.body
    );

    // The SSE stream is not a read: it stays open past 3x the timeout.
    let until = sse_opened + 3 * TIMEOUT + Duration::from_millis(500);
    assert!(
        !closed_by(&mut sse, until),
        "SSE stream closed after {:?} (read timeout {TIMEOUT:?})",
        sse_opened.elapsed()
    );
}

/// Reads `/proc/<pid>/environ` as KEY=VALUE pairs.
fn proc_env(pid: u32) -> Vec<(String, String)> {
    let raw = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    raw.split(|b| *b == 0)
        .filter_map(|kv| {
            let s = String::from_utf8_lossy(kv).into_owned();
            s.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
        })
        .collect()
}

/// Every server the tests spawn must name a board that is not a LicheeRV and
/// a still program that is the fake, so a run on a real board never reaches
/// /usr/bin/cvi-still and the real camera.
#[test]
fn server_never_reaches_a_real_camera() {
    let srv = Server::start("pinned");
    let env = proc_env(srv.pid());
    let model = env
        .iter()
        .find(|(k, _)| k == "TAILVISION_DT_MODEL")
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    assert!(
        !model.is_empty() && !model.to_lowercase().contains("licheerv"),
        "board model not pinned to a non-board model: {model:?}"
    );
    let cmdline = std::fs::read(format!("/proc/{}/cmdline", srv.pid())).unwrap();
    let args: Vec<String> = cmdline
        .split(|b| *b == 0)
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    let i = args
        .iter()
        .position(|a| a == "--csi-still")
        .expect("--csi-still not given: the real cvi-still could run");
    assert_eq!(
        Path::new(&args[i + 1]).file_name().unwrap(),
        "cvi-still",
        "{args:?}"
    );
    assert_ne!(args[i + 1], "cvi-still", "bare name resolves via PATH");
    assert_ne!(args[i + 1], "/usr/bin/cvi-still");
}

/// GET /record.mp4 on a LicheeRV (the fake cvi-still, a fake encoder node)
/// answers the MP4 with the recording's own headers: the duration in
/// seconds and the rest of record_headers beside the file's content type.
#[test]
fn record_mp4_answers_with_the_recording_headers() {
    let hw = std::env::temp_dir().join(format!("tailvision-http-{}-hw", std::process::id()));
    let _ = std::fs::remove_dir_all(&hw);
    std::fs::create_dir_all(hw.join("dev")).unwrap();
    std::fs::write(hw.join("dev/cvi_vc_enc0"), "").unwrap();
    let _hw_guard = DirGuard(hw.clone());
    let srv = Server::start_env(
        "record-mp4",
        &[
            "--camera",
            "csi",
            "--csi-settle-ms",
            "100",
            "--csi-args=--fake-fast",
        ],
        &[
            ("TAILVISION_DT_MODEL", "LicheeRv Nano".as_ref()),
            ("TAILVISION_HW_ROOT", hw.as_os_str()),
        ],
    );
    let auth = format!("Bearer {}", srv.key());
    let r = request(
        srv.port,
        "GET",
        "/record.mp4?seconds=1&fps=30&crop=0&analyse=0",
        &[("Authorization", auth.as_str())],
        "",
    );
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.header("content-type"), Some("video/mp4"));
    let id = r.header("x-tailvision-recording").expect("recording id");
    let cd = r.header("content-disposition").unwrap_or_default();
    assert!(cd.contains(&format!("record-{id}.mp4")), "{cd}");
    assert_eq!(
        r.header("x-tailvision-frames"),
        Some("30"),
        "{:?}",
        r.headers
    );
    let duration: f64 = r
        .header("x-tailvision-duration")
        .expect("duration header")
        .parse()
        .unwrap();
    assert!((0.5..=1.5).contains(&duration), "duration {duration} s");
    assert!(r.header("x-tailvision-fps").is_some(), "{:?}", r.headers);
    assert_eq!(r.header("x-tailvision-glitches"), Some("not analysed"));
}
