//! Which board tailvision runs on, for the few things that differ between
//! a Raspberry Pi (Pi OS: NetworkManager, systemd, the boot partition at
//! /boot/firmware) and a LicheeRV Nano (Sipeed's buildroot image:
//! wpa_supplicant, BusyBox init, the boot partition at /boot).

use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Board {
    RaspberryPi,
    LicheeRvNano,
    Other,
}

impl Board {
    /// From the device tree's `model`, e.g. "Raspberry Pi Zero W Rev 1.1"
    /// or "LicheeRv Nano".
    fn from_model_bytes(model: &[u8]) -> Board {
        let model = String::from_utf8_lossy(model);
        Board::from_model(model.trim_end_matches('\0'))
    }

    fn from_model(model: &str) -> Board {
        let m = model.to_ascii_lowercase();
        if m.contains("raspberry pi") {
            Board::RaspberryPi
        } else if m.contains("licheerv nano") || m.contains("licheervnano") {
            Board::LicheeRvNano
        } else {
            Board::Other
        }
    }
}

/// Where the model string behind a detected board came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelSource {
    DeviceTree,
    Env,
}

impl ModelSource {
    fn describe(self) -> &'static str {
        match self {
            ModelSource::DeviceTree => "device tree",
            ModelSource::Env => "TAILVISION_DT_MODEL",
        }
    }
}

/// The board, its model string (trailing NULs stripped) and the source of
/// that string. A non-empty `env` replaces what `read_dt` would return;
/// `read_dt` is not called then.
fn resolve(env: Option<String>, read_dt: impl FnOnce() -> Vec<u8>) -> (Board, String, ModelSource) {
    let (raw, source) = match env.filter(|v| !v.is_empty()) {
        Some(v) => (v.into_bytes(), ModelSource::Env),
        None => (read_dt(), ModelSource::DeviceTree),
    };
    let model = String::from_utf8_lossy(&raw)
        .trim_end_matches('\0')
        .to_string();
    (Board::from_model_bytes(&raw), model, source)
}

fn describe(board: Board, model: &str, source: ModelSource) -> String {
    format!(
        "board = {board:?} (model \"{model}\", from {})",
        source.describe()
    )
}

/// Whether the command line asks for the version (`--version` or `-V`),
/// anywhere in `args`. A seam so the check is testable without the cached
/// `current()`.
fn wants_version<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .any(|a| a.as_ref() == "--version" || a.as_ref() == "-V")
}

/// The detected board, cached. The environment variable `TAILVISION_DT_MODEL`,
/// when set and non-empty, replaces the `/proc/device-tree/model` read (to
/// fake a board on a host or in CI). The first detection is logged.
pub fn current() -> Board {
    static BOARD: OnceLock<Board> = OnceLock::new();
    *BOARD.get_or_init(|| {
        let (board, model, source) = resolve(std::env::var("TAILVISION_DT_MODEL").ok(), || {
            std::fs::read("/proc/device-tree/model").unwrap_or_default()
        });
        // clap evaluates the boot-file defaults (and so gets here) before it
        // prints --version, so a log line would land ahead of the version.
        if wants_version(std::env::args()) {
            return board;
        }
        tracing::info!("{}", describe(board, &model, source));
        board
    })
}

/// The FAT boot partition, where an image builder or a PC leaves per-unit
/// files (hotspot password, Wi-Fi country) and the unit leaves its status.
/// Only a LicheeRV Nano falls back to /boot; elsewhere it is /boot/firmware
/// as before the LicheeRV work, so a development host never touches /boot.
/// (NetworkManager and rpicam-still are chosen by PATH, not by board.)
pub fn boot_dir() -> &'static str {
    boot_dir_in(current(), Path::new("/"))
}

/// `boot_dir()` for `board` on a filesystem rooted at `root`.
fn boot_dir_in(board: Board, root: &Path) -> &'static str {
    if board == Board::LicheeRvNano && !root.join("boot/firmware").is_dir() {
        "/boot"
    } else {
        "/boot/firmware"
    }
}

/// `name` on the boot partition, as a default for a command-line option.
pub fn boot_file(name: &str) -> String {
    format!("{}/{name}", boot_dir())
}

#[cfg(test)]
mod tests {
    #[test]
    fn wants_version_detects_both_flags_in_any_position() {
        use super::wants_version;
        assert!(wants_version(["tailvision", "--version"]));
        assert!(wants_version(["tailvision", "-V"]));
        assert!(wants_version(["--version", "serve"]));
        assert!(wants_version(["tailvision", "serve", "-V"]));
    }

    #[test]
    fn wants_version_rejects_other_args() {
        use super::wants_version;
        assert!(!wants_version(Vec::<String>::new()));
        assert!(!wants_version(["tailvision"]));
        assert!(!wants_version([
            "tailvision",
            "--verbose",
            "-v",
            "--versions"
        ]));
        assert!(!wants_version(["-V1", "version"]));
    }

    use super::*;

    fn b(m: &[u8]) -> Board {
        Board::from_model_bytes(m)
    }

    #[test]
    fn models() {
        assert_eq!(
            Board::from_model("Raspberry Pi Zero W Rev 1.1"),
            Board::RaspberryPi
        );
        assert_eq!(
            Board::from_model("Raspberry Pi Zero 2 W Rev 1.0"),
            Board::RaspberryPi
        );
        assert_eq!(Board::from_model("LicheeRv Nano "), Board::LicheeRvNano);
        assert_eq!(Board::from_model("Generic x86"), Board::Other);
    }

    #[test]
    fn raspberry_pi_nul_terminated() {
        for m in [
            &b"Raspberry Pi Zero W Rev 1.1\0"[..],
            b"Raspberry Pi Zero 2 W Rev 1.0\0",
            b"Raspberry Pi Zero Rev 1.3\0",
            b"Raspberry Pi Zero Rev 1.3",
            b"Raspberry Pi 4 Model B Rev 1.4\0",
        ] {
            assert_eq!(b(m), Board::RaspberryPi, "{m:?}");
        }
    }

    #[test]
    fn licheerv_variants() {
        for m in [
            &b"LicheeRv Nano"[..],
            b"LicheeRv Nano\0",
            b"Sipeed LicheeRV Nano\0",
            b"licheervnano",
            b"LICHEERV NANO",
            b"sipeed licheervnano\0",
        ] {
            assert_eq!(b(m), Board::LicheeRvNano, "{m:?}");
        }
    }

    #[test]
    fn case_variations() {
        assert_eq!(b(b"RASPBERRY PI ZERO W"), Board::RaspberryPi);
        assert_eq!(b(b"raspberry pi zero 2 w"), Board::RaspberryPi);
    }

    #[test]
    fn unknown_and_empty() {
        for m in [
            &b""[..],
            b"\0",
            b"\0\0\0",
            b"Generic x86",
            b"Lichee Pi 4A\0",
            b"Sipeed LicheeRV 86 Panel\0",
            b"Raspberry\0",
            b"BeagleBone Black",
            b"\xff\xfe\0",
        ] {
            assert_eq!(b(m), Board::Other, "{m:?}");
        }
    }

    #[test]
    fn only_trailing_nuls_are_stripped() {
        assert_eq!(b(b"Raspberry Pi Zero W\0\0"), Board::RaspberryPi);
        assert_eq!(b(b"Raspberry Pi Zero W\0junk"), Board::RaspberryPi);
    }

    #[test]
    fn other_raspberry_pi_models() {
        for m in [
            &b"Raspberry Pi 3 Model B Rev 1.2\0"[..],
            b"Raspberry Pi 3 Model B Plus Rev 1.3\0",
            b"Raspberry Pi 4 Model B Rev 1.5\0",
            b"Raspberry Pi Compute Module 4 Rev 1.0\0",
            b"Raspberry Pi 5 Model B Rev 1.0\0",
        ] {
            assert_eq!(b(m), Board::RaspberryPi, "{m:?}");
        }
    }

    #[test]
    fn trailing_whitespace_does_not_matter() {
        for m in [
            &b"Raspberry Pi Zero 2 W Rev 1.0\n"[..],
            b"Raspberry Pi Zero 2 W Rev 1.0 \0",
            b"Raspberry Pi Zero W Rev 1.1\r\n\0",
            b"  Raspberry Pi Zero W Rev 1.1  ",
        ] {
            assert_eq!(b(m), Board::RaspberryPi, "{m:?}");
        }
        assert_eq!(b(b"LicheeRv Nano\n\0"), Board::LicheeRvNano);
        for m in [&b"\n"[..], b" \0", b"\t\n\0"] {
            assert_eq!(b(m), Board::Other, "{m:?}");
        }
    }

    #[test]
    fn non_utf8_bytes_are_lossy_not_fatal() {
        assert_eq!(b(b"Raspberry Pi Zero W \xff\xfe\0"), Board::RaspberryPi);
        assert_eq!(b(b"\xffRaspberry Pi Zero 2 W\0"), Board::RaspberryPi);
        assert_eq!(b(b"Raspberry P\xffi Zero W\0"), Board::Other);
        assert_eq!(b(b"\x80\x81\x82"), Board::Other);
    }

    #[test]
    fn resolve_strips_only_nuls_from_the_model() {
        let (bd, m, s) = resolve(None, || b"Raspberry Pi Zero 2 W Rev 1.0\0".to_vec());
        assert_eq!(
            (bd, m.as_str(), s),
            (
                Board::RaspberryPi,
                "Raspberry Pi Zero 2 W Rev 1.0",
                ModelSource::DeviceTree
            )
        );
        let (bd, m, _) = resolve(None, || b"Raspberry Pi Zero W Rev 1.1\n\0".to_vec());
        assert_eq!(bd, Board::RaspberryPi);
        assert_eq!(m, "Raspberry Pi Zero W Rev 1.1\n");
        let (bd, m, _) = resolve(None, || b"\0".to_vec());
        assert_eq!((bd, m.as_str()), (Board::Other, ""));
    }

    #[test]
    fn env_override_replaces_device_tree() {
        let dt = || -> Vec<u8> { panic!("device tree read despite override") };
        let (bd, m, s) = resolve(Some("LicheeRV Nano".into()), dt);
        assert_eq!(
            (bd, m.as_str(), s),
            (Board::LicheeRvNano, "LicheeRV Nano", ModelSource::Env)
        );
        let (bd, _, s) = resolve(Some("Raspberry Pi Zero 2 W Rev 1.0".into()), dt);
        assert_eq!((bd, s), (Board::RaspberryPi, ModelSource::Env));
    }

    #[test]
    fn unset_or_empty_env_falls_back_to_device_tree() {
        for env in [None, Some(String::new())] {
            let (bd, m, s) = resolve(env, || b"LicheeRv Nano\0".to_vec());
            assert_eq!(bd, Board::LicheeRvNano);
            assert_eq!(m, "LicheeRv Nano");
            assert_eq!(s, ModelSource::DeviceTree);
        }
        let (bd, _, s) = resolve(None, Vec::new);
        assert_eq!((bd, s), (Board::Other, ModelSource::DeviceTree));
    }

    #[test]
    fn log_message() {
        assert_eq!(
            describe(
                Board::LicheeRvNano,
                "LicheeRv Nano",
                ModelSource::DeviceTree
            ),
            "board = LicheeRvNano (model \"LicheeRv Nano\", from device tree)"
        );
        assert_eq!(
            describe(Board::RaspberryPi, "Raspberry Pi Zero", ModelSource::Env),
            "board = RaspberryPi (model \"Raspberry Pi Zero\", from TAILVISION_DT_MODEL)"
        );
    }

    /// Removes its directory on drop, so a panicking test leaves nothing behind.
    struct TempDir(std::path::PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn boot_dir_choice() {
        let root = std::env::temp_dir().join(format!("tv-board-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _guard = TempDir(root.clone());
        std::fs::create_dir_all(root.join("boot")).unwrap();
        let all = [Board::RaspberryPi, Board::LicheeRvNano, Board::Other];
        // /boot/firmware absent: only the LicheeRV falls back to /boot
        for (board, want) in all
            .into_iter()
            .zip(["/boot/firmware", "/boot", "/boot/firmware"])
        {
            assert_eq!(boot_dir_in(board, &root), want, "{board:?}");
            assert_eq!(boot_dir_in(board, &root.join("missing")), want, "{board:?}");
        }
        // a plain file named firmware is not a boot partition
        std::fs::write(root.join("boot/firmware"), b"").unwrap();
        assert_eq!(boot_dir_in(Board::LicheeRvNano, &root), "/boot");
        std::fs::remove_file(root.join("boot/firmware")).unwrap();
        // /boot/firmware present: every board uses it
        std::fs::create_dir(root.join("boot/firmware")).unwrap();
        for board in all {
            assert_eq!(boot_dir_in(board, &root), "/boot/firmware", "{board:?}");
        }
    }

    #[test]
    fn boot_file_joins() {
        assert!(boot_file("x").ends_with("/x"));
        assert!(boot_file("x").starts_with(boot_dir()));
        assert_eq!(boot_file("x"), format!("{}/x", boot_dir()));
    }

    /// `boot_dir()` is one of the two real boot-partition paths whatever
    /// board the host (or `TAILVISION_DT_MODEL`) says it is; a constant
    /// empty or made-up path would send the hotspot password and status
    /// files somewhere else.
    #[test]
    fn boot_dir_is_a_boot_partition_path() {
        assert!(
            ["/boot", "/boot/firmware"].contains(&boot_dir()),
            "{}",
            boot_dir()
        );
        // and it is the one `boot_dir_in` picks for the detected board
        assert_eq!(boot_dir(), boot_dir_in(current(), Path::new("/")));
    }
}
