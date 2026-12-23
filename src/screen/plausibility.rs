//! Is a full-resolution outline a screen panel? Pure rules that judge one
//! quad of the corrected frame against the camera's own (raw) pixels.
//!
//! Whole-frame detection outlines things that are not screens: on the
//! tailvision-02 rig (`tests/fixtures/tv02_*`) a plastic box, its halves,
//! desk and cable areas, and around the M5Stack its whole front face instead
//! of its LCD. These rules tell them from real panels. They are meant for
//! outlines refined at full resolution (corners within a few px); they are
//! not for the raw 480-px candidates, whose corners are 5-20 px off.
//!
//! Nothing here builds a corrected frame: every sample is a point of the
//! quad's own coordinates (u, v in 0..1 across the quad, by the perspective
//! mapping of the unit square onto its corners), mapped to the camera's
//! pixel with `Lens::distort` and read bilinearly from the raw frame.
//!
//! # Rules
//!
//! A quad smaller than [`SMALL_AREA`] of the frame is a small panel (the
//! M5Stack LCD and the FRDM TFT fill 0.5 % and 1.4 %); it must pass R1 and R2.
//! A bigger one (the scenes' screens fill 6-40 %) must pass R3. Every quad
//! must be convex.
//!
//! * **R1, panel shape** (small quads): a 320x240-class panel, i.e. 4:3.
//!   `aspect` = mean of the longer pair of opposite sides over the mean of
//!   the shorter pair must lie in [`ASPECT`], and `parallel` = the smaller
//!   of the two opposite-side length ratios must be at least
//!   [`PARALLEL_MIN`] (at 1-2 % of the frame a panel is far enough away that
//!   perspective hardly changes its opposite sides). A perspective-corrected
//!   aspect was tried first and dropped: on the near-frontal M5Stack a 2 px
//!   corner error moved it over 1.13-1.44.
//! * **R2, interior against its surroundings** (small quads): the
//!   Kolmogorov-Smirnov distance between the luma distribution of the
//!   interior (inset [`INSET`]) and that of the band just outside the quad
//!   ([`BAND`], fractions of the quad's size) must be at least
//!   [`CONTRAST_MIN`]. A panel differs from its bezel all around, whatever
//!   the sign; the M5Stack LCD has no visible edge of its own (its black UI
//!   glows into the black bezel) but its content and glow still differ from
//!   the bezel's distribution, while an outline that takes in part of the
//!   bezel (the front face as `detect_in` gives it today) has bezel on both
//!   sides of its border.
//! * **R3, flat interior** (big quads): the median absolute difference of
//!   neighbouring samples on a [`FLAT_GRID`]² grid over the interior must be
//!   at most [`FLAT_MAX`] luma levels. A screen's picture is mostly flat
//!   (UI background, black glass, a lit field) even where it shows text,
//!   dials or a lamp's glare, so most neighbouring samples are equal; the
//!   box, desk and cable areas the detector outlines on the rig are
//!   textured everywhere. R2 does not separate the big quads: a dark screen
//!   with a lamp's glare on a white desk (scene05) is as similar to its
//!   surroundings (0.11) as the desk areas are, and a translucent box half
//!   over a dark strap differs from them (0.56) like a lit panel. Likewise R3
//!   does not work on the small panels: the M5Stack's chart fills its LCD.
//!
//! # Measurements (corner coordinates of the corrected frame)
//!
//! Positives: the truth quads of both tv02 panels on all four frames, each
//! also with 40 random perturbations of up to 2 px per corner, and the
//! screens today's `detect_all` finds on scenes 02-05. Negatives: every
//! outline today's `detect_all` returns on the tv02 frames (min_area_ratio
//! 0.05 and 0.02), the M5Stack face as `detect_in` returns it for a box
//! around the M5Stack, the whole face constructed from the LCD truth
//! (54 x 54 mm around the 40.8 x 30.6 mm LCD, see `tv02_rig.md`), and the
//! ribbon cable `detect_all` outlines on scene01 at 0.02. Ranges as the
//! tests print them (`cargo test plausibility -- --nocapture`):
//!
//! | rule | passes | fails | threshold |
//! |------|--------|-------|-----------|
//! | small/big | panels 0.5-1.4 %, tv02 small false 2.1-2.6 %, cable 3.5 % | scenes 5.8-40 %, tv02 big false 4.8-8.0 % | 4 % |
//! | R1 aspect | panels 1.27-1.39 (perturbed) | whole face 1.02, tv02 small false 1.67-2.00 | 1.15-1.55 |
//! | R1 parallel | panels >= 0.95 (perturbed) | cable 0.37 | 0.80 |
//! | R2 contrast | panels >= 0.46 (perturbed; 0.48-0.61 as given) | `detect_in` face 0.17-0.19, whole face 0.32-0.34, tv02 small false 0.15-0.33 | 0.39 |
//! | R3 flatness | scenes <= 2.14 | tv02 big false >= 3.76 | 2.9 |
//!
//! Every negative fails at least one rule (the `detect_in` face, aspect
//! 1.44-1.46, only R2; the cable, aspect 1.42 and contrast 0.80, only
//! `parallel`; the whole face and the small false outlines both R1 and R2).
//! The margins are thin where the fixtures are few: the factor between a
//! threshold and the nearest measured value is about 1.1 for the aspect
//! limits, 1.15-1.2 for R2, 1.3 for R3, and the 4 % split lies between
//! 2.6 % and 4.8 %.
//!
//! Cost: 900 interior and 768 band samples for a small quad, 4096 for a big
//! one; on the host 70-130 us and 140-380 us per quad in a release build
//! (`plausibility_scene_screens_pass` prints it).
//! A refined small quad of a box (4:3, bright, on a dark strap) would pass
//! R1 and R2; only its size keeps the rig's box halves out of R1/R2 today.

use super::*;
use crate::lens::Lens;

/// Quads below this share of the frame are judged as small panels (R1, R2),
/// the rest as big screens (R3).
pub const SMALL_AREA: f32 = 0.04;
/// R1: allowed range of the side-length aspect (4:3 is 1.33).
pub const ASPECT: (f32, f32) = (1.15, 1.55);
/// R1: smallest allowed ratio of two opposite sides' lengths.
pub const PARALLEL_MIN: f32 = 0.80;
/// R2: interior samples keep this far (fraction of the quad) off its border.
pub const INSET: f32 = 0.12;
/// R2: the outside band, as fractions of the quad's size beyond each side.
pub const BAND: (f32, f32) = (0.05, 0.12);
/// R2: smallest Kolmogorov-Smirnov distance between interior and band.
pub const CONTRAST_MIN: f32 = 0.39;
/// R3: samples per side of the interior grid.
pub const FLAT_GRID: usize = 64;
/// R3: largest median neighbour difference (luma levels).
pub const FLAT_MAX: f32 = 2.9;

/// R2 needs at least this share of its band inside the frame to judge.
const BAND_MIN_INSIDE: f32 = 0.5;

/// What the rules measured; `None` for a rule that does not apply to the
/// quad's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scores {
    /// Quad area over frame area.
    pub area_ratio: f32,
    pub convex: bool,
    /// R1: longer over shorter mean side length.
    pub aspect: Option<f32>,
    /// R1: smaller opposite-side length ratio.
    pub parallel: Option<f32>,
    /// R2: KS distance between interior and outside band (0 when the band
    /// is mostly outside the frame).
    pub contrast: Option<f32>,
    /// R3: median neighbour difference over the interior.
    pub flatness: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verdict {
    pub pass: bool,
    pub scores: Scores,
}

/// Judges `quad` (corrected-frame pixels when `lens` is given, raw pixels
/// otherwise; the corrected frame has the raw frame's size) against the raw
/// camera frame `raw`. See the module documentation for the rules.
pub fn plausible(raw: &RgbImage, lens: Option<&Lens>, quad: &Quad) -> Verdict {
    let frame_area = (raw.width() as f32 * raw.height() as f32).max(1.0);
    let area_ratio = quad.area() / frame_area;
    let convex = is_convex(&quad.0) && quad.area() > 1.0;
    let mut s = Scores {
        area_ratio,
        convex,
        aspect: None,
        parallel: None,
        contrast: None,
        flatness: None,
    };
    if !convex {
        return Verdict {
            pass: false,
            scores: s,
        };
    }
    let sampler = Sampler::new(raw, lens, quad);
    let pass = if area_ratio < SMALL_AREA {
        let (aspect, parallel) = shape(quad);
        let contrast = contrast(&sampler);
        s.aspect = Some(aspect);
        s.parallel = Some(parallel);
        s.contrast = Some(contrast);
        (ASPECT.0..=ASPECT.1).contains(&aspect)
            && parallel >= PARALLEL_MIN
            && contrast >= CONTRAST_MIN
    } else {
        let flat = flatness(&sampler);
        s.flatness = Some(flat);
        flat <= FLAT_MAX
    };
    Verdict { pass, scores: s }
}

/// R1's measures: (aspect, parallel).
fn shape(q: &Quad) -> (f32, f32) {
    let [tl, tr, br, bl] = q.0;
    let (top, right, bottom, left) = (dist(tl, tr), dist(tr, br), dist(br, bl), dist(bl, tl));
    let (a, b) = ((top + bottom) / 2.0, (left + right) / 2.0);
    let aspect = a.max(b) / a.min(b).max(1e-3);
    let ratio = |x: f32, y: f32| x.min(y) / x.max(y).max(1e-3);
    (aspect, ratio(top, bottom).min(ratio(left, right)))
}

/// R2: KS distance between the interior's and the outside band's luma.
fn contrast(s: &Sampler) -> f32 {
    const N: usize = 30;
    let mut inner = [0u32; 256];
    let mut n_inner = 0u32;
    for j in 0..N {
        for i in 0..N {
            let u = INSET + (1.0 - 2.0 * INSET) * i as f32 / (N - 1) as f32;
            let v = INSET + (1.0 - 2.0 * INSET) * j as f32 / (N - 1) as f32;
            if let Some(l) = s.luma(u, v) {
                inner[l.round().clamp(0.0, 255.0) as usize] += 1;
                n_inner += 1;
            }
        }
    }
    // Four depths across the band, 48 positions along the middle 80 % of
    // each side (the corners' bands belong to two sides at once).
    const ALONG: usize = 48;
    const DEPTHS: usize = 4;
    let mut band = [0u32; 256];
    let (mut n_band, mut tried) = (0u32, 0u32);
    for side in 0..4 {
        for k in 0..DEPTHS {
            let d = BAND.0 + (BAND.1 - BAND.0) * k as f32 / (DEPTHS - 1) as f32;
            for i in 0..ALONG {
                let t = 0.1 + 0.8 * i as f32 / (ALONG - 1) as f32;
                let (u, v) = match side {
                    0 => (t, -d),
                    1 => (1.0 + d, t),
                    2 => (t, 1.0 + d),
                    _ => (-d, t),
                };
                tried += 1;
                if let Some(l) = s.luma(u, v) {
                    band[l.round().clamp(0.0, 255.0) as usize] += 1;
                    n_band += 1;
                }
            }
        }
    }
    if n_inner == 0 || (n_band as f32) < BAND_MIN_INSIDE * tried as f32 {
        return 0.0;
    }
    let (mut ci, mut cb, mut ks) = (0u32, 0u32, 0.0f32);
    for (a, b) in inner.iter().zip(&band) {
        ci += a;
        cb += b;
        ks = ks.max((ci as f32 / n_inner as f32 - cb as f32 / n_band as f32).abs());
    }
    ks
}

/// R3: median absolute difference of neighbouring interior samples.
fn flatness(s: &Sampler) -> f32 {
    const N: usize = FLAT_GRID;
    const M: f32 = 0.06;
    let mut grid = vec![None; N * N];
    for j in 0..N {
        for i in 0..N {
            let u = M + (1.0 - 2.0 * M) * i as f32 / (N - 1) as f32;
            let v = M + (1.0 - 2.0 * M) * j as f32 / (N - 1) as f32;
            grid[j * N + i] = s.luma(u, v);
        }
    }
    let mut diffs = Vec::with_capacity(2 * N * N);
    for j in 0..N {
        for i in 0..N {
            let Some(a) = grid[j * N + i] else { continue };
            if i + 1 < N
                && let Some(b) = grid[j * N + i + 1]
            {
                diffs.push((a - b).abs());
            }
            if j + 1 < N
                && let Some(b) = grid[(j + 1) * N + i]
            {
                diffs.push((a - b).abs());
            }
        }
    }
    if diffs.is_empty() {
        return f32::INFINITY;
    }
    let mid = diffs.len() / 2;
    *diffs.select_nth_unstable_by(mid, f32::total_cmp).1
}

/// Reads the raw frame at points given in the quad's own coordinates.
struct Sampler<'a> {
    raw: &'a RgbImage,
    lens: Option<&'a Lens>,
    /// Unit square → quad (corrected frame): x = (a u + b v + c) / (g u + h v + 1),
    /// y = (d u + e v + f) / (g u + h v + 1).
    h: [f32; 8],
}

impl<'a> Sampler<'a> {
    fn new(raw: &'a RgbImage, lens: Option<&'a Lens>, q: &Quad) -> Self {
        Sampler {
            raw,
            lens,
            h: square_to_quad(q),
        }
    }

    /// The corrected-frame point at (u, v) of the quad.
    fn point(&self, u: f32, v: f32) -> Pt {
        let [a, b, c, d, e, f, g, h] = self.h;
        let w = g * u + h * v + 1.0;
        ((a * u + b * v + c) / w, (d * u + e * v + f) / w)
    }

    /// Luma (sRGB weights, as `imageops::grayscale`) at (u, v), `None` off
    /// the raw frame.
    fn luma(&self, u: f32, v: f32) -> Option<f32> {
        let p = self.point(u, v);
        let (x, y) = match self.lens {
            Some(l) => l.distort(p),
            None => p,
        };
        let (w, h) = (self.raw.width() as f32, self.raw.height() as f32);
        if !(x >= 0.0 && y >= 0.0 && x <= w - 1.0 && y <= h - 1.0) {
            return None;
        }
        let (x0, y0) = (x.floor() as u32, y.floor() as u32);
        let (x1, y1) = (
            (x0 + 1).min(self.raw.width() - 1),
            (y0 + 1).min(self.raw.height() - 1),
        );
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let l = |x: u32, y: u32| {
            let p = self.raw.get_pixel(x, y).0;
            0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
        };
        let top = l(x0, y0) * (1.0 - fx) + l(x1, y0) * fx;
        let bottom = l(x0, y1) * (1.0 - fx) + l(x1, y1) * fx;
        Some(top * (1.0 - fy) + bottom * fy)
    }
}

/// The projective map of the unit square onto `q` ((0,0) → TL, (1,0) → TR,
/// (1,1) → BR, (0,1) → BL), Heckbert's closed form.
fn square_to_quad(q: &Quad) -> [f32; 8] {
    let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q.0;
    let (sx, sy) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
    let (dx1, dy1, dx2, dy2) = (x1 - x2, y1 - y2, x3 - x2, y3 - y2);
    let den = dx1 * dy2 - dx2 * dy1;
    let (g, h) = if den.abs() < 1e-9 || (sx.abs() < 1e-6 && sy.abs() < 1e-6) {
        (0.0, 0.0)
    } else {
        ((sx * dy2 - dx2 * sy) / den, (dx1 * sy - sx * dy1) / den)
    };
    [
        x1 - x0 + g * x1,
        x3 - x0 + h * x3,
        x0,
        y1 - y0 + g * y1,
        y3 - y0 + h * y3,
        y0,
        g,
        h,
    ]
}

#[cfg(test)]
mod tests {
    use super::super::rig_tests::{TruthFrame, load_truth};
    use super::*;
    use crate::lens::IMX708_WIDE;
    use std::time::Instant;

    const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");

    fn open(name: &str) -> RgbImage {
        image::open(format!("{DIR}{name}")).unwrap().into_rgb8()
    }

    /// The tv02 frames, decoded lazily: only the frame of the current loop
    /// iteration is alive, which keeps the peak memory low on small boards.
    fn tv02() -> impl Iterator<Item = (TruthFrame, RgbImage)> {
        load_truth().into_iter().map(|t| {
            let f = open(&t.file);
            (t, f)
        })
    }

    fn show(what: &str, v: &Verdict) -> String {
        let s = v.scores;
        let o = |x: Option<f32>| x.map_or("-".to_string(), |x| format!("{x:.3}"));
        format!(
            "{what:<44} {:>5} area {:5.2}% aspect {:>5} parallel {:>5} contrast {:>5} flat {:>5}",
            if v.pass { "pass" } else { "FAIL" },
            100.0 * s.area_ratio,
            o(s.aspect),
            o(s.parallel),
            o(s.contrast),
            o(s.flatness),
        )
    }

    /// Small deterministic generator for the perturbations (xorshift32).
    struct Rng(u32);
    impl Rng {
        /// Uniform in [-1, 1].
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
        }
    }

    #[test]
    fn square_maps_onto_the_corners() {
        let q = Quad([(10.0, 5.0), (90.0, 12.0), (80.0, 70.0), (15.0, 60.0)]);
        let none = RgbImage::new(1, 1);
        let s = Sampler::new(&none, None, &q);
        for (uv, p) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
            .into_iter()
            .zip(q.0)
        {
            let m = s.point(uv.0, uv.1);
            assert!(dist(m, p) < 1e-3, "{uv:?} -> {m:?}, want {p:?}");
        }
        // A parallelogram is affine: its centre is the middle of the square.
        let r = Quad([(0.0, 0.0), (40.0, 0.0), (50.0, 30.0), (10.0, 30.0)]);
        let c = Sampler::new(&RgbImage::new(1, 1), None, &r).point(0.5, 0.5);
        assert!(dist(c, (25.0, 15.0)) < 1e-3);
    }

    #[test]
    fn synthetic_panels() {
        // A flat lit 4:3 panel (1.4 % of the frame) in a black bezel on a
        // mid-grey desk, no lens.
        let mut img = RgbImage::from_pixel(2400, 1600, Rgb([120, 120, 120]));
        fn fill(img: &mut RgbImage, (x0, y0, x1, y1): (u32, u32, u32, u32), c: u8) {
            for y in y0..y1 {
                for x in x0..x1 {
                    img.put_pixel(x, y, Rgb([c, c, c]));
                }
            }
        }
        fill(&mut img, (230, 180, 570, 420), 10);
        fill(&mut img, (250, 200, 517, 400), 220);
        let panel = Quad([
            (250.0, 200.0),
            (516.0, 200.0),
            (516.0, 399.0),
            (250.0, 399.0),
        ]);
        let v = plausible(&img, None, &panel);
        assert!(v.pass, "{}", show("panel", &v));
        // A square outline around the bezel is not 4:3 (R1).
        let square = Quad([
            (230.0, 130.0),
            (570.0, 130.0),
            (570.0, 470.0),
            (230.0, 470.0),
        ]);
        let v = plausible(&img, None, &square);
        assert!(
            !v.pass && v.scores.aspect.unwrap() < ASPECT.0,
            "{}",
            show("square", &v)
        );
        // A non-convex quad is never a screen.
        let bow = Quad([
            (250.0, 200.0),
            (516.0, 399.0),
            (516.0, 200.0),
            (250.0, 399.0),
        ]);
        assert!(!plausible(&img, None, &bow).pass);
        // A big flat screen passes R3; the same area textured fails it.
        fill(&mut img, (1000, 500, 2200, 1400), 200);
        let big = Quad([
            (1000.0, 500.0),
            (2199.0, 500.0),
            (2199.0, 1399.0),
            (1000.0, 1399.0),
        ]);
        let v = plausible(&img, None, &big);
        assert!(v.pass && v.scores.flatness.is_some(), "{}", show("big", &v));
        for y in 500..1400u32 {
            for x in 1000..2200u32 {
                // Clutter: a random grey per 8x8 px cell.
                let mut n = (x / 8).wrapping_mul(0x9e37_79b1) ^ (y / 8).wrapping_mul(0x85eb_ca77);
                n ^= n >> 15;
                n = n.wrapping_mul(0x2c1b_3c6d);
                n ^= n >> 12;
                let g = 100 + (n % 100) as u8;
                img.put_pixel(x, y, Rgb([g, g, g]));
            }
        }
        let v = plausible(&img, None, &big);
        assert!(!v.pass, "{}", show("textured", &v));
    }

    /// (1) The truth quads of both panels pass on every tv02 frame, also
    /// with every corner moved by up to 2 px.
    #[test]
    fn plausibility_tv02_truth_panels_pass() {
        let mut rng = Rng(0x2545_f491);
        let mut worst: Vec<(String, f32, f32, f32, f32)> = Vec::new();
        for (t, frame) in tv02() {
            for p in &t.panels {
                let v = plausible(&frame, Some(&t.lens), &p.corrected);
                eprintln!("{}", show(&format!("{} {} truth", t.file, p.name), &v));
                assert!(v.pass, "{} {}: {v:?}", t.file, p.name);
                let mut lo = (f32::MAX, 0.0f32, f32::MAX, f32::MAX);
                for _ in 0..40 {
                    // A random offset of length at most 2 px per corner.
                    let q = Quad(p.corrected.0.map(|c| {
                        let (r, a) = (2.0 * rng.next().abs(), std::f32::consts::PI * rng.next());
                        (c.0 + r * a.cos(), c.1 + r * a.sin())
                    }));
                    let v = plausible(&frame, Some(&t.lens), &q);
                    assert!(v.pass, "{} {} perturbed {q:?}: {v:?}", t.file, p.name);
                    let s = v.scores;
                    lo.0 = lo.0.min(s.aspect.unwrap());
                    lo.1 = lo.1.max(s.aspect.unwrap());
                    lo.2 = lo.2.min(s.parallel.unwrap());
                    lo.3 = lo.3.min(s.contrast.unwrap());
                }
                worst.push((format!("{} {}", t.file, p.name), lo.0, lo.1, lo.2, lo.3));
            }
        }
        for (w, a0, a1, par, c) in worst {
            eprintln!(
                "{w:<24} perturbed 2 px: aspect {a0:.3}-{a1:.3} parallel >= {par:.3} contrast >= {c:.3}"
            );
        }
    }

    /// Outlines `detect_all` returned on the tv02 frames at commit b1dd22d
    /// (corrected-frame px; min_area_ratio 0.05, and the extra ones at
    /// 0.02): the halves of the plastic box, desk and cable areas, the white
    /// device at the top left and the box area around the M5Stack. Frozen so
    /// that this stays a test of the rules, whatever detect_all becomes.
    const TV02_FALSE: &[(&str, f32, [Pt; 4])] = &[
        (
            "tv02_01.jpg",
            0.05,
            [
                (155.7, 1067.7),
                (685.8, 772.7),
                (741.9, 985.3),
                (178.5, 1396.6),
            ],
        ),
        (
            "tv02_01.jpg",
            0.05,
            [
                (729.6, 515.4),
                (1210.2, 512.0),
                (1203.8, 849.6),
                (748.9, 878.0),
            ],
        ),
        (
            "tv02_01.jpg",
            0.05,
            [
                (705.3, 58.3),
                (1246.1, 50.5),
                (1234.1, 511.9),
                (729.6, 515.4),
            ],
        ),
        (
            "tv02_01.jpg",
            0.02,
            [
                (16.8, 654.1),
                (357.6, 683.0),
                (309.5, 873.6),
                (-11.2, 853.2),
            ],
        ),
        (
            "tv02_01.jpg",
            0.02,
            [
                (160.8, 539.2),
                (539.9, 575.7),
                (479.8, 729.6),
                (149.7, 729.6),
            ],
        ),
        (
            "tv02_02.jpg",
            0.05,
            [
                (112.1, 1071.7),
                (705.2, 845.9),
                (742.5, 989.4),
                (140.2, 1418.2),
            ],
        ),
        (
            "tv02_02.jpg",
            0.05,
            [
                (470.0, 239.4),
                (720.0, 334.2),
                (747.2, 849.8),
                (323.8, 815.1),
            ],
        ),
        (
            "tv02_02.jpg",
            0.05,
            [
                (705.5, 59.2),
                (1245.9, 50.9),
                (1234.2, 510.1),
                (729.6, 515.9),
            ],
        ),
        (
            "tv02_02.jpg",
            0.05,
            [
                (729.6, 515.9),
                (1234.2, 510.1),
                (1225.3, 858.4),
                (748.2, 870.6),
            ],
        ),
        (
            "tv02_02.jpg",
            0.02,
            [
                (155.0, 1055.4),
                (705.2, 845.9),
                (742.5, 989.4),
                (173.9, 1394.2),
            ],
        ),
        (
            "tv02_03.jpg",
            0.05,
            [
                (179.9, 132.1),
                (608.6, 292.0),
                (449.1, 694.2),
                (148.1, 665.5),
            ],
        ),
        (
            "tv02_03.jpg",
            0.05,
            [
                (110.7, 1118.9),
                (693.9, 805.6),
                (742.8, 995.5),
                (135.7, 1404.0),
            ],
        ),
        (
            "tv02_03.jpg",
            0.05,
            [
                (705.2, 57.7),
                (1246.0, 51.0),
                (1234.2, 511.9),
                (729.6, 515.4),
            ],
        ),
        (
            "tv02_03.jpg",
            0.02,
            [
                (152.6, 1096.5),
                (693.9, 805.6),
                (742.8, 995.5),
                (173.0, 1378.9),
            ],
        ),
        (
            "tv02_04.jpg",
            0.05,
            [
                (183.4, 130.6),
                (609.2, 292.4),
                (448.9, 694.8),
                (152.3, 665.4),
            ],
        ),
        (
            "tv02_04.jpg",
            0.05,
            [
                (155.3, 1074.5),
                (688.5, 782.4),
                (741.6, 990.2),
                (176.4, 1395.4),
            ],
        ),
        (
            "tv02_04.jpg",
            0.05,
            [
                (139.5, 833.8),
                (732.3, 562.0),
                (746.5, 829.9),
                (154.2, 1057.9),
            ],
        ),
        (
            "tv02_04.jpg",
            0.05,
            [
                (705.7, 60.0),
                (1059.2, 54.7),
                (1117.8, 511.6),
                (729.9, 517.6),
            ],
        ),
        (
            "tv02_04.jpg",
            0.02,
            [
                (154.2, 1057.9),
                (704.8, 846.0),
                (741.6, 990.2),
                (176.4, 1395.4),
            ],
        ),
        (
            "tv02_04.jpg",
            0.02,
            [
                (714.0, 217.0),
                (1075.1, 178.8),
                (1102.8, 394.8),
                (724.3, 412.4),
            ],
        ),
    ];

    /// What `detect_in` returned at b1dd22d for a box around the M5Stack
    /// (truth bounding box grown 15 % each side): its face without the
    /// buttons, bezel included.
    const TV02_M5_FACE_DETECT_IN: &[(&str, [Pt; 4])] = &[
        (
            "tv02_01.jpg",
            [
                (886.8, 235.7),
                (1073.9, 216.2),
                (1088.9, 348.4),
                (901.9, 359.8),
            ],
        ),
        (
            "tv02_02.jpg",
            [
                (886.7, 236.2),
                (1074.2, 215.8),
                (1089.0, 347.7),
                (903.6, 362.1),
            ],
        ),
        (
            "tv02_03.jpg",
            [
                (886.9, 235.6),
                (1074.5, 216.3),
                (1088.7, 347.7),
                (901.7, 361.4),
            ],
        ),
        (
            "tv02_04.jpg",
            [
                (886.6, 236.6),
                (1074.8, 216.5),
                (1088.4, 346.5),
                (904.1, 363.3),
            ],
        ),
    ];

    /// The M5Stack's whole front face, built from the LCD truth the way
    /// `tv02_rig.md` built the LCD from the face: the 54 x 54 mm face around
    /// the 40.8 x 30.6 mm LCD, centred across, the LCD 1.8 mm above centre.
    fn constructed_face(lcd: &Quad) -> Quad {
        let none = RgbImage::new(1, 1);
        let s = Sampler::new(&none, None, lcd);
        let (u0, u1) = (-6.6 / 40.8, 1.0 + 6.6 / 40.8);
        let (v0, v1) = (-9.9 / 30.6, (54.0 - 9.9) / 30.6);
        Quad([
            s.point(u0, v0),
            s.point(u1, v0),
            s.point(u1, v1),
            s.point(u0, v1),
        ])
    }

    /// (2) Every false outline of today's detect_all on the tv02 frames fails.
    #[test]
    fn plausibility_tv02_false_outlines_fail() {
        for (t, frame) in tv02() {
            for (file, mar, q) in TV02_FALSE.iter().filter(|f| f.0 == t.file) {
                let v = plausible(&frame, Some(&t.lens), &Quad(*q));
                eprintln!("{}", show(&format!("{file} false @{mar} {:?}", q[0]), &v));
                assert!(!v.pass, "{file} {q:?}: {v:?}");
            }
        }
    }

    /// (3) The M5Stack's face fails, both as detect_in outlines it today and
    /// as the whole face.
    #[test]
    fn plausibility_tv02_m5stack_face_fails() {
        for (t, frame) in tv02() {
            for (file, q) in TV02_M5_FACE_DETECT_IN.iter().filter(|f| f.0 == t.file) {
                let v = plausible(&frame, Some(&t.lens), &Quad(*q));
                eprintln!("{}", show(&format!("{file} m5 face (detect_in)"), &v));
                assert!(!v.pass, "{file}: {v:?}");
            }
            let lcd = t.panels.iter().find(|p| p.name == "m5stack").unwrap();
            let face = constructed_face(&lcd.corrected);
            let ratio = face.area() / lcd.corrected.area();
            assert!((2.2..2.6).contains(&ratio), "face/LCD area {ratio}");
            let v = plausible(&frame, Some(&t.lens), &face);
            eprintln!("{}", show(&format!("{} m5 face (whole)", t.file), &v));
            assert!(!v.pass, "{}: {v:?}", t.file);
        }
    }

    /// Screens today's detect_all (b1dd22d) finds on scenes 01-05, corners
    /// in px of the frame it was given (corrected for scenes 04-05, which
    /// are IMX708 Wide frames; scenes 01-03 are run without a lens, as in
    /// `detects_the_lcd_in_the_fixture_photos`). Min_area_ratio 0.05 and
    /// 0.02 give the same screens, except that scene01 has none at 0.05.
    const SCENE_SCREENS: &[(&str, bool, [Pt; 4])] = &[
        (
            "scene02_dashboard_dark.png",
            false,
            [
                (1305.6, 856.8),
                (1908.7, 856.8),
                (1926.2, 1617.3),
                (1305.6, 1620.7),
            ],
        ),
        (
            "scene03_bright_tablet_bezel.png",
            false,
            [
                (871.3, 443.5),
                (3456.8, 535.3),
                (3840.4, 2063.1),
                (689.2, 2241.6),
            ],
        ),
        (
            "scene04_three_screens_wide.jpg",
            true,
            [
                (731.2, 1160.6),
                (1429.9, 1113.8),
                (1452.6, 2217.5),
                (273.1, 2043.2),
            ],
        ),
        (
            "scene04_three_screens_wide.jpg",
            true,
            [
                (1911.3, 902.3),
                (3270.1, 1031.7),
                (3081.2, 1988.0),
                (1761.8, 1576.0),
            ],
        ),
        (
            "scene05_three_screens_lit.jpg",
            true,
            [
                (602.6, 1143.3),
                (2025.2, 976.1),
                (2000.7, 2280.7),
                (767.9, 2017.2),
            ],
        ),
        (
            "scene05_three_screens_lit.jpg",
            true,
            [
                (691.3, 448.9),
                (2031.6, -107.2),
                (2149.6, 961.5),
                (717.3, 1129.8),
            ],
        ),
        (
            "scene05_three_screens_lit.jpg",
            true,
            [
                (2027.2, 870.9),
                (3864.8, 937.2),
                (3624.0, 2128.5),
                (2008.0, 1893.7),
            ],
        ),
    ];

    /// The ribbon cable below the slint screen that detect_all outlines on
    /// scene01 at min_area_ratio 0.02 (no lens). Not a screen.
    const SCENE01_CABLE: [Pt; 4] = [
        (580.4, 2332.2),
        (1292.1, 2059.2),
        (1723.8, 2076.2),
        (1748.7, 2443.2),
    ];

    /// (4) Every screen today's detect_all finds on scenes 01-05 passes;
    /// the cable it also finds on scene01 does not. Prints the host time
    /// per quad.
    #[test]
    fn plausibility_scene_screens_pass() {
        // One decoded scene at a time: the previous one is dropped before the
        // next is opened.
        let mut frames: Option<(&str, RgbImage)> = None;
        let mut times = Vec::new();
        for (file, lensed, q) in SCENE_SCREENS {
            if frames.as_ref().is_none_or(|f| f.0 != *file) {
                drop(frames.take());
                frames = Some((file, open(file)));
            }
            let frame = &frames.as_ref().unwrap().1;
            let lens = IMX708_WIDE.at(frame.width(), frame.height(), None);
            let lens = lensed.then_some(&lens);
            let t0 = Instant::now();
            let v = plausible(frame, lens, &Quad(*q));
            times.push((v.scores.area_ratio < SMALL_AREA, t0.elapsed()));
            eprintln!("{}", show(&format!("{file} {:?}", q[0]), &v));
            assert!(v.pass, "{file} {q:?}: {v:?}");
        }
        drop(frames);
        let scene01 = open("scene01_dark_ui_slint.png");
        let t0 = Instant::now();
        let v = plausible(&scene01, None, &Quad(SCENE01_CABLE));
        times.push((v.scores.area_ratio < SMALL_AREA, t0.elapsed()));
        eprintln!("{}", show("scene01 cable", &v));
        assert!(!v.pass, "{v:?}");
        drop(scene01);
        // Small quads (R1, R2) on the tv02 frames, for their time.
        for (t, frame) in tv02() {
            for p in &t.panels {
                let t0 = Instant::now();
                let v = plausible(&frame, Some(&t.lens), &p.corrected);
                times.push((v.scores.area_ratio < SMALL_AREA, t0.elapsed()));
            }
        }
        for small in [true, false] {
            let us: Vec<f64> = times
                .iter()
                .filter(|t| t.0 == small)
                .map(|t| t.1.as_secs_f64() * 1e6)
                .collect();
            eprintln!(
                "host time per {} quad: {:.0}-{:.0} us over {} quads ({} build)",
                if small { "small (R1+R2)" } else { "big (R3)" },
                us.iter().cloned().fold(f64::MAX, f64::min),
                us.iter().cloned().fold(0.0, f64::max),
                us.len(),
                if cfg!(debug_assertions) {
                    "debug"
                } else {
                    "release"
                },
            );
        }
    }
}
