// SPDX-License-Identifier: MIT
// Fixture check for tests/fixtures/glitch-clip/: the synthetic H.264 clips
// with known glitches used to test recording analysis on the host.
//
// Verifies with ffprobe that every clip listed in expected.json really has
// the codec, pixel format, dimensions, frame count and frame rate that file
// claims, that every glitch frame index/timestamp in expected.json is
// internally consistent, and that the committed fixture stays under its
// 300 KB size budget. Skips with a message when ffprobe is not installed
// (the fixture itself needs no tools to be read; only this check does).
//
// Deliberately does NOT decode pixels or run any glitch detection: that is
// the glitch finder's own tests, not this fixture's job.

use std::path::Path;
use std::process::Command;

const FIXTURE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/glitch-clip");
const SIZE_BUDGET_BYTES: u64 = 300 * 1024;

/// True when ffprobe runs at all.
fn ffprobe_available() -> bool {
    Command::new("ffprobe")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Probe one clip: codec_name, profile, pix_fmt, width, height,
/// avg_frame_rate and nb_read_frames (decoded frame count).
fn probe(path: &Path) -> serde_json::Value {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,profile,pix_fmt,width,height,avg_frame_rate,nb_read_frames",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .unwrap_or_else(|e| panic!("failed to run ffprobe on {}: {e}", path.display()));
    assert!(
        out.status.success(),
        "ffprobe failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("ffprobe JSON parse: {e}"));
    v["streams"]
        .as_array()
        .and_then(|a| a.first())
        .cloned()
        .unwrap_or_else(|| panic!("ffprobe found no video stream in {}", path.display()))
}

#[test]
fn clips_match_expected_json() {
    if !ffprobe_available() {
        eprintln!(
            "SKIP: ffprobe not found in PATH; install ffmpeg to check \
             tests/fixtures/glitch-clip/ (regenerate with make.sh)"
        );
        return;
    }

    let raw = std::fs::read_to_string(Path::new(FIXTURE_DIR).join("expected.json"))
        .expect("expected.json missing; run tests/fixtures/glitch-clip/make.sh");
    let expected: serde_json::Value =
        serde_json::from_str(&raw).expect("expected.json: invalid JSON");

    let want_codec = expected["codec"].as_str().expect("expected.json: codec");
    let want_profile = expected["profile"]
        .as_str()
        .expect("expected.json: profile");
    let want_pix_fmt = expected["pixel_format"]
        .as_str()
        .expect("expected.json: pixel_format");
    let want_w = expected["width"].as_u64().expect("expected.json: width");
    let want_h = expected["height"].as_u64().expect("expected.json: height");
    let want_frames = expected["frames"].as_u64().expect("expected.json: frames");
    let want_fps = expected["fps"].as_u64().expect("expected.json: fps");

    let clips = expected["clips"]
        .as_object()
        .expect("expected.json: clips object");
    assert!(!clips.is_empty(), "expected.json lists no clips");

    let mut total_bytes: u64 = 0;
    for (name, info) in clips {
        let path = Path::new(FIXTURE_DIR).join(name);
        assert!(path.is_file(), "fixture clip missing: {}", path.display());
        total_bytes += std::fs::metadata(&path).expect("stat clip").len();

        let s = probe(&path);
        assert_eq!(
            s["codec_name"].as_str(),
            Some(want_codec),
            "{name}: codec mismatch"
        );
        assert_eq!(
            s["profile"].as_str(),
            Some(want_profile),
            "{name}: profile mismatch"
        );
        assert_eq!(
            s["pix_fmt"].as_str(),
            Some(want_pix_fmt),
            "{name}: pixel format mismatch"
        );
        assert_eq!(s["width"].as_u64(), Some(want_w), "{name}: width mismatch");
        assert_eq!(
            s["height"].as_u64(),
            Some(want_h),
            "{name}: height mismatch"
        );
        // ffprobe reports frame counts as JSON strings.
        let got_frames = s["nb_read_frames"]
            .as_str()
            .and_then(|v| v.parse::<u64>().ok())
            .or_else(|| s["nb_read_frames"].as_u64());
        assert_eq!(
            got_frames,
            Some(want_frames),
            "{name}: decoded frame count mismatch"
        );
        // 60/1 for every clip; guard against a stray 30000/1001-style rate.
        assert_eq!(
            s["avg_frame_rate"].as_str(),
            Some(format!("{want_fps}/1").as_str()),
            "{name}: frame rate mismatch"
        );

        // Glitch bookkeeping must be self-consistent: indices in range,
        // timestamps == frame / fps.
        let glitches = info["glitches"].as_array().expect("clip: glitches array");
        for g in glitches {
            let frames = g["frames"].as_array().expect("glitch: frames array");
            let stamps = g["timestamps_seconds"]
                .as_array()
                .expect("glitch: timestamps array");
            assert_eq!(
                frames.len(),
                stamps.len(),
                "{name}: glitch frame/timestamp count mismatch"
            );
            for (f, t) in frames.iter().zip(stamps) {
                let f = f.as_u64().expect("glitch: frame index");
                assert!(
                    f < want_frames,
                    "{name}: glitch frame {f} outside 0..{want_frames}"
                );
                let t = t.as_f64().expect("glitch: timestamp");
                assert!(
                    (t - f as f64 / want_fps as f64).abs() < 1e-4,
                    "{name}: glitch timestamp {t} != frame {f} / {want_fps}"
                );
            }
        }
    }

    assert!(
        total_bytes < SIZE_BUDGET_BYTES,
        "fixture total {total_bytes} bytes exceeds the {} KB budget",
        SIZE_BUDGET_BYTES / 1024
    );
}
