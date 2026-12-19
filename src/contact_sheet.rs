// SPDX-License-Identifier: MIT
//! One small JPEG contact sheet of the frames around an event.
//!
//! Takes up to [`MAX_TILES`] crops of the same size (grayscale or RGB), lays
//! them out in a row or a grid with a 2 px separator and a label strip above
//! each tile (text such as `f123 +2.05s`, drawn with a tiny built-in bitmap
//! font), downscales the tiles so the sheet fits a maximum width, and encodes
//! it as JPEG, lowering the quality until the file fits a size cap.
#![allow(dead_code)]

use anyhow::{Result, bail};

/// Most tiles one sheet takes.
pub const MAX_TILES: usize = 9;
/// Default number of tiles (frames -2..+2 around an event).
pub const DEFAULT_TILES: usize = 5;
/// Default maximum sheet width in pixels.
pub const DEFAULT_MAX_WIDTH: u32 = 1280;
/// Default size cap of the encoded JPEG in bytes.
pub const DEFAULT_MAX_BYTES: usize = 120 * 1024;
/// Separator between tiles, in pixels.
const SEP: u32 = 2;
/// Glyph size of the built-in font.
const GLYPH_W: u32 = 5;
const GLYPH_H: u32 = 7;
/// Label strip height: glyph plus one pixel above and below.
const LABEL_H: u32 = GLYPH_H + 2;

/// One crop to put on the sheet.
#[derive(Debug, Clone)]
pub struct Tile {
    /// Label text; characters outside `0-9 + - . s f` and space draw blank.
    pub label: String,
    pub width: u32,
    pub height: u32,
    /// 1 (grayscale) or 3 (RGB, interleaved).
    pub channels: u8,
    /// `width * height * channels` bytes, row-major.
    pub pixels: Vec<u8>,
}

/// Sheet options.
#[derive(Debug, Clone)]
pub struct Options {
    /// Maximum sheet width in pixels.
    pub max_width: u32,
    /// Size cap of the JPEG in bytes.
    pub max_bytes: usize,
    /// Tiles per row; `None` picks one row up to 5 tiles, else a square-ish grid.
    pub columns: Option<usize>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            max_width: DEFAULT_MAX_WIDTH,
            max_bytes: DEFAULT_MAX_BYTES,
            columns: None,
        }
    }
}

/// Geometry of a sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub columns: usize,
    pub rows: usize,
    /// Scaled tile size.
    pub tile_w: u32,
    pub tile_h: u32,
    /// Whole sheet size.
    pub width: u32,
    pub height: u32,
}

fn default_columns(n: usize) -> usize {
    if n <= DEFAULT_TILES {
        n
    } else {
        (n as f64).sqrt().ceil() as usize
    }
}

/// Work out the sheet geometry for `n` tiles of `src_w` x `src_h`.
pub fn layout(n: usize, src_w: u32, src_h: u32, opts: &Options) -> Result<Layout> {
    if n == 0 || n > MAX_TILES {
        bail!("contact sheet takes 1..={MAX_TILES} tiles, got {n}");
    }
    if src_w == 0 || src_h == 0 {
        bail!("tile size {src_w}x{src_h} is empty");
    }
    let columns = opts
        .columns
        .unwrap_or_else(|| default_columns(n))
        .clamp(1, n);
    let rows = n.div_ceil(columns);
    let seps = SEP * (columns as u32 - 1);
    if opts.max_width < seps + columns as u32 {
        bail!(
            "max_width {} is too small for {columns} columns",
            opts.max_width
        );
    }
    let avail = (opts.max_width - seps) / columns as u32;
    let tile_w = src_w.min(avail).max(1);
    let tile_h = if tile_w == src_w {
        src_h
    } else {
        ((src_h as u64 * tile_w as u64 + src_w as u64 / 2) / src_w as u64).max(1) as u32
    };
    let width = columns as u32 * tile_w + seps;
    let height = rows as u32 * (LABEL_H + tile_h) + SEP * (rows as u32 - 1);
    if width > u16::MAX as u32 || height > u16::MAX as u32 {
        bail!("sheet {width}x{height} exceeds JPEG limits");
    }
    Ok(Layout {
        columns,
        rows,
        tile_w,
        tile_h,
        width,
        height,
    })
}

/// Build the contact sheet and return the JPEG bytes.
pub fn build(tiles: &[Tile], opts: &Options) -> Result<Vec<u8>> {
    let first = match tiles.first() {
        Some(t) => t,
        None => bail!("contact sheet needs at least one tile"),
    };
    for (i, t) in tiles.iter().enumerate() {
        if t.channels != 1 && t.channels != 3 {
            bail!("tile {i}: {} channels, expected 1 or 3", t.channels);
        }
        if t.width != first.width || t.height != first.height {
            bail!(
                "tile {i} is {}x{}, tile 0 is {}x{}: all tiles must be the same size",
                t.width,
                t.height,
                first.width,
                first.height
            );
        }
        let want = t.width as usize * t.height as usize * t.channels as usize;
        if t.pixels.len() != want {
            bail!("tile {i}: {} bytes, expected {want}", t.pixels.len());
        }
    }
    let lay = layout(tiles.len(), first.width, first.height, opts)?;
    let (w, h) = (lay.width as usize, lay.height as usize);
    // Separators show as mid-gray against black label strips.
    let mut canvas = vec![96u8; w * h * 3];

    for (i, t) in tiles.iter().enumerate() {
        let col = (i % lay.columns) as u32;
        let row = (i / lay.columns) as u32;
        let x0 = col * (lay.tile_w + SEP);
        let y0 = row * (LABEL_H + lay.tile_h + SEP);
        // Label strip.
        fill(&mut canvas, w, x0, y0, lay.tile_w, LABEL_H, [0, 0, 0]);
        draw_text(&mut canvas, w, x0 + 2, y0 + 1, lay.tile_w, &t.label);
        scale_into(&mut canvas, w, x0, y0 + LABEL_H, &lay, t);
    }

    let mut quality = 85u8;
    loop {
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, quality)
            .encode(
                &canvas,
                lay.width as u16,
                lay.height as u16,
                jpeg_encoder::ColorType::Rgb,
            )
            .map_err(|e| anyhow::anyhow!("JPEG encode: {e}"))?;
        if out.len() <= opts.max_bytes {
            return Ok(out);
        }
        if quality == 1 {
            bail!(
                "contact sheet is {} bytes at quality 1, over the {} byte cap",
                out.len(),
                opts.max_bytes
            );
        }
        quality = if quality > 20 {
            quality - 10
        } else {
            quality.saturating_sub(4).max(1)
        };
    }
}

fn fill(c: &mut [u8], stride: usize, x: u32, y: u32, w: u32, h: u32, rgb: [u8; 3]) {
    for yy in y..y + h {
        for xx in x..x + w {
            let o = (yy as usize * stride + xx as usize) * 3;
            c[o..o + 3].copy_from_slice(&rgb);
        }
    }
}

/// Box-filter downscale (or copy) of `t` into the canvas at (x0, y0).
fn scale_into(c: &mut [u8], stride: usize, x0: u32, y0: u32, lay: &Layout, t: &Tile) {
    let ch = t.channels as usize;
    let (sw, sh) = (t.width as usize, t.height as usize);
    for ty in 0..lay.tile_h as usize {
        let sy0 = ty * sh / lay.tile_h as usize;
        let sy1 = ((ty + 1) * sh / lay.tile_h as usize).clamp(sy0 + 1, sh);
        for tx in 0..lay.tile_w as usize {
            let sx0 = tx * sw / lay.tile_w as usize;
            let sx1 = ((tx + 1) * sw / lay.tile_w as usize).clamp(sx0 + 1, sw);
            let mut sum = [0u32; 3];
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let o = (sy * sw + sx) * ch;
                    for k in 0..3 {
                        sum[k] += t.pixels[o + if ch == 3 { k } else { 0 }] as u32;
                    }
                }
            }
            let n = ((sy1 - sy0) * (sx1 - sx0)) as u32;
            let o = ((y0 as usize + ty) * stride + x0 as usize + tx) * 3;
            for k in 0..3 {
                c[o + k] = ((sum[k] + n / 2) / n) as u8;
            }
        }
    }
}

/// 5x7 glyph rows (bit 4 = leftmost), or `None` for a blank.
fn glyph(ch: char) -> Option<[u8; 7]> {
    Some(match ch {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        's' => [0x00, 0x00, 0x0F, 0x10, 0x0E, 0x01, 0x1E],
        'f' => [0x06, 0x08, 0x1E, 0x08, 0x08, 0x08, 0x08],
        _ => return None,
    })
}

/// Draw white text starting at (x, y), clipped to `max_w` pixels.
fn draw_text(c: &mut [u8], stride: usize, x: u32, y: u32, max_w: u32, text: &str) {
    let mut cx = x;
    let limit = x.saturating_sub(2) + max_w;
    for ch in text.chars() {
        if cx + GLYPH_W > limit {
            break;
        }
        if let Some(rows) = glyph(ch) {
            for (gy, bits) in rows.iter().enumerate() {
                for gx in 0..GLYPH_W {
                    if bits >> (GLYPH_W - 1 - gx) & 1 == 1 {
                        let o = ((y as usize + gy) * stride + (cx + gx) as usize) * 3;
                        c[o..o + 3].copy_from_slice(&[255, 255, 255]);
                    }
                }
            }
        }
        cx += GLYPH_W + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(w: u32, h: u32, ch: u8, label: &str, f: impl FnMut(usize) -> u8) -> Tile {
        let n = (w * h * ch as u32) as usize;
        Tile {
            label: label.into(),
            width: w,
            height: h,
            channels: ch,
            pixels: (0..n).map(f).collect(),
        }
    }

    fn tiles(n: usize, w: u32, h: u32, ch: u8) -> Vec<Tile> {
        (0..n)
            .map(|i| tile(w, h, ch, &format!("f{i} +0.{i}s"), |p| (p * 7 + i) as u8))
            .collect()
    }

    fn dims(jpeg: &[u8]) -> (u32, u32) {
        let img = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).unwrap();
        (img.width(), img.height())
    }

    #[test]
    fn five_tiles_one_row() {
        let jpeg = build(&tiles(5, 100, 60, 1), &Options::default()).unwrap();
        // 5*100 + 4*2 wide; one label strip + tile high.
        assert_eq!(dims(&jpeg), (508, LABEL_H + 60));
    }

    #[test]
    fn nine_tiles_three_by_three() {
        let jpeg = build(&tiles(9, 100, 60, 3), &Options::default()).unwrap();
        assert_eq!(dims(&jpeg), (3 * 100 + 4, 3 * (LABEL_H + 60) + 4));
    }

    #[test]
    fn downscales_to_max_width() {
        let l = layout(5, 800, 400, &Options::default()).unwrap();
        assert!(l.width <= 1280);
        assert_eq!(l.tile_w, (1280 - 8) / 5);
        assert_eq!(l.tile_h, 127); // 400 * 254 / 800 = 127
        let jpeg = build(&tiles(5, 800, 400, 1), &Options::default()).unwrap();
        assert_eq!(dims(&jpeg), (l.width, l.height));
    }

    #[test]
    fn explicit_columns() {
        let o = Options {
            columns: Some(2),
            ..Options::default()
        };
        let l = layout(4, 50, 50, &o).unwrap();
        assert_eq!((l.columns, l.rows, l.width), (2, 2, 102));
    }

    #[test]
    fn labels_are_drawn() {
        let t = vec![tile(120, 20, 1, "f12 +2.05s", |_| 0)];
        let jpeg = build(&t, &Options::default()).unwrap();
        let img = image::load_from_memory(&jpeg).unwrap().to_luma8();
        let bright = (0..LABEL_H)
            .flat_map(|y| (0..120).map(move |x| (x, y)))
            .filter(|&(x, y)| img.get_pixel(x, y)[0] > 128)
            .count();
        assert!(
            bright > 30,
            "label strip should have white glyph pixels, got {bright}"
        );
    }

    #[test]
    fn size_cap_holds_on_noise() {
        let mut s = 0x1234_5678u32;
        let noisy: Vec<Tile> = (0..9)
            .map(|i| {
                tile(320, 240, 3, &format!("f{i}"), |_| {
                    s ^= s << 13;
                    s ^= s >> 17;
                    s ^= s << 5;
                    s as u8
                })
            })
            .collect();
        let big = build(
            &noisy,
            &Options {
                max_bytes: 10_000_000,
                ..Options::default()
            },
        )
        .unwrap();
        let capped = build(&noisy, &Options::default()).unwrap();
        assert!(capped.len() <= DEFAULT_MAX_BYTES, "{} bytes", capped.len());
        assert!(capped.len() < big.len(), "quality must have been lowered");
        dims(&capped);
    }

    #[test]
    fn impossible_cap_is_an_error() {
        let o = Options {
            max_bytes: 10,
            ..Options::default()
        };
        assert!(build(&tiles(2, 64, 64, 1), &o).is_err());
    }

    #[test]
    fn mismatched_sizes_error() {
        let mut t = tiles(3, 40, 30, 1);
        t[1] = tile(41, 30, 1, "x", |_| 0);
        let e = build(&t, &Options::default()).unwrap_err().to_string();
        assert!(e.contains("same size"), "{e}");
        let mut t = tiles(2, 40, 30, 1);
        t[1].pixels.pop();
        assert!(build(&t, &Options::default()).is_err());
    }

    #[test]
    fn bad_counts_error() {
        assert!(build(&[], &Options::default()).is_err());
        assert!(build(&tiles(10, 8, 8, 1), &Options::default()).is_err());
    }
}
