//! A screen that runs off the frame edge, through `detect_in` and `rectify`
//! (handoff 2 of docs/pi-board-check.md: a region call on a rig returned
//! BR = (3764, 2836) on a 4608x2592 frame).
//!
//! Verdict (host only; nothing here proves the board's behaviour):
//!
//! - `detect_in` returns the visible part of a screen the frame edge cuts
//!   off: the side along the cut follows the frame edge, so no corner is
//!   extrapolated past what the camera sees (beyond the crop's few pixels of
//!   padding past the edge). Before, a screen running off the left edge had
//!   no fourth side in the crop: through the lens its left side landed on
//!   the first column of icons (`off_the_left_edge_through_the_lens`), and
//!   at 1/3 of the Pi's size the result was a skewed box of its content.
//!   A screen running off the right edge only worked because bilinear
//!   sampling blended the black border into the crop's last column.
//! - `rectify` keeps a quad that reaches past the frame as it is (moving a
//!   corner would skew the whole warp) and fills output pixels whose source
//!   lies outside the camera frame with the nearest edge pixel. Before, they
//!   were black: a black wedge for the quad the board reported, and a black
//!   band under a lens even for the visible-part quad, because the
//!   corrected frame's top and bottom edges lie outside the camera's view.
//!
//! - The real frame (`am62p_*` tests, tests/fixtures/am62p_region_01.jpg,
//!   board-check region, IMX708_WIDE lens): the LCD does run off the bottom
//!   edge. `detect_in` returns TL, TR, BL within a few px of the hand-checked
//!   corners and BR extrapolated ~137 px below the frame (hand-checked: 112),
//!   so on the real frame the quad is an extrapolation, not the visible
//!   part. `rectify` fills the area past the edge (about 62k output pixels)
//!   with edge pixels: no black. A region running past the bottom and right
//!   edges is covered too. Host result only.
//!
//! The scenes are drawn procedurally in corrected-frame coordinates, so
//! they can be rendered through the lens and judged past the frame edge;
//! they contain no pure black, so a black output pixel means a sample from
//! outside the frame.

use super::*;
use crate::lens::{IMX708_WIDE, Lens};

/// Frame size of the synthetic scenes: the Pi's 4608x2592 scaled by 1/6,
/// which keeps the region under the detection size, so debug builds stay quick.
const W: u32 = 768;
const H: u32 = 432;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// A desk with a bezelled, bright, textured screen on it, defined at every
/// point of the plane (corrected-frame coordinates).
struct Scene {
    panel: Quad,
    bezel: Quad,
}

impl Scene {
    /// The screen runs off `edge` by `off` of its size.
    fn off(edge: Edge, off: f32, w: f32, h: f32) -> Scene {
        let (pw, ph) = (0.48 * w, 0.52 * h);
        let (mut x0, mut y0) = (0.5 * (w - pw), 0.5 * (h - ph));
        match edge {
            Edge::Left => x0 = -off * pw,
            Edge::Right => x0 = w + off * pw - pw,
            Edge::Top => y0 = -off * ph,
            Edge::Bottom => y0 = h + off * ph - ph,
        }
        let (x1, y1) = (x0 + pw, y0 + ph);
        // A little keystone, as from a camera slightly off-axis.
        let panel = Quad([
            (x0 + 0.01 * pw, y0),
            (x1, y0 + 0.015 * ph),
            (x1 - 0.005 * pw, y1),
            (x0, y1 - 0.01 * ph),
        ]);
        Scene {
            panel,
            bezel: panel.with_margin(-0.04),
        }
    }

    fn colour(&self, p: Pt) -> Rgb<u8> {
        let (x, y) = p;
        if inside_quad(&self.panel, p) {
            // A light UI with round blue icons and a fine texture: no long
            // straight edges inside the screen, and nothing pure black.
            let t = (x as i64 * 3 + y as i64 * 5).rem_euclid(9) as u8;
            let (dx, dy) = (x.rem_euclid(64.0) - 32.0, y.rem_euclid(64.0) - 32.0);
            if dx * dx + dy * dy < 14.0 * 14.0 {
                Rgb([40 + t, 90 + t, 200 + t])
            } else {
                Rgb([200 + t, 205 + t, 210 + t])
            }
        } else if inside_quad(&self.bezel, p) {
            Rgb([22, 22, 24])
        } else {
            let n = (x as i64 * 7 + y as i64 * 13).rem_euclid(23) as u8;
            Rgb([110 + n, 105 + n / 2, 100 + n])
        }
    }

    /// What the camera sees: each camera pixel shows the scene at its
    /// corrected position.
    fn render(&self, w: u32, h: u32, lens: Option<&Lens>) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| {
            let p = (x as f32, y as f32);
            self.colour(lens.map_or(p, |l| l.undistort(p)))
        })
    }
}

/// Corrected-frame point → camera pixel.
fn camera(lens: Option<&Lens>, p: Pt) -> Pt {
    lens.map_or(p, |l| l.distort(p))
}

fn seen(lens: Option<&Lens>, p: Pt) -> bool {
    let c = camera(lens, p);
    c.0 >= 0.0 && c.1 >= 0.0 && c.0 <= W as f32 && c.1 <= H as f32
}

fn lerp(a: Pt, b: Pt, t: f32) -> Pt {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// The panel's corners as the camera sees them: a corner out of view moves
/// along the side toward its neighbour inside the view, to where that side
/// leaves the frame (bisection, so it follows the lens's curved frame edge).
fn visible_corners(panel: &Quad, lens: Option<&Lens>) -> Quad {
    let c = panel.0;
    Quad(std::array::from_fn(|i| {
        if seen(lens, c[i]) {
            return c[i];
        }
        let n = [c[(i + 1) % 4], c[(i + 3) % 4]]
            .into_iter()
            .find(|&p| seen(lens, p))
            .expect("a neighbour in view");
        let (mut a, mut b) = (0.0f32, 1.0f32);
        for _ in 0..40 {
            let m = 0.5 * (a + b);
            if seen(lens, lerp(n, c[i], m)) {
                a = m;
            } else {
                b = m;
            }
        }
        lerp(n, c[i], a)
    }))
}

/// Area (corrected-frame pixels) of the part of the panel the camera sees.
fn visible_area(panel: &Quad, lens: Option<&Lens>) -> f32 {
    let (lo, hi) = panel.0.iter().fold(
        ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)),
        |(lo, hi), p| {
            (
                (lo.0.min(p.0), lo.1.min(p.1)),
                (hi.0.max(p.0), hi.1.max(p.1)),
            )
        },
    );
    let step = 2.0;
    let mut n = 0u32;
    let mut y = lo.1;
    while y < hi.1 {
        let mut x = lo.0;
        while x < hi.0 {
            if inside_quad(panel, (x, y)) && seen(lens, (x, y)) {
                n += 1;
            }
            x += step;
        }
        y += step;
    }
    n as f32 * step * step
}

/// What `rectify` did with the samples from outside the camera frame.
#[derive(Debug, Default)]
struct Wedge {
    /// Output pixels whose source lies outside the camera frame.
    off: usize,
    /// Pure-black output pixels (the scenes have none).
    black: usize,
    /// Off-frame pixels whose colour is not that of the nearest edge pixels.
    not_edge: usize,
}

/// Maps every output pixel back the way `rectify` does (default options:
/// no margin, flip or rotation) and checks the colour of those whose
/// source lies outside the camera frame.
fn wedge(frame: &RgbImage, q: &Quad, out: &RgbImage, lens: Option<&Lens>) -> Wedge {
    let (fw, fh) = (frame.width() as f32, frame.height() as f32);
    let (ow, oh) = (out.width() as f32, out.height() as f32);
    let dst = [
        (0.0, 0.0),
        (ow - 1.0, 0.0),
        (ow - 1.0, oh - 1.0),
        (0.0, oh - 1.0),
    ];
    let inv = Projection::from_control_points(q.0, dst)
        .expect("a projection for the quad")
        .invert();
    let mut r = Wedge::default();
    for (x, y, px) in out.enumerate_pixels() {
        if px.0 == [0, 0, 0] {
            r.black += 1;
        }
        let c = camera(lens, inv * (x as f32, y as f32));
        if c.0 >= 0.0 && c.1 >= 0.0 && c.0 <= fw - 1.0 && c.1 <= fh - 1.0 {
            continue;
        }
        r.off += 1;
        // The bilinear neighbourhood clamped onto the frame: the sample must
        // lie within the range of those edge pixels.
        let cl = |v: f32, hi: f32| v.floor().clamp(0.0, hi) as u32;
        let (xa, ya) = (cl(c.0, fw - 1.0), cl(c.1, fh - 1.0));
        let (xb, yb) = (cl(c.0 + 1.0, fw - 1.0), cl(c.1 + 1.0, fh - 1.0));
        let n = [(xa, ya), (xb, ya), (xa, yb), (xb, yb)].map(|(x, y)| frame.get_pixel(x, y));
        let edge_coloured = (0..3).all(|k| {
            let lo = n.iter().map(|p| p[k]).min().unwrap().saturating_sub(1);
            let hi = n.iter().map(|p| p[k]).max().unwrap().saturating_add(1);
            (lo..=hi).contains(&px[k])
        });
        if !edge_coloured {
            r.not_edge += 1;
        }
    }
    r
}

/// A box around the bezel with some desk, clamped by the frame as the
/// board check's [1300, 950, 4050, 2592] was.
fn region_around(scene: &Scene) -> [f32; 4] {
    let (lo, hi) = scene.bezel.0.iter().fold(
        ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)),
        |(lo, hi), p| {
            (
                (lo.0.min(p.0), lo.1.min(p.1)),
                (hi.0.max(p.0), hi.1.max(p.1)),
            )
        },
    );
    let (mx, my) = (0.05 * W as f32, 0.05 * H as f32);
    [
        (lo.0 - mx).max(0.0),
        (lo.1 - my).max(0.0),
        (hi.0 + mx).min(W as f32),
        (hi.1 + my).min(H as f32),
    ]
}

/// Detects and rectifies a screen running 10 % off `edge`.
fn off_edge(edge: Edge, with_lens: bool) {
    let lens = with_lens.then(|| IMX708_WIDE.at(W, H, None));
    let lens = lens.as_ref();
    let scene = Scene::off(edge, 0.10, W as f32, H as f32);
    let frame = scene.render(W, H, lens);
    let region = region_around(&scene);
    let name = format!("{edge:?}, lens {with_lens}");
    let q = detect_in(&frame, region, lens).unwrap_or_else(|e| panic!("{name}: {e}"));
    eprintln!("{name}: region {region:?} -> {:?}", q.0);

    assert!(
        q.0.iter().all(|p| p.0.is_finite() && p.1.is_finite()),
        "{name}: {q:?}"
    );
    assert!(is_convex(&q.0), "{name}: not convex: {q:?}");

    // The policy: the visible part, not an extrapolation. Every corner lies
    // in the camera frame, give or take the crop's padding past the edge
    // (EDGE_PAD detection pixels) and a little detection error.
    let (rw, rh) = (region[2] - region[0], region[3] - region[1]);
    let slack = EDGE_PAD * rw.max(rh) / DETECT_SIZE as f32 + 4.0;
    for p in q.0 {
        let c = camera(lens, p);
        assert!(
            c.0 >= -slack && c.1 >= -slack && c.0 <= W as f32 + slack && c.1 <= H as f32 + slack,
            "{name}: corner {p:?} (camera {c:?}) extrapolated past the frame"
        );
    }

    // Not junk: each corner near the visible panel's corner, the area near
    // the visible area.
    let truth = visible_corners(&scene.panel, lens);
    let diag = dist(scene.panel.0[0], scene.panel.0[2]);
    for (i, (p, t)) in q.0.iter().zip(truth.0.iter()).enumerate() {
        assert!(
            dist(*p, *t) < 0.05 * diag,
            "{name}: corner {i} at {p:?}, visible panel corner {t:?}"
        );
    }
    let area = visible_area(&scene.panel, lens);
    let ratio = q.area() / area;
    assert!(
        (0.9..1.1).contains(&ratio),
        "{name}: area {} against {area} visible",
        q.area()
    );

    // No black wedge in the output.
    let out = rectify(&frame, q, &Options::default(), lens);
    let w = wedge(&frame, &q, &out, lens);
    eprintln!("{name}: {w:?}");
    assert_eq!(w.black, 0, "{name}: black pixels in the output: {w:?}");
    assert_eq!(
        w.not_edge, 0,
        "{name}: off-frame samples not edge-filled: {w:?}"
    );
}

#[test]
fn off_the_left_edge() {
    off_edge(Edge::Left, false);
}

#[test]
fn off_the_left_edge_through_the_lens() {
    off_edge(Edge::Left, true);
}

#[test]
fn off_the_right_edge() {
    off_edge(Edge::Right, false);
}

#[test]
fn off_the_right_edge_through_the_lens() {
    off_edge(Edge::Right, true);
}

#[test]
fn off_the_top_edge() {
    off_edge(Edge::Top, false);
}

#[test]
fn off_the_top_edge_through_the_lens() {
    off_edge(Edge::Top, true);
}

#[test]
fn off_the_bottom_edge() {
    off_edge(Edge::Bottom, false);
}

#[test]
fn off_the_bottom_edge_through_the_lens() {
    off_edge(Edge::Bottom, true);
}

/// Quads given straight to `rectify` with a corner past each edge of a
/// Pi-sized frame, one of them the board check's.
#[test]
fn rectify_fills_past_the_frame_with_edge_pixels() {
    // A quarter of the Pi's 4608x2592 frame, quads scaled to match: the
    // geometry (corners past each edge) is the same, the frame is 2 MB
    // instead of 35 MB so the test fits a 128 MB board.
    let (fw, fh) = (1152u32, 648u32);
    let frame = RgbImage::from_fn(fw, fh, |x, y| {
        let n = ((x * 7 + y * 13) % 23) as u8;
        Rgb([60 + n + (x / 10) as u8, 100 + n, 60 + n + (y / 5) as u8])
    });
    let lens = IMX708_WIDE.at(fw, fh, None);
    let quads = [
        // The board check: BR = (3764, 2836) on 4608x2592, scaled by 1/4 here.
        (
            "bottom (board check)",
            Quad([(399.5, 261.), (990., 277.25), (941., 709.), (359.25, 551.)]),
        ),
        (
            "left",
            Quad([(-75., 125.), (600., 150.), (575., 500.), (50., 525.)]),
        ),
        (
            "right",
            Quad([(500., 100.), (1225., 75.), (1100., 500.), (525., 525.)]),
        ),
        (
            "top",
            Quad([(375., 75.), (975., -62.5), (950., 450.), (350., 475.)]),
        ),
    ];
    // A smaller output keeps the debug build quick; the source geometry is
    // the same.
    let opts = Options {
        output_width: Some(640),
        ..Default::default()
    };
    for (name, q) in quads {
        for l in [None, Some(&lens)] {
            let out = rectify(&frame, q, &opts, l);
            let w = wedge(&frame, &q, &out, l);
            eprintln!("{name}, lens {}: {w:?}", l.is_some());
            assert!(w.off > 0, "{name}: the quad does not reach past the frame");
            assert_eq!(w.black, 0, "{name}: black pixels in the output: {w:?}");
            assert_eq!(
                w.not_edge, 0,
                "{name}: off-frame samples not edge-filled: {w:?}"
            );
        }
    }
}

// ---- the am62p fixture: the board check's real frame ----

const AM62P_REGION: [f32; 4] = [1300.0, 950.0, 4050.0, 2592.0];

/// The fixture's hand-checked corrected corners and their uncertainties
/// (tests/fixtures/am62p_region.json; order TL, TR, BR, BL).
fn am62p_truth() -> ([Pt; 4], [f32; 4], [f32; 4]) {
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/am62p_region.json")).unwrap();
    let f = &v["frames"][0];
    let panel = &f["panels"][0];
    let get = |k: &str| -> Vec<f32> {
        panel[k]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| {
                p.as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_f64().unwrap() as f32)
            })
            .collect()
    };
    let c = get("corrected");
    let u: Vec<f32> = panel["uncertainty_px"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect();
    let r: Vec<f32> = f["region"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect();
    (
        std::array::from_fn(|i| (c[2 * i], c[2 * i + 1])),
        std::array::from_fn(|i| u[i]),
        std::array::from_fn(|i| r[i]),
    )
}

/// The fixture is decoded at 4608x2592 (36 MB) and shrunk to a quarter at once. The decode
/// alone peaks at about 37 MB, so everything after it (detect_in's copies,
/// rectify's output, the wedge check) has to work on the quarter-size frame to
/// keep the test under 40 MB (at half size detect_in's own copies reach
/// 46 MB net). The corner tolerances shrink by the same factor, so they are
/// the same distances on the frame. Lengths in the tests below are divided by this.
const AM62P_DOWN: u32 = 4;

/// The fixture as a 1152x648 frame: every pixel is the mean of a 4x4 block
/// of the 4608x2592 original (rounded), computed in place in the decoded
/// buffer, which is then cut down, so the peak is the decode's.
fn am62p_frame() -> RgbImage {
    let full = image::load_from_memory(include_bytes!("../../tests/fixtures/am62p_region_01.jpg"))
        .expect("the fixture decodes")
        .into_rgb8();
    let (fw, fh) = full.dimensions();
    let (w, h) = ((fw / AM62P_DOWN) as usize, (fh / AM62P_DOWN) as usize);
    let d = AM62P_DOWN as usize;
    let mut buf = full.into_raw();
    // Output pixel i reads source rows/columns at or after its own index, so
    // writing forwards never overwrites a pixel still to be read.
    for y in 0..h {
        for x in 0..w {
            for k in 0..3 {
                let mut sum = 0usize;
                for dy in 0..d {
                    for dx in 0..d {
                        sum += buf[((y * d + dy) * fw as usize + x * d + dx) * 3 + k] as usize;
                    }
                }
                buf[(y * w + x) * 3 + k] = ((sum + d * d / 2) / (d * d)) as u8;
            }
        }
    }
    buf.truncate(w * h * 3);
    buf.shrink_to_fit();
    RgbImage::from_raw(w as u32, h as u32, buf).expect("the shrunk buffer fits")
}

/// `am62p_truth` in the quarter-size frame's pixels.
fn am62p_scaled_truth() -> ([Pt; 4], [f32; 4]) {
    let (t, u, _) = am62p_truth();
    let s = AM62P_DOWN as f32;
    (t.map(|p| (p.0 / s, p.1 / s)), u.map(|u| u / s))
}

/// A region of the full-size frame in the quarter-size frame's pixels.
fn am62p_scaled(r: [f32; 4]) -> [f32; 4] {
    r.map(|v| v / AM62P_DOWN as f32)
}

/// What the am62p tests read from the full run: the quad, the wedge check
/// and the output's size and black border. The frame and the rectified image
/// are dropped once these are taken, so the cache does not keep ~100 MB alive
/// for the rest of the test process.
struct Am62pRun {
    quad: Quad,
    wedge: Wedge,
    out_size: (u32, u32),
    /// Pure-black pixels along the output's four borders.
    border_black: usize,
}

/// Detection and rectification of the fixture with the board check's region
/// and the unit's lens (IMX708_WIDE, full-sensor frame: no crop), as
/// pipeline.rs calls them. Debug builds take ~10 s for it, about as long as
/// the tv02 region tests, so it is not ignored. The result is computed once.
fn am62p_run() -> &'static Am62pRun {
    static RUN: std::sync::OnceLock<Am62pRun> = std::sync::OnceLock::new();
    RUN.get_or_init(|| {
        let frame = am62p_frame();
        let lens = IMX708_WIDE.at(frame.width(), frame.height(), None);
        let q = detect_in(&frame, am62p_scaled(AM62P_REGION), Some(&lens))
            .expect("detect_in on the fixture");
        let out = rectify(&frame, q, &Options::default(), Some(&lens));
        let wedge = wedge(&frame, &q, &out, Some(&lens));
        let (ow, oh) = (out.width(), out.height());
        let black = |x, y| out.get_pixel(x, y).0 == [0, 0, 0];
        let border_black = (0..ow).filter(|&x| black(x, 0) || black(x, oh - 1)).count()
            + (0..oh).filter(|&y| black(0, y) || black(ow - 1, y)).count();
        Am62pRun {
            quad: q,
            wedge,
            out_size: (ow, oh),
            border_black,
        }
    })
}

#[test]
fn am62p_truth_is_the_board_check_region() {
    let (t, u, r) = am62p_truth();
    assert_eq!(r, AM62P_REGION);
    assert!(u.iter().all(|&u| u > 0.0));
    assert!(t[2].1 > 2592.0, "BR is the corner past the frame edge");
}

/// (a) + (b): corners agree with the hand-checked ones, and BR, the one the
/// frame edge cuts off, is the documented extrapolation.
///
/// Tolerance per corner: the hand-check uncertainty (20, 20, 80, 30 px,
/// read off 1:1 crops; BR's is large because it is extrapolated) plus 12 px
/// for the detector, which works on a crop shrunk to DETECT_SIZE (about
/// 4 px per detection pixel at this 2750 px region) and refined at full
/// size, plus the lens (the hand-check used the default lambda, as does
/// this test; the unit's calibrated lambda was not readable).
#[test]
fn am62p_region_corners_match_the_hand_checked_ones() {
    let q = &am62p_run().quad;
    let (truth, unc) = am62p_scaled_truth();
    let s = AM62P_DOWN as f32;
    let (fw, fh) = (4608.0f32 / s, 2592.0f32 / s);
    let tol = |i: usize| unc[i] + 12.0 / s;
    for i in 0..4 {
        let p = q.0[i];
        assert!(p.0.is_finite() && p.1.is_finite(), "corner {i}: {p:?}");
        let d = dist(p, truth[i]);
        assert!(
            d <= tol(i),
            "corner {i} {p:?}, hand-checked {:?}: {d:.1} px off (limit {})",
            truth[i],
            tol(i)
        );
    }
    assert!(is_convex(&q.0), "not convex: {q:?}");
    // TL, TR, BL lie inside the corrected frame.
    for i in [0, 1, 3] {
        let p = q.0[i];
        assert!(
            p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= fw && p.1 <= fh,
            "{i}: {p:?}"
        );
    }
    // BR: the LCD's corner is below the frame; the policy keeps such a quad
    // as detected (an extrapolation along the visible sides), so it lies
    // past the bottom edge, as the hand-checked one does (112 px), but only
    // by about that much, and within the frame sideways.
    let br = q.0[2];
    assert!(br.1 > fh, "BR {br:?} is expected below the frame ({fh})");
    assert!(br.1 < truth[2].1 + tol(2), "BR {br:?} too far below");
    assert!(
        br.0 >= 0.0 && br.0 <= fw,
        "BR {br:?} outside the frame sideways"
    );
}

/// (c): no black wedge. Output pixels whose source is outside the camera
/// frame are filled with the nearest edge pixel; none is black, along the
/// borders of the output either.
#[test]
fn am62p_rectified_has_no_black_wedge() {
    let run = am62p_run();
    let w = &run.wedge;
    eprintln!("am62p: {w:?}, output {}x{}", run.out_size.0, run.out_size.1);
    assert!(w.off > 0, "the fixture's quad should reach past the frame");
    assert_eq!(w.black, 0, "black pixels: {w:?}");
    assert_eq!(w.not_edge, 0, "off-frame samples not edge-filled: {w:?}");
    // Pure black on the output's four borders (the fixture's LCD is bright,
    // with a dark bezel just inside, which is not pure black).
    assert_eq!(
        run.border_black, 0,
        "pure-black pixels along the output's borders"
    );
}

/// The same fixture with the region shifted so the bottom edge clamps it
/// (the screen's bottom is cut): must not panic and must not draw black.
#[test]
fn am62p_region_clamped_by_the_bottom_edge() {
    let frame = am62p_frame();
    let lens = IMX708_WIDE.at(frame.width(), frame.height(), None);
    // Extends past the bottom (2592) and the right edge (4608) of the frame.
    let region = am62p_scaled([1300.0, 950.0, 4700.0, 3000.0]);
    let q = detect_in(&frame, region, Some(&lens)).expect("detect_in");
    let (truth, unc) = am62p_scaled_truth();
    for i in 0..4 {
        assert!(
            dist(q.0[i], truth[i]) <= unc[i] + 12.0 / AM62P_DOWN as f32,
            "corner {i} {:?} against {:?}",
            q.0[i],
            truth[i]
        );
    }
    let opts = Options {
        output_width: Some(640),
        ..Default::default()
    };
    let out = rectify(&frame, q, &opts, Some(&lens));
    let w = wedge(&frame, &q, &out, Some(&lens));
    assert_eq!(w.black, 0, "{w:?}");
    assert_eq!(w.not_edge, 0, "{w:?}");
}
