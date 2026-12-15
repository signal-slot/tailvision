// SPDX-License-Identifier: MIT
//! MCP tool arguments decoded in process. Input: "<tool>\n<arguments JSON>";
//! an unknown tool name picks one by its first byte. The arguments go
//! through the tool's serde decoding (as rmcp's Parameters<T>), then the
//! pure steps the tool takes before any hardware: Camera::screen_request,
//! touch.rs geometry and to_digitizer, gadget.rs key and text mapping.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::mcp;
use tailvision_fuzz::api::{
    Options, Quad, ScreenGeometry, TOUCH_MAX, ascii_to_usage, key_name_to_usage, parse_modifiers,
    to_digitizer,
};
use tailvision_fuzz::child::split_tool_input;

/// Maps a point the way TailvisionServer::point does, for a geometry.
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

/// The geometry a take_screenshot of a 1920x1080 frame would leave behind.
fn default_geometry() -> ScreenGeometry {
    let q = Quad::ordered([
        (400.0, 200.0),
        (1500.0, 210.0),
        (1490.0, 900.0),
        (410.0, 890.0),
    ]);
    ScreenGeometry::new(q, (1920, 1080), (1100, 690), &Options::default())
}

fuzz_target!(|data: &[u8]| {
    let (tool, rest) = split_tool_input(data);
    let Ok(args) = serde_json::from_str::<serde_json::Value>(&rest) else {
        return;
    };
    match tool {
        "take_screenshot" | "capture_debug" => {
            let Ok((_raw, req)) = mcp::screenshot(args) else {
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
                let q = Quad::ordered(c);
                let g = ScreenGeometry::new(q, frame, out, opts);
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
            let Ok(t) = mcp::tap(args) else { return };
            let g = default_geometry();
            map(&g, t.x, t.y, t.frame_coords.unwrap_or(false));
            let (dx, dy) = to_digitizer(t.x, t.y);
            assert!(dx <= TOUCH_MAX && dy <= TOUCH_MAX);
        }
        "swipe" => {
            let Ok(s) = mcp::swipe(args) else { return };
            let g = default_geometry();
            let fc = s.frame_coords.unwrap_or(false);
            map(&g, s.x1, s.y1, fc);
            map(&g, s.x2, s.y2, fc);
        }
        "type_text" => {
            let Ok(t) = mcp::type_text(args) else { return };
            for c in t.chars() {
                let _ = ascii_to_usage(c);
            }
        }
        "press_key" => {
            let Ok((key, modifiers)) = mcp::press_key(args) else {
                return;
            };
            let _ = key_name_to_usage(&key);
            if let Some(m) = modifiers {
                let _ = parse_modifiers(&m);
            }
        }
        "calibrate_camera" => {
            let _ = mcp::calibrate(args);
        }
        _ => {} // list_formats takes no arguments
    }
});
