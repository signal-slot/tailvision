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
        let model = String::from_utf8_lossy(&model);
        Board::from_model(model.trim_end_matches('\0'))
    })
}

/// The FAT boot partition, where an image builder or a PC leaves per-unit
/// files (hotspot password, Wi-Fi country) and the unit leaves its status.
pub fn boot_dir() -> &'static str {
    if Path::new("/boot/firmware").is_dir() {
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
}
