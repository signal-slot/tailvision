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
/// Raspberry Pi publishes no distortion data; the default λ is the plumb-line
/// measurement of docs/lens-lambda.md (tailvision-am62p -0.024…-0.028,
/// tailvision-01 -0.007…-0.018; tailvision-02's -0.084 is not used).
/// calibrate_camera measures the real one.
pub const IMX708_WIDE: Profile = Profile {
    name: "Camera Module 3 Wide",
    sensor: (4608, 2592),
    focal_px: 2.75 / 0.0014,
    lambda: -0.02,
};

/// The λ the synthetic wide-lens frames of src/screen*.rs and the tv02
/// fixtures were tuned under (the former datasheet-fitted default). Those
/// tests pin their lens to it so they do not follow `IMX708_WIDE.lambda`.
#[cfg(test)]
pub(crate) const FIXTURE_LAMBDA: f32 = -0.0365;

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
    let first = measure_once(frame, lens, lens.lambda)?;
    // "Before" is the λ given, on the second round's points: the same set
    // `rms_px` is taken on.
    measure_once(frame, &lens.with_lambda(first.lambda), lens.lambda)
}

/// Longest side of the image the edge points are taken from.
const MEASURE_SIZE: u32 = 1024;
/// Fewest edge points for a side to count, and fewest sides.
const MIN_POINTS: usize = 30;
const MIN_SIDES: usize = 3;

fn measure_once(frame: &RgbImage, lens: &Lens, before: f32) -> Result<Measurement> {
    let quad = crate::screen::detect(frame, MIN_SCREEN_AREA, Some(lens))?;
    measure_quad_from(frame, lens, quad.0, before)
}

/// `measure_once` for a screen whose corners are known: `quad`, in the
/// pixels of the frame corrected with `lens`, as `screen::detect` gives them.
#[cfg(test)]
fn measure_quad(frame: &RgbImage, lens: &Lens, quad: [Pt; 4]) -> Result<Measurement> {
    measure_quad_from(frame, lens, quad, lens.lambda)
}

/// `measure_quad` reporting `rms_px_before` for the λ `before`.
fn measure_quad_from(
    frame: &RgbImage,
    lens: &Lens,
    quad: [Pt; 4],
    before: f32,
) -> Result<Measurement> {
    let sides = edge_sides(frame, lens, quad)?;
    let cost = |l: f32| straightness(&sides, l);
    let lambda = search_lambda(lens.lambda, cost);
    // Normalised distances back to (full-size) camera pixels.
    let px = lens.f;
    let rms_px = cost(lambda) * px;
    if is_at_scan_edge(lambda) {
        bail!(
            "λ {lambda:.4} is at the edge of the search range [{GRID_LO}, {GRID_HI}] ({rms_px:.2} px RMS), so it is the limit of the scan, not a measurement; the lens is outside what can be fitted or the screen edges are not straight (UI, bezel, wrong quad)"
        );
    }
    Ok(Measurement {
        lambda,
        rms_px,
        rms_px_before: cost(before) * px,
        rms_px_uncorrected: cost(0.0) * px,
        points: sides.iter().map(Vec::len).sum(),
    })
}

/// How `edge_sides` places an edge point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EdgeAt {
    /// At the Canny pixel (the placement before sub-pixel edges; tests).
    #[cfg(test)]
    Pixel,
    /// At the Canny pixel moved across the edge to the peak of the gradient.
    SubPixel,
}

/// The edge points along the four sides of `quad` (normalised camera
/// coordinates, still distorted), trimmed and checked: the input of the fit.
fn edge_sides(frame: &RgbImage, lens: &Lens, quad: [Pt; 4]) -> Result<Vec<Vec<Pt>>> {
    edge_sides_at(frame, lens, quad, EdgeAt::SubPixel)
}

/// `edge_sides` with the edge points placed as `at` says.
fn edge_sides_at(frame: &RgbImage, lens: &Lens, quad: [Pt; 4], at: EdgeAt) -> Result<Vec<Vec<Pt>>> {
    // Shoelace area of the quad against the frame's.
    let area = (0..4)
        .map(|i| {
            let (a, b) = (quad[i], quad[(i + 1) % 4]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f32>()
        .abs()
        / 2.0;
    let share = area / (frame.width() as f32 * frame.height() as f32);
    if share < MIN_SCREEN_AREA {
        bail!(
            "the screen covers only {:.1} % of the frame, under {:.0} %; move the camera closer so the screen nearly fills the frame",
            share * 100.0,
            MIN_SCREEN_AREA * 100.0
        );
    }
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
    let corners = quad.map(|p| (p.0 * k, p.1 * k));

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
            // The side is chosen at the whole pixel; only the stored point
            // moves.
            let (dx, dy) = match at {
                #[cfg(test)]
                EdgeAt::Pixel => (0.0, 0.0),
                EdgeAt::SubPixel => subpixel_offset(&gray, x, y),
            };
            sides[i].push((
                (x as f32 + dx - ls.cx) / ls.f,
                (y as f32 + dy - ls.cy) / ls.f,
            ));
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
    Ok(sides)
}

/// Where the edge through the Canny pixel (x, y) of `gray` really lies, as
/// an offset from it (docs/lens-lambda.md, "Sub-pixel edges"): the vertex of
/// the parabola through the Sobel gradient magnitude at the pixel and its two
/// neighbours across the edge, taken along x or y, whichever gradient
/// component is larger. At most half a pixel; none where the three samples
/// do not peak or the pixel is too near the border for its neighbours'
/// Sobel.
fn subpixel_offset(gray: &GrayImage, x: u32, y: u32) -> (f32, f32) {
    let (w, h) = gray.dimensions();
    if x < 2 || y < 2 || x + 2 >= w || y + 2 >= h {
        return (0.0, 0.0);
    }
    let at = |x: u32, y: u32| gray.get_pixel(x, y)[0] as f32;
    let sobel = |x: u32, y: u32| {
        let gx = at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1)
            - at(x - 1, y - 1)
            - 2.0 * at(x - 1, y)
            - at(x - 1, y + 1);
        let gy = at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1)
            - at(x - 1, y - 1)
            - 2.0 * at(x, y - 1)
            - at(x + 1, y - 1);
        (gx, gy)
    };
    let mag = |x: u32, y: u32| {
        let (gx, gy) = sobel(x, y);
        (gx * gx + gy * gy).sqrt()
    };
    let (gx, gy) = sobel(x, y);
    let across_x = gx.abs() >= gy.abs();
    let (a, b, c) = if across_x {
        (mag(x - 1, y), mag(x, y), mag(x + 1, y))
    } else {
        (mag(x, y - 1), mag(x, y), mag(x, y + 1))
    };
    let curve = a - 2.0 * b + c;
    if curve >= 0.0 {
        return (0.0, 0.0);
    }
    let t = (0.5 * (a - c) / curve).clamp(-0.5, 0.5);
    if across_x { (t, 0.0) } else { (0.0, t) }
}

/// The factor that brings a frame whose longest side is `longest` pixels down
/// to `MEASURE_SIZE`; 1 for a frame that is already that small.
fn downscale_factor(longest: u32) -> f32 {
    (MEASURE_SIZE as f32 / longest as f32).min(1.0)
}

/// The side of the quad `corners` (side i runs from corner i to the next)
/// that the point `u` is an edge point of: the nearest side within `band`
/// pixels, counting only the middle 84 % of each side so that the corners
/// stay out of it.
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

/// The λ grid of `search_lambda`: from `GRID_LO` in steps of `GRID_STEP` up
/// to 0.10, both ends included.
const GRID_LO: f32 = -0.30;
const GRID_HI: f32 = 0.10;
const GRID_STEP: f32 = 0.005;
const GRID_POINTS: usize = 81;

/// The scan's last grid points, the grid's top being 0.10: a λ at or beyond
/// these (within one grid step of an end) is the search running out of range,
/// not a measurement.
const EDGE_HI: f32 = 0.095;
const EDGE_LO: f32 = -0.295;

/// Whether `lambda` sits at the end of the scan's range.
fn is_at_scan_edge(lambda: f32) -> bool {
    lambda >= EDGE_HI || lambda <= EDGE_LO
}

/// The fewest share of the frame's area the screen may cover.
const MIN_SCREEN_AREA: f32 = 0.05;

/// The λ with the lowest `cost`: the best of `start` and the grid, refined
/// by a golden-section search within one grid step of it.
fn search_lambda(start: f32, cost: impl Fn(f32) -> f32) -> f32 {
    let mut best = start;
    let mut best_cost = cost(best);
    // The grid points are the running sum, not GRID_LO + i * GRID_STEP: the
    // two differ in the last bits.
    let mut l = GRID_LO;
    for _ in 0..GRID_POINTS {
        let c = cost(l);
        if c < best_cost {
            (best, best_cost) = (l, c);
        }
        l += GRID_STEP;
    }
    let (mut lo, mut hi) = (best - GRID_STEP, best + GRID_STEP);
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

    /// Plumb-line measurement of the lens, docs/lens-lambda.md.
    const LAMBDA_MEAS: f32 = -0.02;
    /// Synthetic materiality threshold (median of >= 10 poses).
    const TOL: f32 = 0.003;

    /// Measures every `*.jpg` in `$TAILVISION_LENS_FRAMES`: the λ fit from the
    /// old default and from the current constant, and the plumb-line
    /// straightness (px, 4608-wide frame units) at several λ over the same
    /// edge points. Observation of fetched frames only; docs/lens-lambda.md.
    #[test]
    #[ignore = "needs frames: TAILVISION_LENS_FRAMES=<dir of *.jpg>"]
    fn measure_frames_in_env_dir() {
        const LAMBDA_OLD: f32 = -0.0365;
        let Some(dir) = std::env::var_os("TAILVISION_LENS_FRAMES") else {
            eprintln!("TAILVISION_LENS_FRAMES is not set: skipping");
            return;
        };
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .expect("read TAILVISION_LENS_FRAMES")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
            .collect();
        files.sort();
        for path in files {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let frame = image::open(&path).expect("decode frame").to_rgb8();
            let base = IMX708_WIDE.at(frame.width(), frame.height(), None);
            println!("{name}: {}x{}", frame.width(), frame.height());
            for (label, start) in [("old", LAMBDA_OLD), ("current", IMX708_WIDE.lambda)] {
                let lens = base.with_lambda(start);
                match measure(&frame, &lens) {
                    Err(e) => println!("  start {label} {start}: error: {e}"),
                    Ok(m) => {
                        println!(
                            "  start {label} {start}: λ {:.4} rms_px {:.3} rms_px_before {:.3} rms_px_uncorrected {:.3} points {}",
                            m.lambda, m.rms_px, m.rms_px_before, m.rms_px_uncorrected, m.points
                        );
                        // The same edge points the second round fitted.
                        let l2 = lens.with_lambda(m.lambda);
                        let pts = crate::screen::detect(&frame, MIN_SCREEN_AREA, Some(&l2))
                            .and_then(|q| edge_sides(&frame, &l2, q.0));
                        match pts {
                            Err(e) => println!("    straightness: error: {e}"),
                            Ok(sides) => {
                                let px = |l: f32| straightness(&sides, l) * lens.f;
                                println!(
                                    "    straightness px @ old {LAMBDA_OLD}: {:.3}, @ current {}: {:.3}, @ -0.02: {:.3}, @ measured {:.4}: {:.3}",
                                    px(LAMBDA_OLD),
                                    IMX708_WIDE.lambda,
                                    px(IMX708_WIDE.lambda),
                                    px(-0.02),
                                    m.lambda,
                                    px(m.lambda)
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn imx708_wide_lambda_matches_the_measured_lens() {
        // A screen outline about 0.9 f wide, straight in the scene, bent by
        // the measured lens (normalised coordinates; the inverse of
        // `undistort_normalised`).
        let (hw, hh, n) = (0.45f32, 0.25f32, 200);
        let bend = |p: Pt| {
            let disc = (1.0 - 4.0 * LAMBDA_MEAS * (p.0 * p.0 + p.1 * p.1)).max(0.0);
            let s = 2.0 / (1.0 + disc.sqrt());
            (p.0 * s, p.1 * s)
        };
        let side = |a: Pt, b: Pt| -> Vec<Pt> {
            (0..n)
                .map(|i| {
                    let t = i as f32 / (n - 1) as f32;
                    bend((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))
                })
                .collect()
        };
        let sides = vec![
            side((-hw, -hh), (hw, -hh)),
            side((hw, -hh), (hw, hh)),
            side((hw, hh), (-hw, hh)),
            side((-hw, hh), (-hw, -hh)),
        ];
        let f = IMX708_WIDE.at(2304, 1296, None).f;
        let at_default = straightness(&sides, IMX708_WIDE.lambda);
        let at_meas = straightness(&sides, LAMBDA_MEAS);
        assert!(at_meas < 1e-4, "measured λ leaves {:.3} px", at_meas * f);
        assert!(
            at_default <= at_meas + 0.15 / f,
            "IMX708_WIDE.lambda {} leaves {:.2} px off straight; measured {} leaves {:.2} px",
            IMX708_WIDE.lambda,
            at_default * f,
            LAMBDA_MEAS,
            at_meas * f
        );
        assert!((IMX708_WIDE.lambda - LAMBDA_MEAS).abs() <= TOL);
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
    fn wide_profile_gives_the_field_of_view_of_the_measured_lambda() {
        let lens = IMX708_WIDE.at(4608, 2592, None);
        // Undistorted radius of the edge midpoint, in focal lengths. The
        // datasheet's 102° no longer fixes λ (it gave -0.0365); the measured
        // -0.02 profile covers about 100.7°.
        let (x, _) = lens.undistort((4608.0, 1296.0));
        let rho = (x - 2304.0) / lens.f_out;
        let hfov = 2.0 * rho.atan().to_degrees();
        assert!((hfov - 100.7).abs() < 0.5, "{hfov}");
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

    /// The LCD of `synthetic_scene` at scale 1: left, top, right, bottom.
    const PANEL: [f32; 4] = [70.0, 80.0, 890.0, 620.0];

    /// A synthetic bench scene, `scale` times 960x720: a textured desk, a
    /// dark bezel and a lit LCD with a title bar and three tiles. The same
    /// picture as the scene of `screen::tests`, with the LCD at `PANEL`.
    fn synthetic_scene(scale: f32) -> RgbImage {
        let (w, h) = (
            (960.0 * scale).round() as u32,
            (720.0 * scale).round() as u32,
        );
        let mut img = RgbImage::from_fn(w, h, |x, y| {
            let (x, y) = ((x as f32 / scale) as u32, (y as f32 / scale) as u32);
            let n = ((x * 7 + y * 13) % 23) as u8;
            Rgb([150 + n, 150 + n / 2, 150 + n])
        });
        // Fills the rectangle given in scale-1 coordinates.
        let mut fill = |[x0, y0, x1, y1]: [f32; 4], rgb: [u8; 3]| {
            let px = |v: f32| (v * scale).round() as u32;
            for y in px(y0)..px(y1) {
                for x in px(x0)..px(x1) {
                    img.put_pixel(x, y, Rgb(rgb));
                }
            }
        };
        // The rectangle shrunk (positive) or grown (negative) about its centre.
        let margin = |[x0, y0, x1, y1]: [f32; 4], m: f32| {
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let f = 1.0 - m;
            [
                cx + (x0 - cx) * f,
                cy + (y0 - cy) * f,
                cx + (x1 - cx) * f,
                cy + (y1 - cy) * f,
            ]
        };
        fill(margin(PANEL, -0.12), [15, 15, 15]);
        fill(PANEL, [120, 125, 130]);
        let [x0, y0, x1, y1] = margin(PANEL, 0.08);
        let (iw, ih) = (x1 - x0, y1 - y0);
        fill([x0, y0, x1, y0 + 0.12 * ih], [40, 90, 200]);
        for i in 0..3 {
            let (u0, u1) = (0.05 + i as f32 * 0.32, 0.30 + i as f32 * 0.32);
            fill(
                [x0 + u0 * iw, y0 + 0.3 * ih, x0 + u1 * iw, y0 + 0.8 * ih],
                [230, 230, 235],
            );
        }
        img
    }

    /// `ideal` as a camera whose lens has `lambda` shows it.
    fn seen_through(ideal: &RgbImage, lambda: f32) -> RgbImage {
        let (w, h) = ideal.dimensions();
        let real = IMX708_WIDE.with_lambda(lambda).at(w, h, None);
        warp_with(
            ideal,
            |x, y| real.undistort((x, y)),
            Interpolation::Bilinear,
            Border::Constant(Rgb([0, 0, 0])),
        )
    }

    /// `measure` on `ideal` seen through a lens of `actual`, with the LCD's
    /// corners given instead of detected: where they lie in the frame
    /// corrected with the lens of each round. (`screen::detect` takes the
    /// bezel or a tile of this scene for the screen at some λ and sizes; it
    /// has its own tests.)
    fn measure_known(ideal: &RgbImage, actual: f32, start: f32) -> Result<Measurement> {
        let (w, h) = ideal.dimensions();
        let scale = w as f32 / 960.0;
        let real = IMX708_WIDE.with_lambda(actual).at(w, h, None);
        let seen = seen_through(ideal, actual);
        let [x0, y0, x1, y1] = PANEL.map(|v| v * scale);
        let quad = |lens: &Lens| {
            [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|p| lens.undistort(real.distort(p)))
        };
        let lens = IMX708_WIDE.with_lambda(start).at(w, h, None);
        let first = measure_quad(&seen, &lens, quad(&lens))?;
        let next = lens.with_lambda(first.lambda);
        measure_quad_from(&seen, &next, quad(&next), lens.lambda)
    }

    #[test]
    fn downscale_factor_shrinks_only_frames_longer_than_1024() {
        assert_eq!(downscale_factor(2048), 0.5);
        assert_eq!(downscale_factor(4096), 0.25);
        assert_eq!(downscale_factor(1024), 1.0);
        assert_eq!(downscale_factor(960), 1.0);
        assert_eq!(downscale_factor(1), 1.0);
    }

    /// Real captures are wider than 1024 px, so the edge points come from a
    /// downscaled copy: the result is that of the same scene at 1024 px.
    #[test]
    fn measure_on_a_frame_wider_than_1024() {
        let actual = -0.06;
        let small =
            measure_known(&synthetic_scene(1024.0 / 960.0), actual, IMX708_WIDE.lambda).unwrap();
        // The narrowest scene that still takes the downscaling branch.
        let wide = synthetic_scene(1280.0 / 960.0);
        assert_eq!(wide.dimensions(), (1280, 960));
        assert!(downscale_factor(1280) < 1.0);
        let m = measure_known(&wide, actual, IMX708_WIDE.lambda).unwrap();
        assert!((m.lambda - actual).abs() < 0.003, "{m}");
        assert!(m.rms_px < 1.5, "{m}");
        let ratio = m.points as f32 / small.points as f32;
        assert!((0.85..=1.15).contains(&ratio), "{m}, at 1024 px: {small}");
    }

    #[test]
    fn measure_recovers_a_pincushion_lens() {
        let ideal = synthetic_scene(1.0);
        for actual in [0.05f32, 0.09] {
            let m = measure_known(&ideal, actual, IMX708_WIDE.lambda).unwrap();
            assert!((m.lambda - actual).abs() < 0.003, "actual {actual}: {m}");
        }
    }

    #[test]
    fn measured_lambda_is_refined_below_the_grid_step() {
        let ideal = synthetic_scene(1.0);
        // Neither is a grid point, and the search starts from neither.
        for actual in [-0.0365f32, -0.0425] {
            let m = measure_known(&ideal, actual, 0.0).unwrap();
            assert!((m.lambda - actual).abs() < 0.0015, "actual {actual}: {m}");
        }
    }

    /// An undistorted scene with straight, axis-aligned edges has one edge
    /// point per pixel along each side, less the 8 % left out at each corner.
    #[test]
    fn edge_points_cover_the_middle_84_percent_of_each_side() {
        // 1.25 times the measuring size, so that the edges are soft like a
        // camera's (a hard step gives Canny two pixels per position) and
        // the scene still fits a 128 MB board.
        let scale = 1280.0 / 960.0;
        let ideal = synthetic_scene(scale);
        let lens = IMX708_WIDE.with_lambda(0.0).at(1280, 960, None);
        let [x0, y0, x1, y1] = PANEL.map(|v| v * scale);
        let m = measure_quad(&ideal, &lens, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]).unwrap();
        // The points are counted on the copy brought down to the measuring size.
        let expected = 0.84 * (2.0 * ((x1 - x0) + (y1 - y0))) * downscale_factor(1280);
        let ratio = m.points as f32 / expected;
        assert!((0.95..=1.05).contains(&ratio), "{m}, expected {expected}");
        assert!(m.lambda.abs() < 0.001, "{m}");
    }

    #[test]
    fn assign_side_takes_the_middle_of_the_nearest_side_within_the_band() {
        // Away from the origin, so that a point's offset from a corner
        // differs from its coordinates.
        let corners = [
            (100.0, 200.0),
            (500.0, 200.0),
            (500.0, 500.0),
            (100.0, 500.0),
        ];
        let side = |x: f32, y: f32| assign_side((x, y), &corners, 10.0);
        // One point by the middle of each side.
        assert_eq!(side(300.0, 203.0), Some(0));
        assert_eq!(side(497.0, 350.0), Some(1));
        assert_eq!(side(300.0, 497.0), Some(2));
        assert_eq!(side(103.0, 350.0), Some(3));
        // Just outside the screen counts as well as just inside.
        assert_eq!(side(300.0, 191.0), Some(0));
        assert_eq!(side(509.0, 350.0), Some(1));
        // The band ends 10 px from the side.
        assert_eq!(side(300.0, 209.0), Some(0));
        assert_eq!(side(300.0, 211.0), None);
        assert_eq!(side(300.0, 350.0), None);
        // 8 % to 92 % along the 400 px top side is x = 132 to 468 ...
        assert_eq!(side(130.0, 203.0), None);
        assert_eq!(side(134.0, 203.0), Some(0));
        assert_eq!(side(466.0, 203.0), Some(0));
        assert_eq!(side(470.0, 203.0), None);
        // ... and along the 300 px right side y = 224 to 476.
        assert_eq!(side(497.0, 222.0), None);
        assert_eq!(side(497.0, 226.0), Some(1));
        assert_eq!(side(497.0, 474.0), Some(1));
        assert_eq!(side(497.0, 478.0), None);
        // The bottom and left sides run the other way.
        assert_eq!(side(470.0, 497.0), None);
        assert_eq!(side(466.0, 497.0), Some(2));
        assert_eq!(side(103.0, 478.0), None);
        assert_eq!(side(103.0, 474.0), Some(3));
        // A side at an angle: 2.8 px off the middle of the first, on either side.
        let diamond = [
            (300.0, 100.0),
            (500.0, 300.0),
            (300.0, 500.0),
            (100.0, 300.0),
        ];
        assert_eq!(assign_side((402.0, 198.0), &diamond, 10.0), Some(0));
        assert_eq!(assign_side((398.0, 202.0), &diamond, 10.0), Some(0));
        assert_eq!(assign_side((408.0, 192.0), &diamond, 10.0), None);
        assert_eq!(assign_side((198.0, 402.0), &diamond, 10.0), Some(2));
    }

    #[test]
    fn search_lambda_finds_a_minimum_between_grid_points() {
        for (min, start) in [
            (0.0123f32, -0.0365f32),
            (-0.0365, 0.0),
            (-0.1337, -0.0365),
            (-0.2981, 0.05),
            (0.0972, -0.0365),
        ] {
            let l = search_lambda(start, |l| (l - min) * (l - min));
            assert!((l - min).abs() < 1e-4, "minimum {min} from {start}: {l}");
        }
    }

    #[test]
    fn search_lambda_keeps_a_start_that_beats_the_grid() {
        // A dip narrower than the grid step, midway between two grid points.
        let dip = -0.0375f32;
        let cost = |l: f32| ((l - dip).abs() * 500.0).min(1.0);
        assert!((search_lambda(dip, cost) - dip).abs() < 1e-4);
        // Without the start nothing leads to it: every grid point costs the same.
        assert!((search_lambda(0.02, cost) - dip).abs() > 0.001);
    }

    /// The grid is the one the search has always walked: -0.30, then steps
    /// of 0.005 while at most 0.10 (with 1e-6 of slack for the rounding).
    #[test]
    fn search_lambda_walks_the_grid_from_minus_030_to_010() {
        let mut grid = Vec::new();
        let mut l = -0.30f32;
        while l <= 0.10 + 1e-6 {
            grid.push(l);
            l += 0.005;
        }
        assert_eq!(grid.len(), GRID_POINTS);
        let seen = std::cell::RefCell::new(Vec::new());
        search_lambda(0.5, |l| {
            seen.borrow_mut().push(l);
            (l - 0.02).abs()
        });
        let seen = seen.into_inner();
        // The start first, then the grid, then two per golden-section step.
        assert_eq!(seen[0], 0.5);
        assert_eq!(seen[1..=GRID_POINTS], grid[..]);
        assert_eq!(seen.len(), 1 + GRID_POINTS + 2 * 24);
        assert!(
            (seen[GRID_POINTS] - 0.10).abs() < 1e-5,
            "{}",
            seen[GRID_POINTS]
        );
    }

    // Two mutants of `measure_quad` are equivalent and have no test:
    // - `k < 1.0` -> `k <= 1.0`: at k == 1 the frame is resized to its own
    //   size, and `imageops::resize` (image 0.25) returns a plain copy for
    //   unchanged dimensions, the same pixels as `frame.clone()`.
    // - `reach < 0.6` -> `reach <= 0.6`: differs only when the farthest edge
    //   point lies exactly 0.6 focal lengths out, a float tie no frame
    //   produces on purpose.

    /// A `w`x`h` bench scene with a plain lit LCD at `panel` (left, top,
    /// right, bottom, in pixels; it may run off the frame) in a dark bezel
    /// on the textured desk of `synthetic_scene`.
    fn panel_scene(w: u32, h: u32, panel: [f32; 4]) -> RgbImage {
        let mut img = RgbImage::from_fn(w, h, |x, y| {
            let n = ((x * 7 + y * 13) % 23) as u8;
            Rgb([150 + n, 150 + n / 2, 150 + n])
        });
        let mut fill = |[x0, y0, x1, y1]: [f32; 4], rgb: [u8; 3]| {
            let px = |v: f32, max: u32| (v.round().max(0.0) as u32).min(max);
            for y in px(y0, h)..px(y1, h) {
                for x in px(x0, w)..px(x1, w) {
                    img.put_pixel(x, y, Rgb(rgb));
                }
            }
        };
        let [x0, y0, x1, y1] = panel;
        let (bx, by) = (0.12 * (x1 - x0) / 2.0, 0.12 * (y1 - y0) / 2.0);
        fill([x0 - bx, y0 - by, x1 + bx, y1 + by], [15, 15, 15]);
        fill(panel, [200, 200, 205]);
        img
    }

    /// `measure_quad` on `panel_scene`, undistorted, with the LCD's corners
    /// given and a lens of no distortion.
    fn measure_panel(w: u32, h: u32, panel: [f32; 4]) -> Result<Measurement> {
        let img = panel_scene(w, h, panel);
        let lens = IMX708_WIDE.with_lambda(0.0).at(w, h, None);
        let [x0, y0, x1, y1] = panel;
        measure_quad(&img, &lens, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    }

    /// A screen whose edges reach only about a quarter of the way to the
    /// frame's corners bends too little to measure λ from.
    #[test]
    fn measure_rejects_a_tiny_screen() {
        // About a quarter of the 960 px frame's width, in its middle.
        let err = measure_panel(960, 720, [360.0, 270.0, 600.0, 450.0]).unwrap_err();
        assert!(err.to_string().contains("too small in the frame"), "{err}");
        // As small, off the centre (3.1 % of the frame): refused by area.
        let err = measure_panel(960, 720, [540.0, 420.0, 680.0, 530.0]).unwrap_err();
        assert!(err.to_string().contains("under 5 %"), "{err}");
        // Narrow but nearly the frame's height: its top and bottom edges
        // reach 0.65 focal lengths from the centre, almost all of it in y.
        let m = measure_panel(960, 720, [380.0, 16.0, 580.0, 704.0]).unwrap();
        assert!(m.lambda.abs() < 0.01, "{m}");
    }

    /// Three sides with clear edge points are enough; two are not.
    #[test]
    fn measure_needs_three_sides() {
        // The bottom edge is out of the frame.
        let m = measure_panel(960, 720, [70.0, 80.0, 890.0, 1000.0]).unwrap();
        assert!(m.lambda.abs() < 0.01, "{m}");
        // The bottom and right edges are.
        let err = measure_panel(960, 720, [70.0, 80.0, 1200.0, 1000.0]).unwrap_err();
        assert!(
            err.to_string().contains("only 2 of the screen's sides"),
            "{err}"
        );
    }

    /// The three RMS values are reported in camera pixels, and the λ found
    /// leaves the edges straighter than the one it started from, which in
    /// turn is better than none.
    #[test]
    fn rms_values_are_in_pixels_and_ordered() {
        let m = measure_known(&synthetic_scene(1.0), -0.09, IMX708_WIDE.lambda).unwrap();
        eprintln!("{m}");
        // Sub-pixel edges come out straight to a few hundredths of a pixel
        // here; normalised units would be about 3e-5.
        assert!((0.005..1.0).contains(&m.rms_px), "{m}");
        assert!((1.5..30.0).contains(&m.rms_px_uncorrected), "{m}");
        assert!(m.rms_px_before > 2.0 * m.rms_px, "{m}");
        assert!(m.rms_px_before < m.rms_px_uncorrected, "{m}");
    }

    /// `measure` reports as "before" the error under the λ it was given,
    /// not under the first round's result that the second round starts from.
    #[test]
    fn measure_reports_the_starting_lambdas_error_as_before() {
        let ideal = synthetic_scene(1.0);
        let actual = -0.09;
        let seen = seen_through(&ideal, actual);
        let (w, h) = seen.dimensions();
        let m = measure(
            &seen,
            &IMX708_WIDE.with_lambda(FIXTURE_LAMBDA).at(w, h, None),
        )
        .unwrap();
        eprintln!("{m}");
        assert!((m.lambda - actual).abs() < 0.01, "{m}");
        // The second round's own "before" is the first round's result,
        // within a few hundredths of a pixel of `rms_px`.
        assert!(m.rms_px_before > 1.5 * m.rms_px, "{m}");
    }

    /// Where `measure` runs into the end of its scan the λ is the limit, not
    /// a measurement: it is an error that names the λ and the RMS.
    #[test]
    fn measure_refuses_a_lambda_at_the_edge_of_the_scan() {
        // A pincushion far beyond the +0.10 the scan reaches: the fit comes
        // out at 0.105. (No synthetic frame reaches the -0.30 end through
        // `measure`: its edges are lost first; see the limits test.)
        let err = measure_known(&synthetic_scene(1.0), 0.2, IMX708_WIDE.lambda).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("edge of the search range"), "{msg}");
        assert!(msg.contains("λ 0.1"), "{msg}");
        assert!(msg.contains("px RMS"), "{msg}");
    }

    #[test]
    fn edge_limits_sit_inside_the_grid() {
        const { assert!(EDGE_HI < GRID_HI && EDGE_LO > GRID_LO) };
        assert!(is_at_scan_edge(0.11) && is_at_scan_edge(-0.30) && is_at_scan_edge(0.095));
        assert!(!is_at_scan_edge(0.09) && !is_at_scan_edge(-0.29) && !is_at_scan_edge(-0.0365));
    }

    /// "Before" is the straightness at the λ given, over the points the
    /// reported RMS is taken on.
    #[test]
    fn rms_before_is_the_starting_lambda_on_the_same_points() {
        let ideal = synthetic_scene(1.0);
        let (w, h) = ideal.dimensions();
        let seen = seen_through(&ideal, -0.09);
        let real = IMX708_WIDE.with_lambda(-0.09).at(w, h, None);
        let lens = IMX708_WIDE.at(w, h, None);
        let quad = [(70.0, 80.0), (890.0, 80.0), (890.0, 620.0), (70.0, 620.0)];
        let quad = quad.map(|p| lens.undistort(real.distort(p)));
        let a = measure_quad_from(&seen, &lens, quad, -0.09).unwrap();
        let b = measure_quad_from(&seen, &lens, quad, IMX708_WIDE.lambda).unwrap();
        let c = measure_quad(&seen, &lens, quad).unwrap();
        // Same lens, same points: only "before" differs, and it is the
        // cost at the λ asked for.
        assert_eq!(a.points, b.points);
        assert_eq!(a.rms_px, b.rms_px);
        assert_eq!(b.rms_px_before, c.rms_px_before);
        assert!(a.rms_px_before < b.rms_px_before, "{a} {b}");
        assert!((a.rms_px_before - a.rms_px).abs() < 0.3, "{a}");
    }

    /// A lit panel tilted by 2° on a dark desk, its sides at fractional
    /// offsets and rendered with antialiasing (each pixel's grey is the share
    /// of it the panel covers), seen through a lens of no distortion. Whole
    /// Canny pixels follow its sides in a staircase; edge points moved to the
    /// gradient's peak lie much closer to the true straight sides.
    #[test]
    fn subpixel_edges_are_straighter_than_whole_pixels_on_an_antialiased_screen() {
        let (w, h) = (960u32, 720u32);
        let (cx, cy, hw, hh) = (480.3f32, 350.7f32, 410.4f32, 270.6f32);
        let (s, c) = 2.0f32.to_radians().sin_cos();
        // Panel coordinates (along its sides) of a frame point, and back.
        let to_panel = |x: f32, y: f32| {
            let (dx, dy) = (x - cx, y - cy);
            (dx * c + dy * s, -dx * s + dy * c)
        };
        let to_frame = |u: f32, v: f32| (cx + u * c - v * s, cy + u * s + v * c);
        let img = RgbImage::from_fn(w, h, |x, y| {
            let (u, v) = to_panel(x as f32, y as f32);
            let cover = |d: f32| (0.5 + d).clamp(0.0, 1.0);
            let a = cover(hw - u.abs()) * cover(hh - v.abs());
            let g = (40.0 + 160.0 * a).round() as u8;
            Rgb([g, g, g])
        });
        let lens = IMX708_WIDE.with_lambda(0.0).at(w, h, None);
        let quad = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)].map(|(u, v)| to_frame(u, v));
        let fit = |at: EdgeAt| {
            let sides = edge_sides_at(&img, &lens, quad, at).unwrap();
            let l = search_lambda(0.0, |l| straightness(&sides, l));
            (l, straightness(&sides, l) * lens.f)
        };
        let (l_px, rms_px) = fit(EdgeAt::Pixel);
        let (l_sub, rms_sub) = fit(EdgeAt::SubPixel);
        eprintln!(
            "whole pixels: λ {l_px:.5}, {rms_px:.3} px; sub-pixel: λ {l_sub:.5}, {rms_sub:.3} px"
        );
        assert!(rms_sub < 0.5 * rms_px, "{rms_sub} vs {rms_px}");
        assert!(l_sub.abs() < 0.001, "{l_sub}");
        // And the same through `measure_quad`, which uses the refinement.
        let m = measure_quad(&img, &lens, quad).unwrap();
        assert!(m.rms_px < 0.5 * rms_px, "{m} vs {rms_px}");
    }

    /// The λ that two rounds of the fit give for `ideal` seen through a lens
    /// of `actual`, as `measure_known` does them but with the edge points
    /// placed as `at` says.
    fn fit_known_at(ideal: &RgbImage, actual: f32, start: f32, at: EdgeAt) -> f32 {
        let (w, h) = ideal.dimensions();
        let scale = w as f32 / 960.0;
        let real = IMX708_WIDE.with_lambda(actual).at(w, h, None);
        let seen = seen_through(ideal, actual);
        let [x0, y0, x1, y1] = PANEL.map(|v| v * scale);
        let quad = |lens: &Lens| {
            [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|p| lens.undistort(real.distort(p)))
        };
        let round = |lens: &Lens| {
            let sides = edge_sides_at(&seen, lens, quad(lens), at).unwrap();
            search_lambda(lens.lambda, |l| straightness(&sides, l))
        };
        let lens = IMX708_WIDE.with_lambda(start).at(w, h, None);
        round(&lens.with_lambda(round(&lens)))
    }

    /// Over lenses of known λ (barrel and pincushion) the λ the fit recovers
    /// is within 0.0006 RMS of the truth with sub-pixel edges; whole Canny
    /// pixels give 0.0016–0.0025 (docs/lens-lambda.md, "Sub-pixel edges").
    #[test]
    fn subpixel_edges_recover_the_true_lambda_to_0_0006_rms() {
        let ideal = synthetic_scene(1.0);
        // Barrel and pincushion, near and far from the starting λ.
        let truth = [-0.08, -0.0365, -0.0125, 0.01, 0.03, 0.07];
        // Each fit is seconds in a debug build: one thread per λ.
        let rms = |at: EdgeAt| {
            let sq: f32 = std::thread::scope(|s| {
                let jobs: Vec<_> = truth
                    .iter()
                    .map(|&t| {
                        let ideal = &ideal;
                        s.spawn(move || {
                            (fit_known_at(ideal, t, IMX708_WIDE.lambda, at) - t).powi(2)
                        })
                    })
                    .collect();
                jobs.into_iter().map(|j| j.join().unwrap()).sum()
            });
            (sq / truth.len() as f32).sqrt()
        };
        let (pixel, sub) = (rms(EdgeAt::Pixel), rms(EdgeAt::SubPixel));
        eprintln!("λ RMS error: whole pixels {pixel:.5}, sub-pixel {sub:.5}");
        assert!(sub < 0.0006, "sub-pixel λ RMS {sub} (whole pixels {pixel})");
        // The set does tell the two apart.
        assert!(pixel > 3.0 * sub, "whole pixels {pixel}, sub-pixel {sub}");
    }

    /// `subpixel_offset` moves the point to the vertex of the parabola
    /// through the Sobel magnitude at the pixel and its neighbours across the
    /// edge: along x for a vertical edge, along y for a horizontal one; at
    /// most half a pixel; none near the border or without a peak.
    #[test]
    fn subpixel_offset_is_the_parabola_vertex_across_the_edge() {
        let cols = |v: [u8; 8]| GrayImage::from_fn(8, 8, |x, _| image::Luma([v[x as usize]]));
        let rows = |v: [u8; 8]| GrayImage::from_fn(8, 8, |_, y| image::Luma([v[y as usize]]));
        // Sobel magnitudes at columns 3, 4, 5 are 240, 640, 400 (4 * the
        // difference of the columns beside): vertex 0.5 * (240 - 400) /
        // (240 - 1280 + 400) = 0.125.
        let edge = [0, 0, 0, 0, 60, 160, 160, 160];
        let (dx, dy) = subpixel_offset(&cols(edge), 4, 4);
        assert!((dx - 0.125).abs() < 1e-5 && dy == 0.0, "{dx} {dy}");
        let (dx, dy) = subpixel_offset(&rows(edge), 4, 4);
        assert!(dx == 0.0 && (dy - 0.125).abs() < 1e-5, "{dx} {dy}");
        // The mirrored edge moves the other way.
        let mirrored = [160, 160, 160, 60, 0, 0, 0, 0];
        let (dx, _) = subpixel_offset(&cols(mirrored), 3, 4);
        assert!((dx + 0.125).abs() < 1e-5, "{dx}");
        // A symmetric peak sits on the pixel.
        let (dx, _) = subpixel_offset(&cols([0, 0, 0, 0, 80, 160, 160, 160]), 4, 4);
        assert!(dx.abs() < 1e-5, "{dx}");
        // A lopsided one would put the vertex 3.5 px away: clamped to 0.5.
        let (dx, _) = subpixel_offset(&cols([0, 0, 0, 20, 100, 180, 200, 200]), 3, 4);
        assert_eq!(dx, 0.5);
        let (dx, _) = subpixel_offset(&cols([200, 200, 180, 100, 20, 0, 0, 0]), 4, 4);
        assert_eq!(dx, -0.5);
        // No peak (a constant gradient, or a pixel on a trough): no offset.
        let ramp = cols([0, 10, 20, 30, 40, 50, 60, 70]);
        assert_eq!(subpixel_offset(&ramp, 3, 4), (0.0, 0.0));
        let trough = cols([200, 200, 100, 0, 0, 100, 200, 200]);
        assert_eq!(subpixel_offset(&trough, 3, 4), (0.0, 0.0));
        // Too near the border for the neighbours' Sobel: 2 px is the least.
        let img = cols(edge);
        for (x, y) in [(1, 4), (6, 4), (4, 1), (4, 6), (0, 0), (7, 7)] {
            assert_eq!(subpixel_offset(&img, x, y), (0.0, 0.0), "{x} {y}");
        }
        assert_ne!(subpixel_offset(&img, 4, 2), (0.0, 0.0));
        assert_ne!(subpixel_offset(&img, 4, 5), (0.0, 0.0));
        assert_ne!(subpixel_offset(&rows(edge), 2, 4), (0.0, 0.0));
        assert_ne!(subpixel_offset(&rows(edge), 5, 4), (0.0, 0.0));
    }

    /// On an image with structure in both directions `subpixel_offset` is the
    /// parabola vertex of the Sobel magnitudes as an independent reference
    /// (3x3 kernels written as tables) computes them, at every pixel two or
    /// more from the border, in both the x and the y branch.
    #[test]
    fn subpixel_offset_matches_a_reference_sobel_on_a_textured_image() {
        let img = GrayImage::from_fn(17, 15, |x, y| {
            image::Luma([((x * x * 7 + y * y * 5 + x * y * 11 + x * 3 + y * 17) % 251) as u8])
        });
        let g = |x: i32, y: i32| img.get_pixel(x as u32, y as u32)[0] as f32;
        const KX: [[f32; 3]; 3] = [[-1.0, 0.0, 1.0], [-2.0, 0.0, 2.0], [-1.0, 0.0, 1.0]];
        const KY: [[f32; 3]; 3] = [[-1.0, -2.0, -1.0], [0.0, 0.0, 0.0], [1.0, 2.0, 1.0]];
        let grad = |x: i32, y: i32| {
            let (mut gx, mut gy) = (0.0, 0.0);
            for j in 0..3 {
                for i in 0..3 {
                    gx += KX[j][i] * g(x + i as i32 - 1, y + j as i32 - 1);
                    gy += KY[j][i] * g(x + i as i32 - 1, y + j as i32 - 1);
                }
            }
            (gx, gy)
        };
        let mag = |x: i32, y: i32| {
            let (gx, gy) = grad(x, y);
            (gx * gx + gy * gy).sqrt()
        };
        let (mut across_x, mut across_y, mut moved) = (0, 0, 0);
        for y in 2..13 {
            for x in 2..15 {
                let (gx, gy) = grad(x, y);
                let along_x = gx.abs() >= gy.abs();
                let (a, b, c) = if along_x {
                    (mag(x - 1, y), mag(x, y), mag(x + 1, y))
                } else {
                    (mag(x, y - 1), mag(x, y), mag(x, y + 1))
                };
                let curve = a - 2.0 * b + c;
                let t = if curve < 0.0 {
                    (0.5 * (a - c) / curve).clamp(-0.5, 0.5)
                } else {
                    0.0
                };
                let want = if along_x { (t, 0.0) } else { (0.0, t) };
                let got = subpixel_offset(&img, x as u32, y as u32);
                assert!(
                    (got.0 - want.0).abs() < 1e-4 && (got.1 - want.1).abs() < 1e-4,
                    "({x}, {y}): {got:?}, want {want:?}"
                );
                if along_x {
                    across_x += 1
                } else {
                    across_y += 1
                }
                if t != 0.0 {
                    moved += 1
                }
            }
        }
        // The image exercises both branches and mostly moves the point.
        assert!(
            across_x > 20 && across_y > 20 && moved > 40,
            "{across_x} {across_y} {moved}"
        );
    }

    /// A screen covering under 5 % of the frame is refused as such.
    #[test]
    fn measure_refuses_a_screen_under_five_percent_of_the_frame() {
        // 150x100 px in 960x720: 2.2 %.
        let err = measure_panel(960, 720, [400.0, 300.0, 550.0, 400.0]).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("under 5 %"), "{msg}");
        assert!(msg.contains("2.2 %"), "{msg}");
    }

    /// A screen of exactly 5 % of the frame is not "under" it: it goes on to
    /// the edge search (which finds nothing on a flat frame) rather than
    /// being refused for its size.
    #[test]
    fn a_screen_of_exactly_five_percent_is_not_refused_for_its_size() {
        // 50x20 px = 1000 px² in 200x100 = 20000 px²: 0.05, exactly.
        let frame = RgbImage::from_pixel(200, 100, Rgb([128, 128, 128]));
        let lens = IMX708_WIDE.with_lambda(0.0).at(200, 100, None);
        let quad = |w: f32| {
            [
                (10.0, 10.0),
                (10.0 + w, 10.0),
                (10.0 + w, 30.0),
                (10.0, 30.0),
            ]
        };
        let err = edge_sides_at(&frame, &lens, quad(50.0), EdgeAt::Pixel).unwrap_err();
        let msg = err.to_string();
        assert!(!msg.contains("covers only"), "{msg}");
        assert!(msg.contains("only 0 of the screen's sides"), "{msg}");
        // One pixel narrower is under it.
        let err = edge_sides_at(&frame, &lens, quad(49.0), EdgeAt::Pixel).unwrap_err();
        assert!(err.to_string().contains("covers only 4.9 %"), "{err}");
    }

    #[test]
    fn display_formats_all_fields() {
        let m = Measurement {
            lambda: -0.0365,
            rms_px: 0.5,
            rms_px_before: 2.25,
            rms_px_uncorrected: 7.0,
            points: 1234,
        };
        assert_eq!(
            m.to_string(),
            "λ -0.0365: screen edges straight to 0.50 px RMS (2.25 px before, 7.00 px uncorrected; 1234 edge points)"
        );
    }

    /// A frame narrower or lower than 2 px, or with a spread of less than 8
    /// grey levels, is turned away before screen detection; one just past
    /// each limit is not (it fails later, for another reason).
    #[test]
    fn measure_rejects_tiny_and_blank_frames_with_the_right_reason() {
        let stripes = |w: u32, h: u32| {
            RgbImage::from_fn(w, h, |x, y| {
                if (x + y) % 2 == 0 {
                    Rgb([0, 0, 0])
                } else {
                    Rgb([255, 255, 255])
                }
            })
        };
        // Grey 100, and 100 + spread in a block in the middle.
        let spread = |s: u8| {
            RgbImage::from_fn(640, 480, |x, y| {
                let v = if (200..440).contains(&x) && (150..330).contains(&y) {
                    100 + s
                } else {
                    100
                };
                Rgb([v, v, v])
            })
        };
        let reason = |img: &RgbImage| {
            let lens = IMX708_WIDE.at(img.width(), img.height(), None);
            match measure(img, &lens) {
                Ok(m) => panic!("measured {m}"),
                Err(e) => e.to_string(),
            }
        };
        const BLANK: &str = "blank or too small";
        for img in [
            stripes(1, 64),
            stripes(64, 1),
            stripes(1, 1),
            spread(0),
            spread(7),
        ] {
            let r = reason(&img);
            assert!(r.contains(BLANK), "{:?}: {r}", img.dimensions());
        }
        // Screen detection may panic on these (a 2 px frame is no frame it
        // is meant for); all that counts here is that the guard let them by.
        for img in [stripes(2, 64), stripes(64, 2), spread(8)] {
            let r = std::panic::catch_unwind(|| reason(&img));
            if let Ok(r) = r {
                assert!(!r.contains(BLANK), "{:?}: {r}", img.dimensions());
            }
        }
    }

    /// Exactly `MIN_POINTS` points are enough to be trimmed; one fewer is
    /// passed through as it is.
    #[test]
    fn trim_outliers_at_exactly_min_points() {
        let mut pts: Vec<Pt> = (0..MIN_POINTS - 1)
            .map(|i| (i as f32 * 0.05, 0.3))
            .collect();
        pts.push((0.7, 0.9));
        assert_eq!(pts.len(), MIN_POINTS);
        let kept = trim_outliers(pts.clone(), 0.0, 0.001);
        assert_eq!(kept, pts[..MIN_POINTS - 1]);
        pts.pop();
        assert_eq!(trim_outliers(pts.clone(), 0.0, 0.001), pts);
    }

    /// The limit is three times the median residual, so points that
    /// scatter about the line but follow it are kept.
    #[test]
    fn trim_outliers_keeps_noisy_but_straight_points() {
        // ±0.01 about y = 0.3 in a fixed, uneven pattern.
        let jitter = [
            0.0, 0.01, -0.007, 0.004, -0.01, 0.006, -0.002, 0.009, -0.005,
        ];
        let pts: Vec<Pt> = (0..60)
            .map(|i| (i as f32 * 0.01, 0.3 + jitter[i % jitter.len()]))
            .collect();
        let kept = trim_outliers(pts, 0.0, 0.001);
        assert!(kept.len() >= 55, "{}", kept.len());
    }

    /// A point inside the bands of two sides belongs to the nearer one.
    #[test]
    fn assign_side_takes_the_nearer_of_two_sides() {
        // A strip 10 px high: a point between top and bottom is in both bands.
        let strip = [
            (100.0, 200.0),
            (500.0, 200.0),
            (500.0, 210.0),
            (100.0, 210.0),
        ];
        assert_eq!(assign_side((300.0, 202.0), &strip, 10.0), Some(0));
        assert_eq!(assign_side((300.0, 208.0), &strip, 10.0), Some(2));
        // Halfway between them the first side keeps it.
        assert_eq!(assign_side((300.0, 205.0), &strip, 10.0), Some(0));
    }

    /// A side exactly 1 px long still has a direction and takes points.
    #[test]
    fn assign_side_keeps_a_side_of_exactly_a_pixel() {
        let corners = [
            (100.0, 200.0),
            (101.0, 200.0),
            (500.0, 500.0),
            (100.0, 500.0),
        ];
        assert_eq!(assign_side((100.5, 199.5), &corners, 10.0), Some(0));
    }

    /// Where λ makes no difference the search stays by the start: a grid
    /// point only replaces it by costing less, and the golden-section
    /// search on a flat cost ends at the top of its window.
    #[test]
    fn search_lambda_on_a_flat_cost_stays_by_the_start() {
        for start in [-0.0365f32, 0.0, -0.2] {
            let l = search_lambda(start, |_| 1.0);
            assert!((l - (start + GRID_STEP)).abs() < 1e-4, "{start}: {l}");
        }
    }

    /// Points exactly on a line all have a residual of 0, the limit then
    /// (with no minimum spread); none of them is dropped.
    #[test]
    fn trim_outliers_keeps_every_point_of_an_exact_line() {
        let pts: Vec<Pt> = (0..40).map(|i| (i as f32 * 0.01, 0.0)).collect();
        assert_eq!(trim_outliers(pts.clone(), 0.0, 0.0), pts);
    }

    /// A side shorter than 1 px has no direction; no point is put on it.
    #[test]
    fn assign_side_skips_a_side_shorter_than_a_pixel() {
        // Side 0 is half a pixel long; the point sits by its middle.
        let corners = [
            (100.0, 200.0),
            (100.5, 200.0),
            (500.0, 500.0),
            (100.0, 500.0),
        ];
        assert_eq!(assign_side((100.25, 199.0), &corners, 10.0), None);
    }

    /// The band is open: a point exactly `band` from the side is outside.
    #[test]
    fn assign_side_band_excludes_its_limit() {
        let corners = [
            (100.0, 200.0),
            (500.0, 200.0),
            (500.0, 500.0),
            (100.0, 500.0),
        ];
        assert_eq!(assign_side((300.0, 190.0), &corners, 10.0), None);
        assert_eq!(assign_side((300.0, 210.0), &corners, 10.0), None);
    }

    /// The edge threshold follows the frame's brightness: 1.33 times its
    /// median, so on a dim frame (median 40, threshold 53) a 27-level step
    /// between screen and desk is too faint to count and a 36-level step is
    /// not. (The mutants `1.33 + median` and `1.33 / median` lower the
    /// threshold to 41 and 25, where the faint screen's edges pass.)
    #[test]
    fn edge_threshold_scales_with_the_median_brightness() {
        let panel = [70.0f32, 80.0, 890.0, 620.0];
        let measure_step = |step: u8| {
            // A dark screen (the larger part of the frame, so its 40 is the
            // median) on a plain desk `step` brighter.
            let img = RgbImage::from_fn(960, 720, |x, y| {
                let (x, y) = (x as f32, y as f32);
                let inside = (panel[0]..panel[2]).contains(&x) && (panel[1]..panel[3]).contains(&y);
                let v = if inside { 40 } else { 40 + step };
                Rgb([v, v, v])
            });
            let lens = IMX708_WIDE.with_lambda(0.0).at(960, 720, None);
            let [x0, y0, x1, y1] = panel;
            measure_quad(&img, &lens, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
        };
        let err = measure_step(27).unwrap_err();
        assert!(err.to_string().contains("only 0 of"), "{err}");
        let m = measure_step(36).unwrap();
        assert!(m.lambda.abs() < 0.01, "{m}");
    }

    /// Corners given a few pixels off the edges still collect them: the
    /// band is 1.2 % of the measuring size (12 px at 1024), not its 4 px
    /// floor.
    #[test]
    fn edge_band_scales_with_frame_size() {
        let panel = [70.0, 80.0, 890.0, 620.0];
        let exact = measure_panel(960, 720, panel).unwrap();
        let img = panel_scene(960, 720, panel);
        let lens = IMX708_WIDE.with_lambda(0.0).at(960, 720, None);
        // Grown by 8 px on every side.
        let [x0, y0, x1, y1] = [62.0, 72.0, 898.0, 628.0];
        let off = measure_quad(&img, &lens, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]).unwrap();
        let ratio = off.points as f32 / exact.points as f32;
        assert!((0.9..=1.1).contains(&ratio), "{off}, exact {exact}");
    }
}
