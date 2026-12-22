//! The Raspberry Pi's recorder: `rpicam-vid` (rpicam-apps), through
//! [`crate::rpicam_vid`].
//!
//! Two routes, chosen per recording:
//!
//! * **Analysis route** (glitch analysis asked for): rpicam-vid hands over
//!   raw YUV420 frames; tailvision cuts the screen box out of each frame's
//!   luma for the glitch finder and feeds the frame to the Pi's hardware
//!   H.264 encoder through V4L2 M2M (`bcm2835-codec`, [`ENCODER_NODE`]).
//!   Every raw frame crosses a pipe and is copied once into the encoder's
//!   buffer, so the frame size is capped by a pixel-rate budget per board
//!   ([`pixel_budget`]): a single-core Pi Zero W records smaller frames than
//!   a Zero 2 W, and the reply says so.
//! * **Video-only route** (no analysis, or no usable encoder): rpicam-vid
//!   encodes with the Pi's encoder itself and hands over H.264 access units;
//!   nothing raw crosses into tailvision, so there is no glitch report. When
//!   this route is a fallback the reply says why.
//!
//! Either way the access units go to the MP4 with rpicam-vid's per-frame
//! timestamps (a dropped frame stays a gap in time and in the frame
//! numbers), and the camera lock is held by [`crate::rpicam_vid`] for the
//! whole run.
//!
//! Not run on a Pi yet: the budgets, the encoder's input layout and the
//! `--roi` mapping are estimates from the documentation (see `Handoff` of
//! the pi-record item).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::json;

use super::{Plan, RecEvent, Recorder, RunEnd};
use crate::luma_region::{self, OutBuffer, Region, YPlane};
use crate::rpicam_vid::{self, Output, VidOptions};

/// The frame `Plan::roi` and `Plan::analysis` refer to: the IMX708's full
/// 16:9 field of view scaled to 1280x720 (the size rpicam-vid records when
/// nothing is cropped and the budget allows).
pub(crate) const FRAME: (u32, u32) = (1280, 720);

/// Highest frame rate asked of the sensor: the IMX708's 2304x1296 binned
/// mode, the fastest that keeps the whole field of view (record_caps'
/// `PI_IMX708`, not measured on a Pi). The faster 1536x864 mode crops the
/// view, which would move the screen box, so it is not used.
pub(crate) const MAX_FPS: f32 = 56.0;

/// Frame rate when none is asked for: the fastest mode's (the sensor's
/// highest, so a one-display-frame glitch is not missed).
pub(crate) const DEFAULT_FPS: f32 = MAX_FPS;

/// The Pi's V4L2 M2M H.264 encoder (bcm2835-codec).
pub(crate) const ENCODER_NODE: &str = "/dev/video11";

/// How long a frame may wait for a free encoder input buffer.
const ENCODER_WAIT: Duration = Duration::from_secs(2);

/// Consecutive frames the encoder may refuse before the recording stops.
const MAX_ENCODER_FAILURES: u32 = 10;

/// Raw pixels per second the analysis route may move on a board with
/// `cores` CPU cores: 640x360 at 30 fps on a single-core Pi Zero W, 1280x720
/// at 30 fps on the quad-core Zero 2 W and larger Pis. Estimates (a pipe
/// read plus one copy per frame, roughly 150 MB/s of memory bandwidth on the
/// BCM2835), not measured.
pub(crate) fn pixel_budget(cores: usize) -> f64 {
    if cores <= 1 {
        640.0 * 360.0 * 30.0
    } else {
        1280.0 * 720.0 * 30.0
    }
}

/// What a frame encoder is asked to produce.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EncSettings {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub bitrate: u32,
    pub gop: u32,
    /// "4.1" or "4.2".
    pub level: &'static str,
}

/// One coded packet.
#[derive(Debug)]
pub(crate) struct EncPacket {
    pub data: Vec<u8>,
    pub pts_us: u64,
    /// The driver flagged it as possibly corrupt.
    pub corrupt: bool,
}

/// An H.264 encoder fed raw I420 frames (`width * height * 3 / 2` bytes,
/// no padding). Packets come back in Annex B with the timestamps given.
pub(crate) trait FrameEncoder {
    /// For messages: the driver and node.
    fn describe(&self) -> String;
    /// Encodes one frame; returns the packets that are ready.
    fn encode(&mut self, i420: &[u8], pts_us: u64) -> Result<Vec<EncPacket>>;
    /// Flushes the frames still inside.
    fn finish(&mut self) -> Result<Vec<EncPacket>>;
}

/// Opens an encoder for the settings.
pub(crate) type OpenEncoder = fn(&EncSettings) -> Result<Box<dyn FrameEncoder>>;

/// `rpicam-vid` on a Raspberry Pi.
pub(crate) struct Rpicam {
    /// rpicam-vid (or libcamera-vid), a name on `PATH` or a path.
    pub program: String,
    /// CPU cores, for the analysis route's budget.
    pub cores: usize,
    /// The frame plans refer to (normally [`FRAME`]).
    pub frame: (u32, u32),
    pub open_encoder: OpenEncoder,
}

impl Rpicam {
    /// This board's recorder with `program`.
    pub(crate) fn new(program: &str) -> Self {
        Self {
            program: program.to_string(),
            cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
            frame: FRAME,
            open_encoder: open_v4l2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Route {
    /// Raw YUV420 from rpicam-vid, analysed and encoded here.
    Analysis,
    /// H.264 from rpicam-vid, no analysis.
    VideoOnly,
}

/// The frame rate to ask for: `(fps, requested, clamped)`.
pub(crate) fn frame_rate(requested: Option<f32>) -> (f32, Option<f32>, bool) {
    let want = requested
        .filter(|f| f.is_finite() && *f > 0.0)
        .unwrap_or(DEFAULT_FPS);
    let fps = want.clamp(1.0, MAX_FPS);
    (fps, requested, want > MAX_FPS)
}

/// The size rpicam-vid records for `route`: the plan's region of `frame`
/// (its roi, else all of it) scaled to fit `frame` and, on the analysis
/// route, the pixel budget at `fps`; aspect kept, width a multiple of 64 on
/// the analysis route (raw frames without row padding) or of 2, height
/// even, both at least 64. Also returns whether the budget made it smaller.
pub(crate) fn output_size(
    roi: Option<[f32; 4]>,
    frame: (u32, u32),
    route: Route,
    fps: f32,
    cores: usize,
) -> ((u32, u32), bool) {
    let (fw, fh) = (frame.0 as f64, frame.1 as f64);
    let (bw, bh) = roi.map_or((fw, fh), |[_, _, w, h]| {
        ((w as f64 * fw).max(1.0), (h as f64 * fh).max(1.0))
    });
    let fit = (fw / bw).min(fh / bh);
    let budget = (pixel_budget(cores) / fps.max(1.0) as f64 / (bw * bh)).sqrt();
    let (scale, limited) = match route {
        Route::Analysis if budget < fit => (budget, true),
        _ => (fit, false),
    };
    let align = if route == Route::Analysis { 64.0 } else { 2.0 };
    let w = ((bw * scale / align).floor() * align).max(64.0);
    let h = ((w * bh / bw / 2.0).round() * 2.0).max(64.0);
    ((w as u32, h as u32), limited)
}

/// `plan.analysis` (pixels of `frame`) in the recorded picture's
/// coordinates: `(region, coordinate frame)` for [`luma_region::extract`].
fn analysis_region(plan: &Plan, frame: (u32, u32)) -> Option<(Region, (u32, u32))> {
    let [ax, ay, aw, ah] = plan.analysis?;
    let (fw, fh) = (frame.0 as f32, frame.1 as f32);
    let [rx, ry, rw, rh] = plan.roi.map_or([0.0, 0.0, fw, fh], |[x, y, w, h]| {
        [x * fw, y * fh, w * fw, h * fh]
    });
    let (x0, y0) = (ax as f32 - rx, ay as f32 - ry);
    let coord = (rw.round().max(1.0) as u32, rh.round().max(1.0) as u32);
    Some((
        Region::Rect([x0, y0, x0 + aw as f32, y0 + ah as f32]),
        coord,
    ))
}

/// Copies a packed I420 frame into an encoder buffer whose luma rows are
/// `stride` bytes apart and whose chroma planes start after `size * 2 / 3`
/// bytes of luma rows (a driver that pads the height to 16 lines says so in
/// `size`); chroma rows are `stride / 2` apart. Returns the bytes used.
pub(crate) fn lay_out_i420(
    src: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    size: usize,
    dst: &mut [u8],
) -> Result<usize> {
    let (cw, ch) = (width / 2, height / 2);
    if src.len() < width * height + 2 * cw * ch {
        bail!("short I420 frame: {} bytes for {width}x{height}", src.len());
    }
    let stride = stride.max(width);
    // Luma rows the buffer holds (the padded height), at least the frame's.
    let rows = if stride > 0 && size >= stride * height * 3 / 2 {
        (size * 2 / (3 * stride)) & !1
    } else {
        height
    };
    let rows = rows.max(height);
    let cstride = stride / 2;
    let used = stride * rows + 2 * cstride * (rows / 2);
    if dst.len() < used {
        bail!(
            "encoder buffer of {} bytes is too small for {width}x{height} at stride {stride}",
            dst.len()
        );
    }
    if stride == width && rows == height {
        dst[..used].copy_from_slice(&src[..used]);
        return Ok(used);
    }
    for y in 0..height {
        dst[y * stride..y * stride + width].copy_from_slice(&src[y * width..(y + 1) * width]);
    }
    let (u_src, v_src) = (width * height, width * height + cw * ch);
    let (u_dst, v_dst) = (stride * rows, stride * rows + cstride * (rows / 2));
    for y in 0..ch {
        dst[u_dst + y * cstride..u_dst + y * cstride + cw]
            .copy_from_slice(&src[u_src + y * cw..u_src + (y + 1) * cw]);
        dst[v_dst + y * cstride..v_dst + y * cstride + cw]
            .copy_from_slice(&src[v_src + y * cw..v_src + (y + 1) * cw]);
    }
    Ok(used)
}

/// The Pi's hardware encoder through V4L2 M2M.
struct V4l2Encoder {
    enc: crate::v4l2::m2m::Encoder,
    width: usize,
    height: usize,
}

/// Opens [`ENCODER_NODE`] for `s`.
fn open_v4l2(s: &EncSettings) -> Result<Box<dyn FrameEncoder>> {
    use crate::v4l2::m2m::{self, EncoderConfig, Fract, OutputMemory};
    if !std::path::Path::new(ENCODER_NODE).exists() {
        bail!("{ENCODER_NODE} does not exist (no bcm2835-codec encoder)");
    }
    let cfg = EncoderConfig {
        width: s.width,
        height: s.height,
        fps: Some(Fract {
            numerator: (s.fps * 1000.0).round() as u32,
            denominator: 1000,
        }),
        bitrate: Some(s.bitrate),
        profile: Some(m2m::H264_PROFILE_HIGH),
        level: Some(if s.level == "4.2" {
            m2m::H264_LEVEL_4_2
        } else {
            m2m::H264_LEVEL_4_1
        }),
        i_period: Some(s.gop),
        repeat_seq_header: Some(true),
        output_memory: OutputMemory::Mmap,
        ..Default::default()
    };
    let enc =
        m2m::Encoder::open(ENCODER_NODE, &cfg).with_context(|| format!("open {ENCODER_NODE}"))?;
    tracing::info!(
        driver = %enc.capability().driver(),
        card = %enc.capability().card(),
        stride = enc.output_format().plane_fmt[0].bytesperline,
        size = enc.output_format().plane_fmt[0].sizeimage,
        "recording encoder"
    );
    Ok(Box::new(V4l2Encoder {
        enc,
        width: s.width as usize,
        height: s.height as usize,
    }))
}

impl V4l2Encoder {
    /// Hands every packet ready within `timeout` (the first one; then none
    /// waited for) to `out`.
    fn pump(&mut self, timeout: Duration, out: &mut Vec<EncPacket>) -> Result<()> {
        use crate::v4l2::m2m::Dequeued;
        let mut wait = timeout;
        loop {
            let got = self
                .enc
                .next_packet(wait, |p| EncPacket {
                    data: p.data.to_vec(),
                    pts_us: p.timestamp.as_micros() as u64,
                    corrupt: p.corrupt,
                })
                .context("read from the encoder")?;
            match got {
                Dequeued::Packet(p) => out.push(p),
                Dequeued::Pending | Dequeued::Finished => return Ok(()),
            }
            wait = Duration::ZERO;
        }
    }
}

impl FrameEncoder for V4l2Encoder {
    fn describe(&self) -> String {
        format!("{} ({ENCODER_NODE})", self.enc.capability().driver())
    }

    fn encode(&mut self, i420: &[u8], pts_us: u64) -> Result<Vec<EncPacket>> {
        let mut out = Vec::new();
        // Coded buffers must flow back, or no input buffer comes free.
        let started = Instant::now();
        self.pump(Duration::ZERO, &mut out)?;
        while self.enc.free_output_buffers() == 0 && started.elapsed() < ENCODER_WAIT {
            self.pump(Duration::from_millis(20), &mut out)?;
        }
        let f = self.enc.output_format().plane_fmt[0];
        let (stride, size) = (f.bytesperline as usize, f.sizeimage as usize);
        let (w, h) = (self.width, self.height);
        let mut laid = Ok(0);
        let queued =
            self.enc
                .queue_frame_with(Duration::from_micros(pts_us), ENCODER_WAIT, |dst| {
                    laid = lay_out_i420(i420, w, h, stride, size, dst);
                    // Too large on purpose: the buffer goes back unqueued.
                    *laid.as_ref().unwrap_or(&usize::MAX)
                });
        laid?;
        queued.context("queue a frame to the encoder")?;
        self.pump(Duration::ZERO, &mut out)?;
        Ok(out)
    }

    fn finish(&mut self) -> Result<Vec<EncPacket>> {
        let mut out = Vec::new();
        self.enc
            .drain(ENCODER_WAIT, |p| {
                out.push(EncPacket {
                    data: p.data.to_vec(),
                    pts_us: p.timestamp.as_micros() as u64,
                    corrupt: p.corrupt,
                })
            })
            .context("drain the encoder")?;
        Ok(out)
    }
}

/// Turns coded packets into access units: a packet without a slice (the
/// SPS/PPS a driver may send on its own) goes in front of the next one, and
/// each access unit gets the frame number of the raw frame with its time.
#[derive(Default)]
struct AuJoiner {
    header: Vec<u8>,
    /// (time, frame number) of the frames given to the encoder, oldest first.
    sent: VecDeque<(u64, u32)>,
    corrupt: u32,
}

impl AuJoiner {
    fn sent(&mut self, pts_us: u64, seq: u32) {
        self.sent.push_back((pts_us, seq));
    }

    fn take(&mut self, p: EncPacket, sink: &mut dyn FnMut(RecEvent) -> Result<()>) -> Result<()> {
        if !rpicam_vid::nal_types(&p.data).any(|t| t == 1 || t == 5) {
            self.header.extend_from_slice(&p.data);
            return Ok(());
        }
        if p.corrupt {
            self.corrupt += 1;
        }
        while self.sent.front().is_some_and(|(t, _)| *t < p.pts_us) {
            self.sent.pop_front();
        }
        let seq = match self.sent.front() {
            Some(&(t, s)) if t == p.pts_us => {
                self.sent.pop_front();
                s
            }
            _ => bail!(
                "the encoder returned a frame time {} µs it was never given",
                p.pts_us
            ),
        };
        let data = if self.header.is_empty() {
            p.data
        } else {
            let mut d = std::mem::take(&mut self.header);
            d.extend_from_slice(&p.data);
            d
        };
        sink(RecEvent::AccessUnit {
            seq,
            pts_us: p.pts_us,
            data,
        })
    }
}

/// Counts kept over a run.
#[derive(Default)]
struct Totals {
    frames: u64,
    dropped: u64,
    estimated: u64,
    encoder_errors: u32,
    failures_in_a_row: u32,
    analysed: u64,
}

impl Recorder for Rpicam {
    fn name(&self) -> &str {
        &self.program
    }

    fn frame(&self) -> (u32, u32) {
        self.frame
    }

    fn run(&self, plan: &Plan, sink: &mut dyn FnMut(RecEvent) -> Result<()>) -> Result<RunEnd> {
        let (fps, requested_fps, fps_clamped) = frame_rate(plan.fps);
        let mut warnings: Vec<String> = Vec::new();
        let mut route = if plan.analysis.is_some() {
            Route::Analysis
        } else {
            Route::VideoOnly
        };
        let settings = |size: (u32, u32)| -> Result<EncSettings> {
            let p = crate::encode_params::choose(
                size.0,
                size.1,
                fps.round() as u32,
                plan.seconds.ceil() as u32,
                None,
            );
            Ok(EncSettings {
                width: size.0,
                height: size.1,
                fps,
                bitrate: p.bitrate_bps,
                gop: p.gop,
                level: rpicam_vid::h264_level(size.0, size.1, fps.into())?,
            })
        };
        let (mut size, mut limited) = output_size(plan.roi, self.frame, route, fps, self.cores);
        let mut encoder = None;
        let mut encoder_name = String::from("rpicam-vid (Pi hardware H.264)");
        if route == Route::Analysis {
            match settings(size).and_then(|s| (self.open_encoder)(&s)) {
                Ok(e) => {
                    encoder_name = e.describe();
                    encoder = Some(e);
                }
                Err(e) => {
                    warnings.push(format!(
                        "no glitch analysis: the Pi's V4L2 H.264 encoder could not be used ({e:#}), \
                         so rpicam-vid encoded the video itself and no raw frames were analysed"
                    ));
                    route = Route::VideoOnly;
                    (size, limited) = output_size(plan.roi, self.frame, route, fps, self.cores);
                }
            }
        }
        if limited {
            let full = output_size(plan.roi, self.frame, Route::VideoOnly, fps, self.cores).0;
            warnings.push(format!(
                "recorded at {}x{} instead of {}x{}: with glitch analysis every raw frame is copied \
                 through tailvision, and this {}-core Pi can move about {:.0} megapixels a second \
                 (an estimate); lower fps or analyse=false records larger",
                size.0,
                size.1,
                full.0,
                full.1,
                self.cores,
                pixel_budget(self.cores) / 1e6
            ));
        }
        let enc = settings(size)?;

        let mut extra = Vec::new();
        if let Some([x, y, w, h]) = plan.roi {
            extra.extend(["--roi".to_string(), format!("{x:.4},{y:.4},{w:.4},{h:.4}")]);
        }
        extra.extend(plan.lock_args.iter().cloned());
        extra.extend(plan.extra_args.iter().cloned());
        let opts = VidOptions {
            duration: Duration::from_secs_f32(plan.seconds),
            width: size.0,
            height: size.1,
            fps: fps.into(),
            output: match route {
                Route::Analysis => Output::Yuv420,
                Route::VideoOnly => Output::H264 {
                    intra: Some(enc.gop),
                    bitrate: Some(enc.bitrate),
                },
            },
            full_frame_exposure: plan.full_exposure,
            flicker_period_us: None,
            sensor_mode: None,
            extra_args: extra,
        };
        let period_us = opts.frame_interval_us();
        let mut info = json!({
            "backend": "rpicam-vid",
            "route": match route {
                Route::Analysis => "yuv420 from rpicam-vid, analysed and encoded by tailvision",
                Route::VideoOnly => "h264 from rpicam-vid, no analysis",
            },
            "encoder": encoder_name,
            "width": size.0,
            "height": size.1,
            "fps": fps,
            "frame_period_us": period_us,
            "full_exposure": plan.full_exposure,
            "requested_fps": requested_fps,
            "max_fps": MAX_FPS,
            "fps_clamped": fps_clamped,
            "bitrate": enc.bitrate,
            "gop": enc.gop,
            "level": enc.level,
            "cores": self.cores,
            "measured_on_a_pi": false,
            "warnings": warnings,
        });
        if plan.full_exposure {
            // Asked for with --shutter; libcamera may shorten it by the
            // sensor's frame overhead, which is not read back here.
            info["exposure_us"] = json!(period_us);
            info["exposure_margin_us"] = json!(0);
        }
        tracing::info!(program = %self.program, ?route, width = size.0, height = size.1, fps, "recording");
        sink(RecEvent::Info(info))?;

        let slack = plan.limit.map_or(Duration::from_secs(24 * 3600), |l| {
            l.saturating_sub(opts.duration)
        });
        let mut rec = rpicam_vid::Recorder::start_program(&self.program, &opts, plan.grace, slack)?;

        let mut t = Totals::default();
        let mut joiner = AuJoiner::default();
        let region = analysis_region(plan, self.frame).filter(|_| route == Route::Analysis);
        let lopts = luma_region::Options {
            max_width: plan.analysis_max.0.max(1),
            max_height: plan.analysis_max.1.max(1),
            warp_quad: false,
        };
        let mut lbuf = vec![0u8; lopts.max_width as usize * lopts.max_height as usize];
        let mut stream: Result<()> = Ok(());
        let mut encoder = encoder;
        let mut step = |f: rpicam_vid::Frame,
                        t: &mut Totals,
                        encoder: &mut Option<Box<dyn FrameEncoder>>|
         -> Result<()> {
            t.dropped += u64::from(f.dropped_before);
            t.estimated += u64::from(f.pts_estimated);
            t.frames += 1;
            let seq = u32::try_from(f.index + t.dropped).unwrap_or(u32::MAX);
            let pts_us = (f.pts_ms.max(0.0) * 1000.0).round() as u64;
            let Some(enc) = encoder.as_mut() else {
                return sink(RecEvent::AccessUnit {
                    seq,
                    pts_us,
                    data: f.data,
                });
            };
            if let Some((reg, coord)) = region {
                let plane = YPlane::new(&f.data, size.0, size.1, size.0)?;
                let stride = lopts.max_width as usize;
                let (w, h) = luma_region::extract(
                    &plane,
                    reg,
                    coord,
                    &lopts,
                    &mut OutBuffer {
                        data: &mut lbuf,
                        stride,
                    },
                )
                .context("cut the screen box out of a frame")?;
                let mut luma = Vec::with_capacity(w as usize * h as usize);
                for row in lbuf.chunks(stride).take(h as usize) {
                    luma.extend_from_slice(&row[..w as usize]);
                }
                t.analysed += 1;
                sink(RecEvent::Analysis {
                    seq,
                    pts_us,
                    width: w,
                    height: h,
                    luma,
                })?;
            }
            joiner.sent(pts_us, seq);
            match enc.encode(&f.data, pts_us) {
                Ok(packets) => {
                    t.failures_in_a_row = 0;
                    for p in packets {
                        joiner.take(p, sink)?;
                    }
                }
                Err(e) => {
                    t.encoder_errors += 1;
                    t.failures_in_a_row += 1;
                    tracing::warn!(error = %format!("{e:#}"), "encoder refused a frame");
                    if t.failures_in_a_row >= MAX_ENCODER_FAILURES {
                        return Err(e.context(format!(
                            "the encoder refused {MAX_ENCODER_FAILURES} frames in a row"
                        )));
                    }
                }
            }
            Ok(())
        };
        for f in rec.by_ref() {
            if let Err(e) = step(f, &mut t, &mut encoder) {
                stream = Err(e);
                rec.stop();
                break;
            }
        }
        drop(step);
        if stream.is_ok()
            && let Some(enc) = encoder.as_mut()
        {
            stream = enc
                .finish()
                .and_then(|ps| ps.into_iter().try_for_each(|p| joiner.take(p, sink)));
        }
        let (exit, read_error) = rec.end();
        if let (Some(e), true) = (read_error, stream.is_ok()) {
            stream = Err(anyhow!("reading {}'s video failed: {e}", self.program));
        }
        let complete = exit.as_ref().is_some_and(|e| !e.hung && !e.killed);
        if stream.is_ok() && complete {
            let mut end_warnings = Vec::new();
            if t.estimated > 0 {
                end_warnings.push(format!(
                    "{} frame times were missing from rpicam-vid's timestamp file and were \
                     estimated at {fps} fps",
                    t.estimated
                ));
            }
            if t.encoder_errors > 0 {
                end_warnings.push(format!(
                    "the encoder refused {} frames; they are missing from the video (not from the \
                     glitch analysis)",
                    t.encoder_errors
                ));
            }
            if joiner.corrupt > 0 {
                end_warnings.push(format!(
                    "the encoder flagged {} frames as possibly corrupt: check a glitch there \
                     against the analysis scores before blaming the screen",
                    joiner.corrupt
                ));
            }
            stream = sink(RecEvent::End(json!({
                "frames": t.frames,
                "dropped": t.dropped,
                "encoder_errors": t.encoder_errors,
                "corrupt_frames": joiner.corrupt,
                "estimated_times": t.estimated,
                "analysed": t.analysed,
                "stopped": exit.as_ref().is_some_and(|e| e.stopped),
                "warnings": end_warnings,
            })));
        }
        let (status, stderr, timed_out) = match exit {
            Some(e) => (Some(e.status), e.stderr_tail, e.hung),
            None => (None, String::new(), false),
        };
        Ok(RunEnd {
            stream,
            status,
            stderr,
            timed_out,
        })
    }
}

#[cfg(test)]
#[path = "rpicam_tests.rs"]
mod tests;
