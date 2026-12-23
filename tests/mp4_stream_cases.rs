// SPDX-License-Identifier: MIT
//! MP4 writer stream cases: payloads go to disk as they arrive (the file
//! grows before `finish`), dropped frames keep their gaps in `stts`, and
//! ffprobe accepts the result (skipped with a note when it is missing).
//!
//! `Mp4Writer::table_bytes` is `#[cfg(test)]` inside the library, so it is
//! not visible here; the streaming check reasons from file growth instead.
#![allow(dead_code)]

#[path = "../src/mp4.rs"]
mod mp4;

use std::path::{Path, PathBuf};
use std::process::Command;

struct W(Vec<u8>, u32);
impl W {
    fn bit(&mut self, b: u32) {
        if self.1.is_multiple_of(8) {
            self.0.push(0);
        }
        if b != 0 {
            *self.0.last_mut().unwrap() |= 0x80 >> (self.1 % 8);
        }
        self.1 += 1;
    }
    fn bits(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            self.bit((v >> i) & 1);
        }
    }
    fn ue(&mut self, v: u32) {
        let x = v as u64 + 1;
        let len = 64 - x.leading_zeros();
        self.bits(0, len - 1);
        self.bits(x as u32, len);
    }
}

/// High-profile SPS, 64x48, no VUI (emulation prevention not needed here).
fn sps() -> Vec<u8> {
    let mut w = W(Vec::new(), 0);
    w.bits(100, 8);
    w.bits(0, 8);
    w.bits(40, 8);
    w.ue(0);
    w.ue(1);
    w.ue(0);
    w.ue(0);
    w.bit(0);
    w.bit(0);
    w.ue(0);
    w.ue(2);
    w.ue(1);
    w.bit(0);
    w.ue(3);
    w.ue(2);
    w.bit(1);
    w.bit(1);
    w.bit(0);
    w.bit(0);
    w.bit(1);
    let mut nal = vec![0x67];
    for &b in &w.0 {
        // The writer only emits bytes > 3 or isolated zeros; escape anyway.
        nal.push(b);
    }
    nal
}

fn au(idr: bool, payload: usize) -> Vec<u8> {
    let mut v = Vec::new();
    if idr {
        for n in [&sps()[..], &[0x68u8, 0xce, 0x3c, 0x80][..]] {
            v.extend_from_slice(&[0, 0, 0, 1]);
            v.extend_from_slice(n);
        }
        v.extend_from_slice(&[0, 0, 0, 1, 0x65]);
    } else {
        v.extend_from_slice(&[0, 0, 0, 1, 0x41]);
    }
    v.extend((0..payload).map(|i| 0x10 + (i % 200) as u8));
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
        let d = base.join(format!("mp4_stream_{name}"));
        std::fs::create_dir_all(&d).unwrap();
        (d, Cleanup(None))
    } else {
        let d = std::env::temp_dir().join(format!("mp4_stream_{}_{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        (d.clone(), Cleanup(Some(d)))
    }
}

fn tmp(name: &str) -> (PathBuf, Cleanup) {
    let (d, g) = scratch_dir(name);
    (d.join("out.mp4"), g)
}

/// Write `pts_us` with a 30-frame GOP and `payload`-byte samples.
fn write(path: &Path, pts_us: &[u64], payload: usize) -> mp4::Mp4Info {
    let (idr, p) = (au(true, payload), au(false, payload));
    let mut w = mp4::Mp4Writer::create(path).unwrap();
    for (i, &t) in pts_us.iter().enumerate() {
        w.write_access_unit(if i % 30 == 0 { &idr } else { &p }, t)
            .unwrap();
    }
    w.finish().unwrap()
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

/// Find a box inside `[start, end)` of `b` by walking sibling boxes.
fn child(b: &[u8], start: usize, end: usize, tag: &[u8; 4]) -> Option<(usize, usize)> {
    let mut at = start;
    while at + 8 <= end {
        let size = be32(b, at) as usize;
        if size < 8 || at + size > end {
            return None;
        }
        if &b[at + 4..at + 8] == tag {
            return Some((at + 8, at + size));
        }
        at += size;
    }
    None
}

/// Sample durations (ticks) from stts, and whether a ctts box exists.
fn stts(file: &[u8]) -> (u32, Vec<u32>, bool) {
    assert_eq!(&file[36..40], b"mdat");
    let mdat = u64::from_be_bytes(file[40..48].try_into().unwrap()) as usize;
    let moov = 32 + mdat;
    assert_eq!(&file[moov + 4..moov + 8], b"moov", "moov follows mdat");
    let (s, e) = (moov + 8, file.len());
    let (s, e) = child(file, s, e, b"trak").unwrap();
    let (s, e) = child(file, s, e, b"mdia").unwrap();
    let (ms, _) = child(file, s, e, b"mdhd").unwrap();
    let timescale = be32(file, ms + 12);
    let (s, e) = child(file, s, e, b"minf").unwrap();
    let (s, e) = child(file, s, e, b"stbl").unwrap();
    let has_ctts = child(file, s, e, b"ctts").is_some();
    let (ts, te) = child(file, s, e, b"stts").unwrap();
    let n = be32(file, ts + 4) as usize;
    assert_eq!(te - ts, 8 + 8 * n, "stts length");
    let mut durs = Vec::new();
    for i in 0..n {
        let (c, d) = (be32(file, ts + 8 + 8 * i), be32(file, ts + 12 + 8 * i));
        durs.extend(std::iter::repeat_n(d, c as usize));
    }
    (timescale, durs, has_ctts)
}

#[test]
fn mp4_streams_payload_to_disk_before_finish() {
    let (path, _guard) = tmp("stream");
    let (idr, p) = (au(true, 50_000), au(false, 50_000));
    let mut w = mp4::Mp4Writer::create(&path).unwrap();
    let n = 3000usize;
    let mut written = 0u64;
    let mut checks = 0;
    for i in 0..n {
        w.write_access_unit(if i % 30 == 0 { &idr } else { &p }, i as u64 * 33_333)
            .unwrap();
        written += 4 + 50_001;
        if i % 500 == 499 {
            // Only the 64 KiB BufWriter (plus slack) may still be in memory.
            let on_disk = std::fs::metadata(&path).unwrap().len();
            assert!(
                on_disk + 128 * 1024 >= written,
                "after {} samples only {on_disk} of {written} payload bytes on disk",
                i + 1
            );
            checks += 1;
        }
    }
    assert_eq!(checks, 6);
    assert!(written > 150_000_000);
    let info = w.finish().unwrap();
    let size = std::fs::metadata(&path).unwrap().len();
    assert_eq!(info.frames as usize, n);
    assert_eq!(info.bytes, size);
    // moov adds only per-sample table bytes (sizes 4 B + stts runs + stss).
    assert!(
        size <= written + 48 + 16 * n as u64 + 4096,
        "file {size} vs payload {written}"
    );
    std::fs::remove_file(&path).ok();
}

#[test]
fn mp4_variable_frame_timing_keeps_gaps_in_stts() {
    let (path, _guard) = tmp("vfr");
    // 33 ms frames with a 100 ms hole after frame 9 and a 233 ms hole after 39.
    let mut pts = Vec::new();
    let mut t = 0u64;
    for i in 0..60 {
        pts.push(t);
        t += match i {
            9 => 100_000,
            39 => 233_000,
            _ => 33_000,
        };
    }
    let info = write(&path, &pts, 300);
    let file = std::fs::read(&path).unwrap();
    let (ts, durs, has_ctts) = stts(&file);
    assert_eq!(ts, 90_000);
    assert!(!has_ctts, "no B-frames, so no ctts box expected");
    assert_eq!(durs.len(), 60);
    let ticks = |us: u64| (us * 90_000 / 1_000_000) as i64;
    for (i, &d) in durs.iter().enumerate() {
        let want = match i {
            9 => ticks(100_000),
            39 => ticks(233_000),
            59 => ticks(33_000), // last repeats the one before
            _ => ticks(33_000),
        };
        assert!(
            (d as i64 - want).abs() <= 1,
            "sample {i}: {d} ticks, want {want}"
        );
    }
    let total: u64 = durs.iter().map(|&d| d as u64).sum();
    let expect = pts[59] + 33_000 - pts[0];
    let got_us = total * 1_000_000 / 90_000;
    assert!(got_us.abs_diff(expect) < 100, "{got_us} vs {expect}");
    assert!(info.duration_us.abs_diff(expect) < 1000, "{info:?}");
    std::fs::remove_file(&path).ok();
}

fn ffprobe() -> Option<PathBuf> {
    let ok = Command::new("ffprobe")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("SKIP mp4_stream_cases: ffprobe not found on PATH");
        return None;
    }
    Some(PathBuf::from("ffprobe"))
}

#[test]
fn mp4_ffprobe_accepts_streamed_vfr_output() {
    let Some(ffprobe) = ffprobe() else { return };
    let (path, _guard) = tmp("ffprobe");
    let mut pts = Vec::new();
    let mut t = 0u64;
    for i in 0..300u64 {
        pts.push(t);
        t += if i == 149 { 100_000 } else { 33_333 };
    }
    write(&path, &pts, 20_000);
    let out = Command::new(&ffprobe)
        .args(["-v", "error", "-count_packets", "-show_entries"])
        .arg("stream=codec_name,width,height,nb_read_packets:format=duration")
        .args(["-of", "default=nw=1"])
        .arg(&path)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ffprobe failed: {err}");
    // The payload is made of fake NAL units, so ffprobe's h264 decoder always
    // warns (non-existing PPS ...). Only demuxer complaints indicate a broken
    // container.
    let demux_errors: Vec<&str> = err
        .lines()
        .filter(|l| l.starts_with("[mov,mp4,m4a"))
        .collect();
    assert!(
        demux_errors.is_empty(),
        "ffprobe demuxer complained: {demux_errors:?}"
    );
    assert!(text.contains("codec_name=h264"), "{text}");
    assert!(text.contains("nb_read_packets=300"), "{text}");
    let dur: f64 = text
        .lines()
        .find_map(|l| l.strip_prefix("duration="))
        .expect("duration")
        .parse()
        .unwrap();
    let expect = (pts[299] + 33_333) as f64 / 1e6 + 0.067;
    assert!(
        (dur - expect).abs() < 0.1,
        "duration {dur}, expected ~{expect}"
    );
    std::fs::remove_file(&path).ok();
}
