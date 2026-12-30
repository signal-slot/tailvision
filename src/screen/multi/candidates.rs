//! Rough candidates for small 4:3 panels (about 0.25-2 % of the frame).
//!
//! On the 480 px detection copy a 320x240 panel that fills 1-2 % of a
//! 2304x1296 frame is only 30-55 px across. `outlines` does not look at
//! things that small: its lines are at least 7 % and its sides 10 % of the
//! short side long. This module makes a few rough quads for such panels.
//! It works from the same 480 px copy and its edge pixels (`edgels`), plus
//! small regions of the full frame, so that later full-resolution work has
//! only a handful of places to look at. It does not decide what is a screen.
//! That, the corner refinement and the false-candidate rules come later,
//! in `detect_all` (`small_panels`). Everything is in corrected-frame
//! pixels when a lens is given, as `detect_all` returns screens.
//!
//! The algorithm has three parts.
//!
//! **1. Line hypotheses at 480 px.** `lines` runs with half its usual
//! minimum length ([`MIN_LINE`] of the short side) and keeps
//! [`KEEP_LINES`] lines. A pair of lines is a pair of opposite sides when
//! they differ by at most [`PARALLEL`] degrees and their gap fits a 4:3
//! panel in the area window [`MIN_AREA`]..[`MAX_AREA`] of the frame. A
//! third line "closes" the pair at one end when it crosses both at
//! [`CROSS`] degrees or more and edges back at least [`GATE`] of its
//! stretch between them. From there:
//! * two closing lines that are nearly parallel give a four-sided quad;
//! * one closing line gives a three-sided quad. Its fourth side runs
//!   parallel to the third side and is placed by the 4:3 shape (4:3 and
//!   3:4, on both sides).
//!
//! A small panel often has one side without a 480 px line (a cable, glare,
//! a light rim on one side only: the FRDM shield's side toward its USB
//! cables in every tv02 frame), which is what the three-sided quads are for.
//! Every quad must be convex and inside the area window. Its two paired
//! sides must be backed along [`GATE`] of the stretch it uses. Its 4:3
//! score, `1 - |r - 4/3| / (4/3)` for the ratio `r` of the mean opposite
//! side lengths, must be [`ASPECT_MIN`] or more.
//!
//! A side's support is cut by [`OVERSHOOT`] times how much its line stays
//! backed beyond the corners (over [`BEYOND`] of its length each way): a
//! panel's own edge ends at its corners, while a desk's or a box's edge runs
//! on. A quad's score is the mean of its sides' supports (a missing fourth
//! side counts as 0) times the 4:3 score.
//!
//! Hypotheses whose centres lie within 0.4 of the larger one's side length
//! and whose areas differ by less than 1.8x form a cluster. Each cluster is
//! represented by its best member, ranked by score times
//! `1 + `[`CLUSTER_BONUS`]` * ln(1 + absorbed)`: a real panel's nested
//! outlines (glass, rim, frame, board) all make hypotheses there.
//!
//! **2. Regions at 960 px.** At 480 px the FRDM's sides are found on the
//! outer edge of its light touch-glass rim, about 3 px (15 px at full
//! resolution) outside the panel. The best [`ROIS`] clusters, three-sided
//! ones first (their fourth side is only a guess, while a four-sided hint is
//! a whole outline already), are searched again at twice the scale. The
//! region is a rectangle along the hint's sides, [`ROI_MARGIN`] larger each
//! way, sampled straight from the camera frame through the lens: 2x2
//! bilinear samples per pixel, the lens mapping on an 8 px grid. The search
//! uses the same edge pixels, lines (at most [`KEEP_ROI_LINES`]) and
//! hypotheses as above. The best [`PER_ROI`] quads that overlap the hint
//! (half of each inside the other) are kept.
//!
//! **3. Content in a dark bezel at 480 px.** A dark-UI panel in a black
//! bezel has no edge of its own: the M5Stack's LCD on tailvision-02 has
//! none at any scale. Only the bezel and the lit content are visible. Every
//! backed stretch of a line about a panel's side long can be a bezel edge,
//! dark on one side (rows 1-2 in) against at least [`CONTENT_STEP`]
//! brighter on the other (rows 2-3 out). In the strip it opens (1.4 times
//! its length deep), pixels at least [`CONTENT_STEP`] over the bezel or
//! [`CONTENT_SAT`] saturated are content. The content must start at least
//! 3 rows in.
//!
//! The content's extent along the edge is measured in its first
//! [`TOP_BAND`] of the edge's length of rows. Further down, light from
//! outside creeps into the bezel: on tv02 the glare of the white USB plug
//! next to the M5Stack. That extent is one side of the box, starting where
//! the content starts. The other side follows from the 4:3 shape (landscape
//! or portrait, whichever scores better). A box scores its lit share minus
//! the lit share just outside its two sides across the edge, where the
//! bezel goes on.
//!
//! **Ranking and cap.** Quads that come out within [`SAME_PX`] (at 480 px)
//! of each other are kept once, and quads not wholly inside the frame are
//! dropped. The result alternates the two families, best first, up to
//! [`MAX_CANDIDATES`]: lines (the regions' finds, then the remaining
//! clusters) and content.
//!
//! On the four tv02 frames there are 120 lines, 6-19 four-sided and 204-243
//! three-sided hypotheses, 40-51 clusters, 2 regions (3-4 finds), 73-88
//! bezel strips and 17-26 content boxes, cut to 8 candidates. The FRDM panel
//! is candidate #0 (a region find on its rim, 19-20 px from the active
//! area's corners, which `refine` then finds) and the
//! M5Stack LCD is #1-#5 (a content box, 3.5-7.1 px). On the host this takes
//! about 10-13 ms in release and 135-160 ms in debug, 11-27 % of
//! `detect_all` (the 480 px copy and its edges come from `detect_all`'s own
//! pass and are not counted). See the tests.

use super::*;

/// Minimum line length, as a share of the 480 px copy's short side (half
/// of `outlines`').
const MIN_LINE: f32 = 0.035;
/// Lines kept at 480 px (`outlines` keeps 70).
const KEEP_LINES: usize = 120;
/// Lines kept in a region of interest.
const KEEP_ROI_LINES: usize = 40;
/// Opposite sides differ by at most this much in direction (degrees).
const PARALLEL: f32 = 12.0;
/// Neighbouring sides cross at least at this angle (degrees).
const CROSS: f32 = 55.0;
/// Least share of a side's stretch that edges back (half of the 0.8 a
/// full-resolution check asks for).
const GATE: f32 = 0.4;
/// Least 4:3 score, `1 - |r - 4/3| / (4/3)`.
const ASPECT_MIN: f32 = 0.7;
/// Area window, as a share of the frame.
const MIN_AREA: f32 = 0.0025;
const MAX_AREA: f32 = 0.02;
/// How far beyond a side's ends its line is looked at, as a share of the side.
const BEYOND: f32 = 0.3;
/// How much a side's score drops when its line runs on beyond both ends.
const OVERSHOOT: f32 = 0.8;
/// Weight of a cluster's size (hypotheses it absorbed) in its rank.
const CLUSTER_BONUS: f32 = 0.1;
/// Content is this much brighter than the bezel, or this saturated; the
/// bezel is darker than what is outside it by as much.
const CONTENT_STEP: f32 = 40.0;
const CONTENT_SAT: f32 = 60.0;
/// The content's extent along the edge is taken over this many rows (as a
/// share of the edge's length) from where it starts.
const TOP_BAND: f32 = 0.3;
/// Two quads whose corners are all this close (px of the 480 px copy) are
/// the same.
const SAME_PX: f32 = 3.0;
/// Line clusters searched again at twice the scale (960 px).
const ROIS: usize = 2;
/// Margin around a hint, as a share of its size, for its region.
const ROI_MARGIN: f32 = 0.15;
/// Candidates kept per region.
const PER_ROI: usize = 2;
/// At most this many candidates per frame.
pub(in crate::screen) const MAX_CANDIDATES: usize = 8;

/// Where a candidate came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::screen) enum Origin {
    /// Four sides on lines, 480 px.
    FourSides,
    /// Three sides on lines and the fourth from the 4:3 shape, 480 px.
    ThreeSides,
    /// Found again at twice the scale in a region around a 480 px one.
    Roi,
    /// Lit content in a dark bezel, 480 px.
    Content,
}

/// A rough quad for a small panel, in corrected-frame pixels of the full
/// frame (as `detect_all` returns screens).
#[derive(Debug, Clone, Copy)]
pub(in crate::screen) struct SmallCandidate {
    pub q: Quad,
    pub score: f32,
    pub origin: Origin,
}

/// How much each stage made (for reports).
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::screen) struct Counts {
    /// Lines at 480 px.
    pub lines: usize,
    /// Line hypotheses at 480 px, four- and three-sided.
    pub four_sided: usize,
    pub three_sided: usize,
    /// Their clusters.
    pub clusters: usize,
    /// Regions searched again at 960 px, and what they gave.
    pub rois: usize,
    pub roi_found: usize,
    /// Bezel strips looked into, and content boxes found.
    pub strips: usize,
    pub content: usize,
    /// Candidates returned.
    pub kept: usize,
}

/// Small-panel candidates for `frame`, best first. `small` is the 480 px
/// detection copy (`detection_copy(frame, lens)`) and `f` its scale.
#[cfg(test)]
pub(in crate::screen) fn small_candidates(
    frame: &RgbImage,
    lens: Option<&crate::lens::Lens>,
    small: &RgbImage,
    f: f32,
) -> (Vec<SmallCandidate>, Counts) {
    let (edgels, w, h) = edgels(small);
    small_candidates_from(frame, lens, small, f, &edgels, w, h)
}

/// As `small_candidates`, from the edge pixels already found in `small`.
pub(super) fn small_candidates_from(
    frame: &RgbImage,
    lens: Option<&crate::lens::Lens>,
    small: &RgbImage,
    f: f32,
    edgels: &[Edgel],
    w: u32,
    h: u32,
) -> (Vec<SmallCandidate>, Counts) {
    let mut counts = Counts::default();
    let frame_area = (w * h) as f32;
    let min_line = MIN_LINE * w.min(h) as f32;
    let lines = lines(edgels, w, h, min_line, KEEP_LINES);
    counts.lines = lines.len();

    let hyps = line_hypotheses(&lines, w, h, frame_area, &mut counts);
    let hints = clusters(hyps);
    counts.clusters = hints.len();

    let content = distinct(bezel_content(small, &lines, frame_area, &mut counts));

    // The best few line clusters again at twice the scale, three-sided ones
    // first: their fourth side is only a guess, while a four-sided hint is a
    // whole outline already.
    let mut order: Vec<usize> = (0..hints.len()).collect();
    order.sort_by_key(|&i| (hints[i].origin != Origin::ThreeSides, i));
    order.truncate(ROIS);
    let mut roi: Vec<SmallCandidate> = Vec::new();
    for hint in order.iter().map(|&i| &hints[i]) {
        counts.rois += 1;
        let again = search_region(
            frame,
            lens,
            &hint.q.scaled(1.0 / f),
            2.0 * f,
            2.0 * min_line,
        );
        counts.roi_found += again.len();
        roi.extend(again);
    }
    let roi = distinct(roi);

    let to_full = |c: &SmallCandidate| SmallCandidate {
        q: c.q.scaled(1.0 / f),
        ..*c
    };
    // Lines (the regions' finds first, then the other clusters) and
    // content, in turns.
    let line_side: Vec<SmallCandidate> = roi
        .into_iter()
        .chain(
            (0..hints.len())
                .filter(|i| !order.contains(i))
                .map(|i| to_full(&hints[i])),
        )
        .collect();
    let content_side: Vec<SmallCandidate> = content.iter().map(to_full).collect();
    // A small panel is in view as a whole.
    let (fw, fh) = (frame.width() as f32, frame.height() as f32);
    let in_frame = |c: &SmallCandidate| {
        c.q.0
            .iter()
            .all(|p| p.0 >= 0.0 && p.1 >= 0.0 && p.0 < fw && p.1 < fh)
    };
    let mut out: Vec<SmallCandidate> = Vec::new();
    let (mut a, mut b) = (
        line_side.into_iter().filter(in_frame),
        content_side.into_iter().filter(in_frame),
    );
    while out.len() < MAX_CANDIDATES {
        let (x, y) = (a.next(), b.next());
        if x.is_none() && y.is_none() {
            break;
        }
        for c in [x, y].into_iter().flatten() {
            if out.len() < MAX_CANDIDATES && !out.iter().any(|o| same(&o.q, &c.q, SAME_PX / f)) {
                out.push(c);
            }
        }
    }
    counts.kept = out.len();
    (out, counts)
}

/// Every four- and three-sided hypothesis the lines make in an image whose
/// whole frame has `frame_area` px at its scale.
fn line_hypotheses(
    lines: &[Line],
    w: u32,
    h: u32,
    frame_area: f32,
    counts: &mut Counts,
) -> Vec<SmallCandidate> {
    // Gap range of opposite sides of a small 4:3 panel (either side), with
    // room for perspective.
    let min_side = (MIN_AREA * frame_area * 0.75).sqrt() * 0.8;
    let max_side = (MAX_AREA * frame_area * 4.0 / 3.0).sqrt() * 1.25;
    let in_view = |p: Pt| p.0 >= 0.0 && p.1 >= 0.0 && p.0 < w as f32 && p.1 < h as f32;
    let n = lines.len();
    // Every crossing, once.
    let mut cross: Vec<Option<Pt>> = vec![None; n * n];
    for i in 0..n {
        for k in i + 1..n {
            if angle_gap(lines[i].theta, lines[k].theta) >= CROSS.to_radians() {
                let p = lines[i].intersect(&lines[k]).filter(|&p| in_view(p));
                cross[i * n + k] = p;
                cross[k * n + i] = p;
            }
        }
    }
    let mut found = Vec::new();
    let mut ends: Vec<(usize, Pt, Pt, f32)> = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            let (li, lj) = (&lines[i], &lines[j]);
            if angle_gap(li.theta, lj.theta) > PARALLEL.to_radians() {
                continue;
            }
            let gap = line_gap(li, lj);
            if gap < min_side || gap > max_side {
                continue;
            }
            // Lines closing the pair at one end: (line, corner on i, corner
            // on j, support), with their stretch between i and j backed.
            ends.clear();
            for (k, lk) in lines.iter().enumerate() {
                let (Some(a), Some(b)) = (cross[i * n + k], cross[j * n + k]) else {
                    continue;
                };
                if dist(a, b) > max_side {
                    continue;
                }
                let s = lk.support(lk.along(a), lk.along(b));
                if s >= GATE {
                    ends.push((k, a, b, s * (1.0 - OVERSHOOT * overshoot(lk, a, b))));
                }
            }
            // Four-sided: two ends, nearly parallel.
            for (x, &(k, a, b, sk)) in ends.iter().enumerate() {
                for &(m, d, c, sm) in &ends[x + 1..] {
                    if angle_gap(lines[k].theta, lines[m].theta) > PARALLEL.to_radians() {
                        continue;
                    }
                    if let Some(s) = judge(&[a, b, c, d], [li, lj], frame_area) {
                        counts.four_sided += 1;
                        found.push(SmallCandidate {
                            q: Quad::ordered([a, b, c, d]),
                            score: (s + (sk + sm) / 2.0) / 2.0,
                            origin: Origin::FourSides,
                        });
                    }
                }
            }
            // Three-sided: the fourth side parallel to the third, placed by
            // the 4:3 shape (either way round, on either side); it counts
            // as unbacked.
            for &(k, a, b, sk) in &ends {
                let lk = &lines[k];
                let off = dist(a, b) * angle_gap(li.theta, lk.theta).sin();
                for rho in [0.75f32, 4.0 / 3.0] {
                    for sign in [-1.0f32, 1.0] {
                        let far = Line {
                            theta: lk.theta,
                            r: lk.r + sign * rho * off,
                            t0: 0.0,
                            backed: Vec::new(),
                        };
                        let (Some(c), Some(d)) = (lj.intersect(&far), li.intersect(&far)) else {
                            continue;
                        };
                        if let Some(s) = judge(&[a, b, c, d], [li, lj], frame_area) {
                            counts.three_sided += 1;
                            found.push(SmallCandidate {
                                q: Quad::ordered([a, b, c, d]),
                                score: (s + sk / 2.0) / 2.0,
                                origin: Origin::ThreeSides,
                            });
                        }
                    }
                }
            }
        }
    }
    found
}

/// How much the line through the side `a`→`b` stays backed beyond its ends
/// (over [`BEYOND`] of the side's length each way): a panel's own edge
/// ends at its corners, a desk's or a box's runs on.
fn overshoot(l: &Line, a: Pt, b: Pt) -> f32 {
    let (ta, tb) = (l.along(a), l.along(b));
    let (lo, hi) = (ta.min(tb), ta.max(tb));
    let ext = BEYOND * (hi - lo);
    (l.support(lo - ext, lo) + l.support(hi, hi + ext)) / 2.0
}

/// Distance between two nearly parallel lines (at the first one's foot).
fn line_gap(a: &Line, b: &Line) -> f32 {
    let (ca, sa) = a.normal();
    let (cb, sb) = b.normal();
    ((a.r * ca) * cb + (a.r * sa) * sb - b.r).abs()
}

/// Score of the quad `a, b, c, d` whose sides d→a and b→c lie on `pair`
/// (their mean support, less what runs on beyond the corners, times the
/// 4:3 score), or None when it fails a gate.
fn judge(pts: &[Pt; 4], pair: [&Line; 2], frame_area: f32) -> Option<f32> {
    if !is_convex(pts) {
        return None;
    }
    let area = polygon_area(pts);
    if area < MIN_AREA * frame_area || area > MAX_AREA * frame_area {
        return None;
    }
    let [a, b, c, d] = *pts;
    let r = (dist(a, b) + dist(c, d)) / (dist(b, c) + dist(d, a));
    let r = r.max(1.0 / r);
    let aspect = 1.0 - (r - 4.0 / 3.0).abs() / (4.0 / 3.0);
    if aspect < ASPECT_MIN {
        return None;
    }
    let [li, lj] = pair;
    let si = li.support(li.along(d), li.along(a));
    let sj = lj.support(lj.along(b), lj.along(c));
    if si < GATE || sj < GATE {
        return None;
    }
    let si = si * (1.0 - OVERSHOOT * overshoot(li, d, a));
    let sj = sj * (1.0 - OVERSHOOT * overshoot(lj, b, c));
    Some((si + sj) / 2.0 * aspect)
}

/// Line hypotheses grouped by place and size, the best of each, ranked by
/// score and (a little) by how many hypotheses the cluster holds: a panel's
/// nested outlines (glass, rim, frame, board) all make hypotheses there.
fn clusters(mut c: Vec<SmallCandidate>) -> Vec<SmallCandidate> {
    c.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut leaders: Vec<(SmallCandidate, usize)> = Vec::new();
    for x in c {
        let (xc, xa) = (x.q.centroid(), x.q.area());
        match leaders.iter_mut().find(|(l, _)| {
            let (lc, la) = (l.q.centroid(), l.q.area());
            dist(xc, lc) < 0.4 * la.max(xa).sqrt() && (la / xa).max(xa / la) < 1.8
        }) {
            Some((_, n)) => *n += 1,
            None => leaders.push((x, 0)),
        }
    }
    let mut out: Vec<SmallCandidate> = leaders
        .into_iter()
        .map(|(l, n)| SmallCandidate {
            score: l.score * (1.0 + CLUSTER_BONUS * (1.0 + n as f32).ln()),
            ..l
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

fn same(a: &Quad, b: &Quad, px: f32) -> bool {
    (0..4).any(|s| (0..4).all(|i| dist(a.0[(i + s) % 4], b.0[i]) <= px))
}

/// Best first, each quad once.
fn distinct(mut c: Vec<SmallCandidate>) -> Vec<SmallCandidate> {
    c.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut out: Vec<SmallCandidate> = Vec::new();
    for x in c {
        if !out.iter().any(|o| same(&o.q, &x.q, SAME_PX)) {
            out.push(x);
        }
    }
    out
}

/// The backed stretches of a line (gaps up to 2 px bridged) between `lo`
/// and `hi` px long, as positions along it.
fn segments(l: &Line, lo: f32, hi: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let n = l.backed.len() - 1;
    let hit = |i: usize| l.backed[i + 1] > l.backed[i];
    let mut i = 0;
    while i < n {
        if !hit(i) {
            i += 1;
            continue;
        }
        let start = i;
        let mut last = i;
        while i < n && i - last <= 3 {
            if hit(i) {
                last = i;
            }
            i += 1;
        }
        let len = (last - start + 1) as f32;
        if (lo..=hi).contains(&len) {
            out.push((l.t0 + start as f32, l.t0 + last as f32 + 1.0));
        }
    }
    out
}

/// Dark-UI panels in a black bezel: where a backed stretch of a line is a
/// bezel's edge (dark on one side against something brighter on the other)
/// and lit content starts a few px in from it, a 4:3 box (landscape and
/// portrait) as wide as the content along the edge and starting where the
/// content starts. Such a panel has no edge of its own; its content is all
/// there is to place it by.
fn bezel_content(
    rgb: &RgbImage,
    lines: &[Line],
    frame_area: f32,
    counts: &mut Counts,
) -> Vec<SmallCandidate> {
    let gray = luma_of(rgb);
    let (w, h) = gray.dimensions();
    let lo = (MIN_AREA * frame_area * 0.75).sqrt();
    let hi = (MAX_AREA * frame_area * 4.0 / 3.0).sqrt() * 1.25;
    let luma = |p: Pt| -> Option<f32> {
        (p.0 >= 0.0 && p.1 >= 0.0 && p.0 < w as f32 && p.1 < h as f32)
            .then(|| gray.get_pixel(p.0 as u32, p.1 as u32)[0] as f32)
    };
    let mut out = Vec::new();
    for l in lines {
        let (c, s) = l.normal();
        for (t0, t1) in segments(l, lo, hi) {
            let len = t1 - t0;
            let a = (l.r * c - t0 * s, l.r * s + t0 * c);
            let u = (-s, c);
            for sign in [-1.0f32, 1.0] {
                let v = (c * sign, s * sign);
                let at = |uu: f32, vv: f32| (a.0 + u.0 * uu + v.0 * vv, a.1 + u.1 * uu + v.1 * vv);
                // The edge: dark rows inside, brighter ones outside.
                let band = |v0: f32, v1: f32| -> Option<f32> {
                    let mut x: Vec<f32> = Vec::new();
                    let mut vv = v0;
                    while vv <= v1 {
                        let mut uu = 1.0;
                        while uu < len - 1.0 {
                            x.push(luma(at(uu, vv))?);
                            uu += 2.0;
                        }
                        vv += 1.0;
                    }
                    x.sort_by(f32::total_cmp);
                    x.get(x.len() / 2).copied()
                };
                let (Some(inner), Some(outer)) = (band(1.0, 2.0), band(-3.0, -2.0)) else {
                    continue;
                };
                if outer - inner < CONTENT_STEP {
                    continue;
                }
                counts.strips += 1;
                // One box per strip: landscape or portrait, the better.
                let best = content_in_strip(rgb, &gray, at, len, inner)
                    .into_iter()
                    .filter(|c| {
                        (MIN_AREA * frame_area..=MAX_AREA * frame_area).contains(&c.q.area())
                    })
                    .max_by(|a, b| a.score.total_cmp(&b.score));
                if let Some(c) = best {
                    counts.content += 1;
                    out.push(c);
                }
            }
        }
    }
    out
}

/// The content boxes of one strip (see `bezel_content`): `at(u, v)` maps
/// strip coordinates (u along the edge, 0..`len`; v inward) to the image.
fn content_in_strip(
    rgb: &RgbImage,
    gray: &GrayImage,
    at: impl Fn(f32, f32) -> Pt,
    len: f32,
    dark: f32,
) -> Vec<SmallCandidate> {
    let (w, h) = gray.dimensions();
    let rows = (1.4 * len).round() as usize;
    // (u, row) of every lit pixel.
    let mut lit: Vec<(f32, usize)> = Vec::new();
    let mut per_row = vec![0usize; rows + 1];
    for (vi, count) in per_row.iter_mut().enumerate().skip(1) {
        let mut uu = 0.5;
        while uu < len {
            let p = at(uu, vi as f32);
            if p.0 < 0.0 || p.1 < 0.0 || p.0 >= w as f32 || p.1 >= h as f32 {
                break;
            }
            let (x, y) = (p.0 as u32, p.1 as u32);
            let px = rgb.get_pixel(x, y).0;
            let sat = (px.iter().max().unwrap() - px.iter().min().unwrap()) as f32;
            if gray.get_pixel(x, y)[0] as f32 >= dark + CONTENT_STEP || sat >= CONTENT_SAT {
                lit.push((uu, vi));
                *count += 1;
            }
            uu += 1.0;
        }
    }
    let mut out = Vec::new();
    // Content starts a few rows in from the edge.
    let Some(start) = (1..=rows).find(|&r| per_row[r] >= 2) else {
        return out;
    };
    if start < 3 {
        return out;
    }
    // Its extent along the edge, in the rows nearest the edge (light from
    // outside the bezel, a cable's glare, creeps in further down the side).
    let band = (TOP_BAND * len).max(3.0);
    let mut us: Vec<f32> = lit
        .iter()
        .filter(|p| p.1 >= start && (p.1 as f32) < start as f32 + band)
        .map(|p| p.0)
        .collect();
    if us.len() < 8 {
        return out;
    }
    us.sort_by(f32::total_cmp);
    let (u0, u1) = (us[0] - 0.5, us[us.len() - 1] + 0.5);
    let cw = u1 - u0;
    if cw < 0.5 * len {
        return out;
    }
    let v0 = start as f32 - 0.5;
    let is_lit = |uu: f32, vv: f32| -> bool {
        let p = at(uu, vv);
        if p.0 < 0.0 || p.1 < 0.0 || p.0 >= w as f32 || p.1 >= h as f32 {
            return false;
        }
        let (x, y) = (p.0 as u32, p.1 as u32);
        let px = rgb.get_pixel(x, y).0;
        let sat = (px.iter().max().unwrap() - px.iter().min().unwrap()) as f32;
        gray.get_pixel(x, y)[0] as f32 >= dark + CONTENT_STEP || sat >= CONTENT_SAT
    };
    for rho in [0.75f32, 4.0 / 3.0] {
        let ch = rho * cw;
        let inside = lit
            .iter()
            .filter(|p| p.0 >= u0 && p.0 <= u1 && (p.1 as f32) >= v0 && (p.1 as f32) <= v0 + ch)
            .count() as f32
            / (cw * ch);
        // The bezel goes on around the content: little is lit just
        // outside the box's two sides across the edge.
        let (mut ring, mut n) = (0usize, 0usize);
        let mut vv = v0 + 0.5;
        while vv < v0 + ch {
            for uu in [u0 - 2.0, u0 - 1.0, u1 + 1.0, u1 + 2.0] {
                ring += is_lit(uu, vv) as usize;
                n += 1;
            }
            vv += 1.0;
        }
        let ring = ring as f32 / n.max(1) as f32;
        out.push(SmallCandidate {
            q: Quad::ordered([at(u0, v0), at(u1, v0), at(u1, v0 + ch), at(u0, v0 + ch)]),
            score: inside - ring,
            origin: Origin::Content,
        });
    }
    out
}

/// The line hypotheses in the region around `hint` (corrected full-frame
/// pixels), searched at scale `s` of the full frame, that overlap the hint;
/// in corrected full-frame pixels, best first.
fn search_region(
    frame: &RgbImage,
    lens: Option<&crate::lens::Lens>,
    hint: &Quad,
    s: f32,
    min_line: f32,
) -> Vec<SmallCandidate> {
    let (fw, fh) = (frame.width() as f32, frame.height() as f32);
    // A rectangle along the hint's sides, a little larger than the hint.
    let [tl, tr, br, bl] = hint.0;
    let along = ((tr.0 - tl.0) + (br.0 - bl.0), (tr.1 - tl.1) + (br.1 - bl.1));
    let n = (along.0 * along.0 + along.1 * along.1).sqrt().max(1e-3);
    let e1 = (along.0 / n, along.1 / n);
    let e2 = (-e1.1, e1.0);
    let c = hint.centroid();
    let proj = |p: Pt, e: Pt| (p.0 - c.0) * e.0 + (p.1 - c.1) * e.1;
    let span = |e: Pt| {
        let v = hint.0.map(|p| proj(p, e));
        let (lo, hi) = (
            v.iter().copied().fold(f32::MAX, f32::min),
            v.iter().copied().fold(f32::MIN, f32::max),
        );
        let m = (hi - lo) * ROI_MARGIN;
        (lo - m, hi + m)
    };
    let ((u0, u1), (v0, v1)) = (span(e1), span(e2));
    let (ow, oh) = (
        ((u1 - u0) * s).round() as u32,
        ((v1 - v0) * s).round() as u32,
    );
    if ow < 16 || oh < 16 {
        return Vec::new();
    }
    // Region pixel → corrected full-frame pixel.
    let back = |p: Pt| {
        let (u, v) = (u0 + (p.0 + 0.5) / s, v0 + (p.1 + 0.5) / s);
        (c.0 + e1.0 * u + e2.0 * v, c.1 + e1.1 * u + e2.1 * v)
    };
    let roi = warp_region(frame, lens, back, s, ow, oh);
    let (edgels, w, h) = edgels(&roi);
    let lines = lines(&edgels, w, h, min_line, KEEP_ROI_LINES);
    let mut counts = Counts::default();
    let hyps = line_hypotheses(&lines, w, h, fw * fh * s * s, &mut counts);
    let mut out: Vec<SmallCandidate> = distinct(hyps)
        .into_iter()
        .map(|c| SmallCandidate {
            q: Quad(c.q.0.map(back)),
            score: c.score,
            origin: Origin::Roi,
        })
        .filter(|c| share_inside(&c.q, hint) >= 0.5 && share_inside(hint, &c.q) >= 0.5)
        .collect();
    out.truncate(PER_ROI);
    out
}

/// An `ow` x `oh` px region of the corrected frame, sampled from the camera
/// frame: `to_frame` maps a region pixel to corrected full-frame pixels, `s`
/// is the region's scale against the full frame. Each output pixel
/// averages a 2x2 grid of bilinear samples (the region is about 2.4x
/// smaller than the frame, so single samples would skip thin lines); the
/// lens mapping is evaluated every 8 px and interpolated in between.
fn warp_region(
    frame: &RgbImage,
    lens: Option<&crate::lens::Lens>,
    to_frame: impl Fn(Pt) -> Pt,
    s: f32,
    ow: u32,
    oh: u32,
) -> RgbImage {
    const GRID: u32 = 8;
    let (gw, gh) = (ow.div_ceil(GRID) + 1, oh.div_ceil(GRID) + 1);
    let map = |u: f32, v: f32| {
        let c = to_frame((u, v));
        lens.map_or(c, |l| l.distort(c))
    };
    let grid: Vec<Pt> = (0..gh)
        .flat_map(|j| (0..gw).map(move |i| (i, j)))
        .map(|(i, j)| map((i * GRID) as f32, (j * GRID) as f32))
        .collect();
    let (fw, fh) = (frame.width() as usize, frame.height() as usize);
    let raw = frame.as_raw();
    let sample = |x: f32, y: f32, acc: &mut [f32; 3]| {
        let x = x.clamp(0.0, (fw - 1) as f32);
        let y = y.clamp(0.0, (fh - 1) as f32);
        let (xi, yi) = (x as usize, y as usize);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let (xj, yj) = ((xi + 1).min(fw - 1), (yi + 1).min(fh - 1));
        let (i00, i01) = (3 * (yi * fw + xi), 3 * (yi * fw + xj));
        let (i10, i11) = (3 * (yj * fw + xi), 3 * (yj * fw + xj));
        // `as f32` by table, as in `refine` (the same values, faster).
        let f = |i: usize| crate::screen::refine::U8_F32[raw[i] as usize];
        for (k, a) in acc.iter_mut().enumerate() {
            let top = f(i00 + k) * (1.0 - fx) + f(i01 + k) * fx;
            let bot = f(i10 + k) * (1.0 - fx) + f(i11 + k) * fx;
            *a += top * (1.0 - fy) + bot * fy;
        }
    };
    let quarter = 0.25 / s;
    RgbImage::from_fn(ow, oh, |u, v| {
        let (gi, gj) = (u / GRID, v / GRID);
        let (tx, ty) = (
            (u % GRID) as f32 / GRID as f32,
            (v % GRID) as f32 / GRID as f32,
        );
        let g = |i: u32, j: u32| grid[(j * gw + i) as usize];
        let (p00, p01, p10, p11) = (g(gi, gj), g(gi + 1, gj), g(gi, gj + 1), g(gi + 1, gj + 1));
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let x = lerp(lerp(p00.0, p01.0, tx), lerp(p10.0, p11.0, tx), ty);
        let y = lerp(lerp(p00.1, p01.1, tx), lerp(p10.1, p11.1, tx), ty);
        let mut acc = [0f32; 3];
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            sample(x + dx * quarter, y + dy * quarter, &mut acc);
        }
        Rgb(acc.map(|a| (a / 4.0).round() as u8))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::rig_tests::{corner_error, load_truth};
    use std::time::Instant;

    /// A panel counts as found when a candidate has all four corners this
    /// close (px, corrected frame at 2304x1296). The FRDM's candidate sits
    /// on its touch-glass rim, while the truth is the active area inside
    /// it (re-measured: the rim, a dark line and on one side a 13 px strip
    /// without pixels lie between), 19-20 px away at the two corners on the
    /// strip's side. `refine` closes that gap (`rig_tests`).
    const RECALL_PX: f32 = 22.0;
    /// The generator may take at most this share of `detect_all`'s time.
    const COST_SHARE: f64 = 0.3;

    fn frame_of(file: &str) -> RgbImage {
        image::open(format!(
            "{}/tests/fixtures/{file}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
        .to_rgb8()
    }

    fn median_ms(runs: usize, mut f: impl FnMut()) -> f64 {
        let mut v: Vec<f64> = (0..runs)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        v.sort_by(f64::total_cmp);
        v[runs / 2]
    }

    /// Both tv02 panels are among the candidates of every tv02 frame.
    #[test]
    fn candidates_hold_both_tv02_panels() {
        for t in load_truth() {
            let frame = frame_of(&t.file);
            let (small, f) = detection_copy(&frame, Some(&t.lens)).unwrap();
            let (found, counts) = small_candidates(&frame, Some(&t.lens), &small, f);
            eprintln!("{}: {counts:?}", t.file);
            assert!(found.len() <= MAX_CANDIDATES);
            assert_eq!(found.len(), counts.kept);
            for p in &t.panels {
                let (rank, best) = found
                    .iter()
                    .enumerate()
                    .min_by(|a, b| {
                        corner_error(&a.1.q, &p.corrected)
                            .total_cmp(&corner_error(&b.1.q, &p.corrected))
                    })
                    .expect("no candidates");
                let err = corner_error(&best.q, &p.corrected);
                eprintln!(
                    "  {:<8} candidate #{rank} ({:?}, score {:.2}): {err:.1} px",
                    p.name, best.origin, best.score
                );
                assert!(
                    err <= RECALL_PX,
                    "{} {}: nearest candidate {err:.1} px off",
                    t.file,
                    p.name
                );
            }
        }
    }

    /// The generator, given the 480 px copy and its edge pixels that
    /// `detect_all` makes anyway, costs a small share of `detect_all`.
    #[test]
    fn candidates_cost_little_next_to_detect_all() {
        for t in load_truth() {
            let frame = frame_of(&t.file);
            let lens = Some(&t.lens);
            let all_ms = median_ms(3, || {
                let _ = std::hint::black_box(detect_all(&frame, 0.05, lens));
            });
            let mut shared = None;
            let shared_ms = median_ms(3, || {
                let (small, f) = detection_copy(&frame, lens).unwrap();
                let e = edgels(&small);
                shared = Some((small, f, e));
            });
            let (small, f, (edgels, w, h)) = shared.unwrap();
            let own_ms = median_ms(5, || {
                std::hint::black_box(small_candidates_from(
                    &frame, lens, &small, f, &edgels, w, h,
                ));
            });
            let share = own_ms / all_ms;
            eprintln!(
                "{}: candidates {own_ms:.1} ms = {:.0} % of detect_all {all_ms:.1} ms (shared 480 px copy and edges {shared_ms:.1} ms)",
                t.file,
                100.0 * share
            );
            assert!(
                share <= COST_SHARE,
                "{}: candidates take {:.0} % of detect_all",
                t.file,
                100.0 * share
            );
        }
    }
}
