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

    /// A 9 x 8 frame (scale 1, 72 cells) whose columns hold `cols`.
    fn columns(cols: &[u8; 9]) -> Vec<u8> {
        (0..8).flat_map(|_| cols.iter().copied()).collect()
    }

    /// Mean abs. difference at `(dx, dy)` computed cell by cell.
    fn brute_sad(m: &SceneMotion, dx: i32, dy: i32) -> Option<f32> {
        let (mut sum, mut n) = (0u32, 0u32);
        for y in 0..m.gh as i32 {
            for x in 0..m.gw as i32 {
                let (cx, cy) = (x + dx, y + dy);
                if cx < 0 || cy < 0 || cx >= m.gw as i32 || cy >= m.gh as i32 {
                    continue;
                }
                let (r, c) = (
                    (y as usize) * m.gw + x as usize,
                    (cy as usize) * m.gw + cx as usize,
                );
                if m.valid[r] && m.valid[c] {
                    sum += u32::from(m.reference[r].abs_diff(m.grid[c]));
                    n += 1;
                }
            }
        }
        (n >= 64).then(|| sum as f32 / n as f32)
    }

    const REF_COLS: [u8; 9] = [100, 97, 94, 104, 100, 96, 100, 108, 108];
    // Zero shift: 45 per row, so a mean of 5.0; one cell right: 32, so 4.0.
    const EDGE_COLS: [u8; 9] = [101, 107, 92, 90, 101, 93, 98, 98, 106];
    // Zero shift 5.0, one cell right 3.875 (under 0.8 * 5.0), one left 5.25.
    const WEAK_REF: [u8; 9] = [97, 102, 104, 108, 94, 109, 101, 97, 101];
    const WEAK_COLS: [u8; 9] = [103, 100, 104, 105, 98, 97, 104, 101, 90];

    #[test]
    fn sad_matches_a_cell_by_cell_count() {
        let region = Region {
            x: 40,
            y: 20,
            w: 30,
            h: 50,
        };
        let mut m = SceneMotion::new(128, 128, Some(region)).unwrap();
        m.push(&frame(128, 128, 0, 0)).unwrap();
        m.downscale(&frame(128, 128, 6, -4));
        assert!(m.valid.iter().any(|&v| !v) && m.valid.iter().any(|&v| v));
        for (dx, dy) in [(0, 0), (3, -2), (-8, 8), (1, 7), (-5, -5), (8, 0)] {
            let want = brute_sad(&m, dx, dy);
            assert!(want.is_some());
            assert_eq!(m.sad(dx, dy), want, "({dx}, {dy})");
        }
        // Too few comparable cells: the region leaves fewer than 64.
        let all = Region {
            x: 0,
            y: 0,
            w: 128,
            h: 128,
        };
        let mut m = SceneMotion::new(128, 128, Some(all)).unwrap();
        m.push(&frame(128, 128, 0, 0)).unwrap();
        assert_eq!(m.sad(0, 0), None);
    }

    #[test]
    fn sad_needs_exactly_min_cells() {
        let mut m = SceneMotion::new(9, 8, None).unwrap();
        m.push(&columns(&REF_COLS)).unwrap();
        m.push(&columns(&EDGE_COLS)).unwrap();
        assert_eq!(m.sad(0, 0), Some(5.0));
        assert_eq!(m.sad(1, 0), Some(4.0)); // 64 cells: enough
        assert_eq!(m.sad(0, 1), None); // 63 cells: one too few
        assert_eq!(m.sad(1, 1), None);
    }

    #[test]
    fn downscale_averages_the_sampled_pixels_of_each_cell() {
        // (width, height, scale): scale 3 samples every pixel, scale 5 every
        // second one (step 2), and the last cell is partial in both.
        for (w, h, scale) in [(130usize, 100usize, 3usize), (320, 200, 5), (131, 70, 3)] {
            let luma: Vec<u8> = (0..w * h)
                .map(|i| ((i % w) * 7 + (i / w) * 13 + (i % 5) * 3) as u8)
                .collect();
            let mut m = SceneMotion::new(w, h, None).unwrap();
            assert_eq!(m.scale(), scale);
            m.downscale(&luma);
            let step = scale.div_ceil(SAMPLES_PER_AXIS);
            for gy in 0..m.gh {
                for gx in 0..m.gw {
                    let (mut sum, mut n) = (0u32, 0u32);
                    for y in (gy * scale..((gy + 1) * scale).min(h)).step_by(step) {
                        for x in (gx * scale..((gx + 1) * scale).min(w)).step_by(step) {
                            sum += u32::from(luma[y * w + x]);
                            n += 1;
                        }
                    }
                    assert_eq!(m.grid[gy * m.gw + gx], (sum / n) as u8, "cell {gx},{gy}");
                }
            }
        }
    }

    #[test]
    fn frame_between_sum_and_product_of_the_size_is_short() {
        let mut m = SceneMotion::new(16, 16, None).unwrap();
        // 100 bytes: more than 16 + 16, fewer than 16 * 16.
        assert!(m.push(&[0; 100]).is_err());
        assert!(m.push(&[0; 255]).is_err());
        assert!(m.push(&[0; 256]).is_ok());
        assert!(m.push(&[0; 300]).is_ok()); // extra bytes are ignored
    }

    #[test]
    fn ties_keep_the_smallest_shift() {
        // Vertical stripes, four cells per period, one distinct level each.
        // Frame 2 is the reference moved one cell (2 px) right. Shifts of 1,
        // 5, -3, -7 cells all match exactly, and every dy does too: the
        // closest to zero must win.
        let (w, h) = (128, 128);
        let stripes = |shift_cells: i32| -> Vec<u8> {
            let levels = [40u8, 100, 160, 220];
            let row: Vec<u8> = (0..w as i32)
                .map(|x| levels[(x / 2 - shift_cells).rem_euclid(4) as usize])
                .collect();
            (0..h).flat_map(|_| row.iter().copied()).collect()
        };
        let mut m = SceneMotion::new(w, h, None).unwrap();
        assert_eq!(m.scale(), 2);
        m.push(&stripes(0)).unwrap();
        let e = m.push(&stripes(1)).unwrap();
        assert!(e.moved, "{e:?}");
        assert_eq!((e.dx, e.dy), (2, 0));
        assert_eq!(e.confidence, 1.0);
        let s = m.summary();
        assert_eq!(
            (s.moved_frames, s.max_shift, s.first_moved),
            (1, 2, Some(1))
        );
    }

    #[test]
    fn confidence_is_one_minus_best_over_mean() {
        // Three comparable offsets: 5.0 (zero shift), 3.875 and 5.25.
        let mut m = SceneMotion::new(9, 8, None).unwrap();
        m.push(&columns(&WEAK_REF)).unwrap();
        let e = m.push(&columns(&WEAK_COLS)).unwrap();
        let mean = (5.0f32 + 3.875 + 5.25) / 3.0;
        let want = 1.0 - 3.875 / mean;
        assert!((e.confidence - want).abs() < 1e-5, "{e:?} {want}");
        // A better offset that is not sharp enough is not movement.
        assert!(!e.moved, "{e:?}");
        assert_eq!((e.dx, e.dy), (0, 0));
        assert_eq!(m.summary().moved_frames, 0);
    }

    #[test]
    fn a_shift_must_beat_four_fifths_of_the_zero_shift() {
        // 4.0 against 0.8 * 5.0: not under it, so no movement even though
        // the confidence is enough.
        let mut m = SceneMotion::new(9, 8, None).unwrap();
        m.push(&columns(&REF_COLS)).unwrap();
        let e = m.push(&columns(&EDGE_COLS)).unwrap();
        assert!(e.confidence >= MIN_CONFIDENCE, "{e:?}");
        assert!((e.confidence - 0.328_671_34).abs() < 1e-5, "{e:?}");
        assert!(!e.moved, "{e:?}");
        assert_eq!((e.dx, e.dy), (0, 0));
    }

    #[test]
    fn moved_frames_and_return_are_counted() {
        let mut m = SceneMotion::new(128, 128, None).unwrap();
        assert!(!m.summary().returned);
        m.push(&frame(128, 128, 0, 0)).unwrap();
        assert!(!m.summary().returned); // never moved
        m.push(&frame(128, 128, 0, 0)).unwrap();
        assert!(!m.summary().returned);
        assert!(m.push(&frame(128, 128, 4, 2)).unwrap().moved);
        let s = m.summary();
        assert_eq!((s.frames, s.moved_frames, s.max_shift), (3, 1, 4));
        assert!(!s.returned); // still moved at the end
        assert!(m.push(&frame(128, 128, -2, 6)).unwrap().moved);
        let s = m.summary();
        assert_eq!((s.frames, s.moved_frames, s.max_shift), (4, 2, 6));
        assert_eq!(s.first_moved, Some(2));
        assert!(!s.returned);
        assert!(!m.push(&frame(128, 128, 0, 0)).unwrap().moved);
        let s = m.summary();
        assert_eq!((s.frames, s.moved_frames), (5, 2));
        assert!(s.returned); // back at the start
    }

    #[test]
    fn describe_tells_a_persistent_move_from_a_returned_one() {
        let base = Summary {
            frames: 9,
            max_shift: 4,
            first_moved: None,
            moved_frames: 0,
            returned: false,
        };
        assert_eq!(base.describe(), "no camera or scene movement over 9 frames");
        assert_eq!(base.note(), base.describe());
        let moved = Summary {
            first_moved: Some(3),
            moved_frames: 5,
            ..base
        };
        assert_eq!(
            moved.describe(),
            "camera or scene moved at frame 3 and stayed moved at the end (5 of 9 frames moved, max 4 px)"
        );
        assert_eq!(
            moved.note(),
            "camera or scene moved at frame 3 (max shift 4 px over 9 frames)"
        );
        let back = Summary {
            returned: true,
            ..moved
        };
        assert_eq!(
            back.describe(),
            "scene shifted at frame 3 for 5 of 9 frames (max 4 px) and returned to the start position: a brief shift, not a camera move"
        );
    }
}
