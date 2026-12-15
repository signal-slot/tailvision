// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/mcp_args.rs: MCP tool arguments through serde, then
//! Camera::screen_request, touch.rs mapping and gadget.rs key/text mapping.
//! Input: "<tool>\n<arguments JSON>".

use std::sync::{Arc, OnceLock};

use super::support::child::split_tool_input;
use super::support::seeds;
use crate::gadget::{TOUCH_MAX, ascii_to_usage, key_name_to_usage, parse_modifiers};
use crate::screen::{Options, Quad};
use crate::touch::{ScreenGeometry, to_digitizer};
use crate::{CalibrateParams, Camera, KeyParams, ShotParams, SwipeParams, TapParams, TextParams};

/// A Camera that never touches a device (as api::mcp in fuzz/src/lib.rs).
fn camera() -> &'static Camera {
    static CAMERA: OnceLock<Camera> = OnceLock::new();
    CAMERA.get_or_init(|| {
        let cli = Arc::new(<crate::Cli as clap::Parser>::parse_from([
            "tailvision",
            "--state-dir",
            "/nonexistent/tailvision-fuzz",
            "--device",
            "/nonexistent/tailvision-fuzz-video",
        ]));
        let store = Arc::new(crate::config::Store::new(&cli.state_dir));
        Camera {
            cli,
            backend: crate::capture::Backend::V4l2,
            config: Arc::new(tokio::sync::RwLock::new(crate::config::Config::default())),
            store,
            lock: Arc::new(tokio::sync::Mutex::new(())),
            corners: Arc::new(crate::pipeline::CornerCache::default()),
            lens: None,
            lens_fixed: false,
        }
    })
}

fn map(g: &ScreenGeometry, x: f32, y: f32, frame_coords: bool) {
    let r = if frame_coords {
        g.frame_to_screen(x, y)
    } else {
        g.screenshot_to_screen(x, y)
    };
    if let Ok((u, v)) = r {
        let (dx, dy) = to_digitizer(u, v);
        assert!(dx <= TOUCH_MAX && dy <= TOUCH_MAX);
    }
}

fn default_geometry() -> ScreenGeometry {
    let q = Quad::ordered([
        (400.0, 200.0),
        (1500.0, 210.0),
        (1490.0, 900.0),
        (410.0, 890.0),
    ]);
    ScreenGeometry::new(q, (1920, 1080), (1100, 690), &Options::default())
}

fn decode<T: serde::de::DeserializeOwned>(args: serde_json::Value) -> Option<T> {
    serde_json::from_value(args).ok()
}

pub fn run(data: &[u8]) {
    let (tool, rest) = split_tool_input(data);
    let Ok(args) = serde_json::from_str::<serde_json::Value>(&rest) else {
        return;
    };
    match tool {
        "take_screenshot" | "capture_debug" => {
            let Some(p) = decode::<ShotParams>(args) else {
                return;
            };
            let Ok(req) = camera().screen_request(&p) else {
                return;
            };
            let opts = &req.options;
            let frame = (
                req.shot.width.unwrap_or(1920).max(1),
                req.shot.height.unwrap_or(1080).max(1),
            );
            let out = (
                opts.output_width.unwrap_or(frame.0),
                opts.output_height.unwrap_or(frame.1),
            );
            if let Some(c) = req.manual_corners {
                let g = ScreenGeometry::new(Quad::ordered(c), frame, out, opts);
                for (x, y) in c {
                    map(&g, x, y, true);
                    map(&g, x, y, false);
                }
                if let Some([x0, y0, x1, y1]) = req.region {
                    map(&g, x0, y0, true);
                    map(&g, x1, y1, false);
                }
            }
        }
        "tap" => {
            let Some(t) = decode::<TapParams>(args) else {
                return;
            };
            map(
                &default_geometry(),
                t.x,
                t.y,
                t.frame_coords.unwrap_or(false),
            );
            let (dx, dy) = to_digitizer(t.x, t.y);
            assert!(dx <= TOUCH_MAX && dy <= TOUCH_MAX);
        }
        "swipe" => {
            let Some(s) = decode::<SwipeParams>(args) else {
                return;
            };
            let g = default_geometry();
            let fc = s.frame_coords.unwrap_or(false);
            map(&g, s.x1, s.y1, fc);
            map(&g, s.x2, s.y2, fc);
        }
        "type_text" => {
            let Some(t) = decode::<TextParams>(args) else {
                return;
            };
            for c in t.text.chars() {
                let _ = ascii_to_usage(c);
            }
        }
        "press_key" => {
            let Some(k) = decode::<KeyParams>(args) else {
                return;
            };
            let _ = key_name_to_usage(&k.key);
            if let Some(m) = &k.modifiers {
                let _ = parse_modifiers(m);
            }
        }
        "calibrate_camera" => {
            let _ = decode::<CalibrateParams>(args);
        }
        _ => {}
    }
}

#[test]
fn seeds_pass() {
    for (name, data) in seeds("mcp_args") {
        eprintln!("seed {name}");
        run(&data);
    }
}
