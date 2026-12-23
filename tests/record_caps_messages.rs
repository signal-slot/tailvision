//! Every board/backend pair says plainly whether it can record, and every
//! "cannot record" message is short plain text that names the board (or the
//! camera) and the reason. The module is reached with #[path]; the two
//! modules it uses are the real `board.rs` and a stand-in `capture` with the
//! same `Backend` shape (the real one pulls in the whole camera stack).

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

use board::Board;
use capture::Backend;
use record_caps::{Route, Unsupported, hw_encoder_present, route_for, route_for_with};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn csi() -> Backend {
    Backend::Csi {
        settle: Duration::ZERO,
        autofocus: false,
        lock: None,
        extra_args: vec![],
    }
}

const ALL: [Unsupported; 5] = [
    Unsupported::V4l2Usb,
    Unsupported::NoHwEncoder,
    Unsupported::RpicamVidMissing,
    Unsupported::CviStillMissing,
    Unsupported::BoardUnknown,
];

#[test]
fn every_board_backend_pair_gives_a_clear_answer() {
    let boards = [Board::RaspberryPi, Board::LicheeRvNano, Board::Other];
    for board in boards {
        for tool in [true, false] {
            for backend in [csi(), Backend::V4l2] {
                let r = route_for(board, &backend, tool);
                let usb = matches!(backend, Backend::V4l2);
                match (board, usb, tool) {
                    (_, true, _) => assert_eq!(r, Err(Unsupported::V4l2Usb)),
                    (Board::RaspberryPi, _, true) => assert_eq!(r, Ok(Route::RpicamVid)),
                    (Board::RaspberryPi, _, false) => {
                        assert_eq!(r, Err(Unsupported::RpicamVidMissing))
                    }
                    (Board::LicheeRvNano, _, true) => assert_eq!(r, Ok(Route::CviVenc)),
                    (Board::LicheeRvNano, _, false) => {
                        assert_eq!(r, Err(Unsupported::CviStillMissing))
                    }
                    (Board::Other, _, _) => assert_eq!(r, Err(Unsupported::BoardUnknown)),
                }
            }
        }
    }
}

#[test]
fn cannot_messages_are_plain_short_text() {
    let mut seen = std::collections::HashSet::new();
    for u in ALL {
        let m = u.message();
        assert!(m.starts_with("Recording is not available"), "{u:?}: {m}");
        assert!(m.ends_with('.'), "{u:?}");
        assert!(m.len() <= 400, "{u:?} is {} bytes", m.len());
        assert!(!m.contains('\n') && !m.contains('\t'), "{u:?}");
        assert!(m.chars().all(|c| !c.is_control()), "{u:?}");
        // no debug formatting or code-ish leftovers
        for bad in ["{", "}", "::", "\\", "\"", "Err(", "Some(", "None", "{:?}"] {
            assert!(!m.contains(bad), "{u:?} contains {bad:?}: {m}");
        }
        // none of the enum's own names leak into the text
        assert!(!m.contains(&format!("{u:?}")), "{u:?}");
        assert_eq!(m, u.to_string());
        assert!(seen.insert(m), "duplicate message for {u:?}");
    }
}

fn mentions(m: &str, words: &[&str]) -> bool {
    let l = m.to_lowercase();
    words.iter().any(|w| l.contains(w))
}

#[test]
fn each_message_names_the_board_and_the_reason() {
    // Pi: names the Raspberry Pi and the missing program, with a way out.
    let m = Unsupported::RpicamVidMissing.message();
    assert!(m.contains("Raspberry Pi") && m.contains("rpicam-vid"));
    assert!(mentions(m, &["not installed"]) && m.contains("rpicam-apps"));

    // LicheeRV: names the board and the missing cvi-still video mode.
    let m = Unsupported::CviStillMissing.message();
    assert!(m.contains("LicheeRV Nano") && m.contains("cvi-still"));
    assert!(mentions(m, &["not installed"]) && m.contains("video mode"));

    // Unknown board: says it could not tell, and lists the boards it knows.
    let m = Unsupported::BoardUnknown.message();
    assert!(mentions(m, &["could not tell"]));
    assert!(m.contains("LicheeRV Nano") && m.contains("Raspberry Pi"));

    // USB camera: names the camera kind and why (encoder is on the CSI side).
    let m = Unsupported::V4l2Usb.message();
    assert!(m.contains("USB") && m.contains("CSI") && m.contains("H.264"));

    // No encoder: states the missing hardware encoder and the consequence.
    let m = Unsupported::NoHwEncoder.message();
    assert!(mentions(m, &["no hardware h.264 encoder"]));
    assert!(mentions(m, &["drop frames"]));
}

#[test]
fn every_message_offers_what_to_do_instead_or_how_to_fix() {
    for u in ALL {
        if u == Unsupported::NoHwEncoder {
            continue; // a statement of fact; the others point at a way forward
        }
        let m = u.message();
        assert!(
            m.contains("take_screenshot") || m.contains("Install") || m.contains("Update"),
            "{u:?}: {m}"
        );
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

fn fake_root(tag: &str) -> Tmp {
    let d = std::env::temp_dir().join(format!("tv-caps-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    Tmp(d)
}

#[test]
fn pi_without_encoder_says_no_hw_encoder() {
    let root = fake_root("pi-none");
    fs::create_dir_all(root.join("sys/class/video4linux/video0")).unwrap();
    fs::write(root.join("sys/class/video4linux/video0/name"), "unicam\n").unwrap();
    let present = hw_encoder_present(Board::RaspberryPi, &root);
    assert!(!present);
    assert_eq!(
        route_for_with(Board::RaspberryPi, &csi(), true, present),
        Err(Unsupported::NoHwEncoder)
    );
    // by sysfs name
    fs::create_dir_all(root.join("sys/class/video4linux/video11")).unwrap();
    fs::write(
        root.join("sys/class/video4linux/video11/name"),
        "bcm2835-codec-encode\n",
    )
    .unwrap();
    let present = hw_encoder_present(Board::RaspberryPi, &root);
    assert_eq!(
        route_for_with(Board::RaspberryPi, &csi(), true, present),
        Ok(Route::RpicamVid)
    );
    // by device node alone
    let root2 = fake_root("pi-node");
    fs::create_dir_all(root2.join("dev")).unwrap();
    fs::write(root2.join("dev/video11"), "").unwrap();
    assert!(hw_encoder_present(Board::RaspberryPi, &root2));
}

#[test]
fn lichee_without_venc_says_no_hw_encoder() {
    let root = fake_root("lichee");
    let present = hw_encoder_present(Board::LicheeRvNano, &root);
    assert!(!present);
    assert_eq!(
        route_for_with(Board::LicheeRvNano, &csi(), true, present),
        Err(Unsupported::NoHwEncoder)
    );
    fs::create_dir_all(root.join("dev")).unwrap();
    fs::write(root.join("dev/cvi-vc-dev"), "").unwrap();
    let present = hw_encoder_present(Board::LicheeRvNano, &root);
    assert_eq!(
        route_for_with(Board::LicheeRvNano, &csi(), true, present),
        Ok(Route::CviVenc)
    );
}

#[test]
fn other_causes_win_over_missing_encoder() {
    // tool missing / USB / unknown board are reported first
    assert_eq!(
        route_for_with(Board::LicheeRvNano, &csi(), false, false),
        Err(Unsupported::CviStillMissing)
    );
    assert_eq!(
        route_for_with(Board::RaspberryPi, &Backend::V4l2, true, false),
        Err(Unsupported::V4l2Usb)
    );
    assert_eq!(
        route_for_with(Board::Other, &csi(), true, false),
        Err(Unsupported::BoardUnknown)
    );
    assert!(!hw_encoder_present(Board::Other, Path::new("/")));
}
