// SPDX-License-Identifier: MIT
//! The MCP `record` tool as a client sees it in tools/list: its input schema
//! carries the options an agent needs (same detection options as
//! take_screenshot) and its description names the glitch report and where to
//! download the recording.
//!
//! tools/list is built in the binary (src/main.rs, no lib target), so the
//! test drives the real binary over /mcp on loopback, like http_surface.rs.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[path = "support/paths.rs"]
mod paths;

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
    // Declared last: dropped after `Drop for Server` has killed the child.
    _guard: DirGuard,
}

/// Removes the directory on drop, so a panic anywhere in `Server::start`
/// (before a `Server` exists) does not leak it.
struct DirGuard(PathBuf);

impl Drop for DirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Server {
    fn start(tag: &str) -> Server {
        let dir =
            std::env::temp_dir().join(format!("tailvision-http-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let guard = DirGuard(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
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
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// tools/list as the server answers it.
fn tools() -> Vec<serde_json::Value> {
    static TOOLS: std::sync::OnceLock<Vec<serde_json::Value>> = std::sync::OnceLock::new();
    TOOLS.get_or_init(fetch_tools).clone()
}

fn fetch_tools() -> Vec<serde_json::Value> {
    let srv = Server::start("schema");
    let auth = format!("Bearer {}", srv.key());
    let base = [
        ("Authorization", auth.as_str()),
        ("Accept", "application/json, text/event-stream"),
        ("Content-Type", "application/json"),
    ];
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"record_tool_schema","version":"0"}}}"#;
    let r = request(srv.port, "POST", "/mcp", &base, init);
    assert_eq!(r.status, 200, "{}", r.body);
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
    rpc_json(&r.body)["result"]["tools"]
        .as_array()
        .expect("tools array")
        .clone()
}

fn tool(tools: &[serde_json::Value], name: &str) -> serde_json::Value {
    tools
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("no {name} tool"))
        .clone()
}

fn props(t: &serde_json::Value) -> Vec<String> {
    t["inputSchema"]["properties"]
        .as_object()
        .unwrap_or_else(|| panic!("no properties in {}", t["inputSchema"]))
        .keys()
        .cloned()
        .collect()
}

/// take_screenshot's options that choose and find the screen (the rest of its
/// options are about the returned image).
const DETECTION: [&str; 5] = [
    "reuse_detection",
    "screen",
    "region",
    "manual_corners",
    "min_area_ratio",
];

#[test]
fn record_lists_its_options() {
    let t = tool(&tools(), "record");
    let p = props(&t);
    for k in [
        "seconds",
        "fps",
        "crop",
        "screen",
        "region",
        "reuse_detection",
    ] {
        assert!(p.iter().any(|x| x == k), "record lacks {k}: {p:?}");
    }
    // Everything is optional: the defaults give a 10 s recording.
    let required = t["inputSchema"]["required"].as_array();
    assert!(
        required.is_none_or(|r| r.is_empty()),
        "record requires {required:?}"
    );
}

#[test]
fn record_has_every_detection_option_of_take_screenshot() {
    let all = tools();
    let shot = props(&tool(&all, "take_screenshot"));
    let rec = props(&tool(&all, "record"));
    for k in DETECTION {
        assert!(shot.iter().any(|x| x == k), "take_screenshot lost {k}");
    }
    for k in &shot {
        if DETECTION.contains(&k.as_str()) {
            assert!(
                rec.contains(k),
                "record lacks take_screenshot's {k}: {rec:?}"
            );
        }
    }
}

#[test]
fn detection_options_have_the_same_type_in_both_tools() {
    let all = tools();
    let shot = tool(&all, "take_screenshot");
    let rec = tool(&all, "record");
    for k in DETECTION {
        assert_eq!(
            shot["inputSchema"]["properties"][k]["type"],
            rec["inputSchema"]["properties"][k]["type"],
            "{k}"
        );
    }
}

#[test]
fn record_description_names_glitch_report_and_download() {
    let t = tool(&tools(), "record");
    let d = t["description"]
        .as_str()
        .expect("description")
        .to_lowercase();
    assert!(d.contains("glitch report"), "{d}");
    assert!(d.contains("download"), "{d}");
    // The recording comes back as links (report.json too), not embedded.
    assert!(d.contains("link") || d.contains("url"), "{d}");
    assert!(d.contains("mp4"), "{d}");
}

#[test]
fn seconds_range_is_documented() {
    let t = tool(&tools(), "record");
    let s = &t["inputSchema"]["properties"]["seconds"];
    let text = format!(
        "{} {}",
        s["description"].as_str().unwrap_or(""),
        t["description"]
    );
    assert!(text.contains("1-60"), "{text}");
    // When the schema states bounds they must agree with that range.
    if let Some(max) = s["maximum"].as_u64() {
        assert!(max >= 60, "maximum {max}");
    }
    if let Some(min) = s["minimum"].as_u64() {
        assert!(min <= 1, "minimum {min}");
    }
}
