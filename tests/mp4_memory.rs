// SPDX-License-Identifier: MIT
//! The MP4 writer keeps only per-sample tables in RAM: its peak heap grows
//! with the frame count (a few dozen bytes per frame), never with the video
//! size. A counting global allocator measures the peak.

#[path = "../src/mp4.rs"]
mod mp4;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Counting;
static CUR: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn add(n: usize) {
    let now = CUR.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(now, Relaxed);
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            add(l.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            add(l.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        CUR.fetch_sub(l.size(), Relaxed);
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            if new >= l.size() {
                add(new - l.size());
            } else {
                CUR.fetch_sub(l.size() - new, Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static A: Counting = Counting;

/// Tests share the global counters, so they run one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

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

/// Removes the directory on drop, so an early panic does not leak it.
struct TempDir(std::path::PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Write `secs` seconds at `fps` with a 30-frame GOP; returns
/// (frames, payload bytes, peak heap growth, file size, table bytes).
fn record(secs: u32, fps: u32) -> (u32, u64, usize, u64, usize) {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("mp4_memory_{secs}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let _dir_guard = TempDir(dir.clone());
    let path = dir.join("out.mp4");
    let (sps, pps) = (sps(), [0x68u8, 0xce, 0x3c, 0x80]);
    // Pre-built access-unit buffers, reused for every frame.
    let mut idr = Vec::new();
    for n in [&sps[..], &pps[..]] {
        idr.extend_from_slice(&[0, 0, 0, 1]);
        idr.extend_from_slice(n);
    }
    idr.extend_from_slice(&[0, 0, 0, 1, 0x65]);
    idr.extend((0..20_000).map(|i| 0x10 + (i % 200) as u8));
    let mut p = vec![0, 0, 0, 1, 0x41];
    p.extend((0..2_000).map(|i| 0x10 + (i % 200) as u8));

    let frames = secs * fps;
    let base = CUR.load(Relaxed);
    PEAK.store(base, Relaxed);
    let mut w = mp4::Mp4Writer::create(&path).unwrap();
    let mut payload = 0u64;
    for i in 0..frames {
        let au = if i % 30 == 0 { &idr } else { &p };
        let pts = i as u64 * 1_000_000 / fps as u64;
        w.write_access_unit(au, pts).unwrap();
        // SPS/PPS are stripped from samples: 4-byte length + NAL.
        payload += if i % 30 == 0 { 4 + 20_001 } else { 4 + 2_001 };
    }
    let tables = w.table_bytes();
    let info = w.finish().unwrap();
    let peak = PEAK.load(Relaxed).saturating_sub(base);
    let size = std::fs::metadata(&path).unwrap().len();
    assert_eq!(info.frames, frames);
    assert_eq!(info.bytes, size);
    (frames, payload, peak, size, tables)
}

fn check(secs: u32) {
    let (frames, payload, peak, size, tables) = record(secs, 30);
    // File = payload + ftyp/mdat headers + moov (which grows with frames).
    assert!(size >= payload + 48, "file {size} < payload {payload}");
    assert!(
        size <= payload + 48 + 64 * frames as u64 + 4096,
        "file {size} too large for payload {payload}, {frames} frames"
    );
    // Tables: 8 bytes per sample + 4 per IDR.
    assert!(tables <= 9 * frames as usize, "tables {tables} bytes");
    // Peak heap: fixed buffers + a few dozen bytes per frame (Vec doubling,
    // moov build) -- and far below the video size.
    let bound = 512 * 1024 + 64 * frames as usize;
    assert!(
        peak <= bound,
        "{secs} s: peak heap {peak} > {bound} ({frames} frames)"
    );
    assert!(
        (peak as u64) * 4 < size,
        "{secs} s: peak {peak} not far below file size {size}"
    );
}

#[test]
fn mp4_memory_60s() {
    check(60);
}

#[test]
fn mp4_memory_600s() {
    check(600);
}

#[test]
fn mp4_memory_growth_is_per_frame_only() {
    // 10x the video must cost at most ~10x the per-frame bytes on top of a
    // constant: peak(600) - peak(60) <= 64 bytes * extra frames.
    let (f1, _, p1, _, _) = record(60, 30);
    let (f2, _, p2, _, _) = record(600, 30);
    assert!(
        p2.saturating_sub(p1) <= 64 * (f2 - f1) as usize,
        "peak grew {p1} -> {p2}"
    );
}
