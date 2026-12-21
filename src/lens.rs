//! Barrel distortion of wide-angle camera modules, undone so that the rest of
//! the pipeline sees straight screen edges.
//!
//! One-parameter division model around the sensor centre: a point at radius
//! ρd from the optical centre of the camera image (in units of the focal
//! length) belongs at ρu = ρd / (1 + λ ρd²) in a distortion-free image; λ < 0
//! is barrel. The corrected frame has the camera frame's size and keeps the
//! midpoints of its left and right edges, so it shows the same width of the
//! scene; the corners, which barrel distortion squeezes in, are cropped.
//!
//! λ starts as an estimate from the datasheet and is measured on the rig by
//! `measure`: the LCD's edges are straight, so the λ that straightens them is
//! the lens's (the plumb-line method). No dimensions of the screen are needed.

use anyhow::{Result, bail};
use image::{GrayImage, Rgb, RgbImage, imageops};
use imageproc::edges::canny;
use imageproc::filter::gaussian_blur_f32;
use imageproc::geometric_transformations::{Border, Interpolation, warp_with};

use crate::libcamera::ScalerCrop;
use crate::screen::Pt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    pub name: &'static str,
    /// The sensor's pixel array, the coordinate system of `ScalerCrop`.
    sensor: (u32, u32),
    /// Focal length in sensor pixels.
    focal_px: f32,
    pub lambda: f32,
}

/// Camera Module 3 Wide: 2.75 mm lens on the IMX708 (4608 × 2592 at 1.4 µm).
/// Raspberry Pi publishes no distortion data; the default λ is fitted to the
/// datasheet's 102° horizontal field of view, which a 2.75 mm pinhole would
/// only reach at 99°. calibrate_camera measures the real one.
pub const IMX708_WIDE: Profile = Profile {
    name: "Camera Module 3 Wide",
    sensor: (4608, 2592),
    focal_px: 2.75 / 0.0014,
    lambda: -0.0365,
};

/// The profile for a camera named by `libcamera::CameraInfo::model`, if it
/// has a lens that needs correcting.
pub fn for_model(model: &str) -> Option<Profile> {
    model
        .to_ascii_lowercase()
        .contains("imx708_wide")
        .then_some(IMX708_WIDE)
}

impl Profile {
    pub fn with_lambda(self, lambda: f32) -> Self {
        Self { lambda, ..self }
    }

    /// The mapping for one frame: `crop` is the part of the sensor it shows,
    /// as libcamera reported it. Without one the frame is taken to show the
    /// whole sensor, scaled to fit (a different aspect crops the other axis).
    pub fn at(&self, width: u32, height: u32, crop: Option<ScalerCrop>) -> Lens {
        // A frame of no size or a crop of no area has no scale; treat the
        // former as one pixel and the latter as no crop.
        let (w, h) = (width.max(1) as f32, height.max(1) as f32);
        let crop = crop.filter(|c| c.width > 0 && c.height > 0);
        let (sw, sh) = (self.sensor.0 as f32, self.sensor.1 as f32);
        match crop {
            Some(c) => {
                let sx = w / c.width as f32;
                let sy = h / c.height as f32;
                Lens::new(
                    (sw / 2.0 - c.x as f32) * sx,
                    (sh / 2.0 - c.y as f32) * sy,
                    self.focal_px * sx,
                    self.lambda,
                )
            }
            None => {
                let s = (w / sw).max(h / sh);
                Lens::new(w / 2.0, h / 2.0, self.focal_px * s, self.lambda)
            }
        }
    }
}

/// A profile applied to one frame: converts between camera pixels and
/// pixels of the corrected frame.
#[derive(Debug, Clone, Copy)]
pub struct Lens {
    /// Optical centre in camera pixels.
    cx: f32,
    cy: f32,
    /// Focal length in camera pixels.
    f: f32,
    /// Focal length in corrected pixels.
    f_out: f32,
    lambda: f32,
}

impl Lens {
    fn new(cx: f32, cy: f32, f: f32, lambda: f32) -> Self {
        // Keep the left edge midpoint where it is. A λ that is not finite, or
        // under which the edge midpoint would not map to a positive radius
        // (f_out <= 0 divides by zero or mirrors the image), is no
        // correction at all.
        let edge = cx / f;
        let f_out = f * (1.0 + lambda * edge * edge);
        let (lambda, f_out) = if lambda.is_finite() && f_out.is_finite() && f_out > 0.0 {
            (lambda, f_out)
        } else {
            (0.0, f)
        };
        Self {
            cx,
            cy,
            f,
            f_out,
            lambda,
        }
    }

    pub fn with_lambda(&self, lambda: f32) -> Self {
        Self::new(self.cx, self.cy, self.f, lambda)
    }

    /// The same lens for the frame resized by `k`.
    pub fn scaled(&self, k: f32) -> Self {
        // A zero, negative or non-finite factor has no image; keep the lens.
        if !(k.is_finite() && k > 0.0) {
            return *self;
        }
        Self::new(self.cx * k, self.cy * k, self.f * k, self.lambda)
    }

    /// Camera pixel → corrected pixel.
    pub fn undistort(&self, p: Pt) -> Pt {
        let (x, y) = ((p.0 - self.cx) / self.f, (p.1 - self.cy) / self.f);
        // Far outside the frame 1 + λρ² can reach zero; keep it positive.
        let s = self.f_out / (1.0 + self.lambda * (x * x + y * y)).max(1e-3);
        (self.cx + x * s, self.cy + y * s)
    }

    /// Corrected pixel → camera pixel.
    pub fn distort(&self, p: Pt) -> Pt {
        let (x, y) = ((p.0 - self.cx) / self.f_out, (p.1 - self.cy) / self.f_out);
        // ρd from λ ρu ρd² − ρd + ρu = 0, in the form that stays finite at λ = 0.
        let disc = (1.0 - 4.0 * self.lambda * (x * x + y * y)).max(0.0);
        let s = 2.0 * self.f / (1.0 + disc.sqrt());
        (self.cx + x * s, self.cy + y * s)
    }

    /// The frame (which this lens was made for) with the distortion removed.
    pub fn undistort_image(&self, frame: &RgbImage) -> RgbImage {
        warp_with(
            frame,
            |x, y| self.distort((x, y)),
            Interpolation::Bilinear,
            Border::Constant(Rgb([0, 0, 0])),
        )
    }
}

/// What `measure` found.
#[derive(Debug, Clone, Copy)]
pub struct Measurement {
    pub lambda: f32,
    /// RMS distance of the screen's edge points from straight lines, in
    /// camera pixels: with the measured λ, with the λ it started from, and
    /// with no correction at all.
    pub rms_px: f32,
    pub rms_px_before: f32,
    pub rms_px_uncorrected: f32,
    pub points: usize,
}

impl std::fmt::Display for Measurement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "λ {:.4}: screen edges straight to {:.2} px RMS ({:.2} px before, {:.2} px uncorrected; {} edge points)",
            self.lambda, self.rms_px, self.rms_px_before, self.rms_px_uncorrected, self.points
        )
    }
}

/// Measures λ from the screen in `frame`: finds the LCD with `lens`, gathers
/// the edge pixels along its four sides and picks the λ under which they lie
/// on straight lines. Two rounds, the second starting from the first's λ,
/// so the edge points are gathered close to where they really are.
pub fn measure(frame: &RgbImage, lens: &Lens) -> Result<Measurement> {
    // A frame with no contrast has no screen in it; screen detection is not
    // meant for one (it panics on a flat image).
    let (lo, hi) = frame
        .pixels()
        .flat_map(|p| p.0)
        .fold((255u8, 0u8), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if frame.width() < 2 || frame.height() < 2 || hi.saturating_sub(lo) < 8 {
        bail!("the frame is blank or too small to contain the screen");
    }
    let first = measure_once(frame, lens)?;
    let second = measure_once(frame, &lens.with_lambda(first.lambda))?;
    Ok(Measurement {
        rms_px_before: first.rms_px_before,
        ..second
    })
}

/// Longest side of the image the edge points are taken from.
const MEASURE_SIZE: u32 = 1024;
/// Fewest edge points for a side to count, and fewest sides.
const MIN_POINTS: usize = 30;
const MIN_SIDES: usize = 3;

fn measure_once(frame: &RgbImage, lens: &Lens) -> Result<Measurement> {
    let quad = crate::screen::detect(frame, 0.05, Some(lens))?;
    let k = downscale_factor(frame.width().max(frame.height()));
    let small = if k < 1.0 {
        imageops::resize(
            frame,
            (frame.width() as f32 * k).round().max(1.0) as u32,
            (frame.height() as f32 * k).round().max(1.0) as u32,
            imageops::FilterType::Triangle,
        )
    } else {
        frame.clone()
    };
    let ls = lens.scaled(k);
    let corners = quad.0.map(|p| (p.0 * k, p.1 * k));

    let gray = gaussian_blur_f32(&imageops::grayscale(&small), 1.2);
    let hi = (1.33 * median(&gray)).clamp(25.0, 90.0);
    let edges = canny(&gray, hi * 0.4, hi);
    let band = (0.012 * small.width().max(small.height()) as f32).max(4.0);

    // Edge pixels near each side, in normalised camera coordinates (centre
    // at the optical axis, unit = focal length), away from the corners.
    let mut sides: [Vec<Pt>; 4] = Default::default();
    for (x, y, p) in edges.enumerate_pixels() {
        if p[0] == 0 {
            continue;
        }
        let u = ls.undistort((x as f32, y as f32));
        if let Some(i) = assign_side(u, &corners, band) {
            sides[i].push(((x as f32 - ls.cx) / ls.f, (y as f32 - ls.cy) / ls.f));
        }
    }

    // Drop what is not the edge itself (UI next to it, the bezel's outer
    // edge): points far from the side's line under the starting λ.
    let sides: Vec<Vec<Pt>> = sides
        .into_iter()
        .map(|pts| trim_outliers(pts, lens.lambda, 1.0 / ls.f))
        .filter(|pts| pts.len() >= MIN_POINTS)
        .collect();
    if sides.len() < MIN_SIDES {
        bail!(
            "found clear edge points on only {} of the screen's sides; show something bright on the device and keep the whole screen in view",
            sides.len()
        );
    }
    let reach = sides
        .iter()
        .flatten()
        .map(|p| (p.0 * p.0 + p.1 * p.1).sqrt())
        .fold(0.0, f32::max);
    if reach < 0.6 {
        bail!(
            "the screen is too small in the frame to measure the lens; move the camera closer so the screen nearly fills the frame"
        );
    }

    let cost = |l: f32| straightness(&sides, l);
    let lambda = search_lambda(cost, lens.lambda);
    // Normalised distances back to (full-size) camera pixels.
    let px = lens.f;
    Ok(Measurement {
        lambda,
        rms_px: cost(lambda) * px,
        rms_px_before: cost(lens.lambda) * px,
        rms_px_uncorrected: cost(0.0) * px,
        points: sides.iter().map(Vec::len).sum(),
    })
}

/// Factor that shrinks a frame whose longest side is `longest` pixels to at
/// most `MEASURE_SIZE`; 1 for a frame that is already small enough.
fn downscale_factor(longest: u32) -> f32 {
    (MEASURE_SIZE as f32 / longest as f32).min(1.0)
}

/// The side of the quad `corners` (index of its first corner) that the
/// undistorted edge pixel `u` belongs to: within `band` of the side's line,
/// in the middle 84 % of its length (corners excluded), and the nearest such
/// side. `None` if no side qualifies.
fn assign_side(u: Pt, corners: &[Pt; 4], band: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = dx * dx + dy * dy;
        if len2 < 1.0 {
            continue;
        }
        let t = ((u.0 - a.0) * dx + (u.1 - a.1) * dy) / len2;
        if !(0.08..=0.92).contains(&t) {
            continue;
        }
        let d = ((u.0 - a.0) * dy - (u.1 - a.1) * dx).abs() / len2.sqrt();
        if d < band && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// Lower end of the λ grid and its step.
const LAMBDA_LO: f32 = -0.30;
const LAMBDA_STEP: f32 = 0.005;
/// Points on the grid, from `LAMBDA_LO` up to 0.10, both ends included. A
/// fixed count, so that the grid loop ends whatever its arithmetic does;
/// stepping by `LAMBDA_STEP` in f32 from `LAMBDA_LO` reaches 0.10 (within
/// 1e-6) at the last of them.
const LAMBDA_GRID_POINTS: usize = 81;

/// The λ that minimises `cost`: the best of `start` and a grid over
/// -0.30..=0.10, refined by golden-section search within one grid step
/// either side of it.
fn search_lambda(cost: impl Fn(f32) -> f32, start: f32) -> f32 {
    let mut best = start;
    let mut best_cost = cost(best);
    let mut l = LAMBDA_LO;
    for _ in 0..LAMBDA_GRID_POINTS {
        let c = cost(l);
        if c < best_cost {
            (best, best_cost) = (l, c);
        }
        l += LAMBDA_STEP;
    }
    let (mut lo, mut hi) = (best - LAMBDA_STEP, best + LAMBDA_STEP);
    let g = 0.618_034f32;
    for _ in 0..24 {
        let (a, b) = (hi - g * (hi - lo), lo + g * (hi - lo));
        if cost(a) < cost(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    (lo + hi) / 2.0
}

/// Undistorts normalised camera coordinates with `lambda` (unit focal length).
fn undistort_normalised(p: Pt, lambda: f32) -> Pt {
    let s = 1.0 / (1.0 + lambda * (p.0 * p.0 + p.1 * p.1));
    (p.0 * s, p.1 * s)
}

/// Sum of squared distances from the best-fit line (total least squares),
/// and the residual of each point.
fn line_fit(pts: &[Pt]) -> (f32, Vec<f32>) {
    let n = pts.len() as f32;
    let (mx, my) = pts
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p.0 / n, y + p.1 / n));
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in pts {
        let (dx, dy) = (p.0 - mx, p.1 - my);
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
    }
    // Direction of the line: the major axis of the scatter.
    let theta = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let (nx, ny) = (-theta.sin(), theta.cos());
    let res: Vec<f32> = pts
        .iter()
        .map(|p| (p.0 - mx) * nx + (p.1 - my) * ny)
        .collect();
    (res.iter().map(|r| r * r).sum(), res)
}

fn trim_outliers(pts: Vec<Pt>, lambda: f32, min_spread: f32) -> Vec<Pt> {
    if pts.len() < MIN_POINTS {
        return pts;
    }
    let u: Vec<Pt> = pts
        .iter()
        .map(|p| undistort_normalised(*p, lambda))
        .collect();
    let (_, res) = line_fit(&u);
    let mut abs: Vec<f32> = res.iter().map(|r| r.abs()).collect();
    abs.sort_by(f32::total_cmp);
    let limit = (3.0 * abs[abs.len() / 2]).max(min_spread);
    pts.into_iter()
        .zip(res)
        .filter(|(_, r)| r.abs() <= limit)
        .map(|(p, _)| p)
        .collect()
}

/// RMS distance from straight lines of all sides' points under `lambda`.
fn straightness(sides: &[Vec<Pt>], lambda: f32) -> f32 {
    let (mut sum, mut n) = (0.0, 0usize);
    for pts in sides {
        let u: Vec<Pt> = pts
            .iter()
            .map(|p| undistort_normalised(*p, lambda))
            .collect();
        sum += line_fit(&u).0;
        n += pts.len();
    }
    (sum / n.max(1) as f32).sqrt()
}

fn median(img: &GrayImage) -> f32 {
    let mut hist = [0u32; 256];
    for p in img.pixels() {
        hist[p[0] as usize] += 1;
    }
    let half = img.width() * img.height() / 2;
    let mut acc = 0;
    for (v, c) in hist.iter().enumerate() {
        acc += c;
        if acc > half {
            return v as f32;
        }
    }
    255.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Pt, b: Pt, tol: f32) -> bool {
        (a.0 - b.0).abs() < tol && (a.1 - b.1).abs() < tol
    }

    #[test]
    fn model_names() {
        assert!(for_model("0 : imx708_wide [4608x2592 10-bit RGGB] (/base/...)").is_some());
        assert!(for_model("0 : imx708_wide_noir [4608x2592 10-bit RGGB]").is_some());
        assert!(for_model("0 : imx708 [4608x2592 10-bit RGGB]").is_none());
        assert!(for_model("0 : imx219 [3280x2464 ...]").is_none());
    }

    #[test]
    fn round_trip_and_fixed_points() {
        for (w, h) in [(4608, 2592), (2304, 1296), (1600, 1200)] {
            let lens = IMX708_WIDE.at(w, h, None);
            let (w, h) = (w as f32, h as f32);
            assert!(close(
                lens.undistort((w / 2.0, h / 2.0)),
                (w / 2.0, h / 2.0),
                1e-3
            ));
            // The left and right edge midpoints stay put.
            assert!(close(lens.undistort((0.0, h / 2.0)), (0.0, h / 2.0), 0.05));
            assert!(close(lens.undistort((w, h / 2.0)), (w, h / 2.0), 0.05));
            for p in [(0.0, 0.0), (w * 0.3, h * 0.9), (w, h), (w * 0.7, h * 0.2)] {
                assert!(close(lens.undistort(lens.distort(p)), p, 0.05), "{p:?}");
                assert!(close(lens.distort(lens.undistort(p)), p, 0.05), "{p:?}");
            }
            // Barrel: the corrected frame's corners lie inside the camera's.
            let c = lens.distort((0.0, 0.0));
            assert!(c.0 > 0.0 && c.1 > 0.0, "{c:?}");
        }
    }

    #[test]
    fn wide_profile_matches_the_datasheet_field_of_view() {
        let lens = IMX708_WIDE.at(4608, 2592, None);
        // Undistorted radius of the edge midpoint, in focal lengths.
        let (x, _) = lens.undistort((4608.0, 1296.0));
        let rho = (x - 2304.0) / lens.f_out;
        let hfov = 2.0 * rho.atan().to_degrees();
        assert!((hfov - 102.0).abs() < 0.5, "{hfov}");
    }

    #[test]
    fn a_cropped_mode_bends_less_than_the_full_sensor() {
        // 1536x864 on the IMX708 is the middle 3072x1728 of the sensor.
        let crop = ScalerCrop {
            x: 768,
            y: 432,
            width: 3072,
            height: 1728,
        };
        let cropped = IMX708_WIDE.at(1536, 864, Some(crop));
        let full = IMX708_WIDE.at(1536, 864, None);
        assert!((cropped.f / full.f - 1.5).abs() < 1e-3);
        // The same sensor pixel comes out the same through either frame.
        let sensor_px = (3500.0f32, 2000.0f32);
        let in_full = (sensor_px.0 / 3.0, sensor_px.1 / 3.0);
        let in_crop = ((sensor_px.0 - 768.0) / 2.0, (sensor_px.1 - 432.0) / 2.0);
        let (a, b) = (full.undistort(in_full), cropped.undistort(in_crop));
        // Both corrections move the point toward the centre by the same angle.
        let ang = |l: &Lens, p: Pt| ((p.0 - l.cx) / l.f_out).atan();
        assert!((ang(&full, a) - ang(&cropped, b)).abs() < 1e-4);
        // Full-sensor crop is the same as no crop.
        let whole = ScalerCrop {
            x: 0,
            y: 0,
            width: 4608,
            height: 2592,
        };
        let w = IMX708_WIDE.at(2304, 1296, Some(whole));
        let n = IMX708_WIDE.at(2304, 1296, None);
        assert!(close(
            w.undistort((10.0, 20.0)),
            n.undistort((10.0, 20.0)),
            1e-3
        ));
    }

    #[test]
    fn zero_lambda_is_identity() {
        let lens = IMX708_WIDE.with_lambda(0.0).at(1000, 600, None);
        for p in [(0.0, 0.0), (123.0, 456.0), (1000.0, 600.0)] {
            assert!(close(lens.undistort(p), p, 1e-3));
            assert!(close(lens.distort(p), p, 1e-3));
        }
    }

    #[test]
    fn bad_lambda_gives_a_finite_identity_lens() {
        for l in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -100.0, -1.0] {
            let lens = IMX708_WIDE.with_lambda(l).at(1600, 900, None);
            assert!(finite(&lens), "{l}: {lens:?}");
            let p = (123.0, 456.0);
            assert!(close(lens.undistort(p), p, 1e-2), "{l}");
            assert!(close(lens.distort(p), p, 1e-2), "{l}");
            let w = lens.with_lambda(l);
            assert!(finite(&w), "{l}");
        }
    }

    #[test]
    fn scaled_by_a_bad_factor_keeps_the_lens() {
        let lens = IMX708_WIDE.at(1600, 900, None);
        for k in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let s = lens.scaled(k);
            assert!(finite(&s), "{k}");
            assert_eq!((s.cx, s.f), (lens.cx, lens.f), "{k}");
        }
    }

    #[test]
    fn undistort_stays_finite_where_the_denominator_vanishes() {
        let lens = IMX708_WIDE.at(1600, 900, None);
        // 1 + λρ² turns negative beyond ρ² = -1/λ; the point must not flip sides.
        let r = 1.2 * lens.f * (-1.0 / lens.lambda).sqrt();
        let u = lens.undistort((lens.cx + r, lens.cy));
        assert!(u.0.is_finite() && u.1.is_finite() && u.0 > lens.cx);
    }

    #[test]
    fn line_fit_is_zero_on_a_line() {
        let pts: Vec<Pt> = (0..20).map(|i| (i as f32, 2.0 * i as f32 + 1.0)).collect();
        assert!(line_fit(&pts).0 < 1e-6);
    }

    fn finite(l: &Lens) -> bool {
        [l.cx, l.cy, l.f, l.f_out, l.lambda]
            .iter()
            .all(|v| v.is_finite())
            && l.f > 0.0
    }

    #[test]
    fn model_names_edge_cases() {
        assert!(for_model("").is_none());
        assert!(for_model("unknown").is_none());
        assert!(for_model("IMX708_WIDE").is_some());
        assert!(for_model("Imx708_Wide_Noir").is_some());
        assert!(for_model("imx708wide").is_none());
    }

    #[test]
    fn degenerate_crops_and_sizes_stay_finite() {
        let zero_w = ScalerCrop {
            x: 0,
            y: 0,
            width: 0,
            height: 100,
        };
        let zero_h = ScalerCrop {
            x: 0,
            y: 0,
            width: 100,
            height: 0,
        };
        let zero = ScalerCrop {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        let outside = ScalerCrop {
            x: 99999,
            y: 99999,
            width: 10,
            height: 10,
        };
        for crop in [Some(zero_w), Some(zero_h), Some(zero), Some(outside), None] {
            for (w, h) in [(0, 0), (1, 1), (3, 7), (1, 1000), (1000, 1)] {
                let lens = IMX708_WIDE.at(w, h, crop);
                assert!(finite(&lens), "{crop:?} {w}x{h}: {lens:?}");
                let p = lens.undistort((0.5, 0.5));
                let q = lens.distort((0.5, 0.5));
                assert!(p.0.is_finite() && p.1.is_finite());
                assert!(q.0.is_finite() && q.1.is_finite());
            }
        }
    }

    #[test]
    fn round_trip_far_off_centre_on_the_wide_profile() {
        let (w, h) = (4608.0f32, 2592.0f32);
        let lens = IMX708_WIDE.at(4608, 2592, None);
        for p in [
            (0.0, 0.0),
            (w, 0.0),
            (0.0, h),
            (w, h),
            (-w * 0.2, -h * 0.2),
            (w * 1.2, h * 1.2),
        ] {
            let u = lens.undistort(p);
            assert!(u.0.is_finite() && u.1.is_finite(), "{p:?}");
            assert!(close(lens.distort(u), p, 0.5), "{p:?}");
            assert!(close(lens.undistort(lens.distort(p)), p, 0.5), "{p:?}");
        }
    }

    #[test]
    fn scaled_keeps_the_centre_consistent() {
        let lens = IMX708_WIDE.at(1600, 900, None);
        for k in [0.25, 0.5, 2.0] {
            let s = lens.scaled(k);
            assert!((s.cx - lens.cx * k).abs() < 1e-3);
            assert!((s.cy - lens.cy * k).abs() < 1e-3);
            let c = (lens.cx * k, lens.cy * k);
            assert!(close(s.undistort(c), c, 1e-3));
            // A point maps to the scaled image of its own mapping.
            let p = (200.0, 100.0);
            let a = lens.undistort(p);
            let b = s.undistort((p.0 * k, p.1 * k));
            assert!(close(b, (a.0 * k, a.1 * k), 0.05 * k.max(1.0)), "{k}");
        }
        assert!(close(
            lens.scaled(1.0).undistort((10.0, 20.0)),
            lens.undistort((10.0, 20.0)),
            1e-3
        ));
    }

    #[test]
    fn undistort_image_keeps_the_size() {
        for (w, h) in [(1, 1), (2, 3), (5, 5)] {
            let img = RgbImage::from_pixel(w, h, Rgb([10, 20, 30]));
            let lens = IMX708_WIDE.at(w, h, None);
            let out = lens.undistort_image(&img);
            assert_eq!(out.dimensions(), (w, h));
        }
    }

    #[test]
    fn line_fit_degenerate_inputs() {
        for pts in [
            vec![],
            vec![(3.0, 4.0)],
            vec![(1.0, 1.0); 10],
            vec![(0.0, 0.0), (1.0, 1.0)],
        ] {
            let (sum, res) = line_fit(&pts);
            assert!(sum.is_finite() && sum < 1e-6, "{pts:?}: {sum}");
            assert_eq!(res.len(), pts.len());
            assert!(res.iter().all(|r| r.is_finite()));
        }
    }

    #[test]
    fn trim_outliers_short_inputs_pass_through() {
        assert!(trim_outliers(vec![], -0.03, 0.01).is_empty());
        let few: Vec<Pt> = (0..MIN_POINTS - 1).map(|i| (i as f32, 0.0)).collect();
        assert_eq!(trim_outliers(few.clone(), -0.03, 0.01), few);
        // Enough points: an outlier is dropped, the line is kept.
        let mut pts: Vec<Pt> = (0..200).map(|i| (i as f32 * 0.005, 0.1)).collect();
        pts.push((0.5, 0.4));
        let kept = trim_outliers(pts, 0.0, 0.01);
        assert_eq!(kept.len(), 200);
        // Identical points do not break it either.
        let same = vec![(0.2, 0.2); MIN_POINTS + 5];
        assert_eq!(trim_outliers(same.clone(), -0.03, 0.01), same);
    }

    #[test]
    fn straightness_of_nothing_is_zero() {
        assert_eq!(straightness(&[], 0.0), 0.0);
        assert_eq!(straightness(&[vec![]], -0.03), 0.0);
    }

    #[test]
    fn median_of_uniform_and_tiny_images() {
        assert_eq!(
            median(&GrayImage::from_pixel(8, 8, image::Luma([77]))),
            77.0
        );
        assert_eq!(
            median(&GrayImage::from_pixel(1, 1, image::Luma([200]))),
            200.0
        );
        assert_eq!(median(&GrayImage::from_pixel(1, 1, image::Luma([0]))), 0.0);
        // An empty image falls back to white rather than panicking.
        assert_eq!(median(&GrayImage::new(0, 0)), 255.0);
    }

    #[test]
    fn measure_on_a_blank_image_is_an_error() {
        for (w, h) in [(640, 480), (1, 1)] {
            let img = RgbImage::from_pixel(w, h, Rgb([128, 128, 128]));
            let lens = IMX708_WIDE.at(w, h, None);
            assert!(measure(&img, &lens).is_err(), "{w}x{h}");
        }
    }

    /// The λ values the tailvision-02 rig runs under: the profile's default,
    /// a stronger barrel from a fit, and no correction at all.
    fn tv02_lambdas() -> [f32; 3] {
        [IMX708_WIDE.lambda, -0.06, 0.0]
    }

    /// (a) `distort(undistort(p))` and `undistort(distort(q))` return p/q to
    /// within 0.01 px on a grid covering the whole 2304x1296 frame, the
    /// corners included.
    #[test]
    fn round_trip_grid_over_the_tv02_frame() {
        for lambda in tv02_lambdas() {
            let lens = IMX708_WIDE.with_lambda(lambda).at(2304, 1296, None);
            let (w, h) = (2304.0f32, 1296.0f32);
            for i in 0..=32 {
                for j in 0..=18 {
                    let p = (w * i as f32 / 32.0, h * j as f32 / 18.0);
                    let back = lens.distort(lens.undistort(p));
                    assert!(
                        close(back, p, 0.01),
                        "λ {lambda}: distort(undistort({p:?})) = {back:?}"
                    );
                    let q = lens.undistort(p);
                    let there = lens.undistort(lens.distort(q));
                    assert!(
                        close(there, q, 0.01),
                        "λ {lambda}: undistort(distort({q:?})) = {there:?}"
                    );
                }
            }
        }
    }

    /// (b) `undistort` maps the frame's centre to itself and is monotone
    /// along the row and the column through it.
    #[test]
    fn undistort_fixes_the_centre_and_is_monotone_through_it() {
        for lambda in tv02_lambdas() {
            let lens = IMX708_WIDE.with_lambda(lambda).at(2304, 1296, None);
            let (w, h) = (2304.0f32, 1296.0f32);
            let (cx, cy) = (w / 2.0, h / 2.0);
            assert!(
                close(lens.undistort((cx, cy)), (cx, cy), 1e-3),
                "λ {lambda}: centre moved"
            );
            let mut prev = f32::NEG_INFINITY;
            for i in 0..=64 {
                let x = w * i as f32 / 64.0;
                let u = lens.undistort((x, cy));
                assert!(
                    (u.1 - cy).abs() < 1e-3,
                    "λ {lambda}: row left the centre line at x = {x}"
                );
                assert!(u.0 > prev, "λ {lambda}: row not increasing at x = {x}");
                prev = u.0;
            }
            let mut prev = f32::NEG_INFINITY;
            for j in 0..=64 {
                let y = h * j as f32 / 64.0;
                let u = lens.undistort((cx, y));
                assert!(
                    (u.0 - cx).abs() < 1e-3,
                    "λ {lambda}: column left the centre line at y = {y}"
                );
                assert!(u.1 > prev, "λ {lambda}: column not increasing at y = {y}");
                prev = u.1;
            }
        }
    }

    /// (c) The same round trip, centre and monotonicity on the lenses the
    /// detector works on, `scaled(0.5)` and `scaled(0.25)`, and scaling
    /// commutes with `undistort`: `scaled(k).undistort(p·k)` equals
    /// `undistort(p)·k` within 0.01 px.
    #[test]
    fn scaled_lenses_round_trip_and_commute_with_undistort() {
        for lambda in tv02_lambdas() {
            let lens = IMX708_WIDE.with_lambda(lambda).at(2304, 1296, None);
            for k in [0.5f32, 0.25] {
                let s = lens.scaled(k);
                let (w, h) = (2304.0 * k, 1296.0 * k);
                // Round trip over the scaled frame, corners included.
                for i in 0..=32 {
                    for j in 0..=18 {
                        let p = (w * i as f32 / 32.0, h * j as f32 / 18.0);
                        let back = s.distort(s.undistort(p));
                        assert!(
                            close(back, p, 0.01),
                            "λ {lambda} k {k}: scaled distort(undistort({p:?})) = {back:?}"
                        );
                        // Scaling commutes with the mapping.
                        let full = (p.0 / k, p.1 / k);
                        let a = s.undistort(p);
                        let b = (lens.undistort(full).0 * k, lens.undistort(full).1 * k);
                        assert!(
                            close(a, b, 0.01),
                            "λ {lambda} k {k}: scaled.undistort({p:?}) = {a:?}, {b:?}"
                        );
                    }
                }
                // Centre fixed, monotone through it, on the scaled lens.
                let (cx, cy) = (lens.cx * k, lens.cy * k);
                assert!(
                    close(s.undistort((cx, cy)), (cx, cy), 1e-3),
                    "λ {lambda} k {k}"
                );
                let mut prev = f32::NEG_INFINITY;
                for i in 0..=64 {
                    let x = w * i as f32 / 64.0;
                    let u = s.undistort((x, cy));
                    assert!(
                        (u.1 - cy).abs() < 1e-3,
                        "λ {lambda} k {k}: row left the centre line at x = {x}"
                    );
                    assert!(
                        u.0 > prev,
                        "λ {lambda} k {k}: row not increasing at x = {x}"
                    );
                    prev = u.0;
                }
                let mut prev = f32::NEG_INFINITY;
                for j in 0..=64 {
                    let y = h * j as f32 / 64.0;
                    let u = s.undistort((cx, y));
                    assert!(
                        (u.0 - cx).abs() < 1e-3,
                        "λ {lambda} k {k}: column left the centre line at y = {y}"
                    );
                    assert!(
                        u.1 > prev,
                        "λ {lambda} k {k}: column not increasing at y = {y}"
                    );
                    prev = u.1;
                }
            }
        }
    }

    /// A desk, a dark bezel, a grey panel and some UI on it, as
    /// `screen::tests::measures_the_lens_from_the_screen_edges` draws it, at
    /// any frame size: `panel` is the screen's outline (convex, clockwise).
    fn synthetic_scene(w: u32, h: u32, panel: [Pt; 4]) -> RgbImage {
        use imageproc::drawing::draw_polygon_mut;
        use imageproc::point::Point;
        let desk = 150u8;
        let mut img = RgbImage::from_fn(w, h, |x, y| {
            let n = ((x * 7 + y * 13) % 23) as u8;
            Rgb([
                desk.saturating_add(n),
                desk.saturating_add(n / 2),
                desk.saturating_add(n),
            ])
        });
        let c = panel
            .iter()
            .fold((0.0, 0.0), |s, p| (s.0 + p.0 / 4.0, s.1 + p.1 / 4.0));
        // Shrinks (positive) or grows (negative) the outline toward its centre.
        let margin =
            |m: f32| panel.map(|p| (c.0 + (p.0 - c.0) * (1.0 - m), c.1 + (p.1 - c.1) * (1.0 - m)));
        let poly = |q: [Pt; 4]| -> Vec<Point<i32>> {
            q.iter()
                .map(|p| Point::new(p.0.round() as i32, p.1.round() as i32))
                .collect()
        };
        draw_polygon_mut(&mut img, &poly(margin(-0.12)), Rgb([15, 15, 15]));
        draw_polygon_mut(&mut img, &poly(panel), Rgb([120, 125, 130]));
        // UI content: a title bar and three tiles, inside the panel.
        let [tl, tr, br, bl] = margin(0.08);
        let lerp = |a: Pt, b: Pt, t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let bar = [tl, tr, lerp(tr, br, 0.12), lerp(tl, bl, 0.12)];
        draw_polygon_mut(&mut img, &poly(bar), Rgb([40, 90, 200]));
        for i in 0..3 {
            let (u0, u1) = (0.05 + i as f32 * 0.32, 0.30 + i as f32 * 0.32);
            let row = |v: f32, u: f32| lerp(lerp(tl, bl, v), lerp(tr, br, v), u);
            let tile = [row(0.3, u0), row(0.3, u1), row(0.8, u1), row(0.8, u0)];
            draw_polygon_mut(&mut img, &poly(tile), Rgb([230, 230, 235]));
        }
        img
    }

    /// What a camera whose lens has `lambda` sees of `ideal`: each of its
    /// pixels shows the scene at the corrected position.
    fn warp_with_lambda(ideal: &RgbImage, lambda: f32) -> RgbImage {
        let (w, h) = ideal.dimensions();
        let real = IMX708_WIDE.with_lambda(lambda).at(w, h, None);
        warp_with(
            ideal,
            |x, y| real.undistort((x, y)),
            Interpolation::Bilinear,
            Border::Constant(Rgb([0, 0, 0])),
        )
    }

    /// The screen test's panel, (70, 80)-(890, 620) in a 960 px frame,
    /// scaled by `s`.
    fn panel_scaled(s: f32) -> [Pt; 4] {
        [(70.0, 80.0), (890.0, 80.0), (890.0, 620.0), (70.0, 620.0)].map(|p| (p.0 * s, p.1 * s))
    }

    /// Measures `ideal` seen through a lens with `actual`, starting from the
    /// profile's default λ.
    fn measure_through(ideal: &RgbImage, actual: f32) -> Measurement {
        let (w, h) = ideal.dimensions();
        let seen = warp_with_lambda(ideal, actual);
        measure(&seen, &IMX708_WIDE.at(w, h, None))
            .unwrap_or_else(|e| panic!("actual {actual}: {e}"))
    }

    #[test]
    fn downscale_factor_shrinks_only_frames_wider_than_measure_size() {
        assert_eq!(downscale_factor(2048), 0.5);
        assert_eq!(downscale_factor(4096), 0.25);
        assert_eq!(downscale_factor(1536), 1024.0 / 1536.0);
        assert_eq!(downscale_factor(1025), 1024.0 / 1025.0);
        assert_eq!(downscale_factor(1024), 1.0);
        assert_eq!(downscale_factor(960), 1.0);
        assert_eq!(downscale_factor(1), 1.0);
    }

    #[test]
    fn measure_on_a_frame_wider_than_1024() {
        let actual = -0.06;
        let wide = measure_through(&synthetic_scene(2048, 1400, panel_scaled(2.13)), actual);
        let small = measure_through(&synthetic_scene(1024, 700, panel_scaled(1.065)), actual);
        eprintln!("2048 px: {wide}\n1024 px: {small}");
        assert!((wide.lambda - actual).abs() < 0.003, "{wide}");
        assert!(wide.rms_px < 1.5, "{wide}");
        let ratio = wide.points as f32 / small.points as f32;
        assert!((0.85..=1.15).contains(&ratio), "{wide} vs {small}");
    }

    #[test]
    fn measure_recovers_a_pincushion_lens() {
        let ideal = synthetic_scene(960, 720, panel_scaled(1.0));
        for actual in [0.05f32, 0.09] {
            let m = measure_through(&ideal, actual);
            eprintln!("actual {actual}: {m}");
            assert!((m.lambda - actual).abs() < 0.003, "actual {actual}: {m}");
        }
    }

    #[test]
    fn measured_lambda_is_refined_below_the_grid_step() {
        let ideal = synthetic_scene(960, 720, panel_scaled(1.0));
        for actual in [-0.0365f32, -0.0425] {
            let m = measure_through(&ideal, actual);
            eprintln!("actual {actual}: {m}");
            assert!((m.lambda - actual).abs() < 0.0015, "actual {actual}: {m}");
        }
    }

    #[test]
    fn search_lambda_finds_an_off_grid_minimum() {
        for (min, start) in [
            (0.0123f32, IMX708_WIDE.lambda),
            (-0.0712, 0.0),
            (0.0987, -0.2),
        ] {
            let got = search_lambda(|l| (l - min) * (l - min), start);
            assert!((got - min).abs() < 1e-4, "minimum {min}: got {got}");
        }
        // A start better than every grid point is kept and refined.
        let got = search_lambda(|l| (l - 0.5).abs(), 0.5);
        assert!((got - 0.5).abs() < 1e-4, "{got}");
    }

    #[test]
    fn search_lambda_visits_the_whole_grid_once() {
        let seen = std::cell::RefCell::new(Vec::new());
        search_lambda(
            |l| {
                seen.borrow_mut().push(l);
                1.0
            },
            -0.0365,
        );
        let seen = seen.into_inner();
        // The start, the grid, then two costs per golden-section step.
        assert_eq!(seen.len(), 1 + LAMBDA_GRID_POINTS + 2 * 24);
        let grid = &seen[1..=LAMBDA_GRID_POINTS];
        assert_eq!(grid[0], LAMBDA_LO);
        assert!(
            (grid[LAMBDA_GRID_POINTS - 1] - 0.10).abs() < 1e-5,
            "{grid:?}"
        );
        for (i, pair) in grid.windows(2).enumerate() {
            assert!(
                (pair[1] - pair[0] - LAMBDA_STEP).abs() < 1e-6,
                "step {i}: {pair:?}"
            );
        }
        // Exactly the points of the earlier open-ended loop
        // `while l <= 0.10 + 1e-6 { ..; l += 0.005 }` from -0.30.
        let mut old = Vec::new();
        let mut l = -0.30f32;
        while l <= 0.10 + 1e-6 {
            old.push(l);
            l += 0.005;
        }
        assert_eq!(grid, &old[..]);
    }

    #[test]
    fn assign_side_takes_the_middle_84_percent_of_the_nearest_side() {
        // Clockwise from the top left, the sides 0 top, 1 right, 2 bottom, 3 left.
        let q = [
            (100.0, 100.0),
            (900.0, 100.0),
            (900.0, 700.0),
            (100.0, 700.0),
        ];
        let band = 10.0;
        let cases: [(Pt, Option<usize>); 19] = [
            // Top: t = (x - 100) / 800 must lie in 0.08..=0.92, x in 164..=836.
            ((500.0, 102.0), Some(0)),
            ((130.0, 100.0), None),
            ((160.0, 98.0), None),
            ((170.0, 101.0), Some(0)),
            ((780.0, 99.0), Some(0)),
            ((840.0, 100.0), None),
            // Right: t = (y - 100) / 600, y in 148..=652.
            ((901.0, 400.0), Some(1)),
            ((900.0, 130.0), None),
            ((898.0, 160.0), Some(1)),
            ((900.0, 600.0), Some(1)),
            ((900.0, 660.0), None),
            // Bottom and left, both directions reversed.
            ((500.0, 705.0), Some(2)),
            ((850.0, 700.0), None),
            ((130.0, 700.0), None),
            ((200.0, 700.0), Some(2)),
            ((95.0, 400.0), Some(3)),
            ((100.0, 140.0), None),
            // Too far from every side, or a corner.
            ((500.0, 400.0), None),
            ((100.0, 100.0), None),
        ];
        for (u, want) in cases {
            assert_eq!(assign_side(u, &q, band), want, "{u:?}");
        }
    }
}
