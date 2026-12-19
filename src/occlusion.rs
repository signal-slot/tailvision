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
}
