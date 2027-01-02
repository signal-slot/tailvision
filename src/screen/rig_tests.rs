//! Scores detection on the tailvision-02 rig fixtures (`tests/fixtures/tv02_*`).
//!
//! The truth is `tv02_rig.json`: raw corners of two panels per frame. They
//! are mapped through the lens the unit uses into corrected-frame
//! coordinates, `detect_all` runs as capture_debug / take_screenshot call it
//! (default `min_area_ratio`, no region), and each detected screen is matched
//! to a truth panel. Run the table with `cargo test tv02 -- --nocapture`.
//!
//! The tests are strict: exactly the two panels, no other outline, every
//! corner within [`TARGET_PX`]. The one exception would be a panel whose
//! truth is itself derived rather than measured (see
//! [`truth_is_measured`]); both panels' truths are measured now.
//!
//! The helpers (`load_truth`, `score_frame`, `match_screens`, `corner_error`)
//! are `pub(super)` for other test modules to reuse.

use super::*;
use crate::lens::IMX708_WIDE;

/// The `min_area_ratio` capture_debug / take_screenshot use by default
/// (`main.rs`: `unwrap_or(0.05)`).
pub(super) const DEFAULT_MIN_AREA: f32 = 0.05;
/// The target: every corner within this many px at 2304x1296.
pub(super) const TARGET_PX: f32 = 2.0;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");

pub(super) struct TruthPanel {
    pub name: String,
    /// Raw (camera) pixels, TL, TR, BR, BL.
    pub raw: [Pt; 4],
    /// Corrected-frame pixels, ordered like `Quad::ordered`.
    pub corrected: Quad,
    pub uncertainty_px: f32,
}

pub(super) struct TruthFrame {
    pub file: String,
    pub size: (u32, u32),
    pub lens: crate::lens::Lens,
    pub panels: Vec<TruthPanel>,
}

fn pt(v: &serde_json::Value) -> Pt {
    (v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32)
}

/// Every frame of `tv02_rig.json`, with its panels in corrected coordinates.
pub(super) fn load_truth() -> Vec<TruthFrame> {
    let text = std::fs::read_to_string(format!("{DIR}tv02_rig.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let size = (
                f["width"].as_u64().unwrap() as u32,
                f["height"].as_u64().unwrap() as u32,
            );
            let l = &f["lens"];
            assert_eq!(l["profile"], "IMX708_WIDE");
            assert!(l["crop"].is_null(), "scaler crop not supported here");
            let mut profile = IMX708_WIDE;
            if let Some(lambda) = l["lambda"].as_f64() {
                profile = profile.with_lambda(lambda as f32);
            }
            let lens = profile.at(size.0, size.1, None);
            let panels = f["panels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let raw: Vec<Pt> = p["raw"].as_array().unwrap().iter().map(pt).collect();
                    let raw: [Pt; 4] = raw.try_into().unwrap();
                    let unc = p["uncertainty_px"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|u| u.as_f64().unwrap() as f32)
                        .fold(0.0, f32::max);
                    TruthPanel {
                        name: p["name"].as_str().unwrap().to_string(),
                        raw,
                        corrected: Quad::ordered(raw.map(|q| lens.undistort(q))),
                        uncertainty_px: unc,
                    }
                })
                .collect();
            TruthFrame {
                file: f["file"].as_str().unwrap().to_string(),
                size,
                lens,
                panels,
            }
        })
        .collect()
}

fn dist(a: Pt, b: Pt) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Largest corner distance in px, over the four cyclic orderings of
/// `det` (a rotated panel may be numbered from another corner); both quads
/// are in the same coordinates.
pub(super) fn corner_error(det: &Quad, truth: &Quad) -> f32 {
    (0..4)
        .map(|s| {
            (0..4)
                .map(|i| dist(det.0[(i + s) % 4], truth.0[i]))
                .fold(0.0, f32::max)
        })
        .fold(f32::INFINITY, f32::min)
}

/// A detected screen is taken for a truth panel when its centroid is within
/// one truth side length and its area within a factor 4 either way, which
/// rejects the box and desk areas that merely contain a panel.
fn plausible(det: &Quad, truth: &Quad) -> bool {
    let (dc, tc) = (det.centroid(), truth.centroid());
    let side = truth.area().sqrt();
    let ratio = det.area() / truth.area();
    dist(dc, tc) < side && (0.25..=4.0).contains(&ratio)
}

/// For each truth panel the index of the detected screen matched to it (the
/// plausible one with the smallest corner error; each detection at most
/// once), and the indices of detections that matched no panel.
pub(super) fn match_screens(
    detected: &[Quad],
    truth: &[TruthPanel],
) -> (Vec<Option<usize>>, Vec<usize>) {
    let mut taken = vec![false; detected.len()];
    let matched: Vec<Option<usize>> = truth
        .iter()
        .map(|t| {
            let best = (0..detected.len())
                .filter(|&i| !taken[i] && plausible(&detected[i], &t.corrected))
                .min_by(|&a, &b| {
                    corner_error(&detected[a], &t.corrected)
                        .total_cmp(&corner_error(&detected[b], &t.corrected))
                });
            if let Some(i) = best {
                taken[i] = true;
            }
            best
        })
        .collect();
    let false_ids = (0..detected.len()).filter(|&i| !taken[i]).collect();
    (matched, false_ids)
}

pub(super) struct PanelScore {
    pub panel: String,
    /// `None` when no detection matched the panel.
    pub max_error: Option<f32>,
    /// Per corner (truth's TL, TR, BR, BL), when matched.
    pub errors: Option<[f32; 4]>,
    /// The truth's own stated uncertainty (largest of its corners).
    pub uncertainty_px: f32,
}

pub(super) struct FrameScore {
    pub file: String,
    pub panels: Vec<PanelScore>,
    pub false_candidates: usize,
    pub detected: usize,
}

/// Runs `detect_all` on a fixture the way capture_debug does and scores it.
pub(super) fn score_frame(t: &TruthFrame) -> FrameScore {
    let frame = image::open(format!("{DIR}{}", t.file)).unwrap().to_rgb8();
    assert_eq!(frame.dimensions(), t.size);
    let detected = detect_all(&frame, DEFAULT_MIN_AREA, Some(&t.lens)).unwrap_or_default();
    let (matched, false_ids) = match_screens(&detected, &t.panels);
    FrameScore {
        file: t.file.clone(),
        panels: t
            .panels
            .iter()
            .zip(&matched)
            .map(|(p, m)| PanelScore {
                panel: p.name.clone(),
                max_error: m.map(|i| corner_error(&detected[i], &p.corrected)),
                errors: m.map(|i| corner_errors(&detected[i], &p.corrected)),
                uncertainty_px: p.uncertainty_px,
            })
            .collect(),
        false_candidates: false_ids.len(),
        detected: detected.len(),
    }
}

fn score_all() -> Vec<FrameScore> {
    let scores: Vec<FrameScore> = load_truth().iter().map(score_frame).collect();
    eprintln!(
        "{:<12} {:<8} {:>27} {:>14} {:>6} {:>9}",
        "fixture", "panel", "TL / TR / BR / BL px", "max corner px", "false", "detected"
    );
    for s in &scores {
        for p in &s.panels {
            let e = p
                .max_error
                .map_or("missed".to_string(), |e| format!("{e:.2}"));
            let c = p.errors.map_or(String::new(), |c| {
                format!("{:.2} {:>6.2} {:>6.2} {:>6.2}", c[0], c[1], c[2], c[3])
            });
            eprintln!(
                "{:<12} {:<8} {:>27} {:>14} {:>6} {:>9}",
                s.file, p.panel, c, e, s.false_candidates, s.detected
            );
        }
    }
    scores
}

#[test]
fn tv02_truth_parses_and_is_sane() {
    let frames = load_truth();
    assert!(frames.len() >= 4);
    for f in &frames {
        assert_eq!(f.panels.len(), 2, "{}", f.file);
        for p in &f.panels {
            for q in [&p.raw, &p.corrected.0] {
                assert!(is_convex(q), "{} {} not convex", f.file, p.name);
            }
            let c = &p.corrected.0;
            let (a, b) = (dist(c[0], c[1]), dist(c[1], c[2]));
            let ratio = a.max(b) / a.min(b);
            assert!(
                (1.2..=1.5).contains(&ratio),
                "{} {}: side ratio {ratio}",
                f.file,
                p.name
            );
            assert!(p.uncertainty_px > 0.0);
            assert!(
                c.iter().all(|q| q.0 > 0.0
                    && q.1 > 0.0
                    && q.0 < f.size.0 as f32
                    && q.1 < f.size.1 as f32)
            );
        }
    }
}

#[test]
fn tv02_matching_helpers() {
    let t = &load_truth()[0];
    let exact = vec![t.panels[0].corrected, t.panels[1].corrected];
    let (m, fals) = match_screens(&exact, &t.panels);
    assert_eq!(m, vec![Some(0), Some(1)]);
    assert!(fals.is_empty());
    assert!(corner_error(&exact[0], &t.panels[0].corrected) < 1e-3);
    // A box around everything is neither panel.
    let big = Quad([(0.0, 0.0), (2000.0, 0.0), (2000.0, 1200.0), (0.0, 1200.0)]);
    let (m, fals) = match_screens(&[big], &t.panels);
    assert_eq!(m, vec![None, None]);
    assert_eq!(fals, vec![0]);
}

/// Whole-frame detection, as capture_debug and take_screenshot run it
/// (default `min_area_ratio`, no region), outlines the M5Stack's LCD and the
/// FRDM's TFT on every tv02 frame and nothing else.
#[test]
fn tv02_finds_exactly_the_two_panels() {
    for s in score_all() {
        for p in &s.panels {
            assert!(p.max_error.is_some(), "{} {} missed", s.file, p.panel);
        }
        assert_eq!(s.false_candidates, 0, "{} false candidates", s.file);
        assert_eq!(s.detected, 2, "{} detected", s.file);
    }
}

/// Every corner of both panels is within [`TARGET_PX`] of the truth in
/// corrected-frame pixels at 2304x1296 ([`DERIVED_TRUTH_PX`] where the
/// truth is derived, see [`truth_is_measured`]).
#[test]
fn tv02_corners_within_2px() {
    for s in score_all() {
        for p in &s.panels {
            let e = p.max_error.unwrap_or(f32::INFINITY);
            let limit = corner_limit(p.uncertainty_px);
            assert!(e <= limit, "{} {}: {e:.2} px > {limit}", s.file, p.panel);
        }
    }
}

/// The container rule of the small-panel pass: a face around its own panel
/// goes even with the stronger ring, a second outline of the same panel
/// goes, and panels apart from each other all stay.
#[test]
fn small_panel_containers_are_dropped() {
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Quad([(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
    let panel = rect(120.0, 120.0, 260.0, 225.0);
    let face = rect(100.0, 100.0, 300.0, 300.0);
    let same = rect(122.0, 121.0, 262.0, 226.0);
    let other = rect(500.0, 100.0, 660.0, 220.0);
    for found in [
        vec![(400.0, face), (300.0, panel), (350.0, other), (200.0, same)],
        vec![(300.0, panel), (400.0, other), (200.0, same), (100.0, face)],
    ] {
        let kept = without_containers(found);
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert!(kept.contains(&panel) && kept.contains(&other), "{kept:?}");
    }
}

/// The rough box a person would draw around a panel: the bounding box of
/// its truth outline (corrected pixels) grown by `grow` of its size on
/// every side.
fn region_around(q: &Quad, grow: f32) -> [f32; 4] {
    let xs = q.0.iter().map(|p| p.0);
    let ys = q.0.iter().map(|p| p.1);
    let (x0, x1) = (
        xs.clone().fold(f32::MAX, f32::min),
        xs.fold(f32::MIN, f32::max),
    );
    let (y0, y1) = (
        ys.clone().fold(f32::MAX, f32::min),
        ys.fold(f32::MIN, f32::max),
    );
    let (mx, my) = ((x1 - x0) * grow, (y1 - y0) * grow);
    [x0 - mx, y0 - my, x1 + mx, y1 + my]
}

/// Distances of `det`'s corners to `truth`'s, in the cyclic order with the
/// smallest largest one (see `corner_error`), listed as truth's TL, TR, BR, BL.
fn corner_errors(det: &Quad, truth: &Quad) -> [f32; 4] {
    (0..4)
        .map(|s| [0, 1, 2, 3].map(|i| dist(det.0[(i + s) % 4], truth.0[i])))
        .min_by(|a, b| {
            let m = |e: &[f32; 4]| e.iter().copied().fold(0.0, f32::max);
            m(a).total_cmp(&m(b))
        })
        .unwrap()
}

/// `detect_in` with a rough box around each panel, scored per corner.
/// (fixture, panel, truth uncertainty, corner errors or None when it failed).
fn region_scores(grow: f32) -> Vec<(String, String, f32, Option<[f32; 4]>)> {
    let mut out = Vec::new();
    for t in load_truth() {
        let frame = image::open(format!("{DIR}{}", t.file)).unwrap().to_rgb8();
        for p in &t.panels {
            let region = region_around(&p.corrected, grow);
            let e = detect_in(&frame, region, Some(&t.lens))
                .ok()
                .map(|q| corner_errors(&q, &p.corrected));
            out.push((t.file.clone(), p.name.clone(), p.uncertainty_px, e));
        }
    }
    eprintln!(
        "region grown {grow}: {:<12} {:<8} {:>28} {:>6}",
        "fixture", "panel", "TL / TR / BR / BL px", "max"
    );
    for (file, panel, _, e) in &out {
        match e {
            Some(e) => eprintln!(
                "region grown {grow}: {file:<12} {panel:<8} {:>6.2} {:>6.2} {:>6.2} {:>6.2} {:>6.2}",
                e[0],
                e[1],
                e[2],
                e[3],
                e.iter().copied().fold(0.0, f32::max)
            ),
            None => eprintln!("region grown {grow}: {file:<12} {panel:<8} failed"),
        }
    }
    out
}

/// Largest corner error per (fixture, panel) over the boxes `grows`.
fn region_worst(grows: &[f32]) -> Vec<(String, String, f32, f32)> {
    let mut worst: Vec<(String, String, f32, f32)> = Vec::new();
    for &grow in grows {
        for (k, (file, panel, unc, e)) in region_scores(grow).into_iter().enumerate() {
            let max = e.map_or(f32::INFINITY, |e| e.iter().copied().fold(0.0, f32::max));
            match worst.get_mut(k) {
                Some(w) => w.3 = w.3.max(max),
                None => worst.push((file, panel, unc, max)),
            }
        }
    }
    worst
}

/// Truth corners with a stated uncertainty of this much or more are not
/// measurements of the panel's edge.
const DERIVED_UNCERTAINTY_PX: f32 = 3.0;

/// Whether a panel's truth was measured on its own edge, so that the
/// detector can be held to [`TARGET_PX`] against it. `tv02_rig.md` states
/// the uncertainty per corner: the FRDM's corners are line fits on the
/// panel's edge (1.5-2.5 px, the larger for which flank of a 2 px line is
/// the boundary) and count as measured. So do the M5Stack's since they
/// were re-measured on the step of the LCD's glowing black against the
/// bezel (1.5-2 px, `tools/tv02-truth/fit_m5.py`). Its first truth
/// (3.5 px, "DERIVED, not seen": constructed from the device's face and
/// the UI's extent) was not, and was visibly off on the frames: the white
/// circle the UI draws reached 6 px below its bottom edge.
fn truth_is_measured(uncertainty_px: f32) -> bool {
    uncertainty_px < DERIVED_UNCERTAINTY_PX
}

/// What detection must reach on a panel whose truth is derived (none of
/// the tv02 panels any more; the M5Stack until its corners were
/// re-measured): the panel and not the device's face, whose corners are
/// 43-59 px from the truth.
const DERIVED_TRUTH_PX: f32 = 12.0;

/// The corner error allowed against a truth of the given uncertainty.
fn corner_limit(uncertainty_px: f32) -> f32 {
    if truth_is_measured(uncertainty_px) {
        TARGET_PX
    } else {
        DERIVED_TRUTH_PX
    }
}

/// With a rough box around a panel (its truth's bounding box grown 30 %
/// on every side, which holds the whole device), `detect_in` returns the
/// panel: within 2 px where the truth is measured, and the panel rather
/// than its bezel or face where it is derived (see `truth_is_measured`).
#[test]
fn tv02_region_corners_within_2px() {
    for (file, panel, unc, max) in region_worst(&[0.3]) {
        let limit = corner_limit(unc);
        assert!(max <= limit, "{file} {panel}: {max:.2} px > {limit}");
    }
}

/// A panel with edges of its own is found from a tighter box too.
#[test]
fn tv02_region_tight_box_within_2px() {
    for (file, panel, unc, max) in region_worst(&[0.15]) {
        if truth_is_measured(unc) {
            assert!(max <= TARGET_PX, "{file} {panel}: {max:.2} px");
        }
    }
}

/// A dark-UI panel drawn into a frame: a bezel of 100, the panel's black
/// 14 levels lighter, white UI blocks that stop short of the panel's left,
/// right and bottom edges (on the left along a third of the side; a side
/// most of which has content within a few pixels stays at the content's
/// edge), and noise of +-4 levels on everything.
fn glowing_panel_frame(panel: [u32; 4]) -> RgbImage {
    let [x0, y0, x1, y1] = panel;
    let mut seed = 12345u32;
    let mut noise = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 16) % 9) as i32 - 4
    };
    let blocks = [
        [x0 + 4, y0, x1 - 14, y0 + 12],
        [x0 + 4, y0 + 40, x0 + 60, y0 + 64],
        [x0 + 30, y0 + 64, x0 + 60, y1 - 10],
        [x1 - 70, y0 + 30, x1 - 14, y1 - 10],
    ];
    RgbImage::from_fn(400, 300, |x, y| {
        let within = |b: &[u32; 4]| (b[0]..b[2]).contains(&x) && (b[1]..b[3]).contains(&y);
        let v = if blocks.iter().any(within) {
            250
        } else if within(&panel) {
            114
        } else {
            100
        };
        image::Rgb([(v + noise()).clamp(0, 255) as u8; 3])
    })
}

/// With no ring of edges around it (the box holds only a stretch of plain
/// bezel), a dark-UI panel is outlined by the glow of its black: at its
/// own edges, not at the extent of its UI, which ends 4, 14 and 10 px
/// inside them.
#[test]
fn lit_panel_follows_the_glow_past_the_content() {
    let panel = [100, 80, 260, 200];
    let frame = glowing_panel_frame(panel);
    let rough = Quad([(80.0, 60.0), (285.0, 60.0), (285.0, 225.0), (80.0, 225.0)]);
    let q = refine::lit_panel(&frame, &rough, None).expect("the glowing panel");
    // Pixel centres: the edge between columns 99 and 100 is at 99.5.
    let truth = Quad([(99.5, 79.5), (259.5, 79.5), (259.5, 199.5), (99.5, 199.5)]);
    let e = corner_error(&q, &truth);
    assert!(e <= 0.75, "{e:.2} px: {q:?}");
    // The same frame without the glow has no panel edge to find.
    let mut flat = frame.clone();
    for p in flat.pixels_mut() {
        if p[0] < 130 {
            *p = image::Rgb([100; 3]);
        }
    }
    assert!(refine::lit_panel(&flat, &rough, None).is_none());
}
