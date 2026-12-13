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

pub fn current() -> Board {
    static BOARD: OnceLock<Board> = OnceLock::new();
    *BOARD.get_or_init(|| {
        let model = std::fs::read("/proc/device-tree/model").unwrap_or_default();
        Board::from_model_bytes(&model)
    })
}

/// The FAT boot partition, where an image builder or a PC leaves per-unit
/// files (hotspot password, Wi-Fi country) and the unit leaves its status.
pub fn boot_dir() -> &'static str {
    boot_dir_in(Path::new("/"))
}

/// `boot_dir()` for a filesystem rooted at `root`.
fn boot_dir_in(root: &Path) -> &'static str {
    if root.join("boot/firmware").is_dir() {
        "/boot/firmware"
    } else {
        "/boot"
    }
}

/// `name` on the boot partition, as a default for a command-line option.
pub fn boot_file(name: &str) -> String {
    format!("{}/{name}", boot_dir())
}

#[cfg(test)]
mod tests {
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
    fn boot_dir_choice() {
        let root = std::env::temp_dir().join(format!("tv-board-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("boot")).unwrap();
        assert_eq!(boot_dir_in(&root), "/boot");
        // a plain file named firmware is not a boot partition
        std::fs::write(root.join("boot/firmware"), b"").unwrap();
        assert_eq!(boot_dir_in(&root), "/boot");
        std::fs::remove_file(root.join("boot/firmware")).unwrap();
        std::fs::create_dir(root.join("boot/firmware")).unwrap();
        assert_eq!(boot_dir_in(&root), "/boot/firmware");
        assert_eq!(boot_dir_in(&root.join("missing")), "/boot");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn boot_file_joins() {
        assert!(boot_file("x").ends_with("/x"));
        assert!(boot_file("x").starts_with(boot_dir()));
    }
}
