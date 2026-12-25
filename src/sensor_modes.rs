// SPDX-License-Identifier: MIT
//! Per-board table of the IMX708 sensor modes `record` may use: resolution
//! against frame rate, with the line time and readout time that decide
//! rolling-shutter skew and the longest exposure that still leaves no gap
//! between frames.
//!
//! Every table is sorted by resolution, largest first. Only the LicheeRV
//! 2304x1296 mode was measured on a board; the rest come from the public
//! IMX708 / libcamera mode lists and say so in `note`.

#![allow(dead_code)]

/// Boards the table covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    LicheeRvNano,
    PiZeroW,
    PiZero2W,
}

/// How the sensor reduces its pixel array for a mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binning {
    None,
    /// 2x2 binned.
    Bin2x2,
}

impl Binning {
    fn label(self) -> &'static str {
        match self {
            Binning::None => "none",
            Binning::Bin2x2 => "2x2",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SensorMode {
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    /// Highest frame rate the mode reaches (frames per second).
    pub max_fps: f32,
    pub binning: Binning,
    /// Sensor crop (x, y, width, height) in full-array pixels, if any.
    pub crop: Option<(u32, u32, u32, u32)>,
    /// Time of one sensor line at `max_fps`, microseconds.
    pub line_time_us: f32,
    /// Time to read the whole frame out (rolling-shutter skew top to bottom),
    /// milliseconds.
    pub readout_ms: f32,
    /// True only where this was measured on a board.
    pub measured: bool,
    pub note: &'static str,
}

// LicheeRV: 2494 lines per frame at 30 fps in the cvi-still driver; at 56 fps
// the line time derived from that frame length is 1e6 / (56 * 2494) us.
const LICHEE: &[SensorMode] = &[
    SensorMode {
        name: "2304x1296 binned",
        width: 2304,
        height: 1296,
        max_fps: 56.0,
        binning: Binning::Bin2x2,
        crop: None,
        line_time_us: 7.16,
        readout_ms: 9.3,
        measured: true,
        note: "measured up to 56 fps; frames drop above ~48 fps with analysis on; line time and readout derived from the driver's frame length",
    },
    SensorMode {
        name: "1536x864 crop+binned",
        width: 1536,
        height: 864,
        max_fps: 120.0,
        binning: Binning::Bin2x2,
        crop: Some((768, 432, 3072, 1728)),
        line_time_us: 6.5,
        readout_ms: 5.6,
        measured: false,
        note: "not yet measured; planned, the SG2002 ISP/VENC limit is unknown",
    },
];

const PI_NOTE_BIG: &str = "libcamera imx708 mode list; not measured, the Pi path was not run on a board; the Zero's CSI/encoder may deliver less";
const PI: &[SensorMode] = &[
    SensorMode {
        name: "4608x2592 full",
        width: 4608,
        height: 2592,
        max_fps: 14.0,
        binning: Binning::None,
        crop: None,
        line_time_us: 27.5,
        readout_ms: 71.0,
        measured: false,
        note: PI_NOTE_BIG,
    },
    SensorMode {
        name: "2304x1296 binned",
        width: 2304,
        height: 1296,
        max_fps: 56.0,
        binning: Binning::Bin2x2,
        crop: None,
        line_time_us: 13.8,
        readout_ms: 17.9,
        measured: false,
        note: "libcamera imx708 mode list; not measured, the Pi path was not run on a board",
    },
    SensorMode {
        name: "1536x864 crop+binned",
        width: 1536,
        height: 864,
        max_fps: 120.0,
        binning: Binning::Bin2x2,
        crop: Some((768, 432, 3072, 1728)),
        line_time_us: 9.6,
        readout_ms: 8.3,
        measured: false,
        note: "libcamera imx708 mode list; not measured, the Pi path was not run on a board",
    },
];

pub fn modes(board: Board) -> &'static [SensorMode] {
    match board {
        Board::LicheeRvNano => LICHEE,
        Board::PiZeroW | Board::PiZero2W => PI,
    }
}

fn board_name(board: Board) -> &'static str {
    match board {
        Board::LicheeRvNano => "LicheeRV Nano",
        Board::PiZeroW => "Pi Zero W",
        Board::PiZero2W => "Pi Zero 2 W",
    }
}

fn fastest(list: &'static [SensorMode]) -> &'static SensorMode {
    // Ties go to the larger picture (the table is largest first).
    list.iter()
        .fold(&list[0], |b, m| if m.max_fps > b.max_fps { m } else { b })
}

/// Choose a mode. With `wanted_fps`, the highest-resolution mode that reaches
/// it (and `min_width`, if given). Without, the fastest mode at or above
/// `min_width`.
pub fn pick(
    board: Board,
    wanted_fps: Option<f32>,
    min_width: Option<u32>,
) -> Result<&'static SensorMode, String> {
    let list = modes(board);
    let wide = |m: &&SensorMode| min_width.is_none_or(|w| m.width >= w);
    let found = match wanted_fps {
        Some(f) => list.iter().filter(wide).find(|m| m.max_fps >= f),
        None => list
            .iter()
            .filter(wide)
            .fold(None, |b: Option<&SensorMode>, m| match b {
                Some(x) if x.max_fps >= m.max_fps => Some(x),
                _ => Some(m),
            }),
    };
    if let Some(m) = found {
        return Ok(m);
    }
    let best = fastest(list);
    let ask = match (wanted_fps, min_width) {
        (Some(f), Some(w)) => format!("{f} fps at least {w} px wide"),
        (Some(f), None) => format!("{f} fps"),
        (None, Some(w)) => format!("at least {w} px wide"),
        (None, None) => "that".to_string(),
    };
    Err(format!(
        "no sensor mode on the {} gives {}; the fastest available is {} at up to {} fps",
        board_name(board),
        ask,
        best.name,
        best.max_fps
    ))
}

/// Markdown table of the board's modes for the READMEs.
pub fn markdown_table(board: Board) -> String {
    let mut s = String::from(
        "| Mode | Size | Max fps | Binning | Line time (us) | Readout (ms) | Measured | Note |\n\
         |---|---|---|---|---|---|---|---|\n",
    );
    for m in modes(board) {
        s.push_str(&format!(
            "| {} | {}x{} | {} | {} | {} | {} | {} | {} |\n",
            m.name,
            m.width,
            m.height,
            m.max_fps,
            m.binning.label(),
            m.line_time_us,
            m.readout_ms,
            if m.measured { "yes" } else { "no" },
            m.note
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Board; 3] = [Board::LicheeRvNano, Board::PiZeroW, Board::PiZero2W];

    #[test]
    fn tables_sorted_and_nonempty() {
        for b in ALL {
            let t = modes(b);
            assert!(!t.is_empty());
            for w in t.windows(2) {
                assert!(w[0].width > w[1].width, "{b:?} not largest-first");
                assert!(w[0].max_fps < w[1].max_fps, "{b:?} fps not rising");
            }
        }
    }

    #[test]
    fn only_lichee_2304_is_measured() {
        for m in modes(Board::LicheeRvNano) {
            assert_eq!(m.measured, m.width == 2304);
        }
        assert!(modes(Board::PiZero2W).iter().all(|m| !m.measured));
    }

    #[test]
    fn pick_lichee() {
        let b = Board::LicheeRvNano;
        assert_eq!(pick(b, Some(30.0), None).unwrap().width, 2304);
        assert_eq!(pick(b, Some(56.0), None).unwrap().width, 2304);
        assert_eq!(pick(b, Some(60.0), None).unwrap().width, 1536);
        assert_eq!(pick(b, Some(120.0), None).unwrap().width, 1536);
        assert_eq!(pick(b, None, None).unwrap().width, 1536);
        assert_eq!(pick(b, None, Some(2000)).unwrap().width, 2304);
    }

    #[test]
    fn pick_pi() {
        for b in [Board::PiZeroW, Board::PiZero2W] {
            assert_eq!(pick(b, Some(10.0), None).unwrap().width, 4608);
            assert_eq!(pick(b, Some(30.0), None).unwrap().width, 2304);
            assert_eq!(pick(b, Some(60.0), None).unwrap().width, 1536);
            assert_eq!(pick(b, Some(120.0), None).unwrap().width, 1536);
            assert_eq!(pick(b, None, Some(4000)).unwrap().width, 4608);
        }
    }

    #[test]
    fn impossible_requests() {
        let e = pick(Board::LicheeRvNano, Some(240.0), None).unwrap_err();
        assert_eq!(
            e,
            "no sensor mode on the LicheeRV Nano gives 240 fps; the fastest available is 1536x864 crop+binned at up to 120 fps"
        );
        let e = pick(Board::PiZero2W, None, Some(5000)).unwrap_err();
        assert!(e.contains("at least 5000 px wide") && e.contains("Pi Zero 2 W"));
        let e = pick(Board::LicheeRvNano, Some(100.0), Some(2304)).unwrap_err();
        assert!(e.contains("100 fps at least 2304 px wide"));
    }

    #[test]
    fn markdown_rows() {
        for b in ALL {
            let t = markdown_table(b);
            let lines: Vec<_> = t.lines().collect();
            assert_eq!(lines.len(), modes(b).len() + 2);
            assert!(lines[0].starts_with("| Mode |"));
            assert!(lines[1].starts_with("|---"));
        }
    }

    #[test]
    fn fastest_tie_goes_to_the_larger_picture() {
        const T: &[SensorMode] = &[
            SensorMode {
                name: "big",
                width: 2000,
                height: 1000,
                max_fps: 30.0,
                binning: Binning::None,
                crop: None,
                line_time_us: 1.0,
                readout_ms: 1.0,
                measured: false,
                note: "",
            },
            SensorMode {
                name: "small",
                width: 1000,
                height: 500,
                max_fps: 30.0,
                binning: Binning::None,
                crop: None,
                line_time_us: 1.0,
                readout_ms: 1.0,
                measured: false,
                note: "",
            },
        ];
        assert_eq!(fastest(T).name, "big");
    }

    #[test]
    fn pick_returns_the_table_entry_itself() {
        let m = pick(Board::LicheeRvNano, Some(30.0), None).unwrap();
        assert!(std::ptr::eq(m, &modes(Board::LicheeRvNano)[0]));
        assert_eq!(m.name, "2304x1296 binned");
    }

    #[test]
    fn markdown_row_names_binning_and_measured() {
        let t = markdown_table(Board::LicheeRvNano);
        let lines: Vec<_> = t.lines().collect();
        assert!(
            lines[2].starts_with(
                "| 2304x1296 binned | 2304x1296 | 56 | 2x2 | 7.16 | 9.3 | yes | measured up to"
            ),
            "{}",
            lines[2]
        );
        let t = markdown_table(Board::PiZero2W);
        assert!(
            t.lines()
                .nth(2)
                .unwrap()
                .contains("| 14 | none | 27.5 | 71 | no |")
        );
    }
}
