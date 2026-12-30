//! Capture → decode → find the LCD → rectify → JPEG, with an optional cache
//! of the last detected corners for rigs where the camera does not move.

use std::sync::Mutex;
use std::time::Duration;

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
    resolve_corners_probed(frame, req, lens, cache, all, mem_available)
}

/// `resolve_corners` with the available-memory reader given (tests pass a fake).
fn resolve_corners_probed(
    frame: &image::RgbImage,
    req: &ScreenRequest,
    lens: Option<&Lens>,
    cache: &CornerCache,
    all: Option<&[Quad]>,
    probe: MemProbe,
) -> Result<Resolved> {
    let size = frame.dimensions();
    let (q, source, picked) = detect_corners(frame, req, lens, cache, all, probe)?;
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

/// Reads the memory the kernel can give without swapping, in bytes; None
/// when it cannot be read (not Linux). A seam so tests can fake it.
pub(crate) type MemProbe = fn() -> Option<u64>;

/// `MemAvailable` of /proc/meminfo, in bytes.
pub(crate) fn mem_available() -> Option<u64> {
    parse_mem_available(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// The `MemAvailable:` line of a /proc/meminfo text, in bytes.
pub(crate) fn parse_mem_available(meminfo: &str) -> Option<u64> {
    meminfo.lines().find_map(|l| {
        let mut it = l.strip_prefix("MemAvailable:")?.split_whitespace();
        let n: u64 = it.next()?.parse().ok()?;
        match it.next() {
            Some("kB") => n.checked_mul(1024),
            _ => None,
        }
    })
}

/// `DETECT_SIZE` of src/screen.rs: the crop `detect_in` detects on is at
/// most this many pixels on its long side.
const REGION_DETECT_SIZE: f32 = 480.0;

/// What the heap may grow by in `detect_in` besides the resize: the crop and
/// the edge work at 480 px (4.6-7.1 MiB measured over the frame for boxes
/// that skip the resize, docs/tailvision-imx8mn-latency/host-region-memory.md),
/// plus slack for MemAvailable being an estimate.
pub(crate) const REGION_DETECT_MARGIN: u64 = 8 * 1024 * 1024;

/// Heap `screen::detect_in` allocates on top of the frame to resize the whole
/// frame for `region`, in bytes; 0 when it does not resize (a box of at most
/// 2 x 480 = 960 px on its long side) or will refuse the box anyway. It is
/// `image`'s `Triangle` resize: a frame-wide RGBA f32 intermediate of the new
/// height (`fw * nh * 16`) and the RGB copy (`nw * nh * 3`); for the
/// 1080x990 box on a 2304x1296 frame 42 467 328 + 7 077 888 bytes, as the
/// counting allocator measured (host-region-memory.md). Mirrors the box
/// arithmetic of `detect_in`; tests/region_peak_memory.rs pins it against the
/// real allocation.
pub(crate) fn region_resize_bytes(size: (u32, u32), region: [f32; 4]) -> u64 {
    let (fw, fh) = (size.0 as f32, size.1 as f32);
    let [x0, y0, x1, y1] = region;
    let (x0, x1) = (x0.min(x1).max(0.0), x0.max(x1).min(fw));
    let (y0, y1) = (y0.min(y1).max(0.0), y0.max(y1).min(fh));
    let (rw, rh) = (x1 - x0, y1 - y0);
    if !(rw.is_finite() && rh.is_finite()) || rw < 0.03 * fw || rh < 0.03 * fh {
        return 0;
    }
    let f = (REGION_DETECT_SIZE / rw.max(rh)).min(1.0);
    let g = (2.0 * f).min(1.0);
    if g >= 1.0 {
        return 0;
    }
    let (nw, nh) = ((fw * g).round() as u64, (fh * g).round() as u64);
    size.0 as u64 * nh * 16 + nw * nh * 3
}

/// Refuses a region whose detection needs more memory than is available, so
/// the caller gets an error instead of the process being OOM-killed (the
/// 128 MB LicheeRV Nano, docs/tailvision-imx8mn-latency/imx8mn-observe.md).
/// `need` is `region_resize_bytes`; with no reading (`avail` None) nothing is
/// refused.
pub(crate) fn check_region_memory(
    size: (u32, u32),
    region: [f32; 4],
    need: u64,
    avail: Option<u64>,
) -> Result<()> {
    let Some(avail) = avail else {
        return Ok(());
    };
    if need.saturating_add(REGION_DETECT_MARGIN) <= avail {
        return Ok(());
    }
    let mib = |b: u64| b.div_ceil(1024 * 1024);
    let [x0, y0, x1, y1] = region;
    bail!(
        "region [{x0:.0}, {y0:.0}, {x1:.0}, {y1:.0}] on the {}x{} frame needs about {} MiB more \
         for detection but only {} MiB of memory are available; use a region of at most \
         {} px on its long side, or pass manual_corners",
        size.0,
        size.1,
        mib(need.saturating_add(REGION_DETECT_MARGIN)),
        avail / (1024 * 1024),
        2 * REGION_DETECT_SIZE as u32
    )
}

fn detect_corners(
    frame: &image::RgbImage,
    req: &ScreenRequest,
    lens: Option<&Lens>,
    cache: &CornerCache,
    all: Option<&[Quad]>,
    probe: MemProbe,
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
        let need = region_resize_bytes(size, r);
        if need > 0 {
            // Read only when the resize will run: it is the one large step.
            check_region_memory(size, r, need, probe())?;
        }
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

/// The lens mapping for this frame: its size, and the part of the sensor it
/// shows (the shot's crop).
fn frame_lens(
    req: &ScreenRequest,
    crop: Option<crate::libcamera::ScalerCrop>,
    frame: &image::RgbImage,
) -> Option<Lens> {
    req.lens.map(|p| p.at(frame.width(), frame.height(), crop))
}

/// The camera's frame decoded, with what the rest needs of the shot (its
/// fourcc and sensor crop). The camera's JPEG is freed here: on the LicheeRV
/// it holds 2-4 MiB of capacity that detection and the warp need more.
fn decode_shot(
    shot: capture::Shot,
) -> Result<(
    image::RgbImage,
    crate::v4l2::FourCC,
    Option<crate::libcamera::ScalerCrop>,
)> {
    let capture::Shot {
        jpeg, fourcc, crop, ..
    } = shot;
    let frame = screen::decode_jpeg(&jpeg).context("decode camera frame")?;
    drop(jpeg);
    Ok((frame, fourcc, crop))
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
    let lens = frame_lens(req, shot.crop, &frame);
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
    screen_from_shot_probed(req, cache, shot, t0, mem_available)
}

/// `screen_from_shot` with the available-memory reader given (tests pass a fake).
pub(crate) fn screen_from_shot_probed(
    req: &ScreenRequest,
    cache: &CornerCache,
    shot: capture::Shot,
    t0: std::time::Instant,
    probe: MemProbe,
) -> Result<ScreenShot> {
    let m_capture = t0.elapsed();
    let (frame, fourcc, crop) = decode_shot(shot)?;
    let m_decode = t0.elapsed();
    let lens = frame_lens(req, crop, &frame);
    let (corners, source, picked) =
        resolve_corners_probed(&frame, req, lens.as_ref(), cache, None, probe)?;
    let m_detect = t0.elapsed();
    let out = screen::rectify(&frame, corners, &req.options, lens.as_ref());
    let (frame_size, output_size) = (frame.dimensions(), out.dimensions());
    drop(frame);
    cache.set_geometry(ScreenGeometry::new(
        corners,
        frame_size,
        output_size,
        &req.options,
    ));
    let jpeg = screen::encode_jpeg(&out, req.jpeg_quality)?;
    drop(out);
    // On a Zero W every stage is seconds, not milliseconds; keep the numbers visible.
    let [t_capture, t_decode, t_detect, t_warp_encode] =
        stage_times([m_capture, m_decode, m_detect, t0.elapsed()]);
    tracing::info!(
        capture_ms = t_capture.as_millis() as u64,
        decode_ms = t_decode.as_millis() as u64,
        detect_ms = t_detect.as_millis() as u64,
        warp_encode_ms = t_warp_encode.as_millis() as u64,
        ?source,
        "screenshot"
    );
    Ok(ScreenShot {
        jpeg,
        corners,
        source,
        frame_size,
        output_size,
        fourcc: fourcc.to_string(),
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
    let (frame, fourcc, crop) = decode_shot(shot)?;
    let lens = frame_lens(req, crop, &frame);
    let all =
        screen::detect_all(&frame, req.options.min_area_ratio, lens.as_ref()).unwrap_or_default();
    let (corners, source, picked) = resolve_corners(&frame, req, lens.as_ref(), cache, Some(&all))?;
    // Corners live in the corrected frame, so that is the one to draw on.
    // The correction is done in the camera frame's own buffer, so the path
    // never holds two full frames (docs/debug-peak-memory.md).
    let frame = match &lens {
        Some(l) => undistort_in_place(l, frame),
        None => frame,
    };
    let frame_size = frame.dimensions();
    let out = screen::annotate_owned(frame, &corners, source, &all);
    let output_size = out.dimensions();
    let jpeg = screen::encode_jpeg(&out, req.jpeg_quality)?;
    drop(out);
    Ok(ScreenShot {
        jpeg,
        corners,
        source,
        frame_size,
        output_size,
        fourcc: fourcc.to_string(),
        lens: req.lens.map(|l| l.name),
        screen: picked,
        screens_found: Some(all.len()),
        all_screens: Some(all),
    })
}

/// `lens.undistort_image(&frame)`, pixel for pixel, but written into the
/// camera frame's own buffer. The warp needs every camera row that an output
/// row samples while it writes that output row, so `undistort_image` keeps
/// the whole camera frame next to a whole new one (2 x 8.5 MiB at
/// 2304x1296). Here each output row is computed into a small ring of pending
/// rows and copied over camera row y only once no later output row samples
/// camera row y or anything above it. Barrel correction moves rows by a few
/// percent of the height, so the ring holds a few dozen rows.
///
/// The sampling is imageproc 0.27's `warp_with` with `Interpolation::Bilinear`
/// and `Border::Constant(black)`, with the same f32 operations in the same
/// order, so the result is the same to the bit (checked by the tests below
/// against `Lens::undistort_image`).
pub(crate) fn undistort_in_place(lens: &Lens, mut frame: image::RgbImage) -> image::RgbImage {
    let (w, h) = frame.dimensions();
    if w == 0 || h == 0 {
        return frame;
    }
    let (wu, hu) = (w as usize, h as usize);
    let pitch = wu * 3;
    // need[y]: the lowest camera row that output rows y.. sample.
    let mut need = vec![i64::MAX; hu + 1];
    for y in (0..hu).rev() {
        need[y] = need[y + 1].min(lowest_source_row(lens, w, y as u32));
    }
    let slots = ring_slots(&need);
    let mut ring = vec![0u8; slots * pitch];
    let mut done = 0;
    for y in 0..hu {
        {
            let src: &[u8] = &frame;
            let row = &mut ring[(y % slots) * pitch..][..pitch];
            for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let (sx, sy) = lens.distort((x as f32, y as f32));
                bilinear(src, wu, hu, sx, sy, px);
            }
        }
        // Camera rows below `need[y + 1]` are not sampled any more.
        while done <= y && (done as i64) < need[y + 1] {
            (*frame)[done * pitch..][..pitch]
                .copy_from_slice(&ring[(done % slots) * pitch..][..pitch]);
            done += 1;
        }
    }
    frame
}

/// The time each stage took, from the time since the start at the end of
/// the capture, the decode, the detection and the warp and encode.
fn stage_times(marks: [Duration; 4]) -> [Duration; 4] {
    [
        marks[0],
        marks[1] - marks[0],
        marks[2] - marks[1],
        marks[3] - marks[2],
    ]
}

/// The ring size for `undistort_in_place`: the most output rows pending at
/// once (computed, not yet copied), given `need` (one entry per output row
/// plus the final `i64::MAX`).
fn ring_slots(need: &[i64]) -> usize {
    let mut slots = 1;
    let mut done = 0;
    for y in 0..need.len() - 1 {
        slots = slots.max(y + 1 - done);
        while done <= y && (done as i64) < need[y + 1] {
            done += 1;
        }
    }
    slots
}

/// The lowest camera row (`floor` of the sampled y, as imageproc's bilinear
/// lookup takes it) that output row `y` samples. Along a row the sampled y
/// depends on x only through (x - cx)², and every f32 step of `distort` is
/// monotonic, so it is monotonic on each side of the optical centre: the
/// minimum is at an end of the row or in a valley around the centre. Every
/// 16th column is looked at, then every column within 16 of the lowest
/// samples, which finds the exact minimum.
fn lowest_source_row(lens: &Lens, w: u32, y: u32) -> i64 {
    const STEP: u32 = 16;
    let row = |x: u32| lens.distort((x as f32, y as f32)).1.floor() as i64;
    let samples = (0..w).step_by(STEP as usize).chain([w - 1]);
    let (mut lo, mut first, mut last) = (i64::MAX, 0, 0);
    for x in samples {
        let r = row(x);
        if r < lo {
            (lo, first, last) = (r, x, x);
        } else if r == lo {
            last = x;
        }
    }
    let from = first.saturating_sub(STEP);
    let to = last.saturating_add(STEP).min(w - 1);
    (from..=to).map(row).fold(lo, i64::min)
}

/// imageproc's `interpolate_bilinear` for an RGB image in `src` (`w` x `h`)
/// with a black border, written into `out`.
fn bilinear(src: &[u8], w: usize, h: usize, x: f32, y: f32, out: &mut [u8; 3]) {
    let left = x.floor() as i64;
    let right = left + 1;
    let top = y.floor() as i64;
    let bottom = top + 1;
    let right_weight = x - left as f32;
    let bottom_weight = y - top as f32;
    let px = |x: i64, y: i64| -> [u8; 3] {
        if x < 0 || x >= w as i64 || y < 0 || y >= h as i64 {
            [0; 3]
        } else {
            let i = (y as usize * w + x as usize) * 3;
            [src[i], src[i + 1], src[i + 2]]
        }
    };
    let (tl, tr, bl, br) = (
        px(left, top),
        px(right, top),
        px(left, bottom),
        px(right, bottom),
    );
    for c in 0..3 {
        let t = clamp_u8((1f32 - right_weight) * tl[c] as f32 + right_weight * tr[c] as f32);
        let b = clamp_u8((1f32 - right_weight) * bl[c] as f32 + right_weight * br[c] as f32);
        out[c] = clamp_u8((1f32 - bottom_weight) * t as f32 + bottom_weight * b as f32);
    }
}

/// imageproc's `Clamp<f32> for u8` (NaN gives 255, as there).
fn clamp_u8(v: f32) -> u8 {
    if v < 255.0 {
        if v > 0.0 { v as u8 } else { 0 }
    } else {
        255
    }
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
    fn cache_last_returns_the_quad_with_its_frame_size() {
        let c = CornerCache::default();
        assert!(c.last().is_none());
        let q = quad(1.0, 1.0, 9.0, 9.0);
        c.set(q, (64, 48));
        assert_eq!(c.last(), Some((q, (64, 48))));
        c.clear();
        assert!(c.last().is_none());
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

    /// A textured, never-black screen that runs off the bottom of a dim desk.
    fn cut_off_frame() -> image::RgbImage {
        image::RgbImage::from_fn(480, 360, |x, y| {
            if (100..380).contains(&x) && y >= 60 {
                let t = ((x / 6 + y / 6) % 2) as u8;
                image::Rgb([200 + 40 * t, 190 + 50 * t, 210])
            } else {
                image::Rgb([40, 45, 50])
            }
        })
    }

    #[test]
    fn region_with_a_screen_past_the_frame_edge_outputs_without_a_black_wedge() {
        // The region path (handoff 2 of docs/pi-board-check.md): the screen
        // runs off the bottom, so a corner lies at or past the frame edge.
        let frame = cut_off_frame();
        let req = ScreenRequest {
            region: Some([60.0, 20.0, 420.0, 360.0]),
            ..Default::default()
        };
        let c = CornerCache::default();
        let (q, src, _) = resolve_corners(&frame, &req, None, &c, None).unwrap();
        assert_eq!(src, Source::Auto);
        for p in q.0 {
            assert!(p.1 <= 360.0 && p.0 >= 0.0 && p.0 <= 480.0, "{q:?}");
        }
        let opts = Options {
            output_width: Some(280),
            output_height: Some(240),
            margin_ratio: 0.0,
            ..Options::default()
        };
        let out = screen::rectify(&frame, q, &opts, None);
        assert_eq!(out.dimensions(), (280, 240));
        let black = out.pixels().filter(|p| p.0.iter().all(|&v| v < 20)).count();
        assert_eq!(black, 0, "black wedge of {black} pixels");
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

    fn manual(pts: [(f32, f32); 4]) -> bool {
        let frame = image::RgbImage::new(100, 80);
        let c = CornerCache::default();
        let req = ScreenRequest {
            manual_corners: Some(pts),
            ..Default::default()
        };
        match resolve_corners(&frame, &req, None, &c, None) {
            Ok((_, src, _)) => {
                assert_eq!(src, Source::Manual);
                assert!(c.get((100, 80)).is_some());
                true
            }
            Err(_) => {
                assert!(c.get((100, 80)).is_none());
                false
            }
        }
    }

    #[test]
    fn manual_corners_on_the_frame_edge_are_accepted() {
        // A full-frame screen: every corner exactly on the frame edge.
        assert!(manual([
            (0.0, 0.0),
            (100.0, 0.0),
            (100.0, 80.0),
            (0.0, 80.0)
        ]));
        // One operand at a time, the other corners well inside.
        let inside = [(50.0, 40.0), (60.0, 40.0), (60.0, 50.0)];
        for (name, edge) in [
            ("x = 0", (0.0, 40.0)),
            ("y = 0", (50.0, 0.0)),
            ("x = w", (100.0, 40.0)),
            ("y = h", (50.0, 80.0)),
        ] {
            assert!(
                manual([edge, inside[0], inside[1], inside[2]]),
                "corner on {name} rejected"
            );
        }
    }

    fn inside() -> Quad {
        quad(20.0, 20.0, 80.0, 60.0)
    }

    /// `inside()` with corner `i` replaced.
    fn with_corner(i: usize, p: crate::screen::Pt) -> Quad {
        let mut q = inside();
        q.0[i] = p;
        q
    }

    const FRAME: (u32, u32) = (100, 80);

    #[test]
    fn fit_to_frame_keeps_an_inside_quad() {
        assert_eq!(fit_to_frame(inside(), FRAME, None).unwrap(), inside());
    }

    #[test]
    fn fit_to_frame_tolerance_is_two_percent_of_the_frame() {
        // Same f32 operations as fit_to_frame, so the bound is exact.
        let tx = 100.0 * OUT_OF_FRAME_TOLERANCE;
        let ty = 80.0 * OUT_OF_FRAME_TOLERANCE;
        assert!((tx - 2.0).abs() < 1e-4 && (ty - 1.6).abs() < 1e-4);
        // (corner, in the band => clamped onto the edge to this point)
        let ok = [
            // left / top: on the edge, inside the band, exactly at the bound
            (0, (0.0, 30.0), (0.0, 30.0)),
            (0, (-1.0, 30.0), (0.0, 30.0)),
            (0, (-tx, 30.0), (0.0, 30.0)),
            (0, (30.0, 0.0), (30.0, 0.0)),
            (0, (30.0, -1.0), (30.0, 0.0)),
            (0, (30.0, -ty), (30.0, 0.0)),
            // right / bottom
            (2, (100.0 + 1.0, 30.0), (100.0, 30.0)),
            (2, (100.0 + tx, 30.0), (100.0, 30.0)),
            (2, (30.0, 80.0 + 1.0), (30.0, 80.0)),
            (2, (30.0, 80.0 + ty), (30.0, 80.0)),
        ];
        for (i, p, want) in ok {
            let q = fit_to_frame(with_corner(i, p), FRAME, None)
                .unwrap_or_else(|e| panic!("{p:?} should be clamped: {e}"));
            assert_eq!(q.0[i], want, "corner {i} from {p:?}");
            for j in (0..4).filter(|&j| j != i) {
                assert_eq!(q.0[j], inside().0[j], "other corners stay");
            }
        }
        // Just past the band, and well past it.
        let bad = [
            (0, (-tx - 0.5, 30.0)),
            (0, (-5.0, 30.0)),
            (0, (30.0, -ty - 0.5)),
            (0, (30.0, -5.0)),
            (2, (100.0 + tx + 0.5, 30.0)),
            (2, (100.0 + 5.0, 30.0)),
            (2, (30.0, 80.0 + ty + 0.5)),
            (2, (30.0, 80.0 + 5.0)),
            (2, (500.0, 30.0)),
            (2, (30.0, 500.0)),
        ];
        for (i, p) in bad {
            assert!(
                fit_to_frame(with_corner(i, p), FRAME, None).is_err(),
                "corner {i} at {p:?} should be rejected"
            );
        }
    }

    #[test]
    fn fit_to_frame_rejects_a_half_non_finite_corner() {
        for p in [(f32::NAN, 10.0), (10.0, f32::NAN), (f32::NAN, f32::NAN)] {
            assert!(
                fit_to_frame(with_corner(1, p), FRAME, None).is_err(),
                "{p:?}"
            );
        }
        for p in [
            (f32::INFINITY, 10.0),
            (10.0, f32::INFINITY),
            (10.0, f32::NEG_INFINITY),
        ] {
            assert!(
                fit_to_frame(with_corner(1, p), FRAME, None).is_err(),
                "{p:?}"
            );
        }
    }

    #[test]
    fn fit_to_frame_rejects_a_corner_past_any_single_edge() {
        // 10 % past exactly one edge, every other corner inside.
        let past = [
            ("TL", 0, (-10.0, 40.0)),
            ("TR", 1, (50.0, -8.0)),
            ("BR", 2, (110.0, 40.0)),
            ("BL", 3, (50.0, 88.0)),
        ];
        for (name, i, p) in past {
            let e = fit_to_frame(with_corner(i, p), FRAME, None)
                .unwrap_err()
                .to_string();
            assert!(e.contains(&format!("corner {name}")), "{e}");
        }
    }

    #[test]
    fn frame_lens_builds_the_profile_for_this_frame_size() {
        use crate::lens::IMX708_WIDE;
        let frame = image::RgbImage::new(640, 480);
        let req = ScreenRequest {
            lens: Some(IMX708_WIDE),
            ..Default::default()
        };
        let probe = [(10.0, 20.0), (600.0, 400.0), (320.0, 240.0)];
        let same = |a: &Lens, b: &Lens| {
            probe
                .iter()
                .all(|&p| a.undistort(p) == b.undistort(p) && a.distort(p) == b.distort(p))
        };
        let got = frame_lens(&req, None, &frame).expect("a lens when req.lens is set");
        assert!(same(&got, &IMX708_WIDE.at(640, 480, None)));
        // Not the transposed size, and the correction is not a no-op.
        assert!(!same(&got, &IMX708_WIDE.at(480, 640, None)));
        assert_ne!(got.undistort(probe[0]), probe[0]);
        // The shot's crop is passed on.
        let crop = Some(crate::libcamera::ScalerCrop {
            x: 768,
            y: 432,
            width: 3072,
            height: 1728,
        });
        let got = frame_lens(&req, crop, &frame).unwrap();
        assert!(same(&got, &IMX708_WIDE.at(640, 480, crop)));
        assert!(!same(&got, &IMX708_WIDE.at(640, 480, None)));
        // No lens in the request, no mapping.
        let req = ScreenRequest::default();
        assert!(frame_lens(&req, crop, &frame).is_none());
    }

    #[test]
    fn describe_hint_boundaries_are_exclusive() {
        // 100x100 frame: areas are whole numbers, and 1500/10000 and
        // 8500/10000 are the nearest f32 to 0.15 and 0.85 (correctly rounded
        // division), so fill equals the literals exactly.
        let mut s = shot();
        assert_eq!(1500.0_f32 / 10000.0, 0.15_f32);
        assert_eq!(8500.0_f32 / 10000.0, 0.85_f32);
        s.corners = quad(0.0, 0.0, 50.0, 30.0);
        assert!(!describe(&s).contains("small in the frame"));
        s.corners = quad(0.0, 0.0, 49.0, 30.0);
        assert!(describe(&s).contains("small in the frame"));
        s.corners = quad(0.0, 0.0, 100.0, 85.0);
        assert!(!describe(&s).contains("nearly fills"));
        s.corners = quad(0.0, 0.0, 100.0, 86.0);
        assert!(describe(&s).contains("nearly fills"));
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
    /// `undistort_in_place` against `Lens::undistort_image`, byte for byte.
    fn same_as_warp(lens: &Lens, w: u32, h: u32) {
        let frame = image::RgbImage::from_fn(w, h, |x, y| {
            let v = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503) ^ (x * y);
            image::Rgb([v as u8, (v >> 8) as u8, (x * 7 + y * 3) as u8])
        });
        let want = lens.undistort_image(&frame);
        let got = undistort_in_place(lens, frame);
        assert_eq!(got.dimensions(), want.dimensions());
        if let Some(i) = got
            .as_raw()
            .iter()
            .zip(want.as_raw())
            .position(|(a, b)| a != b)
        {
            let px = i / 3;
            panic!(
                "{w}x{h} {lens:?}: first difference at ({}, {})",
                px % w as usize,
                px / w as usize
            );
        }
    }

    #[test]
    fn undistort_in_place_matches_warp_at_licheerv_size() {
        let p = crate::lens::IMX708_WIDE;
        for l in [p.lambda, -0.02] {
            same_as_warp(&p.with_lambda(l).at(2304, 1296, None), 2304, 1296);
        }
    }

    #[test]
    fn undistort_in_place_matches_warp_for_any_lens_and_crop() {
        use crate::libcamera::ScalerCrop;
        let p = crate::lens::IMX708_WIDE;
        let crops = [
            None,
            // The LicheeRV's fast mode: the sensor's centre.
            Some(ScalerCrop {
                x: 768,
                y: 432,
                width: 3072,
                height: 1728,
            }),
            // Off-centre and the optical centre outside the frame.
            Some(ScalerCrop {
                x: 0,
                y: 0,
                width: 1500,
                height: 900,
            }),
            Some(ScalerCrop {
                x: 3000,
                y: 1800,
                width: 1600,
                height: 790,
            }),
            Some(ScalerCrop {
                x: 2304,
                y: 0,
                width: 2304,
                height: 1296,
            }),
        ];
        for l in [
            -0.30,
            -0.1,
            -0.0365,
            -0.02,
            -0.001,
            0.0,
            0.03,
            0.1,
            f32::NAN,
        ] {
            for crop in crops {
                for (w, h) in [
                    (320, 180),
                    (97, 61),
                    (61, 97),
                    (1, 1),
                    (1, 40),
                    (40, 1),
                    (2, 2),
                ] {
                    same_as_warp(&p.with_lambda(l).at(w, h, crop), w, h);
                }
            }
        }
        // Lenses scaled as detection scales them.
        let full = p.at(4608, 2592, None);
        for k in [0.1, 0.0625, 1.0 / 3.0] {
            same_as_warp(&full.scaled(k), (4608.0 * k) as u32, (2592.0 * k) as u32);
        }
    }

    #[test]
    fn undistort_in_place_keeps_few_rows_pending() {
        // The ring for the IMX708 at 2304x1296 is a few dozen rows, not a frame.
        let lens = crate::lens::IMX708_WIDE.at(2304, 1296, None);
        let h = 1296usize;
        let mut need = vec![i64::MAX; h + 1];
        for y in (0..h).rev() {
            need[y] = need[y + 1].min(lowest_source_row(&lens, 2304, y as u32));
        }
        let slots = ring_slots(&need);
        assert!(slots < 64, "{slots} rows pending");
    }

    /// Exact ring sizes: a bigger ring would still give the right picture,
    /// so only the size itself tells the arithmetic apart.
    #[test]
    fn ring_slots_is_the_most_rows_pending_at_once() {
        let m = i64::MAX;
        // Each output row needs the camera row of its own number plus one
        // and up: row y is copied back as soon as it is computed.
        assert_eq!(ring_slots(&[1, 2, 3, 4, m]), 1);
        // Nothing is freed until output row 3: rows 0..=2 wait for it.
        assert_eq!(ring_slots(&[0, 0, 0, 5, m]), 3);
        // Nothing is freed until the end: the whole frame is pending.
        assert_eq!(ring_slots(&[0, 0, 0, 0, m]), 4);
        // Freed in threes: the third row waits for the first two, and the
        // sixth for the third to fifth.
        assert_eq!(ring_slots(&[0, 0, 0, 3, 3, 3, m]), 3);
        assert_eq!(ring_slots(&[m]), 1);
    }

    #[test]
    fn undistort_in_place_returns_an_empty_frame_untouched() {
        let lens = crate::lens::IMX708_WIDE.at(64, 48, None);
        for (w, h) in [(0, 0), (0, 5), (5, 0)] {
            let out = undistort_in_place(&lens, image::RgbImage::new(w, h));
            assert_eq!(out.dimensions(), (w, h));
        }
    }

    /// A lens whose mapping is not monotonic in y: the rows a later output
    /// row samples can lie above those an earlier one samples, so the lowest
    /// row still needed is the minimum over all later rows, not the next
    /// row's own.
    #[test]
    fn undistort_in_place_matches_warp_for_a_folding_lens() {
        let p = crate::lens::IMX708_WIDE;
        for l in [1.0, 3.0, -1.0, -3.0, 10.0] {
            for (w, h) in [(120, 90), (61, 97), (97, 61)] {
                same_as_warp(&p.with_lambda(l).at(w, h, None), w, h);
            }
        }
    }

    #[test]
    fn stage_times_are_the_gaps_between_the_marks() {
        let ms = Duration::from_millis;
        let t = stage_times([ms(100), ms(130), ms(135), ms(300)]);
        assert_eq!(t, [ms(100), ms(30), ms(5), ms(165)]);
        assert_eq!(
            stage_times([ms(0), ms(0), ms(7), ms(7)]),
            [ms(0), ms(0), ms(7), ms(0)]
        );
    }

    #[test]
    fn clamp_u8_clamps_and_truncates() {
        assert_eq!(clamp_u8(-1.0), 0);
        assert_eq!(clamp_u8(0.0), 0);
        assert_eq!(clamp_u8(0.5), 0);
        assert_eq!(clamp_u8(1.0), 1);
        assert_eq!(clamp_u8(127.9), 127);
        assert_eq!(clamp_u8(254.9), 254);
        assert_eq!(clamp_u8(255.0), 255);
        assert_eq!(clamp_u8(300.0), 255);
        // imageproc's Clamp for u8 gives 255 for NaN.
        assert_eq!(clamp_u8(f32::NAN), 255);
    }

    /// Every row of many small frames, with the optical centre inside, on
    /// the edge and outside the frame and a lens strong enough that the
    /// minimum sits at either end of the row, in a valley beside the centre
    /// or on a tie of the 16-column samples.
    #[test]
    fn lowest_source_row_is_exact_on_small_frames_of_every_lens() {
        use crate::libcamera::ScalerCrop;
        let p = crate::lens::IMX708_WIDE;
        let crops = [
            None,
            Some(ScalerCrop {
                x: 0,
                y: 0,
                width: 1500,
                height: 900,
            }),
            Some(ScalerCrop {
                x: 3000,
                y: 1800,
                width: 1600,
                height: 790,
            }),
            Some(ScalerCrop {
                x: 2304,
                y: 1296,
                width: 2304,
                height: 1296,
            }),
        ];
        for l in [-0.5, -0.3, -0.1, -0.0365, -0.001, 0.0, 0.02, 0.1, 0.5, 1.0] {
            for crop in crops {
                for w in [1, 2, 15, 16, 17, 31, 33, 40, 49, 64, 65, 81, 100, 130] {
                    for h in [1, 7, 33] {
                        let lens = p.with_lambda(l).at(w, h, crop);
                        for y in 0..h {
                            let all = (0..w)
                                .map(|x| lens.distort((x as f32, y as f32)).1.floor() as i64)
                                .min()
                                .unwrap();
                            assert_eq!(
                                lowest_source_row(&lens, w, y),
                                all,
                                "λ {l} {crop:?} {w}x{h} row {y}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// `undistort_in_place` takes the minimum of `lowest_source_row` over
    /// the output rows from y down, as if a later row could sample higher
    /// than an earlier one. The lens map is monotonic in y (the corrected y
    /// of a point only grows with the camera y at a given x), so it never
    /// does and that minimum is the row's own value: the suffix minimum is
    /// a safeguard that no lens exercises, and this pins that premise.
    #[test]
    fn lowest_source_row_never_falls_as_the_output_row_goes_down() {
        let p = crate::lens::IMX708_WIDE;
        for l in [-30.0, -3.0, -0.5, -0.0365, 0.0, 0.5, 3.0, 30.0, f32::NAN] {
            for (w, h) in [(120u32, 90u32), (61, 97), (200, 50)] {
                let lens = p.with_lambda(l).at(w, h, None);
                let own: Vec<i64> = (0..h).map(|y| lowest_source_row(&lens, w, y)).collect();
                assert!(own.windows(2).all(|p| p[0] <= p[1]), "λ {l} {w}x{h}");
            }
        }
    }

    #[test]
    fn lowest_source_row_is_the_minimum_over_the_row() {
        let p = crate::lens::IMX708_WIDE;
        for l in [-0.30, -0.0365, 0.0, 0.1] {
            for (w, h) in [(2304u32, 1296u32), (333, 77)] {
                let lens = p.with_lambda(l).at(w, h, None);
                for y in (0..h).step_by(7) {
                    let all = (0..w)
                        .map(|x| lens.distort((x as f32, y as f32)).1.floor() as i64)
                        .min()
                        .unwrap();
                    assert_eq!(lowest_source_row(&lens, w, y), all, "λ {l} {w}x{h} row {y}");
                }
            }
        }
    }

    // ------------------------------------------------ region memory guard

    const LICHEE: (u32, u32) = (2304, 1296);
    const LARGE: [f32; 4] = [330.0, 260.0, 1410.0, 1250.0];
    const MIB: u64 = 1024 * 1024;

    #[test]
    fn parse_mem_available_reads_the_kb_line() {
        let m = "MemTotal:         120000 kB\nMemFree:  5000 kB\nMemAvailable:      40960 kB\nBuffers: 1 kB\n";
        assert_eq!(parse_mem_available(m), Some(40960 * 1024));
    }

    #[test]
    fn parse_mem_available_without_the_line_or_unit_is_none() {
        assert_eq!(parse_mem_available("MemTotal: 1 kB\nMemFree: 2 kB\n"), None);
        assert_eq!(parse_mem_available("MemAvailable: 12\n"), None);
        assert_eq!(parse_mem_available("MemAvailable: x kB\n"), None);
        assert_eq!(parse_mem_available("MemAvailable: 12 MB\n"), None);
        assert_eq!(parse_mem_available(""), None);
        // Overflow is refused, not wrapped.
        assert_eq!(
            parse_mem_available(&format!("MemAvailable: {} kB\n", u64::MAX)),
            None
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn mem_available_reads_this_machine() {
        assert!(mem_available().is_some_and(|b| b > 0));
    }

    #[test]
    fn region_resize_bytes_matches_the_measured_large_box() {
        // host-region-memory.md: 2304x1152 RGBA f32 + 2048x1152 RGB.
        assert_eq!(
            region_resize_bytes(LICHEE, LARGE),
            2304 * 1152 * 16 + 2048 * 1152 * 3
        );
        assert_eq!(region_resize_bytes(LICHEE, LARGE), 42_467_328 + 7_077_888);
        // Corners given the other way round are the same box.
        let [x0, y0, x1, y1] = LARGE;
        assert_eq!(
            region_resize_bytes(LICHEE, [x1, y1, x0, y0]),
            region_resize_bytes(LICHEE, LARGE)
        );
    }

    #[test]
    fn region_resize_bytes_is_zero_without_the_resize() {
        // At most 960 px on the long side: g == 1, no resize.
        assert_eq!(
            region_resize_bytes(LICHEE, [470.0, 350.0, 1310.0, 1120.0]),
            0
        );
        assert_eq!(region_resize_bytes(LICHEE, [0.0, 0.0, 960.0, 960.0]), 0);
        assert!(region_resize_bytes(LICHEE, [0.0, 0.0, 961.0, 10.0 + 960.0]) > 0);
        // Too small, outside the frame, or not a number: detect_in refuses it.
        assert_eq!(region_resize_bytes(LICHEE, [0.0, 0.0, 10.0, 10.0]), 0);
        assert_eq!(
            region_resize_bytes(LICHEE, [3000.0, 0.0, 4000.0, 1296.0]),
            0
        );
        assert_eq!(
            region_resize_bytes(LICHEE, [f32::NAN, 0.0, 1500.0, 1296.0]),
            0
        );
        // A box past the frame is clamped to it first.
        assert_eq!(
            region_resize_bytes(LICHEE, [-500.0, -500.0, 5000.0, 5000.0]),
            region_resize_bytes(LICHEE, [0.0, 0.0, 2304.0, 1296.0])
        );
    }

    #[test]
    fn check_region_memory_refuses_only_past_need_plus_margin() {
        let need = region_resize_bytes(LICHEE, LARGE);
        let edge = need + REGION_DETECT_MARGIN;
        assert!(check_region_memory(LICHEE, LARGE, need, Some(edge)).is_ok());
        assert!(check_region_memory(LICHEE, LARGE, need, Some(u64::MAX)).is_ok());
        assert!(check_region_memory(LICHEE, LARGE, need, None).is_ok());
        let e = check_region_memory(LICHEE, LARGE, need, Some(edge - 1)).unwrap_err();
        let msg = format!("{e:#}");
        assert!(msg.contains("[330, 260, 1410, 1250]"), "{msg}");
        assert!(msg.contains("2304x1296"), "{msg}");
        assert!(msg.contains("about 56 MiB"), "{msg}");
        assert!(msg.contains("only 55 MiB"), "{msg}");
        assert!(msg.contains("960 px"), "{msg}");
        assert!(msg.contains("manual_corners"), "{msg}");
        // A need that would overflow is refused, not wrapped.
        assert!(check_region_memory(LICHEE, LARGE, u64::MAX, Some(u64::MAX - 1)).is_err());
    }

    fn no_memory() -> Option<u64> {
        Some(32 * MIB)
    }
    fn probe_panics() -> Option<u64> {
        panic!("memory read when no resize runs")
    }

    #[test]
    fn large_region_is_refused_before_detection_and_not_cached() {
        let frame = image::RgbImage::new(LICHEE.0, LICHEE.1);
        let req = ScreenRequest {
            region: Some(LARGE),
            ..Default::default()
        };
        let c = CornerCache::default();
        let e = resolve_corners_probed(&frame, &req, None, &c, None, no_memory).unwrap_err();
        assert!(
            format!("{e:#}").contains("MiB of memory are available"),
            "{e:#}"
        );
        assert!(c.last().is_none());
    }

    #[test]
    fn memory_is_not_read_without_the_resize() {
        let c = CornerCache::default();
        let frame = image::RgbImage::new(LICHEE.0, LICHEE.1);
        // manual_corners and a cache hit skip detection; a small box skips the resize.
        let manual = ScreenRequest {
            region: Some(LARGE),
            manual_corners: Some([
                (400.0, 300.0),
                (1400.0, 300.0),
                (1400.0, 1200.0),
                (400.0, 1200.0),
            ]),
            ..Default::default()
        };
        resolve_corners_probed(&frame, &manual, None, &c, None, probe_panics).unwrap();
        let reuse = ScreenRequest {
            region: Some(LARGE),
            reuse_detection: true,
            ..Default::default()
        };
        let (_, src, _) =
            resolve_corners_probed(&frame, &reuse, None, &c, None, probe_panics).unwrap();
        assert_eq!(src, Source::Cached);
        let small = ScreenRequest {
            region: Some([470.0, 350.0, 1310.0, 1120.0]),
            ..Default::default()
        };
        // Black frame: detection fails, but not on the memory check.
        let e = resolve_corners_probed(
            &frame,
            &small,
            None,
            &CornerCache::default(),
            None,
            probe_panics,
        );
        if let Err(e) = e {
            assert!(!format!("{e:#}").contains("memory"), "{e:#}");
        }
    }
}
