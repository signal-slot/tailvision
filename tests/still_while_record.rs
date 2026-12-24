// SPDX-License-Identifier: MIT
//! The still path next to the record path, on the host: the real tailvision
//! binary with a `cvi-still` wrapper (a still prints a small JPEG after
//! 0.2 s; `--codec` video mode runs `fake_cvi_still`).
//!
//! What the code does today (`App::shoot` and `App::record` in src/main.rs
//! share one tokio mutex; `src/camera_lock.rs` is not wired in yet): a still
//! that arrives during a recording is NOT refused with "camera busy" but
//! queued, and is served right after the recording ends. If record-wire
//! switches to `CameraLock`, case 2 must accept the plain busy error
//! instead (`camera busy: recording ...`); the test accepts both and only
//! insists on a clear reply, never a hang or a broken JPEG.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[path = "support/paths.rs"]
mod paths;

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
        let jpeg = bin.join("still.jpg");
        let mut buf = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut buf)
            .encode(
                &[128u8; 64 * 48 * 3],
                64,
                48,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        std::fs::write(&jpeg, buf).unwrap();
        // Video mode (--codec) goes to the fake; a still prints a tiny JPEG.
        std::fs::write(
            &still,
            format!(
                "#!/bin/sh\ncase \"$*\" in *--codec*) exec {} \"$@\";; esac\n\
                 sleep 0.2\ncat {}\n",
                paths::fake_cvi_still_bin().display(),
                jpeg.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&still, std::fs::Permissions::from_mode(0o755)).unwrap();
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
            let mut child = Command::new(paths::tailvision_bin())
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
    let dir = base.join(format!("still-while-record-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    WorkDir { path: dir, cleanup }
}

fn is_jpeg(r: &Resp) -> bool {
    r.status == 200
        && r.header("content-type") == Some("image/jpeg")
        && r.body.starts_with(&[0xFF, 0xD8])
}

fn timed_still(s: &Server, key: &str) -> (Resp, Duration) {
    let t = Instant::now();
    let r = get(s.port, "/shot.jpg", key, Duration::from_secs(60));
    (r, t.elapsed())
}

/// Case 1: with no recording, a still costs what the still program costs.
#[test]
fn still_without_recording_has_no_extra_delay() {
    let wd = work_dir("idle");
    let server = Server::start(&wd, "--fake-fast");
    let key = server.key();
    // Baseline: the wrapper itself.
    let t = Instant::now();
    let out = Command::new(server.dir.join("bin").join("cvi-still"))
        .output()
        .unwrap();
    let base = t.elapsed();
    assert!(out.stdout.starts_with(&[0xFF, 0xD8]));
    // A first call, then a second; both served.
    for n in 0..2 {
        let (r, took) = timed_still(&server, &key);
        assert!(
            is_jpeg(&r),
            "still {n}: status {} {}\n{}",
            r.status,
            String::from_utf8_lossy(&r.body),
            server.log()
        );
        eprintln!("still {n}: {took:?} (program alone {base:?})");
        // Generous: program + settle (100 ms) + server work, and slack for a
        // loaded CI machine; the record machinery adds nothing measurable.
        assert!(
            took < base + Duration::from_secs(5),
            "still took {took:?}, program alone {base:?}"
        );
    }
}

/// Cases 2 and 3: during a recording the still gets a clear reply, and
/// afterwards stills work again.
#[test]
fn still_during_and_after_a_recording() {
    let wd = work_dir("during");
    let server = Server::start(&wd, "--fake-fast");
    let key = server.key();
    let (idle, idle_took) = timed_still(&server, &key);
    assert!(is_jpeg(&idle), "idle still failed: {}", idle.status);

    let port = server.port;
    let k = key.clone();
    let rec = std::thread::spawn(move || {
        let t = Instant::now();
        let r = get(port, "/record.mp4?seconds=3", &k, Duration::from_secs(90));
        (r, t.elapsed())
    });
    std::thread::sleep(Duration::from_millis(1000));
    let (r, took) = timed_still(&server, &key);
    let (rr, rec_took) = rec.join().unwrap();
    assert_eq!(rr.status, 200, "recording: {}", server.log());
    eprintln!("still during recording: status {} after {took:?}", r.status);
    let body = String::from_utf8_lossy(&r.body).to_lowercase();
    if is_jpeg(&r) {
        // Today's behaviour: queued behind the recording, served after it.
        assert!(
            took < rec_took + Duration::from_secs(10) + idle_took,
            "queued still took {took:?}, recording {rec_took:?}"
        );
    } else {
        // CameraLock behaviour: a plain, immediate busy message.
        assert!(
            body.contains("busy") && body.contains("record"),
            "unclear reply to a still during a recording: {} {body}",
            r.status
        );
        assert!(took < Duration::from_secs(5), "busy reply took {took:?}");
    }

    // Case 3: after the recording the still path works again.
    let (r, _) = timed_still(&server, &key);
    assert!(
        is_jpeg(&r),
        "still after recording: {} {}",
        r.status,
        server.log()
    );
}
