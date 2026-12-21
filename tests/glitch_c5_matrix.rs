//! c5 matrix: on synthetic frames the glitch finder tells a one-frame
//! corruption, a brightness flicker and a torn/shifted frame apart from
//! smooth UI animation and steady rolling-shutter banding, and reports the
//! scores of all of them (printed as a table; run with `--nocapture`).

#[path = "../src/glitch.rs"]
mod glitch;

use glitch::{Class, Config, Finder, Kind, Report};

const W: u32 = 160;
const H: u32 = 120;
const FPS: f64 = 30.0;
const N: u32 = 90;
const HIT: u32 = 40;

/// Static textured content (gradient, blocks, checker) as floats.
fn background() -> Vec<f32> {
    let mut v = vec![0f32; (W * H) as usize];
    for y in 0..H {
        for x in 0..W {
            let mut l = 70.0 + 80.0 * (x as f32 / W as f32);
            if (10..60).contains(&y) && (10..70).contains(&x) {
                l = 200.0;
            }
            if (70..110).contains(&y) && (90..150).contains(&x) {
                l = 40.0 + ((x / 6 + y / 6) % 2) as f32 * 120.0;
            }
            if (20..40).contains(&y) && (100..140).contains(&x) {
                l = 30.0 + ((x * 7 + y * 13) % 50) as f32;
            }
            v[(y * W + x) as usize] = l;
        }
    }
    v
}

fn to_u8(v: &[f32]) -> Vec<u8> {
    v.iter()
        .map(|l| l.round().clamp(0.0, 255.0) as u8)
        .collect()
}

fn seq(f: impl Fn(u32, &[f32]) -> Vec<f32>) -> Vec<Vec<u8>> {
    let bg = background();
    (0..N).map(|i| to_u8(&f(i, &bg))).collect()
}

/// Case 1: a 50x40 block of inverted content for one frame.
fn corrupt_block() -> Vec<Vec<u8>> {
    seq(|i, bg| {
        let mut f = bg.to_vec();
        if i == HIT {
            for y in 40..80 {
                for x in 60..110 {
                    let p = (y * W + x) as usize;
                    f[p] = 255.0 - f[p];
                }
            }
        }
        f
    })
}

/// Case 2: global brightness dip to 45 % for two frames.
fn brightness_dip() -> Vec<Vec<u8>> {
    seq(|i, bg| {
        let g = if (HIT..HIT + 2).contains(&i) {
            0.45
        } else {
            1.0
        };
        bg.iter().map(|l| l * g).collect()
    })
}

/// Case 3: the top 60 rows shifted 14 px sideways for one frame (a tear).
fn torn_frame() -> Vec<Vec<u8>> {
    seq(|i, bg| {
        let mut f = bg.to_vec();
        if i == HIT {
            for y in 0..60u32 {
                for x in 0..W {
                    let sx = (x + W - 14) % W;
                    f[(y * W + x) as usize] = bg[(y * W + sx) as usize];
                }
            }
        }
        f
    })
}

/// Case 4: smooth UI animation: a 24x20 block slides 1.5 px per frame.
fn smooth_animation() -> Vec<Vec<u8>> {
    seq(|i, bg| {
        let mut f = bg.to_vec();
        let bx = 5 + (i as f32 * 1.5) as u32 % 120;
        for y in 85..105 {
            for x in bx..bx + 24 {
                f[(y * W + x) as usize] = 250.0;
            }
        }
        f
    })
}

/// Case 5: steady rolling-shutter banding: a +-6 % brightness wave of 40 rows
/// drifting 3 rows per frame.
fn steady_banding() -> Vec<Vec<u8>> {
    seq(|i, bg| {
        let mut f = bg.to_vec();
        for y in 0..H {
            let ph = (y as f32 - 3.0 * i as f32) / 40.0;
            let g = 1.0 + 0.06 * (std::f32::consts::TAU * ph).sin();
            for x in 0..W {
                f[(y * W + x) as usize] *= g;
            }
        }
        f
    })
}

fn analyse(frames: &[Vec<u8>]) -> Report {
    let mut f = Finder::new(Config { max_events: 16 });
    for (i, fr) in frames.iter().enumerate() {
        f.push(i as u32, (i as f64 * 1e6 / FPS) as u64, W, H, fr);
    }
    f.finish()
}

fn top(r: &Report) -> Option<&glitch::Event> {
    r.events.iter().max_by(|a, b| a.score.total_cmp(&b.score))
}

fn row(name: &str, r: &Report) {
    let (kind, class, score, seq, dp, dn, ds) = match top(r) {
        Some(e) => (
            e.kind.as_str(),
            e.classification.class.as_str(),
            e.score,
            e.seq as i64,
            e.d_prev,
            e.d_next,
            e.d_skip,
        ),
        None => ("-", "-", 0.0, -1, 0.0, 0.0, 0.0),
    };
    eprintln!(
        "{name:<10} events {:>2} top {kind:<9} {class:<9} score {score:>8.2} seq {seq:>3} \
         d_prev {dp:>7.2} d_next {dn:>7.2} d_skip {ds:>7.2} | baseline med {:.3} p95 {:.3} max {:.3} banding {:?}",
        r.events.len(),
        r.baseline.median,
        r.baseline.p95,
        r.baseline.max,
        r.banding
            .as_ref()
            .map(|b| (b.period_rows, b.drift_rows_per_frame, b.strength)),
    );
}

fn glitches(r: &Report) -> Vec<&glitch::Event> {
    r.events
        .iter()
        .filter(|e| e.score >= glitch::GLITCH_THRESHOLD)
        .collect()
}

/// Run every case, print the table once, return the reports.
fn matrix() -> Vec<(&'static str, Report)> {
    eprintln!(
        "threshold {} (min kept {})",
        glitch::GLITCH_THRESHOLD,
        glitch::MIN_EVENT_SCORE
    );
    let cases: [(&str, Vec<Vec<u8>>); 5] = [
        ("corrupt", corrupt_block()),
        ("dip", brightness_dip()),
        ("tear", torn_frame()),
        ("animation", smooth_animation()),
        ("banding", steady_banding()),
    ];
    cases
        .into_iter()
        .map(|(n, f)| {
            let r = analyse(&f);
            row(n, &r);
            (n, r)
        })
        .collect()
}

fn get<'a>(m: &'a [(&str, Report)], n: &str) -> &'a Report {
    &m.iter().find(|(k, _)| *k == n).unwrap().1
}

#[test]
fn glitch_c5_matrix_prints_all_scores() {
    let m = matrix();
    for (n, r) in &m {
        assert_eq!(r.frames, N, "{n}");
        assert!(r.baseline.max.is_finite() && r.baseline.p95 >= 0.0, "{n}");
    }
}

#[test]
fn glitch_corrupt_block_is_a_one_frame_transient() {
    let m = matrix();
    let r = get(&m, "corrupt");
    let g = glitches(r);
    assert_eq!(g.len(), 1, "{}", r.summary());
    let e = g[0];
    assert_eq!(e.seq, HIT, "{}", r.summary());
    assert_eq!(e.kind, Kind::Transient, "{}", r.summary());
    assert!(e.classification.class.is_glitch());
    assert_eq!(e.classification.class, Class::Local, "{}", r.summary());
}

#[test]
fn glitch_brightness_dip_is_a_flicker() {
    let m = matrix();
    let r = get(&m, "dip");
    let g = glitches(r);
    assert_eq!(g.len(), 1, "{}", r.summary());
    let e = g[0];
    assert!((HIT..HIT + 2).contains(&e.seq), "{}", r.summary());
    assert_eq!(e.kind, Kind::Flicker, "{}", r.summary());
    assert_eq!(e.classification.class, Class::Dip, "{}", r.summary());
    assert!(e.brightness_delta < 0.0);
}

#[test]
fn glitch_torn_frame_is_a_tear_or_shift() {
    let m = matrix();
    let r = get(&m, "tear");
    let g = glitches(r);
    assert_eq!(g.len(), 1, "{}", r.summary());
    let e = g[0];
    assert_eq!(e.seq, HIT, "{}", r.summary());
    assert_eq!(e.kind, Kind::Tear, "{}", r.summary());
    assert!(
        matches!(e.classification.class, Class::Tear | Class::Shift),
        "{}",
        r.summary()
    );
}

#[test]
fn glitch_animation_and_banding_are_not_events_but_are_scored() {
    let m = matrix();
    let hit_min = ["corrupt", "dip", "tear"]
        .iter()
        .map(|n| top(get(&m, n)).map_or(0.0, |e| e.score))
        .fold(f32::MAX, f32::min);
    for n in ["animation", "banding"] {
        let r = get(&m, n);
        assert!(glitches(r).is_empty(), "{n}: {}", r.summary());
        // Scores are still reported: baseline stats and any sub-threshold events.
        assert!(r.baseline.max > 0.0, "{n}: no baseline reported");
        assert!(r.baseline.p95 > 0.0, "{n}: no baseline p95");
        let worst = top(r).map_or(0.0, |e| e.score);
        assert!(worst < glitch::GLITCH_THRESHOLD);
        assert!(
            worst * 2.0 < hit_min,
            "{n}: worst {worst} vs glitch min {hit_min}"
        );
    }
}
