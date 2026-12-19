// SPDX-License-Identifier: MIT
//! A hand in front of the screen is not a screen glitch: `occlusion::Detector`
//! on synthetic luma sequences at the AM62P (about 520x510) and M5Stack
//! (about 80x60) region sizes.

#[path = "../src/occlusion.rs"]
mod occlusion;

use occlusion::{Detector, Region, Report, Verdict};

struct Geo {
    w: usize,
    h: usize,
    region: Region,
}

fn am62p() -> Geo {
    Geo {
        w: 640,
        h: 600,
        region: Region::Rect {
            x0: 60,
            y0: 45,
            x1: 580,
            y1: 555,
        },
    }
}

fn m5() -> Geo {
    Geo {
        w: 160,
        h: 120,
        region: Region::Rect {
            x0: 40,
            y0: 30,
            x1: 120,
            y1: 90,
        },
    }
}

/// Bright screen on a mid-grey surround, with a little texture.
fn base(g: &Geo) -> Vec<u8> {
    let (x0, y0, x1, y1) = match g.region {
        Region::Rect { x0, y0, x1, y1 } => (x0 as usize, y0 as usize, x1 as usize, y1 as usize),
        _ => unreachable!(),
    };
    let mut f = vec![90u8; g.w * g.h];
    for y in 0..g.h {
        for x in 0..g.w {
            if (x0..x1).contains(&x) && (y0..y1).contains(&y) {
                f[y * g.w + x] = 200 + ((x + y) % 8) as u8;
            }
        }
    }
    f
}

fn fill(f: &mut [u8], g: &Geo, xs: std::ops::Range<usize>, ys: std::ops::Range<usize>, v: u8) {
    for y in ys.start.min(g.h)..ys.end.min(g.h) {
        for x in xs.start.min(g.w)..xs.end.min(g.w) {
            f[y * g.w + x] = v;
        }
    }
}

fn classify(g: &Geo, cur: &[u8], prev: &[u8]) -> Report {
    Detector::default()
        .classify(cur, prev, g.w, g.h, g.w, &g.region)
        .expect("classify")
}

fn run(g: &Geo, frames: &[Vec<u8>]) -> Vec<Report> {
    frames
        .windows(2)
        .map(|p| classify(g, &p[1], &p[0]))
        .collect()
}

fn show(name: &str, rs: &[Report]) {
    for (i, r) in rs.iter().enumerate() {
        eprintln!(
            "{name} step {i}: {:?} screen={:.1} ring={:.1}",
            r.verdict, r.screen, r.ring
        );
    }
}

/// Dark vertical blob (a hand/arm, full frame height) that enters at the left
/// edge and sweeps right in steps of `step` px.
fn sweep(g: &Geo, blob_w: usize, step: usize) -> Vec<Vec<u8>> {
    let mut v = vec![base(g)];
    let mut x = 0usize;
    // Blob's right edge advances from 0 until its left edge leaves the frame.
    while x < g.w + blob_w {
        x += step;
        let mut f = base(g);
        fill(&mut f, g, x.saturating_sub(blob_w)..x, 0..g.h, 15);
        v.push(f);
    }
    v
}

fn check_sweep(name: &str, g: &Geo, blob_w: usize, step: usize) {
    let rs = run(g, &sweep(g, blob_w, step));
    show(name, &rs);
    assert!(
        rs.iter().any(|r| r.verdict == Verdict::Occlusion),
        "{name}: no step classed as occlusion"
    );
    // Measured limit: a pairwise verdict on a blob whose edges are inside the
    // screen can read ScreenOnly or Both (the ring only sees its top/bottom
    // strips), so the sweep is judged as a sequence: the ring reacts at the
    // entry step, while the screen has not changed yet or only a little.
    let d = Detector::default();
    assert!(
        rs[0].ring >= d.ring_threshold,
        "{name}: ring silent at entry"
    );
    assert!(
        rs[0].screen < rs[0].ring,
        "{name}: entry should hit the ring first"
    );
    assert!(rs.iter().all(|r| r.ring_px > 0));
}

#[test]
fn blob_sweeping_across_is_occlusion_am62p() {
    check_sweep("am62p sweep", &am62p(), 160, 60);
}

#[test]
fn blob_sweeping_across_is_occlusion_m5() {
    check_sweep("m5 sweep", &m5(), 60, 40);
}

fn glitch_cases(name: &str, g: &Geo) {
    let ok = base(g);
    let (x0, y0, x1, y1) = match g.region {
        Region::Rect { x0, y0, x1, y1 } => (x0 as usize, y0 as usize, x1 as usize, y1 as usize),
        _ => unreachable!(),
    };

    // Whole screen black for one frame, then back.
    let mut black = ok.clone();
    fill(&mut black, g, x0..x1, y0..y1, 0);
    let rs = run(g, &[ok.clone(), black.clone(), ok.clone()]);
    show(&format!("{name} black"), &rs);
    for r in &rs {
        assert_eq!(r.verdict, Verdict::ScreenOnly, "{name} black: {r:?}");
        assert_eq!(r.ring, 0.0);
        assert!(r.screen > 150.0);
    }

    // Black for 3 frames (AM62P: 2-3 frames at 56 fps): enter and leave edges.
    let rs = run(
        g,
        &[
            ok.clone(),
            black.clone(),
            black.clone(),
            black.clone(),
            ok.clone(),
        ],
    );
    show(&format!("{name} black x3"), &rs);
    assert_eq!(rs[0].verdict, Verdict::ScreenOnly);
    assert_eq!(rs[1].verdict, Verdict::None);
    assert_eq!(rs[2].verdict, Verdict::None);
    assert_eq!(rs[3].verdict, Verdict::ScreenOnly);

    // One inverted frame.
    let mut inv = ok.clone();
    for y in y0..y1 {
        for x in x0..x1 {
            inv[y * g.w + x] = 255 - ok[y * g.w + x];
        }
    }
    let rs = run(g, &[ok.clone(), inv, ok.clone()]);
    show(&format!("{name} inverted"), &rs);
    for r in &rs {
        assert_eq!(r.verdict, Verdict::ScreenOnly, "{name} inverted: {r:?}");
        assert_eq!(r.ring, 0.0);
    }
}

#[test]
fn black_and_inverted_frames_are_not_occlusion_am62p() {
    glitch_cases("am62p", &am62p());
}

#[test]
fn black_and_inverted_frames_are_not_occlusion_m5() {
    glitch_cases("m5", &m5());
}

#[test]
fn blob_over_screen_edge_and_surround_is_occlusion() {
    for (name, g) in [("am62p", am62p()), ("m5", m5())] {
        let (x0, y0, x1, y1) = match g.region {
            Region::Rect { x0, y0, x1, y1 } => (x0 as usize, y0 as usize, x1 as usize, y1 as usize),
            _ => unreachable!(),
        };
        let (bw, bh) = (x1 - x0, y1 - y0);
        let ok = base(&g);
        // Blob straddling the left edge: a third of it on the screen, the
        // rest in the surround, covering the ring's full height.
        let mut cur = ok.clone();
        fill(
            &mut cur,
            &g,
            x0.saturating_sub(bw / 4)..x0 + bw / 3,
            y0.saturating_sub(bh / 8)..y1 + bh / 8,
            10,
        );
        let r = classify(&g, &cur, &ok);
        eprintln!(
            "{name} edge blob: {:?} screen={:.1} ring={:.1}",
            r.verdict, r.screen, r.ring
        );
        assert_eq!(r.verdict, Verdict::Occlusion, "{name}: {r:?}");
        assert!(r.ring > 8.0 && r.screen > 8.0);

        // Same blob but only the part on the screen: a screen event.
        let mut cur = ok.clone();
        fill(&mut cur, &g, x0..x0 + bw / 3, y0..y1, 10);
        let r = classify(&g, &cur, &ok);
        eprintln!(
            "{name} on-screen-only blob: {:?} screen={:.1} ring={:.1}",
            r.verdict, r.screen, r.ring
        );
        assert_eq!(r.verdict, Verdict::ScreenOnly, "{name}: {r:?}");
    }
}
