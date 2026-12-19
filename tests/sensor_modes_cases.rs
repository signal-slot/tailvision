// SPDX-License-Identifier: MIT
//! Cases for the per-board sensor mode table: every mode is physically
//! consistent, the tables are ordered, and `pick` chooses as documented.

#[path = "../src/sensor_modes.rs"]
mod sensor_modes;

use sensor_modes::{Binning, Board, modes, pick};

const ALL: [Board; 3] = [Board::LicheeRvNano, Board::PiZeroW, Board::PiZero2W];
const SENSOR_W: u32 = 4608;
const SENSOR_H: u32 = 2592;

#[test]
fn every_board_has_a_table() {
    for b in ALL {
        assert!(!modes(b).is_empty(), "{b:?} has no modes");
    }
    // The Pi boards share one table; LicheeRV has its own.
    assert_eq!(modes(Board::PiZeroW), modes(Board::PiZero2W));
    assert_ne!(modes(Board::LicheeRvNano), modes(Board::PiZeroW));
}

#[test]
fn fps_positive_and_interval_is_its_inverse() {
    for b in ALL {
        for m in modes(b) {
            assert!(m.max_fps.is_finite() && m.max_fps > 0.0, "{b:?} {}", m.name);
            let interval_ms = 1000.0 / m.max_fps;
            assert!((interval_ms * m.max_fps - 1000.0).abs() < 1e-3);
            assert!(interval_ms > 0.0);
        }
    }
}

#[test]
fn readout_fits_in_frame_interval() {
    // Full-frame exposure is at most the frame interval; the readout cannot
    // exceed it either or frames would overlap. The table rounds readout to
    // 0.1 ms, so allow that much.
    for b in ALL {
        for m in modes(b) {
            let interval_ms = 1000.0 / m.max_fps;
            assert!(m.readout_ms > 0.0 && m.line_time_us > 0.0, "{}", m.name);
            assert!(
                m.readout_ms <= interval_ms + 0.1,
                "{b:?} {}: readout {} ms > interval {interval_ms} ms",
                m.name,
                m.readout_ms
            );
        }
    }
}

#[test]
fn readout_matches_line_time_times_height() {
    for b in ALL {
        for m in modes(b) {
            let calc = m.line_time_us * m.height as f32 / 1000.0;
            assert!(
                (calc - m.readout_ms).abs() / m.readout_ms < 0.05,
                "{b:?} {}: line time x height = {calc} ms, table says {}",
                m.name,
                m.readout_ms
            );
        }
    }
}

#[test]
fn resolution_within_the_sensor() {
    for b in ALL {
        for m in modes(b) {
            assert!(m.width > 0 && m.height > 0);
            assert!(m.width <= SENSOR_W && m.height <= SENSOR_H, "{}", m.name);
            // 16:9 like the IMX708 modes.
            assert_eq!(m.width * 9, m.height * 16, "{b:?} {}", m.name);
            let (src_w, src_h) = match m.crop {
                Some((x, y, w, h)) => {
                    assert!(x + w <= SENSOR_W && y + h <= SENSOR_H, "{}", m.name);
                    (w, h)
                }
                None => (SENSOR_W, SENSOR_H),
            };
            let div = match m.binning {
                Binning::None => 1,
                Binning::Bin2x2 => 2,
            };
            assert_eq!(
                (m.width, m.height),
                (src_w / div, src_h / div),
                "{b:?} {}: size does not follow from crop and binning",
                m.name
            );
        }
    }
}

#[test]
fn faster_mode_is_never_larger() {
    for b in ALL {
        let t = modes(b);
        for a in t {
            for c in t {
                if c.max_fps > a.max_fps {
                    assert!(
                        c.width <= a.width && c.height <= a.height,
                        "{b:?}: {} is faster than {} but larger",
                        c.name,
                        a.name
                    );
                }
            }
        }
        for w in t.windows(2) {
            assert!(w[0].width > w[1].width && w[0].max_fps < w[1].max_fps);
        }
    }
}

#[test]
fn names_unique_and_notes_present() {
    for b in ALL {
        let t = modes(b);
        for (i, m) in t.iter().enumerate() {
            assert!(!m.note.is_empty());
            assert!(m.name.contains(&format!("{}x{}", m.width, m.height)));
            assert!(t[i + 1..].iter().all(|o| o.name != m.name));
            if !m.measured {
                assert!(
                    m.note.contains("not"),
                    "{}: unmeasured mode must say so",
                    m.name
                );
            }
        }
    }
}

#[test]
fn pick_chooses_largest_picture_that_meets_fps() {
    for b in ALL {
        for want in [1.0f32, 10.0, 14.0, 30.0, 56.0, 60.0, 100.0, 120.0] {
            let got = pick(b, Some(want), None).unwrap();
            assert!(got.max_fps >= want);
            // No larger mode also meets the request.
            for m in modes(b) {
                if m.width > got.width {
                    assert!(m.max_fps < want, "{b:?} {want}: {} also meets it", m.name);
                }
            }
        }
    }
}

#[test]
fn pick_at_exact_boundaries() {
    let pi = Board::PiZero2W;
    assert_eq!(pick(pi, Some(14.0), None).unwrap().width, 4608);
    assert_eq!(pick(pi, Some(14.01), None).unwrap().width, 2304);
    assert_eq!(pick(pi, Some(56.0), None).unwrap().width, 2304);
    assert_eq!(pick(pi, Some(56.01), None).unwrap().width, 1536);
    assert_eq!(
        pick(Board::LicheeRvNano, Some(1.0), None).unwrap().width,
        2304
    );
}

#[test]
fn pick_without_fps_is_the_fastest() {
    for b in ALL {
        let got = pick(b, None, None).unwrap();
        assert!(modes(b).iter().all(|m| m.max_fps <= got.max_fps));
        let wide = pick(b, None, Some(2304)).unwrap();
        assert!(wide.width >= 2304);
        assert!(
            modes(b)
                .iter()
                .filter(|m| m.width >= 2304)
                .all(|m| m.max_fps <= wide.max_fps)
        );
    }
}

#[test]
fn pick_refuses_with_a_plain_message_and_never_clamps() {
    for b in ALL {
        let e = pick(b, Some(500.0), None).unwrap_err();
        assert!(
            e.contains("500 fps") && e.contains("fastest available"),
            "{e}"
        );
        assert!(e.contains("120 fps"), "{e}");
        let e = pick(b, None, Some(9999)).unwrap_err();
        assert!(e.contains("9999 px wide"), "{e}");
    }
    // LicheeRV has no 4608 mode; the Pi does.
    assert!(pick(Board::LicheeRvNano, None, Some(4608)).is_err());
    assert_eq!(pick(Board::PiZeroW, None, Some(4608)).unwrap().width, 4608);
    // Width and fps that no single mode meets.
    assert!(pick(Board::PiZero2W, Some(30.0), Some(4608)).is_err());
}

#[test]
fn pick_non_positive_fps_does_not_panic() {
    // Documented behaviour is not stated; it must at least not panic and any
    // answer must be a real table entry.
    for f in [0.0f32, -5.0] {
        if let Ok(m) = pick(Board::LicheeRvNano, Some(f), None) {
            assert!(modes(Board::LicheeRvNano).contains(m));
        }
    }
}

#[test]
fn markdown_table_lists_every_mode() {
    for b in ALL {
        let t = sensor_modes::markdown_table(b);
        for m in modes(b) {
            assert!(t.contains(m.name), "{b:?} table lacks {}", m.name);
            assert!(t.contains(&format!("{}x{}", m.width, m.height)));
        }
        let cols = t.lines().next().unwrap().matches('|').count();
        assert!(
            t.lines().all(|l| l.matches('|').count() == cols),
            "ragged table:\n{t}"
        );
    }
}
