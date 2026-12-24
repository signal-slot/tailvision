//! Maps points the agent picks on a returned image back onto the device's
//! touch screen (digitizer coordinates 0..TOUCH_MAX on both axes).

use anyhow::{Result, bail};
use imageproc::geometric_transformations::Projection;

use crate::gadget::TOUCH_MAX;
use crate::screen::{Options, Quad};

/// Everything needed to interpret pixel coordinates of the last screenshot.
#[derive(Debug, Clone)]
pub struct ScreenGeometry {
    pub corners: Quad,
    pub frame_size: (u32, u32),
    /// Size of the rectified image as returned (after rotation).
    pub output_size: (u32, u32),
    pub rotation_degrees: i32,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
}

impl ScreenGeometry {
    pub fn new(
        corners: Quad,
        frame_size: (u32, u32),
        output_size: (u32, u32),
        opts: &Options,
    ) -> Self {
        Self {
            corners,
            frame_size,
            output_size,
            rotation_degrees: opts.rotation_degrees.rem_euclid(360),
            flip_horizontal: opts.flip_horizontal,
            flip_vertical: opts.flip_vertical,
        }
    }

    /// Normalised (0..1) screen position for a pixel of the returned screenshot.
    pub fn screenshot_to_screen(&self, x: f32, y: f32) -> Result<(f32, f32)> {
        let (ow, oh) = (self.output_size.0 as f32, self.output_size.1 as f32);
        if self.output_size.0 == 0 || self.output_size.1 == 0 {
            bail!("the screenshot is empty ({ow}x{oh})");
        }
        if !(0.0..=ow).contains(&x) || !(0.0..=oh).contains(&y) {
            bail!(
                "({x}, {y}) is outside the {}x{} screenshot",
                self.output_size.0,
                self.output_size.1
            );
        }
        // Undo the rotation applied last (imageops::rotate90 is clockwise).
        let (w0, h0) = match self.rotation_degrees {
            90 | 270 => (oh, ow),
            _ => (ow, oh),
        };
        let (mut px, mut py) = match self.rotation_degrees {
            90 => (y, h0 - x),
            180 => (w0 - x, h0 - y),
            270 => (w0 - y, x),
            _ => (x, y),
        };
        if self.flip_vertical {
            py = h0 - py;
        }
        if self.flip_horizontal {
            px = w0 - px;
        }
        Ok(((px / w0).clamp(0.0, 1.0), (py / h0).clamp(0.0, 1.0)))
    }

    /// Normalised screen position for a pixel of the raw camera frame.
    pub fn frame_to_screen(&self, x: f32, y: f32) -> Result<(f32, f32)> {
        let (fw, fh) = (self.frame_size.0 as f32, self.frame_size.1 as f32);
        if !(0.0..=fw).contains(&x) || !(0.0..=fh).contains(&y) {
            bail!(
                "({x}, {y}) is outside the {}x{} frame",
                self.frame_size.0,
                self.frame_size.1
            );
        }
        // A NaN or infinite corner makes the SVD in `from_control_points` loop forever.
        if !self
            .corners
            .0
            .iter()
            .all(|c| c.0.is_finite() && c.1.is_finite())
        {
            bail!("screen corners are not finite");
        }
        let unit = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let Some(p) = Projection::from_control_points(self.corners.0, unit) else {
            bail!("degenerate screen corners");
        };
        let (u, v) = p * (x, y);
        if !(-0.02..=1.02).contains(&u) || !(-0.02..=1.02).contains(&v) {
            bail!("({x}, {y}) is outside the detected screen");
        }
        Ok((u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)))
    }
}

/// Digitizer coordinates for a normalised position.
pub fn to_digitizer(u: f32, v: f32) -> (u16, u16) {
    let axis = |t: f32| (t.clamp(0.0, 1.0) * TOUCH_MAX as f32).round() as u16;
    (axis(u), axis(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geom(rot: i32, fh: bool, fv: bool) -> ScreenGeometry {
        let corners = Quad([
            (100.0, 100.0),
            (500.0, 100.0),
            (500.0, 300.0),
            (100.0, 300.0),
        ]);
        let opts = Options {
            rotation_degrees: rot,
            flip_horizontal: fh,
            flip_vertical: fv,
            ..Default::default()
        };
        let out = if rot % 180 == 0 {
            (400, 200)
        } else {
            (200, 400)
        };
        ScreenGeometry::new(corners, (640, 480), out, &opts)
    }

    #[test]
    fn screenshot_pixels_map_to_screen_fractions() {
        let g = geom(0, false, false);
        assert_eq!(g.screenshot_to_screen(0.0, 0.0).unwrap(), (0.0, 0.0));
        assert_eq!(g.screenshot_to_screen(400.0, 200.0).unwrap(), (1.0, 1.0));
        assert_eq!(g.screenshot_to_screen(100.0, 50.0).unwrap(), (0.25, 0.25));
        assert!(g.screenshot_to_screen(401.0, 0.0).is_err());

        // Rotated 90° clockwise: the screen's top-left ends up top-right.
        let g = geom(90, false, false);
        let (u, v) = g.screenshot_to_screen(200.0, 0.0).unwrap();
        assert!((u - 0.0).abs() < 1e-3 && (v - 0.0).abs() < 1e-3);
        let (u, v) = g.screenshot_to_screen(0.0, 0.0).unwrap();
        assert!((u - 0.0).abs() < 1e-3 && (v - 1.0).abs() < 1e-3);

        let g = geom(0, true, false);
        assert_eq!(g.screenshot_to_screen(0.0, 0.0).unwrap(), (1.0, 0.0));
        let g = geom(180, false, false);
        assert_eq!(g.screenshot_to_screen(0.0, 0.0).unwrap(), (1.0, 1.0));
    }

    #[test]
    fn frame_pixels_go_through_the_homography() {
        let g = geom(0, false, false);
        let (u, v) = g.frame_to_screen(300.0, 200.0).unwrap();
        assert!((u - 0.5).abs() < 1e-3 && (v - 0.5).abs() < 1e-3);
        assert!(g.frame_to_screen(50.0, 50.0).is_err());
        assert_eq!(to_digitizer(0.5, 1.0), (16384, 32767));
    }

    /// Each range check must reject when only ONE axis is out of range
    /// (`||`, not `&&`).
    #[test]
    fn one_axis_out_of_range_is_rejected() {
        let g = geom(0, false, false);
        // screenshot is 400x200
        assert!(g.screenshot_to_screen(401.0, 100.0).is_err());
        assert!(g.screenshot_to_screen(-1.0, 100.0).is_err());
        assert!(g.screenshot_to_screen(200.0, 201.0).is_err());
        assert!(g.screenshot_to_screen(200.0, -1.0).is_err());
        assert!(g.screenshot_to_screen(200.0, 100.0).is_ok());
        // frame is 640x480; (300, 200) is inside the screen quad
        assert!(g.frame_to_screen(641.0, 200.0).is_err());
        assert!(g.frame_to_screen(-1.0, 200.0).is_err());
        assert!(g.frame_to_screen(300.0, 481.0).is_err());
        assert!(g.frame_to_screen(300.0, -1.0).is_err());
        assert!(g.frame_to_screen(300.0, 200.0).is_ok());
        // Inside the frame but outside the detected screen on one axis only
        // (the screen quad spans x 100..500, y 100..300).
        assert!(g.frame_to_screen(50.0, 200.0).is_err());
        assert!(g.frame_to_screen(550.0, 200.0).is_err());
        assert!(g.frame_to_screen(300.0, 50.0).is_err());
        assert!(g.frame_to_screen(300.0, 350.0).is_err());
    }

    /// The frame bound must reject on its own when the screen quad itself
    /// extends past the frame edge (otherwise the later screen check hides it).
    #[test]
    fn frame_bound_rejects_one_axis_even_when_the_screen_extends_past_it() {
        let corners = Quad([
            (100.0, -50.0),
            (700.0, -50.0),
            (700.0, 500.0),
            (100.0, 500.0),
        ]);
        let g = ScreenGeometry::new(corners, (640, 480), (600, 550), &Options::default());
        assert!(g.frame_to_screen(300.0, 200.0).is_ok());
        assert!(g.frame_to_screen(650.0, 200.0).is_err());
        assert!(g.frame_to_screen(300.0, 490.0).is_err());
        assert!(g.frame_to_screen(300.0, -10.0).is_err());
        assert!(g.frame_to_screen(-1.0, 200.0).is_err());
    }

    /// One non-finite coordinate in one corner is enough to refuse (`&&`, not
    /// `||`, inside the all-finite check): the SVD would otherwise loop.
    #[test]
    fn a_single_non_finite_corner_coordinate_is_rejected() {
        for bad in [
            (f32::NAN, 100.0),
            (100.0, f32::NAN),
            (f32::INFINITY, 100.0),
            (100.0, f32::NEG_INFINITY),
        ] {
            // Run on a thread with a deadline: if the guard is defeated the SVD
            // never returns, and that must fail the test, not hang it.
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let corners = Quad([bad, (500.0, 100.0), (500.0, 300.0), (100.0, 300.0)]);
                let g = ScreenGeometry::new(corners, (640, 480), (400, 200), &Options::default());
                let _ = tx.send(g.frame_to_screen(300.0, 200.0).map_err(|e| e.to_string()));
            });
            let res = rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap_or_else(|_| panic!("{bad:?}: frame_to_screen hung"));
            let err = res.unwrap_err();
            assert!(err.contains("not finite"), "{bad:?}: {err}");
        }
    }

    fn near(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn screenshot_mapping_inverts_every_rotation_and_flip() {
        for rot in [0, 90, 180, 270] {
            for (fh, fv) in [(false, false), (true, false), (false, true), (true, true)] {
                let g = geom(rot, fh, fv);
                // Unrotated, unflipped image size is 400x200.
                let (w0, h0) = (400.0f32, 200.0f32);
                for (sx, sy) in [
                    (0.0, 0.0),
                    (w0, 0.0),
                    (w0, h0),
                    (0.0, h0),
                    (w0 / 2.0, h0 / 2.0),
                ] {
                    let (mut x, mut y) = (sx, sy);
                    if fh {
                        x = w0 - x;
                    }
                    if fv {
                        y = h0 - y;
                    }
                    let (ox, oy) = match rot {
                        90 => (h0 - y, x),
                        180 => (w0 - x, h0 - y),
                        270 => (y, w0 - x),
                        _ => (x, y),
                    };
                    let got = g.screenshot_to_screen(ox, oy).unwrap();
                    assert!(
                        near(got, (sx / w0, sy / h0)),
                        "rot {rot} fh {fh} fv {fv}: ({ox},{oy}) -> {got:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn negative_rotation_is_normalised() {
        let g = geom(0, false, false);
        let opts = Options {
            rotation_degrees: -90,
            ..Default::default()
        };
        let n = ScreenGeometry::new(g.corners, (640, 480), (200, 400), &opts);
        assert_eq!(n.rotation_degrees, 270);
    }

    #[test]
    fn frame_corners_map_in_order_for_skewed_quad() {
        let q = Quad([
            (120.0, 80.0),
            (520.0, 120.0),
            (480.0, 380.0),
            (150.0, 330.0),
        ]);
        let mut g = geom(0, false, false);
        g.corners = q;
        for (i, want) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
            .into_iter()
            .enumerate()
        {
            let got = g.frame_to_screen(q.0[i].0, q.0[i].1).unwrap();
            assert!(near(got, want), "corner {i}: {got:?}");
        }
    }

    #[test]
    fn frame_mapping_handles_trapezoid_and_rotated_quads() {
        // Symmetric trapezoid: the diagonal intersection is the quad centre
        // under the homography (not the pixel average of the corners).
        let mut g = geom(0, false, false);
        g.corners = Quad([
            (200.0, 100.0),
            (400.0, 100.0),
            (500.0, 300.0),
            (100.0, 300.0),
        ]);
        let (u, v) = g.frame_to_screen(300.0, 200.0).unwrap();
        assert!((u - 0.5).abs() < 1e-3);
        assert!(v > 0.0 && v < 1.0);
        // Midpoint of the top edge.
        assert!(near(g.frame_to_screen(300.0, 100.0).unwrap(), (0.5, 0.0)));

        // Quad rotated 90 degrees: TL is the camera's top-right.
        g.corners = Quad([
            (500.0, 100.0),
            (500.0, 300.0),
            (100.0, 300.0),
            (100.0, 100.0),
        ]);
        assert!(near(g.frame_to_screen(500.0, 100.0).unwrap(), (0.0, 0.0)));
        assert!(near(g.frame_to_screen(500.0, 300.0).unwrap(), (1.0, 0.0)));
        assert!(near(g.frame_to_screen(100.0, 300.0).unwrap(), (1.0, 1.0)));
        assert!(near(g.frame_to_screen(100.0, 100.0).unwrap(), (0.0, 1.0)));
        assert!(near(g.frame_to_screen(300.0, 200.0).unwrap(), (0.5, 0.5)));
    }

    #[test]
    fn frame_degenerate_quad_is_an_error() {
        let mut g = geom(0, false, false);
        g.corners = Quad([(100.0, 100.0); 4]);
        assert!(g.frame_to_screen(100.0, 100.0).is_err());
    }

    #[test]
    fn out_of_range_and_non_finite_points_are_rejected() {
        let g = geom(0, false, false);
        for (x, y) in [
            (-0.1, 0.0),
            (0.0, -0.1),
            (400.1, 0.0),
            (0.0, 200.1),
            (f32::NAN, 0.0),
            (0.0, f32::NAN),
            (f32::INFINITY, 0.0),
            (0.0, f32::NEG_INFINITY),
        ] {
            assert!(g.screenshot_to_screen(x, y).is_err(), "({x},{y})");
        }
        for (x, y) in [
            (-1.0, 200.0),
            (641.0, 200.0),
            (300.0, 481.0),
            (50.0, 50.0),
            (f32::NAN, 200.0),
            (300.0, f32::NAN),
            (f32::INFINITY, 200.0),
            (300.0, f32::NEG_INFINITY),
        ] {
            assert!(g.frame_to_screen(x, y).is_err(), "({x},{y})");
        }
        // Inside the frame, slightly outside the quad (within 2%) is clamped.
        let (u, _) = g.frame_to_screen(98.0, 200.0).unwrap();
        assert_eq!(u, 0.0);
    }

    #[test]
    fn empty_screenshot_is_an_error_not_nan() {
        let mut g = geom(0, false, false);
        g.output_size = (0, 0);
        assert!(g.screenshot_to_screen(0.0, 0.0).is_err());
        g.output_size = (400, 0);
        assert!(g.screenshot_to_screen(0.0, 0.0).is_err());
    }

    #[test]
    fn digitizer_clamps_and_hits_extremes() {
        let max = TOUCH_MAX;
        assert_eq!(to_digitizer(0.0, 0.0), (0, 0));
        assert_eq!(to_digitizer(1.0, 1.0), (max, max));
        assert_eq!(to_digitizer(-0.5, -100.0), (0, 0));
        assert_eq!(to_digitizer(1.5, 2.0), (max, max));
        assert_eq!(to_digitizer(1e9, f32::INFINITY), (max, max));
        assert_eq!(to_digitizer(f32::NEG_INFINITY, -1e9), (0, 0));
        assert_eq!(to_digitizer(f32::NAN, f32::NAN), (0, 0));
        assert_eq!(to_digitizer(0.5, 0.0), (16384, 0));
    }

    #[test]
    fn digitizer_is_monotonic_and_spans_the_range_for_every_screen_size() {
        let max = TOUCH_MAX;
        for n in [1u32, 2, 240, 320, 480, 1080, 1920, 4096, 32768, 65535] {
            // First pixel at 0, last pixel at 1 (n = 1 has a single pixel at 0).
            let frac = |p: u32| {
                if n == 1 {
                    0.0
                } else {
                    p as f32 / (n - 1) as f32
                }
            };
            let step = (n / 5000).max(1) as usize;
            let mut pixels: Vec<u32> = (0..n).step_by(step).collect();
            pixels.push(n - 1);
            let mut prev = (0u16, 0u16);
            for (i, &p) in pixels.iter().enumerate() {
                let (x, y) = to_digitizer(frac(p), frac(n - 1 - p));
                assert!(x <= max && y <= max, "size {n} pixel {p}: ({x}, {y})");
                if i > 0 {
                    assert!(x >= prev.0, "size {n} pixel {p}: x {x} < {}", prev.0);
                    assert!(
                        y <= prev.1,
                        "size {n} pixel {p}: reversed y {y} > {}",
                        prev.1
                    );
                }
                prev = (x, y);
            }
            assert_eq!(to_digitizer(frac(0), frac(0)), (0, 0), "size {n}");
            let (x, y) = to_digitizer(frac(n - 1), frac(n - 1));
            if n > 1 {
                assert_eq!((x, y), (max, max), "size {n}");
            }
            // One pixel past either edge clamps to the extremes.
            let past = n as f32 / (n.max(2) - 1) as f32;
            assert_eq!(to_digitizer(past, past), (max, max), "size {n}");
            assert_eq!(to_digitizer(-past, -past), (0, 0), "size {n}");
            // The screenshot convention (pixel / size, size included) reaches both ends.
            assert_eq!(to_digitizer(n as f32 / n as f32, 0.0), (max, 0), "size {n}");
        }
    }

    #[test]
    fn digitizer_is_monotonic_on_a_dense_float_sweep() {
        let max = TOUCH_MAX;
        let mut prev = 0u16;
        for i in 0..=200_000u32 {
            let t = -0.01 + i as f32 * (1.02 / 200_000.0);
            let (x, y) = to_digitizer(t, t);
            assert_eq!(x, y);
            assert!(x <= max && x >= prev, "t {t}: {x} after {prev}");
            prev = x;
        }
        assert_eq!(prev, max);
        let below_one = f32::from_bits(1.0f32.to_bits() - 1);
        assert_eq!(to_digitizer(below_one, below_one), (max, max));
        assert_eq!(to_digitizer(f32::MIN_POSITIVE, f32::MIN_POSITIVE), (0, 0));
        assert_eq!(to_digitizer(f32::MAX, f32::MIN), (max, 0));
    }

    #[test]
    fn digitizer_range_matches_gadget_touch_max() {
        let max = crate::gadget::TOUCH_MAX;
        assert_eq!(to_digitizer(0.0, 0.0), (0, 0));
        assert_eq!(to_digitizer(1.0, 1.0), (max, max));
        for i in 0..=200 {
            let u = -0.5 + i as f32 * 0.0075;
            for j in 0..=200 {
                let v = -0.5 + j as f32 * 0.0075;
                let (x, y) = to_digitizer(u, v);
                assert!(x <= max && y <= max, "({u}, {v}) -> ({x}, {y})");
            }
        }
    }
}
