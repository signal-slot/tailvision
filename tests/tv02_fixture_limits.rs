// SPDX-License-Identifier: MIT
//! Limits on the tailvision-02 rig fixtures (acceptance check c1).
//!
//! Every `tests/fixtures/tv02_*.jpg` must be a real JPEG (starts with the
//! SOI marker), no bigger than the frame the camera took (2304x1296) and
//! under 1.5 MB on disk, so the tv02 fixtures stay cheap to check out and
//! to decode in tests. The ground truth `tests/fixtures/tv02_rig.json`
//! (`{"frames":[{file,width,height,lens,panels:[..]}]}`) must list files
//! that exist with the dimensions the images actually have, and every
//! frame must carry both panels — `m5stack` and `frdm` — as four corners
//! each (the `raw` array, [TL, TR, BR, BL] in raw frame pixels).
//!
//! Fixtures are matched by globbing the fixtures directory (only headers
//! are read, via `image::image_dimensions`), not by a fixed list: frames
//! recorded later (`tv02_lit_*.jpg`, `tv02_live_*.jpg`, …) are covered
//! automatically. A debug image such as `tv02_baseline_debug.jpg` need not
//! appear in the json; only the size and dimension rules apply to it.

use std::fs;
use std::path::{Path, PathBuf};

/// The tv02 camera records 2304x1296; no fixture may be bigger.
const MAX_WIDTH: u32 = 2304;
const MAX_HEIGHT: u32 = 1296;
/// "under 1.5 MB" taken strictly: 1 500 000 bytes (so also under 1.5 MiB).
const MAX_BYTES: u64 = 1_500_000;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Every `tv02_*.jpg` in the fixtures directory, sorted by name.
fn tv02_jpegs() -> Vec<PathBuf> {
    let dir = fixtures_dir();
    let mut files = Vec::new();
    let entries =
        fs::read_dir(&dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| panic!("cannot read {}/: {e}", dir.display()));
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with("tv02_") && name.ends_with(".jpg") {
            files.push(path);
        }
    }
    files.sort();
    files
}

#[test]
fn tv02_jpegs_are_real_jpegs_within_size_limits() {
    let files = tv02_jpegs();
    assert!(
        !files.is_empty(),
        "no tv02_*.jpg fixtures found in {}",
        fixtures_dir().display()
    );
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{name}: cannot read: {e}"));
        assert!(
            bytes.starts_with(&[0xFF, 0xD8]),
            "{name}: does not start with the JPEG SOI marker (first bytes {:02X?})",
            &bytes[..bytes.len().min(4)]
        );
        let size = bytes.len() as u64;
        assert!(
            size < MAX_BYTES,
            "{name}: {size} bytes is not under {MAX_BYTES}"
        );
        let (width, height) = image::image_dimensions(&path)
            .unwrap_or_else(|e| panic!("{name}: header is not a decodable image: {e}"));
        assert!(
            width <= MAX_WIDTH && height <= MAX_HEIGHT,
            "{name}: {width}x{height} exceeds the {MAX_WIDTH}x{MAX_HEIGHT} limit"
        );
    }
}

#[test]
fn rig_json_lists_the_frames_with_both_panels() {
    let path = fixtures_dir().join("tv02_rig.json");
    let text =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let doc: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{}: invalid json: {e}", path.display()));
    let frames = doc
        .get("frames")
        .and_then(|f| f.as_array())
        .expect("tv02_rig.json must have a \"frames\" array");
    assert!(!frames.is_empty(), "tv02_rig.json lists no frames");

    for frame in frames {
        let file = frame
            .get("file")
            .and_then(|f| f.as_str())
            .expect("a frame without a \"file\" name");
        let image_path = fixtures_dir().join(file);
        assert!(
            image_path.is_file(),
            "tv02_rig.json lists {file}, which does not exist"
        );

        let (width, height) = image::image_dimensions(&image_path)
            .unwrap_or_else(|e| panic!("{file}: header is not a decodable image: {e}"));
        let json_size = |key: &str| -> u32 {
            frame
                .get(key)
                .and_then(|v| v.as_u64())
                .unwrap_or_else(|| panic!("{file}: no numeric \"{key}\" in tv02_rig.json"))
                as u32
        };
        assert_eq!(
            width,
            json_size("width"),
            "{file}: width differs from tv02_rig.json"
        );
        assert_eq!(
            height,
            json_size("height"),
            "{file}: height differs from tv02_rig.json"
        );

        let panels = frame
            .get("panels")
            .and_then(|p| p.as_array())
            .unwrap_or_else(|| panic!("{file}: no \"panels\" array in tv02_rig.json"));
        for panel_name in ["m5stack", "frdm"] {
            let panel = panels
                .iter()
                .find(|p| p.get("name").and_then(|n| n.as_str()) == Some(panel_name))
                .unwrap_or_else(|| panic!("{file}: tv02_rig.json has no panel \"{panel_name}\""));
            let corners = panel
                .get("raw")
                .and_then(|r| r.as_array())
                .unwrap_or_else(|| {
                    panic!("{file}: panel \"{panel_name}\" has no \"raw\" corner array")
                });
            assert_eq!(
                corners.len(),
                4,
                "{file}: panel \"{panel_name}\" must have exactly 4 corners, found {}",
                corners.len()
            );
            for (i, corner) in corners.iter().enumerate() {
                let xy = corner.as_array().unwrap_or_else(|| {
                    panic!("{file}: panel \"{panel_name}\" corner {i} is not an [x, y] pair")
                });
                assert_eq!(
                    xy.len(),
                    2,
                    "{file}: panel \"{panel_name}\" corner {i} is not an [x, y] pair"
                );
                for value in xy {
                    assert!(
                        value.as_f64().is_some_and(f64::is_finite),
                        "{file}: panel \"{panel_name}\" corner {i} has a non-numeric \
                         coordinate {value}"
                    );
                }
            }
        }
    }
}
