//! On-disk storage for recordings (MP4 plus JPEG stills) with retention.
//!
//! A recording is a *stem* such as `rec-20261217T101500Z-0001` and one or more
//! files that start with `<stem>.` (`<stem>.mp4`, `<stem>.glitch-1.jpg`, ...).
//! While being written, files carry a `.part` suffix; [`Allocation::finish`]
//! renames them atomically. Stems sort by creation time, so "oldest" is just
//! the smallest name — as long as the wall clock tells the truth. These boards
//! have no battery-backed clock, so right after boot a new recording can be
//! named *older* than what is already on disk; [`Store::finish`] therefore
//! never deletes the recording it has just published. Lookup for serving only
//! accepts plain file names that exist in the store as regular files.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Default store directory (next to `config.json`, see `config.rs`).
pub const DEFAULT_DIR: &str = "/var/lib/tailvision/recordings";
/// Retention defaults, sized for the boards' SD cards (never tmpfs; see
/// `record_preflight`) and for `encode_params`: a 60 s recording is about
/// 15 MB at the 2 Mbit/s minimum, 90 MB at the 12 Mbit/s typical and 150 MB
/// at the 20 Mbit/s maximum bitrate (plus a few small stills).
///
/// * `DEFAULT_MAX_COUNT` = 8 recordings at most (the age limit is implicit:
///   the oldest go first; there is no separate age setting).
/// * `DEFAULT_MAX_BYTES` = 512 MiB in total: three 60 s recordings at the
///   maximum bitrate, or about five at the typical one.
/// * `DEFAULT_MIN_FREE` = 256 MiB must stay free on the volume, enough for
///   one more maximum-bitrate 60 s recording (150 MB) plus the system's needs.
///
/// Retention never deletes the recording just finished, so one recording
/// larger than the byte limit is still kept.
pub const DEFAULT_MAX_COUNT: usize = 8;
pub const DEFAULT_MAX_BYTES: u64 = 512 * 1024 * 1024;
/// Refuse to start a recording with less free space than this.
pub const DEFAULT_MIN_FREE: u64 = 256 * 1024 * 1024;

const PART: &str = ".part";
const MAX_NAME: usize = 128;

#[derive(Debug)]
pub enum Error {
    /// Free space is below the threshold; nothing was allocated.
    LowSpace {
        free: u64,
        needed: u64,
        dir: PathBuf,
    },
    /// The requested file name is not acceptable or not in the store.
    BadName(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::LowSpace { free, needed, dir } => write!(
                f,
                "not enough free space for a recording in {}: {} MB free, {} MB required",
                dir.display(),
                free / 1_000_000,
                needed / 1_000_000
            ),
            Error::BadName(n) => write!(f, "no such recording file: {n:?}"),
            Error::Io(e) => write!(f, "recording store I/O error: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// One finished file in the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
}

/// A finished recording: all files sharing a stem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    pub stem: String,
    pub files: Vec<Entry>,
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    pub max_count: usize,
    pub max_bytes: u64,
    pub min_free: u64,
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Store {
            root: root.into(),
            max_count: DEFAULT_MAX_COUNT,
            max_bytes: DEFAULT_MAX_BYTES,
            min_free: DEFAULT_MIN_FREE,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Create the directory and remove stale `.part` files left by a crash.
    /// Returns how many were removed.
    pub fn open(&self) -> Result<usize, Error> {
        fs::create_dir_all(&self.root)?;
        let mut n = 0;
        for e in fs::read_dir(&self.root)? {
            let e = e?;
            if e.file_name().to_string_lossy().ends_with(PART)
                && e.file_type().is_ok_and(|t| t.is_file())
                && fs::remove_file(e.path()).is_ok()
            {
                n += 1;
            }
        }
        Ok(n)
    }

    /// Free bytes available to unprivileged writers on the store's filesystem.
    pub fn free_bytes(&self) -> Result<u64, Error> {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(self.root.as_os_str().as_bytes())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: c is a valid NUL-terminated path, st is a valid out buffer.
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok((st.f_bavail as u64).saturating_mul(st.f_frsize as u64))
    }

    /// Start a new recording. Fails with [`Error::LowSpace`] when free space
    /// is under `min_free`. Older recordings are NOT deleted to make room:
    /// retention runs on [`Allocation::finish`].
    pub fn allocate(&self) -> Result<Allocation, Error> {
        fs::create_dir_all(&self.root)?;
        let free = self.free_bytes()?;
        if free < self.min_free {
            return Err(Error::LowSpace {
                free,
                needed: self.min_free,
                dir: self.root.clone(),
            });
        }
        let ts = utc_stamp(SystemTime::now());
        loop {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed) % 10000;
            let stem = format!("rec-{ts}-{n:04}");
            // Reserve the stem by exclusively creating the main part file; also
            // refuse a stem that already has finished files (counter wrap).
            if self.stem_exists(&stem) {
                continue;
            }
            let part = self.root.join(format!("{stem}.mp4{PART}"));
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
            {
                Ok(_) => {
                    return Ok(Allocation {
                        root: self.root.clone(),
                        stem,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn stem_exists(&self, stem: &str) -> bool {
        let prefix = format!("{stem}.");
        fs::read_dir(&self.root)
            .map(|d| {
                d.flatten()
                    .any(|e| e.file_name().to_string_lossy().starts_with(&prefix))
            })
            .unwrap_or(false)
    }

    /// Finished recordings, oldest first.
    pub fn list(&self) -> Result<Vec<Recording>, Error> {
        let mut map: BTreeMap<String, Recording> = BTreeMap::new();
        let rd = match fs::read_dir(&self.root) {
            Ok(r) => r,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.into()),
        };
        for e in rd {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            if !valid_name(&name) || name.ends_with(PART) {
                continue;
            }
            let Ok(md) = fs::symlink_metadata(e.path()) else {
                continue;
            };
            if !md.is_file() {
                continue;
            }
            let Some((stem, _)) = name.split_once('.') else {
                continue;
            };
            let r = map.entry(stem.to_string()).or_insert_with(|| Recording {
                stem: stem.to_string(),
                files: vec![],
                bytes: 0,
            });
            r.bytes += md.len();
            r.files.push(Entry {
                name,
                size: md.len(),
            });
        }
        let mut v: Vec<_> = map.into_values().collect();
        for r in &mut v {
            r.files.sort_by(|a, b| a.name.cmp(&b.name));
        }
        Ok(v)
    }

    /// Delete the oldest recordings until at most `max_count` remain and the
    /// total is within `max_bytes`. Never empties the store: a recording that
    /// alone exceeds the limits is kept. Returns the deleted stems.
    ///
    /// "Oldest" is the smallest name. If the wall clock was behind when a
    /// recording was named (no battery-backed clock, before NTP syncs), that
    /// recording sorts oldest and a plain `enforce_retention` would delete it
    /// right after it was finished — a caller that has just finished a
    /// recording should use [`Store::finish`] or
    /// [`enforce_retention_keeping`](Self::enforce_retention_keeping) instead.
    pub fn enforce_retention(&self) -> Result<Vec<String>, Error> {
        self.trim(None)
    }

    /// Like [`enforce_retention`](Self::enforce_retention), but the recording
    /// with this stem is never deleted, whatever its name sorts to: it is
    /// dropped from the candidates before trimming while still counting
    /// toward the total size and count.
    pub fn enforce_retention_keeping(&self, keep: &str) -> Result<Vec<String>, Error> {
        self.trim(Some(keep))
    }

    fn trim(&self, keep: Option<&str>) -> Result<Vec<String>, Error> {
        let all = self.list()?;
        // The kept recording counts toward the limits but is not a candidate.
        let mut remaining = all.len();
        let mut total: u64 = all.iter().map(|r| r.bytes).sum();
        let mut candidates: Vec<Recording> = all
            .into_iter()
            .filter(|r| Some(r.stem.as_str()) != keep)
            .collect();
        let mut removed = vec![];
        // `remaining > 1` keeps the store non-empty; while `keep` is present
        // and still stored it is that one survivor, so every other recording
        // may go.
        while remaining > 1
            && !candidates.is_empty()
            && (remaining > self.max_count.max(1) || total > self.max_bytes)
        {
            let r = candidates.remove(0);
            for f in &r.files {
                let _ = fs::remove_file(self.root.join(&f.name));
            }
            total -= r.bytes;
            remaining -= 1;
            removed.push(r.stem);
        }
        Ok(removed)
    }

    /// Resolve a file name from a URL to a path inside the store. Only plain,
    /// non-hidden names of existing regular files (not symlinks, not `.part`)
    /// are accepted.
    pub fn lookup(&self, name: &str) -> Result<PathBuf, Error> {
        let bad = || Error::BadName(name.chars().take(64).collect());
        if !valid_name(name) || name.ends_with(PART) {
            return Err(bad());
        }
        let p = self.root.join(name);
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_file() => Ok(p),
            _ => Err(bad()),
        }
    }
}

/// An in-progress recording. Dropping it without [`finish`](Self::finish)
/// aborts it and removes its `.part` files.
#[derive(Debug)]
pub struct Allocation {
    root: PathBuf,
    stem: String,
}

impl Allocation {
    pub fn stem(&self) -> &str {
        &self.stem
    }

    /// Final name of the MP4 as served (`<stem>.mp4`).
    pub fn name(&self) -> String {
        format!("{}.mp4", self.stem)
    }

    /// Where to write the MP4 (`<stem>.mp4.part`).
    pub fn part_path(&self) -> PathBuf {
        self.root.join(format!("{}.mp4{PART}", self.stem))
    }

    /// Where to write an extra file such as `glitch-1.jpg`; it is published
    /// as `<stem>.glitch-1.jpg` by `finish`. `suffix` must be a valid name part.
    pub fn extra_part_path(&self, suffix: &str) -> Result<PathBuf, Error> {
        let full = format!("{}.{suffix}", self.stem);
        if !valid_name(&full) || full.ends_with(PART) {
            return Err(Error::BadName(suffix.to_string()));
        }
        Ok(self.root.join(format!("{full}{PART}")))
    }

    /// Atomically publish every `.part` file of this recording. The MP4 must
    /// exist. Returns the final names (MP4 first), then runs nothing else:
    /// call [`Store::enforce_retention`] afterwards (or use [`Store::finish`]).
    ///
    /// The renames are one file at a time: if one fails, the names renamed
    /// before it are already published (visible to `list` and `lookup`)
    /// without their siblings, and dropping the `Allocation` deletes the
    /// `.part` files that are left.
    pub fn finish(self) -> Result<Vec<String>, Error> {
        let parts = self.parts();
        let mp4 = format!("{}.mp4{PART}", self.stem);
        if !parts.contains(&mp4) {
            return Err(
                io::Error::new(io::ErrorKind::NotFound, "recording has no mp4 part").into(),
            );
        }
        let mut out = vec![];
        for p in &parts {
            let fin = &p[..p.len() - PART.len()];
            fs::rename(self.root.join(p), self.root.join(fin))?;
            out.push(fin.to_string());
        }
        out.sort_by_key(|n| !n.ends_with(".mp4"));
        // Disarm Drop: nothing left to remove.
        Ok(out)
    }

    /// Discard the recording and its `.part` files.
    pub fn abort(self) {}

    fn parts(&self) -> Vec<String> {
        let prefix = format!("{}.", self.stem);
        let mut v: Vec<String> = fs::read_dir(&self.root)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n.starts_with(&prefix) && n.ends_with(PART))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }
}

impl Drop for Allocation {
    fn drop(&mut self) {
        for p in self.parts() {
            let _ = fs::remove_file(self.root.join(p));
        }
    }
}

impl Store {
    /// Finish an allocation and apply retention. The recording just finished
    /// is never deleted, even if a skewed clock gave it the oldest name.
    /// Returns (published names, deleted stems).
    pub fn finish(&self, a: Allocation) -> Result<(Vec<String>, Vec<String>), Error> {
        let stem = a.stem().to_string();
        let names = a.finish()?;
        let removed = self.trim(Some(&stem))?;
        Ok((names, removed))
    }
}

/// Only `[A-Za-z0-9._-]`, not hidden, no `..`, bounded length.
fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= MAX_NAME
        && !n.starts_with('.')
        && !n.contains("..")
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `YYYYMMDDTHHMMSSZ` in UTC.
fn utc_stamp(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Self {
            let p = std::env::temp_dir().join(format!("tv-rec-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
        fn store(&self) -> Store {
            let mut s = Store::new(self.0.join("recs"));
            s.min_free = 0;
            s.open().unwrap();
            s
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn make(s: &Store, bytes: usize) -> String {
        let a = s.allocate().unwrap();
        fs::write(a.part_path(), vec![0u8; bytes]).unwrap();
        let (names, _) = s.finish(a).unwrap();
        names[0].clone()
    }

    #[test]
    fn stamp_known_dates() {
        assert_eq!(utc_stamp(UNIX_EPOCH), "19700101T000000Z");
        assert_eq!(
            utc_stamp(UNIX_EPOCH + Duration::from_secs(1_709_210_096)),
            "20240229T123456Z"
        );
    }

    #[test]
    fn allocate_finish_and_names() {
        let t = Tmp::new("fin");
        let s = t.store();
        let a = s.allocate().unwrap();
        assert!(valid_name(&a.name()));
        assert!(a.part_path().to_string_lossy().ends_with(".mp4.part"));
        fs::write(a.part_path(), b"mp4").unwrap();
        fs::write(a.extra_part_path("glitch-1.jpg").unwrap(), b"jpg").unwrap();
        let name = a.name();
        assert!(s.lookup(&name).is_err(), "unfinished not servable");
        let names = a.finish().unwrap();
        assert_eq!(names[0], name);
        assert_eq!(names.len(), 2);
        assert_eq!(fs::read(s.lookup(&name).unwrap()).unwrap(), b"mp4");
        let l = s.list().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].bytes, 6);
    }

    #[test]
    fn unique_and_sortable() {
        let t = Tmp::new("uniq");
        let s = t.store();
        let names: Vec<_> = (0..5).map(|_| make(&s, 1)).collect();
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 5);
    }

    #[test]
    fn abort_and_drop_remove_parts() {
        let t = Tmp::new("abort");
        let s = t.store();
        let a = s.allocate().unwrap();
        fs::write(a.part_path(), b"x").unwrap();
        a.abort();
        let b = s.allocate().unwrap();
        drop(b);
        assert_eq!(fs::read_dir(s.root()).unwrap().count(), 0);
    }

    #[test]
    fn finish_without_mp4_part_fails() {
        let t = Tmp::new("nomp4");
        let s = t.store();
        let a = s.allocate().unwrap();
        fs::remove_file(a.part_path()).unwrap();
        assert!(a.finish().is_err());
    }

    #[test]
    fn retention_by_count() {
        let t = Tmp::new("cnt");
        let mut s = t.store();
        s.max_count = 3;
        let names: Vec<_> = (0..5).map(|_| make(&s, 10)).collect();
        let left: Vec<_> = s
            .list()
            .unwrap()
            .into_iter()
            .map(|r| r.files[0].name.clone())
            .collect();
        let mut want = names.clone();
        want.sort();
        assert_eq!(left, want[2..]);
    }

    #[test]
    fn retention_by_size_keeps_newest() {
        let t = Tmp::new("size");
        let mut s = t.store();
        s.max_bytes = 250;
        let names: Vec<_> = (0..4).map(|_| make(&s, 100)).collect();
        let l = s.list().unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].files[0].name, *names.last().unwrap());
        // A single recording over the limit is still kept.
        s.max_bytes = 10;
        s.enforce_retention().unwrap();
        assert_eq!(s.list().unwrap().len(), 1);
    }

    #[test]
    fn retention_deletes_all_files_of_stem() {
        let t = Tmp::new("stemdel");
        let mut s = t.store();
        s.max_count = 1;
        let a = s.allocate().unwrap();
        fs::write(a.part_path(), b"m").unwrap();
        fs::write(a.extra_part_path("a.jpg").unwrap(), b"j").unwrap();
        s.finish(a).unwrap();
        make(&s, 1);
        assert_eq!(fs::read_dir(s.root()).unwrap().count(), 1);
    }

    #[test]
    fn retention_keeps_just_finished_despite_old_clock() {
        // A board whose clock is behind (booted before NTP syncs) names its
        // new recording *older* than the files already on disk; finishing it
        // at max_count must not delete it.
        let t = Tmp::new("oldclk");
        let mut s = t.store();
        s.max_count = 3;
        let mut future = vec![];
        for n in ["0001", "0002", "0003"] {
            let stem = format!("rec-29991231T000000Z-{n}");
            fs::write(s.root().join(format!("{stem}.mp4")), b"x").unwrap();
            future.push(stem);
        }
        let a = s.allocate().unwrap();
        fs::write(a.part_path(), b"x").unwrap();
        let (names, removed) = s.finish(a).unwrap();
        assert!(
            s.lookup(&names[0]).is_ok(),
            "the just-finished recording was deleted by retention"
        );
        assert_eq!(fs::read(s.lookup(&names[0]).unwrap()).unwrap(), b"x");
        assert_eq!(removed, vec![future[0].clone()], "oldest candidate goes");
        let left: Vec<_> = s
            .list()
            .unwrap()
            .into_iter()
            .map(|r| r.files[0].name.clone())
            .collect();
        assert_eq!(left.len(), 3);
        assert!(left.contains(&names[0]));
    }

    #[test]
    fn retention_keeping_counts_toward_size_and_survives() {
        let t = Tmp::new("keepsize");
        let s = t.store();
        let first = make(&s, 100);
        // The kept recording's bytes count: 100 free + 100 kept alone is at
        // max_bytes, so every other recording goes while the kept one stays.
        let a = s.allocate().unwrap();
        fs::write(a.part_path(), vec![0u8; 100]).unwrap();
        // Shrink the limit behind `Store`'s back only for this check.
        let mut s2 = s.clone();
        s2.max_bytes = 150;
        let (names, removed) = s2.finish(a).unwrap();
        assert!(s2.lookup(&names[0]).is_ok());
        assert_eq!(removed.len(), 1);
        assert_eq!(s.list().unwrap().len(), 1);
        assert_eq!(s.list().unwrap()[0].files[0].name, names[0]);
        assert!(s.lookup(&first).is_err());
    }

    #[test]
    fn stale_parts_removed_on_open() {
        let t = Tmp::new("stale");
        let s = t.store();
        let keep = make(&s, 1);
        fs::write(s.root().join("rec-x-0001.mp4.part"), b"x").unwrap();
        fs::write(s.root().join("rec-x-0001.a.jpg.part"), b"x").unwrap();
        assert_eq!(s.open().unwrap(), 2);
        assert!(s.lookup(&keep).is_ok());
        assert_eq!(fs::read_dir(s.root()).unwrap().count(), 1);
    }

    #[test]
    fn low_space_refused() {
        let t = Tmp::new("space");
        let mut s = t.store();
        s.min_free = u64::MAX;
        let e = s.allocate().unwrap_err();
        assert!(matches!(e, Error::LowSpace { .. }));
        assert!(e.to_string().contains("not enough free space"));
        assert_eq!(fs::read_dir(s.root()).unwrap().count(), 0);
        s.min_free = 1;
        assert!(s.free_bytes().unwrap() > 0);
    }

    #[test]
    fn lookup_rejects_traversal_and_oddities() {
        let t = Tmp::new("trav");
        let s = t.store();
        let good = make(&s, 1);
        fs::write(t.0.join("secret.mp4"), b"s").unwrap();
        fs::write(s.root().join(".hidden.mp4"), b"h").unwrap();
        fs::write(s.root().join("x.mp4.part"), b"p").unwrap();
        fs::create_dir(s.root().join("dir.mp4")).unwrap();
        std::os::unix::fs::symlink(t.0.join("secret.mp4"), s.root().join("link.mp4")).unwrap();
        for bad in [
            "../secret.mp4",
            "..",
            ".",
            "",
            "a/../../secret.mp4",
            "/etc/passwd",
            "sub/x.mp4",
            "..\\secret.mp4",
            "%2e%2e%2fsecret.mp4",
            "a..b.mp4",
            ".hidden.mp4",
            "x.mp4.part",
            "dir.mp4",
            "link.mp4",
            "missing.mp4",
            "nul\0.mp4",
            "sp ace.mp4",
        ] {
            assert!(s.lookup(bad).is_err(), "{bad:?} must be rejected");
        }
        assert!(s.lookup(&good).is_ok());
    }

    #[test]
    fn list_skips_foreign_and_part_files() {
        let t = Tmp::new("list");
        let s = t.store();
        make(&s, 5);
        fs::write(s.root().join(".hidden"), b"h").unwrap();
        fs::write(s.root().join("noext"), b"h").unwrap();
        fs::write(s.root().join("rec-1.mp4.part"), b"h").unwrap();
        let l = s.list().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].bytes, 5);
    }
}
