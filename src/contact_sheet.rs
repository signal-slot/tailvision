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

    // ---- mutation-gap tests (docs/mutants/sheets.md) ----

    fn lay(n: usize, w: u32, h: u32, max_width: u32) -> Result<Layout> {
        let o = Options {
            max_width,
            ..Options::default()
        };
        layout(n, w, h, &o)
    }

    #[test]
    fn layout_exact_geometry() {
        // LABEL_H is glyph (7) plus one pixel above and below.
        assert_eq!(LABEL_H, 9);
        let l = layout(1, 10, 10, &Options::default()).unwrap();
        assert_eq!(
            l,
            Layout {
                columns: 1,
                rows: 1,
                tile_w: 10,
                tile_h: 10,
                width: 10,
                height: 19
            }
        );
        let l = layout(5, 100, 60, &Options::default()).unwrap();
        assert_eq!((l.columns, l.rows, l.width, l.height), (5, 1, 508, 69));
        // 6 tiles: ceil(sqrt(6)) = 3 columns, 2 rows, one 2 px row gap.
        let l = layout(6, 100, 60, &Options::default()).unwrap();
        assert_eq!((l.columns, l.rows, l.width, l.height), (3, 2, 304, 140));
        let l = layout(5, 800, 400, &Options::default()).unwrap();
        assert_eq!(
            (l.tile_w, l.tile_h, l.width, l.height),
            (254, 127, 1278, 136)
        );
        // Explicit columns are clamped to 1..=n.
        let o = |c| Options {
            columns: Some(c),
            ..Options::default()
        };
        assert_eq!(layout(3, 10, 10, &o(0)).unwrap().columns, 1);
        assert_eq!(layout(3, 10, 10, &o(9)).unwrap().columns, 3);
    }

    #[test]
    fn layout_tile_height_rounds_to_nearest() {
        // 10x7 into 4 px: 7 * 4 / 10 = 2.8 -> 3 (adds src_w / 2 before dividing).
        let l = lay(1, 10, 7, 4).unwrap();
        assert_eq!((l.tile_w, l.tile_h), (4, 3));
        // 10x1 into 10 px of a 100 px source: 0.1 -> never below 1.
        let l = lay(1, 100, 1, 10).unwrap();
        assert_eq!((l.tile_w, l.tile_h), (10, 1));
    }

    #[test]
    fn layout_max_width_boundary() {
        // 2 columns need 2 px of separator plus 1 px per tile.
        assert!(lay(2, 10, 10, 3).is_err());
        let l = lay(2, 10, 10, 4).unwrap();
        assert_eq!((l.tile_w, l.width), (1, 4));
        // 3 columns: 4 + 3 = 7 needed, a sum and not a product (12).
        assert!(lay(3, 10, 10, 6).is_err());
        let l = lay(3, 10, 10, 8).unwrap();
        assert_eq!((l.tile_w, l.width), (1, 7));
    }

    #[test]
    fn layout_jpeg_limit_boundary() {
        let wide = |w| lay(1, w, 1, 70_000);
        assert_eq!(wide(65_535).unwrap().width, 65_535);
        assert!(wide(65_536).is_err());
        // Height is LABEL_H + tile_h.
        let tall = |h| lay(1, 1, h, 70_000);
        assert_eq!(tall(65_526).unwrap().height, 65_535);
        assert!(tall(65_527).is_err());
    }

    #[test]
    fn build_error_messages_name_the_check() {
        let o = Options::default();
        let e = |t: &[Tile]| build(t, &o).unwrap_err().to_string();
        assert!(e(&[]).contains("at least one tile"));
        let mut t = tiles(2, 40, 30, 1);
        t[1].channels = 2;
        assert!(e(&t).contains("2 channels"), "{}", e(&t));
        // Width and height are each checked on their own.
        let t = vec![tile(40, 30, 1, "", |_| 0), tile(41, 30, 1, "", |_| 0)];
        assert!(e(&t).contains("same size"), "{}", e(&t));
        let t = vec![tile(40, 30, 1, "", |_| 0), tile(40, 31, 1, "", |_| 0)];
        assert!(e(&t).contains("same size"), "{}", e(&t));
        // A short pixel buffer is named, a right-sized one is not.
        let mut t = tiles(2, 40, 30, 1);
        assert!(build(&t, &o).is_ok());
        t[1].pixels.pop();
        assert!(e(&t).contains("1199 bytes, expected 1200"), "{}", e(&t));
        let mut t = tiles(2, 40, 30, 3);
        assert!(build(&t, &o).is_ok());
        t[0].pixels.push(0);
        assert!(e(&t).contains("tile 0: 3601 bytes"), "{}", e(&t));
        // Both RGB and gray tiles are accepted.
        let mut t = vec![tile(8, 8, 3, "", |_| 9), tile(8, 8, 3, "", |_| 9)];
        t[1].channels = 3;
        assert!(build(&t, &o).is_ok());
    }

    /// First entry of the first quantisation table, which tells the quality.
    fn q0(jpeg: &[u8]) -> u8 {
        let i = jpeg.windows(2).position(|w| w == [0xFF, 0xDB]).unwrap();
        jpeg[i + 5]
    }

    fn noisy_tiles(n: usize, w: u32, h: u32) -> Vec<Tile> {
        let mut s = 0x9E37_79B9u32;
        (0..n)
            .map(|i| {
                tile(w, h, 3, &format!("f{i}"), |_| {
                    s ^= s << 13;
                    s ^= s >> 17;
                    s ^= s << 5;
                    s as u8
                })
            })
            .collect()
    }

    /// The `(quality marker, size)` of each step when the cap is lowered one
    /// byte below the previous result until nothing fits.
    fn quality_walk(t: &[Tile], max_width: u32) -> Vec<(u8, usize)> {
        let mut cap = usize::MAX;
        let mut out = Vec::new();
        for _ in 0..40 {
            let Ok(j) = build(
                t,
                &Options {
                    max_width,
                    max_bytes: cap,
                    ..Options::default()
                },
            ) else {
                return out;
            };
            out.push((q0(&j), j.len()));
            cap = j.len() - 1;
        }
        panic!("the size cap never failed: {out:?}")
    }

    #[test]
    fn quality_steps_down_by_ten_then_four() {
        let t = noisy_tiles(2, 64, 64);
        let got: Vec<u8> = quality_walk(&t, 1280).iter().map(|x| x.0).collect();
        // The marker of each quality, from the encoder itself.
        let marker = |q: u8| {
            let mut out = Vec::new();
            jpeg_encoder::Encoder::new(&mut out, q)
                .encode(&[0; 64 * 3], 8, 8, jpeg_encoder::ColorType::Rgb)
                .unwrap();
            q0(&out)
        };
        let want: Vec<u8> = [85, 75, 65, 55, 45, 35, 25, 15, 11, 7, 3, 1]
            .into_iter()
            .map(marker)
            .collect();
        assert_eq!(got, want);
    }

    #[test]
    fn size_cap_error_names_quality_one() {
        let o = Options {
            max_bytes: 10,
            ..Options::default()
        };
        let e = build(&tiles(2, 64, 64, 1), &o).unwrap_err().to_string();
        assert!(e.contains("at quality 1"), "{e}");
        assert!(e.contains("10 byte cap"), "{e}");
        // The last quality is still tried: the walk ends on a result.
        assert!(!quality_walk(&noisy_tiles(2, 64, 64), 1280).is_empty());
    }

    /// Mean luma of a w x h box of the decoded sheet.
    fn mean(img: &image::GrayImage, x: u32, y: u32, w: u32, h: u32) -> f64 {
        let mut s = 0u32;
        for yy in y..y + h {
            for xx in x..x + w {
                s += img.get_pixel(xx, yy)[0] as u32;
            }
        }
        s as f64 / (w * h) as f64
    }

    #[test]
    fn tiles_land_in_their_grid_cells() {
        // 2x2 grid of flat 16x16 tiles of distinct brightness.
        let t: Vec<Tile> = [40u8, 100, 160, 220]
            .iter()
            .map(|&v| tile(16, 16, 1, "", move |_| v))
            .collect();
        let o = Options {
            columns: Some(2),
            ..Options::default()
        };
        let jpeg = build(&t, &o).unwrap();
        assert_eq!(dims(&jpeg), (34, 52));
        let img = image::load_from_memory(&jpeg).unwrap().to_luma8();
        for (i, v) in [40.0, 100.0, 160.0, 220.0].into_iter().enumerate() {
            let (x0, y0) = ((i as u32 % 2) * 18, (i as u32 / 2) * 27);
            let m = mean(&img, x0 + 4, y0 + LABEL_H + 4, 8, 8);
            assert!((m - v).abs() < 20.0, "tile {i}: {m} vs {v}");
            // The empty label strip above it is black.
            let l = mean(&img, x0 + 4, y0, 8, 4);
            assert!(l < 40.0, "label strip {i}: {l}");
        }
    }

    #[test]
    fn fill_paints_exactly_the_rectangle() {
        let (w, h) = (8usize, 6usize);
        let mut c = vec![7u8; w * h * 3];
        fill(&mut c, w, 2, 1, 3, 2, [1, 2, 3]);
        for y in 0..h {
            for x in 0..w {
                let inside = (2..5).contains(&x) && (1..3).contains(&y);
                let want = if inside { [1, 2, 3] } else { [7, 7, 7] };
                let o = (y * w + x) * 3;
                assert_eq!(c[o..o + 3], want, "({x},{y})");
            }
        }
    }

    fn gray_5x3() -> Tile {
        Tile {
            label: String::new(),
            width: 5,
            height: 3,
            channels: 1,
            pixels: vec![
                0, 11, 20, 30, 42, 50, 60, 70, 80, 90, 100, 113, 120, 130, 140,
            ],
        }
    }

    #[test]
    fn scale_into_box_filter_rounds_to_nearest() {
        let t = gray_5x3();
        let l = Layout {
            columns: 1,
            rows: 1,
            tile_w: 2,
            tile_h: 2,
            width: 0,
            height: 0,
        };
        let stride = 5usize;
        let mut c = vec![7u8; stride * 4 * 3];
        scale_into(&mut c, stride, 1, 1, &l, &t);
        // Boxes: x in [0,2) [2,5), y in [0,1) [1,3).
        let want = [[6u8, 31], [81, 105]];
        for y in 0..4usize {
            for x in 0..stride {
                let o = (y * stride + x) * 3;
                let px = &c[o..o + 3];
                if (1..3).contains(&x) && (1..3).contains(&y) {
                    let v = want[y - 1][x - 1];
                    assert_eq!(px, [v, v, v], "({x},{y})");
                } else {
                    assert_eq!(px, [7, 7, 7], "({x},{y}) outside the tile");
                }
            }
        }
    }

    #[test]
    fn scale_into_copies_rgb_channels_in_place() {
        let t = Tile {
            label: String::new(),
            width: 2,
            height: 2,
            channels: 3,
            pixels: (1..=12).map(|v| v * 10).collect(),
        };
        let l = Layout {
            columns: 1,
            rows: 1,
            tile_w: 2,
            tile_h: 2,
            width: 0,
            height: 0,
        };
        let mut c = vec![0u8; 2 * 2 * 3];
        scale_into(&mut c, 2, 0, 0, &l, &t);
        assert_eq!(c, t.pixels);
        // A 2x2 RGB tile halved to one pixel averages each channel alone.
        let l1 = Layout {
            tile_w: 1,
            tile_h: 1,
            ..l
        };
        let mut c = vec![0u8; 3];
        scale_into(&mut c, 1, 0, 0, &l1, &t);
        // R: 10,40,70,100 -> 55; G: 20,50,80,110 -> 65; B: 30,60,90,120 -> 75.
        assert_eq!(c, [55, 65, 75]);
    }

    #[test]
    fn every_label_glyph_exists() {
        let mut seen = Vec::new();
        for ch in "0123456789+-.sf".chars() {
            let g = glyph(ch).unwrap_or_else(|| panic!("no glyph for {ch:?}"));
            assert!(g.iter().any(|&r| r != 0), "{ch:?} is blank");
            assert!(g.iter().all(|&r| r < 32), "{ch:?} wider than 5 px");
            assert!(!seen.contains(&g), "{ch:?} repeats another glyph");
            seen.push(g);
        }
        for ch in [' ', 'x', 'F', 'é'] {
            assert!(glyph(ch).is_none(), "{ch:?}");
        }
    }

    /// Render `art` ('#' = white) into a w x h canvas at (x, y).
    fn art_canvas(w: usize, h: usize, parts: &[(usize, usize, &[&str])]) -> Vec<u8> {
        let mut c = vec![0u8; w * h * 3];
        for &(x, y, art) in parts {
            for (dy, row) in art.iter().enumerate() {
                for (dx, ch) in row.chars().enumerate() {
                    if ch == '#' {
                        let o = ((y + dy) * w + x + dx) * 3;
                        c[o..o + 3].copy_from_slice(&[255; 3]);
                    }
                }
            }
        }
        c
    }

    const ART_1: [&str; 7] = [
        "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###.",
    ];
    const ART_F: [&str; 7] = [
        "..##.", ".#...", "####.", ".#...", ".#...", ".#...", ".#...",
    ];

    #[test]
    fn draw_text_places_glyphs_pixel_exact() {
        let (a1, af) = (ART_1, ART_F);
        let mut c = vec![0u8; 14 * 10 * 3];
        draw_text(&mut c, 14, 1, 2, 100, "1f");
        // '1' at x=1, 'f' one glyph plus one blank column later (x=7).
        assert_eq!(c, art_canvas(14, 10, &[(1, 2, &a1[..]), (7, 2, &af[..])]));
        // Unknown characters draw nothing but still take their cell.
        let mut c = vec![0u8; 14 * 10 * 3];
        draw_text(&mut c, 14, 1, 2, 100, "x1");
        assert_eq!(c, art_canvas(14, 10, &[(7, 2, &a1[..])]));
    }

    #[test]
    fn draw_text_clips_at_the_tile_width() {
        let a1 = ART_1;
        // Text starts 2 px in, so the limit is x - 2 + max_w = 8: the first
        // glyph (2..7) fits and the second (8..13) does not.
        let mut c = vec![0u8; 20 * 10 * 3];
        draw_text(&mut c, 20, 2, 1, 8, "11");
        assert_eq!(c, art_canvas(20, 10, &[(2, 1, &a1[..])]));
        // One pixel wider and the second glyph is cut too (13 > 12).
        let mut c = vec![0u8; 20 * 10 * 3];
        draw_text(&mut c, 20, 2, 1, 12, "11");
        assert_eq!(c, art_canvas(20, 10, &[(2, 1, &a1[..])]));
        // At exactly 13 it fits.
        let mut c = vec![0u8; 20 * 10 * 3];
        draw_text(&mut c, 20, 2, 1, 13, "11");
        assert_eq!(c, art_canvas(20, 10, &[(2, 1, &a1[..]), (8, 1, &a1[..])]));
    }

    #[test]
    fn layout_rejects_each_empty_dimension() {
        let o = Options::default();
        assert!(layout(1, 0, 5, &o).is_err());
        assert!(layout(1, 5, 0, &o).is_err());
        assert!(layout(1, 0, 0, &o).is_err());
        assert!(layout(1, 1, 1, &o).is_ok());
    }

    #[test]
    fn tiles_fill_their_whole_cells() {
        // Tile values are far from the 96 gray of the separators, and the
        // outer strips of each cell show whether a tile reached its edge.
        let t: Vec<Tile> = [240u8, 200, 160, 230]
            .iter()
            .map(|&v| tile(16, 16, 1, "", move |_| v))
            .collect();
        let o = Options {
            columns: Some(2),
            ..Options::default()
        };
        let img = image::load_from_memory(&build(&t, &o).unwrap())
            .unwrap()
            .to_luma8();
        for (i, v) in [240.0, 200.0, 160.0, 230.0].into_iter().enumerate() {
            let (x0, y0) = ((i as u32 % 2) * 18, (i as u32 / 2) * 27);
            let top = y0 + LABEL_H;
            // Right-hand and bottom 3 px of the tile.
            let right = mean(&img, x0 + 12, top + 4, 3, 8);
            let bottom = mean(&img, x0 + 4, top + 12, 8, 3);
            assert!((right - v).abs() < 25.0, "tile {i} right edge: {right}");
            assert!((bottom - v).abs() < 25.0, "tile {i} bottom edge: {bottom}");
        }
    }

    /// Bright-pixel mask of the label strip against the expected glyphs at
    /// (gx, gy) of a decoded sheet.
    fn label_mismatches(img: &image::GrayImage, text: &str, gx: u32, gy: u32) -> usize {
        let mut want = std::collections::HashSet::new();
        for (n, ch) in text.chars().enumerate() {
            let Some(rows) = glyph(ch) else { continue };
            for (y, bits) in rows.iter().enumerate() {
                for x in 0..GLYPH_W {
                    if bits >> (GLYPH_W - 1 - x) & 1 == 1 {
                        want.insert((gx + n as u32 * (GLYPH_W + 1) + x, gy + y as u32));
                    }
                }
            }
        }
        let mut bad = 0;
        for y in 0..LABEL_H {
            for x in 0..img.width() {
                if (img.get_pixel(x, y)[0] > 128) != want.contains(&(x, y)) {
                    bad += 1;
                }
            }
        }
        bad
    }

    #[test]
    fn label_text_starts_two_pixels_in_and_one_down() {
        let t = vec![tile(40, 12, 1, "88 8", |_| 0)];
        let img = image::load_from_memory(&build(&t, &Options::default()).unwrap())
            .unwrap()
            .to_luma8();
        let here = label_mismatches(&img, "88 8", 2, 1);
        let moved = [(0, 1), (4, 1), (2, 0), (2, 2), (1, 1)]
            .map(|(x, y)| label_mismatches(&img, "88 8", x, y));
        assert!(
            here * 3 < *moved.iter().min().unwrap(),
            "{here} vs {moved:?}"
        );
    }

    #[test]
    fn labels_sit_in_every_cell_of_a_grid() {
        // The second row's label starts below the first row's tile.
        let t: Vec<Tile> = (0..4).map(|_| tile(40, 12, 1, "88", |_| 0)).collect();
        let o = Options {
            columns: Some(2),
            ..Options::default()
        };
        let img = image::load_from_memory(&build(&t, &o).unwrap())
            .unwrap()
            .to_luma8();
        for (i, (x0, y0)) in [(0u32, 0u32), (42, 0), (0, 23), (42, 23)]
            .into_iter()
            .enumerate()
        {
            let strip = image::imageops::crop_imm(&img, x0, y0, 40, LABEL_H).to_image();
            let here = label_mismatches(&strip, "88", 2, 1);
            let moved = [(0, 1), (2, 0), (4, 1)].map(|(x, y)| label_mismatches(&strip, "88", x, y));
            assert!(
                here * 3 < *moved.iter().min().unwrap(),
                "{i}: {here} vs {moved:?}"
            );
        }
    }

    #[test]
    fn scale_into_upscale_repeats_pixels() {
        // The layout never upscales, but a box is never empty if it does.
        let t = Tile {
            label: String::new(),
            width: 2,
            height: 2,
            channels: 1,
            pixels: vec![10, 20, 30, 40],
        };
        let l = Layout {
            columns: 1,
            rows: 1,
            tile_w: 4,
            tile_h: 4,
            width: 0,
            height: 0,
        };
        let mut c = vec![0u8; 4 * 4 * 3];
        scale_into(&mut c, 4, 0, 0, &l, &t);
        let got: Vec<u8> = c.chunks(3).map(|p| p[0]).collect();
        #[rustfmt::skip]
        let want = [
            10, 10, 20, 20,
            10, 10, 20, 20,
            30, 30, 40, 40,
            30, 30, 40, 40,
        ];
        assert_eq!(got, want);
    }
}
