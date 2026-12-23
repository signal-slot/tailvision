// SPDX-License-Identifier: MIT
//! Integration test: files written by `src/mp4.rs` checked with ffprobe/ffmpeg.
//!
//! The test binary includes `src/mp4.rs` directly (tailvision is a binary
//! crate). It needs `ffprobe` and `ffmpeg` on PATH (or in the directory named
//! by `TV_FFMPEG_DIR`); without them every test prints a note and returns, so
//! it never fails for a missing tool.
//!
//! Fixture: `tests/fixtures/mp4/clip_64x48_30f_gop15.h264` — 30 frames of
//! 64x48 Annex-B H.264 (x264, no B-frames, one slice per frame, IDR every 15
//! frames, SPS/PPS repeated before each IDR). Regenerate with:
//! ffmpeg -f lavfi -i "color=c=blue:size=64x48:rate=30,drawbox=x=t*20:y=8:w=12:h=12:color=yellow:t=fill"
//!   -frames:v 30 -c:v libx264 -preset veryfast -bf 0 -x264-params
//!   keyint=15:min-keyint=15:scenecut=0:repeat-headers=1:bframes=0:slices=1:aud=0 -f h264 clip.h264

#[allow(dead_code)]
#[path = "../src/mp4.rs"]
mod mp4;

use mp4::{Mp4Info, Mp4Writer};
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &[u8] = include_bytes!("fixtures/mp4/clip_64x48_30f_gop15.h264");
const FIXTURE_FRAMES: usize = 30;

fn tool(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("TV_FFMPEG_DIR").map(PathBuf::from);
    let cand = dir.map(|d| d.join(name)).filter(|p| p.exists());
    let cand = cand.unwrap_or_else(|| PathBuf::from(name));
    Command::new(&cand)
        .arg("-version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|_| cand)
}

fn tools() -> Option<(PathBuf, PathBuf)> {
    match (tool("ffprobe"), tool("ffmpeg")) {
        (Some(p), Some(m)) => Some((p, m)),
        _ => {
            eprintln!("SKIP mp4_ffprobe: ffprobe/ffmpeg not found on PATH (or TV_FFMPEG_DIR)");
            None
        }
    }
}

/// Split Annex-B into access units: leading non-VCL NALs plus one VCL NAL
/// (type 1 or 5), each returned with start codes.
fn access_units(data: &[u8]) -> Vec<Vec<u8>> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i..i + 3] == [0, 0, 1] {
            starts.push(i);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut aus = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    for (k, &s) in starts.iter().enumerate() {
        let mut end = starts.get(k + 1).copied().unwrap_or(data.len());
        // trailing zero of a 4-byte start code belongs to the next NAL
        if k + 1 < starts.len() && end > s && data[end - 1] == 0 {
            end -= 1;
        }
        let nal = &data[s..end];
        cur.extend_from_slice(&[0]);
        cur.extend_from_slice(nal);
        if matches!(nal[3] & 0x1f, 1 | 5) {
            aus.push(std::mem::take(&mut cur));
        }
    }
    assert!(cur.is_empty(), "fixture ends with a non-VCL NAL");
    aus
}

/// Write `pts_us.len()` access units (fixture repeated) to `path`.
/// `pad` appends a filler NAL (type 12) of that many bytes to each unit.
fn write_mp4(path: &Path, pts_us: &[u64], pad: usize) -> (Mp4Info, usize) {
    let aus = access_units(FIXTURE);
    assert_eq!(aus.len(), FIXTURE_FRAMES);
    let mut w = Mp4Writer::create(path).unwrap();
    for (i, &t) in pts_us.iter().enumerate() {
        let mut au = aus[i % aus.len()].clone();
        if pad > 0 {
            au.extend_from_slice(&[0, 0, 0, 1, 0x0c]);
            au.extend(std::iter::repeat_n(0xffu8, pad));
            au.push(0x80);
        }
        w.write_access_unit(&au, t).unwrap();
    }
    let table = w.table_bytes();
    (w.finish().unwrap(), table)
}

/// Scratch directory under cargo's per-target tmp dir, removed on drop.
struct Scratch(PathBuf);

/// Base dir: the compile-time `CARGO_TARGET_TMPDIR` only if it exists at
/// runtime (never created here), else a per-process dir under
/// `std::env::temp_dir()`; either way `Scratch` removes its own subdir.
fn base_dir() -> PathBuf {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    if base.is_dir() {
        base.to_path_buf()
    } else {
        std::env::temp_dir().join(format!("mp4_ffprobe_{}", std::process::id()))
    }
}

impl Scratch {
    fn new(name: &str) -> Self {
        let d = base_dir().join(format!("mp4_ffprobe_{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        // In the fallback case the per-process parent is ours; remove it once
        // empty (fails harmlessly when another test's dir is still inside it).
        let parent = self.0.parent();
        if let (false, Some(parent)) = (Path::new(env!("CARGO_TARGET_TMPDIR")).is_dir(), parent) {
            let _ = std::fs::remove_dir(parent);
        }
    }
}

fn run(cmd: &mut Command) -> (String, String) {
    let o = cmd.output().unwrap();
    assert!(o.status.success(), "{cmd:?} failed: {o:?}");
    (
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

struct Probe {
    codec: String,
    width: u32,
    height: u32,
    nb_frames: u32,
    duration: f64,
    avg_fps: f64,
}

fn probe(ffprobe: &Path, f: &Path) -> Probe {
    let (out, _) = run(Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=codec_name,width,height,nb_read_frames,avg_frame_rate,duration",
            "-of",
            "default=nw=1",
        ])
        .arg(f));
    let get = |k: &str| {
        out.lines()
            .find_map(|l| l.strip_prefix(&format!("{k}=")))
            .unwrap_or_else(|| panic!("no {k} in {out}"))
            .to_string()
    };
    let rate = get("avg_frame_rate");
    let (n, d) = rate.split_once('/').unwrap();
    Probe {
        codec: get("codec_name"),
        width: get("width").parse().unwrap(),
        height: get("height").parse().unwrap(),
        nb_frames: get("nb_read_frames").parse().unwrap(),
        duration: get("duration").parse().unwrap(),
        avg_fps: n.parse::<f64>().unwrap() / d.parse::<f64>().unwrap(),
    }
}

/// (pts_time seconds, is keyframe) of every packet, in file order.
fn packets(ffprobe: &Path, f: &Path) -> Vec<(f64, bool)> {
    let (out, _) = run(Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=pts_time,flags",
            "-of",
            "csv=p=0",
        ])
        .arg(f));
    out.lines()
        .map(|l| {
            let (t, fl) = l.split_once(',').unwrap();
            (t.parse().unwrap(), fl.contains('K'))
        })
        .collect()
}

fn decode_is_silent(ffmpeg: &Path, f: &Path) {
    let o = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(f)
        .args(["-f", "null", "-"])
        .output()
        .unwrap();
    assert!(o.status.success(), "ffmpeg failed: {o:?}");
    let msg = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(msg.trim().is_empty(), "ffmpeg printed: {msg}");
}

fn check_constant(fps: u64, frames: usize) {
    let Some((ffprobe, ffmpeg)) = tools() else {
        return;
    };
    let dir = Scratch::new(&format!("cfr{fps}"));
    let path = dir.path().join("cfr.mp4");
    let pts: Vec<u64> = (0..frames as u64)
        .map(|i| 5_000_000 + i * 1_000_000 / fps)
        .collect();
    let (info, _) = write_mp4(&path, &pts, 0);
    assert_eq!(
        (info.width, info.height, info.frames),
        (64, 48, frames as u32)
    );

    let p = probe(&ffprobe, &path);
    assert_eq!(p.codec, "h264");
    assert_eq!((p.width, p.height), (64, 48));
    assert_eq!(p.nb_frames as usize, frames);
    let want = frames as f64 / fps as f64;
    assert!(
        (p.duration - want).abs() < 0.002,
        "duration {} vs {want}",
        p.duration
    );
    assert!(
        (p.avg_fps - fps as f64).abs() / (fps as f64) < 0.002,
        "avg_frame_rate {} vs {fps}",
        p.avg_fps
    );
    // the first timestamp is rebased to 0
    let pk = packets(&ffprobe, &path);
    assert_eq!(pk.len(), frames);
    assert!(pk[0].0.abs() < 1e-9);
    assert_eq!(pk.iter().filter(|p| p.1).count(), frames.div_ceil(15));
    decode_is_silent(&ffmpeg, &path);
}

#[test]
fn constant_30_fps() {
    check_constant(30, 60);
}

#[test]
fn constant_60_fps() {
    check_constant(60, 90);
}

#[test]
fn variable_timing_with_dropped_frames() {
    let Some((ffprobe, ffmpeg)) = tools() else {
        return;
    };
    let dir = Scratch::new("vfr");
    let path = dir.path().join("vfr.mp4");
    // 30 fps base; every few frames a gap of 2 or 3 intervals (dropped frames).
    let step = 33_333u64;
    let mut pts = Vec::new();
    let mut t = 1_234_567u64;
    for i in 0..FIXTURE_FRAMES * 2 {
        pts.push(t);
        t += step
            * match i % 7 {
                3 => 2,
                5 => 3,
                _ => 1,
            };
    }
    let (info, _) = write_mp4(&path, &pts, 0);
    assert_eq!(info.frames as usize, pts.len());

    let pk = packets(&ffprobe, &path);
    assert_eq!(pk.len(), pts.len());
    let mut by_pts: Vec<f64> = pk.iter().map(|p| p.0).collect();
    by_pts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    for (got, want) in by_pts.iter().zip(&pts) {
        let want = (want - pts[0]) as f64 / 1e6;
        // 90 kHz ticks: allow one tick of rounding
        assert!((got - want).abs() < 2.0 / 90_000.0, "pts {got} vs {want}");
    }
    let p = probe(&ffprobe, &path);
    assert_eq!(p.nb_frames as usize, pts.len());
    // the last sample repeats the previous duration
    let last_dur = (pts[pts.len() - 1] - pts[pts.len() - 2]) as f64 / 1e6;
    let want = (pts[pts.len() - 1] - pts[0]) as f64 / 1e6 + last_dur;
    assert!(
        (p.duration - want).abs() < 0.002,
        "duration {} vs {want}",
        p.duration
    );
    decode_is_silent(&ffmpeg, &path);
}

#[test]
fn sixty_seconds_at_120_fps_keeps_tables_small() {
    let Some((ffprobe, ffmpeg)) = tools() else {
        return;
    };
    let dir = Scratch::new("long");
    let frames = 60 * 120;
    let pts: Vec<u64> = (0..frames as u64).map(|i| i * 1_000_000 / 120).collect();

    let plain = dir.path().join("long.mp4");
    let (info, table_plain) = write_mp4(&plain, &pts, 0);
    assert_eq!(info.frames as usize, frames);
    // 4-byte size + 4-byte timestamp per sample, 4 bytes per sync sample:
    // nothing else is kept, whatever the sample payload.
    let syncs = frames / 15;
    assert_eq!(table_plain, 4 * (2 * frames + syncs));

    // Same timing, ~2 KB more per sample: mdat grows ~40x, the tables must not.
    let padded = dir.path().join("long_padded.mp4");
    let (info_pad, table_pad) = write_mp4(&padded, &pts, 2000);
    assert_eq!(
        table_pad, table_plain,
        "writer state grew with payload size"
    );
    assert!(
        info_pad.bytes > 10_000_000,
        "padding did not enlarge the mdat"
    );
    assert!(info_pad.bytes > 30 * info.bytes);

    for f in [&plain, &padded] {
        let p = probe(&ffprobe, f);
        assert_eq!(p.codec, "h264");
        assert_eq!(p.nb_frames as usize, frames);
        assert!((p.duration - 60.0).abs() < 0.01, "duration {}", p.duration);
        assert!((p.avg_fps - 120.0).abs() < 0.1, "fps {}", p.avg_fps);
        let pk = packets(&ffprobe, f);
        assert_eq!(pk.len(), frames);
        assert_eq!(pk.iter().filter(|p| p.1).count(), syncs);
        for (i, (t, _)) in pk.iter().enumerate() {
            let want = i as f64 / 120.0;
            assert!(
                (t - want).abs() < 2.0 / 90_000.0,
                "frame {i}: {t} vs {want}"
            );
        }
    }
    decode_is_silent(&ffmpeg, &plain);
    decode_is_silent(&ffmpeg, &padded);
}
