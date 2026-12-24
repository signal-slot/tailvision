// SPDX-License-Identifier: MIT
//! Retention limits and safe lookup of src/recordings.rs, in a temporary
//! directory.

#[path = "../src/recordings.rs"]
#[allow(dead_code)]
mod recordings;

use recordings::*;
use std::fs;
use std::path::{Path, PathBuf};

struct Tmp(PathBuf);
impl Tmp {
    fn new(tag: &str) -> Self {
        // TMPDIR (or /tmp) at run time; the compile-time target tmpdir
        // only when TMPDIR is unset and it still exists. Never created.
        let baked = Path::new(env!("CARGO_TARGET_TMPDIR"));
        let base = if std::env::var_os("TMPDIR").is_none() && baked.is_dir() {
            baked.to_path_buf()
        } else {
            std::env::temp_dir()
        };
        let d = base.join(format!("rr-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }
    fn path(&self) -> &Path {
        &self.0
    }
    /// Opened store with generous limits and no free-space requirement.
    fn store(&self) -> Store {
        let mut s = Store::new(self.0.join("recs"));
        s.min_free = 0;
        s.max_count = 1000;
        s.max_bytes = u64::MAX;
        s.open().unwrap();
        s
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Record one MP4 of `bytes`; returns (stem, mp4 name, deleted stems).
fn record(s: &Store, bytes: usize) -> (String, String, Vec<String>) {
    let a = s.allocate().unwrap();
    let stem = a.stem().to_string();
    fs::write(a.part_path(), vec![7u8; bytes]).unwrap();
    let (names, removed) = s.finish(a).unwrap();
    (stem, names[0].clone(), removed)
}

fn stems(s: &Store) -> Vec<String> {
    s.list().unwrap().into_iter().map(|r| r.stem).collect()
}

fn file_count(s: &Store) -> usize {
    fs::read_dir(s.root()).unwrap().count()
}

#[test]
fn the_21st_file_deletes_the_oldest() {
    let t = Tmp::new("c21");
    let mut s = t.store();
    s.max_count = 20;
    let mut made = vec![];
    for i in 0..20 {
        let (stem, _, removed) = record(&s, 10);
        assert!(removed.is_empty(), "recording {i} must not delete anything");
        made.push(stem);
    }
    assert_eq!(stems(&s).len(), 20);
    let (newest, name, removed) = record(&s, 10);
    assert_eq!(removed, vec![made[0].clone()]);
    let left = stems(&s);
    assert_eq!(left.len(), 20);
    assert!(!left.contains(&made[0]));
    assert!(left.contains(&made[1]));
    assert!(left.contains(&newest));
    assert!(s.lookup(&name).is_ok());
    assert!(s.lookup(&format!("{}.mp4", made[0])).is_err());
}

#[test]
fn size_limit_deletes_oldest_until_total_fits() {
    let t = Tmp::new("size");
    let mut s = t.store();
    s.max_bytes = 350;
    let made: Vec<_> = (0..3).map(|_| record(&s, 100).0).collect();
    assert_eq!(stems(&s), made, "300 bytes fit in 350");
    let (n4, _, removed) = record(&s, 100);
    assert_eq!(removed, vec![made[0].clone()], "400 > 350: one goes");
    let (n5, _, removed) = record(&s, 100);
    assert_eq!(removed, vec![made[1].clone()]);
    assert_eq!(stems(&s), vec![made[2].clone(), n4, n5]);
    // A big newest file pushes out several older ones at once.
    let (big, _, removed) = record(&s, 300);
    assert_eq!(
        removed.len(),
        3,
        "3 x 100 + 300 > 350 until only 1 x 100 is left"
    );
    let total: u64 = s.list().unwrap().iter().map(|r| r.bytes).sum();
    assert!(total <= 350, "total {total}");
    assert!(stems(&s).contains(&big));
}

#[test]
fn a_single_file_over_the_limit_is_kept() {
    let t = Tmp::new("big");
    let mut s = t.store();
    s.max_bytes = 50;
    let (stem, name, removed) = record(&s, 1000);
    assert!(removed.is_empty());
    assert_eq!(stems(&s), vec![stem]);
    assert_eq!(fs::read(s.lookup(&name).unwrap()).unwrap().len(), 1000);
    // And again with older ones present: they go, the newest stays.
    let (stem2, name2, removed) = record(&s, 1000);
    assert_eq!(removed.len(), 1);
    assert_eq!(stems(&s), vec![stem2]);
    assert!(s.lookup(&name2).is_ok());
    // Plain enforce_retention never empties the store either.
    s.max_bytes = 1;
    s.max_count = 1;
    s.enforce_retention().unwrap();
    assert_eq!(s.list().unwrap().len(), 1);
}

#[test]
fn the_file_just_written_survives_a_skewed_clock() {
    let t = Tmp::new("skew");
    let mut s = t.store();
    s.max_count = 2;
    // Older-sorting names than anything allocated now: "from the future".
    for n in ["0001", "0002"] {
        fs::write(s.root().join(format!("rec-29991231T000000Z-{n}.mp4")), b"x").unwrap();
    }
    let (stem, name, removed) = record(&s, 5);
    assert_eq!(removed, vec!["rec-29991231T000000Z-0001".to_string()]);
    assert!(s.lookup(&name).is_ok());
    assert!(stems(&s).contains(&stem));
}

#[test]
fn sidecar_files_go_with_their_mp4() {
    let t = Tmp::new("side");
    let mut s = t.store();
    s.max_count = 1;
    let a = s.allocate().unwrap();
    let first = a.stem().to_string();
    fs::write(a.part_path(), b"mp4").unwrap();
    fs::write(a.extra_part_path("meta.json").unwrap(), b"{}").unwrap();
    fs::write(a.extra_part_path("glitch-1.jpg").unwrap(), b"jpg").unwrap();
    let (names, _) = s.finish(a).unwrap();
    assert_eq!(names.len(), 3);
    assert!(names[0].ends_with(".mp4"));
    assert_eq!(file_count(&s), 3);
    let l = s.list().unwrap();
    assert_eq!(l.len(), 1, "one recording, three files");
    assert_eq!(l[0].bytes, 3 + 2 + 3);

    let (second, _, removed) = record(&s, 1);
    assert_eq!(removed, vec![first.clone()]);
    assert_eq!(file_count(&s), 1, "no orphan sidecar left behind");
    assert_eq!(stems(&s), vec![second]);
    assert!(s.lookup(&format!("{first}.meta.json")).is_err());
    assert!(s.lookup(&format!("{first}.glitch-1.jpg")).is_err());
}

#[test]
fn sidecar_bytes_count_toward_the_size_limit() {
    let t = Tmp::new("sidebytes");
    let mut s = t.store();
    s.max_bytes = 150;
    let a = s.allocate().unwrap();
    let first = a.stem().to_string();
    fs::write(a.part_path(), vec![0u8; 50]).unwrap();
    fs::write(a.extra_part_path("glitch-1.jpg").unwrap(), vec![0u8; 80]).unwrap();
    s.finish(a).unwrap();
    // 130 + 50 > 150 although each MP4 alone is small.
    let (_, _, removed) = record(&s, 50);
    assert_eq!(removed, vec![first]);
}

#[test]
fn directory_is_created_when_missing() {
    let t = Tmp::new("mkdir");
    let root = t.path().join("a").join("b").join("recordings");
    let mut s = Store::new(&root);
    s.min_free = 0;
    assert!(!root.exists());
    assert_eq!(s.open().unwrap(), 0);
    assert!(root.is_dir());

    // allocate() alone also creates it, and list() on a missing dir is empty.
    let root2 = t.path().join("other").join("recordings");
    let mut s2 = Store::new(&root2);
    s2.min_free = 0;
    assert!(s2.list().unwrap().is_empty());
    let a = s2.allocate().unwrap();
    assert!(root2.is_dir());
    drop(a);
    assert_eq!(fs::read_dir(&root2).unwrap().count(), 0);
}

#[test]
fn lookup_rejects_traversal_and_odd_names() {
    let t = Tmp::new("trav");
    let s = t.store();
    let (_, good, _) = record(&s, 3);
    fs::write(t.path().join("secret.mp4"), b"secret").unwrap();
    let abs = t.path().join("secret.mp4").to_string_lossy().into_owned();
    let bad = [
        "../secret.mp4".to_string(),
        "..".to_string(),
        "../../etc/passwd".to_string(),
        "a/../../secret.mp4".to_string(),
        "sub/x.mp4".to_string(),
        "%2e%2e/secret.mp4".to_string(),
        "%2e%2e%2fsecret.mp4".to_string(),
        "%2E%2E".to_string(),
        "..%2fsecret.mp4".to_string(),
        format!("{good}\0"),
        format!("{good}\0.jpg"),
        "\0".to_string(),
        "/etc/passwd".to_string(),
        abs,
        "..\\secret.mp4".to_string(),
        String::new(),
    ];
    for b in &bad {
        assert!(s.lookup(b).is_err(), "{b:?} must be rejected");
    }
    assert!(s.lookup(&good).is_ok());
}

#[test]
fn lookup_rejects_symlinks_pointing_out_of_the_directory() {
    let t = Tmp::new("sym");
    let s = t.store();
    let outside = t.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret.mp4"), b"secret").unwrap();
    std::os::unix::fs::symlink(outside.join("secret.mp4"), s.root().join("link.mp4")).unwrap();
    std::os::unix::fs::symlink(&outside, s.root().join("dirlink")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", s.root().join("passwd.mp4")).unwrap();
    for n in ["link.mp4", "dirlink", "dirlink/secret.mp4", "passwd.mp4"] {
        assert!(s.lookup(n).is_err(), "{n} must be rejected");
    }
    // They are not listed (and so never counted or deleted) either.
    assert!(s.list().unwrap().is_empty());
}

#[test]
fn unfinished_and_part_files_are_not_servable() {
    let t = Tmp::new("part");
    let s = t.store();
    let a = s.allocate().unwrap();
    fs::write(a.part_path(), b"half").unwrap();
    assert!(s.lookup(&a.name()).is_err());
    let part = format!("{}.part", a.name());
    assert!(s.lookup(&part).is_err());
    assert!(s.list().unwrap().is_empty());
    drop(a);
}

/// The documented defaults (doc comment on `DEFAULT_MAX_COUNT`): a few 60 s
/// recordings at encode_params' bitrates fit on the SD card.
#[test]
fn defaults_match_documentation_and_fit_60s_recordings() {
    const MAX_BPS: u64 = 20_000_000;
    let s = Store::new("/nonexistent");
    assert_eq!(s.max_count, 8);
    assert_eq!(s.max_bytes, 512 * 1024 * 1024);
    assert_eq!(s.min_free, 256 * 1024 * 1024);
    let worst_60s = MAX_BPS / 8 * 60; // 150 MB
    assert!(
        s.max_bytes / worst_60s >= 3,
        "fewer than 3 worst-case 60 s recordings"
    );
    assert!(
        s.min_free >= worst_60s,
        "free space must cover one more recording"
    );
    assert!(!DEFAULT_DIR.starts_with("/tmp") && !DEFAULT_DIR.starts_with("/run"));
}
