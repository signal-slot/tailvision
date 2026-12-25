//! What each board and backend can record: the sensor modes (IMX708 Wide),
//! how a mode is picked from a requested fps / resolution, and the plain
//! "cannot record" texts that go verbatim into the `record` tool reply.
//!
//! Numbers marked `measured: false` come from the sensor's driver mode list
//! or from research, not from a run on that board; only values seen on a
//! unit are `measured: true`.

use crate::board::Board;
use crate::capture::Backend;

/// The recording route a board/backend pair uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// `cvi-still` video mode, SG2002 CVI VENC hardware H.264.
    CviVenc,
    /// `rpicam-vid`, the Pi's hardware H.264 encoder.
    RpicamVid,
}

#[allow(dead_code)] // mode table: the record path uses sensor_modes.rs
/// How a mode gets its field of view from the full sensor array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fov {
    /// Whole array, full resolution.
    Full,
    /// 2x2 binned, whole field of view kept.
    Binned,
    /// Binned and cropped: a narrower field of view.
    Cropped,
}

#[allow(dead_code)] // mode table: the record path uses sensor_modes.rs
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SensorMode {
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    /// Highest frame rate the mode is known/expected to deliver.
    pub max_fps: f32,
    /// Whether exposure can cover the whole frame interval (no gap between
    /// exposures that could hide a 16 ms event).
    pub full_interval_exposure: bool,
    pub fov: Fov,
    pub note: &'static str,
    /// True only if `max_fps` was seen on a real unit.
    pub measured: bool,
}

impl SensorMode {
    #[allow(dead_code)] // mode table: the record path uses sensor_modes.rs
    pub fn frame_interval_ms(&self) -> f32 {
        1000.0 / self.max_fps
    }
}

#[allow(dead_code)] // mode table: the record path uses sensor_modes.rs
/// IMX708 modes on the LicheeRV Nano through cvi-still.
pub const LICHEE_IMX708: &[SensorMode] = &[
    SensorMode {
        name: "2304x1296 binned",
        width: 2304,
        height: 1296,
        max_fps: 56.0,
        full_interval_exposure: true,
        fov: Fov::Binned,
        note: "full field of view; ~56 fps seen on tailvision-01; exposure vs. frame interval in video mode not yet measured on every unit",
        measured: true,
    },
    SensorMode {
        name: "4608x2592 full",
        width: 4608,
        height: 2592,
        max_fps: 14.0,
        full_interval_exposure: true,
        fov: Fov::Full,
        note: "full resolution at a low rate; the SG2002 pipeline/encoder may deliver less than the sensor's rate",
        measured: false,
    },
];

#[allow(dead_code)] // mode table: the record path uses sensor_modes.rs
/// IMX708 modes rpicam-vid exposes on the Pi Zero W / Zero 2 W.
pub const PI_IMX708: &[SensorMode] = &[
    SensorMode {
        name: "1536x864 cropped",
        width: 1536,
        height: 864,
        max_fps: 120.0,
        full_interval_exposure: true,
        fov: Fov::Cropped,
        note: "binned and cropped, narrower field of view; the Zero's CSI/encoder may not sustain 120 fps",
        measured: false,
    },
    SensorMode {
        name: "2304x1296 binned",
        width: 2304,
        height: 1296,
        max_fps: 56.0,
        full_interval_exposure: true,
        fov: Fov::Binned,
        note: "full field of view; the Pi's H.264 encoder limit may lower the rate on a Zero",
        measured: false,
    },
    SensorMode {
        name: "4608x2592 full",
        width: 4608,
        height: 2592,
        max_fps: 14.0,
        full_interval_exposure: true,
        fov: Fov::Full,
        note: "full resolution, low rate; likely beyond the hardware encoder on a Zero",
        measured: false,
    },
];

#[allow(dead_code)] // mode table: the record path uses sensor_modes.rs
pub fn modes(route: Route) -> &'static [SensorMode] {
    match route {
        Route::CviVenc => LICHEE_IMX708,
        Route::RpicamVid => PI_IMX708,
    }
}

#[allow(dead_code)] // mode table: the record path uses sensor_modes.rs
/// What the caller wants; `None` means "no preference".
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ModeRequest {
    pub fps: Option<f32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[allow(dead_code)] // mode table: the record path uses sensor_modes.rs
/// Result of picking a mode. `fps` is what to ask for (never above the
/// mode's maximum); `fps_clamped` says the request could not be met.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Selected {
    pub mode: SensorMode,
    pub fps: f32,
    pub fps_clamped: bool,
}

#[allow(dead_code)] // mode table: the record path uses sensor_modes.rs
/// Pick a mode. With an fps request: the mode with the *largest* resolution
/// whose max fps reaches it; if none does, the fastest mode (fps clamped).
/// With a resolution request (width and/or height, minimum): the mode with
/// the *highest fps* that still has at least that many pixels across; if
/// none is big enough, the largest one. With both, the fps wins when a mode
/// satisfies both, else fps takes priority (a one-frame glitch needs frame
/// rate first). With neither: the fastest mode that keeps the whole field
/// of view (not `Cropped`), else the fastest.
pub fn select_mode(route: Route, req: ModeRequest) -> Selected {
    let all = modes(route);
    let area = |m: &SensorMode| m.width as u64 * m.height as u64;
    let big_enough = |m: &&SensorMode| {
        req.width.is_none_or(|w| m.width >= w) && req.height.is_none_or(|h| m.height >= h)
    };
    let fastest = |it: &mut dyn Iterator<Item = &'static SensorMode>| {
        it.max_by(|a, b| a.max_fps.total_cmp(&b.max_fps))
    };
    let largest = |it: &mut dyn Iterator<Item = &'static SensorMode>| it.max_by_key(|m| area(m));

    let chosen: &SensorMode = match req.fps {
        Some(f) => {
            let fast_enough = |m: &&SensorMode| m.max_fps >= f;
            // Among modes reaching f, prefer one meeting the size too, then the biggest.
            largest(&mut all.iter().filter(fast_enough).filter(big_enough))
                .or_else(|| largest(&mut all.iter().filter(fast_enough)))
                .or_else(|| fastest(&mut all.iter()))
                .expect("mode tables are not empty")
        }
        None if req.width.is_some() || req.height.is_some() => {
            fastest(&mut all.iter().filter(big_enough))
                .or_else(|| largest(&mut all.iter()))
                .expect("mode tables are not empty")
        }
        None => fastest(&mut all.iter().filter(|m| m.fov != Fov::Cropped))
            .or_else(|| fastest(&mut all.iter()))
            .expect("mode tables are not empty"),
    };
    let want = req.fps.unwrap_or(chosen.max_fps);
    Selected {
        mode: *chosen,
        fps: want.min(chosen.max_fps),
        fps_clamped: want > chosen.max_fps,
    }
}

// ---- unsupported cases, in plain language (verbatim in the tool reply) ----

pub const MSG_V4L2_USB: &str = "Recording is not available with a USB (V4L2) camera: \
tailvision records only from the CSI camera, because that is where the board's hardware \
H.264 encoder is wired in. Use take_screenshot for still images instead.";

pub const MSG_NO_HW_ENCODER: &str = "Recording is not available with this camera backend: \
it has no hardware H.264 encoder here, and encoding in software would use up the board's \
memory and CPU and drop frames, which would hide the very glitches recording is for.";

pub const MSG_RPICAM_VID_MISSING: &str = "Recording is not available: the rpicam-vid program \
is not installed on this Raspberry Pi (it comes with the rpicam-apps package). Install \
rpicam-apps, or use take_screenshot for still images.";

pub const MSG_CVI_STILL_MISSING: &str = "Recording is not available: the cvi-still program \
with video mode is not installed on this LicheeRV Nano. Update the unit with the current \
lichee install script, or use take_screenshot for still images.";

pub const MSG_BOARD_UNKNOWN: &str = "Recording is not available: tailvision could not tell \
which board it is running on (it knows the LicheeRV Nano and the Raspberry Pi), so it does \
not know which hardware encoder to use. Use take_screenshot for still images.";

/// Which "cannot record" case applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsupported {
    V4l2Usb,
    NoHwEncoder,
    RpicamVidMissing,
    CviStillMissing,
    BoardUnknown,
}

impl Unsupported {
    pub fn message(self) -> &'static str {
        match self {
            Unsupported::V4l2Usb => MSG_V4L2_USB,
            Unsupported::NoHwEncoder => MSG_NO_HW_ENCODER,
            Unsupported::RpicamVidMissing => MSG_RPICAM_VID_MISSING,
            Unsupported::CviStillMissing => MSG_CVI_STILL_MISSING,
            Unsupported::BoardUnknown => MSG_BOARD_UNKNOWN,
        }
    }
}

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

/// Decide the recording route for a board and backend. `tool_present` says
/// whether the recorder program (`rpicam-vid` on a Pi, `cvi-still` on a
/// LicheeRV) was found; the caller checks that.
pub fn route_for(
    board: Board,
    backend: &Backend,
    tool_present: bool,
) -> Result<Route, Unsupported> {
    if matches!(backend, Backend::V4l2) {
        return Err(Unsupported::V4l2Usb);
    }
    match board {
        Board::RaspberryPi if tool_present => Ok(Route::RpicamVid),
        Board::RaspberryPi => Err(Unsupported::RpicamVidMissing),
        Board::LicheeRvNano if tool_present => Ok(Route::CviVenc),
        Board::LicheeRvNano => Err(Unsupported::CviStillMissing),
        Board::Other => Err(Unsupported::BoardUnknown),
    }
}

/// Device nodes that show the SG2002 CVI VENC kernel driver is loaded.
/// cvi-still reaches VENC through the vendor user-space libraries and opens
/// no node itself, so these names are the vendor driver's: any one present
/// counts. `cvi_vc_enc0` is the one seen on tailvision-02
/// (docs/recording-check.md: `cvi_vc_enc0` … `cvi_vc_enc8`); the others are
/// assumed, not confirmed on a unit.
pub const CVI_VENC_NODES: &[&str] = &[
    "dev/cvi_vc_enc0",
    "dev/cvi-vc-dev",
    "dev/cvi-venc",
    "dev/cvi_vc_drv",
];

/// Is a hardware H.264 encoder visible under `root` (`/` on a real board;
/// a fake tree in tests)? Pi: a V4L2 device whose sysfs name contains
/// "encode" (bcm2835-codec-encode), else `dev/video11`. LicheeRV: one of
/// [`CVI_VENC_NODES`]. Other boards: false.
pub fn hw_encoder_present(board: Board, root: &std::path::Path) -> bool {
    match board {
        Board::RaspberryPi => {
            let named = std::fs::read_dir(root.join("sys/class/video4linux"))
                .into_iter()
                .flatten()
                .flatten()
                .any(|e| {
                    std::fs::read_to_string(e.path().join("name"))
                        .is_ok_and(|n| n.to_ascii_lowercase().contains("encode"))
                });
            named || root.join("dev/video11").exists()
        }
        Board::LicheeRvNano => CVI_VENC_NODES.iter().any(|n| root.join(n).exists()),
        Board::Other => false,
    }
}

/// Like [`route_for`], and also `NoHwEncoder` when the recorder program is
/// there but `encoder_present` is false. Pass
/// `hw_encoder_present(board, Path::new("/"))` on a real board.
pub fn route_for_with(
    board: Board,
    backend: &Backend,
    tool_present: bool,
    encoder_present: bool,
) -> Result<Route, Unsupported> {
    let route = route_for(board, backend, tool_present)?;
    if encoder_present {
        Ok(route)
    } else {
        Err(Unsupported::NoHwEncoder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn csi() -> Backend {
        Backend::Csi {
            settle: Duration::ZERO,
            autofocus: false,
            lock: None,
            extra_args: vec![],
        }
    }

    #[test]
    fn tables_are_sane() {
        for r in [Route::CviVenc, Route::RpicamVid] {
            assert!(!modes(r).is_empty());
            for m in modes(r) {
                assert!(m.max_fps > 0.0 && m.width > 0 && m.height > 0);
                assert!(m.frame_interval_ms() > 0.0);
            }
        }
        assert!(LICHEE_IMX708[0].measured && !LICHEE_IMX708[1].measured);
        assert!(PI_IMX708.iter().all(|m| !m.measured));
    }

    #[test]
    fn fps_request_picks_largest_mode_that_reaches_it() {
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                fps: Some(50.0),
                ..Default::default()
            },
        );
        assert_eq!(s.mode.width, 2304);
        assert_eq!(s.fps, 50.0);
        assert!(!s.fps_clamped);
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                fps: Some(100.0),
                ..Default::default()
            },
        );
        assert_eq!(s.mode.width, 1536);
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                fps: Some(10.0),
                ..Default::default()
            },
        );
        assert_eq!(s.mode.width, 4608);
    }

    #[test]
    fn fps_above_everything_is_clamped_to_fastest() {
        let s = select_mode(
            Route::CviVenc,
            ModeRequest {
                fps: Some(120.0),
                ..Default::default()
            },
        );
        assert_eq!(s.mode.width, 2304);
        assert_eq!(s.fps, 56.0);
        assert!(s.fps_clamped);
    }

    #[test]
    fn resolution_request_picks_fastest_big_enough() {
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                width: Some(2000),
                ..Default::default()
            },
        );
        assert_eq!(s.mode.width, 2304);
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                height: Some(2000),
                ..Default::default()
            },
        );
        assert_eq!(s.mode.width, 4608);
        assert_eq!(s.fps, 14.0);
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                width: Some(100),
                ..Default::default()
            },
        );
        assert_eq!(s.mode.width, 1536);
        // bigger than anything: the largest mode
        let s = select_mode(
            Route::CviVenc,
            ModeRequest {
                width: Some(9999),
                ..Default::default()
            },
        );
        assert_eq!(s.mode.width, 4608);
    }

    #[test]
    fn fps_and_resolution_together() {
        // 2304 wide at 50 fps: satisfiable
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                fps: Some(50.0),
                width: Some(2000),
                height: None,
            },
        );
        assert_eq!(s.mode.width, 2304);
        // 4608 wide at 50 fps: not satisfiable, fps wins
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                fps: Some(50.0),
                width: Some(4000),
                height: None,
            },
        );
        assert_eq!(s.mode.width, 2304);
    }

    #[test]
    fn default_keeps_field_of_view() {
        let s = select_mode(Route::RpicamVid, ModeRequest::default());
        assert_eq!(s.mode.fov, Fov::Binned);
        assert_eq!(s.fps, 56.0);
        let s = select_mode(Route::CviVenc, ModeRequest::default());
        assert_eq!(s.mode.width, 2304);
    }

    #[test]
    fn every_unsupported_case_has_a_plain_message() {
        let all = [
            Unsupported::V4l2Usb,
            Unsupported::NoHwEncoder,
            Unsupported::RpicamVidMissing,
            Unsupported::CviStillMissing,
            Unsupported::BoardUnknown,
        ];
        let mut seen = std::collections::HashSet::new();
        for u in all {
            let m = u.message();
            assert!(m.len() > 40, "{u:?}");
            assert!(m.ends_with('.'));
            assert_eq!(m, u.to_string());
            assert!(seen.insert(m), "duplicate message");
        }
    }

    #[test]
    fn routing() {
        assert_eq!(
            route_for(Board::LicheeRvNano, &csi(), true),
            Ok(Route::CviVenc)
        );
        assert_eq!(
            route_for(Board::RaspberryPi, &csi(), true),
            Ok(Route::RpicamVid)
        );
        assert_eq!(
            route_for(Board::RaspberryPi, &csi(), false),
            Err(Unsupported::RpicamVidMissing)
        );
        assert_eq!(
            route_for(Board::LicheeRvNano, &csi(), false),
            Err(Unsupported::CviStillMissing)
        );
        assert_eq!(
            route_for(Board::Other, &csi(), true),
            Err(Unsupported::BoardUnknown)
        );
        for b in [Board::RaspberryPi, Board::LicheeRvNano, Board::Other] {
            assert_eq!(
                route_for(b, &Backend::V4l2, true),
                Err(Unsupported::V4l2Usb)
            );
        }
    }

    #[test]
    fn frame_interval_is_one_second_over_max_fps() {
        let iv = |m: &SensorMode| m.frame_interval_ms();
        assert!((iv(&LICHEE_IMX708[0]) - 1000.0 / 56.0).abs() < 1e-4);
        assert!((iv(&LICHEE_IMX708[1]) - 1000.0 / 14.0).abs() < 1e-4);
        assert!((iv(&PI_IMX708[0]) - 1000.0 / 120.0).abs() < 1e-4);
    }

    #[test]
    fn fps_equal_to_the_mode_maximum_is_not_clamped() {
        let s = select_mode(
            Route::CviVenc,
            ModeRequest {
                fps: Some(56.0),
                ..Default::default()
            },
        );
        assert_eq!((s.fps, s.fps_clamped), (56.0, false));
        let s = select_mode(
            Route::CviVenc,
            ModeRequest {
                fps: Some(56.5),
                ..Default::default()
            },
        );
        assert_eq!((s.fps, s.fps_clamped), (56.0, true));
    }

    #[test]
    fn width_and_height_both_have_to_fit() {
        // 2304 is wide enough but not tall enough: only the full mode fits both.
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                width: Some(2000),
                height: Some(2000),
                ..Default::default()
            },
        );
        assert_eq!(s.mode.width, 4608);
        // Exact sizes count as big enough (>=, not >).
        let s = select_mode(
            Route::RpicamVid,
            ModeRequest {
                width: Some(2304),
                height: Some(1296),
                ..Default::default()
            },
        );
        assert_eq!((s.mode.width, s.mode.height), (2304, 1296));
    }

    /// A fake root with the given files (empty) and `name` files in sysfs.
    struct Root(std::path::PathBuf);
    impl Root {
        fn new(tag: &str) -> Self {
            let d = std::env::temp_dir().join(format!(
                "tv-record-caps-{tag}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Root(d)
        }
        fn file(&self, rel: &str, body: &str) {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn pi_encoder_is_found_by_sysfs_name_or_video11() {
        let r = Root::new("pi-none");
        assert!(!hw_encoder_present(Board::RaspberryPi, &r.0));
        // a V4L2 device that is not an encoder does not count
        r.file("sys/class/video4linux/video0/name", "unicam\n");
        assert!(!hw_encoder_present(Board::RaspberryPi, &r.0));
        // by name, case-insensitive, without dev/video11
        let r = Root::new("pi-name");
        r.file("sys/class/video4linux/video0/name", "unicam\n");
        r.file(
            "sys/class/video4linux/video11/name",
            "bcm2835-codec-Encode\n",
        );
        assert!(hw_encoder_present(Board::RaspberryPi, &r.0));
        // by dev/video11 alone, without sysfs
        let r = Root::new("pi-node");
        r.file("dev/video11", "");
        assert!(hw_encoder_present(Board::RaspberryPi, &r.0));
    }

    #[test]
    fn lichee_encoder_is_any_known_vendor_node() {
        let r = Root::new("lichee-none");
        assert!(!hw_encoder_present(Board::LicheeRvNano, &r.0));
        // a Pi-style node does not count on a LicheeRV
        r.file("dev/video11", "");
        r.file("sys/class/video4linux/video0/name", "encode");
        assert!(!hw_encoder_present(Board::LicheeRvNano, &r.0));
        for n in CVI_VENC_NODES {
            let r = Root::new("lichee-node");
            r.file(n, "");
            assert!(hw_encoder_present(Board::LicheeRvNano, &r.0), "{n}");
        }
    }

    #[test]
    fn unknown_board_has_no_encoder_even_with_every_node() {
        let r = Root::new("other");
        r.file("dev/video11", "");
        r.file("dev/cvi_vc_enc0", "");
        r.file("sys/class/video4linux/video0/name", "encode");
        assert!(!hw_encoder_present(Board::Other, &r.0));
    }

    #[test]
    fn route_for_with_needs_the_encoder_after_the_tool() {
        assert_eq!(
            route_for_with(Board::RaspberryPi, &csi(), true, true),
            Ok(Route::RpicamVid)
        );
        assert_eq!(
            route_for_with(Board::LicheeRvNano, &csi(), true, true),
            Ok(Route::CviVenc)
        );
        assert_eq!(
            route_for_with(Board::RaspberryPi, &csi(), true, false),
            Err(Unsupported::NoHwEncoder)
        );
        // the missing tool is reported before the missing encoder
        assert_eq!(
            route_for_with(Board::RaspberryPi, &csi(), false, false),
            Err(Unsupported::RpicamVidMissing)
        );
        assert_eq!(
            route_for_with(Board::Other, &csi(), true, true),
            Err(Unsupported::BoardUnknown)
        );
        assert_eq!(
            route_for_with(Board::RaspberryPi, &Backend::V4l2, true, true),
            Err(Unsupported::V4l2Usb)
        );
    }
}
