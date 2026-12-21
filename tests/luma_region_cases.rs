//! Region luma extraction (`src/luma_region.rs`) on synthetic frames: the
//! AM62P region, edges, odd sizes, a known gradient and empty regions.

#[path = "../src/luma_region.rs"]
#[allow(dead_code)]
mod luma_region;

use luma_region::{Options, OutBuffer, Region, YPlane, extract};

const FW: u32 = 2304;
const FH: u32 = 1296;
const AM62P: [f32; 4] = [1080.0, 280.0, 1600.0, 790.0];

/// Horizontal ramp: value depends on x only (x / 10, max 230 at x = 2303).
fn ramp_x(w: u32, h: u32, stride: u32) -> Vec<u8> {
    let mut d = vec![0xEEu8; stride as usize * h as usize];
    for y in 0..h {
        for x in 0..w {
            d[(y * stride + x) as usize] = (x / 10) as u8;
        }
    }
    d
}

/// Vertical ramp: value depends on y only (y / 6, max 215 at y = 1295).
fn ramp_y(w: u32, h: u32) -> Vec<u8> {
    let mut d = vec![0u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            d[(y * w + x) as usize] = (y / 6) as u8;
        }
    }
    d
}

fn run(
    data: &[u8],
    w: u32,
    h: u32,
    stride: u32,
    region: Region,
    coord: (u32, u32),
) -> anyhow::Result<(u32, u32, Vec<u8>)> {
    let plane = YPlane::new(data, w, h, stride)?;
    let opts = Options::default();
    let mut buf = vec![0xAAu8; 320 * 240];
    let (ow, oh) = extract(
        &plane,
        region,
        coord,
        &opts,
        &mut OutBuffer {
            data: &mut buf,
            stride: 320,
        },
    )?;
    let mut px = Vec::new();
    for y in 0..oh as usize {
        px.extend_from_slice(&buf[y * 320..y * 320 + ow as usize]);
    }
    Ok((ow, oh, px))
}

#[test]
fn am62p_region_on_full_frame() {
    let d = ramp_x(FW, FH, FW);
    let (w, h, px) = run(&d, FW, FH, FW, Region::Rect(AM62P), (FW, FH)).unwrap();
    // 520x510 scaled to fit 320x240: height sets the scale -> 244x240.
    assert_eq!((w, h), (244, 240));
    assert_eq!(px.len(), 244 * 240);
    // Source ramp spans 108..160 over the region; the output follows it
    // monotonically and stays inside that range.
    for row in px.chunks(244) {
        assert!(row.windows(2).all(|p| p[0] <= p[1]));
        assert!(row[0] >= 107 && row[0] <= 110, "left {}", row[0]);
        assert!(row[243] >= 158 && row[243] <= 160, "right {}", row[243]);
    }
    // Rows identical for an x-only ramp.
    assert!(px.chunks(244).all(|r| r == &px[..244]));
}

#[test]
fn am62p_region_on_half_size_analysis_plane() {
    // Detection coordinates are for 2304x1296; the plane is 1152x648.
    let d = ramp_x(FW / 2, FH / 2, FW / 2);
    let (w, h, px) = run(&d, FW / 2, FH / 2, FW / 2, Region::Rect(AM62P), (FW, FH)).unwrap();
    assert_eq!((w, h), (244, 240)); // 260x255 source, scaled by ~0.94
    // x/10 on the half plane: source x 540..800 -> 54..80
    assert!(px[0] >= 53 && px[0] <= 56, "left {}", px[0]);
    assert!(px[243] >= 78 && px[243] <= 80, "right {}", px[243]);
}

#[test]
fn small_region_is_copied_one_to_one() {
    let d = ramp_x(FW, FH, FW);
    let (w, h, px) = run(
        &d,
        FW,
        FH,
        FW,
        Region::Rect([100.0, 50.0, 300.0, 150.0]),
        (FW, FH),
    )
    .unwrap();
    assert_eq!((w, h), (200, 100));
    for row in px.chunks(200) {
        for (i, v) in row.iter().enumerate() {
            assert_eq!(*v, ((100 + i as u32) / 10) as u8);
        }
    }
}

#[test]
fn stride_wider_than_width_is_skipped() {
    let d = ramp_x(640, 480, 704);
    let (w, h, px) = run(
        &d,
        640,
        480,
        704,
        Region::Rect([600.0, 0.0, 640.0, 10.0]),
        (640, 480),
    )
    .unwrap();
    assert_eq!((w, h), (40, 10));
    // Padding bytes (0xEE) must never leak in.
    assert!(px.iter().all(|&v| (60..=63).contains(&v)), "{px:?}");
}

#[test]
fn downscale_averages_a_checkerboard() {
    // 1-pixel checkerboard 0/200 over 640x480: any 2x2-or-larger box mean is 100.
    let (w, h) = (640u32, 480u32);
    let mut d = vec![0u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            d[(y * w + x) as usize] = if (x + y) % 2 == 0 { 200 } else { 0 };
        }
    }
    let (ow, oh, px) = run(&d, w, h, w, Region::Rect([0.0, 0.0, 640.0, 480.0]), (w, h)).unwrap();
    assert_eq!((ow, oh), (320, 240));
    assert!(px.iter().all(|&v| (99..=101).contains(&v)));
}

#[test]
fn downscale_of_vertical_ramp_keeps_values() {
    let d = ramp_y(FW, FH);
    let (w, h, px) = run(
        &d,
        FW,
        FH,
        FW,
        Region::Rect([0.0, 0.0, 2304.0, 1296.0]),
        (FW, FH),
    )
    .unwrap();
    assert_eq!((w, h), (320, 180));
    // Output row r covers source rows 7.2r..7.2(r+1): mean ~ (7.2r+3.6)/6.
    for r in [0usize, 45, 90, 179] {
        let want = (7.2 * r as f64 + 3.6) / 6.0;
        let got = px[r * 320] as f64;
        assert!((got - want).abs() <= 1.5, "row {r}: {got} vs {want}");
    }
    // Columns are constant for a y-only ramp.
    assert!(px.chunks(320).all(|row| row.iter().all(|&v| v == row[0])));
}

#[test]
fn flat_frame_stays_flat() {
    let d = vec![77u8; (FW * FH) as usize];
    let (_, _, px) = run(&d, FW, FH, FW, Region::Rect(AM62P), (FW, FH)).unwrap();
    assert!(px.iter().all(|&v| v == 77));
}

#[test]
fn region_crossing_edges_is_clamped() {
    let d = ramp_x(FW, FH, FW);
    // Hangs off the right/bottom: becomes [2204,1196,2304,1296] = 100x100.
    let (w, h, px) = run(
        &d,
        FW,
        FH,
        FW,
        Region::Rect([2204.0, 1196.0, 5000.0, 9000.0]),
        (FW, FH),
    )
    .unwrap();
    assert_eq!((w, h), (100, 100));
    assert_eq!(px[0], (2204 / 10) as u8);
    assert_eq!(px[99], (2303 / 10) as u8);
    // Negative origin clamps to 0.
    let (w, h, px) = run(
        &d,
        FW,
        FH,
        FW,
        Region::Rect([-50.0, -20.0, 40.0, 30.0]),
        (FW, FH),
    )
    .unwrap();
    assert_eq!((w, h), (40, 30));
    assert_eq!(px[0], 0);
    assert_eq!(px[39], 3);
}

#[test]
fn whole_frame_edges_touch_exactly() {
    let d = ramp_x(FW, FH, FW);
    let (w, h, _) = run(
        &d,
        FW,
        FH,
        FW,
        Region::Rect([0.0, 0.0, 2304.0, 1296.0]),
        (FW, FH),
    )
    .unwrap();
    assert_eq!((w, h), (320, 180));
}

#[test]
fn swapped_corners_are_normalised() {
    let d = ramp_x(FW, FH, FW);
    let a = run(&d, FW, FH, FW, Region::Rect(AM62P), (FW, FH)).unwrap();
    let b = run(
        &d,
        FW,
        FH,
        FW,
        Region::Rect([1600.0, 790.0, 1080.0, 280.0]),
        (FW, FH),
    )
    .unwrap();
    assert_eq!(a, b);
}

#[test]
fn odd_sizes() {
    let d = ramp_x(FW, FH, FW);
    let (w, h, px) = run(
        &d,
        FW,
        FH,
        FW,
        Region::Rect([11.0, 7.0, 18.0, 12.0]),
        (FW, FH),
    )
    .unwrap();
    assert_eq!((w, h), (7, 5));
    assert_eq!(px.len(), 35);
    // 1x1 region.
    let (w, h, px) = run(
        &d,
        FW,
        FH,
        FW,
        Region::Rect([50.0, 50.0, 51.0, 51.0]),
        (FW, FH),
    )
    .unwrap();
    assert_eq!((w, h, px[0]), (1, 1, 5));
    // Odd-sized plane with odd analysis size, e.g. 641x479.
    let d = ramp_x(641, 479, 641);
    let (w, h, _) = run(
        &d,
        641,
        479,
        641,
        Region::Rect([0.0, 0.0, 641.0, 479.0]),
        (641, 479),
    )
    .unwrap();
    assert_eq!((w, h), (320, 239));
}

#[test]
fn same_region_always_same_size() {
    let a = ramp_x(FW, FH, FW);
    let b = ramp_y(FW, FH);
    let ra = run(&a, FW, FH, FW, Region::Rect(AM62P), (FW, FH)).unwrap();
    let rb = run(&b, FW, FH, FW, Region::Rect(AM62P), (FW, FH)).unwrap();
    assert_eq!((ra.0, ra.1), (rb.0, rb.1));
}

#[test]
fn empty_or_outside_regions_are_errors() {
    let d = ramp_x(FW, FH, FW);
    let bad: [[f32; 4]; 7] = [
        [100.0, 100.0, 100.0, 200.0], // zero width
        [100.0, 100.0, 200.0, 100.0], // zero height
        [100.0, 100.0, 100.0, 100.0], // a point
        [100.2, 100.0, 100.4, 200.0], // rounds to zero width
        [2304.0, 0.0, 3000.0, 100.0], // entirely right of the frame
        [-100.0, -100.0, -1.0, -1.0], // entirely before the frame
        [f32::NAN, 0.0, 10.0, 10.0],  // not a number
    ];
    for r in bad {
        assert!(
            run(&d, FW, FH, FW, Region::Rect(r), (FW, FH)).is_err(),
            "{r:?} should be rejected"
        );
    }
    let inf = [0.0, 0.0, f32::INFINITY, 10.0];
    assert!(run(&d, FW, FH, FW, Region::Rect(inf), (FW, FH)).is_err());
}

#[test]
fn degenerate_quad_outside_frame_is_error() {
    let d = ramp_x(FW, FH, FW);
    let q = [
        (3000.0, 10.0),
        (3100.0, 10.0),
        (3100.0, 90.0),
        (3000.0, 90.0),
    ];
    assert!(run(&d, FW, FH, FW, Region::Quad(q), (FW, FH)).is_err());
}

#[test]
fn bad_plane_and_buffer_are_errors() {
    let d = vec![0u8; 100];
    assert!(YPlane::new(&d, 0, 10, 10).is_err());
    assert!(YPlane::new(&d, 10, 0, 10).is_err());
    assert!(YPlane::new(&d, 10, 10, 9).is_err()); // stride < width
    assert!(YPlane::new(&d, 20, 10, 20).is_err()); // short data
    let plane = YPlane::new(&d, 10, 10, 10).unwrap();
    let mut small = vec![0u8; 10];
    let r = extract(
        &plane,
        Region::Rect([0.0, 0.0, 10.0, 10.0]),
        (10, 10),
        &Options::default(),
        &mut OutBuffer {
            data: &mut small,
            stride: 320,
        },
    );
    assert!(r.is_err());
}

#[test]
fn nv12_frame_bottom_edge_never_reads_chroma() {
    // A full NV12 buffer: Y plane at a padded stride, then the interleaved
    // UV plane (half height) filled with 255 so any leak would show.
    let stride = 2368u32;
    let mut d = ramp_x(FW, FH, stride);
    d.resize(stride as usize * FH as usize * 3 / 2, 255);
    // Region touching the bottom-right corner of the frame.
    let (w, h, px) = run(
        &d,
        FW,
        FH,
        stride,
        Region::Rect([2000.0, 1000.0, 2304.0, 1296.0]),
        (FW, FH),
    )
    .unwrap();
    assert_eq!((w, h), (246, 240)); // 304x296 fitted to 240 rows
    assert!(
        px.iter().all(|&v| (200..=230).contains(&v)),
        "chroma leaked"
    );
    // AM62P region on the same NV12 buffer matches the plain luma plane.
    let plain = ramp_x(FW, FH, FW);
    let a = run(&d, FW, FH, stride, Region::Rect(AM62P), (FW, FH)).unwrap();
    let b = run(&plain, FW, FH, FW, Region::Rect(AM62P), (FW, FH)).unwrap();
    assert_eq!(a, b);
}

#[test]
fn zero_coordinate_frame_is_error() {
    let d = ramp_x(FW, FH, FW);
    assert!(run(&d, FW, FH, FW, Region::Rect(AM62P), (0, FH)).is_err());
    assert!(run(&d, FW, FH, FW, Region::Rect(AM62P), (FW, 0)).is_err());
}
