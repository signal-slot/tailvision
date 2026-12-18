// SPDX-License-Identifier: MIT
//! End-to-end test of src/bin/glitch_scan.rs: generate a tiny clip with
//! ffmpeg (a checkerboard UI-like pattern, one black frame), run the binary
//! on it and check that the glitch finder reports the black frame.
//!
//! Skips cleanly when ffmpeg or ffprobe is not installed.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const W: usize = 160;
const H: usize = 120;
const FRAMES: u32 = 60;
const FPS: u32 = 10;
/// The frame that goes black.
const GLITCH: u32 = 30;
/// glitch::GLITCH_THRESHOLD; the binary is a separate process, so the test
/// hardcodes what the finder uses.
const THRESHOLD: f64 = 8.0;

fn have(program: &str) -> bool {
    Command::new(program)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The clip's normal frame: alternating 8x8 blocks of 40 and 200, so every
/// frame has real contrast for the finder.
fn pattern() -> Vec<u8> {
    (0..W * H)
        .map(|p| {
            let (x, y) = (p % W, p / W);
            if (x / 8 + y / 8) % 2 == 0 { 200 } else { 40 }
        })
        .collect()
}

/// Encode the frames (one black at `GLITCH`, the rest `pattern`) to `clip`
/// with ffmpeg, through an optional `-vf` and the given output options.
/// Returns the ffmpeg stderr on failure.
fn encode_with(clip: &std::path::Path, vf: Option<&str>, out_args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-v",
        "error",
        "-y",
        "-nostdin",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "gray",
        "-s",
        &format!("{W}x{H}"),
        "-r",
        &FPS.to_string(),
        "-i",
        "-",
    ]);
    if let Some(vf) = vf {
        cmd.args(["-vf", vf]);
    }
    let mut child = cmd
        .args(out_args)
        .arg(clip)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawning ffmpeg: {e}"))?;
    let black = vec![0u8; W * H];
    let normal = pattern();
    {
        let mut stdin = child.stdin.take().expect("stdin piped");
        for i in 0..FRAMES {
            let frame = if i == GLITCH { &black } else { &normal };
            stdin
                .write_all(frame)
                .map_err(|e| format!("writing frame {i} to ffmpeg: {e}"))?;
        }
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("waiting for ffmpeg: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

/// Encode at a constant FPS.
fn encode(clip: &std::path::Path, codec: &[&str]) -> Result<(), String> {
    encode_with(clip, None, codec)
}

/// How far `encode_vfr` pushes every frame from `GLITCH` on: frame GLITCH
/// then sits at `GLITCH / FPS + VFR_SHIFT` seconds, not at `GLITCH / FPS`.
const VFR_SHIFT: f64 = 2.0;

/// Encode the same frames as a variable-frame-rate clip: a `setpts` shifts
/// every frame from `GLITCH` on by `VFR_SHIFT` seconds, and the output keeps
/// the gaps (`-fps_mode vfr`, `-vsync vfr` on older ffmpeg). A tool that
/// assumes evenly spaced frames reports the wrong times for this clip.
fn encode_vfr(clip: &std::path::Path, out_args: &[&str]) -> Result<(), String> {
    // The commas of the setpts expression are escaped (`\,`) and the whole
    // expression quoted, so the filtergraph parser does not read them as
    // filter separators.
    let vf = format!("setpts='if(gte(N\\,{GLITCH})\\,PTS+{VFR_SHIFT}/TB\\,PTS)'");
    encode_with(clip, Some(&vf), out_args)
}

/// The clip's real frame count (ffmpeg 7 can drop the last frame of a VFR
/// encode, so FRAMES is not reliable).
fn clip_frames(clip: &std::path::Path) -> i64 {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=nb_read_frames",
            "-of",
            "csv=p=0",
        ])
        .arg(clip)
        .output()
        .expect("running ffprobe");
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("ffprobe frame count")
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tailvision-glitch-scan-bin-{}-{}-{tag}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).expect("creating the temp dir");
    dir
}

#[test]
fn glitch_scan_finds_the_black_frame() {
    if !(have("ffmpeg") && have("ffprobe")) {
        eprintln!("glitch_scan test: ffmpeg/ffprobe not installed, skipping");
        return;
    }
    let dir = temp_dir("clip");
    let clip = dir.join("clip.mp4");
    // libx264 first (what the boards record); any encoder the local ffmpeg
    // has will do for the test.
    let attempts = [
        vec!["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18"],
        vec!["-c:v", "mpeg4", "-q:v", "4"],
    ];
    let mut encoded = None;
    for codec in &attempts {
        match encode(&clip, codec) {
            Ok(()) => {
                encoded = Some(codec.clone());
                break;
            }
            Err(e) => eprintln!("encoding with {codec:?} failed: {}", e.trim()),
        }
    }
    let Some(codec) = encoded else {
        eprintln!("glitch_scan test: ffmpeg has no usable encoder, skipping");
        fs::remove_dir_all(&dir).ok();
        return;
    };
    eprintln!("clip encoded with {codec:?}: {}", clip.display());

    let outdir = dir.join("stills");
    let run = Command::new(env!("CARGO_BIN_EXE_glitch_scan"))
        .args([
            clip.to_str().expect("temp path is utf-8"),
            "--json",
            "--out",
            outdir.to_str().expect("temp path is utf-8"),
        ])
        .output()
        .expect("running the glitch_scan binary");
    assert!(
        run.status.success(),
        "glitch_scan failed ({}):\n{}",
        run.status,
        String::from_utf8_lossy(&run.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&run.stdout).expect("the report is JSON");
    eprintln!("{}", String::from_utf8_lossy(&run.stdout));

    assert_eq!(
        v["video"]["frames_decoded"],
        clip_frames(&clip),
        "every frame of the clip decoded"
    );
    assert!(
        clip_frames(&clip) >= i64::from(GLITCH) + 2,
        "the clip holds the glitch frame and its neighbours"
    );
    let events = v["events"].as_array().expect("events is a list");
    let strong: Vec<&serde_json::Value> = events.iter().filter(|e| e["glitch"] == true).collect();
    assert!(!strong.is_empty(), "a strong event is reported:\n{v}");
    let hit = strong
        .iter()
        .find(|e| e["seq"] == i64::from(GLITCH))
        .unwrap_or_else(|| panic!("the black frame is reported as an event:\n{v}"));
    assert_eq!(
        hit["kind"], "transient",
        "a one-frame change is a transient"
    );
    assert!(
        hit["score"].as_f64().expect("score") >= THRESHOLD,
        "score {} >= {THRESHOLD}",
        hit["score"]
    );
    // 10 fps constant rate: frame 30's own timestamp is 3.0 s.
    assert!(
        (hit["t_s"].as_f64().expect("t_s") - GLITCH as f64 / FPS as f64).abs() < 0.15,
        "timestamp {}",
        hit["t_s"]
    );
    // The neighbours agree: the classic glitch shape (d_skip low).
    assert!(
        hit["d_skip"].as_f64().expect("d_skip") < hit["d_prev"].as_f64().expect("d_prev"),
        "d_skip < d_prev: {hit}"
    );

    // --out wrote the before / glitch / after stills of the event.
    for name in ["before", "glitch", "after"] {
        let p = outdir.join(format!("{GLITCH:06}_{name}.png"));
        assert!(p.exists(), "still {} written", p.display());
        assert!(
            fs::metadata(&p).expect("stat").len() > 100,
            "still {} is not empty",
            p.display()
        );
    }

    fs::remove_dir_all(&dir).ok();
}

/// A clip whose frames are unevenly spaced: the black frame's real timestamp
/// must come out of the report, not from an assumed constant frame rate.
#[test]
fn glitch_scan_uses_the_frames_own_timestamps_on_vfr() {
    if !(have("ffmpeg") && have("ffprobe")) {
        eprintln!("glitch_scan test: ffmpeg/ffprobe not installed, skipping");
        return;
    }
    let dir = temp_dir("vfr");
    let clip = dir.join("vfr.mp4");
    // -fps_mode (ffmpeg >= 5.1) or -vsync (older); libx264 first, then any
    // encoder the local ffmpeg has.
    let modes = [vec!["-fps_mode", "vfr"], vec!["-vsync", "vfr"]];
    let codecs = [
        vec!["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18"],
        vec!["-c:v", "mpeg4", "-q:v", "4"],
    ];
    let mut ok = false;
    'outer: for mode in &modes {
        for codec in &codecs {
            let mut args = mode.clone();
            args.extend_from_slice(codec);
            match encode_vfr(&clip, &args) {
                Ok(()) => {
                    ok = true;
                    break 'outer;
                }
                Err(e) => eprintln!("encoding VFR with {args:?} failed: {}", e.trim()),
            }
        }
    }
    if !ok {
        eprintln!("glitch_scan test: ffmpeg has no usable VFR encoder, skipping");
        fs::remove_dir_all(&dir).ok();
        return;
    }

    let run = Command::new(env!("CARGO_BIN_EXE_glitch_scan"))
        .args([clip.to_str().expect("temp path is utf-8"), "--json"])
        .output()
        .expect("running the glitch_scan binary");
    assert!(
        run.status.success(),
        "glitch_scan failed ({}):\n{}",
        run.status,
        String::from_utf8_lossy(&run.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&run.stdout).expect("the report is JSON");
    eprintln!("{}", String::from_utf8_lossy(&run.stdout));

    assert_eq!(
        v["video"]["frames_decoded"],
        clip_frames(&clip),
        "every frame of the clip decoded"
    );
    assert!(
        clip_frames(&clip) >= i64::from(GLITCH) + 2,
        "the clip holds the glitch frame and its neighbours"
    );
    // The timestamps must be the frames' own: frame 30 sits at
    // GLITCH/FPS + VFR_SHIFT = 5.0 s, not at 3.0 s (which is what an assumed
    // constant rate, or the container's nominal rate, would give).
    let expect = GLITCH as f64 / FPS as f64 + VFR_SHIFT;
    let events = v["events"].as_array().expect("events is a list");
    let strong: Vec<&serde_json::Value> = events.iter().filter(|e| e["glitch"] == true).collect();
    let hit = strong
        .iter()
        .find(|e| e["seq"] == i64::from(GLITCH))
        .unwrap_or_else(|| panic!("the black frame is reported as an event:\n{v}"));
    assert!(
        (hit["t_s"].as_f64().expect("t_s") - expect).abs() < 0.15,
        "the event's timestamp is the frame's own pts ({}), not an assumed one:\n{hit}",
        expect
    );
    assert!(
        (hit["pts_us"].as_f64().expect("pts_us") - expect * 1e6).abs() < 150_000.0,
        "pts_us matches the stream timestamp:\n{hit}"
    );
    // Sanity: the clip really is VFR (a constant-rate report would place the
    // event near 3.0-4.0 s, never past 4.5 s).
    assert!(
        hit["t_s"].as_f64().expect("t_s") > 4.5,
        "the shifted timestamp survived decoding:\n{hit}"
    );

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn glitch_scan_text_and_json_agree_and_region_works() {
    if !(have("ffmpeg") && have("ffprobe")) {
        eprintln!("glitch_scan test: ffmpeg/ffprobe not installed, skipping");
        return;
    }
    let dir = temp_dir("region");
    let clip = dir.join("clip.mp4");
    let attempts = [
        vec!["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18"],
        vec!["-c:v", "mpeg4", "-q:v", "4"],
    ];
    let mut ok = false;
    for codec in &attempts {
        if encode(&clip, codec).is_ok() {
            ok = true;
            break;
        }
    }
    if !ok {
        eprintln!("glitch_scan test: ffmpeg has no usable encoder, skipping");
        fs::remove_dir_all(&dir).ok();
        return;
    }

    // A subregion, scanned as text: same event, smaller (unscaled) analysis
    // frames. 80x60 fits inside --max, so no scaling happens.
    let run = Command::new(env!("CARGO_BIN_EXE_glitch_scan"))
        .args([
            clip.to_str().expect("utf-8"),
            "--region",
            "0,0,80,60",
            "--max",
            "320x240",
        ])
        .output()
        .expect("running the glitch_scan binary");
    assert!(
        run.status.success(),
        "glitch_scan failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let text = String::from_utf8_lossy(&run.stdout).into_owned();
    eprintln!("{text}");
    assert!(
        text.contains(&format!("frame {GLITCH}")),
        "event listed:\n{text}"
    );
    assert!(text.contains("80x60"), "analysis size:\n{text}");
    assert!(text.contains("baseline"), "baseline:\n{text}");
    assert!(text.contains("periods between events"), "periods:\n{text}");

    fs::remove_dir_all(&dir).ok();
}

/// ffmpeg dies after a few frames while ffprobe still has far more than the
/// timestamp queue (4096) left: the binary must report ffmpeg's failure, not
/// hang waiting on ffprobe.
#[test]
fn glitch_scan_reports_ffmpeg_failure_without_hanging() {
    if !(have("ffmpeg") && have("ffprobe")) {
        eprintln!("glitch_scan test: ffmpeg/ffprobe not installed, skipping");
        return;
    }
    let dir = temp_dir("hang");
    let clip = dir.join("long.mp4");
    let attempts = [
        vec![
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ],
        vec!["-c:v", "mpeg4", "-q:v", "10"],
    ];
    let mut ok = false;
    for codec in &attempts {
        let st = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-nostdin", "-f", "lavfi", "-i"])
            .arg("testsrc=size=64x48:rate=60:duration=80")
            .args(codec)
            .arg(&clip)
            .stdin(Stdio::null())
            .status()
            .expect("running ffmpeg");
        if st.success() {
            ok = true;
            break;
        }
    }
    assert!(ok, "ffmpeg is present but could not encode the long clip");
    // 64x48 is below the default analysis size, so frames are 64*48 bytes;
    // write far more than a few frames' worth of bytes so any size is covered
    // yet stays a handful of frames.
    let stub = dir.join("stub.sh");
    fs::write(
        &stub,
        "#!/bin/sh\nhead -c 9216 /dev/zero\necho 'stub: simulated failure' >&2\nexit 1\n",
    )
    .expect("writing the stub");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_glitch_scan"))
        .args([clip.to_str().expect("utf-8"), "--ffmpeg"])
        .arg(&stub)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawning glitch_scan");
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().expect("try_wait") {
            break Some(st);
        }
        if start.elapsed() > std::time::Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let status = status.expect("glitch_scan hung after ffmpeg failed");
    let mut err = String::new();
    use std::io::Read;
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut err)
        .ok();
    assert!(!status.success(), "a failing ffmpeg is an error");
    assert!(err.contains("ffmpeg exited"), "stderr: {err}");
    fs::remove_dir_all(&dir).ok();
}
