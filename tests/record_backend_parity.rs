// SPDX-License-Identifier: MIT
//! Both recording backends answer the same core `record` contract.
//!
//! The LicheeRV Nano path (cvi-still video mode, TVR1 stream) and the
//! Raspberry Pi path (rpicam-vid) must hand the same core fields back in a
//! recording's info and end records, so one agent can read either board's
//! reply the same way. This runs the real recording path once per backend —
//! the tailvision server's `GET /record.mp4` route, which calls exactly
//! `record::record()`, the closest public entry point for an integration
//! test (the crate has no lib target, so the test binary cannot link the
//! recorder directly, and driving the route is driving that function) —
//! against host stand-ins for the two recorder programs: `fake_cvi_still`
//! (already a bin target, wrapped in a script literally named `cvi-still`)
//! and a small `rpicam-vid` script modelled on the stand-in in
//! `src/rpicam_vid.rs`'s tests. Each recording is 2 s at 30 fps at the
//! 64x48 fixture's small resolution, far below the 10 s test budget.
//!
//! Core fields required in both replies and compared:
//! - info: `fps`, `frame_period_us`, `exposure_us`, `fps_clamped`,
//!   `requested_fps`, `max_fps`
//! - end: `frames`, `dropped`, `encoder_errors`
//!
//! The MP4 path must also exist, and `src/mp4_probe.rs` must report an
//! H.264 (`avc1`) track whose measured fps matches the claimed fps within
//! 2 %.
//!
//! Pi-only fields (allowed in the Pi reply, exempt from the comparison; a
//! LicheeRV reply may also grow extras later — parity is the core list, not
//! the absence of extras):
//! - info: `backend`, `route`, `encoder`, `measured_on_a_pi`, `cores`,
//!   `bitrate`, `gop`, `level`, `warnings`
//! - end: `analysed`, `corrupt_frames`, `estimated_times`, `stopped`,
//!   `warnings`
//!
//! Both recordings use `analyse=0&crop=0` so the route resolves no screen
//! and never attempts a still capture, which the camera-less host stand-ins
//! could not serve; the core fields are unaffected. The glitch report is
//! not part of the core contract checked here.
//!
//! The two backends cannot run in one process: the still-program selector
//! (`libcamera::set_still`) is a process-wide once and the Pi branch is
//! selected through `PATH`, so the outer test re-runs this very test binary
//! as a `--exact record_backend_inner` subprocess per backend with the
//! stand-ins injected, and compares the core-field summaries the
//! subprocesses write. `mp4_probe` is included via #[path] (it stands
//! alone); its own fast byte-parsing tests run alongside.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[path = "support/paths.rs"]
mod paths;

use serde_json::{Value, json};

// Stands alone (and carries its own `#![allow(dead_code)]`); its fast
// byte-parsing unit tests run alongside.
#[path = "../src/mp4_probe.rs"]
mod mp4_probe;

/// Both backends are asked for the same recording.
const QUERY: &str = "/record.mp4?seconds=2&fps=30&crop=0&analyse=0";
const FPS: f64 = 30.0;
const EXPECT_FRAMES: u64 = 60;

/// The reply fields both backends must carry.
const INFO_CORE: [&str; 6] = [
    "fps",
    "frame_period_us",
    "exposure_us",
    "fps_clamped",
    "requested_fps",
    "max_fps",
];
const END_CORE: [&str; 3] = ["frames", "dropped", "encoder_errors"];

const CLIP: &[u8] = include_bytes!("fixtures/mp4/clip_64x48_30f_gop15.h264");

fn tmp_root(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let d = std::env::temp_dir().join(format!("tv-parity-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Removes the directory when dropped, so a test that panics early does not
/// leave it behind.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn exec755(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

// ------------------------------------------------------------ stand-ins

/// The `cvi-still` stand-in: a script with exactly that name (the recorder
/// is chosen when the still program's name ends in it) that runs the
/// `fake_cvi_still` bin target at video speed.
fn write_fake_cvi_still(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let script = dir.join("cvi-still");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nexec '{}' --fake-fast \"$@\"\n",
            paths::fake_cvi_still_bin().display()
        ),
    )
    .unwrap();
    exec755(&script);
    script
}

/// The `rpicam-vid` stand-in, modelled on the one in `src/rpicam_vid.rs`'s
/// tests: a script named `rpicam-vid` that honours `-t` and `--framerate`
/// like the real tool, streams the 30-frame 64x48 Annex-B fixture clip to
/// fd 3 and `--save-pts` timestamps to fd 4, then exits 0.
fn write_fake_rpicam_vid(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("clip.bin"), CLIP).unwrap();
    let script = dir.join("rpicam-vid");
    std::fs::write(
        &script,
        format!(
            r##"#!/bin/sh
cd '{dir}' || exit 1
t=2000; f=30
while [ $# -gt 0 ]; do
    case "$1" in
        -t) t=$2 ;;
        --framerate) f=$2 ;;
    esac
    shift
done
n=$(awk "BEGIN{{printf \"%d\", $t*$f/1000+0.5}}")
i=0
while [ "$i" -lt $((n/30)) ]; do cat clip.bin >&3; i=$((i+1)); done
echo "# timecode format v2" >&4
awk -v n="$n" -v f="$f" 'BEGIN{{for(i=0;i<n;i++) printf "%.3f\n", i*1000/f}}' >&4
exit 0
"##,
            dir = dir.display()
        ),
    )
    .unwrap();
    exec755(&script);
}

// ------------------------------------------------------------ server

/// A running tailvision server with its state and recording directories.
struct Server {
    child: Child,
    port: u16,
    state: PathBuf,
    record_dir: PathBuf,
    log: PathBuf,
}

impl Server {
    /// Starts one with the given extra arguments (which pick the backend)
    /// and an optional `PATH` prefix (the Pi stand-in directory).
    /// `board` is the `TAILVISION_DT_MODEL` and the device node a fake
    /// `TAILVISION_HW_ROOT` holds, so record_caps finds the board's encoder.
    fn start(
        root: &Path,
        extra: &[&str],
        path_prepend: Option<&Path>,
        board: (&str, &str),
    ) -> Server {
        let state = root.join("state");
        let record_dir = root.join("recordings");
        let log = root.join("server.log");
        let hw = root.join("hw");
        let node = hw.join(board.1);
        std::fs::create_dir_all(node.parent().unwrap()).unwrap();
        std::fs::write(&node, b"").unwrap();
        let port = free_port();
        let logf = std::fs::File::create(&log).unwrap();
        let path = match path_prepend {
            Some(d) => format!(
                "{}:{}",
                d.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
            None => std::env::var("PATH").unwrap_or_default(),
        };
        let mut cmd = Command::new(paths::tailvision_bin());
        cmd.args([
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
        .args(extra)
        .env("RUST_LOG", "error")
        .env("PATH", path)
        .env("TAILVISION_DT_MODEL", board.0)
        .env("TAILVISION_HW_ROOT", &hw)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(logf.try_clone().unwrap()));
        let mut s = Server {
            child: cmd.spawn().unwrap(),
            port,
            state,
            record_dir,
            log,
        };
        s.wait_listening();
        s
    }

    fn wait_listening(&mut self) {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], self.port));
            if TcpStream::connect(addr).is_ok() {
                return;
            }
            if let Ok(Some(_)) = self.child.try_wait() {
                panic!("the server exited while starting up:\n{}", self.log_tail());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("the server did not start listening:\n{}", self.log_tail());
    }

    /// The access key the server minted into its config on first start;
    /// `/record.mp4` requires it even from loopback.
    fn key(&self) -> String {
        let cfg: Value =
            serde_json::from_slice(&std::fs::read(self.state.join("config.json")).unwrap())
                .expect("config.json");
        cfg["mcp_key"]
            .as_str()
            .expect("a minted access key")
            .to_string()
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
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

/// A plain HTTP/1.1 GET with a bearer token; the whole answer.
fn http_get(port: u16, path: &str, bearer: &str) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {bearer}\r\n\
         Accept: */*\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    s.flush().unwrap();
    let mut all = Vec::new();
    s.read_to_end(&mut all).unwrap();
    let sep = all
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP header end");
    let head = String::from_utf8_lossy(&all[..sep]).to_string();
    let body = all[sep + 4..].to_vec();
    let mut lines = head.lines();
    let status: u16 = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .expect("status line");
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
        .collect();
    (status, headers, body)
}

// ------------------------------------------------------------ the runs

/// One backend: record 2 s over the real route, check everything this
/// backend's own reply must satisfy, and return its core fields.
fn record_once(root: &Path, backend: &str) -> Value {
    let cvi_still = if backend == "cvi" {
        Some(write_fake_cvi_still(&root.join("fake-cvi")))
    } else {
        None
    };
    let pi_dir = if backend == "pi" {
        let dir = root.join("fake-pi");
        write_fake_rpicam_vid(&dir);
        Some(dir)
    } else {
        None
    };
    let (extra, prepend, board): (Vec<&str>, Option<&Path>, (&str, &str)) = match backend {
        "cvi" => (
            vec!["--csi-still", cvi_still.as_ref().unwrap().to_str().unwrap()],
            None,
            ("LicheeRv Nano", "dev/cvi_vc_enc0"),
        ),
        "pi" => (
            vec![],
            pi_dir.as_deref(),
            ("Raspberry Pi Zero 2 W", "dev/video11"),
        ),
        other => panic!("unknown backend {other}"),
    };
    let server = Server::start(root, &extra, prepend, board);
    let bearer = server.key();
    let (status, headers, body) = http_get(server.port, QUERY, &bearer);
    if status != 200 {
        let text = String::from_utf8_lossy(&body).to_string();
        panic!(
            "{backend}: GET {QUERY} answered {status}: {text}\n{}",
            server.log_tail()
        );
    }
    let id = headers
        .iter()
        .find(|(k, _)| k == "x-tailvision-recording")
        .map(|(_, v)| v.trim_matches('"').to_string())
        .expect("the x-tailvision-recording header naming the recording");
    let dir = server.record_dir.join(&id);
    let video = dir.join("video.mp4");
    assert!(video.is_file(), "{backend}: no MP4 at {}", video.display());
    let file = std::fs::read(&video).unwrap();
    assert_eq!(
        file.len(),
        body.len(),
        "{backend}: HTTP body is not the MP4"
    );

    let report: Value = serde_json::from_slice(&std::fs::read(dir.join("report.json")).unwrap())
        .expect("report.json");
    let (info, end) = (report["info"].clone(), report["end"].clone());
    for k in INFO_CORE {
        assert!(
            info.get(k).is_some_and(|v| !v.is_null()),
            "{backend}: reply's info lacks {k}: {info}"
        );
    }
    for k in END_CORE {
        assert!(
            end.get(k).is_some_and(|v| !v.is_null()),
            "{backend}: reply's end lacks {k}: {end}"
        );
    }

    let num = |v: &Value, k: &str| -> f64 {
        v[k].as_f64()
            .unwrap_or_else(|| panic!("{backend}: info.{k} is not a number: {v}"))
    };
    let fps = num(&info, "fps");
    let period = num(&info, "frame_period_us");
    let exposure = num(&info, "exposure_us");
    assert!((fps - FPS).abs() <= FPS * 0.02, "{backend}: info.fps {fps}");
    assert!(
        (period * fps - 1e6).abs() <= 1e4,
        "{backend}: frame period {period} us does not match fps {fps}"
    );
    assert!(
        exposure > 0.0 && exposure <= period,
        "{backend}: exposure_us {exposure} outside (0, {period}]"
    );
    assert_eq!(
        info["fps_clamped"].as_bool(),
        Some(false),
        "{backend}: fps_clamped: {info}"
    );
    assert!(
        (num(&info, "requested_fps") - FPS).abs() < f64::EPSILON,
        "{backend}: requested_fps: {info}"
    );
    assert!(
        num(&info, "max_fps") >= FPS,
        "{backend}: max_fps below the requested fps: {info}"
    );
    assert_eq!(
        end["frames"].as_u64(),
        Some(EXPECT_FRAMES),
        "{backend}: frames"
    );
    assert_eq!(end["dropped"].as_u64(), Some(0), "{backend}: dropped");
    assert_eq!(
        end["encoder_errors"].as_u64(),
        Some(0),
        "{backend}: encoder_errors"
    );

    // The MP4 on disk: an H.264 track, all frames of it, its measured fps
    // agreeing with what the reply claims (within 2 %).
    let p = mp4_probe::probe(&video).unwrap_or_else(|e| panic!("{backend}: probe: {e}"));
    assert_eq!(p.codec, "avc1", "{backend}: unexpected codec");
    assert_eq!(
        p.sample_count as u64, EXPECT_FRAMES,
        "{backend}: MP4 frames"
    );
    assert!(
        (p.avg_fps - fps).abs() <= fps * 0.02,
        "{backend}: MP4 {} fps vs claimed {fps}",
        p.avg_fps
    );
    assert!(
        (p.duration_s - EXPECT_FRAMES as f64 / fps).abs() <= 0.1,
        "{backend}: MP4 duration {}",
        p.duration_s
    );

    drop(server);
    let keep = |v: &Value, keys: &[&str]| -> Value {
        let mut m = serde_json::Map::new();
        for k in keys {
            m.insert((*k).to_string(), v[*k].clone());
        }
        Value::Object(m)
    };
    json!({
        "info": keep(&info, &INFO_CORE),
        "end": keep(&end, &END_CORE),
        "mp4": { "codec": p.codec, "avg_fps": p.avg_fps, "sample_count": p.sample_count },
    })
}

// ------------------------------------------------------------ tests

/// The real check, run once per backend as an `--exact record_backend_inner`
/// subprocess of this very binary (the backend picked through `TVP_BACKEND`,
/// the summary written to `TVP_OUT`); this test then compares the two.
///
/// If a core field ever goes missing on one backend, its run fails with
/// "lacks core field" — that is a parity gap for record-wire; keep the case
/// and fix the reply rather than dropping the field from the list.
#[test]
fn lichee_and_pi_record_replies_carry_the_same_core_fields() {
    let exe = std::env::current_exe().unwrap();
    let root = tmp_root("outer");
    let _root_guard = TempDir(root.clone());
    let mut summaries = Vec::new();
    for backend in ["cvi", "pi"] {
        let dir = root.join(backend);
        std::fs::create_dir_all(&dir).unwrap();
        let json_path = dir.join("summary.json");
        let log_path = dir.join("inner.log");
        let log = std::fs::File::create(&log_path).unwrap();
        let status = Command::new(&exe)
            .args(["--exact", "record_backend_inner", "--nocapture"])
            .env("TVP_BACKEND", backend)
            .env("TVP_ROOT", &dir)
            .env("TVP_OUT", &json_path)
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log))
            .status()
            .unwrap();
        let inner_log = std::fs::read_to_string(&log_path).unwrap_or_default();
        assert!(
            status.success(),
            "the {backend} backend run failed (see {}):\n{inner_log}",
            log_path.display()
        );
        summaries.push((backend, json_path));
    }

    let read = |who: &str, p: &Path| -> Value {
        let bytes = std::fs::read(p).unwrap_or_else(|e| panic!("{who}: {}: {e}", p.display()));
        serde_json::from_slice(&bytes).expect("summary json")
    };
    let cvi = read("LicheeRV", &summaries[0].1);
    let pi = read("Pi", &summaries[1].1);
    let num = |who: &str, v: &Value, b: &str, k: &str| -> f64 {
        v[b][k]
            .as_f64()
            .unwrap_or_else(|| panic!("{who}: {b}.{k} is not a number: {v}"))
    };

    // Both replies carry every core field...
    for (name, s) in [("LicheeRV", &cvi), ("Pi", &pi)] {
        for k in INFO_CORE {
            assert!(
                s["info"].get(k).is_some_and(|v| !v.is_null()),
                "{name}: info lacks core field {k}: {}",
                s["info"]
            );
        }
        for k in END_CORE {
            assert!(
                s["end"].get(k).is_some_and(|v| !v.is_null()),
                "{name}: end lacks core field {k}: {}",
                s["end"]
            );
        }
    }

    // ...with values that agree where they measure the same thing.
    for k in ["fps", "requested_fps", "frame_period_us"] {
        let a = num("LicheeRV", &cvi, "info", k);
        let b = num("Pi", &pi, "info", k);
        assert!(
            (a - b).abs() <= a.abs().max(b.abs()) * 0.02,
            "backends disagree on info.{k}: LicheeRV {a} vs Pi {b}"
        );
    }
    assert_eq!(
        cvi["info"]["fps_clamped"], pi["info"]["fps_clamped"],
        "backends disagree on info.fps_clamped"
    );
    for (name, s) in [("LicheeRV", &cvi), ("Pi", &pi)] {
        assert!(
            num(name, s, "info", "max_fps") >= FPS,
            "{name}: max_fps {} below the asked fps",
            s["info"]["max_fps"]
        );
        assert_eq!(
            s["end"]["frames"].as_u64(),
            Some(EXPECT_FRAMES),
            "{name}: frames"
        );
        assert_eq!(s["end"]["dropped"].as_u64(), Some(0), "{name}: dropped");
        assert_eq!(
            s["end"]["encoder_errors"].as_u64(),
            Some(0),
            "{name}: encoder_errors"
        );
        assert_eq!(
            s["mp4"]["codec"].as_str(),
            Some("avc1"),
            "{name}: MP4 codec"
        );
        assert!(
            (num(name, s, "mp4", "avg_fps") - num(name, s, "info", "fps")).abs() <= FPS * 0.02,
            "{name}: MP4 fps does not match the claimed fps within 2 %",
        );
    }

    println!(
        "core record fields: LicheeRV {} | Pi {}",
        cvi["info"], pi["info"]
    );
}

/// The per-backend run. A no-op unless the parity test drives it as a
/// subprocess (see above).
#[test]
fn record_backend_inner() {
    let Some(backend) = std::env::var("TVP_BACKEND").ok() else {
        eprintln!("record_backend_inner: driven by the parity test; nothing to do here");
        return;
    };
    let root = PathBuf::from(std::env::var("TVP_ROOT").expect("TVP_ROOT"));
    let out = PathBuf::from(std::env::var("TVP_OUT").expect("TVP_OUT"));
    let summary = record_once(&root, &backend);
    std::fs::write(&out, serde_json::to_vec_pretty(&summary).unwrap()).unwrap();
    println!("{backend} backend: core fields present and sane");
}
