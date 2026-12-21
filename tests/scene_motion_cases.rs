// SPDX-License-Identifier: MIT
//! Scene-motion detection on synthetic textured frames: persistent shifts and
//! slow drift are movement; sensor noise, brightness changes and one-frame
//! events are told apart as the module documents.

#[path = "../src/scene_motion.rs"]
mod scene_motion;

use scene_motion::{MIN_CONFIDENCE, SceneMotion};

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 13;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Checkerboard (8 px squares, low contrast) over smooth value noise, so
/// every offset has a distinct SAD.
fn tex(x: i32, y: i32) -> f32 {
    let l = 6;
    let (gx, gy) = (x.div_euclid(l), y.div_euclid(l));
    let (fx, fy) = (
        x.rem_euclid(l) as f32 / l as f32,
        y.rem_euclid(l) as f32 / l as f32,
    );
    let a = hash(gx, gy) * (1.0 - fx) + hash(gx + 1, gy) * fx;
    let b = hash(gx, gy + 1) * (1.0 - fx) + hash(gx + 1, gy + 1) * fx;
    let v = a * (1.0 - fy) + b * fy;
    let check = if (x.div_euclid(8) + y.div_euclid(8)) % 2 == 0 {
        0.0
    } else {
        20.0
    };
    40.0 + 150.0 * v + check
}

/// Frame content moved by (sx, sy), plus `gain`/`offset`, plus sensor noise of
/// +-`noise` grey levels seeded by `seed`.
fn frame(n: usize, sx: i32, sy: i32, gain: f32, offset: f32, noise: f32, seed: i32) -> Vec<u8> {
    let mut f = Vec::with_capacity(n * n);
    for y in 0..n as i32 {
        for x in 0..n as i32 {
            let nz = (hash(x + seed * 131, y - seed * 17) - 0.5) * 2.0 * noise;
            f.push((tex(x - sx, y - sy) * gain + offset + nz).clamp(0.0, 255.0) as u8);
        }
    }
    f
}

fn clean(n: usize, sx: i32, sy: i32) -> Vec<u8> {
    frame(n, sx, sy, 1.0, 0.0, 0.0, 0)
}

#[test]
fn persistent_one_px_shift_is_motion() {
    // 64 px frame: scale 1, so one cell is one pixel.
    let mut m = SceneMotion::new(64, 64, None).unwrap();
    assert_eq!(m.scale(), 1);
    m.push(&clean(64, 0, 0)).unwrap();
    for i in 1..5 {
        let e = m.push(&clean(64, 1, 0)).unwrap();
        assert!(e.moved, "frame {i}: {e:?}");
        assert_eq!((e.dx, e.dy), (1, 0));
        assert!(e.confidence >= MIN_CONFIDENCE);
    }
    let s = m.summary();
    assert_eq!((s.first_moved, s.max_shift, s.frames), (Some(1), 1, 5));
    assert!(s.note().contains("frame 1"));
}

#[test]
fn persistent_two_and_three_px_shifts_have_size_and_direction() {
    let mut m = SceneMotion::new(128, 128, None).unwrap();
    assert_eq!(m.scale(), 2);
    m.push(&clean(128, 0, 0)).unwrap();
    let e = m.push(&clean(128, -2, 2)).unwrap();
    assert_eq!((e.dx, e.dy), (-2, 2), "{e:?}");
    assert!(e.moved);

    let mut m = SceneMotion::new(192, 192, None).unwrap();
    assert_eq!(m.scale(), 3);
    m.push(&clean(192, 0, 0)).unwrap();
    let e = m.push(&clean(192, 3, -3)).unwrap();
    assert_eq!((e.dx, e.dy), (3, -3), "{e:?}");
    assert!(e.moved);
    assert_eq!(m.summary().max_shift, 3);
}

#[test]
fn slow_drift_is_motion_and_grows() {
    let mut m = SceneMotion::new(64, 64, None).unwrap();
    m.push(&clean(64, 0, 0)).unwrap();
    let mut last = 0;
    let mut first = None;
    for i in 1..=6 {
        // One pixel every frame, down and to the right.
        let e = m.push(&clean(64, i, i)).unwrap();
        if e.moved && first.is_none() {
            first = Some(e.frame);
        }
        assert!(e.moved, "frame {i}: {e:?}");
        assert_eq!((e.dx, e.dy), (i, i));
        assert!(e.dx >= last);
        last = e.dx;
    }
    let s = m.summary();
    assert_eq!(s.first_moved, first);
    assert_eq!(s.first_moved, Some(1));
    assert_eq!(s.max_shift, 6);
    assert!(s.note().contains("max shift 6 px"));
}

#[test]
fn still_scene_with_sensor_noise_is_not_motion() {
    let mut m = SceneMotion::new(128, 128, None).unwrap();
    m.push(&frame(128, 0, 0, 1.0, 0.0, 4.0, 0)).unwrap();
    for seed in 1..=20 {
        let e = m.push(&frame(128, 0, 0, 1.0, 0.0, 4.0, seed)).unwrap();
        assert!(!e.moved, "seed {seed}: {e:?}");
        assert_eq!((e.dx, e.dy), (0, 0));
    }
    let s = m.summary();
    assert_eq!((s.first_moved, s.max_shift, s.frames), (None, 0, 21));
    assert!(s.note().starts_with("no camera or scene movement"));
}

#[test]
fn one_frame_shift_that_returns_is_flagged_only_on_that_frame() {
    // Documented: the reference is the first frame, each frame is judged
    // alone, and the summary keeps the first movement and the largest shift.
    let mut m = SceneMotion::new(192, 192, None).unwrap();
    m.push(&clean(192, 0, 0)).unwrap();
    let mut moved_frames = Vec::new();
    for (i, s) in [0, 0, 3, 0, 0].into_iter().enumerate() {
        let e = m.push(&clean(192, s, 0)).unwrap();
        if e.moved {
            moved_frames.push((i + 1, e.dx, e.dy));
        } else {
            assert_eq!((e.dx, e.dy), (0, 0));
        }
    }
    assert_eq!(moved_frames, vec![(3, 3, 0)]);
    let s = m.summary();
    assert_eq!((s.first_moved, s.max_shift, s.frames), (Some(3), 3, 6));
    // The one-line note still tells the agent that something moved.
    assert!(s.note().contains("moved at frame 3"));
    assert_eq!((s.moved_frames, s.returned), (1, true));
    assert!(s.describe().contains("returned"), "{}", s.describe());
}

#[test]
fn persistent_move_does_not_return() {
    let mut m = SceneMotion::new(192, 192, None).unwrap();
    m.push(&clean(192, 0, 0)).unwrap();
    for s in [0, 3, 3, 3, 3] {
        m.push(&clean(192, s, 0)).unwrap();
    }
    let s = m.summary();
    assert_eq!((s.first_moved, s.max_shift, s.frames), (Some(2), 3, 6));
    assert_eq!((s.moved_frames, s.returned), (4, false));
    assert!(s.describe().contains("stayed moved"), "{}", s.describe());
}

#[test]
fn no_movement_is_not_returned() {
    let mut m = SceneMotion::new(64, 64, None).unwrap();
    for _ in 0..3 {
        m.push(&clean(64, 0, 0)).unwrap();
    }
    let s = m.summary();
    assert_eq!((s.moved_frames, s.returned), (0, false));
    assert_eq!(s.describe(), s.note());
}

#[test]
fn brightness_only_change_is_not_motion() {
    let mut m = SceneMotion::new(128, 128, None).unwrap();
    m.push(&clean(128, 0, 0)).unwrap();
    // Dimmer, brighter, and offset-only variants of the same scene.
    for (gain, offset) in [(0.7, 0.0), (1.0, 25.0), (0.85, 10.0), (1.0, -20.0)] {
        let e = m.push(&frame(128, 0, 0, gain, offset, 0.0, 0)).unwrap();
        assert!(!e.moved, "gain {gain} offset {offset}: {e:?}");
        assert_eq!((e.dx, e.dy), (0, 0));
    }
    assert_eq!(m.summary().first_moved, None);
}
