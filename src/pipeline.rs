//! Capture → decode → find the LCD → rectify → JPEG, with an optional cache
//! of the last detected corners for rigs where the camera does not move.

use std::sync::Mutex;

use anyhow::{Context, Result, bail};

use crate::capture::{self, ShotRequest};
use crate::lens::Lens;
use crate::screen::{self, Options, Quad, Source};
use crate::touch::ScreenGeometry;

#[derive(Debug, Clone, Default)]
pub struct ScreenRequest {
    pub shot: ShotRequest,
    pub options: Options,
    /// Explicit corners in frame pixels; skips detection.
    pub manual_corners: Option<[(f32, f32); 4]>,
    /// Use the previously detected corners (same frame size) instead of detecting again.
    pub reuse_detection: bool,
    /// JPEG quality of the rectified output.
    pub jpeg_quality: u8,
    /// The camera's lens, when its distortion needs undoing.
    pub lens: Option<crate::lens::Profile>,
    /// Which of several screens in view (1 = leftmost); None takes the
    /// single most screen-like one.
    pub screen: Option<usize>,
    /// A rough box [x0, y0, x1, y1] around the wanted screen, in frame
    /// pixels (corrected with a lens); the screen is detected inside it.
    pub region: Option<[f32; 4]>,
}

#[derive(Clone)]
pub struct ScreenShot {
    pub jpeg: Vec<u8>,
    pub corners: Quad,
    pub source: Source,
    pub frame_size: (u32, u32),
    pub output_size: (u32, u32),
    pub fourcc: String,
    /// The lens distortion that was undone, if any.
    pub lens: Option<&'static str>,
    /// The screen taken, and how many were found, when it was picked by number.
    pub screen: Option<(usize, usize)>,
    /// How many screens capture_debug found (it numbers them all).
    pub screens_found: Option<usize>,
    /// Corners of every screen capture_debug found, in the numbering it
    /// draws (left to right); None for take_screenshot.
    pub all_screens: Option<Vec<Quad>>,
}

/// Last detected corners together with the frame size they belong to, and
/// the geometry of the last screenshot handed out (for touch coordinates).
#[derive(Default)]
pub struct CornerCache(
    Mutex<Option<(Quad, (u32, u32))>>,
    Mutex<Option<ScreenGeometry>>,
);

impl CornerCache {
    pub fn get(&self, frame_size: (u32, u32)) -> Option<Quad> {
        self.0
            .lock()
            .unwrap()
            .filter(|(_, s)| *s == frame_size)
            .map(|(q, _)| q)
    }
    /// The cached corners with the frame size they belong to, whatever it is.
    pub fn last(&self) -> Option<(Quad, (u32, u32))> {
        *self.0.lock().unwrap()
    }
    pub fn set(&self, q: Quad, frame_size: (u32, u32)) {
        *self.0.lock().unwrap() = Some((q, frame_size));
    }
    pub fn clear(&self) {
        *self.0.lock().unwrap() = None;
        *self.1.lock().unwrap() = None;
    }
    pub fn geometry(&self) -> Option<ScreenGeometry> {
        self.1.lock().unwrap().clone()
    }
    fn set_geometry(&self, g: ScreenGeometry) {
        *self.1.lock().unwrap() = Some(g);
    }
}

/// The screen asked for by number out of all those found.
fn pick(all: &[Quad], n: usize) -> Result<Quad> {
    match n.checked_sub(1).and_then(|i| all.get(i)) {
        Some(q) => Ok(*q),
        None => bail!(
            "screen {n} not found: {} screen(s) in view, numbered 1..{} from the left (see capture_debug)",
            all.len(),
            all.len()
        ),
    }
}

/// The corners, how they were found, and (number, count) when picked by number.
type Resolved = (Quad, Source, Option<(usize, usize)>);

/// The corners to use, how they were found, and the screen number and
/// count when picked by number. `all` is every screen found, when the caller
/// already has them.
fn resolve_corners(
    frame: &image::RgbImage,
    req: &ScreenRequest,
    lens: Option<&Lens>,
    cache: &CornerCache,
    all: Option<&[Quad]>,
) -> Result<Resolved> {
    let size = frame.dimensions();
    let (q, source, picked) = detect_corners(frame, req, lens, cache, all)?;
    if source == Source::Auto {
        // Detection can extrapolate a corner past the frame; check it before
        // it is cached or warped.
        let q = fit_to_frame(q, size, lens)?;
        cache.set(q, size);
        return Ok((q, source, picked));
    }
    Ok((q, source, picked))
}

/// How far (fraction of the frame size) a detected corner may lie outside
/// the camera image and still be clamped onto its edge.
const OUT_OF_FRAME_TOLERANCE: f32 = 0.02;

/// Checks a detected quad against the frame, in camera pixels (a corrected
/// corner outside the frame can still be inside the image). A corner within
/// the tolerance is clamped onto the frame edge; one further out is rejected,
/// since the warp would fill that part with black.
fn fit_to_frame(q: Quad, size: (u32, u32), lens: Option<&Lens>) -> Result<Quad> {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let names = ["TL", "TR", "BR", "BL"];
    let mut out = q;
    for (i, p) in q.0.iter().enumerate() {
        let c = lens.map_or(*p, |l| l.distort(*p));
        let (tx, ty) = (w * OUT_OF_FRAME_TOLERANCE, h * OUT_OF_FRAME_TOLERANCE);
        if !(c.0.is_finite() && c.1.is_finite())
            || c.0 < -tx
            || c.1 < -ty
            || c.0 > w + tx
            || c.1 > h + ty
        {
            bail!(
                "detected screen corner {} = ({:.0},{:.0}) lies outside the {}x{} frame; \
                 the screen is cut off by the frame edge. Use a larger region, aim the camera \
                 so the whole screen is in view, or pass manual_corners",
                names[i],
                c.0,
                c.1,
                size.0,
                size.1
            );
        }
        let cc = (c.0.clamp(0.0, w), c.1.clamp(0.0, h));
        if cc != c {
            out.0[i] = lens.map_or(cc, |l| l.undistort(cc));
        }
    }
    Ok(out)
}

fn detect_corners(
    frame: &image::RgbImage,
    req: &ScreenRequest,
    lens: Option<&Lens>,
    cache: &CornerCache,
    all: Option<&[Quad]>,
) -> Result<Resolved> {
    let size = frame.dimensions();
    if let Some(pts) = req.manual_corners {
        let (w, h) = (size.0 as f32, size.1 as f32);
        if pts
            .iter()
            .any(|p| p.0 < 0.0 || p.1 < 0.0 || p.0 > w || p.1 > h)
        {
            bail!(
                "manual_corners must lie inside the {}x{} frame",
                size.0,
                size.1
            );
        }
        let q = Quad::ordered(pts);
        cache.set(q, size);
        return Ok((q, Source::Manual, None));
    }
    if req.reuse_detection
        && let Some(q) = cache.get(size)
    {
        return Ok((q, Source::Cached, None));
    }
    if let Some(r) = req.region {
        let q = screen::detect_in(frame, r, lens)?;
        return Ok((q, Source::Auto, None));
    }
    if let Some(n) = req.screen {
        let found;
        let all = match all {
            Some(a) => a,
            None => {
                found = screen::detect_all(frame, req.options.min_area_ratio, lens)?;
                &found
            }
        };
        let q = pick(all, n)?;
        return Ok((q, Source::Auto, Some((n, all.len()))));
    }
    let q = screen::detect(frame, req.options.min_area_ratio, lens)?;
    Ok((q, Source::Auto, None))
}

/// The lens mapping for this frame: its size, and the part of the sensor it shows.
fn frame_lens(req: &ScreenRequest, shot: &capture::Shot, frame: &image::RgbImage) -> Option<Lens> {
    req.lens
        .map(|p| p.at(frame.width(), frame.height(), shot.crop))
}

/// Where the screen is, for a caller that needs its corners but no picture
/// of it (a recording).
pub struct Located {
    /// Corners in frame pixels, lens-corrected when `lens` is set.
    pub corners: Quad,
    pub source: Source,
    /// The still frame the corners belong to.
    pub frame_size: (u32, u32),
    /// The lens mapping of that frame, when its distortion is undone.
    pub lens: Option<Lens>,
}

/// Blocking: finds the screen with the same options as take_screenshot.
/// With `reuse_detection` and cached corners (and no `manual_corners`) it
/// takes no still; otherwise it takes one and detects (or checks the manual
/// corners) on it.
pub fn locate(req: &ScreenRequest, cache: &CornerCache) -> Result<Located> {
    if req.reuse_detection
        && req.manual_corners.is_none()
        && let Some((corners, frame_size)) = cache.last()
    {
        // No still, so no sensor crop is known: the frame is taken to show
        // the whole sensor, as for a full-size still.
        let lens = req.lens.map(|p| p.at(frame_size.0, frame_size.1, None));
        return Ok(Located {
            corners,
            source: Source::Cached,
            frame_size,
            lens,
        });
    }
    let shot = capture::take_shot(&req.shot)?;
    let frame = screen::decode_jpeg(&shot.jpeg).context("decode camera frame")?;
    let lens = frame_lens(req, &shot, &frame);
    let (corners, source, _) = resolve_corners(&frame, req, lens.as_ref(), cache, None)?;
    Ok(Located {
        corners,
        source,
        frame_size: frame.dimensions(),
        lens,
    })
}

/// Blocking: grabs a frame and returns the rectified screen.
pub fn take_screen(req: &ScreenRequest, cache: &CornerCache) -> Result<ScreenShot> {
    let t0 = std::time::Instant::now();
    let shot = capture::take_shot(&req.shot)?;
    screen_from_shot(req, cache, shot, t0)
}

/// `take_screen` after the capture: `shot` is the camera's still, taken
/// since `t0`.
pub(crate) fn screen_from_shot(
    req: &ScreenRequest,
    cache: &CornerCache,
    shot: capture::Shot,
    t0: std::time::Instant,
) -> Result<ScreenShot> {
    let t_capture = t0.elapsed();
    let frame = screen::decode_jpeg(&shot.jpeg).context("decode camera frame")?;
    let t_decode = t0.elapsed() - t_capture;
    let lens = frame_lens(req, &shot, &frame);
    let (corners, source, picked) = resolve_corners(&frame, req, lens.as_ref(), cache, None)?;
    let t_detect = t0.elapsed() - t_capture - t_decode;
    let out = screen::rectify(&frame, corners, &req.options, lens.as_ref());
    cache.set_geometry(ScreenGeometry::new(
        corners,
        frame.dimensions(),
        out.dimensions(),
        &req.options,
    ));
    let jpeg = screen::encode_jpeg(&out, req.jpeg_quality)?;
    // On a Zero W every stage is seconds, not milliseconds; keep the numbers visible.
    tracing::info!(
        capture_ms = t_capture.as_millis() as u64,
        decode_ms = t_decode.as_millis() as u64,
        detect_ms = t_detect.as_millis() as u64,
        warp_encode_ms = (t0.elapsed() - t_capture - t_decode - t_detect).as_millis() as u64,
        ?source,
        "screenshot"
    );
    Ok(ScreenShot {
        jpeg,
        corners,
        source,
        frame_size: frame.dimensions(),
        output_size: out.dimensions(),
        fourcc: shot.fourcc.to_string(),
        lens: req.lens.map(|l| l.name),
        screen: picked,
        screens_found: None,
        all_screens: None,
    })
}

/// Blocking: grabs a frame and returns it with every screen found drawn on
/// and numbered, and the corners take_screenshot would use on top.
pub fn take_debug(req: &ScreenRequest, cache: &CornerCache) -> Result<ScreenShot> {
    let shot = capture::take_shot(&req.shot)?;
    debug_from_shot(req, cache, shot)
}

/// `take_debug` after the capture: `shot` is the camera's still.
pub(crate) fn debug_from_shot(
    req: &ScreenRequest,
    cache: &CornerCache,
    shot: capture::Shot,
) -> Result<ScreenShot> {
    let frame = screen::decode_jpeg(&shot.jpeg).context("decode camera frame")?;
    let lens = frame_lens(req, &shot, &frame);
    let all =
        screen::detect_all(&frame, req.options.min_area_ratio, lens.as_ref()).unwrap_or_default();
    let (corners, source, picked) = resolve_corners(&frame, req, lens.as_ref(), cache, Some(&all))?;
    // Corners live in the corrected frame, so that is the one to draw on.
    let frame = match &lens {
        // The camera's frame goes before the annotation and the encoder need their room.
        Some(l) => {
            let corrected = l.undistort_image(&frame);
            drop(frame);
            corrected
        }
        None => frame,
    };
    let frame_size = frame.dimensions();
    let out = screen::annotate_owned(frame, &corners, source, &all);
    Ok(ScreenShot {
        jpeg: screen::encode_jpeg(&out, req.jpeg_quality)?,
        corners,
        source,
        frame_size,
        output_size: out.dimensions(),
        fourcc: shot.fourcc.to_string(),
        lens: req.lens.map(|l| l.name),
        screen: picked,
        screens_found: Some(all.len()),
        all_screens: Some(all),
    })
}

pub fn describe(s: &ScreenShot) -> String {
    let c = s.corners.0;
    let fill = s.corners.area() / (s.frame_size.0 as f32 * s.frame_size.1 as f32).max(1.0);
    let hint = if fill < 0.15 {
        " (the screen is small in the frame: move the camera closer or zoom)"
    } else if fill > 0.85 {
        " (the screen nearly fills the frame: make sure no edge is cut off)"
    } else {
        ""
    };
    format!(
        "screen {}x{} from a {}x{} {} frame{}; corners ({:?}) TL=({:.1},{:.1}) TR=({:.1},{:.1}) BR=({:.1},{:.1}) BL=({:.1},{:.1}); fills {:.0}% of the frame{}; {} bytes JPEG",
        s.output_size.0,
        s.output_size.1,
        s.frame_size.0,
        s.frame_size.1,
        s.fourcc,
        s.lens
            .map(|l| format!(" corrected for the {l} lens"))
            .unwrap_or_default(),
        s.source,
        c[0].0,
        c[0].1,
        c[1].0,
        c[1].1,
        c[2].0,
        c[2].1,
        c[3].0,
        c[3].1,
        fill * 100.0,
        hint,
        s.jpeg.len()
    ) + &match (s.screen, s.screens_found) {
        (Some((n, k)), _) => format!("; screen {n} of {k} in view (numbered from the left)"),
        (None, Some(k)) if k > 1 => format!(
            "; {k} screens in view, outlined in yellow and numbered from the left: pass screen=N to take_screenshot for one of them"
        ),
        _ => String::new(),
    } + &s
        .all_screens
        .iter()
        .flatten()
        .enumerate()
        .map(|(i, q)| {
            let c = q.0;
            format!(
                "; screen {}: TL=({:.1},{:.1}) TR=({:.1},{:.1}) BR=({:.1},{:.1}) BL=({:.1},{:.1})",
                i + 1,
                c[0].0,
                c[0].1,
                c[1].0,
                c[1].1,
                c[2].0,
                c[2].1,
                c[3].0,
                c[3].1
            )
        })
        .collect::<String>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(x0: f32, y0: f32, x1: f32, y1: f32) -> Quad {
        Quad([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    }

    fn three() -> Vec<Quad> {
        vec![
            quad(0.0, 0.0, 10.0, 10.0),
            quad(20.0, 0.0, 30.0, 10.0),
            quad(40.0, 0.0, 50.0, 10.0),
        ]
    }

    fn geometry(frame: (u32, u32)) -> ScreenGeometry {
        ScreenGeometry::new(
            quad(0.0, 0.0, 10.0, 10.0),
            frame,
            (10, 10),
            &Options::default(),
        )
    }

    #[test]
    fn pick_is_one_based() {
        let all = three();
        assert_eq!(pick(&all, 1).unwrap(), all[0]);
        assert_eq!(pick(&all, 2).unwrap(), all[1]);
        assert_eq!(pick(&all, 3).unwrap(), all[2]);
    }

    #[test]
    fn pick_rejects_zero_and_past_the_end() {
        let all = three();
        assert!(pick(&all, 0).is_err());
        let e = pick(&all, 4).unwrap_err().to_string();
        assert!(
            e.contains("screen 4 not found") && e.contains("3 screen(s)"),
            "{e}"
        );
        assert!(pick(&all, usize::MAX).is_err());
    }

    #[test]
    fn pick_from_empty_list_errors() {
        assert!(pick(&[], 1).is_err());
        assert!(pick(&[], 0).is_err());
    }

    #[test]
    fn cache_get_before_set_is_none() {
        let c = CornerCache::default();
        assert!(c.get((640, 480)).is_none());
        assert!(c.geometry().is_none());
    }

    #[test]
    fn cache_is_keyed_by_frame_size() {
        let c = CornerCache::default();
        let q = quad(1.0, 2.0, 30.0, 40.0);
        c.set(q, (640, 480));
        assert_eq!(c.get((640, 480)), Some(q));
        assert!(c.get((480, 640)).is_none());
        assert!(c.get((1280, 720)).is_none());
        // A new frame size replaces the old entry; the old size is not served.
        let q2 = quad(5.0, 5.0, 60.0, 70.0);
        c.set(q2, (1280, 720));
        assert!(c.get((640, 480)).is_none());
        assert_eq!(c.get((1280, 720)), Some(q2));
    }

    #[test]
    fn cache_clear_empties_quad_and_geometry() {
        let c = CornerCache::default();
        c.set(quad(1.0, 1.0, 9.0, 9.0), (64, 48));
        c.set_geometry(geometry((64, 48)));
        assert!(c.geometry().is_some());
        c.clear();
        assert!(c.get((64, 48)).is_none());
        assert!(c.geometry().is_none());
    }

    #[test]
    fn cache_geometry_roundtrip() {
        let c = CornerCache::default();
        c.set_geometry(geometry((64, 48)));
        let g = c.geometry().unwrap();
        assert_eq!(g.frame_size, (64, 48));
        assert_eq!(g.output_size, (10, 10));
    }

    #[test]
    fn manual_corners_skip_detection_and_fill_cache() {
        let frame = image::RgbImage::new(100, 80);
        let c = CornerCache::default();
        let req = ScreenRequest {
            manual_corners: Some([(10.0, 10.0), (90.0, 10.0), (90.0, 70.0), (10.0, 70.0)]),
            ..Default::default()
        };
        let (q, src, picked) = resolve_corners(&frame, &req, None, &c, None).unwrap();
        assert_eq!(src, Source::Manual);
        assert!(picked.is_none());
        assert_eq!(c.get((100, 80)), Some(q));
    }

    fn numbered(q: Quad, lens: Option<&Lens>, c: &CornerCache) -> Result<Resolved> {
        let frame = image::RgbImage::new(4608, 2592);
        let req = ScreenRequest {
            screen: Some(1),
            ..Default::default()
        };
        resolve_corners(&frame, &req, lens, c, Some(&[q]))
    }

    #[test]
    fn out_of_frame_corner_is_rejected_and_not_cached() {
        // The AM62P case: BR = (3764,2836) on a 4608x2592 frame.
        let q = Quad([
            (1598., 1044.),
            (3960., 1109.),
            (3764., 2836.),
            (1437., 2204.),
        ]);
        let c = CornerCache::default();
        let e = numbered(q, None, &c).unwrap_err().to_string();
        assert!(
            e.contains("BR") && e.contains("3764,2836") && e.contains("4608x2592"),
            "{e}"
        );
        assert!(c.get((4608, 2592)).is_none());
    }

    #[test]
    fn out_of_frame_corner_within_tolerance_is_clamped() {
        let q = Quad([(100., 100.), (4000., 100.), (4000., 2600.), (100., 2620.)]);
        let c = CornerCache::default();
        let (r, _, _) = numbered(q, None, &c).unwrap();
        assert_eq!(r.0[2], (4000., 2592.));
        assert_eq!(r.0[3], (100., 2592.));
        assert_eq!(r.0[0], q.0[0]);
        assert_eq!(c.get((4608, 2592)), Some(r));
    }

    #[test]
    fn out_of_frame_check_uses_camera_pixels_with_a_lens() {
        let lens = crate::lens::for_model("imx708_wide").map(|p| p.at(4608, 2592, None));
        // Far outside either way: rejected.
        let q = Quad([(100., 100.), (4000., 100.), (6000., 4000.), (100., 2000.)]);
        assert!(numbered(q, lens.as_ref(), &CornerCache::default()).is_err());
        // Inside the frame stays untouched.
        let q = Quad([(1000., 800.), (3000., 800.), (3000., 1800.), (1000., 1800.)]);
        let (r, _, _) = numbered(q, lens.as_ref(), &CornerCache::default()).unwrap();
        assert_eq!(r, q);
    }

    #[test]
    fn manual_corners_outside_frame_are_rejected() {
        let frame = image::RgbImage::new(100, 80);
        let c = CornerCache::default();
        for bad in [(-1.0, 10.0), (10.0, -0.5), (101.0, 10.0), (10.0, 81.0)] {
            let req = ScreenRequest {
                manual_corners: Some([bad, (90.0, 10.0), (90.0, 70.0), (10.0, 70.0)]),
                ..Default::default()
            };
            assert!(resolve_corners(&frame, &req, None, &c, None).is_err());
        }
        assert!(c.get((100, 80)).is_none());
    }

    #[test]
    fn reuse_detection_serves_cache_only_for_same_frame_size() {
        let c = CornerCache::default();
        let q = quad(10.0, 10.0, 90.0, 70.0);
        c.set(q, (100, 80));
        let req = ScreenRequest {
            reuse_detection: true,
            ..Default::default()
        };
        let frame = image::RgbImage::new(100, 80);
        let (got, src, _) = resolve_corners(&frame, &req, None, &c, None).unwrap();
        assert_eq!((got, src), (q, Source::Cached));
        // Different frame size: the cache is not used; detection runs on a
        // blank frame and finds nothing, rather than returning the stale quad.
        let other = image::RgbImage::new(200, 160);
        assert!(resolve_corners(&other, &req, None, &c, None).is_err());
    }

    #[test]
    fn screen_number_uses_supplied_list_and_reports_count() {
        let frame = image::RgbImage::new(100, 80);
        let c = CornerCache::default();
        let all = three();
        let req = ScreenRequest {
            screen: Some(2),
            ..Default::default()
        };
        let (q, src, picked) = resolve_corners(&frame, &req, None, &c, Some(&all)).unwrap();
        assert_eq!((q, src, picked), (all[1], Source::Auto, Some((2, 3))));
        assert_eq!(c.get((100, 80)), Some(all[1]));
        let req = ScreenRequest {
            screen: Some(9),
            ..Default::default()
        };
        assert!(resolve_corners(&frame, &req, None, &c, Some(&all)).is_err());
    }

    fn shot() -> ScreenShot {
        ScreenShot {
            jpeg: vec![0; 1234],
            corners: quad(0.0, 0.0, 50.0, 50.0),
            source: Source::Manual,
            frame_size: (100, 100),
            output_size: (640, 480),
            fourcc: "MJPG".into(),
            lens: None,
            screen: None,
            screens_found: None,
            all_screens: None,
        }
    }

    #[test]
    fn describe_reports_fill_and_hints() {
        let mut s = shot();
        let d = describe(&s);
        assert!(
            d.contains("screen 640x480 from a 100x100 MJPG frame"),
            "{d}"
        );
        assert!(
            d.contains("fills 25% of the frame") && d.contains("1234 bytes"),
            "{d}"
        );
        assert!(!d.contains("move the camera") && !d.contains("nearly fills"));
        s.corners = quad(0.0, 0.0, 10.0, 10.0);
        assert!(describe(&s).contains("small in the frame"));
        s.corners = quad(0.0, 0.0, 99.0, 99.0);
        assert!(describe(&s).contains("nearly fills the frame"));
    }

    #[test]
    fn describe_mentions_screen_numbers() {
        let mut s = shot();
        s.screen = Some((2, 3));
        assert!(describe(&s).contains("screen 2 of 3 in view"));
        s.screen = None;
        s.screens_found = Some(2);
        assert!(describe(&s).contains("pass screen=N"));
        s.screens_found = Some(1);
        assert!(!describe(&s).contains("pass screen=N"));
    }

    #[test]
    fn describe_gives_tenth_pixel_corners_and_every_screen() {
        let mut s = shot();
        s.corners = Quad([(1.26, 2.0), (50.04, 2.0), (50.04, 40.55), (1.26, 40.55)]);
        let d = describe(&s);
        assert!(
            d.contains("TL=(1.3,2.0) TR=(50.0,2.0) BR=(50.0,40.5)"),
            "{d}"
        );
        assert!(!d.contains("; screen 1:"), "{d}");
        s.screens_found = Some(2);
        s.all_screens = Some(vec![
            quad(10.25, 20.0, 30.0, 40.75),
            Quad([(60.0, 5.0), (80.5, 6.0), (80.0, 30.0), (59.9, 29.0)]),
        ]);
        let d = describe(&s);
        assert!(d.contains("pass screen=N"), "{d}");
        assert!(
            d.ends_with(
                "; screen 1: TL=(10.2,20.0) TR=(30.0,20.0) BR=(30.0,40.8) BL=(10.2,40.8); screen 2: TL=(60.0,5.0) TR=(80.5,6.0) BR=(80.0,30.0) BL=(59.9,29.0)"
            ),
            "{d}"
        );
    }
}
