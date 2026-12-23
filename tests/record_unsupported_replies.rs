// SPDX-License-Identifier: MIT
//! A board or backend that cannot record or analyse says so plainly: every
//! board × backend × tool × encoder combination that can be built on a host
//! (a temporary directory is the fake root for `hw_encoder_present`), and the
//! "analysis unavailable" reply when recording works. The modules are reached
//! with #[path]; `capture` is a stand-in with the same `Backend` shape.

#![allow(dead_code)]

#[path = "../src/board.rs"]
mod board;
mod libcamera {
    #[derive(Debug, Clone)]
    pub struct CameraLock;
}
mod capture {
    use std::time::Duration;
    #[derive(Debug, Clone, Default)]
    pub enum Backend {
        #[default]
        V4l2,
        Csi {
            settle: Duration,
            autofocus: bool,
            lock: Option<crate::libcamera::CameraLock>,
            extra_args: Vec<String>,
        },
    }
}
#[path = "../src/record_caps.rs"]
mod record_caps;
#[path = "../src/record_report.rs"]
mod record_report;

use board::Board;
use capture::Backend;
use record_caps::{Route, Unsupported, hw_encoder_present, route_for_with};
use record_report::{RecordReport, VideoFacts};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

/// Longest "cannot record" text a reply should carry (the module sets none;
/// record_caps_messages.rs uses the same bound).
const MAX_LEN: usize = 400;

fn csi() -> Backend {
    Backend::Csi {
        settle: Duration::ZERO,
        autofocus: false,
        lock: None,
        extra_args: vec![],
    }
}

/// Removes its path (a directory tree or a file) when dropped, so a test that
/// panics early does not leave it in the temp dir.
struct Tmp(PathBuf);

impl std::ops::Deref for Tmp {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl AsRef<std::path::Path> for Tmp {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = if self.0.is_dir() {
            std::fs::remove_dir_all(&self.0)
        } else {
            std::fs::remove_file(&self.0)
        };
    }
}

/// A fake root; `encoder` puts the board's encoder node into it.
fn root(tag: &str, board: Board, encoder: bool) -> Tmp {
    let d = std::env::temp_dir().join(format!("tv-unsup-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("dev")).unwrap();
    if encoder {
        match board {
            Board::RaspberryPi => fs::write(d.join("dev/video11"), "").unwrap(),
            Board::LicheeRvNano => fs::write(d.join("dev/cvi-vc-dev"), "").unwrap(),
            Board::Other => {}
        }
    }
    Tmp(d)
}

fn boards() -> [(Board, &'static str); 3] {
    [
        (Board::RaspberryPi, "pi"),
        (Board::LicheeRvNano, "lichee"),
        (Board::Other, "other"),
    ]
}

fn plain(m: &str) {
    assert!(m.starts_with("Recording is not available"), "{m}");
    assert!(m.len() <= MAX_LEN, "{} bytes: {m}", m.len());
    assert!(
        !m.contains('\n') && m.chars().all(|c| !c.is_control()),
        "{m}"
    );
    assert!(
        !m.contains("Err(") && !m.contains("::") && !m.contains('{'),
        "{m}"
    );
}

#[test]
fn full_matrix_gives_the_right_answer_and_a_plain_message() {
    for (board, tag) in boards() {
        for usb in [false, true] {
            for tool in [false, true] {
                for enc in [false, true] {
                    let r = root(&format!("{tag}-{usb}-{tool}-{enc}"), board, enc);
                    let present = hw_encoder_present(board, &r);
                    // the fake encoder is seen exactly where the board has one
                    assert_eq!(present, enc && board != Board::Other);
                    let backend = if usb { Backend::V4l2 } else { csi() };
                    let got = route_for_with(board, &backend, tool, present);
                    let want = if usb {
                        Err(Unsupported::V4l2Usb)
                    } else {
                        match (board, tool) {
                            (Board::Other, _) => Err(Unsupported::BoardUnknown),
                            (Board::RaspberryPi, false) => Err(Unsupported::RpicamVidMissing),
                            (Board::LicheeRvNano, false) => Err(Unsupported::CviStillMissing),
                            (Board::RaspberryPi, true) if present => Ok(Route::RpicamVid),
                            (Board::LicheeRvNano, true) if present => Ok(Route::CviVenc),
                            (_, true) => Err(Unsupported::NoHwEncoder),
                        }
                    };
                    assert_eq!(got, want, "{tag} usb={usb} tool={tool} enc={enc}");
                    if let Err(u) = got {
                        plain(u.message());
                    }
                }
            }
        }
    }
}

#[test]
fn board_specific_replies_name_the_board_the_reason_and_what_works() {
    for (board, tag) in boards() {
        let r = root(tag, board, true);
        let present = hw_encoder_present(board, &r);
        let e = route_for_with(board, &csi(), false, present).unwrap_err();
        let m = e.message();
        match board {
            Board::RaspberryPi => {
                assert!(
                    m.contains("Raspberry Pi") && m.contains("rpicam-vid"),
                    "{m}"
                );
                assert!(
                    m.contains("not installed") && m.contains("take_screenshot"),
                    "{m}"
                );
            }
            Board::LicheeRvNano => {
                assert!(
                    m.contains("LicheeRV Nano") && m.contains("cvi-still"),
                    "{m}"
                );
                assert!(
                    m.contains("not installed") && m.contains("take_screenshot"),
                    "{m}"
                );
            }
            Board::Other => {
                assert!(m.contains("could not tell which board"), "{m}");
                assert!(m.contains("take_screenshot"), "{m}");
            }
        }
    }
}

#[test]
fn usb_camera_is_refused_even_when_everything_else_is_present() {
    for (board, tag) in boards() {
        let r = root(&format!("usb-{tag}"), board, true);
        let present = hw_encoder_present(board, &r);
        let e = route_for_with(board, &Backend::V4l2, true, present).unwrap_err();
        assert_eq!(e, Unsupported::V4l2Usb);
        let m = e.message();
        assert!(m.contains("USB") && m.contains("CSI") && m.contains("take_screenshot"));
    }
}

#[test]
fn old_pi_without_encoder_says_why_and_the_consequence() {
    // rpicam-vid present, no encoder device (an old Pi Zero W kernel).
    let r = root("oldpi", Board::RaspberryPi, false);
    let present = hw_encoder_present(Board::RaspberryPi, &r);
    let m = route_for_with(Board::RaspberryPi, &csi(), true, present)
        .unwrap_err()
        .message();
    assert!(m.contains("no hardware H.264 encoder"), "{m}");
    assert!(m.contains("software") && m.contains("drop frames"), "{m}");
}

#[test]
fn missing_tool_is_reported_before_missing_encoder() {
    for (board, want) in [
        (Board::RaspberryPi, Unsupported::RpicamVidMissing),
        (Board::LicheeRvNano, Unsupported::CviStillMissing),
    ] {
        assert_eq!(route_for_with(board, &csi(), false, false), Err(want));
    }
}

#[test]
fn recording_works_but_analysis_unavailable_says_so() {
    let r = RecordReport {
        video: VideoFacts {
            url: "http://tailvision.local:8080/recordings/rec-0001.mp4".into(),
            codec: "h264".into(),
            width: 640,
            height: 480,
            fps_requested: None,
            fps_actual: 30.0,
            duration_s: 10.0,
            frames: 300,
            dropped: 0,
            ..Default::default()
        },
        analysis: None,
        period: None,
        notes: vec!["this board cannot analyse".into()],
    };
    let t = r.text(5);
    assert!(t.starts_with("Recorded 10s: h264 640x480 30 fps"), "{t}");
    assert!(t.contains("rec-0001.mp4"), "the video link must stay:\n{t}");
    assert!(t.contains("Analysis unavailable"), "{t}");
    assert!(t.contains("view the video"), "{t}");
    assert!(t.contains("Note: this board cannot analyse"), "{t}");
    assert!(
        !t.contains("No glitch found"),
        "must not claim a clean result:\n{t}"
    );
    assert!(t.len() < 1000, "{} bytes", t.len());
    let j: serde_json::Value = serde_json::from_str(&r.json(5)).unwrap();
    assert!(j["analysis"].is_null(), "{j}");
}

#[test]
#[ignore = "gap: the Pi path's own error (rpicam-vid missing, src/record/mod.rs) is a private \
fn of the binary crate; src/record/tests.rs covers it, a host integration test cannot reach it"]
fn pi_record_error_matches_unsupported_message() {}

#[test]
#[ignore = "gap: the reason analysis is unavailable (note text) is chosen by the caller; \
record_report has no typed 'why', so only the free-text note can be checked"]
fn analysis_unavailable_has_a_typed_reason() {}
