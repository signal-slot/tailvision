//! Before / glitch / after stills for the `record` tool's glitch reports.
//!
//! The glitch finder reports events by timestamp and score; an agent also
//! wants to *see* the worst of them. This module turns the three frames
//! around an event into one small JPEG strip: each frame is cropped at the
//! detected screen rectangle, box-scaled to a maximum long side (480 px by
//! default), and the crops are composed side by side with 4 px separators
//! and a label band ("BEFORE | GLITCH | AFTER"). The strip is encoded with
//! `jpeg-encoder` and shrunk by lowering the quality step by step until it
//! fits a byte cap, so an MCP reply stays small.
//!
//! Crops work on the two frame shapes the recorders deliver: luma-only
//! (grey) frames, as the glitch finder analyses them, and NV12/NV21 frames
//! (a Y plane followed by interleaved chroma) as the SG2002 ISP pipeline
//! delivers them (the ISP uses NV21; NV12 only swaps the chroma order).
//! NV12/NV21 frames are assumed tight (chroma row stride = luma width) and
//! limited-range (video range), converted with BT.601 coefficients.
//!
//! Everything here is pure — bytes in, bytes out, no I/O — and cheap enough
//! for the boards' CPUs: three box-filtered crops and a few JPEG encodes of
//! a strip at most ~1448 px wide. For a faint glitch, [`diff_amplified`]
//! renders glitch-minus-before amplified; append it as a fourth panel with
//! [`strip_gray_labelled`] to make the change visible.

#![allow(dead_code)] // until the record path calls these

use anyhow::{Context as _, Result, bail};
use image::{GrayImage, RgbImage};

/// Default maximum length of a still's long side, in pixels.
pub const DEFAULT_MAX_LONG_SIDE: u32 = 480;
/// Default JPEG quality tried first.
pub const DEFAULT_QUALITY: u8 = 80;
/// Default separator width between the panels, in pixels.
pub const DEFAULT_SEPARATOR: u32 = 4;
/// Default byte cap for the strip JPEG; small enough to keep an MCP reply small.
pub const DEFAULT_MAX_BYTES: usize = 48 * 1024;
/// Panel labels in strip order.
pub const LABELS: [&str; 3] = ["BEFORE", "GLITCH", "AFTER"];
/// The label a [`diff_amplified`] panel should get as the fourth panel.
pub const DIFF_LABEL: &str = "DIFF";

/// Quality decrease per retry while the strip does not fit the byte cap.
const QUALITY_STEP: u8 = 10;
/// Fill colour of the separators and of panel padding (visible on black and white content).
const SEPARATOR_FILL: u8 = 128;
/// Font of the label band: one 3x5-pixel block per glyph, scaled up.
const LABEL_FONT_W: u32 = 3;
const LABEL_FONT_H: u32 = 5;
/// Scale factor of the label font (glyph = 3x5 x LABEL_SCALE).
pub const LABEL_SCALE: u32 = 2;
/// Height of the label band above the panels: the glyph plus one scaled pad row each side.
const LABEL_BAND_H: u32 = (LABEL_FONT_H + 2) * LABEL_SCALE;

/// A rectangle in frame pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    /// Clip to an `fw`x`fh` frame; `None` when the intersection is empty.
    pub fn clamp(self, fw: u32, fh: u32) -> Option<Rect> {
        let x = self.x.min(fw);
        let y = self.y.min(fh);
        let w = self.w.min(fw - x);
        let h = self.h.min(fh - y);
        (w > 0 && h > 0).then_some(Rect { x, y, w, h })
    }
}

/// Chroma order of a semi-planar YUV 4:2:0 frame (Y plane, then one
/// chroma byte pair per 2x2 luma block).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvFormat {
    /// Chroma pairs are U,V (NV12).
    Nv12,
    /// Chroma pairs are V,U (NV21, what the SG2002 ISP delivers).
    Nv21,
}

/// Options for [`strip_jpeg`] and [`strip_jpeg_nv`].
#[derive(Debug, Clone)]
pub struct Options {
    /// Maximum long side of one panel in pixels; 0 disables scaling.
    pub max_long_side: u32,
    /// First JPEG quality tried (the cap loop only ever lowers it).
    pub quality: u8,
    /// Byte cap for the encoded strip.
    pub max_bytes: usize,
    /// Separator width between panels, in pixels.
    pub separator: u32,
    /// Draw the label band over the panels.
    pub labels: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            max_long_side: DEFAULT_MAX_LONG_SIDE,
            quality: DEFAULT_QUALITY,
            max_bytes: DEFAULT_MAX_BYTES,
            separator: DEFAULT_SEPARATOR,
            labels: true,
        }
    }
}

/// Crop `rect` (clamped to the frame) out of a tight luma frame of `fw`x`fh`.
pub fn crop_luma(frame: &[u8], fw: u32, fh: u32, rect: Rect) -> Result<GrayImage> {
    let need = u64::from(fw) * u64::from(fh);
    if (frame.len() as u64) < need {
        bail!(
            "short luma frame: {} bytes, need {need} for {fw}x{fh}",
            frame.len()
        );
    }
    let r = clip(rect, fw, fh)?;
    let mut out = Vec::with_capacity(r.w as usize * r.h as usize);
    for y in r.y..r.y + r.h {
        let start = y as usize * fw as usize + r.x as usize;
        out.extend_from_slice(&frame[start..start + r.w as usize]);
    }
    GrayImage::from_raw(r.w, r.h, out).context("build grey crop")
}

/// Crop `rect` (clamped to the frame) out of a tight NV12/NV21 frame of
/// `fw`x`fh` (Y plane then interleaved chroma), converting to RGB.
pub fn crop_nv(frame: &[u8], fw: u32, fh: u32, rect: Rect, format: NvFormat) -> Result<RgbImage> {
    if !fw.is_multiple_of(2) || !fh.is_multiple_of(2) {
        bail!("NV12/NV21 frames need even dimensions, got {fw}x{fh}");
    }
    let plane = u64::from(fw) * u64::from(fh);
    let need = plane + plane / 2;
    if (frame.len() as u64) < need {
        bail!(
            "short {} frame: {} bytes, need {need} for {fw}x{fh}",
            name_nv(format),
            frame.len()
        );
    }
    let r = clip(rect, fw, fh)?;
    let mut out = Vec::with_capacity(r.w as usize * r.h as usize * 3);
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let yv = frame[y as usize * fw as usize + x as usize];
            let c = plane as usize + (y as usize >> 1) * fw as usize + (x as usize >> 1) * 2;
            let (cb, cr) = match format {
                NvFormat::Nv12 => (frame[c], frame[c + 1]),
                NvFormat::Nv21 => (frame[c + 1], frame[c]),
            };
            out.extend_from_slice(&nv_to_rgb(yv, cb, cr));
        }
    }
    RgbImage::from_raw(r.w, r.h, out).context("build colour crop")
}

fn name_nv(format: NvFormat) -> &'static str {
    match format {
        NvFormat::Nv12 => "NV12",
        NvFormat::Nv21 => "NV21",
    }
}

fn clip(rect: Rect, fw: u32, fh: u32) -> Result<Rect> {
    rect.clamp(fw, fh)
        .with_context(|| format!("rect {rect:?} misses the {fw}x{fh} frame"))
}

/// Limited-range (video) YUV 4:2:0 to RGB, BT.601 coefficients.
fn nv_to_rgb(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    let y = (i32::from(y).saturating_sub(16) * 255 + 109) / 219;
    let (cb, cr) = (i32::from(cb) - 128, i32::from(cr) - 128);
    let r = y + (1402 * cr + 500).div_euclid(1000);
    let g = y - (344 * cb + 714 * cr + 500).div_euclid(1000);
    let b = y + (1772 * cb + 500).div_euclid(1000);
    [
        r.clamp(0, 255) as u8,
        g.clamp(0, 255) as u8,
        b.clamp(0, 255) as u8,
    ]
}

/// Size of a `w`x`h` image scaled down (never up) so its long side is at
/// most `max_long`; `max_long` 0 means "do not scale".
pub fn scaled_size(w: u32, h: u32, max_long: u32) -> (u32, u32) {
    let long = w.max(h);
    if max_long == 0 || w == 0 || h == 0 || long <= max_long {
        return (w, h);
    }
    let d = |v: u32| {
        ((u64::from(v) * u64::from(max_long) + u64::from(long) / 2) / u64::from(long))
            .clamp(1, u64::from(max_long)) as u32
    };
    (d(w), d(h))
}

/// Box-filter `w`x`h` -> `sw`x`sh` for `N`-byte pixels; each output pixel is
/// the average of the input pixels of its box.
fn scale_box<const N: usize>(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    debug_assert!(dw > 0 && dh > 0 && dw <= sw && dh <= sh);
    let (sw, sh, dw, dh) = (sw as usize, sh as usize, dw as usize, dh as usize);
    let mut out = vec![0u8; dw * dh * N];
    for oy in 0..dh {
        let y0 = oy * sh / dh;
        let y1 = ((oy + 1) * sh / dh).max(y0 + 1);
        for ox in 0..dw {
            let x0 = ox * sw / dw;
            let x1 = ((ox + 1) * sw / dw).max(x0 + 1);
            let mut acc = [0u32; N];
            let mut n = 0u32;
            for row in src.chunks(sw * N).take(y1).skip(y0) {
                for px in row[x0 * N..x1 * N].chunks(N) {
                    for (a, p) in acc.iter_mut().zip(px) {
                        *a += u32::from(*p);
                    }
                }
                n += (x1 - x0) as u32;
            }
            let half = n / 2;
            let o = (oy * dw + ox) * N;
            for c in 0..N {
                out[o + c] = ((acc[c] + half) / n) as u8;
            }
        }
    }
    out
}

/// Scale so the long side is at most `max_long` px (never up).
pub fn scale_gray(img: &GrayImage, max_long: u32) -> GrayImage {
    let (w, h) = img.dimensions();
    let (dw, dh) = scaled_size(w, h, max_long);
    if (dw, dh) == (w, h) {
        return img.clone();
    }
    GrayImage::from_raw(dw, dh, scale_box::<1>(img.as_raw(), w, h, dw, dh))
        .expect("the scaled buffer has the scaled size")
}

/// Colour counterpart of [`scale_gray`].
pub fn scale_rgb(img: &RgbImage, max_long: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    let (dw, dh) = scaled_size(w, h, max_long);
    if (dw, dh) == (w, h) {
        return img.clone();
    }
    RgbImage::from_raw(dw, dh, scale_box::<3>(img.as_raw(), w, h, dw, dh))
        .expect("the scaled buffer has the scaled size")
}

/// Compose same-height panels side by side with `sep` px separators and a
/// label band (`labels.get(i)` over panel `i`; a missing label stays blank).
/// The strip is as wide as the panels plus separators and as tall as the
/// tallest panel plus the band; shorter panels are padded with
/// [`SEPARATOR_FILL`] below their last row.
fn compose<const N: usize>(
    parts: &[(&[u8], u32, u32)],
    labels: Option<&[&str]>,
    sep: u32,
) -> (Vec<u8>, u32, u32) {
    let mut width = 0u32;
    let mut height = 0u32;
    for &(_, w, h) in parts {
        width = width.checked_add(w).expect("strip too wide");
        height = height.max(h);
    }
    if let Some(gaps) = parts.len().checked_sub(1) {
        width = width
            .checked_add(sep.checked_mul(gaps as u32).expect("strip too wide"))
            .expect("strip too wide");
    }
    let band_h = if labels.is_some() { LABEL_BAND_H } else { 0 };
    if width == 0 || (height == 0 && band_h == 0) {
        return (Vec::new(), 0, 0);
    }
    let h = band_h.checked_add(height).expect("strip too tall");
    let mut px = vec![SEPARATOR_FILL; width as usize * h as usize * N];
    px[..band_h as usize * width as usize * N].fill(0);
    let mut x = 0u32;
    for (i, &(p, pw, ph)) in parts.iter().enumerate() {
        debug_assert_eq!(p.len(), pw as usize * ph as usize * N);
        for y in 0..ph {
            let d = ((band_h + y) * width + x) as usize * N;
            let s = y as usize * pw as usize * N;
            px[d..d + pw as usize * N].copy_from_slice(&p[s..s + pw as usize * N]);
        }
        if let Some(labels) = labels {
            let text = labels.get(i).copied().unwrap_or("");
            draw_text::<N>(&mut px, width, x + LABEL_SCALE, LABEL_SCALE, text, 255);
        }
        x += pw + sep;
    }
    (px, width, h)
}

/// Side-by-side panel composition without labels.
pub fn strip_gray(parts: &[GrayImage], sep: u32) -> GrayImage {
    let (px, w, h) = compose::<1>(&slices1(parts), None, sep);
    GrayImage::from_raw(w, h, px).expect("the strip buffer has the strip size")
}

/// Panel composition with a label band, as [`strip_jpeg`] draws it.
pub fn strip_gray_labelled(parts: &[GrayImage], labels: &[&str], sep: u32) -> GrayImage {
    let (px, w, h) = compose::<1>(&slices1(parts), Some(labels), sep);
    GrayImage::from_raw(w, h, px).expect("the strip buffer has the strip size")
}

/// Colour counterpart of [`strip_gray`].
pub fn strip_rgb(parts: &[RgbImage], sep: u32) -> RgbImage {
    let (px, w, h) = compose::<3>(&slices3(parts), None, sep);
    RgbImage::from_raw(w, h, px).expect("the strip buffer has the strip size")
}

/// Colour counterpart of [`strip_gray_labelled`].
pub fn strip_rgb_labelled(parts: &[RgbImage], labels: &[&str], sep: u32) -> RgbImage {
    let (px, w, h) = compose::<3>(&slices3(parts), Some(labels), sep);
    RgbImage::from_raw(w, h, px).expect("the strip buffer has the strip size")
}

fn slices1(parts: &[GrayImage]) -> Vec<(&[u8], u32, u32)> {
    parts
        .iter()
        .map(|p| {
            let (w, h) = p.dimensions();
            (p.as_raw().as_slice(), w, h)
        })
        .collect()
}

fn slices3(parts: &[RgbImage]) -> Vec<(&[u8], u32, u32)> {
    parts
        .iter()
        .map(|p| {
            let (w, h) = p.dimensions();
            (p.as_raw().as_slice(), w, h)
        })
        .collect()
}

/// 3x5 uppercase bitmap font, bit 0b100 = leftmost pixel of the row. Only
/// the letters the panel labels use are defined; every other character is a
/// gap. (Labels are optional eye-candy; no font crate for them.)
fn glyph(ch: u8) -> Option<[u8; LABEL_FONT_H as usize]> {
    let g = match ch.to_ascii_uppercase() {
        b'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        b'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        b'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        b'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        b'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
        b'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        b'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        b'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        b'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        b'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        b'N' => [0b101, 0b111, 0b111, 0b101, 0b101],
        b'O' => [0b111, 0b101, 0b101, 0b101, 0b111],
        b'R' => [0b110, 0b101, 0b110, 0b110, 0b101],
        b'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        _ => return None,
    };
    Some(g)
}

/// Draw `text` at (`x0`, `y0`) of the label band of an `N`-byte-pixel strip
/// image, [`LABEL_SCALE`] px per font pixel.
fn draw_text<const N: usize>(px: &mut [u8], width: u32, x0: u32, y0: u32, text: &str, on: u8) {
    let mut x = x0;
    for ch in text.bytes() {
        if let Some(rows) = glyph(ch) {
            for (r, bits) in rows.iter().enumerate() {
                for c in 0..LABEL_FONT_W {
                    if bits & (0b100 >> c) == 0 {
                        continue;
                    }
                    for dy in 0..LABEL_SCALE {
                        let y = y0 + r as u32 * LABEL_SCALE + dy;
                        for dx in 0..LABEL_SCALE {
                            let xx = x + c * LABEL_SCALE + dx;
                            if xx >= width || y >= LABEL_BAND_H {
                                continue;
                            }
                            let d = (y * width + xx) as usize * N;
                            for i in 0..N {
                                px[d + i] = on;
                            }
                        }
                    }
                }
            }
        }
        x += (LABEL_FONT_W + 1) * LABEL_SCALE;
    }
}

/// Per-pixel absolute difference of two same-sized grey crops, multiplied
/// by `gain` and clamped: a 1-unit flicker at gain 8 becomes visible grey
/// on black while unchanged areas stay black.
pub fn diff_amplified(before: &GrayImage, glitch: &GrayImage, gain: f32) -> Result<GrayImage> {
    let (w, h) = before.dimensions();
    if glitch.dimensions() != (w, h) {
        let (gw, gh) = glitch.dimensions();
        bail!("diff: size mismatch {w}x{h} vs {gw}x{gh}");
    }
    let gain = gain.max(0.0);
    let px = before
        .as_raw()
        .iter()
        .zip(glitch.as_raw())
        .map(|(b, g)| ((b.abs_diff(*g) as f32) * gain).min(255.0).round() as u8)
        .collect();
    GrayImage::from_raw(w, h, px).context("build diff image")
}

/// Encode a raw (`N`-byte-pixel, tight) image as JPEG.
fn encode_at(
    px: &[u8],
    w: u32,
    h: u32,
    color: jpeg_encoder::ColorType,
    quality: u8,
) -> Result<Vec<u8>> {
    let w16 = u16::try_from(w).context("strip width exceeds the JPEG limit")?;
    let h16 = u16::try_from(h).context("strip height exceeds the JPEG limit")?;
    let mut out = Vec::with_capacity(px.len() / 8 + 1024);
    jpeg_encoder::Encoder::new(&mut out, quality.clamp(1, 100))
        .encode(px, w16, h16, color)
        .context("encode strip jpeg")?;
    Ok(out)
}

/// Encode with `quality`, then lower the quality by [`QUALITY_STEP`] at a
/// time until the result fits `max_bytes`. An error means even quality 1
/// is over the cap (a caller can shrink the image and retry).
pub fn jpeg_capped(
    px: &[u8],
    w: u32,
    h: u32,
    color: jpeg_encoder::ColorType,
    quality: u8,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let mut q = quality.clamp(1, 100);
    loop {
        let bytes = encode_at(px, w, h, color, q)?;
        if bytes.len() <= max_bytes {
            return Ok(bytes);
        }
        let next = q.saturating_sub(QUALITY_STEP).max(1);
        if next == q {
            bail!(
                "{w}x{h} strip needs {} bytes at quality {q}, over the {max_bytes} byte cap",
                bytes.len()
            );
        }
        q = next;
    }
}

/// [`jpeg_capped`] for a grey image.
pub fn jpeg_gray_capped(img: &GrayImage, quality: u8, max_bytes: usize) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    jpeg_capped(
        img.as_raw(),
        w,
        h,
        jpeg_encoder::ColorType::Luma,
        quality,
        max_bytes,
    )
}

/// [`jpeg_capped`] for an RGB image.
pub fn jpeg_rgb_capped(img: &RgbImage, quality: u8, max_bytes: usize) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    jpeg_capped(
        img.as_raw(),
        w,
        h,
        jpeg_encoder::ColorType::Rgb,
        quality,
        max_bytes,
    )
}

/// The one call the record path wants: crop before/glitch/after (tight luma
/// frames of `size` pixels) at `screen`, scale, label, compose and encode
/// one capped strip JPEG.
pub fn strip_jpeg(
    before: &[u8],
    glitch: &[u8],
    after: &[u8],
    size: (u32, u32),
    screen: Rect,
    opts: &Options,
) -> Result<Vec<u8>> {
    let (fw, fh) = size;
    let mut crops = [
        crop_luma(before, fw, fh, screen)?,
        crop_luma(glitch, fw, fh, screen)?,
        crop_luma(after, fw, fh, screen)?,
    ];
    for c in crops.iter_mut() {
        *c = scale_gray(c, opts.max_long_side);
    }
    let strip = if opts.labels {
        strip_gray_labelled(&crops, &LABELS, opts.separator)
    } else {
        strip_gray(&crops, opts.separator)
    };
    jpeg_gray_capped(&strip, opts.quality, opts.max_bytes)
}

/// [`strip_jpeg`] for NV12/NV21 frames (the strip is then a colour JPEG).
pub fn strip_jpeg_nv(
    before: &[u8],
    glitch: &[u8],
    after: &[u8],
    size: (u32, u32),
    screen: Rect,
    opts: &Options,
    format: NvFormat,
) -> Result<Vec<u8>> {
    let (fw, fh) = size;
    let mut crops = [
        crop_nv(before, fw, fh, screen, format)?,
        crop_nv(glitch, fw, fh, screen, format)?,
        crop_nv(after, fw, fh, screen, format)?,
    ];
    for c in crops.iter_mut() {
        *c = scale_rgb(c, opts.max_long_side);
    }
    let strip = if opts.labels {
        strip_rgb_labelled(&crops, &LABELS, opts.separator)
    } else {
        strip_rgb(&crops, opts.separator)
    };
    jpeg_rgb_capped(&strip, opts.quality, opts.max_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Luma, Rgb};

    fn gray(w: u32, h: u32, v: u8) -> GrayImage {
        GrayImage::from_pixel(w, h, Luma([v]))
    }

    fn rgb(w: u32, h: u32, v: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(w, h, Rgb(v))
    }

    /// Tight `fw`x`fh` NV frame: every luma byte `y`, every chroma pair `c0, c1`.
    fn nv(fw: u32, fh: u32, y: u8, c0: u8, c1: u8) -> Vec<u8> {
        let plane = fw as usize * fh as usize;
        let mut f = vec![0u8; plane * 3 / 2];
        f[..plane].fill(y);
        for p in f[plane..].as_chunks_mut::<2>().0 {
            p[0] = c0;
            p[1] = c1;
        }
        f
    }

    fn full(fw: u32, fh: u32) -> Rect {
        Rect {
            x: 0,
            y: 0,
            w: fw,
            h: fh,
        }
    }

    #[test]
    fn rect_clamps() {
        assert_eq!(
            full(10, 10).clamp(10, 10),
            Some(Rect {
                x: 0,
                y: 0,
                w: 10,
                h: 10
            })
        );
        assert_eq!(
            Rect {
                x: 9,
                y: 9,
                w: 5,
                h: 5
            }
            .clamp(10, 10),
            Some(Rect {
                x: 9,
                y: 9,
                w: 1,
                h: 1
            })
        );
        assert_eq!(
            Rect {
                x: 5,
                y: 5,
                w: 100,
                h: 100
            }
            .clamp(10, 10),
            Some(Rect {
                x: 5,
                y: 5,
                w: 5,
                h: 5
            })
        );
        assert_eq!(
            Rect {
                x: 10,
                y: 0,
                w: 5,
                h: 5
            }
            .clamp(10, 10),
            None
        );
        assert_eq!(full(0, 0).clamp(10, 10), None);
    }

    #[test]
    fn crop_luma_clamps_and_rejects() {
        let frame: Vec<u8> = (0..10u32)
            .flat_map(|y| (0..10u32).map(move |x| (x + 16 * y) as u8))
            .collect();
        let c = crop_luma(
            &frame,
            10,
            10,
            Rect {
                x: 5,
                y: 5,
                w: 100,
                h: 100,
            },
        )
        .unwrap();
        assert_eq!(c.dimensions(), (5, 5));
        assert_eq!(c.get_pixel(0, 0).0[0], 5 + 80);
        assert_eq!(c.get_pixel(4, 4).0[0], 9 + 144);
        // fully outside, and empty-after-clamp, are errors
        assert!(
            crop_luma(
                &frame,
                10,
                10,
                Rect {
                    x: 10,
                    y: 0,
                    w: 5,
                    h: 5
                }
            )
            .is_err()
        );
        assert!(
            crop_luma(
                &frame,
                10,
                10,
                Rect {
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 5
                }
            )
            .is_err()
        );
        // one byte short of the frame
        assert!(crop_luma(&frame[..99], 10, 10, full(10, 10)).is_err());
        // an exact-size and a padded buffer are both fine
        assert!(crop_luma(&frame, 10, 10, full(4, 4)).is_ok());
        let mut padded = frame.clone();
        padded.extend_from_slice(&frame);
        assert!(crop_luma(&padded, 10, 10, full(10, 10)).is_ok());
    }

    #[test]
    fn crop_nv12_colour_and_nv21_matches() {
        // Y=180, U=128 (neutral), V=192 (red push) -> red beats blue beats green.
        let f12 = nv(2, 2, 180, 128, 192);
        let c = crop_nv(&f12, 2, 2, full(2, 2), NvFormat::Nv12).unwrap();
        let [r, g, b] = c.get_pixel(1, 1).0;
        assert!(r > b && b > g, "{r},{g},{b}");
        // NV21 with the same colours stores the chroma pair swapped.
        let f21 = nv(2, 2, 180, 192, 128);
        assert_eq!(crop_nv(&f21, 2, 2, full(2, 2), NvFormat::Nv21).unwrap(), c);
        // neutral chroma -> exact grey
        let c = crop_nv(&nv(2, 2, 180, 128, 128), 2, 2, full(2, 2), NvFormat::Nv12).unwrap();
        let [r, g, b] = c.get_pixel(0, 0).0;
        assert_eq!((r, g, b), (191, 191, 191));
        // the rect clamps
        let big = nv(4, 4, 100, 128, 128);
        let c = crop_nv(
            &big,
            4,
            4,
            Rect {
                x: 2,
                y: 2,
                w: 9,
                h: 9,
            },
            NvFormat::Nv12,
        )
        .unwrap();
        assert_eq!(c.dimensions(), (2, 2));
        // odd dimensions and short frames are rejected
        assert!(crop_nv(&nv(3, 2, 0, 0, 0), 3, 2, full(2, 2), NvFormat::Nv12).is_err());
        assert!(crop_nv(&nv(2, 2, 0, 0, 0), 2, 2, full(2, 2), NvFormat::Nv12).is_ok());
        let short = nv(2, 2, 0, 0, 0);
        assert!(crop_nv(&short[..5], 2, 2, full(2, 2), NvFormat::Nv12).is_err());
    }

    #[test]
    fn scaled_size_edges() {
        assert_eq!(scaled_size(500, 300, 480), (480, 288));
        assert_eq!(scaled_size(480, 480, 480), (480, 480));
        assert_eq!(scaled_size(100, 60, 480), (100, 60), "never upscales");
        assert_eq!(scaled_size(100, 60, 0), (100, 60), "0 disables scaling");
        assert_eq!(scaled_size(1000, 3, 480), (480, 1), "min side 1");
        assert_eq!(scaled_size(0, 5, 10), (0, 5));
    }

    #[test]
    fn scale_box_uniform_and_average() {
        let s = scale_gray(&gray(500, 300, 77), 480);
        assert_eq!(s.dimensions(), (480, 288));
        assert!(s.pixels().all(|p| p.0[0] == 77));
        assert_eq!(scale_gray(&gray(10, 10, 9), 1000).dimensions(), (10, 10));
        // half black, half white -> box average to one mid-grey pixel
        let m = scale_gray(&half_white(8, 8), 1);
        assert_eq!(m.dimensions(), (1, 1));
        assert!(m.get_pixel(0, 0).0[0].abs_diff(128) <= 1);
        // colour channel-wise
        let c = scale_rgb(&rgb(1000, 100, [10, 200, 30]), 480);
        assert_eq!(c.dimensions(), (480, 48));
        assert_eq!(c.get_pixel(240, 24).0, [10, 200, 30]);
    }

    fn half_white(w: u32, h: u32) -> GrayImage {
        let mut g = gray(w, h, 0);
        for y in 0..h {
            for x in w / 2..w {
                g.put_pixel(x, y, Luma([255]));
            }
        }
        g
    }

    #[test]
    fn strip_dimensions_and_fills() {
        let parts = [gray(40, 30, 10), gray(20, 25, 20), gray(30, 28, 30)];
        let s = strip_gray(&parts, 4);
        assert_eq!(s.dimensions(), (40 + 4 + 20 + 4 + 30, 30));
        assert_eq!(s.get_pixel(39, 0).0[0], 10);
        assert_eq!(s.get_pixel(41, 0).0[0], SEPARATOR_FILL);
        assert_eq!(s.get_pixel(44, 0).0[0], 20);
        // a shorter panel is padded below with the separator colour
        assert_eq!(s.get_pixel(50, 24).0[0], 20);
        assert_eq!(s.get_pixel(50, 29).0[0], SEPARATOR_FILL);
        assert_eq!(strip_gray(&[], 4).dimensions(), (0, 0));
        let rs = [rgb(40, 30, [1, 2, 3]), rgb(20, 25, [4, 5, 6])];
        assert_eq!(strip_rgb(&rs, 4).dimensions(), (64, 30));
        assert_eq!(strip_rgb(&rs, 4).get_pixel(0, 0).0, [1, 2, 3]);
    }

    #[test]
    fn strip_labels() {
        let parts = [gray(40, 30, 10), gray(40, 30, 20), gray(40, 30, 30)];
        let l = strip_gray_labelled(&parts, &LABELS, 4);
        assert_eq!(l.dimensions(), (40 * 3 + 4 * 2, 30 + LABEL_BAND_H));
        assert_eq!(l.get_pixel(0, 0).0[0], 0, "band background");
        assert!(l.get_pixel(3, 3).0[0] > 128, "B of BEFORE is drawn");
        // content starts below the band
        assert_eq!(l.get_pixel(0, LABEL_BAND_H).0[0], 10);
        let rl = strip_rgb_labelled(&[rgb(40, 30, [7, 7, 7])], &["BEFORE"], 4);
        assert_eq!(rl.dimensions(), (40, 30 + LABEL_BAND_H));
        assert!(rl.get_pixel(3, 3).0[0] > 128);
    }

    #[test]
    fn label_font_covers_labels() {
        for text in LABELS.iter().chain(std::iter::once(&DIFF_LABEL)) {
            for ch in text.bytes() {
                assert!(glyph(ch).is_some(), "no glyph for {ch} in {text}");
            }
        }
        assert!(glyph(b'Z').is_none());
        assert!(glyph(b'b').is_some(), "lowercase uppercases");
    }

    #[test]
    fn diff_shows_amplified_change() {
        let d = diff_amplified(&gray(8, 8, 100), &gray(8, 8, 101), 4.0).unwrap();
        assert_eq!(d.get_pixel(0, 0).0[0], 4);
        assert!(
            diff_amplified(&gray(8, 8, 100), &gray(8, 8, 101), 1.0)
                .unwrap()
                .pixels()
                .all(|p| p.0[0] == 1)
        );
        // clamped, and gain 0 is black
        assert_eq!(
            diff_amplified(&gray(8, 8, 0), &gray(8, 8, 255), 2.0)
                .unwrap()
                .get_pixel(0, 0)
                .0[0],
            255
        );
        assert!(
            diff_amplified(&gray(8, 8, 0), &gray(8, 8, 255), 0.0)
                .unwrap()
                .pixels()
                .all(|p| p.0[0] == 0)
        );
        assert!(diff_amplified(&gray(8, 8, 0), &gray(4, 8, 0), 2.0).is_err());
    }

    #[test]
    fn size_cap_lower_quality_until_it_fits() {
        let img = GrayImage::from_fn(200, 150, |x, y| Luma([((x * 31 + y * 17) % 251) as u8]));
        let big = jpeg_gray_capped(&img, 90, usize::MAX).unwrap();
        let min = jpeg_gray_capped(&img, 1, usize::MAX).unwrap();
        assert!(big.len() > min.len(), "{} vs {}", big.len(), min.len());
        // a cap between the two forces the loop below the top quality
        let cap = (min.len() + big.len()) / 2;
        let capped = jpeg_gray_capped(&img, 90, cap).unwrap();
        assert!(capped.len() <= cap, "{} over {cap}", capped.len());
        assert!(capped.len() < big.len());
        // below any achievable size: an error, not a silent overrun
        assert!(jpeg_gray_capped(&img, 90, min.len() / 16).is_err());
        // uniform content fits a small cap at the first quality anyway
        let flat = jpeg_gray_capped(&gray(64, 64, 128), 80, 2000).unwrap();
        assert!(flat.len() <= 2000, "{}", flat.len());
    }

    fn decode(jpeg: &[u8]) -> image::DynamicImage {
        image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).unwrap()
    }

    #[test]
    fn strip_jpeg_luma_decodes() {
        let (fw, fh) = (64u32, 48u32);
        let mk = |v: u8| vec![v; (fw * fh) as usize];
        let opts = Options {
            max_long_side: 48,
            ..Default::default()
        };
        let jpeg = strip_jpeg(&mk(30), &mk(200), &mk(30), (fw, fh), full(fw, fh), &opts).unwrap();
        let img = decode(&jpeg).to_luma8();
        // 64x48 -> 48x36 panels, three of them with separators, plus the band
        assert_eq!(img.dimensions(), (3 * 48 + 2 * 4, 36 + LABEL_BAND_H));
        let mid = img.get_pixel(48 + 4 + 24, LABEL_BAND_H + 18).0[0];
        let side = img.get_pixel(24, LABEL_BAND_H + 18).0[0];
        assert!(mid > 150, "glitch panel too dark: {mid}");
        assert!(side < 80, "before panel too bright: {side}");
        // no labels: exactly the band disappears
        let nopts = Options {
            labels: false,
            ..opts
        };
        let j2 = strip_jpeg(&mk(30), &mk(200), &mk(30), (fw, fh), full(fw, fh), &nopts).unwrap();
        assert_eq!(decode(&j2).to_luma8().dimensions(), (152, 36));
    }

    #[test]
    fn strip_jpeg_nv_decodes_in_colour() {
        let (fw, fh) = (64u32, 48u32);
        // a red-pushing NV21 frame: V=192 (first chroma byte), U=64
        let red = nv(fw, fh, 180, 192, 64);
        let opts = Options {
            max_long_side: 48,
            ..Default::default()
        };
        let jpeg = strip_jpeg_nv(
            &red,
            &red,
            &red,
            (fw, fh),
            full(fw, fh),
            &opts,
            NvFormat::Nv21,
        )
        .unwrap();
        let img = decode(&jpeg).to_rgb8();
        assert_eq!(img.dimensions(), (3 * 48 + 2 * 4, 36 + LABEL_BAND_H));
        let [r, g, b] = img.get_pixel(48 + 4 + 24, LABEL_BAND_H + 18).0;
        let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
        assert!(r > 200 && r > b + 50 && r > g + 50, "{r},{g},{b}");
    }

    #[test]
    fn strip_jpeg_crops_at_a_screen_rect() {
        // the screen rect hangs off the frame; only the inside is shown
        let (fw, fh) = (100u32, 80u32);
        let frame: Vec<u8> = (0..fh)
            .flat_map(|_| (0..fw).map(|x| if x < 60 { 20u8 } else { 220u8 }))
            .collect();
        let rect = Rect {
            x: 50,
            y: 10,
            w: 200,
            h: 200,
        };
        let opts = Options {
            max_long_side: 0,
            max_bytes: 1_000_000,
            ..Default::default()
        };
        let jpeg = strip_jpeg(&frame, &frame, &frame, (fw, fh), rect, &opts).unwrap();
        let img = decode(&jpeg).to_luma8();
        // crop = (50,10) .. (100,80) = 50x70 per panel
        assert_eq!(img.dimensions(), (3 * 50 + 2 * 4, 70 + LABEL_BAND_H));
        // panel pixels 0..10 are frame column 50..59 (dark), the rest is light
        let left = img.get_pixel(0, LABEL_BAND_H + 35).0[0];
        let right = img.get_pixel(30, LABEL_BAND_H + 35).0[0];
        assert!(left < 160 && right > 200, "{left} {right}");
    }
}
