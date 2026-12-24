// SPDX-License-Identifier: MIT
//! Preflight before a recording: RAM-backed dirs, low disk, low memory and
//! malformed input. The filesystem checks use real statvfs/statfs, so the
//! tests that need a disk directory or a tmpfs skip when the host has none.

#[allow(dead_code)]
#[path = "../src/record_preflight.rs"]
mod record_preflight;

#[path = "support/paths.rs"]
mod paths;

use record_preflight::{check, check_with, expected_bytes, parse_mem_available};
use std::path::{Path, PathBuf};

const MB: u64 = 1024 * 1024;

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

fn meminfo(name: &str, text: &str) -> Tmp {
    let p = std::env::temp_dir().join(format!("tv-pfcases-{}-{name}", std::process::id()));
    std::fs::write(&p, text).unwrap();
    Tmp(p)
}

/// A directory on a real (non-RAM) filesystem, if the host has one.
fn disk_dir() -> Option<PathBuf> {
    let dir = paths::repo_root();
    let mi = meminfo("probe", "MemAvailable: 1 kB\n");
    let r = check_with(&dir, 0, 0, &mi);
    match r {
        Ok(_) => Some(dir),
        Err(e) if e.contains("in RAM") => None,
        Err(e) => panic!("unexpected: {e}"),
    }
}

fn tmpfs_dir() -> Option<PathBuf> {
    let shm = PathBuf::from("/dev/shm");
    let mi = meminfo("probe2", "MemAvailable: 1 kB\n");
    let r = check_with(&shm, 0, 0, &mi);
    matches!(r, Err(ref e) if e.contains("in RAM")).then_some(shm)
}

fn free_of(dir: &Path) -> u64 {
    let mi = meminfo("free", "MemAvailable: 1 kB\n");
    check_with(dir, 0, 0, &mi).unwrap().free_bytes
}

#[test]
fn tmpfs_target_is_refused_naming_the_path() {
    let Some(shm) = tmpfs_dir() else { return };
    let mi = meminfo("tmpfs", "MemAvailable: 999999 kB\n");
    let e = check_with(&shm, 1, 1, &mi).unwrap_err();
    assert!(e.contains("/dev/shm"), "{e}");
    assert!(e.contains("RAM"), "{e}");
    assert!(
        e.contains("/root/recordings"),
        "should point at the SD card: {e}"
    );
    // A subdirectory of a tmpfs is just as bad, and the message names it.
    let sub = shm.join(format!("tv-pfcases-sub-{}", std::process::id()));
    std::fs::create_dir_all(&sub).unwrap();
    let e = check_with(&sub, 1, 1, &mi).unwrap_err();
    assert!(e.contains(&sub.display().to_string()), "{e}");
    let _ = std::fs::remove_dir(sub);
    // Refused even with zero needs: RAM is refused before size is looked at.
    assert!(check_with(&shm, 0, 0, &mi).is_err());
}

#[test]
fn too_little_disk_is_refused_with_sizes() {
    let Some(dir) = disk_dir() else { return };
    let mi = meminfo("disk", "MemAvailable: 999999 kB\n");
    let free = free_of(&dir);
    // Estimated size from bitrate and seconds, far bigger than any disk.
    let need = expected_bytes(u64::MAX / 16, 3600);
    let e = check_with(&dir, need, 0, &mi).unwrap_err();
    assert!(e.starts_with("not enough space: need ~"), "{e}");
    assert!(
        e.contains(&format!("{} MB free", free / MB)) || e.contains(" MB free"),
        "{e}"
    );
    assert!(e.contains(&dir.display().to_string()), "{e}");
    // Just over free is refused; (almost) just under is allowed with a warning.
    let e = check_with(&dir, free + 64 * MB, 0, &mi).unwrap_err();
    assert!(e.contains("not enough space"), "{e}");
}

#[test]
fn tight_disk_warns_roomy_disk_does_not() {
    let Some(dir) = disk_dir() else { return };
    let mi = meminfo("tight", "MemAvailable: 999999 kB\n");
    let free = free_of(&dir);
    if free < 1024 * MB {
        return; // too small to place the 1x..2x window robustly
    }
    let tight = check_with(&dir, free - free / 4, 0, &mi).unwrap();
    assert!(tight.warning.unwrap().contains("low disk space"));
    // 8 Mbit/s for 60 s is ~66 MB: fine on any 1 GB+ disk, no warning.
    let need = expected_bytes(8_000_000, 60);
    assert_eq!(need, 66_000_000);
    if free > 4 * need {
        let ok = check_with(&dir, need, 16 * MB, &mi).unwrap();
        assert_eq!(ok.warning, None);
        assert_eq!(ok.mem_available, Some(999999 * 1024));
    }
}

#[test]
fn low_mem_available_is_refused_with_plain_message() {
    let Some(dir) = disk_dir() else { return };
    // LicheeRV: ~45 MB available, a recording wants 48 MB.
    let mi = meminfo("lowmem", "MemTotal: 131072 kB\nMemAvailable: 46080 kB\n");
    let e = check_with(&dir, 1, 48 * MB, &mi).unwrap_err();
    assert_eq!(
        e,
        "not enough memory: 45 MB available, recording needs 48 MB"
    );
    // Exactly the minimum passes; one kB below is refused.
    let at = meminfo("atmem", "MemAvailable: 49152 kB\n");
    assert!(check_with(&dir, 1, 48 * MB, &at).is_ok());
    let below = meminfo("belowmem", "MemAvailable: 49151 kB\n");
    assert!(check_with(&dir, 1, 48 * MB, &below).is_err());
}

#[test]
fn root_like_disk_with_plenty_of_room_passes_clean() {
    // Cannot mount 100 GB ext4 on a host; use the real disk and ask for what a
    // 20 s, 8 Mbit/s recording needs, with LicheeRV-like memory.
    let Some(dir) = disk_dir() else { return };
    let free = free_of(&dir);
    let need = expected_bytes(8_000_000, 20);
    if free < 8 * need {
        return;
    }
    let mi = meminfo("ok", "MemAvailable: 62000 kB\n");
    let p = check_with(&dir, need, 32 * MB, &mi).unwrap();
    assert!(p.free_bytes >= need);
    assert_eq!(p.mem_available, Some(62000 * 1024));
    assert_eq!(p.warning, None);
}

#[test]
fn malformed_meminfo_never_panics() {
    let Some(dir) = disk_dir() else { return };
    let cases: &[&str] = &[
        "",
        "\n\n",
        "MemAvailable:",
        "MemAvailable: kB",
        "MemAvailable: -5 kB",
        "MemAvailable: 12abc kB",
        "MemAvailable: 99999999999999999999999 kB",
        "MemAvailable: 18446744073709551615 kB",
        "memavailable: 5 kB",
        "\u{0}\u{1}garbage\u{ff}",
    ];
    for (i, t) in cases.iter().enumerate() {
        let mi = meminfo(&format!("bad{i}"), t);
        // Unparseable memory is not a refusal: the check is skipped with a warning.
        match check_with(&dir, 1, MB, &mi) {
            Ok(p) => {
                if p.mem_available.is_none() {
                    assert!(p.warning.unwrap().contains("MemAvailable unknown"), "{t:?}");
                }
            }
            Err(e) => assert!(e.starts_with("not enough memory"), "{t:?}: {e}"),
        }
    }
    // Missing and non-UTF-8 files behave the same way.
    let missing = Path::new("/nonexistent/tv-meminfo");
    let p = check_with(&dir, 1, MB, missing).unwrap();
    assert_eq!(p.mem_available, None);
    assert!(p.warning.unwrap().contains("MemAvailable unknown"));
    let bin = Tmp(std::env::temp_dir().join(format!("tv-pfcases-bin-{}", std::process::id())));
    std::fs::write(&bin, [0xffu8, 0xfe, 0x00]).unwrap();
    assert_eq!(check_with(&dir, 1, MB, &bin).unwrap().mem_available, None);
}

#[test]
fn parse_mem_available_edges() {
    assert_eq!(parse_mem_available(""), None);
    assert_eq!(parse_mem_available("MemAvailable:"), None);
    assert_eq!(parse_mem_available("MemAvailable: -1 kB"), None);
    assert_eq!(parse_mem_available("MemAvailable: u64max kB"), None);
    // kB * 1024 overflows u64.
    assert_eq!(
        parse_mem_available("MemAvailable: 18446744073709551615 kB"),
        None
    );
    assert_eq!(parse_mem_available("MemAvailable: 0 kB"), Some(0));
    assert_eq!(parse_mem_available("MemAvailable:\t 7 kB\n"), Some(7168));
    // The first MemAvailable wins; a prefix lookalike is not it.
    assert_eq!(
        parse_mem_available("MemAvailableX: 9 kB\nMemAvailable: 3 kB\n"),
        Some(3072)
    );
}

#[test]
fn bad_directories_give_errors() {
    for p in ["/nonexistent/tv-dir", "", "/proc/self/nonexistent"] {
        let e = check(Path::new(p), 1, 0).unwrap_err();
        assert!(e.contains("cannot check"), "{p:?}: {e}");
    }
    let e = check(Path::new("/tmp/a\0b"), 1, 0).unwrap_err();
    assert!(e.starts_with("bad recordings dir"), "{e}");
}

#[test]
fn expected_bytes_saturates_and_scales() {
    assert_eq!(expected_bytes(8_000_000, 10), 11_000_000);
    assert_eq!(expected_bytes(0, 60), 0);
    assert_eq!(expected_bytes(8_000_000, 0), 0);
    assert!(expected_bytes(u64::MAX, u64::MAX) > u64::MAX / 9);
    // Monotonic in both inputs.
    assert!(expected_bytes(4_000_000, 20) > expected_bytes(4_000_000, 10));
    assert!(expected_bytes(8_000_000, 20) > expected_bytes(4_000_000, 20));
}
