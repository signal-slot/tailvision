// SPDX-License-Identifier: MIT
// Real-footage fixtures for the glitch finder: tests/fixtures/glitch-real/.
//
// Each case decodes a committed clip with ffmpeg exactly like the host tool
// `glitch_scan` does (gray, scaled to fit 320x240, frames never dropped),
// feeds the frames to `glitch::Finder` and checks the scores against what the
// footage's data note shows. Skips with a message when ffmpeg/ffprobe is not
// installed, like tests/glitch_clip_fixture.rs.
//
// Cases so far: the RT1170 LCD with no glitch (docs/glitch-tuning-2/rt1170.md).
// A tailvision-02 case (an induced blackout that must reach the threshold, a
// quiet clip) is another `#[test]` calling `scan()` and `ffmpeg_available()`.

#[allow(dead_code)]
#[path = "../src/glitch.rs"]
mod glitch;

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

const FIXTURE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/glitch-real");
const MAX_W: u32 = 320;
const MAX_H: u32 = 240;

fn tool_available(name: &str) -> bool {
    Command::new(name)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// True when both ffmpeg and ffprobe run; prints the SKIP line otherwise.
fn ffmpeg_available(what: &str) -> bool {
    let ok = tool_available("ffmpeg") && tool_available("ffprobe");
    if !ok {
        eprintln!("SKIP: ffmpeg/ffprobe not found in PATH; cannot decode {what}");
    }
    ok
}

/// (frame count, width, height) of the first video stream, decoded.
fn probe(path: &Path) -> (usize, u32, u32) {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,nb_read_frames",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .expect("run ffprobe");
    assert!(out.status.success(), "ffprobe failed on {}", path.display());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("ffprobe JSON");
    let s = &v["streams"][0];
    let n = s["nb_read_frames"]
        .as_str()
        .and_then(|x| x.parse().ok())
        .expect("nb_read_frames");
    (
        n,
        s["width"].as_u64().expect("width") as u32,
        s["height"].as_u64().expect("height") as u32,
    )
}

/// Run the glitch finder over a clip the way `glitch_scan` does. `fps` gives
/// the nominal frame times (the finder only needs them for its fps figure).
fn scan(path: &Path, fps: f64) -> glitch::Report {
    let (n, sw, sh) = probe(path);
    // Same fit as glitch_scan's `scale=...:force_original_aspect_ratio=decrease`.
    let k = (MAX_W as f64 / sw as f64)
        .min(MAX_H as f64 / sh as f64)
        .min(1.0);
    let (w, h) = (
        (sw as f64 * k).round() as u32,
        (sh as f64 * k).round() as u32,
    );
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-an", "-sn", "-fps_mode", "passthrough"])
        .args([
            "-vf",
            &format!(
                "scale=w=min(iw\\,{MAX_W}):h=min(ih\\,{MAX_H}):force_original_aspect_ratio=decrease"
            ),
            "-pix_fmt",
            "gray",
            "-f",
            "rawvideo",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("run ffmpeg");
    let mut out = child.stdout.take().expect("ffmpeg stdout");
    let mut finder = glitch::Finder::new(glitch::Config::default());
    let mut buf = vec![0u8; (w * h) as usize];
    let mut got = 0usize;
    while got < n && out.read_exact(&mut buf).is_ok() {
        let pts_us = (got as f64 / fps * 1e6).round() as u64;
        finder.push(got as u32, pts_us, w, h, &buf);
        got += 1;
    }
    drop(out);
    assert!(
        child.wait().expect("wait ffmpeg").success(),
        "ffmpeg failed"
    );
    assert_eq!(got, n, "{}: decoded frames", path.display());
    finder.finish()
}

fn print_scores(name: &str, r: &glitch::Report) {
    eprintln!(
        "{name}: {} frames, d1 median {:.2} p95 {:.2} max {:.2}, {} events, \
         threshold {} / min event {}",
        r.frames,
        r.baseline.median,
        r.baseline.p95,
        r.baseline.max,
        r.events.len(),
        glitch::GLITCH_THRESHOLD,
        glitch::MIN_EVENT_SCORE
    );
    for e in &r.events {
        eprintln!("  frame {} {} score {:.1}", e.seq, e.kind.as_str(), e.score);
    }
}

/// RT1170 LCD, lit, static home screen, real camera noise, no glitch
/// (clip A3 of docs/glitch-tuning-2/rt1170.md): the finder reports no event,
/// so nothing reaches GLITCH_THRESHOLD, and the noise floor sits far below
/// MIN_EVENT_SCORE.
#[test]
fn rt1170_quiet_has_no_glitch() {
    let clip = Path::new(FIXTURE_DIR).join("rt1170/quiet.mp4");
    assert!(clip.is_file(), "fixture missing: {}", clip.display());
    if !ffmpeg_available("tests/fixtures/glitch-real/rt1170/quiet.mp4") {
        return;
    }
    let r = scan(&clip, 1.0);
    print_scores("rt1170/quiet.mp4", &r);
    assert_eq!(r.frames, 26, "frame count");
    let worst = r.events.iter().map(|e| e.score).fold(0.0f32, f32::max);
    assert!(
        worst < glitch::GLITCH_THRESHOLD,
        "false positive: event score {worst} >= {}",
        glitch::GLITCH_THRESHOLD
    );
    assert!(
        r.events.is_empty(),
        "unexpected events on a glitch-free clip: {:?}",
        r.events
            .iter()
            .map(|e| (e.seq, e.score))
            .collect::<Vec<_>>()
    );
    // rt1170.md: median 0.62, p95/max 0.72; keep a wide margin.
    assert!(
        r.baseline.max < glitch::MIN_EVENT_SCORE,
        "noise max {} not below MIN_EVENT_SCORE",
        r.baseline.max
    );
}
