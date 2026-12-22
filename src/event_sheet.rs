// SPDX-License-Identifier: MIT
//! One before/glitch/after contact sheet per event, built from a recording's
//! frames (tight luma or NV12/NV21).
//!
//! The window policy is the one `tests/contact_sheet_cases.rs` fixes: `n`
//! distinct frames centred on the event, shifted (never padded or repeated)
//! so that near the start or end of the recording the window still holds `n`
//! distinct frames. Cropping, tiling, labels and the JPEG byte cap come from
//! [`glitch_stills`] and [`contact_sheet`]; this module only picks frames and
//! shrinks the sheet width until the cap holds.
//!
//! The record path ([`crate::record`]) keeps the analysis pictures around
//! its candidate events as [`Frame::Luma`] and calls [`sheet_numbered`] with
//! the recorder's own frame numbers.

use crate::contact_sheet::{self, Tile};
use crate::glitch_stills::{self, NvFormat, Rect};

/// One full frame as the recorder delivers it.
#[derive(Debug, Clone)]
pub enum Frame {
    /// Tight luma plane, `w * h` bytes.
    Luma { data: Vec<u8>, w: u32, h: u32 },
    /// Tight NV12/NV21 frame (Y plane then interleaved chroma).
    // No recorder hands over full NV frames yet (both analysis streams are
    // luma); tests/event_sheet_cases.rs builds sheets from them.
    #[allow(dead_code)]
    Nv {
        data: Vec<u8>,
        w: u32,
        h: u32,
        format: NvFormat,
    },
}

/// Smallest sheet width tried before giving up on the byte budget.
const MIN_WIDTH: u32 = 96;

/// Frame numbers of the window: `n` (at most `total`) consecutive frames
/// containing `event`, centred on it when possible and shifted at the edges.
pub fn window(total: usize, event_frame: usize, n: usize) -> Vec<usize> {
    let n = n.min(total);
    let event = event_frame.min(total.saturating_sub(1));
    let start = event.saturating_sub(n / 2).min(total - n);
    (start..start + n).collect()
}

/// Label text: frame number and time since frame `first` (the recording's
/// first frame), e.g. `f123 +2.050s`. Uses only characters the sheet font
/// draws.
pub fn label(frame: usize, first: usize, fps: f64) -> String {
    let i = frame.saturating_sub(first);
    let t = if fps > 0.0 { i as f64 / fps } else { 0.0 };
    format!("f{frame} +{t:.3}s")
}

fn tile(frame: &Frame, region: Rect, label: String) -> Result<Tile, String> {
    let e = |e: anyhow::Error| format!("{e:#}");
    match frame {
        Frame::Luma { data, w, h } => {
            let img = glitch_stills::crop_luma(data, *w, *h, region).map_err(e)?;
            Ok(Tile {
                label,
                width: img.width(),
                height: img.height(),
                channels: 1,
                pixels: img.into_raw(),
            })
        }
        Frame::Nv { data, w, h, format } => {
            let img = glitch_stills::crop_nv(data, *w, *h, region, *format).map_err(e)?;
            Ok(Tile {
                label,
                width: img.width(),
                height: img.height(),
                channels: 3,
                pixels: img.into_raw(),
            })
        }
    }
}

/// Build one JPEG sheet of `n` frames around `event_frame` (of `total`),
/// each cropped to `region`, labelled with frame number and time at `fps`.
/// `frames(i)` returns frame `i` or `None` when it is unavailable (an error).
/// The JPEG is at most `max_bytes`: quality drops first, then the width.
// The record path numbers frames with `sheet_numbered`;
// tests/event_sheet_cases.rs calls this one.
#[cfg_attr(not(test), allow(dead_code))]
pub fn sheet(
    frames: &dyn Fn(usize) -> Option<Frame>,
    total: usize,
    event_frame: usize,
    region: Rect,
    n: usize,
    fps: f64,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    sheet_numbered(frames, 0, total, event_frame, region, n, fps, max_bytes)
}

/// [`sheet`] for frames numbered `first..first + total` (a recorder's own
/// frame numbers, which need not start at 0): `frames(i)` and `event_frame`
/// use those numbers, the labels show them with the time since `first`.
#[allow(clippy::too_many_arguments)]
pub fn sheet_numbered(
    frames: &dyn Fn(usize) -> Option<Frame>,
    first: usize,
    total: usize,
    event_frame: usize,
    region: Rect,
    n: usize,
    fps: f64,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if total == 0 || n == 0 {
        return Err("event sheet needs at least one frame".into());
    }
    if n > contact_sheet::MAX_TILES {
        return Err(format!(
            "event sheet takes at most {} frames",
            contact_sheet::MAX_TILES
        ));
    }
    let mut tiles = Vec::new();
    for i in window(total, event_frame.saturating_sub(first), n) {
        let i = first + i;
        let f = frames(i).ok_or_else(|| format!("frame {i} is not available"))?;
        tiles.push(tile(&f, region, label(i, first, fps))?);
    }
    let mut opts = contact_sheet::Options {
        max_bytes,
        ..Default::default()
    };
    loop {
        let err = match contact_sheet::build(&tiles, &opts) {
            Ok(j) => return Ok(j),
            Err(e) => format!("{e:#}"),
        };
        if opts.max_width <= MIN_WIDTH {
            return Err(err);
        }
        opts.max_width = (opts.max_width * 3 / 4).max(MIN_WIDTH);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 64;
    const H: u32 = 48;
    const R: Rect = Rect {
        x: 8,
        y: 8,
        w: 40,
        h: 30,
    };

    fn flat(v: u8) -> Frame {
        Frame::Luma {
            data: vec![v; (W * H) as usize],
            w: W,
            h: H,
        }
    }

    #[test]
    fn window_start_middle_end() {
        assert_eq!(window(30, 0, 5), vec![0, 1, 2, 3, 4]);
        assert_eq!(window(30, 1, 5), vec![0, 1, 2, 3, 4]);
        assert_eq!(window(30, 15, 5), vec![13, 14, 15, 16, 17]);
        assert_eq!(window(30, 29, 5), vec![25, 26, 27, 28, 29]);
        assert_eq!(window(30, 28, 5), vec![25, 26, 27, 28, 29]);
        assert_eq!(window(3, 1, 5), vec![0, 1, 2]);
        assert_eq!(window(30, 99, 3), vec![27, 28, 29]);
    }

    #[test]
    fn labels_in_order() {
        let w = window(30, 15, 5);
        let l: Vec<String> = w.iter().map(|&i| label(i, 0, 60.0)).collect();
        assert_eq!(l[0], "f13 +0.217s");
        assert_eq!(l[2], "f15 +0.250s");
        assert!(l.windows(2).all(|p| p[0] < p[1] || p[0].len() < p[1].len()));
    }

    #[test]
    fn sheet_is_jpeg_and_calls_window_frames() {
        let seen = std::cell::RefCell::new(Vec::new());
        let f = |i: usize| {
            seen.borrow_mut().push(i);
            Some(flat((i * 8) as u8))
        };
        let j = sheet(&f, 30, 0, R, 5, 60.0, 100_000).unwrap();
        assert_eq!(&j[..2], &[0xFF, 0xD8]);
        assert_eq!(*seen.borrow(), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn budget_respected_on_noise() {
        let mut s = 12345u32;
        let noisy: Vec<u8> = (0..W * H)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                (s >> 24) as u8
            })
            .collect();
        let f = |_| {
            Some(Frame::Luma {
                data: noisy.clone(),
                w: W,
                h: H,
            })
        };
        let big = Rect {
            x: 0,
            y: 0,
            w: W,
            h: H,
        };
        for cap in [20_000usize, 6_000, 2_500] {
            let j = sheet(&f, 10, 5, big, 5, 30.0, cap).unwrap();
            assert!(j.len() <= cap, "{} > {cap}", j.len());
        }
        assert!(sheet(&f, 10, 5, big, 5, 30.0, 50).is_err());
    }

    #[test]
    fn numbered_sheet_asks_for_the_recorders_frame_numbers() {
        let seen = std::cell::RefCell::new(Vec::new());
        let f = |i: usize| {
            seen.borrow_mut().push(i);
            Some(flat((i * 8) as u8))
        };
        let j = sheet_numbered(&f, 33, 60, 63, R, 3, 30.0, 100_000).unwrap();
        assert_eq!(&j[..2], &[0xFF, 0xD8]);
        assert_eq!(*seen.borrow(), vec![62, 63, 64]);
        assert_eq!(label(63, 33, 30.0), "f63 +1.000s");
        seen.borrow_mut().clear();
        // Near the start the window shifts inside the numbered range.
        sheet_numbered(&f, 33, 60, 33, R, 3, 30.0, 100_000).unwrap();
        assert_eq!(*seen.borrow(), vec![33, 34, 35]);
    }

    #[test]
    fn nv_frames_and_missing_frame() {
        let nv = |_| {
            Some(Frame::Nv {
                data: vec![128; (W * H * 3 / 2) as usize],
                w: W,
                h: H,
                format: NvFormat::Nv21,
            })
        };
        assert!(sheet(&nv, 10, 4, R, 3, 25.0, 50_000).is_ok());
        let gap = |i| (i != 4).then(|| flat(0));
        assert!(sheet(&gap, 10, 4, R, 3, 25.0, 50_000).is_err());
    }
}
