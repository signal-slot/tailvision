// Support library of the fuzz targets: the whole tailvision crate, compiled
// once more as this library's crate root, plus `api`, the doors the targets
// go through.
//
// tailvision is a binary crate without a lib.rs. Including main.rs here makes
// this library the crate root, so `crate::App`, `crate::config::Config` and
// the `mod x;` declarations of main.rs (resolved against ../../src/) work as
// they do in the binary, and the private items of the root (the MCP *Params
// structs, Camera) are reachable from `api` below without changing src/.
// `fn main` is just an unused function here.
#![allow(dead_code, unused, clippy::all)]

include!("../../src/main.rs");

pub mod child;

/// The tailvision binary the HTTP targets start: $TAILVISION_BIN, else the
/// root's `cargo build` output (target/debug/tailvision).
pub fn tailvision_bin() -> std::path::PathBuf {
    std::env::var_os("TAILVISION_BIN")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/debug/tailvision")
        })
}

static SERVER: std::sync::Mutex<Option<child::Server>> = std::sync::Mutex::new(None);

extern "C" fn stop_server() {
    if let Ok(mut s) = SERVER.try_lock() {
        s.take();
    }
}

/// Runs `f` on the one server of this fuzzing process, started on first use
/// and stopped when the process exits.
pub fn with_server<R>(f: impl FnOnce(&mut child::Server) -> R) -> R {
    let mut guard = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(child::Server::start(&tailvision_bin(), "fuzz"));
        // SAFETY: registers a plain extern "C" fn without arguments.
        unsafe {
            libc::atexit(stop_server);
        }
    }
    f(guard.as_mut().expect("server started"))
}

/// What the fuzz targets may call. Items that src/ declares `pub` inside
/// private modules are re-exported; private root items get small wrappers.
pub mod api {
    pub use crate::config::{Config, Store};
    pub use crate::gadget::{TOUCH_MAX, ascii_to_usage, key_name_to_usage, parse_modifiers};
    pub use crate::mjpeg::ensure_dht;
    pub use crate::netmgr::AccessPoint;
    pub use crate::netmgr::wpa::{
        Network, decode_cli, decode_conf_ssid, hostapd_conf, network_block, parse_conf,
        parse_scan_results, render_conf, state_of, status_field,
    };
    pub use crate::pipeline::ScreenRequest;

    /// The MP4 writer and the reader that reads its files back.
    pub mod mp4 {
        pub use crate::mp4::Mp4Writer;
        pub use crate::mp4_probe::{Mp4Info as ProbeInfo, probe};
    }

    pub use crate::screen::{
        Options, Pt, Quad, detect, detect_all, detect_in, find_all_screens, find_screen_quad,
        find_screen_quads, rectify,
    };
    pub use crate::touch::{ScreenGeometry, to_digitizer};

    /// The TVR1 record stream parser (src/tvr1.rs).
    pub mod tvr1 {
        pub use crate::tvr1::*;
    }

    /// MCP tool arguments, decoded in process as rmcp does it
    /// (`serde_json::from_value` of the `arguments` object into the tool's
    /// `Parameters<T>`), then the pure steps that follow without hardware.
    pub mod mcp {
        use std::sync::OnceLock;

        pub use crate::child::TOOLS;

        fn decode<T: serde::de::DeserializeOwned>(args: serde_json::Value) -> Result<T, String> {
            serde_json::from_value(args).map_err(|e| e.to_string())
        }

        /// A Camera that never touches a device: the default command line,
        /// a state dir that is never written, no lens. Only for
        /// `Camera::screen_request`, which is pure.
        fn camera() -> &'static crate::Camera {
            static CAMERA: OnceLock<crate::Camera> = OnceLock::new();
            CAMERA.get_or_init(|| {
                let cli = std::sync::Arc::new(<crate::Cli as clap::Parser>::parse_from([
                    "tailvision",
                    "--state-dir",
                    "/nonexistent/tailvision-fuzz",
                    "--device",
                    "/nonexistent/tailvision-fuzz-video",
                ]));
                let store = std::sync::Arc::new(crate::config::Store::new(&cli.state_dir));
                crate::Camera {
                    cli,
                    backend: crate::capture::Backend::V4l2,
                    config: std::sync::Arc::new(tokio::sync::RwLock::new(
                        crate::config::Config::default(),
                    )),
                    store,
                    queue: crate::CaptureQueue::default(),
                    corners: std::sync::Arc::new(crate::pipeline::CornerCache::default()),
                    lens: None,
                    lens_fixed: false,
                }
            })
        }

        /// take_screenshot / capture_debug: ShotParams, then
        /// `Camera::screen_request` (manual_corners count, clamps, defaults).
        /// `raw` is the one field that request does not carry.
        pub fn screenshot(
            args: serde_json::Value,
        ) -> Result<(bool, crate::pipeline::ScreenRequest), String> {
            let p: crate::ShotParams = decode(args)?;
            let raw = p.raw.unwrap_or(false);
            let req = camera().screen_request(&p).map_err(|e| format!("{e:#}"))?;
            Ok((raw, req))
        }

        /// TapParams, field for field.
        #[derive(Debug, Clone)]
        pub struct Tap {
            pub x: f32,
            pub y: f32,
            pub frame_coords: Option<bool>,
            pub hold_ms: Option<u64>,
        }

        pub fn tap(args: serde_json::Value) -> Result<Tap, String> {
            let p: crate::TapParams = decode(args)?;
            Ok(Tap {
                x: p.x,
                y: p.y,
                frame_coords: p.frame_coords,
                hold_ms: p.hold_ms,
            })
        }

        /// SwipeParams, field for field.
        #[derive(Debug, Clone)]
        pub struct Swipe {
            pub x1: f32,
            pub y1: f32,
            pub x2: f32,
            pub y2: f32,
            pub frame_coords: Option<bool>,
            pub duration_ms: Option<u64>,
        }

        pub fn swipe(args: serde_json::Value) -> Result<Swipe, String> {
            let p: crate::SwipeParams = decode(args)?;
            Ok(Swipe {
                x1: p.x1,
                y1: p.y1,
                x2: p.x2,
                y2: p.y2,
                frame_coords: p.frame_coords,
                duration_ms: p.duration_ms,
            })
        }

        /// TextParams.text.
        pub fn type_text(args: serde_json::Value) -> Result<String, String> {
            let p: crate::TextParams = decode(args)?;
            Ok(p.text)
        }

        /// KeyParams: (key, modifiers).
        pub fn press_key(args: serde_json::Value) -> Result<(String, Option<String>), String> {
            let p: crate::KeyParams = decode(args)?;
            Ok((p.key, p.modifiers))
        }

        /// CalibrateParams.lock.
        pub fn calibrate(args: serde_json::Value) -> Result<Option<bool>, String> {
            let p: crate::CalibrateParams = decode(args)?;
            Ok(p.lock)
        }
    }
}
