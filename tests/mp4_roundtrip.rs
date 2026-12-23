// SPDX-License-Identifier: MIT
//! Round trip: `src/mp4.rs` writes, `src/mp4_probe.rs` reads back size, sample
//! count, duration, average fps and the frame-delta spread (VFR). When
//! ffprobe is on PATH its numbers must agree too. Files go under the target
//! dir. The decode checks live in `tests/mp4_ffprobe.rs`.

#![allow(dead_code)]

#[path = "../src/mp4.rs"]
mod mp4;
#[path = "../src/mp4_probe.rs"]
mod mp4_probe;

use std::path::{Path, PathBuf};
use std::process::Command;

struct Bits(Vec<u8>, u32);
impl Bits {
    fn bit(&mut self, b: u32) {
        if self.1.is_multiple_of(8) {
            self.0.push(0);
        }
        if b != 0 {
            *self.0.last_mut().unwrap() |= 0x80 >> (self.1 % 8);
        }
        self.1 += 1;
    }
    fn ue(&mut self, v: u32) {
        let x = v + 1;
        let n = 32 - x.leading_zeros();
        for _ in 1..n {
            self.bit(0);
        }
        for i in (0..n).rev() {
            self.bit((x >> i) & 1);
        }
    }
}

/// Baseline-profile SPS for `w`x`h` (cropped from whole macroblocks).
fn sps(w: u32, h: u32) -> Vec<u8> {
    let (mw, mh) = (w.div_ceil(16), h.div_ceil(16));
    let (cr, cb) = ((mw * 16 - w) / 2, (mh * 16 - h) / 2);
    let mut b = Bits(vec![], 0);
    b.ue(0); // sps id
    b.ue(0); // log2_max_frame_num - 4
    b.ue(2); // poc type 2
    b.ue(1); // max refs
    b.bit(0);
    b.ue(mw - 1);
    b.ue(mh - 1);
    b.bit(1); // frame_mbs_only
    b.bit(1); // direct 8x8
    if cr + cb > 0 {
        b.bit(1);
        b.ue(0);
        b.ue(cr);
        b.ue(0);
        b.ue(cb);
    } else {
        b.bit(0);
    }
    b.bit(0); // no VUI
    b.bit(1); // stop bit
    let mut v = vec![0x67, 66, 0xC0, 40];
    v.extend(b.0);
    assert!(!v.windows(2).any(|p| p == [0, 0]), "needs no escaping");
    v
}

const PPS: [u8; 4] = [0x68, 0xCE, 0x3C, 0x80];

/// Access unit `i`: IDR (with SPS/PPS) every 30th frame, else a P slice.
fn unit(sps: &[u8], i: usize) -> Vec<u8> {
    let mut v = vec![];
    if i.is_multiple_of(30) {
        for n in [sps, &PPS[..]] {
            v.extend([0, 0, 0, 1]);
            v.extend(n);
        }
        v.extend([0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21, 0xA0, 0x11, 0x22]);
    } else {
        v.extend([0, 0, 1, 0x41, 0x9A, 0x24, 0x6C, 0x41, 0x33, 0x55]);
    }
    v
}

/// Cleanup for the runtime fallback directory; `None` when the compile-time
/// target tmp dir is used (host behaviour: leave files as they were).
struct Cleanup(Option<PathBuf>);

impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Some(d) = &self.0 {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// `(dir, cleanup)`: the compile-time `CARGO_TARGET_TMPDIR` only if it exists
/// at runtime (never created here), else a per-process dir under
/// `std::env::temp_dir()` that the guard removes.
fn scratch_dir(name: &str) -> (PathBuf, Cleanup) {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    if base.is_dir() {
        let d = base.join("mp4_roundtrip");
        std::fs::create_dir_all(&d).unwrap();
        (d, Cleanup(None))
    } else {
        let d = std::env::temp_dir().join(format!("mp4_roundtrip_{}_{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        (d.clone(), Cleanup(Some(d)))
    }
}

fn path(name: &str) -> (PathBuf, Cleanup) {
    let (d, g) = scratch_dir(name);
    (d.join(format!("{name}.mp4")), g)
}

fn ffprobe_json(p: &std::path::Path) -> Option<(f64, u64, f64)> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .arg("stream=avg_frame_rate,nb_frames:format=duration")
        .args(["-of", "default=nw=1"])
        .arg(p)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    let get = |k: &str| {
        s.lines()
            .find_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix('=')))
            .map(str::to_string)
    };
    let afr = get("avg_frame_rate")?;
    let (n, d) = afr.split_once('/')?;
    let fps = n.parse::<f64>().ok()? / d.parse::<f64>().ok()?;
    Some((
        fps,
        get("nb_frames")?.parse().ok()?,
        get("duration")?.parse().ok()?,
    ))
}

/// Write frames at `fps` for `secs` seconds, skipping the indices in `drop`,
/// then read the file back and compare.
fn roundtrip(name: &str, (w, h): (u32, u32), fps: f64, secs: f64, drop: &[usize]) {
    let (p, _guard) = path(name);
    let sps = sps(w, h);
    let total = (secs * fps).round() as usize;
    let mut wr = mp4::Mp4Writer::create(&p).unwrap();
    let mut written = 0u32;
    for i in 0..total {
        if drop.contains(&i) {
            continue;
        }
        let pts = (i as f64 * 1e6 / fps).round() as u64;
        wr.write_access_unit(&unit(&sps, i), 5_000_000 + pts)
            .unwrap();
        written += 1;
    }
    let info = wr.finish().unwrap();
    assert_eq!(info.frames, written, "{name}: writer frame count");

    let pr = mp4_probe::probe(&p).unwrap();
    assert_eq!((pr.width, pr.height), (w, h), "{name}: avc1 size");
    assert_eq!(pr.codec, "avc1", "{name}");
    assert_eq!(pr.sample_count, written, "{name}: sample count");
    let frame = 1.0 / fps;
    assert!(
        (pr.duration_s - secs).abs() <= frame + 1e-3,
        "{name}: duration {} vs wall {secs}",
        pr.duration_s
    );
    assert!(
        (pr.duration_s - info.duration_us as f64 / 1e6).abs() <= frame + 1e-3,
        "{name}: probe vs writer duration"
    );
    let want_fps = written as f64 / secs;
    assert!(
        (pr.avg_fps - want_fps).abs() <= want_fps * 0.01 + 1.0 / secs,
        "{name}: avg fps {} vs {want_fps}",
        pr.avg_fps
    );
    if drop.is_empty() {
        assert!(
            (pr.max_frame_delta_s - frame).abs() <= 2.0 / 90_000.0 + 1e-6,
            "{name}: constant delta, max {} vs {frame}",
            pr.max_frame_delta_s
        );
        assert!(pr.max_frame_delta_s - pr.min_frame_delta_s <= 2.0 / 90_000.0 + 1e-6);
    } else {
        assert!(
            pr.max_frame_delta_s >= 1.9 * frame,
            "{name}: gap of a dropped frame must show, max {}",
            pr.max_frame_delta_s
        );
        assert!(pr.max_frame_delta_s <= 2.0 * frame + 3.0 / 90_000.0);
        assert!(pr.min_frame_delta_s <= frame + 2.0 / 90_000.0);
    }

    match ffprobe_json(&p) {
        Some((ffps, nb, dur)) => {
            assert_eq!(nb, written as u64, "{name}: ffprobe nb_frames");
            assert!(
                (dur - pr.duration_s).abs() <= frame,
                "{name}: ffprobe dur {dur}"
            );
            assert!(
                (ffps - pr.avg_fps).abs() <= pr.avg_fps * 0.02 + 0.5,
                "{name}: ffprobe fps {ffps} vs {}",
                pr.avg_fps
            );
        }
        None => eprintln!("mp4_roundtrip {name}: ffprobe not available, comparison skipped"),
    }
    let _ = std::fs::remove_file(&p);
}

const FULL: (u32, u32) = (2304, 1296);

#[test]
fn mp4_roundtrip_cfr_30() {
    roundtrip("cfr30", FULL, 30.0, 15.0, &[]);
}

#[test]
fn mp4_roundtrip_cfr_56() {
    roundtrip("cfr56", FULL, 56.0, 15.0, &[]);
}

#[test]
fn mp4_roundtrip_cfr_120() {
    roundtrip("cfr120", (1536, 864), 120.0, 15.0, &[]);
}

#[test]
fn mp4_roundtrip_vfr_56_with_41_drops() {
    // 840 frames, every 20th (offset 10) skipped, 41 in all.
    let drops: Vec<usize> = (0..41).map(|k| 10 + 20 * k).collect();
    assert_eq!(drops.len(), 41);
    roundtrip("vfr56", FULL, 56.0, 15.0, &drops);
}

#[test]
fn mp4_roundtrip_short_half_second() {
    roundtrip("short", FULL, 30.0, 0.5, &[]);
}

#[test]
fn mp4_roundtrip_long_60_s() {
    roundtrip("long", (1536, 864), 56.0, 60.0, &[]);
}

#[test]
fn mp4_roundtrip_odd_sizes() {
    roundtrip("size1536", (1536, 864), 30.0, 2.0, &[]);
    roundtrip("crop470", (470, 410), 56.0, 3.0, &[]);
    roundtrip("crop470_vfr", (470, 410), 56.0, 3.0, &[50, 100]);
}
