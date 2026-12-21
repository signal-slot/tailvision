// SPDX-License-Identifier: MIT
//! Detect camera or scene movement during a recording.
//!
//! If the camera or the board moves while recording, the glitch finder's
//! region no longer covers the screen and every frame looks changed. This
//! module watches the area *around* the screen region: the first frame is
//! downscaled to a small luma grid (at most 64 cells on the long side) and
//! kept as the reference. Each later frame is downscaled the same way and its
//! integer translation against the reference is found by a
//! sum-of-absolute-differences (SAD) search over +-8 grid cells. Cells that
//! touch the screen region are excluded, so a change that happens only
//! inside the region (the very thing the glitch finder looks for) reports no
//! motion.
//!
//! Shifts are reported in full-resolution pixels (`cells * scale`), so the
//! resolution is one cell: `scale` px, where `scale = ceil(long side / 64)`.
//! Convention: `cur(x, y) ~= ref(x - dx, y - dy)`, i.e. `dx > 0` means the
//! scene moved right in the image.
//!
//! Cost per frame (G = grid cells, at most 64x64 = 4096; R = 8):
//! * downscale: at most 16 sampled pixels per cell, so <= 16 * G = 65 536
//!   loads and adds (fewer on frames under 256 px, where cells are smaller);
//! * zero-shift check: <= G absolute differences; a static scene stops here
//!   (about 4 k ops);
//! * full search only when the zero shift does not match: (2R+1)^2 = 289
//!   offsets x <= G cells = about 1.2 M absolute differences worst case.
//!
//! No allocation happens per frame beyond the downscaled grid (reused).

#![allow(dead_code)]

/// Search radius in grid cells.
pub const SEARCH_RADIUS: i32 = 8;
/// Long side of the grid, in cells.
const GRID_LONG: usize = 64;
/// Most pixels sampled per axis inside one cell.
const SAMPLES_PER_AXIS: usize = 4;
/// Mean abs. difference (grey levels) under which the zero shift is accepted
/// without a search.
const STATIC_MAD: f32 = 2.0;
/// Fewest comparable cells for a shift to be trusted.
const MIN_CELLS: usize = 64;
/// Confidence at or above which a non-zero shift counts as movement.
pub const MIN_CONFIDENCE: f32 = 0.3;

/// Screen region in full-resolution pixels (the area to ignore).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

/// Motion estimate for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub frame: usize,
    /// Shift in full-resolution pixels (0 unless `moved`).
    pub dx: i32,
    pub dy: i32,
    /// 0..=1: how sharp the SAD minimum is compared with the other offsets.
    /// Low on flat scenes, where the shift cannot be told.
    pub confidence: f32,
    /// A trusted, non-zero shift against the reference.
    pub moved: bool,
}

/// Summary over all frames seen so far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    pub frames: usize,
    /// Largest `max(|dx|, |dy|)` over frames that `moved`, in pixels.
    pub max_shift: i32,
    /// Frame index of the first movement.
    pub first_moved: Option<usize>,
    /// Frames that counted as moved.
    pub moved_frames: usize,
    /// Movement was seen, but the final estimate is back at the start (not
    /// moved): a shift that came back, like a torn or shifted glitch frame,
    /// rather than a camera that stayed moved. False when nothing moved.
    pub returned: bool,
}

impl Summary {
    /// Longer text that tells a persistent move from one that returned.
    pub fn describe(&self) -> String {
        match (self.first_moved, self.returned) {
            (None, _) => self.note(),
            (Some(n), true) => format!(
                "scene shifted at frame {n} for {} of {} frames (max {} px) and returned to the start position: a brief shift, not a camera move",
                self.moved_frames, self.frames, self.max_shift
            ),
            (Some(n), false) => format!(
                "camera or scene moved at frame {n} and stayed moved at the end ({} of {} frames moved, max {} px)",
                self.moved_frames, self.frames, self.max_shift
            ),
        }
    }

    /// One line for a report.
    pub fn note(&self) -> String {
        match self.first_moved {
            Some(n) => format!(
                "camera or scene moved at frame {n} (max shift {} px over {} frames)",
                self.max_shift, self.frames
            ),
            None => format!("no camera or scene movement over {} frames", self.frames),
        }
    }
}

pub struct SceneMotion {
    width: usize,
    height: usize,
    scale: usize,
    gw: usize,
    gh: usize,
    /// Cell is outside the screen region (usable).
    valid: Vec<bool>,
    reference: Vec<u8>,
    grid: Vec<u8>,
    frames: usize,
    max_shift: i32,
    first_moved: Option<usize>,
    moved_frames: usize,
    last_moved: bool,
}

impl SceneMotion {
    /// `width` x `height` luma frames (stride == width); `region` is the
    /// screen area to ignore, if known.
    pub fn new(width: usize, height: usize, region: Option<Region>) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("empty frame size".into());
        }
        let scale = width.max(height).div_ceil(GRID_LONG);
        let gw = width.div_ceil(scale);
        let gh = height.div_ceil(scale);
        let mut valid = vec![true; gw * gh];
        if let Some(r) = region {
            // Grow by one cell so edge blur and the screen's glow are ignored.
            let x0 = r.x.saturating_sub(scale);
            let y0 = r.y.saturating_sub(scale);
            let x1 = r.x.saturating_add(r.w).saturating_add(scale);
            let y1 = r.y.saturating_add(r.h).saturating_add(scale);
            for gy in 0..gh {
                for gx in 0..gw {
                    let (cx0, cy0) = (gx * scale, gy * scale);
                    let (cx1, cy1) = (cx0 + scale, cy0 + scale);
                    if cx0 < x1 && cx1 > x0 && cy0 < y1 && cy1 > y0 {
                        valid[gy * gw + gx] = false;
                    }
                }
            }
        }
        Ok(Self {
            width,
            height,
            scale,
            gw,
            gh,
            valid,
            reference: Vec::new(),
            grid: vec![0; gw * gh],
            frames: 0,
            max_shift: 0,
            first_moved: None,
            moved_frames: 0,
            last_moved: false,
        })
    }

    /// Pixels per grid cell (the shift resolution).
    pub fn scale(&self) -> usize {
        self.scale
    }

    fn downscale(&mut self, luma: &[u8]) {
        let s = self.scale;
        let step = s.div_ceil(SAMPLES_PER_AXIS);
        for gy in 0..self.gh {
            for gx in 0..self.gw {
                let (mut sum, mut n) = (0u32, 0u32);
                let y_end = ((gy + 1) * s).min(self.height);
                let x_end = ((gx + 1) * s).min(self.width);
                let mut y = gy * s;
                while y < y_end {
                    let row = &luma[y * self.width..y * self.width + self.width];
                    let mut x = gx * s;
                    while x < x_end {
                        sum += u32::from(row[x]);
                        n += 1;
                        x += step;
                    }
                    y += step;
                }
                self.grid[gy * self.gw + gx] = (sum / n.max(1)) as u8;
            }
        }
    }

    /// Mean abs. difference at one offset, and how many cells it used.
    fn sad(&self, dx: i32, dy: i32) -> Option<f32> {
        let (gw, gh) = (self.gw as i32, self.gh as i32);
        let mut sum = 0u32;
        let mut n = 0u32;
        for y in 0..gh {
            let cy = y + dy;
            if !(0..gh).contains(&cy) {
                continue;
            }
            for x in 0..gw {
                let cx = x + dx;
                if !(0..gw).contains(&cx) {
                    continue;
                }
                let r = (y * gw + x) as usize;
                let c = (cy * gw + cx) as usize;
                if self.valid[r] && self.valid[c] {
                    sum += u32::from(self.reference[r].abs_diff(self.grid[c]));
                    n += 1;
                }
            }
        }
        (n as usize >= MIN_CELLS).then(|| sum as f32 / n as f32)
    }

    /// Feed the next frame (luma, `width * height` bytes). The first frame
    /// becomes the reference and reports no movement.
    pub fn push(&mut self, luma: &[u8]) -> Result<Estimate, String> {
        if luma.len() < self.width * self.height {
            return Err(format!(
                "frame has {} bytes, need {}",
                luma.len(),
                self.width * self.height
            ));
        }
        let frame = self.frames;
        self.frames += 1;
        self.downscale(luma);
        self.last_moved = false;
        if self.reference.is_empty() {
            self.reference = self.grid.clone();
            return Ok(Estimate {
                frame,
                dx: 0,
                dy: 0,
                confidence: 1.0,
                moved: false,
            });
        }
        let still = |confidence| Estimate {
            frame,
            dx: 0,
            dy: 0,
            confidence,
            moved: false,
        };
        let Some(sad0) = self.sad(0, 0) else {
            return Ok(still(0.0)); // region covers nearly everything
        };
        if sad0 <= STATIC_MAD {
            return Ok(still(1.0));
        }
        // Search in order of growing distance so ties keep the smaller shift.
        let r = SEARCH_RADIUS;
        let mut offsets: Vec<(i32, i32)> = (-r..=r)
            .flat_map(|y| (-r..=r).map(move |x| (x, y)))
            .collect();
        offsets.sort_by_key(|&(x, y)| x * x + y * y);
        let (mut best, mut best_sad) = ((0, 0), sad0);
        let (mut total, mut count) = (0.0f32, 0u32);
        for (dx, dy) in offsets {
            if let Some(v) = self.sad(dx, dy) {
                total += v;
                count += 1;
                if v < best_sad {
                    best_sad = v;
                    best = (dx, dy);
                }
            }
        }
        let mean = total / count.max(1) as f32;
        let confidence = if mean > 0.0 {
            (1.0 - best_sad / mean).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let moved = best != (0, 0) && confidence >= MIN_CONFIDENCE && best_sad < 0.8 * sad0;
        if !moved {
            return Ok(still(confidence));
        }
        let (dx, dy) = (best.0 * self.scale as i32, best.1 * self.scale as i32);
        self.max_shift = self.max_shift.max(dx.abs().max(dy.abs()));
        self.first_moved.get_or_insert(frame);
        self.moved_frames += 1;
        self.last_moved = true;
        Ok(Estimate {
            frame,
            dx,
            dy,
            confidence,
            moved: true,
        })
    }

    pub fn summary(&self) -> Summary {
        Summary {
            frames: self.frames,
            max_shift: self.max_shift,
            first_moved: self.first_moved,
            moved_frames: self.moved_frames,
            returned: self.first_moved.is_some() && !self.last_moved,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(x: i32, y: i32) -> f32 {
        let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA6B);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 13;
        (h & 0xFFFF) as f32 / 65535.0
    }

    /// Smooth value noise on a 6 px lattice, plus fine pixel noise.
    fn tex(x: i32, y: i32) -> u8 {
        let l = 6;
        let (gx, gy) = (x.div_euclid(l), y.div_euclid(l));
        let (fx, fy) = (
            x.rem_euclid(l) as f32 / l as f32,
            y.rem_euclid(l) as f32 / l as f32,
        );
        let a = hash(gx, gy) * (1.0 - fx) + hash(gx + 1, gy) * fx;
        let b = hash(gx, gy + 1) * (1.0 - fx) + hash(gx + 1, gy + 1) * fx;
        let v = a * (1.0 - fy) + b * fy;
        (30.0 + 190.0 * v + 6.0 * hash(x * 7 + 1, y * 5 + 3)) as u8
    }

    fn frame(w: usize, h: usize, sx: i32, sy: i32) -> Vec<u8> {
        let mut f = Vec::with_capacity(w * h);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                f.push(tex(x - sx, y - sy));
            }
        }
        f
    }

    #[test]
    fn zero_shift_is_zero() {
        let mut m = SceneMotion::new(128, 128, None).unwrap();
        for _ in 0..4 {
            let e = m.push(&frame(128, 128, 0, 0)).unwrap();
            assert!(!e.moved);
            assert_eq!((e.dx, e.dy), (0, 0));
        }
        let s = m.summary();
        assert_eq!((s.max_shift, s.first_moved), (0, None));
        assert!(s.note().contains("no camera"));
    }

    #[test]
    fn three_px_shift_at_full_resolution() {
        // 192 px wide: scale 3, so 3 px is exactly one cell.
        let mut m = SceneMotion::new(192, 192, None).unwrap();
        assert_eq!(m.scale(), 3);
        m.push(&frame(192, 192, 0, 0)).unwrap();
        m.push(&frame(192, 192, 0, 0)).unwrap();
        let e = m.push(&frame(192, 192, 3, -3)).unwrap();
        assert!(e.moved, "{e:?}");
        assert_eq!((e.dx, e.dy), (3, -3));
        assert!(e.confidence >= MIN_CONFIDENCE);
        let s = m.summary();
        assert_eq!((s.first_moved, s.max_shift), (Some(2), 3));
        assert!(s.note().contains("frame 2"));
    }

    #[test]
    fn three_px_shift_between_cells_is_still_detected() {
        // 128 px wide: scale 2, 3 px falls between cells.
        let mut m = SceneMotion::new(128, 128, None).unwrap();
        m.push(&frame(128, 128, 0, 0)).unwrap();
        let e = m.push(&frame(128, 128, 3, 0)).unwrap();
        assert!(e.moved, "{e:?}");
        assert!((2..=4).contains(&e.dx) && e.dy == 0, "{e:?}");
    }

    #[test]
    fn change_inside_region_is_not_motion() {
        let region = Region {
            x: 40,
            y: 40,
            w: 48,
            h: 48,
        };
        let mut m = SceneMotion::new(128, 128, Some(region)).unwrap();
        m.push(&frame(128, 128, 0, 0)).unwrap();
        let mut f = frame(128, 128, 0, 0);
        for y in region.y..region.y + region.h {
            for x in region.x..region.x + region.w {
                f[y * 128 + x] =
                    (255 - f[y * 128 + x]).wrapping_add(hash(x as i32, y as i32) as u8);
            }
        }
        let e = m.push(&f).unwrap();
        assert!(!e.moved, "{e:?}");
        assert_eq!((e.dx, e.dy), (0, 0));
        assert_eq!(m.summary().first_moved, None);
    }

    #[test]
    fn shift_is_found_with_a_region_set() {
        let region = Region {
            x: 40,
            y: 40,
            w: 48,
            h: 48,
        };
        let mut m = SceneMotion::new(128, 128, Some(region)).unwrap();
        m.push(&frame(128, 128, 0, 0)).unwrap();
        let e = m.push(&frame(128, 128, -4, 2)).unwrap();
        assert_eq!((e.dx, e.dy), (-4, 2), "{e:?}");
    }

    #[test]
    fn flat_scene_gives_low_confidence_not_motion() {
        let mut m = SceneMotion::new(128, 128, None).unwrap();
        m.push(&vec![100; 128 * 128]).unwrap();
        let e = m.push(&vec![140; 128 * 128]).unwrap();
        assert!(!e.moved, "{e:?}");
    }

    #[test]
    fn short_frame_is_an_error() {
        let mut m = SceneMotion::new(64, 64, None).unwrap();
        assert!(m.push(&[0; 10]).is_err());
    }

    #[test]
    fn cost_is_bounded() {
        // Grid never exceeds 64 cells on the long side, whatever the frame.
        for (w, h) in [(64, 64), (640, 480), (1920, 1080), (4608, 2592)] {
            let m = SceneMotion::new(w, h, None).unwrap();
            assert!(m.gw <= GRID_LONG && m.gh <= GRID_LONG);
            // Sampled pixels per cell per axis never exceed the cap.
            let step = m.scale.div_ceil(SAMPLES_PER_AXIS);
            assert!(m.scale.div_ceil(step) <= SAMPLES_PER_AXIS);
        }
        // Worst-case search: 289 offsets x <= 4096 cells ~ 1.2 M differences.
        let offsets = (2 * SEARCH_RADIUS + 1).pow(2) as usize;
        assert!(offsets * GRID_LONG * GRID_LONG < 1_300_000);
    }
}
