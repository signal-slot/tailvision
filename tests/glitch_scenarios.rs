//! Glitch finder scenarios at real region sizes, with generated luma
//! sequences kept in memory. The binary crate has no library target, so the
//! module is included by path.

#[allow(dead_code, clippy::all)]
#[path = "../src/glitch.rs"]
mod glitch;

use glitch::{Config, Finder, GLITCH_THRESHOLD, Report};

/// The AM62P region on tailvision-01 and the M5Stack screen.
const SIZES: [(u32, u32); 2] = [(520, 510), (320, 240)];

fn hash(x: u32, y: u32, t: u32) -> u32 {
    let mut h = x
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(y.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(t.wrapping_mul(0xC2B2_AE35));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 13)
}

/// A UI-like picture: dark background, bright title bar, rows of "text"
/// (bars of different widths), `scroll` rows of vertical offset for the
/// text area, and +-1 level of sensor noise per frame.
fn ui(w: u32, h: u32, scroll: u32, t: u32) -> Vec<u8> {
    let mut v = vec![0u8; (w * h) as usize];
    let line = (h / 24).max(6);
    for y in 0..h {
        for x in 0..w {
            let base: i32 = if y < h / 10 {
                200
            } else {
                let yy = y + scroll;
                let row = yy / line;
                let inside = yy % line < line * 2 / 3;
                let len = 20 + hash(row, 7, 0) % (w - 40);
                if inside && x > 10 && x < 10 + len {
                    180 - (hash(x / 3, row, 1) % 60) as i32
                } else {
                    40
                }
            };
            let noise = (hash(x, y, t) % 3) as i32 - 1;
            v[(y * w + x) as usize] = (base + noise).clamp(0, 255) as u8;
        }
    }
    v
}

/// Feeds the frames to the finder one at a time, so only the frame being
/// pushed (plus the finder's own reference) is alive, not the whole clip.
fn run(w: u32, h: u32, fps: u32, frames: impl Iterator<Item = Vec<u8>>) -> Report {
    let mut f = Finder::new(Config { max_events: 40 });
    for (i, fr) in frames.enumerate() {
        f.push(i as u32, i as u64 * 1_000_000 / fps as u64, w, h, &fr);
    }
    f.finish()
}

fn found(r: &Report) -> Vec<u32> {
    let mut v: Vec<u32> = r
        .events
        .iter()
        .filter(|e| e.score >= GLITCH_THRESHOLD)
        .map(|e| e.seq)
        .collect();
    v.sort();
    v
}

/// Frame numbers of one event every 2.0 s, starting at 1.0 s.
fn event_frames(fps: u32, n: u32) -> Vec<u32> {
    (0..)
        .map(|k| fps + k * 2 * fps)
        .take_while(|&f| f + 3 < n)
        .collect()
}

fn scale(frame: &mut [u8], num: u32, den: u32) {
    for p in frame {
        *p = (*p as u32 * num / den).min(255) as u8;
    }
}

fn cases() -> Vec<(u32, u32, u32, u32)> {
    let mut c = vec![];
    for (w, h) in SIZES {
        for (fps, secs) in [(30, 20), (60, 15)] {
            c.push((w, h, fps, fps * secs));
        }
    }
    c
}

#[test]
fn flicker_every_two_seconds_on_static_ui() {
    for (w, h, fps, n) in cases() {
        let evs = event_frames(fps, n);
        let frames = (0..n).map(|i| {
            let mut f = ui(w, h, 0, i);
            if evs.contains(&i) {
                scale(&mut f, 3, 5);
            }
            f
        });
        let r = run(w, h, fps, frames);
        assert_eq!(found(&r), evs, "{w}x{h}@{fps}: {}", r.summary());
        assert!(r.banding.is_none());
    }
}

#[test]
fn flicker_stands_out_from_scrolling_baseline() {
    for (w, h, fps, n) in cases() {
        let evs = event_frames(fps, n);
        let frames = (0..n).map(|i| {
            let mut f = ui(w, h, i * 2, i);
            if evs.contains(&i) {
                scale(&mut f, 3, 5);
            }
            f
        });
        let r = run(w, h, fps, frames);
        assert_eq!(found(&r), evs, "{w}x{h}@{fps}: {}", r.summary());
        // The animation itself is clearly visible in the baseline, and every
        // glitch scores well above its p95.
        assert!(r.baseline.p95 > 1.0, "baseline {:?}", r.baseline);
        for e in r.events.iter().filter(|e| e.score >= GLITCH_THRESHOLD) {
            assert!(
                e.score > 2.0 * r.baseline.p95,
                "score {} vs baseline {:?}",
                e.score,
                r.baseline
            );
        }
    }
}

#[test]
fn torn_frame_is_found() {
    for (w, h, fps, n) in cases() {
        let at = fps + 3;
        let frames = (0..n).map(|i| {
            let mut f = ui(w, h, i, i);
            if i == at {
                // Lower 40 % comes from content shifted sideways.
                let (w, h) = (w as usize, h as usize);
                let src = f.clone();
                for y in h * 6 / 10..h {
                    for x in 0..w {
                        f[y * w + x] = src[y * w + (x + w / 8) % w];
                    }
                }
            }
            f
        });
        let r = run(w, h, fps, frames);
        assert_eq!(found(&r), vec![at], "{w}x{h}@{fps}: {}", r.summary());
    }
}

#[test]
fn single_black_frame_is_found() {
    for (w, h, fps, n) in cases() {
        let at = 2 * fps + 1;
        let frames = (0..n).map(|i| {
            if i == at {
                vec![0; (w * h) as usize]
            } else {
                ui(w, h, i, i)
            }
        });
        let r = run(w, h, fps, frames);
        assert_eq!(found(&r), vec![at], "{w}x{h}@{fps}: {}", r.summary());
        assert!(r.events[0].score >= GLITCH_THRESHOLD);
    }
}

#[test]
fn drifting_banding_alone_is_not_a_glitch() {
    for (w, h, fps, n) in cases() {
        let period = h as f32 / 6.0;
        let frames = (0..n).map(|i| {
            let mut f = ui(w, h, 0, i);
            let phase = i as f32 * 0.37;
            for y in 0..h as usize {
                let g = 1.0 + 0.12 * (std::f32::consts::TAU * (y as f32 / period - phase)).sin();
                for x in 0..w as usize {
                    let p = &mut f[y * w as usize + x];
                    *p = (*p as f32 * g).clamp(0.0, 255.0) as u8;
                }
            }
            f
        });
        let r = run(w, h, fps, frames);
        assert!(found(&r).is_empty(), "{w}x{h}@{fps}: {}", r.summary());
        assert!(r.banding.is_some(), "banding not reported: {}", r.summary());
    }
}

#[test]
fn analysis_throughput_at_520x510() {
    let (w, h, n) = (520u32, 510u32, 600u32);
    // Frames are generated lazily; only the time spent in `push` and
    // `finish` counts, as before when they were built up front.
    let mut finder = Finder::new(Config { max_events: 40 });
    let mut spent = std::time::Duration::ZERO;
    for i in 0..n {
        let fr = ui(w, h, i * 2, i);
        let t0 = std::time::Instant::now();
        finder.push(i, i as u64 * 1_000_000 / 60, w, h, &fr);
        spent += t0.elapsed();
    }
    let t0 = std::time::Instant::now();
    let r = finder.finish();
    spent += t0.elapsed();
    let dt = spent.as_secs_f64();
    let fps = n as f64 / dt;
    eprintln!(
        "glitch analysis: {n} frames {w}x{h} in {:.2} s = {fps:.0} frames/s ({:.2} ms/frame, {:.1}x real time at 60 fps){}",
        dt,
        dt * 1000.0 / n as f64,
        fps / 60.0,
        if cfg!(debug_assertions) {
            " [debug build]"
        } else {
            ""
        }
    );
    assert_eq!(r.frames, n);
    assert!(
        dt < n as f64 / 60.0 * 10.0,
        "analysis slower than 10x real time: {dt:.2} s for {n} frames at 60 fps"
    );
}
