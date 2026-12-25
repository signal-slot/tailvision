//! Screen-region luma extraction for the glitch finder (`src/glitch.rs`).
//!
//! The glitch finder compares consecutive camera frames of the region around
//! the LCD, so it needs one small 8-bit luma image per frame: the screen
//! region, box-filtered down to at most [`Options::default()`] (320x240),
//! aspect kept. This module does that from a raw luma plane — the Y plane of
//! NV12 (LicheeRV's VPSS), NV21 or YUV420 (rpicam-vid) — with a stride that
//! may be wider than the image.
//!
//! The region is either an axis-aligned rectangle `[x0, y0, x1, y1]` (the
//! same meaning as `take_screenshot`'s `region`) or a four-point quad in the
//! order `src/screen.rs` uses for detected screens (TL, TR, BR, BL). Region
//! coordinates may belong to a different frame size than the plane — the
//! detector runs on the full 2304x1296 frame while the analysis stream is
//! 1152x648 — and `extract` scales them with `coord`.
//!
//! A quad is sampled either as its bounding box (cheap, includes some
//! background) or perspective-warped to a rectangle with `warp_quad`: a 3x3
//! homography solved once per frame in f64, then sampled per pixel in integer
//! fixed point (bilinear, black outside the quad).
//!
//! Performance: nothing is allocated per frame — the caller passes a reusable
//! output buffer — and the rectangle path is pure integer (16.16 fixed-point
//! box sums, no floating point in any loop) so it runs fast on the LicheeRV
//! Nano's 1 GHz C906 core at 60 fps. The quad warp's only floating point is
//! the one 8x8 solve per frame.
//!
//! Output sizing never upscales: a region smaller than the maximum is copied
//! 1:1, so the analysis stream's own resolution caps the detail. Frames of
//! the same region always come out the same size, which is what the glitch
//! finder needs to diff them.

use anyhow::{Result, bail};

/// An 8-bit luma plane: the Y plane of NV12 / NV21 / YUV420, whatever stride
/// it has. `stride` is the distance in bytes between the starts of two rows
/// and must be at least `width`.
#[derive(Debug, Clone, Copy)]
pub struct YPlane<'a> {
    pub data: &'a [u8],
    pub width: u32,
    pub height: u32,
    pub stride: u32,
}

impl<'a> YPlane<'a> {
    /// Builds and validates a plane: `data` must hold at least `stride *
    /// height` bytes and `stride` must be at least `width`.
    pub fn new(data: &'a [u8], width: u32, height: u32, stride: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            bail!("luma plane of size {width}x{height}");
        }
        if stride < width {
            bail!("stride {stride} is shorter than a {width}-pixel row");
        }
        let need = stride as usize * height as usize;
        if data.len() < need {
            bail!(
                "short luma plane: {} bytes for {width}x{height} at stride {stride}",
                data.len()
            );
        }
        Ok(Self {
            data,
            width,
            height,
            stride,
        })
    }

    /// The `width` luma bytes of row `y`.
    pub fn row(&self, y: u32) -> &'a [u8] {
        let start = y as usize * self.stride as usize;
        &self.data[start..start + self.width as usize]
    }
}

/// The part of the frame to extract, in the coordinates of some frame size
/// (passed to [`extract`] as `coord`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Region {
    /// Axis-aligned `[x0, y0, x1, y1]`, like `take_screenshot`'s `region`.
    Rect([f32; 4]),
    /// Four corners TL, TR, BR, BL — the order `screen::Quad` uses.
    Quad([(f32, f32); 4]),
}

impl Region {
    /// Moves the coordinates from one frame size to another, e.g. corners
    /// detected on a 2304x1296 frame applied to a 1152x648 analysis stream.
    /// A `from` side of zero cannot be scaled and leaves the region as it is;
    /// [`extract`] rejects such a coordinate frame outright.
    pub fn rescale(self, from: (u32, u32), to: (u32, u32)) -> Region {
        if from == to || from.0 == 0 || from.1 == 0 {
            return self;
        }
        let sx = to.0 as f32 / from.0 as f32;
        let sy = to.1 as f32 / from.1 as f32;
        match self {
            Region::Rect(r) => Region::Rect([r[0] * sx, r[1] * sy, r[2] * sx, r[3] * sy]),
            Region::Quad(q) => Region::Quad(q.map(|(x, y)| (x * sx, y * sy))),
        }
    }
}

/// How large and in what shape the extracted luma image comes out.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Longest the output may be in pixels; the region's aspect is kept and
    /// the region is never upscaled.
    pub max_width: u32,
    pub max_height: u32,
    /// For a [`Region::Quad`]: perspective-warp it to a rectangle instead of
    /// sampling its bounding box.
    pub warp_quad: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_width: 320,
            max_height: 240,
            warp_quad: false,
        }
    }
}

/// The caller's reusable output buffer: `extract` writes `height` rows of
/// `width` bytes at `stride` bytes apart. Size it for the largest output you
/// expect (`max_width` x `max_height` is always enough).
pub struct OutBuffer<'a> {
    pub data: &'a mut [u8],
    pub stride: usize,
}

/// Output size for a region of `rw` x `rh` pixels: the largest whole-pixel
/// size that fits `max_width` x `max_height`, aspect kept, never upscaled.
/// The small epsilon keeps the axis that sets the scale at exactly the
/// maximum despite floating-point rounding.
fn output_size(rw: u32, rh: u32, max_width: u32, max_height: u32) -> (u32, u32) {
    let rw = rw.max(1) as f64;
    let rh = rh.max(1) as f64;
    let s = (max_width.max(1) as f64 / rw)
        .min(max_height.max(1) as f64 / rh)
        .min(1.0);
    let w = ((rw * s + 1e-3).floor() as u32)
        .min(max_width.max(1))
        .max(1);
    let h = ((rh * s + 1e-3).floor() as u32)
        .min(max_height.max(1))
        .max(1);
    (w, h)
}

/// Extracts the region of `plane` as a box-filtered luma image into `out`,
/// and returns its `(width, height)`.
///
/// `coord` is the frame size the region's coordinates belong to (both sides
/// positive); it is scaled to the plane's size automatically. Region
/// coordinates are clamped to the plane; a region that ends up empty, a
/// non-finite region coordinate, or a `coord` with a zero side is an error.
pub fn extract(
    plane: &YPlane<'_>,
    region: Region,
    coord: (u32, u32),
    opts: &Options,
    out: &mut OutBuffer<'_>,
) -> Result<(u32, u32)> {
    if coord.0 == 0 || coord.1 == 0 {
        let (cw, ch) = coord;
        bail!("region coordinates are for a {cw}x{ch} frame; both sides must be positive");
    }
    let region = region.rescale(coord, (plane.width, plane.height));
    check_out(out, opts)?;
    match region {
        Region::Rect(r) => {
            let (x0, y0, x1, y1) = rect_bounds(r, plane.width, plane.height)?;
            box_filter(plane, x0, y0, x1, y1, opts, out)
        }
        Region::Quad(q) => {
            // Checked here, before both quad paths: the bounding-box path's
            // min/max skip NaN and rounding turns an infinity into the frame
            // edge, so a non-finite corner would pass through unnoticed.
            check_quad_finite(&q)?;
            if opts.warp_quad {
                quad_warp(plane, q, opts, out)
            } else {
                let (x0, y0, x1, y1) = quad_bounds(q);
                let (x0, y0, x1, y1) = clamp_bounds(x0, y0, x1, y1, plane.width, plane.height);
                if x1 <= x0 || y1 <= y0 {
                    bail!("the quad's bounding box is empty or outside the frame");
                }
                box_filter(plane, x0, y0, x1, y1, opts, out)
            }
        }
    }
}

/// An error unless every quad corner coordinate is finite.
fn check_quad_finite(q: &[(f32, f32); 4]) -> Result<()> {
    if !q.iter().all(|&(x, y)| x.is_finite() && y.is_finite()) {
        bail!("quad holds a non-finite coordinate");
    }
    Ok(())
}

fn check_out(out: &OutBuffer<'_>, opts: &Options) -> Result<()> {
    let max_w = opts.max_width.max(1) as usize;
    let max_h = opts.max_height.max(1) as usize;
    if out.stride < max_w {
        bail!(
            "output stride {} is shorter than the {}-pixel maximum width",
            out.stride,
            max_w
        );
    }
    if out.data.len() < out.stride * max_h {
        bail!(
            "output buffer holds {} bytes; at stride {} that is fewer than the {}x{} maximum",
            out.data.len(),
            out.stride,
            max_w,
            max_h
        );
    }
    Ok(())
}

/// The rectangle in whole plane pixels, scaled and clamped to the frame; an
/// error when it is empty, outside the frame, or holds a non-finite
/// coordinate.
fn rect_bounds(r: [f32; 4], width: u32, height: u32) -> Result<(i64, i64, i64, i64)> {
    if !r.iter().all(|v| v.is_finite()) {
        bail!(
            "region [{}, {}, {}, {}] holds a non-finite coordinate",
            r[0],
            r[1],
            r[2],
            r[3]
        );
    }
    let (x0, x1) = (r[0].min(r[2]), r[0].max(r[2]));
    let (y0, y1) = (r[1].min(r[3]), r[1].max(r[3]));
    let clamp = |v: f32, n: u32| (v.round() as i64).clamp(0, n as i64);
    let (x0, x1) = (clamp(x0, width), clamp(x1, width));
    let (y0, y1) = (clamp(y0, height), clamp(y1, height));
    if x1 <= x0 || y1 <= y0 {
        bail!(
            "region [{}, {}, {}, {}] is empty or outside the {}x{} frame",
            r[0],
            r[1],
            r[2],
            r[3],
            width,
            height
        );
    }
    Ok((x0, y0, x1, y1))
}

/// The quad's bounding box in whole pixels (not clamped).
fn quad_bounds(q: [(f32, f32); 4]) -> (i64, i64, i64, i64) {
    let xs = q.iter().map(|p| p.0);
    let ys = q.iter().map(|p| p.1);
    let (min_x, max_x) = (
        xs.clone().fold(f32::INFINITY, f32::min),
        xs.fold(f32::NEG_INFINITY, f32::max),
    );
    let (min_y, max_y) = (
        ys.clone().fold(f32::INFINITY, f32::min),
        ys.fold(f32::NEG_INFINITY, f32::max),
    );
    (
        min_x.round() as i64,
        min_y.round() as i64,
        max_x.round() as i64,
        max_y.round() as i64,
    )
}

fn clamp_bounds(
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    width: u32,
    height: u32,
) -> (i64, i64, i64, i64) {
    let (x0, x1) = (x0.clamp(0, width as i64), x1.clamp(0, width as i64));
    let (y0, y1) = (y0.clamp(0, height as i64), y1.clamp(0, height as i64));
    (x0, y0, x1, y1)
}

/// Box-filters the plane rectangle `[x0, y0, x1, y1)` into `out`.
///
/// Every output pixel is the area-weighted mean of the source pixels it
/// covers, computed in 16.16 fixed point: the output grid maps onto the
/// region with integer steps of 1/65536 px, each covered source pixel gets a
/// 16.16 weight from how much of it the box overlaps, and the interior of a
/// box (all pixels fully covered) is summed as plain bytes and multiplied by
/// the full weight once. No floating point, no allocation.
fn box_filter(
    plane: &YPlane<'_>,
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    opts: &Options,
    out: &mut OutBuffer<'_>,
) -> Result<(u32, u32)> {
    let (rw, rh) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let (ow, oh) = output_size(rw, rh, opts.max_width, opts.max_height);
    if out.stride < ow as usize || out.data.len() < (oh as usize - 1) * out.stride + ow as usize {
        bail!("output buffer too small for {ow}x{oh}");
    }
    let sx = ((x1 - x0) << 16) / ow as i64;
    let sy = ((y1 - y0) << 16) / oh as i64;
    let x_base = x0 << 16;
    let y_base = y0 << 16;
    for oy in 0..oh {
        let y0f = y_base + oy as i64 * sy;
        let y1f = y0f + sy;
        let ya = y0f >> 16;
        let yb = (y1f - 1) >> 16;
        for ox in 0..ow {
            let x0f = x_base + ox as i64 * sx;
            let x1f = x0f + sx;
            let xa = x0f >> 16;
            let xb = (x1f - 1) >> 16;
            let xs = x0f.max(xa << 16);
            let xe = x1f.min((xb + 1) << 16);
            // Pixels fully covered by the box: [first_full, last_full].
            let first_full = (xs + 65535) >> 16;
            let last_full = (xe >> 16) - 1;
            let mut col: u64 = 0;
            for y in ya..=yb {
                let row_bytes = plane.row(y as u32);
                let wy = y1f.min((y + 1) << 16) - y0f.max(y << 16);
                let mut row: u64 = 0;
                if first_full <= last_full {
                    let mut sum: u32 = 0;
                    for x in first_full..=last_full {
                        sum += row_bytes[x as usize] as u32;
                    }
                    row += sum as u64 * 65536;
                    if xs > xa << 16 && xa < first_full {
                        let w = (xe.min((xa + 1) << 16) - xs) as u64;
                        row += row_bytes[xa as usize] as u64 * w;
                    }
                    if xe > (last_full + 1) << 16 && last_full < xb {
                        let w = (xe - ((last_full + 1) << 16)) as u64;
                        row += row_bytes[xb as usize] as u64 * w;
                    }
                } else {
                    // No fully covered pixel: at most two partial ones.
                    for x in xa..=xb {
                        let w = (x1f.min((x + 1) << 16) - x0f.max(x << 16)) as u64;
                        row += row_bytes[x as usize] as u64 * w;
                    }
                }
                col += wy as u64 * row;
            }
            let total = ((x1f - x0f) * (y1f - y0f)) as u64;
            let value = ((col + total / 2) / total).min(255) as u8;
            out.data[oy as usize * out.stride + ox as usize] = value;
        }
    }
    Ok((ow, oh))
}

/// Perspectively warps the quad into `out` as a rectangle of the quad's
/// natural size (the longer of each pair of opposite sides), fitted to the
/// maximum without upscaling.
///
/// The homography maps output pixels to quad corners in the plane; it is
/// solved once in f64 (an 8x8 linear system), scaled to integers of 2^32 and
/// then sampled per pixel with integer arithmetic only: two divisions per
/// output pixel for the fixed-point coordinate, bilinear weights in Q8, and
/// 0 (black) where the mapping leaves the plane.
fn quad_warp(
    plane: &YPlane<'_>,
    q: [(f32, f32); 4],
    opts: &Options,
    out: &mut OutBuffer<'_>,
) -> Result<(u32, u32)> {
    // Corners are checked finite by `extract`, before either quad path.
    let d = |a: (f32, f32), b: (f32, f32)| {
        (((a.0 - b.0) as f64).powi(2) + ((a.1 - b.1) as f64).powi(2)).sqrt()
    };
    // TL, TR, BR, BL: width is the longer horizontal side, height the longer
    // vertical one, like screen.rs's natural output size.
    let nw = d(q[2], q[3]).max(d(q[1], q[0]));
    let nh = d(q[1], q[2]).max(d(q[0], q[3]));
    if !(nw.is_finite() && nh.is_finite()) || nw < 1.0 || nh < 1.0 {
        bail!("the quad is degenerate (zero area or collinear corners)");
    }
    let (ow, oh) = output_size(nw as u32, nh as u32, opts.max_width, opts.max_height);
    if out.stride < ow as usize || out.data.len() < (oh as usize - 1) * out.stride + ow as usize {
        bail!("output buffer too small for {ow}x{oh}");
    }
    let dst = [
        (0.0, 0.0),
        (ow as f64 - 1.0, 0.0),
        (ow as f64 - 1.0, oh as f64 - 1.0),
        (0.0, oh as f64 - 1.0),
    ];
    let src: [(f64, f64); 4] = q.map(|p| (p.0 as f64, p.1 as f64));
    let h = homography(&dst, &src).ok_or_else(|| anyhow::anyhow!("the quad is degenerate"))?;
    // Scale to integers of 2^32: the largest entry becomes 2^32 (max_abs is
    // at least 1 for the implicit h22 = 1). The numerator below is at most
    // 2^32 * (u + v + 1) * 65536, inside i64 while u + v + 1 < 2^15 — far
    // above any output the defaults or a sensible Options ask for.
    let max_abs = h.iter().fold(1.0f64, |m, v| m.max(v.abs()));
    let scale = (1i64 << 32) as f64 / max_abs;
    let mut m: [i64; 9] = [0; 9];
    for (i, slot) in m.iter_mut().enumerate() {
        *slot = if i < 8 {
            (h[i] * scale).round() as i64
        } else {
            // The implicit h22 = 1, scaled like the rest.
            scale.round() as i64
        };
    }
    let [m00, m01, m02, m10, m11, m12, m20, m21, m22] = m;
    // The denominator must stay positive over the whole output: it flips sign
    // only outside the quad's plane, and a convex quad maps the rectangle
    // onto itself, so checking the four corners is enough.
    for (u, v) in dst.iter().copied() {
        let den = m20 * u as i64 + m21 * v as i64 + m22;
        if den <= 0 {
            bail!("the quad's corners are wound backwards or degenerate");
        }
    }
    let stride = plane.stride as usize;
    for oy in 0..oh {
        let v = oy as i64;
        for ox in 0..ow {
            let u = ox as i64;
            let den = m20 * u + m21 * v + m22;
            let xf = ((m00 * u + m01 * v + m02) * 65536 + den / 2) / den;
            let yf = ((m10 * u + m11 * v + m12) * 65536 + den / 2) / den;
            out.data[oy as usize * out.stride + ox as usize] =
                sample_bilinear(plane, stride, xf, yf);
        }
    }
    Ok((ow, oh))
}

/// Bilinear sample at fixed-point coordinates (16.16, may be negative or out
/// of the plane); 0 where the sample point leaves the plane.
fn sample_bilinear(plane: &YPlane<'_>, stride: usize, xf: i64, yf: i64) -> u8 {
    let xi = xf >> 16;
    let yi = yf >> 16;
    if xi < 0 || yi < 0 || xi + 1 >= plane.width as i64 || yi + 1 >= plane.height as i64 {
        return 0;
    }
    let fx = ((xf & 65535) >> 8) as u32;
    let fy = ((yf & 65535) >> 8) as u32;
    let p00 = plane.data[(yi * stride as i64 + xi) as usize] as u32;
    let p10 = plane.data[(yi * stride as i64 + xi + 1) as usize] as u32;
    let p01 = plane.data[((yi + 1) * stride as i64 + xi) as usize] as u32;
    let p11 = plane.data[((yi + 1) * stride as i64 + xi + 1) as usize] as u32;
    // The Q8 fractions multiply out to Q16 weights summing to 2^16.
    let w00 = (256 - fx) * (256 - fy);
    let w10 = fx * (256 - fy);
    let w01 = (256 - fx) * fy;
    let w11 = fx * fy;
    let v = w00 * p00 + w10 * p10 + w01 * p01 + w11 * p11;
    ((v + (1 << 15)) >> 16).min(255) as u8
}

/// Solves for the projective map taking each `dst` point to the matching
/// `src` point: `x = (a u + b v + c) / (g u + h v + 1)`,
/// `y = (d u + e v + f) / (g u + h v + 1)`, with `[a, b, c, d, e, f, g, h]`
/// the returned order. `None` when the four points are degenerate.
fn homography(dst: &[(f64, f64); 4], src: &[(f64, f64); 4]) -> Option<[f64; 8]> {
    // 8x8 system, one pair of equations per point pair.
    let mut a = [[0f64; 9]; 8];
    for (i, ((u, v), (x, y))) in dst.iter().zip(src).enumerate() {
        let (u, v, x, y) = (*u, *v, *x, *y);
        a[i] = [u, v, 1.0, 0.0, 0.0, 0.0, -u * x, -v * x, x];
        a[i + 4] = [0.0, 0.0, 0.0, u, v, 1.0, -u * y, -v * y, y];
    }
    // Gaussian elimination with partial pivoting.
    for col in 0..8 {
        let pivot = (col..8).max_by(|&r1, &r2| a[r1][col].abs().total_cmp(&a[r2][col].abs()))?;
        if a[pivot][col].abs() < 1e-9 {
            return None;
        }
        a.swap(col, pivot);
        let p = a[col][col];
        for r in (col + 1)..8 {
            let f = a[r][col] / p;
            if f != 0.0 {
                for c in col..9 {
                    a[r][c] -= f * a[col][c];
                }
            }
        }
    }
    let mut h = [0f64; 8];
    for r in (0..8).rev() {
        let mut acc = a[r][8];
        for c in (r + 1)..8 {
            acc -= a[r][c] * h[c];
        }
        h[r] = acc / a[r][r];
    }
    Some(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference area-weighted mean of a rectangle, in f64, for checking the
    /// integer box filter against something independent. Returns the output
    /// size and one value per output pixel.
    fn ref_box_mean(
        data: &[u8],
        stride: usize,
        region: [i64; 4],
        max: (u32, u32),
    ) -> (usize, usize, Vec<f64>) {
        let [x0, y0, x1, y1] = region;
        let (max_width, max_height) = max;
        let (rw, rh) = ((x1 - x0) as f64, (y1 - y0) as f64);
        let s = (max_width as f64 / rw).min(max_height as f64 / rh).min(1.0);
        let ow = ((rw * s + 1e-3).floor() as usize).max(1);
        let oh = ((rh * s + 1e-3).floor() as usize).max(1);
        let sx = rw / ow as f64;
        let sy = rh / oh as f64;
        let mut vals = Vec::new();
        for oy in 0..oh {
            for ox in 0..ow {
                let (bx0, bx1) = (
                    x0 as f64 + ox as f64 * sx,
                    x0 as f64 + (ox as f64 + 1.0) * sx,
                );
                let (by0, by1) = (
                    y0 as f64 + oy as f64 * sy,
                    y0 as f64 + (oy as f64 + 1.0) * sy,
                );
                let mut sum = 0.0;
                let mut wsum = 0.0;
                for y in (by0.floor() as i64)..(by1.ceil() as i64) {
                    for x in (bx0.floor() as i64)..(bx1.ceil() as i64) {
                        let wx = (bx1.min(x as f64 + 1.0) - bx0.max(x as f64)).max(0.0);
                        let wy = (by1.min(y as f64 + 1.0) - by0.max(y as f64)).max(0.0);
                        let p = data[(y * stride as i64 + x) as usize] as f64;
                        sum += p * wx * wy;
                        wsum += wx * wy;
                    }
                }
                vals.push(sum / wsum);
            }
        }
        (ow, oh, vals)
    }

    fn plane_of(w: u32, h: u32, stride: u32, mut f: impl FnMut(u32, u32) -> u8) -> Vec<u8> {
        let mut v = vec![0u8; stride as usize * h as usize];
        for y in 0..h {
            for x in 0..w {
                v[(y * stride + x) as usize] = f(x, y);
            }
        }
        v
    }

    #[test]
    fn stride_wider_than_width_samples_the_right_pixels() {
        // 8x6 plane in a stride-12 buffer: the pad bytes must be ignored.
        let (w, h, stride) = (8u32, 6u32, 12u32);
        let data = plane_of(w, h, stride, |x, y| ((x * 7 + y * 13) % 251) as u8);
        let plane = YPlane::new(&data, w, h, stride).unwrap();
        let mut buf = [0u8; 320 * 240];
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let (ow, oh) = extract(
            &plane,
            Region::Rect([0.0, 0.0, 8.0, 6.0]),
            (w, h),
            &Options::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!((ow, oh), (8, 6));
        for y in 0..h {
            for x in 0..w {
                assert_eq!(
                    out.data[(y * 320 + x) as usize],
                    ((x * 7 + y * 13) % 251) as u8,
                    "pixel ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn odd_sizes_copy_one_to_one_and_downscale_by_whole_boxes() {
        // 7x5 gradient, region = whole frame: no upscale, values preserved.
        let (w, h) = (7u32, 5u32);
        let data = plane_of(w, h, w, |x, y| ((x * 31 + y * 57) % 256) as u8);
        let plane = YPlane::new(&data, w, h, w).unwrap();
        let mut buf = [0u8; 320 * 240];
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let (ow, oh) = extract(
            &plane,
            Region::Rect([0.0, 0.0, 7.0, 5.0]),
            (w, h),
            &Options::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!((ow, oh), (7, 5));
        for y in 0..5 {
            assert_eq!(
                &out.data[y * 320..y * 320 + 7],
                &data[y * 7..y * 7 + 7],
                "row {y}"
            );
        }

        // 9x7 region downscaled to at most 4x4: box means, matching an
        // independent f64 reference within a rounding step.
        let (w, h) = (9u32, 7u32);
        let data = plane_of(w, h, w, |x, y| ((x * 97 + y * 31) % 256) as u8);
        let plane = YPlane::new(&data, w, h, w).unwrap();
        let opts = Options {
            max_width: 4,
            max_height: 4,
            ..Options::default()
        };
        let mut buf = [0u8; 320 * 240];
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let (ow, oh) = extract(
            &plane,
            Region::Rect([0.0, 0.0, 9.0, 7.0]),
            (w, h),
            &opts,
            &mut out,
        )
        .unwrap();
        let (row, oh2, vals) = ref_box_mean(&data, w as usize, [0, 0, 9, 7], (4, 4));
        assert_eq!((ow as usize, oh as usize), (row, oh2));
        assert_eq!(ow, 4);
        assert_eq!(oh, 3);
        for (i, v) in vals.iter().enumerate() {
            let got = out.data[(i / 4) * 320 + i % 4];
            assert!(
                (got as f64 - v).abs() <= 1.0,
                "output {i}: got {got}, want ~{v}"
            );
        }
    }

    #[test]
    fn region_is_clamped_at_the_frame_edges() {
        let (w, h) = (16u32, 12u32);
        let data = plane_of(w, h, w, |x, y| ((x * 11 + y * 29) % 256) as u8);
        let plane = YPlane::new(&data, w, h, w).unwrap();
        let mut buf = [0u8; 320 * 240];
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        // Region hangs off every edge: clamped to the whole frame.
        let (ow, oh) = extract(
            &plane,
            Region::Rect([-5.0, -3.0, 100.0, 100.0]),
            (w, h),
            &Options::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!((ow, oh), (16, 12));
        for y in 0..12 {
            assert_eq!(
                &out.data[y * 320..y * 320 + 16],
                &data[y * 16..y * 16 + 16],
                "row {y}"
            );
        }

        // Region only partly inside.
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let (ow, oh) = extract(
            &plane,
            Region::Rect([-4.0, 2.0, 20.0, 8.0]),
            (w, h),
            &Options::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!((ow, oh), (16, 6));
        for y in 0..6 {
            for x in 0..16 {
                assert_eq!(
                    out.data[(y * 320 + x) as usize],
                    data[((y + 2) * 16 + x) as usize]
                );
            }
        }

        // Region entirely outside: an error, not a panic.
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let e = extract(
            &plane,
            Region::Rect([100.0, 100.0, 120.0, 110.0]),
            (w, h),
            &Options::default(),
            &mut out,
        )
        .err();
        assert!(e.is_some());
    }

    #[test]
    fn coordinates_scale_between_frame_sizes() {
        // A 320x180 analysis plane whose region coordinates come from the
        // 640x360 frame the detector ran on.
        let (pw, ph) = (320u32, 180u32);
        let (cw, ch) = (640u32, 360u32);
        let data = plane_of(pw, ph, pw, |x, y| ((x * 13 + y * 41) % 256) as u8);
        let plane = YPlane::new(&data, pw, ph, pw).unwrap();
        let mut buf = [0u8; 320 * 240];
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        // [64, 36, 256, 144] at 640x360 is [32, 18, 128, 72] at 320x180.
        let (ow, oh) = extract(
            &plane,
            Region::Rect([64.0, 36.0, 256.0, 144.0]),
            (cw, ch),
            &Options::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!((ow, oh), (96, 54));
        for y in 0..54 {
            for x in 0..96 {
                assert_eq!(
                    out.data[(y * 320 + x) as usize],
                    data[(((y + 18) * 320) + (x + 32)) as usize]
                );
            }
        }
        // And the standalone helper agrees.
        let r = Region::Rect([64.0, 36.0, 256.0, 144.0]).rescale((cw, ch), (pw, ph));
        assert_eq!(r, Region::Rect([32.0, 18.0, 128.0, 72.0]));
    }

    #[test]
    fn quad_warp_of_a_checkerboard_lands_on_the_right_pixels() {
        // 64x64 checkerboard, 8 px cells. An axis-aligned quad over [16, 48)
        // warps back to that sub-image: the corners map exactly (output (0, 0)
        // is source (16, 16)) and every pixel matches an independent f64 warp
        // of the same quad. The mapping is corner-to-corner like screen.rs's
        // rectify, so output pixel i sits at source 16 + i * 32/31 — a
        // sub-pixel stretch, not a literal copy.
        let (w, h) = (64u32, 64u32);
        let check = |x: u32, y: u32| ((x / 8) + (y / 8)).is_multiple_of(2) as u8 * 255;
        let data = plane_of(w, h, w, check);
        let plane = YPlane::new(&data, w, h, w).unwrap();
        let quad = [(16.0, 16.0), (48.0, 16.0), (48.0, 48.0), (16.0, 48.0)];
        let opts = Options {
            max_width: 64,
            max_height: 64,
            warp_quad: true,
        };
        let mut buf = [0u8; 320 * 240];
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let (ow, oh) = extract(&plane, Region::Quad(quad), (w, h), &opts, &mut out).unwrap();
        // Natural size 32x32 fits the maximum, so the output is 32x32.
        assert_eq!((ow, oh), (32, 32));
        // The TL corner maps exactly onto source (16, 16).
        assert_eq!(out.data[0], check(16, 16));
        let dst = [
            (0.0, 0.0),
            (ow as f64 - 1.0, 0.0),
            (ow as f64 - 1.0, oh as f64 - 1.0),
            (0.0, oh as f64 - 1.0),
        ];
        let src: [(f64, f64); 4] = quad.map(|p| (p.0 as f64, p.1 as f64));
        let m = homography(&dst, &src).unwrap();
        for oy in 0..oh {
            for ox in 0..ow {
                let den = m[6] * ox as f64 + m[7] * oy as f64 + 1.0;
                let xf = (m[0] * ox as f64 + m[1] * oy as f64 + m[2]) / den;
                let yf = (m[3] * ox as f64 + m[4] * oy as f64 + m[5]) / den;
                let want = bilinear_ref(&data, w, h, w as usize, xf, yf);
                let got = out.data[(oy * 320 + ox) as usize];
                assert!(
                    (got as i64 - want).abs() <= 2,
                    "pixel ({ox}, {oy}): got {got}, want ~{want}"
                );
            }
        }
    }

    #[test]
    fn quad_warp_of_a_perspective_quad_matches_a_float_reference() {
        // Horizontal stripes, a tilted quad, and an independent f64 warp of
        // the same quad to compare the fixed-point one against.
        let (w, h) = (64u32, 48u32);
        let stripes = |x: u32, _y: u32| (x / 4).is_multiple_of(2) as u8 * 255;
        let data = plane_of(w, h, w, stripes);
        let plane = YPlane::new(&data, w, h, w).unwrap();
        let quad = [(8.0, 8.0), (56.0, 12.0), (52.0, 40.0), (4.0, 36.0)];
        let opts = Options {
            max_width: 32,
            max_height: 32,
            warp_quad: true,
        };
        let mut buf = [0u8; 320 * 240];
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let (ow, oh) = extract(&plane, Region::Quad(quad), (w, h), &opts, &mut out).unwrap();
        assert!(ow > 0 && oh > 0 && ow <= 32 && oh <= 32);

        // Independent f64 reference warp, using the size extract returned.
        let dst = [
            (0.0, 0.0),
            (ow as f64 - 1.0, 0.0),
            (ow as f64 - 1.0, oh as f64 - 1.0),
            (0.0, oh as f64 - 1.0),
        ];
        let src: [(f64, f64); 4] = quad.map(|p| (p.0 as f64, p.1 as f64));
        let m = homography(&dst, &src).unwrap();
        for oy in 0..oh {
            for ox in 0..ow {
                let den = m[6] * ox as f64 + m[7] * oy as f64 + 1.0;
                let xf = (m[0] * ox as f64 + m[1] * oy as f64 + m[2]) / den;
                let yf = (m[3] * ox as f64 + m[4] * oy as f64 + m[5]) / den;
                let want = bilinear_ref(&data, w, h, w as usize, xf, yf);
                let got = out.data[oy as usize * 320 + ox as usize];
                assert!(
                    (got as i64 - want).abs() <= 4,
                    "pixel ({ox}, {oy}): got {got}, want ~{want}"
                );
            }
        }
    }

    /// f64 bilinear reference sampler for the warp test.
    fn bilinear_ref(data: &[u8], w: u32, h: u32, stride: usize, xf: f64, yf: f64) -> i64 {
        let xi = xf.floor() as i64;
        let yi = yf.floor() as i64;
        let fx = xf - xi as f64;
        let fy = yf - yi as f64;
        let px = |x: i64, y: i64| -> f64 {
            if x < 0 || y < 0 || x as u32 >= w || y as u32 >= h {
                0.0
            } else {
                data[(y * stride as i64 + x) as usize] as f64
            }
        };
        let v = (1.0 - fx) * (1.0 - fy) * px(xi, yi)
            + fx * (1.0 - fy) * px(xi + 1, yi)
            + (1.0 - fx) * fy * px(xi, yi + 1)
            + fx * fy * px(xi + 1, yi + 1);
        v.round() as i64
    }

    #[test]
    fn quad_without_warp_uses_its_bounding_box() {
        let (w, h) = (32u32, 32u32);
        let data = plane_of(w, h, w, |x, y| ((x * 5 + y * 3) % 256) as u8);
        let plane = YPlane::new(&data, w, h, w).unwrap();
        let quad = [(4.0, 6.0), (24.0, 2.0), (28.0, 26.0), (8.0, 30.0)];
        let mut buf = [0u8; 320 * 240];
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let (ow, oh) = extract(
            &plane,
            Region::Quad(quad),
            (w, h),
            &Options::default(),
            &mut out,
        )
        .unwrap();
        // Bounding box [4, 2, 28, 30): 24x28, no upscale, no downscale.
        assert_eq!((ow, oh), (24, 28));
        for y in 0..28 {
            for x in 0..24 {
                assert_eq!(
                    out.data[(y * 320 + x) as usize],
                    data[(((y + 2) * 32) + (x + 4)) as usize]
                );
            }
        }
    }

    #[test]
    fn degenerate_inputs_are_errors_not_panics() {
        let data = vec![0u8; 8 * 8];
        let plane = YPlane::new(&data, 8, 8, 8).unwrap();
        let mut buf = [0u8; 320 * 240];
        // Collinear quad corners.
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let e = extract(
            &plane,
            Region::Quad([(0.0, 0.0), (4.0, 0.0), (8.0, 0.0), (2.0, 0.0)]),
            (8, 8),
            &Options {
                warp_quad: true,
                ..Options::default()
            },
            &mut out,
        )
        .err();
        assert!(e.is_some());
        // Quad with two corners on the same point: no projective map exists.
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let e = extract(
            &plane,
            Region::Quad([(0.0, 0.0), (0.0, 0.0), (4.0, 4.0), (4.0, 0.0)]),
            (8, 8),
            &Options {
                warp_quad: true,
                ..Options::default()
            },
            &mut out,
        )
        .err();
        assert!(e.is_some());
        // Output buffer smaller than the maximum.
        let mut small = [0u8; 4];
        let mut out = OutBuffer {
            data: &mut small,
            stride: 2,
        };
        let e = extract(
            &plane,
            Region::Rect([0.0, 0.0, 8.0, 8.0]),
            (8, 8),
            &Options::default(),
            &mut out,
        )
        .err();
        assert!(e.is_some());
        // Non-finite quad corners must be rejected on the bounding-box path
        // (Options::default(), no warp) too: min/max skip NaN and rounding
        // turns an infinity into the frame edge.
        for q in [
            [(f32::NAN, f32::NAN), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)],
            [(f32::NEG_INFINITY, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)],
            [(f32::INFINITY, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)],
        ] {
            let mut out = OutBuffer {
                data: &mut buf,
                stride: 320,
            };
            let e = extract(
                &plane,
                Region::Quad(q),
                (8, 8),
                &Options::default(),
                &mut out,
            )
            .err();
            assert!(e.is_some(), "quad {q:?} was accepted");
        }
        // A coordinate frame with a zero side is an error, not "no scaling".
        for coord in [(0u32, 1296u32), (2304, 0)] {
            let mut out = OutBuffer {
                data: &mut buf,
                stride: 320,
            };
            let e = extract(
                &plane,
                Region::Rect([0.0, 0.0, 8.0, 8.0]),
                coord,
                &Options::default(),
                &mut out,
            )
            .err();
            assert!(e.is_some(), "coord {coord:?} was accepted");
        }
    }

    #[test]
    fn downscale_matches_the_f64_reference_on_a_random_plane() {
        // Deterministic pseudo-random plane, several regions and sizes, the
        // integer box filter against the independent f64 area mean.
        let (w, h) = (97u32, 61u32);
        let mut state = 0x1234u64;
        let mut next = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u8
        };
        let data = plane_of(w, h, w, |_, _| next());
        let plane = YPlane::new(&data, w, h, w).unwrap();
        let cases: [([f32; 4], u32, u32); 4] = [
            ([0.0, 0.0, 97.0, 61.0], 320, 240),
            ([10.0, 7.0, 90.0, 55.0], 64, 48),
            ([3.0, 2.0, 40.0, 39.0], 320, 240),
            ([50.0, 30.0, 96.0, 60.0], 17, 13),
        ];
        for (r, mw, mh) in cases {
            let opts = Options {
                max_width: mw,
                max_height: mh,
                ..Options::default()
            };
            let mut buf = [0u8; 320 * 240];
            let mut out = OutBuffer {
                data: &mut buf,
                stride: 320,
            };
            let (ow, oh) = extract(&plane, Region::Rect(r), (w, h), &opts, &mut out).unwrap();
            let (row, col, vals) = ref_box_mean(
                &data,
                w as usize,
                [r[0] as i64, r[1] as i64, r[2] as i64, r[3] as i64],
                (mw, mh),
            );
            assert_eq!(
                (ow as usize, oh as usize),
                (row, col),
                "region {r:?} max {mw}x{mh}"
            );
            for (i, v) in vals.iter().enumerate() {
                let got = out.data[(i / row) * 320 + i % row];
                assert!(
                    (got as f64 - v).abs() <= 1.0,
                    "region {r:?} max {mw}x{mh}, output {i}: got {got}, want ~{v}"
                );
            }
        }
    }

    // ---- Tests added from the first cargo-mutants measurement
    // (docs/mutants/luma_region.md). Each names the gap it closes.

    /// A fresh 320x240-capable output buffer.
    fn big_buf() -> Vec<u8> {
        vec![0u8; 320 * 240]
    }

    /// Applies the projective map `[a, b, c, d, e, f, g, h]` to `(u, v)`.
    fn apply_h(m: &[f64; 8], u: f64, v: f64) -> (f64, f64) {
        let den = m[6] * u + m[7] * v + 1.0;
        (
            (m[0] * u + m[1] * v + m[2]) / den,
            (m[3] * u + m[4] * v + m[5]) / den,
        )
    }

    #[test]
    fn rescale_moves_quad_corners_and_leaves_a_zero_sided_frame_alone() {
        // Quad corners scale per axis: x by 50/100, y by 50/200. All values
        // are exact in f32.
        let q = Region::Quad([(10.0, 20.0), (30.0, 20.0), (30.0, 40.0), (10.0, 40.0)]);
        assert_eq!(
            q.rescale((100, 200), (50, 50)),
            Region::Quad([(5.0, 5.0), (15.0, 5.0), (15.0, 10.0), (5.0, 10.0)])
        );
        // A `from` frame with one zero side cannot be scaled: the region is
        // returned as it is (not multiplied by an infinite factor).
        let r = Region::Rect([1.0, 2.0, 3.0, 4.0]);
        assert_eq!(r.rescale((0, 10), (20, 20)), r);
        assert_eq!(r.rescale((10, 0), (20, 20)), r);
        assert_eq!(q.rescale((0, 10), (20, 20)), q);
    }

    #[test]
    fn a_height_limited_region_keeps_its_aspect() {
        // An 8x16 region into at most 8x8: the height sets the scale (1/2),
        // so the output is 4x8 of 2x2 box means, not 8x8.
        let (w, h) = (8u32, 16u32);
        let data = plane_of(w, h, w, |x, y| (x * 20 + y * 7) as u8);
        let plane = YPlane::new(&data, w, h, w).unwrap();
        let opts = Options {
            max_width: 8,
            max_height: 8,
            ..Options::default()
        };
        let mut buf = big_buf();
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let (ow, oh) = extract(
            &plane,
            Region::Rect([0.0, 0.0, 8.0, 16.0]),
            (w, h),
            &opts,
            &mut out,
        )
        .unwrap();
        assert_eq!((ow, oh), (4, 8));
        for oy in 0..8u32 {
            for ox in 0..4u32 {
                let sum: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .iter()
                    .map(|&(dx, dy)| ((2 * ox + dx) * 20) + (2 * oy + dy) * 7)
                    .sum();
                let want = (sum + 2) / 4;
                assert_eq!(
                    out.data[(oy * 320 + ox) as usize] as u32,
                    want,
                    "output ({ox}, {oy})"
                );
            }
        }
    }

    #[test]
    fn a_region_outside_the_frame_on_one_axis_only_is_an_error() {
        // Each region overlaps the frame on one axis and misses it on the
        // other: after clamping it is empty on that axis alone, which must be
        // an error (not a zero-width box filter that divides by zero).
        let data = vec![9u8; 8 * 8];
        let plane = YPlane::new(&data, 8, 8, 8).unwrap();
        let mut buf = big_buf();
        let regions = [
            Region::Rect([100.0, 0.0, 120.0, 4.0]),
            Region::Rect([0.0, 100.0, 4.0, 120.0]),
            Region::Quad([(100.0, 0.0), (120.0, 0.0), (120.0, 4.0), (100.0, 4.0)]),
            Region::Quad([(0.0, 100.0), (4.0, 100.0), (4.0, 120.0), (0.0, 120.0)]),
        ];
        for region in regions {
            let mut out = OutBuffer {
                data: &mut buf,
                stride: 320,
            };
            let r = extract(&plane, region, (8, 8), &Options::default(), &mut out);
            assert!(r.is_err(), "{region:?} gave {r:?}");
        }
    }

    #[test]
    fn an_output_buffer_short_of_the_maximum_is_rejected_even_if_this_output_fits() {
        // The contract is "size the buffer for max_width x max_height": a
        // buffer that would hold this small region's 8x8 output, but not the
        // 320x240 maximum, is still an error.
        let data = vec![9u8; 8 * 8];
        let plane = YPlane::new(&data, 8, 8, 8).unwrap();
        let mut short = vec![0u8; 320 * 8];
        let mut out = OutBuffer {
            data: &mut short,
            stride: 320,
        };
        let r = extract(
            &plane,
            Region::Rect([0.0, 0.0, 8.0, 8.0]),
            (8, 8),
            &Options::default(),
            &mut out,
        );
        assert!(r.is_err(), "a 320x8 buffer was accepted: {r:?}");
    }

    #[test]
    fn an_output_buffer_of_exactly_the_maximum_is_accepted() {
        // A tight buffer — stride equal to the output width and exactly
        // max_width x max_height bytes — is enough, on both the box-filter
        // and the warp path.
        let (w, h) = (16u32, 12u32);
        let data = plane_of(w, h, w, |x, y| (x * 9 + y * 13) as u8);
        let plane = YPlane::new(&data, w, h, w).unwrap();
        let opts = Options {
            max_width: 8,
            max_height: 6,
            warp_quad: false,
        };
        let mut tight = vec![0u8; 8 * 6];
        let mut out = OutBuffer {
            data: &mut tight,
            stride: 8,
        };
        let got = extract(
            &plane,
            Region::Rect([2.0, 3.0, 10.0, 9.0]),
            (w, h),
            &opts,
            &mut out,
        );
        assert_eq!(got.unwrap(), (8, 6));
        for y in 0..6u32 {
            for x in 0..8u32 {
                assert_eq!(
                    tight[(y * 8 + x) as usize],
                    data[((y + 3) * w + x + 2) as usize]
                );
            }
        }

        // The warp path: an axis-aligned quad of natural size 8x6.
        let opts = Options {
            warp_quad: true,
            ..opts
        };
        let mut tight = vec![0u8; 8 * 6];
        let mut out = OutBuffer {
            data: &mut tight,
            stride: 8,
        };
        let got = extract(
            &plane,
            Region::Quad([(2.0, 3.0), (10.0, 3.0), (10.0, 9.0), (2.0, 9.0)]),
            (w, h),
            &opts,
            &mut out,
        );
        assert_eq!(got.unwrap(), (8, 6));
        // The TL output pixel is the TL corner sample.
        assert_eq!(tight[0], data[(3 * w + 2) as usize]);
    }

    #[test]
    fn homography_maps_each_output_corner_onto_its_quad_corner() {
        // Checked against the defining property, not against another call of
        // `homography`: a true perspective quad (no two sides parallel), so
        // every coefficient, g and h included, matters.
        let dst = [(0.0, 0.0), (39.0, 0.0), (39.0, 29.0), (0.0, 29.0)];
        let src = [(6.0, 5.0), (58.0, 10.0), (50.0, 44.0), (12.0, 38.0)];
        let m = homography(&dst, &src).unwrap();
        assert!(
            m[6].abs() > 1e-4 && m[7].abs() > 1e-4,
            "not a perspective map: {m:?}"
        );
        for (d, s) in dst.iter().zip(&src) {
            let (x, y) = apply_h(&m, d.0, d.1);
            assert!(
                (x - s.0).abs() < 1e-9 && (y - s.1).abs() < 1e-9,
                "{d:?} maps to ({x}, {y}), want {s:?}"
            );
        }
        // The identity on its own corners.
        let m = homography(&dst, &dst).unwrap();
        for (got, want) in m.iter().zip([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]) {
            assert!((got - want).abs() < 1e-12, "identity coefficients {m:?}");
        }
    }

    /// Warps `quad` from `plane` and checks every output pixel against an
    /// f64 warp through the same (independently verified) homography.
    fn assert_warp_matches_reference(
        data: &[u8],
        w: u32,
        h: u32,
        quad: [(f32, f32); 4],
        opts: &Options,
        tol: i64,
    ) -> (u32, u32) {
        let plane = YPlane::new(data, w, h, w).unwrap();
        let mut buf = big_buf();
        let mut out = OutBuffer {
            data: &mut buf,
            stride: 320,
        };
        let (ow, oh) = extract(&plane, Region::Quad(quad), (w, h), opts, &mut out).unwrap();
        let dst = [
            (0.0, 0.0),
            (ow as f64 - 1.0, 0.0),
            (ow as f64 - 1.0, oh as f64 - 1.0),
            (0.0, oh as f64 - 1.0),
        ];
        let src: [(f64, f64); 4] = quad.map(|p| (p.0 as f64, p.1 as f64));
        let m = homography(&dst, &src).unwrap();
        for (d, s) in dst.iter().zip(&src) {
            let (x, y) = apply_h(&m, d.0, d.1);
            assert!((x - s.0).abs() < 1e-6 && (y - s.1).abs() < 1e-6);
        }
        for oy in 0..oh {
            for ox in 0..ow {
                let (xf, yf) = apply_h(&m, ox as f64, oy as f64);
                let want = bilinear_ref(data, w, h, w as usize, xf, yf);
                let got = out.data[(oy * 320 + ox) as usize];
                assert!(
                    (got as i64 - want).abs() <= tol,
                    "pixel ({ox}, {oy}) at ({xf:.2}, {yf:.2}): got {got}, want ~{want}"
                );
            }
        }
        (ow, oh)
    }

    #[test]
    fn quad_warp_of_a_true_perspective_quad_follows_both_axes() {
        // The earlier perspective test uses a parallelogram (an affine map,
        // g = h = 0) and stripes that vary in x only, so neither the
        // per-pixel denominator nor the y coordinate's dependence on u is
        // seen there. Here: no two sides parallel and a smooth luma ramp in
        // both x and y.
        let (w, h) = (64u32, 48u32);
        let data = plane_of(w, h, w, |x, y| (x * 2 + y * 2) as u8);
        let quad = [(6.0, 5.0), (58.0, 10.0), (50.0, 44.0), (12.0, 38.0)];
        let opts = Options {
            max_width: 64,
            max_height: 64,
            warp_quad: true,
        };
        let (ow, oh) = assert_warp_matches_reference(&data, w, h, quad, &opts, 1);
        assert!(ow > 30 && oh > 25, "output {ow}x{oh}");
    }

    #[test]
    fn quad_warp_at_full_frame_coordinates_does_not_overflow() {
        // A quad far from the origin of a 1152x648 analysis plane: the
        // homography's translation terms are ~1000, so the fixed-point
        // scaling must divide by the largest entry to stay inside i64.
        let (w, h) = (1152u32, 648u32);
        let data = plane_of(w, h, w, |x, y| ((x + y) / 8) as u8);
        let quad = [
            (900.0, 500.0),
            (1100.0, 510.0),
            (1090.0, 630.0),
            (905.0, 620.0),
        ];
        let opts = Options {
            warp_quad: true,
            ..Options::default()
        };
        let (ow, oh) = assert_warp_matches_reference(&data, w, h, quad, &opts, 1);
        assert!(ow > 150 && oh > 100, "output {ow}x{oh}");
    }

    #[test]
    fn a_self_intersecting_quad_is_rejected_as_wound_backwards() {
        // BR and BL swapped: a bow tie. The projective map exists but passes
        // through infinity inside the output rectangle, which the warp's
        // corner check must refuse rather than sample garbage. The second
        // quad crosses so that only the BR corner's denominator goes
        // negative (by about 1/4 of the TL one), so the check must weigh the
        // u term by u: a denominator that only adds u would stay positive.
        let data = vec![100u8; 64 * 64];
        let plane = YPlane::new(&data, 64, 64, 64).unwrap();
        let opts = Options {
            warp_quad: true,
            ..Options::default()
        };
        for quad in [
            [(4.0, 4.0), (28.0, 4.0), (4.0, 28.0), (28.0, 28.0)],
            [(48.0, 27.0), (54.0, 3.0), (28.0, 56.0), (63.0, 29.0)],
        ] {
            let mut buf = big_buf();
            let mut out = OutBuffer {
                data: &mut buf,
                stride: 320,
            };
            let e = extract(&plane, Region::Quad(quad), (64, 64), &opts, &mut out)
                .expect_err("a self-intersecting quad was warped");
            assert!(e.to_string().contains("wound backwards"), "{quad:?}: {e}");
        }
    }

    #[test]
    fn bilinear_sampling_is_black_exactly_where_it_leaves_the_plane() {
        // A tight 4x3 plane (stride = width, no slack after the last row),
        // so a read past an edge lands on the next row or out of bounds.
        let data = [200u8; 12];
        let plane = YPlane::new(&data, 4, 3, 4).unwrap();
        let s = |x: i64, y: i64| sample_bilinear(&plane, 4, x, y);
        const ONE: i64 = 1 << 16;
        const HALF: i64 = 1 << 15;
        // Inside, including on column 0 and row 0.
        assert_eq!(s(0, ONE), 200);
        assert_eq!(s(ONE, 0), 200);
        assert_eq!(s(2 * ONE + HALF, ONE + HALF), 200);
        // Left of / above the plane.
        assert_eq!(s(-ONE, ONE), 0);
        assert_eq!(s(-2 * ONE, ONE), 0);
        assert_eq!(s(ONE, -ONE), 0);
        assert_eq!(s(ONE, -2 * ONE), 0);
        // Past the last pixel centre on the right (half a pixel and one
        // whole pixel) and at the bottom.
        assert_eq!(s(3 * ONE + HALF, ONE), 0);
        assert_eq!(s(4 * ONE, ONE), 0);
        assert_eq!(s(ONE, 2 * ONE + HALF), 0);
        assert_eq!(s(ONE, 3 * ONE), 0);
    }

    #[test]
    fn bilinear_sampling_rounds_to_nearest() {
        // Halfway between 0 and 1 is 0.5, which rounds up to 1; a quarter
        // of the way rounds down to 0, three quarters up to 1.
        let data = [0u8, 1, 1, 0, 1, 1, 0, 1, 1];
        let plane = YPlane::new(&data, 3, 3, 3).unwrap();
        assert_eq!(sample_bilinear(&plane, 3, 1 << 15, 0), 1);
        assert_eq!(sample_bilinear(&plane, 3, 1 << 14, 0), 0);
        assert_eq!(sample_bilinear(&plane, 3, 3 << 14, 0), 1);
    }

    #[test]
    fn yplane_validation_rejects_bad_shapes() {
        let data = vec![0u8; 10];
        assert!(YPlane::new(&data, 4, 4, 4).is_err()); // too short
        assert!(YPlane::new(&data, 4, 2, 3).is_err()); // stride < width
        assert!(YPlane::new(&data, 0, 4, 4).is_err()); // zero width
        assert!(YPlane::new(&data, 2, 2, 4).is_ok());
    }
}
