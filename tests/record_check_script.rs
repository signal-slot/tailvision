//! Host run of deploy/record-check.sh against a tiny fake HTTP server (std::net)
//! that serves a canned MCP session and a /record.mp4 fixture. The ffprobe /
//! ffmpeg part is skipped, with a message, when those programs are absent.

#[path = "support/paths.rs"]
mod paths;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

fn script() -> PathBuf {
    paths::repo("deploy/record-check.sh")
}

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn tools_list(with_record: bool) -> String {
    let record = r#"{"name":"record","description":"d","inputSchema":{"type":"object","properties":{"seconds":{"type":"integer"},"fps":{"type":"integer"},"crop":{"type":"boolean"},"screen":{"type":"integer"},"region":{"type":"string"},"reuse_detection":{"type":"boolean"}}}}"#;
    let shot = r#"{"name":"take_screenshot","description":"d","inputSchema":{"type":"object","properties":{}}}"#;
    let tools = if with_record {
        format!("{shot},{record}")
    } else {
        shot.to_string()
    };
    format!(r#"{{"jsonrpc":"2.0","id":2,"result":{{"tools":[{tools}]}}}}"#)
}

struct Server {
    base: String,
    stop: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = std::net::TcpStream::connect(self.base.trim_start_matches("http://"));
    }
}

fn respond(s: &mut impl Write, status: &str, headers: &str, body: &[u8]) {
    let _ = write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n",
        body.len()
    );
    let _ = s.write_all(body);
}

fn serve(with_record: bool, mp4: Vec<u8>) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let st = stop.clone();
    thread::spawn(move || {
        for conn in l.incoming() {
            if st.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut c) = conn else { continue };
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            // Read the head, then the body by Content-Length.
            let head_end = loop {
                let n = c.read(&mut tmp).unwrap_or(0);
                if n == 0 {
                    break None;
                }
                buf.extend_from_slice(&tmp[..n]);
                if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break Some(p + 4);
                }
            };
            let Some(he) = head_end else { continue };
            let head = String::from_utf8_lossy(&buf[..he]).to_string();
            let len = head
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                })
                .unwrap_or(0);
            while buf.len() < he + len {
                let n = c.read(&mut tmp).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            let body = String::from_utf8_lossy(&buf[he..]).to_string();
            let line = head.lines().next().unwrap_or("").to_string();
            let authed = head.contains("Authorization: Bearer secret");
            if !authed {
                respond(&mut c, "401 Unauthorized", "", b"unauthorized\n");
            } else if line.starts_with("POST /mcp") {
                if body.contains("\"initialize\"") {
                    let b = format!(
                        "data: {}\n\n",
                        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","capabilities":{},"serverInfo":{"name":"t","version":"1"}}}"#
                    );
                    respond(
                        &mut c,
                        "200 OK",
                        "Content-Type: text/event-stream\r\nMcp-Session-Id: abc\r\n",
                        b.as_bytes(),
                    );
                } else if body.contains("tools/list") {
                    if !head.contains("Mcp-Session-Id: abc") {
                        respond(&mut c, "400 Bad Request", "", b"no session\n");
                    } else {
                        let b = format!("data: {}\n\n", tools_list(with_record));
                        respond(
                            &mut c,
                            "200 OK",
                            "Content-Type: text/event-stream\r\n",
                            b.as_bytes(),
                        );
                    }
                } else {
                    respond(&mut c, "202 Accepted", "", b"");
                }
            } else if line.starts_with("GET /record.mp4?seconds=") {
                respond(
                    &mut c,
                    "200 OK",
                    "Content-Type: video/mp4\r\nX-Record-Fps: 30\r\n",
                    &mp4,
                );
            } else {
                respond(&mut c, "404 Not Found", "", b"");
            }
        }
    });
    Server { base, stop }
}

fn run(base: &str, key: &str, secs: &str) -> Output {
    Command::new("sh")
        .arg(script())
        .arg(base)
        .arg(secs)
        .env("TAILVISION_KEY", key)
        .env("TMPDIR", std::env::temp_dir())
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn fixture(secs: u32) -> Option<Vec<u8>> {
    if !(have("ffprobe") && have("ffmpeg")) {
        return None;
    }
    let p: PathBuf = std::env::temp_dir().join(format!("record_check_{}.mp4", std::process::id()));
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc=size=64x48:rate=10:duration={secs}"))
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(&p)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        return None; // e.g. ffmpeg built without libx264
    }
    let b = std::fs::read(&p).ok();
    let _ = std::fs::remove_file(&p);
    b
}

#[test]
fn script_parses() {
    let st = Command::new("sh").arg("-n").arg(script()).status().unwrap();
    assert!(st.success());
}

#[test]
fn usage_without_arguments_fails() {
    let o = Command::new("sh").arg(script()).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn missing_record_tool_fails() {
    let s = serve(false, b"not an mp4".to_vec());
    let o = run(&s.base, "secret", "2");
    let out = text(&o);
    assert!(!o.status.success(), "{out}");
    assert!(
        out.contains("FAIL mcp-tools: tool `record` is missing"),
        "{out}"
    );
}

#[test]
fn wrong_key_fails() {
    let s = serve(true, b"x".to_vec());
    let o = run(&s.base, "wrong", "2");
    let out = text(&o);
    assert!(!o.status.success(), "{out}");
    assert!(out.contains("FAIL mcp-tools"), "{out}");
    assert!(out.contains("FAIL http-record: HTTP 401"), "{out}");
}

#[test]
fn good_unit_passes_every_step() {
    let Some(mp4) = fixture(2) else {
        eprintln!("skipping: ffprobe/ffmpeg (with libx264) not available");
        return;
    };
    let s = serve(true, mp4);
    let o = run(&s.base, "secret", "2");
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    for name in [
        "mcp-tools",
        "http-record",
        "ffprobe",
        "ffmpeg-decode",
        "headers",
    ] {
        assert!(out.contains(&format!("PASS {name}:")), "{name}: {out}");
    }
    assert!(out.contains("codec=h264"), "{out}");
    assert!(out.contains("X-Record-Fps"), "{out}");
}

#[test]
fn wrong_duration_fails() {
    let Some(mp4) = fixture(2) else {
        eprintln!("skipping: ffprobe/ffmpeg (with libx264) not available");
        return;
    };
    let s = serve(true, mp4);
    let o = run(&s.base, "secret", "8");
    let out = text(&o);
    assert!(!o.status.success(), "{out}");
    assert!(out.contains("FAIL ffprobe: duration"), "{out}");
}
