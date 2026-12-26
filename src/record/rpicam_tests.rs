//! The Pi backend against a stand-in rpicam-vid (a /bin/sh script writing
//! to fds 3 and 4 as the real one does) and a stand-in encoder.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use super::*;
use crate::glitch::GLITCH_THRESHOLD;
use crate::pipeline::Located;
use crate::record::tests::{access_units, turn};
use crate::record::{Opts, RecordRequest, describe, record_with};
use crate::screen::{Quad, Source};

/// The small frame the tests record (a multiple of 64 wide).
const TF: (u32, u32) = (256, 144);

/// A stand-in rpicam-vid in its own directory; logs its arguments (one per
/// line) to `args`.
struct Fake {
    dir: PathBuf,
    script: PathBuf,
}

impl Fake {
    fn new(name: &str, files: &[(&str, &[u8])], body: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tv-pi-rec-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (f, data) in files {
            std::fs::write(dir.join(f), data).unwrap();
        }
        let script = dir.join("rpicam-vid");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\ncd '{}'\nprintf '%s\\n' \"$@\" > args\n{body}\n",
                dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir, script }
    }

    fn rpicam(&self, open_encoder: OpenEncoder) -> Rpicam {
        Rpicam {
            program: self.script.to_string_lossy().into_owned(),
            cores: 4,
            frame: TF,
            open_encoder,
        }
    }

    fn args(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("args"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    fn arg(&self, k: &str) -> Option<String> {
        let a = self.args();
        a.iter().position(|x| x == k).map(|i| a[i + 1].clone())
    }

    fn out(&self) -> PathBuf {
        self.dir.join("recordings")
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn opts() -> Opts {
    Opts {
        keep: crate::record::KEEP,
        min_free: 0,
        limit: Some(Some(Duration::from_secs(20))),
        grace: Duration::from_millis(500),
    }
}

/// The screen in the middle half of a 2304x1296 still.
fn located() -> Located {
    Located {
        corners: Quad([
            (576.0, 324.0),
            (1728.0, 324.0),
            (1728.0, 972.0),
            (576.0, 972.0),
        ]),
        source: Source::Manual,
        frame_size: (2304, 1296),
        lens: None,
    }
}

/// One I420 frame of `size`: dark surround, a blocky "screen" with ±2 noise
/// in the middle half, inverted when `inverted`.
fn yuv_frame(size: (u32, u32), n: u32, inverted: bool) -> Vec<u8> {
    let (w, h) = size;
    let mut v = Vec::with_capacity((w * h * 3 / 2) as usize);
    for y in 0..h {
        for x in 0..w {
            let inside = x >= w / 4 && x < 3 * w / 4 && y >= h / 4 && y < 3 * h / 4;
            let p = if inside {
                let base: i32 = if (x / 6 + y / 5) % 3 == 0 { 180 } else { 50 };
                let noise = ((x * 7919 + y * 104_729 + n * 15_485_863) % 5) as i32 - 2;
                let p = (base + noise).clamp(0, 255) as u8;
                if inverted { 255 - p } else { p }
            } else {
                20
            };
            v.push(p);
        }
    }
    v.resize((w * h * 3 / 2) as usize, 128);
    v
}

/// `n` frames at 30 fps with frame `glitch` inverted, and the timestamp
/// file: the slot after frame `drop_after` is missing (a dropped frame).
fn yuv_stream(size: (u32, u32), n: u32, glitch: u32, drop_after: u32) -> (Vec<u8>, String) {
    let mut frames = Vec::new();
    let mut pts = String::from("# timecode format v2\n");
    for i in 0..n {
        frames.extend(yuv_frame(size, i, i == glitch));
        let slot = if i > drop_after { i + 1 } else { i };
        pts += &format!("{:.3}\n", f64::from(slot) * 1000.0 / 30.0);
    }
    (frames, pts)
}

fn h264_stream(n: usize) -> (Vec<u8>, String) {
    let aus = access_units();
    let mut pts = String::from("# timecode format v2\n");
    let mut data = Vec::new();
    for (i, au) in aus.iter().cycle().take(n).enumerate() {
        data.extend_from_slice(au);
        pts += &format!("{:.3}\n", i as f64 * 1000.0 / 30.0);
    }
    (data, pts)
}

/// A stand-in encoder: answers frame k with the fixture's access unit k
/// (cycling), one frame late, the first one's SPS/PPS in a packet of their
/// own as a driver may send them.
struct FakeEncoder {
    aus: Vec<Vec<u8>>,
    n: usize,
    held: Option<u64>,
}

fn open_fake(s: &EncSettings) -> Result<Box<dyn FrameEncoder>> {
    assert_eq!((s.width, s.height), TF, "encoder size = recorded size");
    assert!(s.bitrate > 0 && s.gop > 0);
    Ok(Box::new(FakeEncoder {
        aus: access_units(),
        n: 0,
        held: None,
    }))
}

fn open_missing(_: &EncSettings) -> Result<Box<dyn FrameEncoder>> {
    bail!("{ENCODER_NODE} does not exist (no bcm2835-codec encoder)")
}

impl FakeEncoder {
    fn packets(&mut self, pts: u64) -> Vec<EncPacket> {
        let au = self.aus[self.n % self.aus.len()].clone();
        self.n += 1;
        if self.n == 1 {
            // Split before the IDR slice: [SPS PPS] [IDR].
            let idr = (0..au.len() - 4)
                .find(|&i| au[i..i + 4] == [0, 0, 0, 1] && au[i + 4] & 0x1f == 5)
                .expect("IDR in the first access unit");
            return vec![
                EncPacket {
                    data: au[..idr].to_vec(),
                    pts_us: pts,
                    corrupt: false,
                },
                EncPacket {
                    data: au[idr..].to_vec(),
                    pts_us: pts,
                    corrupt: false,
                },
            ];
        }
        vec![EncPacket {
            data: au,
            pts_us: pts,
            corrupt: false,
        }]
    }
}

impl FrameEncoder for FakeEncoder {
    fn describe(&self) -> String {
        "fake-encoder".into()
    }

    fn encode(&mut self, i420: &[u8], pts_us: u64) -> Result<Vec<EncPacket>> {
        assert_eq!(i420.len(), (TF.0 * TF.1 * 3 / 2) as usize);
        let out = self.held.map(|p| self.packets(p)).unwrap_or_default();
        self.held = Some(pts_us);
        Ok(out)
    }

    fn finish(&mut self) -> Result<Vec<EncPacket>> {
        Ok(self
            .held
            .take()
            .map(|p| self.packets(p))
            .unwrap_or_default())
    }
}

/// Which route ran, from the info record.
fn route_of(info: &Value) -> &str {
    info["route"].as_str().unwrap_or("")
}

const WRITE: &str = "cat v.bin >&3\ncat pts.txt >&4";

#[test]
fn record_rpicam_analysis_route_finds_the_glitch_and_keeps_the_gap() {
    let _t = turn();
    let (frames, pts) = yuv_stream(TF, 60, 30, 40);
    let f = Fake::new(
        "yuv",
        &[("v.bin", &frames), ("pts.txt", pts.as_bytes())],
        WRITE,
    );
    let req = RecordRequest {
        seconds: 2.0,
        fps: Some(30.0),
        ..Default::default()
    };
    let r = record_with(
        &req,
        Some(Ok(located())),
        &f.rpicam(open_fake),
        &f.out(),
        &opts(),
    )
    .unwrap();

    // rpicam-vid was asked for raw frames of the whole view, full exposure.
    assert_eq!(f.arg("--codec").as_deref(), Some("yuv420"));
    assert_eq!(f.arg("--width").as_deref(), Some("256"));
    assert_eq!(f.arg("--height").as_deref(), Some("144"));
    assert_eq!(f.arg("--framerate").as_deref(), Some("30"));
    assert_eq!(f.arg("--shutter").as_deref(), Some("33333"));
    assert_eq!(f.arg("-t").as_deref(), Some("2000"));
    assert_eq!(f.arg("-o").as_deref(), Some("/dev/fd/3"));
    assert!(f.arg("--roi").is_none());

    // Every frame in the MP4, with its own time (one slot missing).
    assert_eq!(r.mp4.frames, 60);
    let span = r.mp4.duration_us as f64 / 1e6;
    assert!((span - 61.0 / 30.0).abs() < 0.05, "{span}");

    // The inverted frame: frame number and time as rpicam-vid stamped it.
    let g = r.report.as_ref().expect("glitch report");
    assert_eq!(g.frames, 60);
    let top = &g.events[0];
    assert_eq!(top.seq, 30, "{}", g.summary());
    assert!(top.score >= GLITCH_THRESHOLD, "{}", g.summary());
    assert!((top.t_s - 1.0).abs() < 0.01, "{}", top.t_s);
    assert_eq!(r.stills.len(), g.events.len());

    // The reply's events: worst first, frames and box set, and a contact
    // sheet (a JPEG under the cap) for the top one.
    assert_eq!(r.events.len(), g.events.len());
    assert!(r.events.windows(2).all(|w| w[0].score >= w[1].score));
    assert!(
        r.events
            .iter()
            .all(|e| e.area_box.is_some() && e.frames >= 1)
    );
    assert_eq!(r.events[0].frame, top.seq);
    assert_eq!(r.sheets[0].0, 0);
    let sheet = std::fs::read(&r.sheets[0].1).unwrap();
    assert!(sheet.len() <= crate::record::SHEET_MAX_BYTES);
    image::load_from_memory_with_format(&sheet, image::ImageFormat::Jpeg).unwrap();
    assert!(r.sheet_notes.is_empty(), "{:?}", r.sheet_notes);

    assert_eq!(
        route_of(&r.info),
        "yuv420 from rpicam-vid, analysed and encoded by tailvision"
    );
    assert_eq!(r.info["encoder"], "fake-encoder");
    assert_eq!(r.end["frames"], 60);
    assert_eq!(r.end["dropped"], 1);
    assert_eq!(r.end["analysed"], 60);
    // The stand-in's 64x48 fixture stream differs from the claimed size.
    assert!(
        r.warnings.iter().all(|w| w.starts_with("encoder stream")),
        "{:?}",
        r.warnings
    );

    let d = describe(&r);
    for want in [
        "60 frames",
        "30.00 fps (frame period 33.3 ms)",
        "no gap between exposures",
        "1 dropped by the camera",
        "frame 30 t=1.000s",
        "glitch-1.jpg",
        "- frame 30 t=1s score ",
        "/sheet-1.jpg",
    ] {
        assert!(d.contains(want), "missing {want:?} in:\n{d}");
    }
    let j: Value =
        serde_json::from_slice(&std::fs::read(r.dir.join("report.json")).unwrap()).unwrap();
    assert_eq!(j["info"]["backend"], "rpicam-vid");
    assert_eq!(j["info"]["measured_on_a_pi"], false);
}

#[test]
fn record_rpicam_video_only_route_muxes_rpicam_vids_h264() {
    let _t = turn();
    let (data, pts) = h264_stream(30);
    let f = Fake::new(
        "h264",
        &[("v.bin", &data), ("pts.txt", pts.as_bytes())],
        WRITE,
    );
    let req = RecordRequest {
        seconds: 1.0,
        analyse: false,
        full_exposure: false,
        fps: Some(30.0),
        ..Default::default()
    };
    let r = record_with(&req, None, &f.rpicam(open_missing), &f.out(), &opts()).unwrap();
    assert_eq!(f.arg("--codec").as_deref(), Some("h264"));
    assert!(f.args().iter().any(|a| a == "--inline"));
    assert!(f.arg("--bitrate").is_some() && f.arg("--intra").as_deref() == Some("30"));
    assert!(f.arg("--shutter").is_none());
    assert_eq!(f.arg("--width").as_deref(), Some("256"));
    assert_eq!((r.mp4.width, r.mp4.height, r.mp4.frames), (64, 48, 30));
    assert!((r.mp4.avg_fps - 30.0).abs() < 0.5, "{:?}", r.mp4);
    assert!(r.report.is_none());
    // The stand-in's 64x48 fixture stream differs from the claimed size.
    assert!(
        r.warnings.iter().all(|w| w.starts_with("encoder stream")),
        "{:?}",
        r.warnings
    );
    assert_eq!(route_of(&r.info), "h264 from rpicam-vid, no analysis");
    let d = describe(&r);
    assert!(d.contains("glitch analysis: none"), "{d}");
    assert!(d.contains("30 frames, 0 dropped by the camera"), "{d}");
}

#[test]
fn record_rpicam_without_an_encoder_records_video_and_says_why_there_is_no_analysis() {
    let _t = turn();
    let (data, pts) = h264_stream(20);
    // Raw frames would be wrong here: the stand-in only has H.264 to give.
    let f = Fake::new(
        "noenc",
        &[("v.bin", &data), ("pts.txt", pts.as_bytes())],
        "case \"$*\" in *yuv420*) exit 3;; esac\ncat v.bin >&3\ncat pts.txt >&4",
    );
    let req = RecordRequest {
        seconds: 1.0,
        ..Default::default()
    };
    let r = record_with(
        &req,
        Some(Ok(located())),
        &f.rpicam(open_missing),
        &f.out(),
        &opts(),
    )
    .unwrap();
    assert_eq!(f.arg("--codec").as_deref(), Some("h264"));
    assert_eq!(r.mp4.frames, 20);
    assert!(r.report.is_none());
    let d = describe(&r);
    assert!(
        d.contains(
            "warning: no glitch analysis: the Pi's V4L2 H.264 encoder could not be used \
             (/dev/video11 does not exist (no bcm2835-codec encoder))"
        ),
        "{d}"
    );
    assert!(d.contains("glitch analysis: none"), "{d}");
}

#[test]
fn record_rpicam_single_core_pi_records_smaller_and_says_so() {
    let _t = turn();
    let size = (640, 360);
    let (frames, pts) = yuv_stream(size, 6, 99, 99);
    let f = Fake::new(
        "zero",
        &[("v.bin", &frames), ("pts.txt", pts.as_bytes())],
        WRITE,
    );
    fn open_640(s: &EncSettings) -> Result<Box<dyn FrameEncoder>> {
        assert_eq!((s.width, s.height), (640, 360));
        Ok(Box::new(FakeEncoder {
            aus: access_units(),
            n: 0,
            held: None,
        }))
    }
    // FakeEncoder checks the test frame size; this one gets 640x360.
    struct Sized(Box<dyn FrameEncoder>);
    impl FrameEncoder for Sized {
        fn describe(&self) -> String {
            self.0.describe()
        }
        fn encode(&mut self, i420: &[u8], pts_us: u64) -> Result<Vec<EncPacket>> {
            assert_eq!(i420.len(), 640 * 360 * 3 / 2);
            self.0
                .encode(&vec![0; (TF.0 * TF.1 * 3 / 2) as usize], pts_us)
        }
        fn finish(&mut self) -> Result<Vec<EncPacket>> {
            self.0.finish()
        }
    }
    fn open_zero(s: &EncSettings) -> Result<Box<dyn FrameEncoder>> {
        Ok(Box::new(Sized(open_640(s)?)))
    }
    let rec = Rpicam {
        cores: 1,
        frame: FRAME,
        ..f.rpicam(open_zero)
    };
    let req = RecordRequest {
        fps: Some(30.0),
        seconds: 1.0,
        ..Default::default()
    };
    let r = record_with(&req, Some(Ok(located())), &rec, &f.out(), &opts()).unwrap();
    assert_eq!(f.arg("--width").as_deref(), Some("640"));
    assert_eq!(f.arg("--height").as_deref(), Some("360"));
    assert_eq!(r.end["analysed"], 6);
    let d = describe(&r);
    assert!(
        d.contains("warning: recorded at 640x360 instead of 1280x720: with glitch analysis"),
        "{d}"
    );
    assert!(d.contains("this 1-core Pi"), "{d}");
}

#[test]
fn record_rpicam_crop_asks_for_the_screen_box() {
    let _t = turn();
    let (data, pts) = h264_stream(10);
    let f = Fake::new(
        "crop",
        &[("v.bin", &data), ("pts.txt", pts.as_bytes())],
        WRITE,
    );
    let rec = Rpicam {
        frame: FRAME,
        ..f.rpicam(open_missing)
    };
    let req = RecordRequest {
        seconds: 1.0,
        crop: true,
        analyse: false,
        fps: Some(120.0),
        ..Default::default()
    };
    let r = record_with(&req, Some(Ok(located())), &rec, &f.out(), &opts()).unwrap();
    let roi: Vec<f32> = f
        .arg("--roi")
        .expect("--roi")
        .split(',')
        .map(|v| v.parse().unwrap())
        .collect();
    // The middle half plus the 5 % margin.
    assert!(
        (roi[0] - 0.225).abs() < 0.01 && (roi[2] - 0.55).abs() < 0.01,
        "{roi:?}"
    );
    // The box scaled up to fill 1280x720, aspect kept.
    let (w, h): (u32, u32) = (
        f.arg("--width").unwrap().parse().unwrap(),
        f.arg("--height").unwrap().parse().unwrap(),
    );
    assert!(w <= 1280 && h <= 720 && (w == 1280 || h >= 718), "{w}x{h}");
    // 120 fps is beyond the full-view mode: clamped, and the reply says so.
    assert_eq!(f.arg("--framerate").as_deref(), Some("56"));
    assert_eq!(r.info["fps_clamped"], true);
    let d = describe(&r);
    assert!(
        d.contains("the requested 120.0 fps clamped to the mode's maximum 56.00"),
        "{d}"
    );
}

#[test]
fn record_rpicam_missing_program_says_recording_needs_rpicam_vid() {
    let _t = turn();
    let f = Fake::new("missing", &[], "exit 0");
    let rec = Rpicam {
        program: "/nonexistent/rpicam-vid".into(),
        ..f.rpicam(open_fake)
    };
    let req = RecordRequest {
        seconds: 1.0,
        analyse: false,
        ..Default::default()
    };
    let e = record_with(&req, None, &rec, &f.out(), &opts()).unwrap_err();
    let msg = format!("{e:#}");
    assert!(
        msg.contains("recording needs rpicam-vid (rpicam-apps), which is not installed"),
        "{msg}"
    );
    // Nothing is left behind.
    let left = std::fs::read_dir(f.out()).map_or(0, |d| d.count());
    assert_eq!(left, 0);
}

#[test]
fn record_rpicam_failing_program_reports_its_message() {
    let _t = turn();
    let f = Fake::new(
        "fail",
        &[],
        "echo 'ERROR: *** no cameras available ***' >&2\nexit 1",
    );
    let req = RecordRequest {
        seconds: 1.0,
        analyse: false,
        ..Default::default()
    };
    let e = record_with(&req, None, &f.rpicam(open_fake), &f.out(), &opts()).unwrap_err();
    let msg = format!("{e:#}");
    assert!(msg.contains("no video recorded"), "{msg}");
    assert!(msg.contains("no cameras available"), "{msg}");
    assert!(msg.contains("the camera is free again"), "{msg}");
}

#[test]
fn record_rpicam_frame_rate_and_sizes() {
    assert_eq!(frame_rate(None), (56.0, None, false));
    assert_eq!(frame_rate(Some(50.0)), (50.0, Some(50.0), false));
    assert_eq!(frame_rate(Some(120.0)), (56.0, Some(120.0), true));
    assert_eq!(frame_rate(Some(f32::NAN)).0, 56.0);

    // Whole view: 1280x720 on a Zero 2 W at 30 fps, 640x360 on a Zero W.
    assert_eq!(
        output_size(None, FRAME, Route::Analysis, 30.0, 4),
        ((1280, 720), false)
    );
    assert_eq!(
        output_size(None, FRAME, Route::Analysis, 30.0, 1),
        ((640, 360), true)
    );
    // Faster: smaller still, width a multiple of 64, aspect kept.
    let ((w, h), limited) = output_size(None, FRAME, Route::Analysis, 56.0, 1);
    assert!(limited && w % 64 == 0 && w < 640, "{w}x{h}");
    assert!((w as f32 / h as f32 - 16.0 / 9.0).abs() < 0.05, "{w}x{h}");
    // Video only: no budget.
    assert_eq!(
        output_size(None, FRAME, Route::VideoOnly, 56.0, 1),
        ((1280, 720), false)
    );
    // A cropped box of 4:3 fills the frame's height.
    let ((w, h), _) = output_size(
        Some([0.25, 0.25, 0.3, 0.4]),
        FRAME,
        Route::VideoOnly,
        30.0,
        4,
    );
    assert_eq!(h, 720);
    assert!((w as f32 / h as f32 - (0.3 * 1280.0) / (0.4 * 720.0)).abs() < 0.01);
}

#[test]
fn record_rpicam_lays_out_frames_for_a_padded_encoder_buffer() {
    let (w, h) = (64usize, 6usize);
    let src: Vec<u8> = (0..w * h * 3 / 2).map(|i| (i % 251) as u8).collect();
    // Unpadded: a straight copy.
    let mut dst = vec![0u8; src.len()];
    assert_eq!(
        lay_out_i420(&src, w, h, w, src.len(), &mut dst).unwrap(),
        src.len()
    );
    assert_eq!(dst, src);
    // Stride 96, height padded to 16 lines.
    let (stride, rows) = (96usize, 16usize);
    let size = stride * rows * 3 / 2;
    let mut dst = vec![0u8; size];
    assert_eq!(
        lay_out_i420(&src, w, h, stride, size, &mut dst).unwrap(),
        size
    );
    for y in 0..h {
        assert_eq!(&dst[y * stride..y * stride + w], &src[y * w..(y + 1) * w]);
    }
    let (cw, ch) = (w / 2, h / 2);
    let u = stride * rows;
    let v = u + (stride / 2) * (rows / 2);
    for y in 0..ch {
        let us = w * h + y * cw;
        assert_eq!(
            &dst[u + y * stride / 2..u + y * stride / 2 + cw],
            &src[us..us + cw]
        );
        let vs = w * h + cw * ch + y * cw;
        assert_eq!(
            &dst[v + y * stride / 2..v + y * stride / 2 + cw],
            &src[vs..vs + cw]
        );
    }
    assert!(lay_out_i420(&src, w, h, stride, size, &mut vec![0; size - 1]).is_err());
    assert!(lay_out_i420(&src[1..], w, h, w, src.len(), &mut vec![0; size]).is_err());
}

#[test]
fn record_rpicam_joins_header_packets_and_numbers_frames() {
    let mut j = AuJoiner::default();
    let mut got = Vec::new();
    let mut sink = |e: RecEvent| {
        if let RecEvent::AccessUnit { seq, pts_us, data } = e {
            got.push((seq, pts_us, data));
        }
        Ok(())
    };
    j.sent(0, 0);
    j.sent(33_333, 2);
    let pkt = |d: &[u8], t| EncPacket {
        data: d.to_vec(),
        pts_us: t,
        corrupt: false,
    };
    j.take(
        pkt(&[0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2], 0),
        &mut sink,
    )
    .unwrap();
    j.take(pkt(&[0, 0, 0, 1, 0x65, 0x88], 0), &mut sink)
        .unwrap();
    j.take(pkt(&[0, 0, 0, 1, 0x41, 0x9a], 33_333), &mut sink)
        .unwrap();
    let e = j
        .take(pkt(&[0, 0, 0, 1, 0x41, 0x9a], 7), &mut sink)
        .unwrap_err();
    assert!(e.to_string().contains("never given"), "{e}");
    assert_eq!(got.len(), 2);
    assert_eq!(
        got[0],
        (
            0,
            0,
            vec![
                0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2, 0, 0, 0, 1, 0x65, 0x88
            ]
        )
    );
    assert_eq!((got[1].0, got[1].1), (2, 33_333));
}

#[test]
fn record_rpicam_frame_rate_ignores_zero_and_infinite_requests() {
    // Not a usable request: the default, not clamped.
    assert_eq!(frame_rate(Some(0.0)), (56.0, Some(0.0), false));
    assert_eq!(frame_rate(Some(-3.0)), (56.0, Some(-3.0), false));
    assert_eq!(
        frame_rate(Some(f32::INFINITY)),
        (56.0, Some(f32::INFINITY), false)
    );
    // The smallest request is kept, a request at the limit is not "clamped".
    assert_eq!(frame_rate(Some(1.0)).0, 1.0);
    assert_eq!(frame_rate(Some(0.5)).0, 1.0);
    assert_eq!(frame_rate(Some(56.0)), (56.0, Some(56.0), false));
}

#[test]
fn record_rpicam_output_size_fits_a_wide_box_by_its_width() {
    // Half the height, all the width: the width limits the scale.
    let (size, limited) = output_size(Some([0.0, 0.0, 1.0, 0.5]), FRAME, Route::VideoOnly, 30.0, 4);
    assert_eq!((size, limited), ((1280, 360), false));
    // A tall box is limited by its height.
    let (size, _) = output_size(Some([0.0, 0.0, 0.5, 1.0]), FRAME, Route::VideoOnly, 30.0, 4);
    assert_eq!(size, (640, 720));
}

#[test]
fn record_rpicam_analysis_region_is_relative_to_the_recorded_box() {
    let plan = |roi, analysis| Plan {
        seconds: 1.0,
        fps: None,
        fast: None,
        roi,
        analysis,
        analysis_max: (64, 64),
        full_exposure: false,
        lock_args: vec![],
        extra_args: vec![],
        limit: None,
        grace: Duration::from_millis(100),
    };
    // The box starts at (320, 360) of the 1280x720 frame and is 640x180.
    let (reg, coord) = analysis_region(
        &plan(Some([0.25, 0.5, 0.5, 0.25]), Some([400, 400, 100, 50])),
        FRAME,
    )
    .unwrap();
    assert_eq!(coord, (640, 180));
    match reg {
        Region::Rect(r) => assert_eq!(r, [80.0, 40.0, 180.0, 90.0]),
        other => panic!("{other:?}"),
    }
    // No roi: the whole frame, the analysis box unmoved.
    let (reg, coord) = analysis_region(&plan(None, Some([10, 20, 30, 40])), FRAME).unwrap();
    assert_eq!(coord, FRAME);
    match reg {
        Region::Rect(r) => assert_eq!(r, [10.0, 20.0, 40.0, 60.0]),
        other => panic!("{other:?}"),
    }
    assert!(analysis_region(&plan(None, None), FRAME).is_none());
}

#[test]
fn record_rpicam_lays_out_a_frame_with_only_one_kind_of_padding() {
    let (w, h) = (64usize, 6usize);
    let src: Vec<u8> = (0..w * h * 3 / 2).map(|i| (i % 251) as u8).collect();
    // Rows as wide as the frame, but the buffer holds 16 lines.
    let size = w * 16 * 3 / 2;
    let mut dst = vec![0u8; size];
    assert_eq!(lay_out_i420(&src, w, h, w, size, &mut dst).unwrap(), size);
    assert_eq!(&dst[..w * h], &src[..w * h]);
    let (u_dst, u_src) = (w * 16, w * h);
    assert_eq!(&dst[u_dst..u_dst + w / 2], &src[u_src..u_src + w / 2]);
    // Wider rows, no extra lines.
    let (stride, size) = (96usize, 96 * h * 3 / 2);
    let mut dst = vec![0u8; size];
    assert_eq!(
        lay_out_i420(&src, w, h, stride, size, &mut dst).unwrap(),
        size
    );
    assert_eq!(&dst[stride..stride + w], &src[w..2 * w]);
    let u_dst = stride * h;
    assert_eq!(&dst[u_dst..u_dst + w / 2], &src[u_src..u_src + w / 2]);
}

#[test]
fn record_rpicam_open_v4l2_says_when_there_is_no_encoder_node() {
    if std::path::Path::new(ENCODER_NODE).exists() {
        return; // a board with the node: this is not the host case
    }
    let s = EncSettings {
        width: 256,
        height: 144,
        fps: 30.0,
        bitrate: 1_000_000,
        gop: 30,
        level: "4.1",
    };
    let e = open_v4l2(&s).err().expect("no node, no encoder");
    assert!(e.to_string().contains("does not exist"), "{e}");
}

fn plain_plan(seconds: f32, analysis: Option<[u32; 4]>) -> Plan {
    Plan {
        seconds,
        fps: Some(30.0),
        fast: None,
        roi: None,
        analysis,
        analysis_max: (128, 72),
        full_exposure: false,
        lock_args: vec![],
        extra_args: vec![],
        limit: Some(Duration::from_secs(30)),
        grace: Duration::from_millis(500),
    }
}

/// Runs `r` on `plan`; the events it sent and how it ended.
fn run_events(r: &Rpicam, plan: &Plan) -> (Vec<RecEvent>, RunEnd) {
    let mut events = Vec::new();
    let end = r
        .run(plan, &mut |e| {
            events.push(e);
            Ok(())
        })
        .unwrap();
    (events, end)
}

fn end_of(events: &[RecEvent]) -> Option<&Value> {
    events.iter().find_map(|e| match e {
        RecEvent::End(v) => Some(v),
        _ => None,
    })
}

#[test]
fn record_rpicam_names_its_program() {
    let r = Rpicam::new("my-rpicam-vid");
    assert_eq!(r.name(), "my-rpicam-vid");
}

#[test]
fn record_rpicam_end_counts_dropped_and_estimated_frames() {
    let _t = turn();
    // 10 access units; the slot after unit 4 is missing (one dropped frame)
    // and the timestamp file stops after 8 lines (two times estimated).
    let aus = access_units();
    let mut data = Vec::new();
    let mut pts = String::from("# timecode format v2\n");
    for i in 0..10u32 {
        data.extend_from_slice(&aus[i as usize % aus.len()]);
        let slot = if i > 4 { i + 1 } else { i };
        if i < 8 {
            pts += &format!("{:.3}\n", f64::from(slot) * 1000.0 / 30.0);
        }
    }
    let f = Fake::new(
        "counts",
        &[("v.bin", &data), ("pts.txt", pts.as_bytes())],
        WRITE,
    );
    // No limit: the recorder is never counted as hung.
    let mut plan = plain_plan(1.0, None);
    plan.limit = None;
    let (events, end) = run_events(&f.rpicam(open_missing), &plan);
    assert!(end.stream.is_ok() && !end.timed_out, "{:?}", end.stream);
    let e = end_of(&events).expect("End");
    assert_eq!(e["frames"], 10, "{e}");
    assert_eq!(e["dropped"], 1, "{e}");
    assert_eq!(e["estimated_times"], 2, "{e}");
    assert_eq!(e["encoder_errors"], 0, "{e}");
    assert_eq!(e["corrupt_frames"], 0, "{e}");
    let w = e["warnings"].as_array().unwrap();
    assert_eq!(w.len(), 1, "{e}");
    let w = w[0].as_str().unwrap();
    assert!(w.starts_with("2 frame times were missing"), "{w}");
    assert!(w.contains("estimated at 30 fps"), "{w}");
    // A unit's number counts the frames dropped before it.
    let seqs: Vec<u32> = events
        .iter()
        .filter_map(|e| match e {
            RecEvent::AccessUnit { seq, .. } => Some(*seq),
            _ => None,
        })
        .collect();
    assert_eq!(seqs, [0, 1, 2, 3, 4, 6, 7, 8, 9, 10], "{seqs:?}");
}

/// Fails its first `FAIL` frames, then answers like [`FakeEncoder`]; with
/// `CORRUPT` every packet is flagged.
struct Flaky<const FAIL: u32, const CORRUPT: bool> {
    inner: FakeEncoder,
    calls: u32,
}

impl<const FAIL: u32, const CORRUPT: bool> FrameEncoder for Flaky<FAIL, CORRUPT> {
    fn describe(&self) -> String {
        "flaky-encoder".into()
    }

    fn encode(&mut self, i420: &[u8], pts_us: u64) -> Result<Vec<EncPacket>> {
        self.calls += 1;
        if self.calls <= FAIL {
            bail!("no free input buffer");
        }
        let mut out = self.inner.encode(i420, pts_us)?;
        out.iter_mut().for_each(|p| p.corrupt = CORRUPT);
        Ok(out)
    }

    fn finish(&mut self) -> Result<Vec<EncPacket>> {
        let mut out = self.inner.finish()?;
        out.iter_mut().for_each(|p| p.corrupt = CORRUPT);
        Ok(out)
    }
}

fn open_flaky<const FAIL: u32, const CORRUPT: bool>(
    _: &EncSettings,
) -> Result<Box<dyn FrameEncoder>> {
    Ok(Box::new(Flaky::<FAIL, CORRUPT> {
        inner: FakeEncoder {
            aus: access_units(),
            n: 0,
            held: None,
        },
        calls: 0,
    }))
}

fn flaky_run(
    name: &str,
    open: OpenEncoder,
    body: &str,
    frames: u32,
) -> (Vec<RecEvent>, RunEnd, Fake) {
    let (data, pts) = yuv_stream(TF, frames, 1000, 1000);
    let f = Fake::new(name, &[("v.bin", &data), ("pts.txt", pts.as_bytes())], body);
    let plan = plain_plan(2.0, Some([64, 36, 128, 72]));
    let (events, end) = run_events(&f.rpicam(open), &plan);
    (events, end, f)
}

#[test]
fn record_rpicam_a_few_refused_frames_are_counted_and_reset_the_run() {
    let _t = turn();
    let (events, end, _f) = flaky_run("refuse3", open_flaky::<3, false>, WRITE, 20);
    assert!(end.stream.is_ok(), "{:?}", end.stream);
    let e = end_of(&events).expect("End");
    assert_eq!(e["encoder_errors"], 3, "{e}");
    assert_eq!(e["frames"], 20, "{e}");
    assert_eq!(e["analysed"], 20, "{e}");
    let w = e["warnings"].as_array().unwrap();
    assert_eq!(w.len(), 1, "{e}");
    assert!(
        w[0].as_str()
            .unwrap()
            .starts_with("the encoder refused 3 frames"),
        "{e}"
    );
    // Nine in a row is still tolerated.
    let (events, end, _f) = flaky_run("refuse9", open_flaky::<9, false>, WRITE, 20);
    assert!(end.stream.is_ok(), "{:?}", end.stream);
    assert_eq!(end_of(&events).unwrap()["encoder_errors"], 9);
}

#[test]
fn record_rpicam_ten_refused_frames_in_a_row_stop_the_recording() {
    let _t = turn();
    let (events, end, _f) = flaky_run("refuse10", open_flaky::<10, false>, WRITE, 20);
    let e = end.stream.expect_err("ten refusals in a row");
    assert!(
        format!("{e:#}").contains("refused 10 frames in a row"),
        "{e:#}"
    );
    // The error is not replaced by a clean End.
    assert!(end_of(&events).is_none());
}

#[test]
fn record_rpicam_flagged_packets_are_counted_as_corrupt() {
    let _t = turn();
    let (events, end, _f) = flaky_run("corrupt", open_flaky::<0, true>, WRITE, 6);
    assert!(end.stream.is_ok(), "{:?}", end.stream);
    let e = end_of(&events).expect("End");
    assert_eq!(e["corrupt_frames"], 6, "{e}");
    let w = e["warnings"].as_array().unwrap();
    assert_eq!(w.len(), 1, "{e}");
    assert!(
        w[0].as_str()
            .unwrap()
            .starts_with("the encoder flagged 6 frames"),
        "{e}"
    );
}

#[test]
fn record_rpicam_a_hung_recorder_ends_without_totals() {
    let _t = turn();
    let (data, pts) = h264_stream(3);
    let f = Fake::new(
        "hung",
        &[("v.bin", &data), ("pts.txt", pts.as_bytes())],
        // Writes its frames, then outstays the recording; stops on SIGINT.
        "trap 'exit 0' INT\ncat v.bin >&3\ncat pts.txt >&4\nwhile :; do sleep 0.05; done",
    );
    let mut plan = plain_plan(0.2, None);
    plan.limit = Some(Duration::from_millis(1500));
    let (events, end) = run_events(&f.rpicam(open_missing), &plan);
    assert!(end.timed_out, "hung must be reported");
    assert!(end_of(&events).is_none(), "no totals for a hung recorder");
}

#[test]
fn record_rpicam_an_unknown_encoder_frame_time_is_an_error() {
    let mut j = AuJoiner::default();
    let got = std::cell::RefCell::new(Vec::new());
    let mut sink = |e: RecEvent| {
        if let RecEvent::AccessUnit { seq, .. } = e {
            got.borrow_mut().push(seq);
        }
        Ok(())
    };
    let slice = |t, corrupt| EncPacket {
        data: vec![0, 0, 0, 1, 0x41, 0x9a],
        pts_us: t,
        corrupt,
    };
    // Frames 0 and 1 were never answered: the packet for frame 2 skips them.
    j.sent(0, 0);
    j.sent(33_333, 1);
    j.sent(66_666, 2);
    j.take(slice(66_666, true), &mut sink).unwrap();
    assert_eq!(*got.borrow(), [2]);
    assert_eq!(j.corrupt, 1);
    // A header-only packet flagged corrupt is not a corrupt frame.
    let sps = EncPacket {
        data: vec![0, 0, 0, 1, 0x67, 1],
        pts_us: 0,
        corrupt: true,
    };
    j.take(sps, &mut sink).unwrap();
    assert_eq!(j.corrupt, 1);
    // A time earlier than the oldest frame waiting is not that frame.
    j.sent(100_000, 5);
    assert!(j.take(slice(50_000, false), &mut sink).is_err());
    assert_eq!(*got.borrow(), [2]);
}

#[test]
fn record_rpicam_lays_out_an_empty_frame_without_dividing_by_zero() {
    assert_eq!(lay_out_i420(&[], 0, 0, 0, 0, &mut []).unwrap(), 0);
}

#[test]
fn record_rpicam_without_a_limit_a_slow_recorder_is_not_hung() {
    let _t = turn();
    let (data, pts) = h264_stream(3);
    let f = Fake::new(
        "slow",
        &[("v.bin", &data), ("pts.txt", pts.as_bytes())],
        // Outstays the 0.2 s recording by seconds before it writes.
        "sleep 1.5\ncat v.bin >&3\ncat pts.txt >&4",
    );
    let mut plan = plain_plan(0.2, None);
    plan.limit = None;
    let (events, end) = run_events(&f.rpicam(open_missing), &plan);
    assert!(!end.timed_out && end.stream.is_ok(), "{:?}", end.stream);
    assert_eq!(end_of(&events).expect("End")["frames"], 3);
}
