// SPDX-License-Identifier: MIT
//! Checks before a recording starts: the target directory must not be RAM
//! (tmpfs/ramfs), must have room for the file, and the board must have enough
//! available memory. On the LicheeRV Nano /tmp, /dev/shm and /var/log are
//! tmpfs (~64 MB) and MemAvailable is about 50 MB; /root is ext4 on the SD card.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const TMPFS_MAGIC: u64 = 0x0102_1994;
const RAMFS_MAGIC: u64 = 0x8584_58f6;
const MB: u64 = 1024 * 1024;

/// What the checks found, when none of them refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preflight {
    pub free_bytes: u64,
    /// `None` when MemAvailable could not be read (the memory check was skipped).
    pub mem_available: Option<u64>,
    /// Set when the recording is allowed but tight; show it to the user.
    pub warning: Option<String>,
}

/// Expected size of a recording: payload at `bitrate_bps` plus 10% container overhead.
pub fn expected_bytes(bitrate_bps: u64, seconds: u64) -> u64 {
    let payload = bitrate_bps.saturating_mul(seconds) / 8;
    payload.saturating_add(payload / 10)
}

pub fn check(dir: &Path, expected_bytes: u64, min_mem_available: u64) -> Result<Preflight, String> {
    check_with(
        dir,
        expected_bytes,
        min_mem_available,
        Path::new("/proc/meminfo"),
    )
}

pub fn check_with(
    dir: &Path,
    expected_bytes: u64,
    min_mem_available: u64,
    meminfo: &Path,
) -> Result<Preflight, String> {
    let (free_bytes, f_type) = fs_info(dir)?;
    if f_type == TMPFS_MAGIC || f_type == RAMFS_MAGIC {
        return Err(format!(
            "recordings dir {} is in RAM (tmpfs); use a directory on the SD card such as /root/recordings",
            dir.display()
        ));
    }
    if free_bytes < expected_bytes {
        return Err(format!(
            "not enough space: need ~{} MB, {} MB free on {}",
            expected_bytes.div_ceil(MB),
            free_bytes / MB,
            dir.display()
        ));
    }
    let mut warnings = Vec::new();
    let mem_available = std::fs::read_to_string(meminfo)
        .ok()
        .and_then(|t| parse_mem_available(&t));
    match mem_available {
        Some(avail) if avail < min_mem_available => {
            return Err(format!(
                "not enough memory: {} MB available, recording needs {} MB",
                avail / MB,
                min_mem_available.div_ceil(MB)
            ));
        }
        Some(_) => {}
        None => warnings.push("MemAvailable unknown; memory not checked".to_string()),
    }
    if free_bytes < expected_bytes.saturating_mul(2) {
        warnings.push(format!(
            "low disk space: {} MB free on {}, recording needs ~{} MB",
            free_bytes / MB,
            dir.display(),
            expected_bytes.div_ceil(MB)
        ));
    }
    Ok(Preflight {
        free_bytes,
        mem_available,
        warning: if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("; "))
        },
    })
}

/// MemAvailable from /proc/meminfo text, in bytes.
pub fn parse_mem_available(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    kb.checked_mul(1024)
}

/// (free bytes for unprivileged users, filesystem magic) of the filesystem holding `dir`.
// The libc field types differ per target (u32/i32 on 32-bit ARM, u64/i64 on
// riscv64 and x86_64), so the casts are needed on some targets and not others.
#[allow(clippy::unnecessary_cast)]
fn fs_info(dir: &Path) -> Result<(u64, u64), String> {
    let c = CString::new(dir.as_os_str().as_bytes())
        .map_err(|_| format!("bad recordings dir {}", dir.display()))?;
    let mut sv: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut sv) } != 0 {
        return Err(format!(
            "cannot check {}: {}",
            dir.display(),
            std::io::Error::last_os_error()
        ));
    }
    let mut sf: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut sf) } != 0 {
        return Err(format!(
            "cannot check {}: {}",
            dir.display(),
            std::io::Error::last_os_error()
        ));
    }
    let free = (sv.f_bavail as u64).saturating_mul(sv.f_frsize as u64);
    // f_type is signed 32-bit on some targets: keep the low 32 bits only.
    let f_type = (sf.f_type as i64 as u64) & 0xffff_ffff;
    Ok((free, f_type))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meminfo_file(name: &str, text: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("tv-preflight-{}-{name}", std::process::id()));
        std::fs::write(&p, text).unwrap();
        p
    }

    fn real_disk_dir() -> Option<std::path::PathBuf> {
        let cwd = std::env::current_dir().ok()?;
        let (_, t) = fs_info(&cwd).ok()?;
        (t != TMPFS_MAGIC && t != RAMFS_MAGIC).then_some(cwd)
    }

    #[test]
    fn meminfo_parsing() {
        let t = "MemTotal: 100 kB\nMemAvailable:   51200 kB\nCached: 1 kB\n";
        assert_eq!(parse_mem_available(t), Some(51200 * 1024));
        assert_eq!(parse_mem_available("MemTotal: 100 kB\n"), None);
        assert_eq!(parse_mem_available("MemAvailable: junk kB\n"), None);
    }

    #[test]
    fn expected_size() {
        // 8 Mbit/s for 10 s = 10 MB (decimal), +10%.
        assert_eq!(expected_bytes(8_000_000, 10), 11_000_000);
        assert_eq!(expected_bytes(0, 10), 0);
        assert_eq!(
            expected_bytes(u64::MAX, u64::MAX),
            u64::MAX / 8 + u64::MAX / 80
        );
    }

    #[test]
    fn tmpfs_is_refused() {
        let shm = Path::new("/dev/shm");
        if !shm.is_dir() || fs_info(shm).map(|x| x.1) != Ok(TMPFS_MAGIC) {
            return; // no tmpfs here
        }
        let mi = meminfo_file("tmpfs", "MemAvailable: 999999 kB\n");
        let e = check_with(shm, 1, 1, &mi).unwrap_err();
        assert_eq!(
            e,
            "recordings dir /dev/shm is in RAM (tmpfs); use a directory on the SD card such as /root/recordings"
        );
        let _ = std::fs::remove_file(mi);
    }

    #[test]
    fn space_and_memory_messages() {
        let Some(dir) = real_disk_dir() else { return };
        let mi = meminfo_file("mem", "MemAvailable: 18432 kB\n");
        let e = check_with(&dir, u64::MAX / 2, 0, &mi).unwrap_err();
        assert!(e.starts_with("not enough space: need ~"), "{e}");
        assert!(e.ends_with(&format!(" free on {}", dir.display())), "{e}");
        let e = check_with(&dir, 1, 32 * MB, &mi).unwrap_err();
        assert_eq!(
            e,
            "not enough memory: 18 MB available, recording needs 32 MB"
        );
        let ok = check_with(&dir, 1, 16 * MB, &mi).unwrap();
        assert_eq!(ok.mem_available, Some(18 * MB));
        assert_eq!(ok.warning, None);
        let _ = std::fs::remove_file(mi);
    }

    #[test]
    fn warns_when_tight_and_when_memory_unknown() {
        let Some(dir) = real_disk_dir() else { return };
        let (free, _) = fs_info(&dir).unwrap();
        let mi = meminfo_file("nomem", "MemTotal: 1 kB\n");
        // free is between 1x and 2x of expected -> allowed with a warning.
        let exp = free - free / 4;
        let ok = check_with(&dir, exp, 1, &mi).unwrap();
        assert_eq!(ok.mem_available, None);
        let w = ok.warning.unwrap();
        assert!(w.contains("low disk space"), "{w}");
        assert!(w.contains("MemAvailable unknown"), "{w}");
        let _ = std::fs::remove_file(mi);
    }

    #[test]
    fn missing_dir() {
        let e = check(Path::new("/nonexistent/tv-dir"), 1, 0).unwrap_err();
        assert!(e.starts_with("cannot check /nonexistent/tv-dir"), "{e}");
    }

    #[test]
    fn mem_available_exactly_at_minimum_is_allowed() {
        let Some(dir) = real_disk_dir() else { return };
        let mi = meminfo_file("memeq", "MemAvailable: 20480 kB\n");
        // 20 MB available: exactly the minimum passes, one byte more fails.
        let ok = check_with(&dir, 1, 20 * MB, &mi).unwrap();
        assert_eq!(ok.mem_available, Some(20 * MB));
        let e = check_with(&dir, 1, 20 * MB + 1, &mi).unwrap_err();
        // available is shown rounded down, the requirement rounded up.
        assert_eq!(
            e,
            "not enough memory: 20 MB available, recording needs 21 MB"
        );
        let _ = std::fs::remove_file(mi);
    }

    #[test]
    fn unreadable_meminfo_warns_and_reports_free_space() {
        let Some(dir) = real_disk_dir() else { return };
        let missing = std::env::temp_dir().join("tv-preflight-no-such-meminfo");
        let ok = check_with(&dir, 1, u64::MAX, &missing).unwrap();
        assert_eq!(ok.mem_available, None);
        assert_eq!(
            ok.warning.as_deref(),
            Some("MemAvailable unknown; memory not checked")
        );
        assert!(ok.free_bytes > 0);
    }

    #[test]
    fn low_disk_warning_text_and_threshold() {
        let Some(dir) = real_disk_dir() else { return };
        let (free, _) = fs_info(&dir).unwrap();
        if free < 64 * MB {
            return; // too small to place margins around the 2x line
        }
        let mi = meminfo_file("lowdisk", "MemAvailable: 999999 kB\n");
        // Comfortably above half of free: warns, with the exact text.
        let exp = free / 2 + free / 8;
        let ok = check_with(&dir, exp, 1, &mi).unwrap();
        let w = ok.warning.unwrap();
        assert!(
            w.starts_with("low disk space: ") && w.contains(" MB free on "),
            "{w}"
        );
        assert!(
            w.ends_with(&format!(
                " on {}, recording needs ~{} MB",
                dir.display(),
                exp.div_ceil(MB)
            )),
            "{w}"
        );
        assert!(!w.contains(';'), "{w}");
        // Comfortably below half of free: no warning.
        let ok = check_with(&dir, free / 2 - free / 8, 1, &mi).unwrap();
        assert_eq!(ok.warning, None);
        // free is reported as measured.
        assert!(ok.free_bytes.abs_diff(free) < free / 8);
        let _ = std::fs::remove_file(mi);
    }

    #[test]
    fn mem_available_parsing_edges() {
        // Only the key: no value.
        assert_eq!(parse_mem_available("MemAvailable:\n"), None);
        // Key must be at the start of the line.
        assert_eq!(parse_mem_available(" MemAvailable: 5 kB\n"), None);
        assert_eq!(parse_mem_available("XMemAvailable: 5 kB\n"), None);
        // Overflow of kB -> bytes is None, not a wrapped value.
        assert_eq!(
            parse_mem_available(&format!("MemAvailable: {} kB\n", u64::MAX)),
            None
        );
        assert_eq!(parse_mem_available("MemAvailable: 0 kB\n"), Some(0));
        // First MemAvailable line wins.
        assert_eq!(
            parse_mem_available("MemAvailable: 1 kB\nMemAvailable: 2 kB\n"),
            Some(1024)
        );
    }

    #[test]
    fn expected_bytes_rounding() {
        // payload = 10 bytes/s * 1 s... 80 bps for 1 s = 10 B, overhead 1 B.
        assert_eq!(expected_bytes(80, 1), 11);
        assert_eq!(expected_bytes(8, 1), 1);
        assert_eq!(expected_bytes(8_000_000, 0), 0);
        assert_eq!(expected_bytes(u64::MAX, 2), u64::MAX / 8 + u64::MAX / 80); // saturates
    }

    #[test]
    fn fs_info_rejects_interior_nul() {
        let e = fs_info(Path::new("/tmp/a\0b")).unwrap_err();
        assert!(e.starts_with("bad recordings dir "), "{e}");
    }

    /// Filesystem type of the mount at `point`, from /proc/mounts.
    fn mounted_type(point: &str) -> Option<String> {
        let t = std::fs::read_to_string("/proc/mounts").ok()?;
        t.lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>())
            .find(|f| f.get(1) == Some(&point))
            .and_then(|f| f.get(2).map(|s| s.to_string()))
    }

    #[test]
    fn fs_info_reports_magic_and_free_space_of_a_real_mount() {
        // An existing directory must be readable (kills inverted error checks).
        let (free, f_type) = fs_info(Path::new("/")).unwrap();
        assert!(free > 1024, "free {free}");
        assert_ne!(f_type, 1);
        assert_ne!(f_type, 0xffff_ffff);
        assert_ne!(f_type, TMPFS_MAGIC | RAMFS_MAGIC);
        // The low 32 bits of a known filesystem magic come back exactly.
        if mounted_type("/dev/shm").as_deref() == Some("tmpfs") {
            let (_, t) = fs_info(Path::new("/dev/shm")).unwrap();
            assert_eq!(t, TMPFS_MAGIC);
            let mi = meminfo_file("shmmagic", "MemAvailable: 999999 kB\n");
            let e = check_with(Path::new("/dev/shm"), 1, 1, &mi).unwrap_err();
            assert!(e.contains("is in RAM"), "{e}");
            let _ = std::fs::remove_file(mi);
        }
        if mounted_type("/").as_deref() == Some("ext4") {
            assert_eq!(fs_info(Path::new("/")).unwrap().1, 0xEF53);
        }
    }

    #[test]
    fn fs_info_on_missing_dir_names_the_dir() {
        let e = fs_info(Path::new("/nonexistent/tv-dir")).unwrap_err();
        assert!(e.starts_with("cannot check /nonexistent/tv-dir: "), "{e}");
    }
}
