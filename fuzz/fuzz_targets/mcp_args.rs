// SPDX-License-Identifier: MIT
//! MCP tool arguments decoded in process. Input: "<tool>\n<arguments JSON>";
//! an unknown tool name picks one by its first byte. The arguments go
//! through the tool's serde decoding (as rmcp's Parameters<T>), then the
//! pure steps the tool takes before any hardware: Camera::screen_request,
//! touch.rs geometry and to_digitizer, gadget.rs key and text mapping.
//!
//! An input starting with 0xFF is read with `arbitrary` instead (structured:
//! any f32 including NaN/inf, any quad, any rotation, sizes, flips, text up
//! to 64 KiB, key and modifier specs). Region arithmetic (crop of the frame
//! by `region`) is not in a pure fn: `detect_corners` in src/pipeline.rs
//! hands the box to screen::detect_in with a decoded frame, so it belongs to
//! the screen_detect target; here `region` only goes through serde and
//! `screen_request`, and its corners are mapped like any other point.
#![no_main]

use arbitrary::{Arbitrary, Unstructured};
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
        // Non-finite corners hang nalgebra's SVD in Projection::from_control_points
        // (finding, tests/fuzz_regressions/reg_mcp_args.rs): keep the run going.
        if !g
            .corners
            .0
            .iter()
            .all(|p| p.0.is_finite() && p.1.is_finite())
        {
            return;
        }
        g.frame_to_screen(x, y)
    } else {
        g.screenshot_to_screen(x, y)
    };
    if let Ok((u, v)) = r {
        assert!(
            u.is_finite() && v.is_finite() && (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v),
            "fraction out of range: ({u}, {v}) for ({x}, {y})"
        );
        let (dx, dy) = to_digitizer(u, v);
        assert!(dx <= TOUCH_MAX && dy <= TOUCH_MAX);
    }
}

/// Any f32, with the awkward ones likelier than random bits give them.
fn any_f32(u: &mut Unstructured) -> arbitrary::Result<f32> {
    const SPECIAL: [f32; 14] = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        f32::EPSILON,
        -0.0,
        0.0,
        1.0,
        -1.0,
        1e30,
        16_777_216.0,
        4_294_967_296.0,
    ];
    Ok(if u.ratio(1, 3)? {
        *u.choose(&SPECIAL)?
    } else {
        f32::arbitrary(u)?
    })
}

/// A size that is often 0, 1, small, or u32::MAX.
fn any_size(u: &mut Unstructured) -> arbitrary::Result<u32> {
    Ok(match u.int_in_range(0..=4)? {
        0 => *u.choose(&[0, 1, 2, u32::MAX, u32::MAX - 1, 1 << 24, (1 << 24) + 1])?,
        1 => u.int_in_range(0..=64)?,
        2 => u.int_in_range(0..=4096)?,
        _ => u32::arbitrary(u)?,
    })
}

/// Structured path: geometry, mapping and keyboard text, no JSON.
fn structured(data: &[u8]) -> arbitrary::Result<()> {
    let mut u = Unstructured::new(data);
    let mut c = [(0.0f32, 0.0f32); 4];
    for p in &mut c {
        *p = (any_f32(&mut u)?, any_f32(&mut u)?);
    }
    let frame = (any_size(&mut u)?, any_size(&mut u)?);
    let out = (any_size(&mut u)?, any_size(&mut u)?);
    let opts = Options {
        min_area_ratio: any_f32(&mut u)?,
        output_width: Option::<u32>::arbitrary(&mut u)?,
        output_height: Option::<u32>::arbitrary(&mut u)?,
        margin_ratio: any_f32(&mut u)?,
        rotation_degrees: if u.ratio(1, 2)? {
            *u.choose(&[0, 90, 180, 270, 360, -90, i32::MIN, i32::MAX, 45])?
        } else {
            i32::arbitrary(&mut u)?
        },
        flip_horizontal: bool::arbitrary(&mut u)?,
        flip_vertical: bool::arbitrary(&mut u)?,
    };
    let q = if bool::arbitrary(&mut u)? {
        Quad::ordered(c)
    } else {
        Quad(c) // unordered, possibly self-intersecting, as stored by a cache
    };
    let g = ScreenGeometry::new(q, frame, out, &opts);
    for _ in 0..4 {
        let (x, y) = (any_f32(&mut u)?, any_f32(&mut u)?);
        map(&g, x, y, true);
        map(&g, x, y, false);
        let (dx, dy) = to_digitizer(x, y);
        assert!(dx <= TOUCH_MAX && dy <= TOUCH_MAX);
    }
    for (x, y) in c {
        map(&g, x, y, true);
        map(&g, x, y, false);
    }
    // region and every ShotParams field through serde and screen_request
    // (JSON cannot carry NaN/inf, so those go through the geometry above).
    let num = |f: f32| serde_json::json!(if f.is_finite() { f } else { 0.0 });
    let region = [
        num(any_f32(&mut u)?),
        num(any_f32(&mut u)?),
        num(any_f32(&mut u)?),
        num(any_f32(&mut u)?),
    ];
    let args = serde_json::json!({
        "region": region,
        "screen": Option::<u32>::arbitrary(&mut u)?,
        "manual_corners": c.map(|(x, y)| [num(x), num(y)]),
        "output_width": opts.output_width,
        "output_height": opts.output_height,
        "margin_ratio": num(opts.margin_ratio),
        "min_area_ratio": num(opts.min_area_ratio),
        "rotation_degrees": opts.rotation_degrees,
        "width": Option::<u32>::arbitrary(&mut u)?,
        "height": Option::<u32>::arbitrary(&mut u)?,
        "quality": Option::<u8>::arbitrary(&mut u)?,
    });
    let _ = mcp::screenshot(args);
    // keyboard: text (capped), key and modifier specs
    let cap = |s: String| -> String { s.chars().take(65536).collect() };
    let text = cap(String::arbitrary(&mut u)?);
    let n = text
        .chars()
        .filter(|&ch| ascii_to_usage(ch).is_some())
        .count();
    assert!(n <= text.chars().count());
    for ch in text.chars() {
        if let Some((m, code)) = ascii_to_usage(ch) {
            assert!(m <= 0x0F && (4..0x80).contains(&code));
        }
    }
    let key = cap(String::arbitrary(&mut u)?);
    let _ = key_name_to_usage(&key);
    let spec = cap(String::arbitrary(&mut u)?);
    if let Ok(m) = parse_modifiers(&spec) {
        assert!(m <= 0x0F);
    }
    let _ = mcp::type_text(serde_json::json!({ "text": text }));
    let _ = mcp::press_key(serde_json::json!({ "key": key, "modifiers": spec }));
    Ok(())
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
    if data.first() == Some(&0xFF) {
        let _ = structured(&data[1..]);
        return;
    }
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
