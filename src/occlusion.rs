// SPDX-License-Identifier: MIT
//! Tell an object in front of the screen from a glitch on the screen.
//!
//! A hand passing in front of the LCD changes luma inside the screen region
//! and also in the area just around it; a glitch changes the screen only.
//! [`Detector::classify`] computes the mean absolute luma change between two
//! frames inside the screen and in a ring just outside it (clipped to the
//! frame) and returns both scores with a verdict. It allocates nothing.
#![allow(dead_code)]

/// Screen area in full-frame pixel coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Region {
    /// Half-open rectangle `x0..x1`, `y0..y1`.
    Rect { x0: i32, y0: i32, x1: i32, y1: i32 },
    /// Convex quad, corners in order (either winding).
    Quad([(f32, f32); 4]),
}

impl Region {
    fn bbox(&self) -> (i32, i32, i32, i32) {
        match *self {
            Region::Rect { x0, y0, x1, y1 } => (x0, y0, x1, y1),
            Region::Quad(q) => {
                let f = |g: fn(f32, f32) -> f32, i: usize, init: f32| {
                    q.iter()
                        .fold(init, |a, p| g(a, if i == 0 { p.0 } else { p.1 }))
                };
                (
                    f(f32::min, 0, f32::MAX).floor() as i32,
                    f(f32::min, 1, f32::MAX).floor() as i32,
                    f(f32::max, 0, f32::MIN).ceil() as i32,
                    f(f32::max, 1, f32::MIN).ceil() as i32,
                )
            }
        }
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        match *self {
            Region::Rect { x0, y0, x1, y1 } => x >= x0 && x < x1 && y >= y0 && y < y1,
            Region::Quad(q) => {
                // Pixel centre against all edges: same sign of cross product.
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (mut pos, mut neg) = (false, false);
                for i in 0..4 {
                    let (a, b) = (q[i], q[(i + 1) % 4]);
                    let c = (b.0 - a.0) * (py - a.1) - (b.1 - a.1) * (px - a.0);
                    pos |= c > 0.0;
                    neg |= c < 0.0;
                }
                !(pos && neg)
            }
        }
    }
}

/// What the change between two frames looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Screen and ring changed alike: probably an object in front of the screen.
    Occlusion,
    /// Only the screen changed: a screen-side event (glitch, content change).
    ScreenOnly,
    /// Both changed, the screen far more than the ring: a screen event with
    /// something moving nearby as well.
    Both,
    /// Neither changed above its threshold (a ring-only change is scene motion,
    /// not an occlusion of the screen, and is reported as `None`; see scores).
    None,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub verdict: Verdict,
    /// Mean absolute luma change (0..255) inside the screen.
    pub screen: f32,
    /// Mean absolute luma change in the ring; 0 when the ring is empty.
    pub ring: f32,
    /// Pixels in the screen / ring that were compared.
    pub screen_px: u32,
    pub ring_px: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Detector {
    /// Ring width as a fraction of the screen's width/height (default 0.06).
    pub ring_frac: f32,
    /// Mean change counted as "changed" inside the screen.
    pub screen_threshold: f32,
    /// Mean change counted as "changed" in the ring.
    pub ring_threshold: f32,
    /// Screen/ring ratio at or above which a change is `Both`, not `Occlusion`.
    pub dominance: f32,
}

impl Default for Detector {
    fn default() -> Self {
        Detector {
            ring_frac: 0.06,
            screen_threshold: 8.0,
            ring_threshold: 8.0,
            dominance: 3.0,
        }
    }
}

impl Detector {
    /// Compare `cur` with `prev` (both `stride * height` luma bytes at least).
    /// Returns `None` if the buffers are too small or the geometry is empty.
    pub fn classify(
        &self,
        cur: &[u8],
        prev: &[u8],
        width: usize,
        height: usize,
        stride: usize,
        region: &Region,
    ) -> Option<Report> {
        if width == 0 || height == 0 || stride < width {
            return None;
        }
        let need = stride * (height - 1) + width;
        if cur.len() < need || prev.len() < need {
            return None;
        }
        let (bx0, by0, bx1, by1) = region.bbox();
        let (sx0, sy0) = (bx0.max(0), by0.max(0));
        let (sx1, sy1) = (bx1.min(width as i32), by1.min(height as i32));
        if sx0 >= sx1 || sy0 >= sy1 {
            return None;
        }
        // Margin from the unclipped screen size, at least one pixel.
        let mx = (((bx1 - bx0) as f32 * self.ring_frac).round() as i32).max(1);
        let my = (((by1 - by0) as f32 * self.ring_frac).round() as i32).max(1);
        let (rx0, ry0) = ((bx0 - mx).max(0), (by0 - my).max(0));
        let (rx1, ry1) = ((bx1 + mx).min(width as i32), (by1 + my).min(height as i32));

        let (mut ssum, mut sn, mut rsum, mut rn) = (0u64, 0u32, 0u64, 0u32);
        for y in ry0..ry1 {
            let row = y as usize * stride;
            for x in rx0..rx1 {
                let i = row + x as usize;
                let d = cur[i].abs_diff(prev[i]) as u64;
                if region.contains(x, y) {
                    ssum += d;
                    sn += 1;
                } else {
                    rsum += d;
                    rn += 1;
                }
            }
        }
        if sn == 0 {
            return None;
        }
        let screen = ssum as f32 / sn as f32;
        let ring = if rn > 0 { rsum as f32 / rn as f32 } else { 0.0 };
        let s = screen >= self.screen_threshold;
        let r = ring >= self.ring_threshold && rn > 0;
        let verdict = match (s, r) {
            (true, true) if screen >= self.dominance * ring => Verdict::Both,
            (true, true) => Verdict::Occlusion,
            (true, false) => Verdict::ScreenOnly,
            _ => Verdict::None,
        };
        Some(Report {
            verdict,
            screen,
            ring,
            screen_px: sn,
            ring_px: rn,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 100;
    const H: usize = 80;

    fn frame(stride: usize, v: u8) -> Vec<u8> {
        vec![v; stride * H]
    }

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Region {
        Region::Rect { x0, y0, x1, y1 }
    }

    #[test]
    fn dark_band_over_ring_and_screen_is_occlusion() {
        let prev = frame(W, 200);
        let mut cur = prev.clone();
        // Vertical band, full height, covering ring-left and part of the screen.
        for y in 0..H {
            for x in 20..45 {
                cur[y * W + x] = 20;
            }
        }
        let r = Detector::default()
            .classify(&cur, &prev, W, H, W, &rect(30, 20, 80, 60))
            .unwrap();
        assert_eq!(r.verdict, Verdict::Occlusion, "{r:?}");
        assert!(r.screen > 8.0 && r.ring > 8.0);
    }

    #[test]
    fn screen_only_inversion() {
        let prev = frame(W, 60);
        let mut cur = prev.clone();
        for y in 20..60 {
            for x in 30..80 {
                cur[y * W + x] = 255 - 60;
            }
        }
        let r = Detector::default()
            .classify(&cur, &prev, W, H, W, &rect(30, 20, 80, 60))
            .unwrap();
        assert_eq!(r.verdict, Verdict::ScreenOnly, "{r:?}");
        assert_eq!(r.ring, 0.0);
        assert_eq!(r.screen_px, 50 * 40);
    }

    #[test]
    fn screen_event_with_weak_ring_change_is_both() {
        let prev = frame(W, 60);
        let mut cur = prev.clone();
        for y in 17..63 {
            for x in 27..83 {
                let inside = (30..80).contains(&x) && (20..60).contains(&y);
                cur[y * W + x] = if inside { 200 } else { 60 + 12 };
            }
        }
        let r = Detector::default()
            .classify(&cur, &prev, W, H, W, &rect(30, 20, 80, 60))
            .unwrap();
        assert_eq!(r.verdict, Verdict::Both, "{r:?}");
    }

    #[test]
    fn small_noise_is_none() {
        let prev = frame(W, 100);
        let mut cur = prev.clone();
        let mut s = 12345u32;
        for p in cur.iter_mut() {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            *p = (*p as i32 + ((s >> 24) % 5) as i32 - 2) as u8;
        }
        let r = Detector::default()
            .classify(&cur, &prev, W, H, W, &rect(30, 20, 80, 60))
            .unwrap();
        assert_eq!(r.verdict, Verdict::None, "{r:?}");
        assert!(r.screen < 3.0);
    }

    #[test]
    fn ring_is_clipped_at_frame_edge_and_stride_is_honoured() {
        let stride = W + 12;
        let prev = frame(stride, 50);
        let cur = frame(stride, 50);
        // Screen touches the top-left corner: no ring above or left of it.
        let d = Detector::default();
        let r = d
            .classify(&cur, &prev, W, H, stride, &rect(0, 0, 50, 40))
            .unwrap();
        // Margins: 3 px horizontally (6% of 50), 2 px vertically (6% of 40).
        assert_eq!(r.screen_px, 50 * 40);
        assert_eq!(r.ring_px, (50 + 3) * (40 + 2) - 50 * 40);
        // Padding bytes beyond `width` must not be read as pixels.
        let mut cur2 = cur.clone();
        for y in 0..H {
            for x in W..stride {
                cur2[y * stride + x] = 255;
            }
        }
        let r2 = d
            .classify(&cur2, &prev, W, H, stride, &rect(0, 0, 50, 40))
            .unwrap();
        assert_eq!(r2.verdict, Verdict::None);
        assert_eq!(r2.screen, 0.0);
        // Fully enclosing the frame: empty ring, still classified.
        let r3 = d
            .classify(&cur, &prev, W, H, stride, &rect(0, 0, W as i32, H as i32))
            .unwrap();
        assert_eq!(r3.ring_px, 0);
    }

    #[test]
    fn quad_excludes_corners_and_bad_input_is_none() {
        let prev = frame(W, 0);
        let cur = frame(W, 100);
        let quad = Region::Quad([(30.0, 20.0), (80.0, 25.0), (78.0, 60.0), (32.0, 58.0)]);
        let r = Detector::default()
            .classify(&cur, &prev, W, H, W, &quad)
            .unwrap();
        assert!(r.screen_px > 0 && r.screen_px < 50 * 40);
        assert!(r.ring_px > 0);
        assert!(
            Detector::default()
                .classify(&cur[..10], &prev, W, H, W, &quad)
                .is_none()
        );
        assert!(
            Detector::default()
                .classify(&cur, &prev, W, H, W, &rect(200, 0, 300, 10))
                .is_none()
        );
    }

    #[test]
    fn bbox_of_rect_and_quad() {
        assert_eq!(rect(3, 4, 5, 6).bbox(), (3, 4, 5, 6));
        let quad = Region::Quad([(30.5, 20.0), (80.0, 25.25), (78.0, 60.5), (32.0, 58.0)]);
        // x/y minima are floored, maxima are ceiled; x and y are not mixed up.
        assert_eq!(quad.bbox(), (30, 20, 80, 61));
    }

    /// Diamond with its corners on the middle of each side of a 20x20 box.
    fn diamond(reverse: bool) -> Region {
        let mut q = [(10.0, 0.0), (20.0, 10.0), (10.0, 20.0), (0.0, 10.0)];
        if reverse {
            q.reverse();
        }
        Region::Quad(q)
    }

    #[test]
    fn quad_contains_matches_pixel_centres_for_both_windings() {
        for reverse in [false, true] {
            let d = diamond(reverse);
            let mut count = 0;
            for y in -2..22 {
                for x in -2..22 {
                    // |dx| + |dy| <= 10 for the pixel centre; centres exactly
                    // on an edge count as inside.
                    let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let want = (cx - 10.0).abs() + (cy - 10.0).abs() <= 10.0;
                    assert_eq!(d.contains(x, y), want, "({x},{y}) reverse={reverse}");
                    count += want as u32;
                }
            }
            // Interior plus the pixels whose centre lies on an edge.
            assert_eq!(count, 220);
        }
        // A centre exactly on the edge (15.5, 5.5) is inside.
        assert!(diamond(false).contains(15, 5));
        assert!(diamond(true).contains(15, 5));
    }

    #[test]
    fn short_buffer_and_zero_height_are_rejected() {
        let stride = W + 12;
        let need = stride * (H - 1) + W;
        let full = vec![0u8; need];
        let d = Detector::default();
        let reg = rect(0, 0, 50, 40);
        assert!(d.classify(&full, &full, W, H, stride, &reg).is_some());
        let short = vec![0u8; need - 1];
        assert!(d.classify(&short, &full, W, H, stride, &reg).is_none());
        assert!(d.classify(&full, &short, W, H, stride, &reg).is_none());
        // stride == width is valid, stride < width is not.
        assert!(d.classify(&full, &full, W, H, W, &reg).is_some());
        assert!(d.classify(&full, &full, W, H, W - 1, &reg).is_none());
        assert!(d.classify(&full, &full, W, 0, stride, &reg).is_none());
        assert!(d.classify(&full, &full, 0, H, stride, &reg).is_none());
    }

    #[test]
    fn ring_margins_follow_screen_size_away_from_the_origin() {
        let prev = frame(W, 10);
        let cur = frame(W, 10);
        // 50x40 screen away from the frame edges: margins 3 and 2 px.
        let r = Detector::default()
            .classify(&cur, &prev, W, H, W, &rect(10, 10, 60, 50))
            .unwrap();
        assert_eq!(r.screen_px, 50 * 40);
        assert_eq!(r.ring_px, (50 + 6) * (40 + 4) - 50 * 40);
    }

    #[test]
    fn empty_ring_reports_zero_and_never_counts_as_changed() {
        let prev = frame(W, 0);
        let cur = frame(W, 100);
        let d = Detector {
            ring_threshold: 0.0,
            ..Detector::default()
        };
        let all = rect(0, 0, W as i32, H as i32);
        let r = d.classify(&cur, &prev, W, H, W, &all).unwrap();
        assert_eq!(r.ring_px, 0);
        assert_eq!(r.ring, 0.0);
        assert_eq!(r.verdict, Verdict::ScreenOnly, "{r:?}");
    }

    #[test]
    fn dominance_is_a_ratio_not_a_sum() {
        // Ring changes by 12, screen by 24: both changed, screen only 2x the
        // ring (dominance 3), so an occlusion. A sum (12 + 3) would say Both.
        let prev = frame(W, 100);
        let mut cur = prev.clone();
        for y in 0..H {
            for x in 0..W {
                let inside = (30..80).contains(&x) && (20..60).contains(&y);
                cur[y * W + x] = if inside { 124 } else { 112 };
            }
        }
        let reg = rect(30, 20, 80, 60);
        let r = Detector::default()
            .classify(&cur, &prev, W, H, W, &reg)
            .unwrap();
        assert_eq!((r.screen, r.ring), (24.0, 12.0));
        assert_eq!(r.verdict, Verdict::Occlusion, "{r:?}");
        // Exactly at the dominance ratio it is Both.
        let d = Detector {
            dominance: 2.0,
            ..Detector::default()
        };
        assert_eq!(
            d.classify(&cur, &prev, W, H, W, &reg).unwrap().verdict,
            Verdict::Both
        );
    }
}
