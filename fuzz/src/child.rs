// SPDX-License-Identifier: MIT
//! The real tailvision binary as a child process on 127.0.0.1, for the
//! mcp_http and http_api fuzz targets and their regression tests
//! (tests/fuzz_regressions/support.rs includes this file with `#[path]`, so
//! it uses std, libc and serde_json only).
//!
//! It is started the way tests/http_surface.rs starts it: a free loopback
//! port, a temporary state dir, no hotspot, no LED, no gadget, a Wi-Fi
//! interface and a video device that do not exist. A request "fails" when
//! the child has exited or printed `panicked`; a hang shows as no response
//! headers within the timeout followed by a server that no longer answers.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The 8 MCP tools of src/main.rs, sorted.
pub const TOOLS: [&str; 8] = [
    "calibrate_camera",
    "capture_debug",
    "list_formats",
    "press_key",
    "swipe",
    "take_screenshot",
    "tap",
    "type_text",
];

/// Splits a "<tool>\n<arguments>" input (mcp_args, mcp_http): the first line
/// when it names a tool, else the tool picked by the first byte; the rest
/// is the arguments text.
pub fn split_tool_input(data: &[u8]) -> (&'static str, String) {
    let text = String::from_utf8_lossy(data);
    let (first, rest) = text.split_once('\n').unwrap_or((text.as_ref(), ""));
    let tool = TOOLS
        .iter()
        .find(|t| **t == first)
        .copied()
        .unwrap_or(TOOLS[usize::from(data.first().copied().unwrap_or(0)) % TOOLS.len()]);
    (tool, rest.to_string())
}

/// Arguments text as it goes into a tools/call body: verbatim when it is
/// JSON, else as a JSON string.
pub fn arguments_json(rest: &str) -> String {
    if serde_json::from_str::<serde_json::Value>(rest).is_ok() {
        rest.to_string()
    } else {
        serde_json::Value::String(rest.to_string()).to_string()
    }
}

/// An http_api input with `$KEY` and `$PORT` replaced by the server's.
pub fn substitute(data: &[u8], key: &str, port: u16) -> Vec<u8> {
    fn replace(data: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        let mut i = 0;
        while i < data.len() {
            if data[i..].starts_with(from) {
                out.extend_from_slice(to);
                i += from.len();
            } else {
                out.push(data[i]);
                i += 1;
            }
        }
        out
    }
    let with_key = replace(data, b"$KEY", key.as_bytes());
    replace(&with_key, b"$PORT", port.to_string().as_bytes())
}

/// How long a request may wait for response headers before the server is
/// probed for life: TAILVISION_FUZZ_TIMEOUT_MS, default 5000.
pub fn header_timeout() -> Duration {
    let ms = std::env::var("TAILVISION_FUZZ_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5000);
    Duration::from_millis(ms)
}

/// After the headers, a body is read until EOF or this much silence (an SSE
/// stream such as `GET /mcp` stays open on purpose).
const BODY_IDLE: Duration = Duration::from_millis(1500);

/// How long a raw request may go unanswered before its write side is closed.
pub const GRACE: Duration = Duration::from_millis(300);

/// Lines the child printed, kept for the failure report.
#[derive(Default)]
struct Log {
    panicked: bool,
    tail: VecDeque<String>,
}

fn drain(stream: impl Read + Send + 'static, log: Arc<Mutex<Log>>) {
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            let mut l = log.lock().unwrap_or_else(|e| e.into_inner());
            if line.contains("panicked") {
                l.panicked = true;
            }
            l.tail.push_back(line);
            if l.tail.len() > 400 {
                l.tail.pop_front();
            }
        }
    });
}

/// One HTTP response: status, raw head, de-chunked body.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub head: String,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head
            .lines()
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
    }

    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn dechunk(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(p) = rest.windows(2).position(|w| w == b"\r\n") {
        let size = std::str::from_utf8(&rest[..p])
            .ok()
            .and_then(|s| usize::from_str_radix(s.split(';').next()?.trim(), 16).ok())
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

/// Sends `request` as is on a new connection to 127.0.0.1:`port`. None when
/// no complete response head arrived within `timeout`. With `grace`, the
/// write side is closed when no answer came within it.
pub fn send_raw(
    port: u16,
    request: &[u8],
    timeout: Duration,
    grace: Option<Duration>,
) -> Option<Response> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
    let _ = s.set_write_timeout(Some(timeout));
    let _ = s.set_nodelay(true);
    if s.write_all(request).is_err() {
        // The server may answer and close before reading everything.
    }
    // An incomplete request (headers never ended, a Content-Length larger
    // than the body) leaves the server waiting for more: after `grace` without
    // a response the write side is closed, so the server sees the end.
    let start = Instant::now();
    let deadline = start + timeout;
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    let mut shut = false;
    let split = loop {
        if let Some(p) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        let grace_end = grace.map(|g| start + g);
        if !shut && grace_end.is_some_and(|g| now >= g) {
            let _ = s.shutdown(Shutdown::Write);
            shut = true;
        }
        let until = match grace_end {
            Some(g) if !shut => g.min(deadline),
            _ => deadline,
        };
        let _ = s.set_read_timeout(Some(
            until
                .saturating_duration_since(now)
                .max(Duration::from_millis(1)),
        ));
        match s.read(&mut buf) {
            Ok(0) => return None,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return None,
        }
    };
    // Read the body until it is complete (Content-Length, or the last chunk),
    // EOF, or BODY_IDLE of silence.
    let head_text = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let length = head_text
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok());
    let chunked = head_text
        .lines()
        .any(|l| l.starts_with("transfer-encoding:") && l.contains("chunked"));
    let complete = |raw: &[u8]| {
        let body = &raw[split + 4..];
        match length {
            Some(n) => body.len() >= n,
            None => chunked && (body.starts_with(b"0\r\n\r\n") || body.ends_with(b"\r\n0\r\n\r\n")),
        }
    };
    let _ = s.set_read_timeout(Some(BODY_IDLE));
    while !complete(&raw) {
        match s.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
        if raw.len() > 64 << 20 {
            break;
        }
    }
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let mut resp = Response {
        status,
        head,
        body: raw[split + 4..].to_vec(),
    };
    if resp
        .header("transfer-encoding")
        .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
    {
        resp.body = dechunk(&resp.body);
    }
    Some(resp)
}

/// The first JSON-RPC message with an `id` in a JSON or SSE body.
pub fn rpc_json(body: &str) -> Option<serde_json::Value> {
    if let Ok(v) = serde_json::from_str(body.trim()) {
        return Some(v);
    }
    body.lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .filter_map(|d| serde_json::from_str::<serde_json::Value>(d.trim()).ok())
        .find(|v| v.get("id").is_some())
}

/// The running server. Drop kills and reaps it and removes its state dir.
pub struct Server {
    child: Child,
    pub port: u16,
    dir: PathBuf,
    /// The Bearer key the server minted in its config.json.
    pub key: String,
    log: Arc<Mutex<Log>>,
    session: Option<String>,
    next_id: u64,
}

impl Server {
    /// Starts `bin` with a fresh state dir under the temp dir ($TMPDIR).
    pub fn start(bin: &Path, tag: &str) -> Server {
        assert!(
            bin.is_file(),
            "tailvision binary {} not found: build it (cargo build at the repository root) or set TAILVISION_BIN",
            bin.display()
        );
        let dir =
            std::env::temp_dir().join(format!("tailvision-fuzz-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the state dir");
        for _ in 0..5 {
            let port = {
                let l = TcpListener::bind("127.0.0.1:0").expect("bind a free port");
                l.local_addr().expect("local addr").port()
            };
            let mut cmd = Command::new(bin);
            cmd.arg("--bind")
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
                .env("RUST_BACKTRACE", "1")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            // SAFETY: prctl is async-signal-safe; the child dies with the
            // thread that started it (the fuzzer or the test).
            unsafe {
                cmd.pre_exec(|| {
                    libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                    Ok(())
                });
            }
            let mut child = cmd.spawn().expect("spawn tailvision");
            let log = Arc::new(Mutex::new(Log::default()));
            if let Some(o) = child.stdout.take() {
                drain(o, log.clone());
            }
            if let Some(e) = child.stderr.take() {
                drain(e, log.clone());
            }
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut lost_race = false;
            loop {
                if let Ok(Some(st)) = child.try_wait() {
                    std::thread::sleep(Duration::from_millis(100));
                    let text = Self::log_text(&log);
                    if text.contains("bind") {
                        lost_race = true;
                        break;
                    }
                    panic!("tailvision exited early ({st}):\n{text}");
                }
                if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                    let cfg = dir.join("state").join("config.json");
                    let key = std::fs::read_to_string(&cfg)
                        .ok()
                        .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
                        .and_then(|v| v["mcp_key"].as_str().map(str::to_string))
                        .expect("mcp_key in config.json");
                    return Server {
                        child,
                        port,
                        dir,
                        key,
                        log,
                        session: None,
                        next_id: 1,
                    };
                }
                assert!(Instant::now() < deadline, "tailvision never listened");
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(lost_race);
        }
        panic!("could not get a free port");
    }

    fn log_text(log: &Arc<Mutex<Log>>) -> String {
        let l = log.lock().unwrap_or_else(|e| e.into_inner());
        l.tail.iter().cloned().collect::<Vec<_>>().join("\n")
    }

    /// The child's recent output (stdout and stderr interleaved).
    pub fn output(&self) -> String {
        Self::log_text(&self.log)
    }

    /// Err when the child has exited or printed a panic.
    pub fn check(&mut self) -> Result<(), String> {
        if let Ok(Some(st)) = self.child.try_wait() {
            std::thread::sleep(Duration::from_millis(100));
            return Err(format!("tailvision exited ({st}):\n{}", self.output()));
        }
        if self.log.lock().unwrap_or_else(|e| e.into_inner()).panicked {
            // Let the rest of the panic message and backtrace arrive.
            std::thread::sleep(Duration::from_millis(100));
            return Err(format!("tailvision panicked:\n{}", self.output()));
        }
        Ok(())
    }

    /// The child's pid, for RSS monitoring via /proc/<pid>/status.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Initialises the session when the server has none yet.
    pub fn ensure_session(&mut self) -> Result<(), String> {
        if self.session.is_none() {
            self.mcp_init()?;
        }
        Ok(())
    }

    /// Whether a plain request still gets an answer.
    pub fn alive(&self) -> bool {
        let req = format!(
            "GET /fuzz-probe HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
            self.port
        );
        send_raw(self.port, req.as_bytes(), header_timeout(), None).is_some()
    }

    /// Sends a raw request; then fails (Err) on exit, panic, or a server
    /// that neither answered this request nor answers a probe afterwards.
    /// The write side is closed after GRACE without an answer, so that an
    /// incomplete request ends.
    pub fn request(&mut self, raw: &[u8]) -> Result<Option<Response>, String> {
        self.send(raw, Some(GRACE))
    }

    fn send(&mut self, raw: &[u8], grace: Option<Duration>) -> Result<Option<Response>, String> {
        let resp = send_raw(self.port, raw, header_timeout(), grace);
        self.check()?;
        if resp.is_none() && !self.alive() {
            self.check()?;
            return Err(format!("tailvision stopped answering:\n{}", self.output()));
        }
        Ok(resp)
    }

    /// A POST /mcp with the Bearer key, the MCP Accept header and the
    /// session id when there is one.
    pub fn mcp_post(&mut self, body: &[u8]) -> Result<Option<Response>, String> {
        let mut req = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\
             Authorization: Bearer {}\r\nAccept: application/json, text/event-stream\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n",
            self.port,
            self.key,
            body.len()
        );
        if let Some(sid) = &self.session {
            req.push_str(&format!("Mcp-Session-Id: {sid}\r\n"));
        }
        req.push_str("\r\n");
        let mut raw = req.into_bytes();
        raw.extend_from_slice(body);
        self.send(&raw, None)
    }

    /// initialize + notifications/initialized; keeps the session id.
    pub fn mcp_init(&mut self) -> Result<(), String> {
        self.session = None;
        let init = br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"tailvision-fuzz","version":"0"}}}"#;
        let r = self.mcp_post(init)?.ok_or("no answer to initialize")?;
        if r.status != 200 {
            return Err(format!("initialize: {} {}", r.status, r.body_text()));
        }
        let sid = r
            .header("mcp-session-id")
            .ok_or("no Mcp-Session-Id")?
            .to_string();
        self.session = Some(sid);
        let r = self
            .mcp_post(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)?
            .ok_or("no answer to initialized")?;
        if r.status != 202 {
            return Err(format!("initialized: {} {}", r.status, r.body_text()));
        }
        Ok(())
    }

    /// tools/call of `tool` with `arguments` inserted verbatim as JSON text.
    /// Initialises the session first when needed, and once more when the
    /// server no longer knows it.
    pub fn tools_call(&mut self, tool: &str, arguments: &str) -> Result<Option<Response>, String> {
        if self.session.is_none() {
            self.mcp_init()?;
        }
        self.next_id += 1;
        let name = serde_json::Value::String(tool.to_string());
        let body = format!(
            r#"{{"jsonrpc":"2.0","id":{},"method":"tools/call","params":{{"name":{name},"arguments":{arguments}}}}}"#,
            self.next_id
        );
        let r = self.mcp_post(body.as_bytes())?;
        if r.as_ref().is_some_and(|r| r.status == 404) {
            self.mcp_init()?;
            return self.mcp_post(body.as_bytes());
        }
        Ok(r)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
