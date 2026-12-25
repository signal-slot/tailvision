//! Single-frame capture from a V4L2 (UVC) camera, returned as a JPEG.
//!
//! MJPEG cameras hand us a JPEG directly (after a DHT fix-up); YUYV cameras
//! are encoded here with `jpeg-encoder`. Everything is blocking and meant to
//! be run on a blocking thread.

use std::fmt;
use std::io;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};

use crate::mjpeg;
use crate::v4l2::{Device, FourCC};

pub const MJPG: FourCC = FourCC(*b"MJPG");
pub const YUYV: FourCC = FourCC(*b"YUYV");
/// Marker for frames that came from libcamera rather than V4L2.
pub const CSI: FourCC = FourCC(*b"CSI ");

/// Which camera stack grabs the frame.
#[derive(Debug, Clone, Default)]
pub enum Backend {
    /// UVC webcam through V4L2 (`device`).
    #[default]
    V4l2,
    /// CSI camera module through libcamera (`rpicam-still`), or the SG2002 ISP (`cvi-still`).
    Csi {
        settle: Duration,
        autofocus: bool,
        lock: Option<crate::libcamera::CameraLock>,
        extra_args: Vec<String>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct ShotRequest {
    pub backend: Backend,
    pub device: String,
    /// Desired size; `None` picks the largest the camera offers.
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Frames to discard before keeping one, so auto-exposure can settle.
    pub skip_frames: u32,
    /// JPEG quality used only when the camera delivers raw YUYV.
    pub quality: u8,
    /// Give up if the camera does not deliver a frame in this time.
    pub frame_timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct Shot {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub fourcc: FourCC,
    pub frames_skipped: u32,
    /// The part of the sensor the frame shows (CSI modules only).
    pub crop: Option<crate::libcamera::ScalerCrop>,
}

/// A FourCC for logs and messages: trailing padding (space or NUL) is
/// trimmed, so `CSI ` shows as `CSI`; any other non-printable byte is `?`.
/// (`FourCC`'s own `Display` lives in `v4l2.rs` and still prints padding as `?`.)
pub fn fourcc_label(f: FourCC) -> String {
    let end =
        f.0.iter()
            .rposition(|&b| b != b' ' && b != 0)
            .map_or(0, |i| i + 1);
    f.0[..end]
        .iter()
        .map(|&b| if b.is_ascii_graphic() { b as char } else { '?' })
        .collect()
}

#[derive(Debug, Clone)]
pub struct FormatInfo {
    pub fourcc: FourCC,
    pub description: String,
    pub sizes: Vec<(u32, u32)>,
}

impl fmt::Display for FormatInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", fourcc_label(self.fourcc), self.description)?;
        for (w, h) in &self.sizes {
            write!(f, "\n  {w}x{h}")?;
        }
        Ok(())
    }
}

/// Lists every pixel format and discrete frame size the device offers.
pub fn list_formats(device: &str) -> Result<Vec<FormatInfo>> {
    let dev = open_camera(device)?;
    formats_of(&dev)
}

fn formats_of(dev: &Device) -> Result<Vec<FormatInfo>> {
    let mut out = Vec::new();
    for desc in dev.enum_formats().context("enumerate formats")? {
        let mut sizes = dev.enum_framesizes(desc.fourcc).unwrap_or_default();
        sizes.sort_unstable();
        sizes.dedup();
        out.push(FormatInfo {
            fourcc: desc.fourcc,
            description: desc.description,
            sizes,
        });
    }
    Ok(out)
}

/// Picks the frame size: exact match if offered, otherwise the largest size
/// that fits inside the request, otherwise the largest size at all.
fn choose_size(sizes: &[(u32, u32)], want: Option<(u32, u32)>) -> Option<(u32, u32)> {
    let largest = |it: &mut dyn Iterator<Item = &(u32, u32)>| {
        it.max_by_key(|(w, h)| u64::from(*w) * u64::from(*h))
            .copied()
    };
    match want {
        Some(w) if sizes.contains(&w) => Some(w),
        Some((ww, wh)) => largest(&mut sizes.iter().filter(|(w, h)| *w <= ww && *h <= wh))
            .or_else(|| largest(&mut sizes.iter())),
        None => largest(&mut sizes.iter()),
    }
}

/// MJPG when the camera offers it, otherwise YUYV.
fn pick_format(formats: &[FormatInfo]) -> Result<&FormatInfo> {
    formats
        .iter()
        .find(|f| f.fourcc == MJPG)
        .or_else(|| formats.iter().find(|f| f.fourcc == YUYV))
        .ok_or_else(|| {
            anyhow!(
                "camera offers neither MJPG nor YUYV (has: {})",
                formats
                    .iter()
                    .map(|f| fourcc_label(f.fourcc))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
}

/// The requested size: both sides, neither, or an error for just one.
fn want_size(width: Option<u32>, height: Option<u32>) -> Result<Option<(u32, u32)>> {
    match (width, height) {
        (Some(w), Some(h)) => Ok(Some((w, h))),
        (None, None) => Ok(None),
        _ => bail!("width and height must be given together"),
    }
}

/// The driver may answer `S_FMT` with another pixel format; that is an error.
fn check_driver_format(chosen: FourCC, actual: FourCC) -> Result<()> {
    if actual != chosen {
        bail!("driver changed pixel format to {}", fourcc_label(actual));
    }
    Ok(())
}

/// MJPG frames only get their Huffman tables checked; YUYV is encoded.
fn frame_to_jpeg(
    fourcc: FourCC,
    frame: &[u8],
    width: u32,
    height: u32,
    stride: u32,
    quality: u8,
) -> Result<Vec<u8>> {
    if fourcc == MJPG {
        Ok(mjpeg::ensure_dht(frame))
    } else {
        encode_yuyv(frame, width, height, stride, quality)
    }
}

/// Grabs one frame and returns it as JPEG.
pub fn take_shot(req: &ShotRequest) -> Result<Shot> {
    if let Backend::Csi {
        settle,
        autofocus,
        lock,
        extra_args,
    } = &req.backend
    {
        let csi = crate::libcamera::CsiRequest {
            width: req.width,
            height: req.height,
            settle: *settle,
            quality: req.quality,
            autofocus: *autofocus,
            lock: lock.clone(),
            extra_args: extra_args.clone(),
        };
        let f = crate::libcamera::take_jpeg(&csi)?;
        return Ok(Shot {
            jpeg: f.jpeg,
            width: f.width,
            height: f.height,
            fourcc: CSI,
            frames_skipped: 0,
            crop: f.crop,
        });
    }
    let dev = open_camera(&req.device)?;
    let formats = formats_of(&dev)?;
    let chosen = pick_format(&formats)?;
    let want = want_size(req.width, req.height)?;
    let (w, h) =
        choose_size(&chosen.sizes, want).ok_or_else(|| anyhow!("camera reports no frame sizes"))?;

    let actual = dev
        .set_format(w, h, chosen.fourcc)
        .with_context(|| format!("set format {}x{} {}", w, h, fourcc_label(chosen.fourcc)))?;
    let actual_fourcc = FourCC(actual.pixelformat.to_le_bytes());
    check_driver_format(chosen.fourcc, actual_fourcc)?;

    let mut stream = dev.start_stream(4).context("start stream")?;
    let (frame, frames_skipped) = grab_frame(req.skip_frames, || {
        stream
            .next_frame(req.frame_timeout, |data| data.to_vec())
            .map_err(|e| timeout_hint(e, req.frame_timeout))
    })?;
    drop(stream);

    let jpeg = frame_to_jpeg(
        actual_fourcc,
        &frame,
        actual.width,
        actual.height,
        actual.bytesperline,
        req.quality,
    )?;

    Ok(Shot {
        jpeg,
        width: actual.width,
        height: actual.height,
        fourcc: actual_fourcc,
        frames_skipped,
        crop: None,
    })
}

/// How many empty buffers in a row, once the skip count is reached, before
/// giving up. Without a limit a camera that only delivers empty buffers keeps
/// `take_shot` (and the camera) busy for ever, because every buffer arrives
/// well within the frame timeout.
const MAX_EMPTY_FRAMES: u32 = 30;

/// Discards `skip` frames, then returns the first non-empty one and the number
/// of frames discarded. UVC drivers occasionally deliver an empty or truncated
/// first buffer; those are skipped too, up to [`MAX_EMPTY_FRAMES`].
fn grab_frame(skip: u32, mut next: impl FnMut() -> Result<Vec<u8>>) -> Result<(Vec<u8>, u32)> {
    let mut frames_skipped: u32 = 0;
    let mut empty: u32 = 0;
    loop {
        let frame = next()?;
        if frames_skipped >= skip {
            if !frame.is_empty() {
                return Ok((frame, frames_skipped));
            }
            empty += 1;
            if empty >= MAX_EMPTY_FRAMES {
                bail!("camera delivered {empty} empty frames in a row");
            }
        }
        frames_skipped = frames_skipped.saturating_add(1);
    }
}

fn timeout_hint(e: io::Error, timeout: Duration) -> anyhow::Error {
    if e.kind() == io::ErrorKind::TimedOut {
        anyhow!("no frame within {timeout:?}; is the camera busy or unplugged?")
    } else {
        anyhow::Error::from(e).context("dequeue frame")
    }
}

/// Packs interleaved YUYV (4 bytes per 2 pixels) into YCbCr (3 bytes per pixel)
/// and encodes it with `jpeg-encoder`, which takes YCbCr input directly.
fn encode_yuyv(frame: &[u8], width: u32, height: u32, stride: u32, quality: u8) -> Result<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || w % 2 != 0 {
        bail!("unsupported YUYV frame size {w}x{h}");
    }
    // Width, height and stride come from the driver. On the 32-bit Pi Zero
    // `usize` is 32 bits, so the byte counts are computed with checked
    // arithmetic. If they wrapped, a short frame would pass the length check
    // and the row slice below would panic.
    let short = || {
        anyhow!(
            "short YUYV frame: {} bytes for {w}x{h} (stride {stride})",
            frame.len()
        )
    };
    let row_bytes = w.checked_mul(2).ok_or_else(short)?;
    let stride = if stride == 0 {
        row_bytes
    } else {
        stride as usize
    };
    if stride < row_bytes {
        bail!("YUYV stride {stride} is shorter than a {w}-pixel row");
    }
    let needed = stride
        .checked_mul(h - 1)
        .and_then(|n| n.checked_add(row_bytes))
        .ok_or_else(short)?;
    if frame.len() < needed {
        return Err(short());
    }
    let mut ycbcr = Vec::with_capacity(w * h * 3);
    for row in frame.chunks(stride).take(h) {
        for px in row[..row_bytes].as_chunks::<4>().0 {
            let (y0, cb, y1, cr) = (px[0], px[1], px[2], px[3]);
            ycbcr.extend_from_slice(&[y0, cb, cr, y1, cb, cr]);
        }
    }
    let mut out = Vec::with_capacity(w * h / 4);
    let w16 = u16::try_from(w).context("width exceeds JPEG limit")?;
    let h16 = u16::try_from(h).context("height exceeds JPEG limit")?;
    jpeg_encoder::Encoder::new(&mut out, quality.clamp(1, 100))
        .encode(&ycbcr, w16, h16, jpeg_encoder::ColorType::Ycbcr)
        .context("encode jpeg")?;
    Ok(out)
}

/// Open the V4L2 device, mapping failures to plain sentences. The io error
/// goes to the log only, so no raw os error reaches the user.
fn open_camera(device: &str) -> Result<Device> {
    Device::open(device).map_err(|e| {
        tracing::debug!("open {device}: {e}");
        anyhow!(open_error_message(device, &e))
    })
}

/// A plain sentence for a failed open; the os error text is never included.
fn open_error_message(device: &str, e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(libc::ENODEV | libc::ENXIO) => {
            format!("no camera found at {device} (is it plugged in?)")
        }
        Some(libc::EBUSY) => {
            format!("camera {device} is busy (another program is using it)")
        }
        Some(libc::EACCES | libc::EPERM) => {
            format!("no permission to open camera {device}")
        }
        _ => match e.kind() {
            io::ErrorKind::NotFound => {
                format!("no camera found at {device} (is it plugged in?)")
            }
            io::ErrorKind::PermissionDenied => {
                format!("no permission to open camera {device}")
            }
            _ => format!("cannot open camera {device}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_selection() {
        let sizes = [(160, 120), (640, 480), (1280, 720), (1920, 1080)];
        assert_eq!(choose_size(&sizes, None), Some((1920, 1080)));
        assert_eq!(choose_size(&sizes, Some((640, 480))), Some((640, 480)));
        assert_eq!(choose_size(&sizes, Some((800, 600))), Some((640, 480)));
        assert_eq!(choose_size(&sizes, Some((100, 100))), Some((1920, 1080)));
        assert_eq!(choose_size(&[], None), None);
    }

    #[test]
    fn yuyv_encodes_with_padding_stride() {
        let (w, h, stride) = (4u32, 2u32, 12u32);
        let mut frame = vec![0u8; (stride * h) as usize];
        for row in frame.chunks_mut(stride as usize) {
            for px in row[..8].chunks_mut(4) {
                px.copy_from_slice(&[200, 128, 100, 128]);
            }
        }
        let jpeg = encode_yuyv(&frame, w, h, stride, 80).unwrap();
        let px = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
            .unwrap()
            .to_rgb8()
            .into_raw();
        assert_eq!(px.len(), (w * h * 3) as usize);
        assert!(encode_yuyv(&frame[..10], w, h, stride, 80).is_err());
    }

    #[test]
    fn size_selection_edge_cases() {
        // Unsorted input, and a request smaller than every size falls back to the largest.
        let sizes = [(1280, 720), (160, 120), (640, 480)];
        assert_eq!(choose_size(&sizes, None), Some((1280, 720)));
        assert_eq!(choose_size(&sizes, Some((1000, 1000))), Some((640, 480)));
        assert_eq!(choose_size(&sizes, Some((10, 10))), Some((1280, 720)));
        assert_eq!(choose_size(&[], Some((640, 480))), None);
    }

    #[test]
    fn timeout_maps_to_hint_and_keeps_other_errors() {
        let t = Duration::from_millis(1500);
        let e = timeout_hint(io::Error::from(io::ErrorKind::TimedOut), t);
        let msg = e.to_string();
        assert!(msg.contains("no frame within"), "{msg}");
        assert!(msg.contains("1.5s"), "{msg}");
        let e = timeout_hint(io::Error::other("boom"), t);
        assert_eq!(e.to_string(), "dequeue frame");
        assert_eq!(e.root_cause().to_string(), "boom");
    }

    #[test]
    fn yuyv_rejects_bad_geometry() {
        let frame = vec![0u8; 64];
        assert!(encode_yuyv(&frame, 0, 2, 0, 80).is_err());
        assert!(encode_yuyv(&frame, 4, 0, 0, 80).is_err());
        assert!(encode_yuyv(&frame, 3, 2, 0, 80).is_err(), "odd width");
        // 70000 wide does not fit the JPEG u16 dimension.
        let err = encode_yuyv(&vec![0u8; 70000 * 2], 70000, 1, 0, 80).unwrap_err();
        assert!(format!("{err:#}").contains("width exceeds"), "{err:#}");
    }

    #[test]
    fn yuyv_zero_stride_means_packed_and_quality_is_clamped() {
        let (w, h) = (4u32, 2u32);
        let frame = vec![128u8; (w * 2 * h) as usize];
        assert!(encode_yuyv(&frame, w, h, 0, 0).is_ok());
        assert!(encode_yuyv(&frame, w, h, 0, 255).is_ok());
        // One byte short of a full packed frame.
        assert!(encode_yuyv(&frame[..frame.len() - 1], w, h, 0, 80).is_err());
    }

    #[test]
    fn yuyv_output_is_independent_of_input_and_not_oversized() {
        // No buffers are kept between captures: the result is a fresh Vec and
        // holds no more than a small multiple of its own length.
        let (w, h) = (64u32, 48u32);
        let frame = vec![100u8; (w * 2 * h) as usize];
        let a = encode_yuyv(&frame, w, h, 0, 80).unwrap();
        let b = encode_yuyv(&frame, w, h, 0, 80).unwrap();
        assert_eq!(a, b);
        assert!(a.capacity() <= (w * h / 4) as usize + a.len());
    }

    #[test]
    fn missing_device_error_is_plain() {
        let req = ShotRequest {
            device: "/nonexistent/video99".into(),
            ..Default::default()
        };
        let err = take_shot(&req).unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("no camera found at /nonexistent/video99"),
            "{msg}"
        );
        assert!(!msg.contains("os error"), "{msg}");
        let msg = format!("{:#}", list_formats("/nonexistent/video99").unwrap_err());
        assert!(
            msg.contains("no camera found at /nonexistent/video99"),
            "{msg}"
        );
        assert!(!msg.contains("os error"), "{msg}");
    }

    #[test]
    fn defaults_and_format_display() {
        let req = ShotRequest::default();
        assert!(matches!(req.backend, Backend::V4l2));
        assert_eq!(req.width, None);
        let f = FormatInfo {
            fourcc: MJPG,
            description: "Motion-JPEG".into(),
            sizes: vec![(640, 480), (1280, 720)],
        };
        assert_eq!(f.to_string(), "MJPG (Motion-JPEG)\n  640x480\n  1280x720");
        assert_eq!(fourcc_label(CSI), "CSI");
        assert_eq!(fourcc_label(YUYV), "YUYV");
        assert_eq!(fourcc_label(FourCC(*b"CSI\0")), "CSI");
        assert_eq!(fourcc_label(FourCC(*b"A\x01BC")), "A?BC");
        assert_eq!(fourcc_label(FourCC(*b"A B ")), "A?B");
        assert_eq!(fourcc_label(FourCC([b'A', 0, b' ', 0xff])), "A???");
        assert_eq!(fourcc_label(FourCC(*b"    ")), "");
        // v4l2.rs's Display is outside this item and still shows padding as ?
        assert_eq!(CSI.to_string(), "CSI?");
    }

    fn decode(jpeg: &[u8]) -> image::RgbImage {
        image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
            .unwrap()
            .to_rgb8()
    }

    fn uniform(w: usize, h: usize, stride: usize, px: [u8; 4]) -> Vec<u8> {
        let mut f = vec![0u8; stride * h];
        for row in f.chunks_mut(stride) {
            for p in row[..w * 2].chunks_mut(4) {
                p.copy_from_slice(&px);
            }
        }
        f
    }

    #[test]
    fn choose_size_edges() {
        assert_eq!(choose_size(&[], Some((640, 480))), None);
        let sizes = [(640, 480), (1280, 720)];
        assert_eq!(choose_size(&sizes, Some((1280, 720))), Some((1280, 720)));
        // Nothing fits: falls back to the largest.
        assert_eq!(choose_size(&sizes, Some((320, 240))), Some((1280, 720)));
        // Fits in both dimensions only.
        assert_eq!(choose_size(&sizes, Some((2000, 500))), Some((640, 480)));
        // Equal areas: either is acceptable, but it must be one of them.
        let tie = [(400, 300), (300, 400)];
        assert!(tie.contains(&choose_size(&tie, None).unwrap()));
        // Huge sizes must not overflow the area.
        let big = [(65536, 65536), (1, 1)];
        assert_eq!(choose_size(&big, None), Some((65536, 65536)));
    }

    #[test]
    fn choose_size_ranks_by_area_not_by_perimeter() {
        // Areas 200_000 and 500_000; sums 2100 and 1500.
        let sizes = [(2000, 100), (1000, 500)];
        assert_eq!(choose_size(&sizes, None), Some((1000, 500)));
        assert_eq!(choose_size(&sizes, Some((2000, 600))), Some((1000, 500)));
    }

    #[test]
    fn yuyv_rejects_stride_shorter_than_a_row_but_longer_than_w_plus_2() {
        // A row is 8 bytes; stride 6 is below it but not below w + 2.
        let frame = vec![0u8; 6 + 8];
        let err = encode_yuyv(&frame, 4, 2, 6, 80).unwrap_err();
        assert!(err.to_string().contains("stride 6 is shorter"), "{err}");
    }

    #[test]
    fn yuyv_exact_stride_and_colour() {
        let frame = uniform(8, 4, 16, [200, 128, 200, 128]);
        let img = decode(&encode_yuyv(&frame, 8, 4, 16, 90).unwrap());
        assert_eq!(img.dimensions(), (8, 4));
        for p in img.pixels() {
            for c in p.0 {
                assert!((i32::from(c) - 200).abs() < 12, "{p:?}");
            }
        }
        // stride 0 means tightly packed.
        assert!(encode_yuyv(&frame, 8, 4, 0, 90).is_ok());
    }

    #[test]
    fn yuyv_rejects_bad_input() {
        let frame = uniform(4, 2, 8, [100, 128, 100, 128]);
        assert!(encode_yuyv(&frame, 3, 2, 8, 80).is_err(), "odd width");
        assert!(encode_yuyv(&frame, 0, 2, 8, 80).is_err());
        assert!(encode_yuyv(&frame, 4, 0, 8, 80).is_err());
        assert!(encode_yuyv(&[], 4, 2, 8, 80).is_err());
        // One byte short of the last row.
        assert!(encode_yuyv(&frame[..frame.len() - 1], 4, 2, 8, 80).is_err());
        // Stride smaller than a row must not panic.
        assert!(encode_yuyv(&frame, 4, 2, 4, 80).is_err());
        // Last row without padding is accepted.
        let padded = uniform(4, 2, 12, [100, 128, 100, 128]);
        assert!(encode_yuyv(&padded[..12 + 8], 4, 2, 12, 80).is_ok());
    }

    #[test]
    fn yuyv_quality_extremes() {
        let frame = uniform(16, 16, 32, [128, 128, 128, 128]);
        for q in [0u8, 1, 100, 255] {
            let img = decode(&encode_yuyv(&frame, 16, 16, 32, q).unwrap());
            assert_eq!(img.dimensions(), (16, 16), "quality {q}");
        }
    }

    #[test]
    fn timeout_messages() {
        let t = Duration::from_millis(1500);
        let e = timeout_hint(io::Error::from(io::ErrorKind::TimedOut), t);
        let msg = e.to_string();
        assert!(msg.contains("no frame") && msg.contains("1.5s"), "{msg}");
        let e = timeout_hint(io::Error::other("boom"), t);
        assert_eq!(e.to_string(), "dequeue frame");
        assert!(format!("{e:#}").contains("boom"));
    }

    #[test]
    fn format_info_display() {
        let mut fi = FormatInfo {
            fourcc: FourCC(*b"MJPG"),
            description: "Motion-JPEG".into(),
            sizes: vec![],
        };
        assert_eq!(fi.to_string(), "MJPG (Motion-JPEG)");
        fi.sizes = vec![(640, 480), (1280, 720)];
        assert_eq!(fi.to_string(), "MJPG (Motion-JPEG)\n  640x480\n  1280x720");
    }

    #[test]
    fn grab_frame_gives_up_on_endless_empty_frames() {
        // A camera that only ever delivers empty buffers. Without the limit
        // the loop would run until this sentinel error after 10_000 calls.
        let mut calls = 0u32;
        let err = grab_frame(3, || {
            calls += 1;
            if calls > 10_000 {
                bail!("loop never gave up");
            }
            Ok(Vec::new())
        })
        .unwrap_err();
        assert!(err.to_string().contains("empty frames"), "{err:#}");
        assert_eq!(calls, 3 + MAX_EMPTY_FRAMES);

        // Empty frames before a good one are still skipped and counted.
        let mut n = 0;
        let (frame, skipped) = grab_frame(1, || {
            n += 1;
            Ok(if n < 4 { Vec::new() } else { vec![n as u8] })
        })
        .unwrap();
        assert_eq!((frame, skipped), (vec![4], 3));
    }

    #[test]
    fn yuyv_length_check_does_not_wrap_on_32_bit() {
        // stride * (height - 1) is exactly 2^32. On a 32-bit target (the Pi
        // Zero) it wrapped to 0, so this 131074-byte frame passed the length
        // check and the second, 2-byte row panicked when sliced.
        let (w, h, stride) = (2u32, 32_769u32, 131_072u32);
        let frame = vec![0u8; stride as usize + 2];
        let err = encode_yuyv(&frame, w, h, stride, 80).unwrap_err();
        assert!(err.to_string().contains("short YUYV frame"), "{err:#}");
    }

    fn fmt_info(fourcc: FourCC) -> FormatInfo {
        FormatInfo {
            fourcc,
            description: String::new(),
            sizes: vec![(640, 480)],
        }
    }

    #[test]
    fn pick_format_prefers_mjpg_then_yuyv_and_names_what_is_offered() {
        let nv12 = FourCC(*b"NV12");
        // MJPG wins over YUYV wherever it sits.
        let both = [fmt_info(YUYV), fmt_info(MJPG)];
        assert_eq!(pick_format(&both).unwrap().fourcc, MJPG);
        let both = [fmt_info(MJPG), fmt_info(YUYV)];
        assert_eq!(pick_format(&both).unwrap().fourcc, MJPG);
        // YUYV is the fallback and is found behind an unsupported format.
        let yuyv_only = [fmt_info(nv12), fmt_info(YUYV)];
        assert_eq!(pick_format(&yuyv_only).unwrap().fourcc, YUYV);
        // Neither: an error that lists what the camera has.
        let none = [fmt_info(nv12), fmt_info(FourCC(*b"RGBP"))];
        let err = pick_format(&none).unwrap_err().to_string();
        assert!(err.contains("neither MJPG nor YUYV"), "{err}");
        assert!(err.contains("has: NV12, RGBP"), "{err}");
        assert!(pick_format(&[]).is_err());
    }

    #[test]
    fn want_size_needs_both_sides_or_neither() {
        assert_eq!(want_size(Some(640), Some(480)).unwrap(), Some((640, 480)));
        assert_eq!(want_size(None, None).unwrap(), None);
        for (w, h) in [(Some(640), None), (None, Some(480))] {
            let err = want_size(w, h).unwrap_err().to_string();
            assert!(err.contains("given together"), "{err}");
        }
    }

    #[test]
    fn driver_changing_the_pixel_format_is_an_error() {
        check_driver_format(MJPG, MJPG).unwrap();
        check_driver_format(YUYV, YUYV).unwrap();
        let err = check_driver_format(MJPG, YUYV).unwrap_err().to_string();
        assert!(err.contains("changed pixel format to YUYV"), "{err}");
    }

    #[test]
    fn frame_to_jpeg_takes_the_mjpg_path_only_for_mjpg() {
        // A YUYV frame is not a JPEG: the MJPG path hands it back unchanged
        // (no DHT to insert), the YUYV path encodes it into a real JPEG.
        let frame = uniform(4, 2, 8, [100, 128, 100, 128]);
        let as_mjpg = frame_to_jpeg(MJPG, &frame, 4, 2, 8, 80).unwrap();
        assert_eq!(as_mjpg, frame);
        let as_yuyv = frame_to_jpeg(YUYV, &frame, 4, 2, 8, 80).unwrap();
        assert_eq!(&as_yuyv[..2], &[0xFF, 0xD8]);
        assert_eq!(decode(&as_yuyv).dimensions(), (4, 2));
        // The encoder's errors propagate; the MJPG path never fails.
        assert!(frame_to_jpeg(YUYV, &frame[..3], 4, 2, 8, 80).is_err());
        assert!(frame_to_jpeg(MJPG, &frame[..3], 4, 2, 8, 80).is_ok());
    }

    #[test]
    fn open_errors_map_to_plain_sentences() {
        let msg = |e: io::Error| open_error_message("/dev/video7", &e);
        let gone = "no camera found at /dev/video7 (is it plugged in?)";
        let denied = "no permission to open camera /dev/video7";
        for errno in [libc::ENODEV, libc::ENXIO, libc::ENOENT] {
            assert_eq!(msg(io::Error::from_raw_os_error(errno)), gone, "{errno}");
        }
        assert_eq!(
            msg(io::Error::from_raw_os_error(libc::EBUSY)),
            "camera /dev/video7 is busy (another program is using it)"
        );
        for errno in [libc::EACCES, libc::EPERM] {
            assert_eq!(msg(io::Error::from_raw_os_error(errno)), denied, "{errno}");
        }
        // Errors without an os code fall back to the error kind.
        assert_eq!(msg(io::Error::from(io::ErrorKind::NotFound)), gone);
        assert_eq!(
            msg(io::Error::from(io::ErrorKind::PermissionDenied)),
            denied
        );
        let other = "cannot open camera /dev/video7";
        assert_eq!(msg(io::Error::other("boom")), other);
        assert_eq!(msg(io::Error::from_raw_os_error(libc::EIO)), other);
    }
}
