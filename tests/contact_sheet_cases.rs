// SPDX-License-Identifier: MIT
//! Event contact sheet: right frames, in order, cropped to the region, small.
//!
//! The module only turns tiles into a JPEG; picking the frames around an event
//! and cropping to the region is the caller's job, so this test plays the
//! caller: it builds synthetic full frames that each carry their own number as
//! the position of a bright block, selects frames around an event (window kept
//! inside the recording at both ends), crops to the AM62P region, builds the
//! sheet, decodes the JPEG and reads the numbers back.
#![allow(dead_code)]

#[path = "../src/contact_sheet.rs"]
mod contact_sheet;

use contact_sheet::{DEFAULT_MAX_BYTES, DEFAULT_TILES, Options, Tile, build, layout};

const FW: usize = 2304;
const FH: usize = 1296;
/// AM62P region [x0, y0, x1, y1] in the full frame.
const REGION: [usize; 4] = [1080, 280, 1600, 790];
const RW: usize = REGION[2] - REGION[0];
const RH: usize = REGION[3] - REGION[1];
const BLOCK_W: usize = 12;
const STEP: usize = 16;
const MARGIN: usize = 8;
const NFRAMES: usize = 30;
const SEP: u32 = 2;

/// Full gray frame: white outside the region, dark inside, with a bright block
/// whose x offset in the region encodes `n`.
fn frame(n: usize) -> Vec<u8> {
    let mut f = vec![255u8; FW * FH];
    for y in REGION[1]..REGION[3] {
        for x in REGION[0]..REGION[2] {
            f[y * FW + x] = 30;
        }
    }
    let bx = REGION[0] + MARGIN + n * STEP;
    for y in REGION[1] + 100..REGION[1] + 160 {
        for x in bx..bx + BLOCK_W {
            f[y * FW + x] = 240;
        }
    }
    f
}

fn crop(f: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(RW * RH);
    for y in REGION[1]..REGION[3] {
        out.extend_from_slice(&f[y * FW + REGION[0]..y * FW + REGION[2]]);
    }
    out
}

/// `count` frame numbers around `event`, kept inside 0..total (window shifts).
fn window(event: usize, count: usize, total: usize) -> Vec<usize> {
    let start = event
        .saturating_sub(count / 2)
        .min(total.saturating_sub(count));
    (start..(start + count).min(total)).collect()
}

fn tiles_for(frames: &[usize]) -> Vec<Tile> {
    frames
        .iter()
        .map(|&n| Tile {
            label: format!("f{n} +{}.{:02}s", n / 60, n % 60),
            width: RW as u32,
            height: RH as u32,
            channels: 1,
            pixels: crop(&frame(n)),
        })
        .collect()
}

/// Read the frame number carried by tile `idx` of a decoded sheet.
fn read_number(img: &image::GrayImage, idx: usize, tile_w: u32, tile_h: u32, top: u32) -> usize {
    let x0 = idx as u32 * (tile_w + SEP);
    let (mut sum, mut cnt) = (0u64, 0u64);
    for y in top..top + tile_h {
        for x in x0..x0 + tile_w {
            if img.get_pixel(x, y)[0] > 135 {
                sum += (x - x0) as u64;
                cnt += 1;
            }
        }
    }
    assert!(cnt > 0, "tile {idx} has no marker block");
    let centre = sum as f64 / cnt as f64 / (tile_w as f64 / RW as f64);
    let n = (centre - (MARGIN + BLOCK_W / 2) as f64) / STEP as f64;
    n.round() as usize
}

fn sheet_numbers(event: usize) -> (Vec<usize>, Vec<usize>, usize) {
    let frames = window(event, DEFAULT_TILES, NFRAMES);
    let jpeg = build(&tiles_for(&frames), &Options::default()).unwrap();
    let lay = layout(frames.len(), RW as u32, RH as u32, &Options::default()).unwrap();
    let img = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
        .unwrap()
        .into_luma8();
    assert_eq!((img.width(), img.height()), (lay.width, lay.height));
    let top = lay.height - lay.tile_h;
    let read = (0..frames.len())
        .map(|i| read_number(&img, i, lay.tile_w, lay.tile_h, top))
        .collect();
    (frames, read, jpeg.len())
}

#[test]
fn event_in_the_middle_is_centred_and_ordered() {
    let (frames, read, _) = sheet_numbers(15);
    assert_eq!(frames, vec![13, 14, 15, 16, 17]);
    assert_eq!(read, frames);
}

#[test]
fn event_at_the_start_clamps_to_first_frames() {
    for ev in [0, 1] {
        let (frames, read, _) = sheet_numbers(ev);
        assert_eq!(frames, vec![0, 1, 2, 3, 4], "event {ev}");
        assert_eq!(read, frames, "event {ev}");
    }
}

#[test]
fn event_at_the_end_clamps_to_last_frames() {
    for ev in [NFRAMES - 1, NFRAMES - 2] {
        let (frames, read, _) = sheet_numbers(ev);
        assert_eq!(frames, vec![25, 26, 27, 28, 29], "event {ev}");
        assert_eq!(read, frames, "event {ev}");
    }
}

#[test]
fn short_recording_gives_fewer_tiles() {
    let frames = window(1, 5, 3);
    assert_eq!(frames, vec![0, 1, 2]);
    let jpeg = build(&tiles_for(&frames), &Options::default()).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap();
    assert_eq!(img.width(), 3 * ((1280 - 2 * SEP) / 3) + 2 * SEP);
}

#[test]
fn layout_is_one_row_of_five_scaled_to_width() {
    let lay = layout(5, RW as u32, RH as u32, &Options::default()).unwrap();
    assert_eq!((lay.columns, lay.rows), (5, 1));
    assert_eq!(lay.tile_w, (1280 - 4 * SEP) / 5);
    // Aspect ratio of the 520x510 region is kept.
    let want_h = (RH as f64 * lay.tile_w as f64 / RW as f64).round() as u32;
    assert_eq!(lay.tile_h, want_h);
    assert!(lay.width <= 1280);
}

#[test]
fn crop_shows_only_the_region() {
    // Outside the region the frame is white; the sheet tiles must be dark
    // background plus the marker, with no white border bleeding in.
    let frames = window(15, 5, NFRAMES);
    let jpeg = build(&tiles_for(&frames), &Options::default()).unwrap();
    let lay = layout(5, RW as u32, RH as u32, &Options::default()).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap().into_luma8();
    let top = lay.height - lay.tile_h;
    for i in 0..5u32 {
        let x0 = i * (lay.tile_w + SEP);
        // Tile edge pixels (a couple of px in, away from the JPEG ringing).
        for (x, y) in [
            (x0 + 3, top + 3),
            (x0 + lay.tile_w - 4, top + 3),
            (x0 + 3, lay.height - 4),
            (x0 + lay.tile_w - 4, lay.height - 4),
        ] {
            let v = img.get_pixel(x, y)[0];
            assert!((15..=60).contains(&v), "tile {i} corner ({x},{y}) = {v}");
        }
    }
    // Marker rows sit 100..160 px into the region, so vertically it must land
    // in that band of the scaled tile.
    let sc = lay.tile_w as f64 / RW as f64;
    let x0 = 2 * (lay.tile_w + SEP);
    let bright_rows: Vec<u32> = (top..lay.height)
        .filter(|&y| (x0..x0 + lay.tile_w).any(|x| img.get_pixel(x, y)[0] > 135))
        .map(|y| y - top)
        .collect();
    let lo = *bright_rows.first().unwrap() as f64 / sc;
    let hi = (*bright_rows.last().unwrap() + 1) as f64 / sc;
    assert!((92.0..=108.0).contains(&lo), "marker top at {lo}");
    assert!((152.0..=168.0).contains(&hi), "marker bottom at {hi}");
}

#[test]
fn nine_tiles_read_back_row_major() {
    let frames: Vec<usize> = (10..19).collect();
    let jpeg = build(&tiles_for(&frames), &Options::default()).unwrap();
    let lay = layout(9, RW as u32, RH as u32, &Options::default()).unwrap();
    assert_eq!((lay.columns, lay.rows), (3, 3));
    let img = image::load_from_memory(&jpeg).unwrap().into_luma8();
    assert_eq!((img.width(), img.height()), (lay.width, lay.height));
    for (i, &want) in frames.iter().enumerate() {
        let (c, r) = ((i % 3) as u32, (i / 3) as u32);
        let x0 = c * (lay.tile_w + SEP);
        let y0 = r * (lay.height - 2 * SEP) / 3 + r * SEP;
        let top = y0 + (lay.height - 2 * SEP) / 3 - lay.tile_h;
        let (mut sum, mut cnt) = (0u64, 0u64);
        for y in top..top + lay.tile_h {
            for x in x0..x0 + lay.tile_w {
                if img.get_pixel(x, y)[0] > 135 {
                    sum += (x - x0) as u64;
                    cnt += 1;
                }
            }
        }
        assert!(cnt > 0, "tile {i} empty");
        let centre = sum as f64 / cnt as f64 / (lay.tile_w as f64 / RW as f64);
        let got = ((centre - (MARGIN + BLOCK_W / 2) as f64) / STEP as f64).round() as usize;
        assert_eq!(got, want, "tile {i}");
    }
}

#[test]
fn default_sheet_stays_under_the_byte_limit() {
    assert_eq!(DEFAULT_MAX_BYTES, 120 * 1024);
    for ev in [0, 15, NFRAMES - 1] {
        let (_, _, len) = sheet_numbers(ev);
        assert!(len <= DEFAULT_MAX_BYTES, "event {ev}: {len} bytes");
        // Clean synthetic content should be far below the cap.
        assert!(len < DEFAULT_MAX_BYTES / 2, "event {ev}: {len} bytes");
    }
}

#[test]
fn noisy_region_still_fits_the_limit_and_keeps_order() {
    let mut s = 0x9E37_79B9u32;
    let frames = window(15, 5, NFRAMES);
    let tiles: Vec<Tile> = frames
        .iter()
        .map(|&n| {
            let mut t = tiles_for(&[n]).remove(0);
            for p in t.pixels.iter_mut() {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                if *p < 100 {
                    *p = (s % 90) as u8;
                }
            }
            t
        })
        .collect();
    let jpeg = build(&tiles, &Options::default()).unwrap();
    assert!(jpeg.len() <= DEFAULT_MAX_BYTES, "{} bytes", jpeg.len());
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    let lay = layout(5, RW as u32, RH as u32, &Options::default()).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap().into_luma8();
    let top = lay.height - lay.tile_h;
    let read: Vec<usize> = (0..5)
        .map(|i| read_number(&img, i, lay.tile_w, lay.tile_h, top))
        .collect();
    assert_eq!(read, frames);
}

#[test]
fn rgb_tiles_give_the_same_geometry() {
    let mut t = tiles_for(&[3, 4]);
    for tile in t.iter_mut() {
        tile.pixels = tile.pixels.iter().flat_map(|&v| [v, v, v]).collect();
        tile.channels = 3;
    }
    let jpeg = build(&t, &Options::default()).unwrap();
    let lay = layout(2, RW as u32, RH as u32, &Options::default()).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap();
    assert_eq!((img.width(), img.height()), (lay.width, lay.height));
}
