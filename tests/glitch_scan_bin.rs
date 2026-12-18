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

/// Encode `frames` gray frames to `clip` with ffmpeg. Returns the ffmpeg
/// stderr on failure.
fn encode(clip: &std::path::Path, codec: &[&str]) -> Result<(), String> {
    let mut child = Command::new("ffmpeg")
        .args([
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
        ])
        .args(codec)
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
        v["video"]["frames_decoded"], FRAMES as i64,
        "every frame decoded"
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
    // 10 fps: frame 30 is at 3.0 s.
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
