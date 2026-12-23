// SPDX-License-Identifier: MIT
//! Startup cleanup removes only partial recordings and its own orphans.
//!
//! Files: a temporary recordings dir mixes complete recordings, partial
//! ones (`*.part`, the only partial the module defines) and unrelated files.
//! Processes: a fake /proc tree for the matching rules, plus real `sleep`
//! stand-ins started by this test (under a unique recorder-like name) for
//! the kill. Nothing the test did not start is ever signalled.

#![allow(dead_code)]

#[path = "../src/record_cleanup.rs"]
mod record_cleanup;

use record_cleanup::{Outcome, find_orphans, kill, remove_partials};
use std::fs;
use std::os::unix::fs::symlink;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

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

fn tmp(tag: &str) -> Tmp {
    let d = std::env::temp_dir().join(format!("tv-cleanup-cases-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    Tmp(d)
}

fn names(v: &[PathBuf]) -> Vec<String> {
    v.iter()
        .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
        .collect()
}

#[test]
fn only_partials_are_removed() {
    let d = tmp("mix");
    // complete recordings: MP4 plus sidecar
    for n in ["rec-1.mp4", "rec-1.json", "rec-2.mp4", "rec-2.json"] {
        fs::write(d.join(n), b"complete").unwrap();
    }
    // partials, and an MP4 with no sidecar (kept: not a *.part name)
    for n in ["rec-3.mp4.part", "rec-4.part", "rec-3.json.part"] {
        fs::write(d.join(n), b"partial").unwrap();
    }
    fs::write(d.join("rec-5.mp4"), b"no sidecar").unwrap();
    // unrelated files, including near misses
    for n in [
        "notes.txt",
        "part",
        ".part.bak",
        "x.part.keep",
        "x.PART",
        "a.parts",
    ] {
        fs::write(d.join(n), b"other").unwrap();
    }
    fs::create_dir(d.join("sub")).unwrap();
    fs::write(d.join("sub/inner.part"), b"nested").unwrap();
    fs::create_dir(d.join("dir.part")).unwrap();

    let removed = remove_partials(&d, Duration::ZERO);
    assert_eq!(
        names(&removed),
        vec!["rec-3.json.part", "rec-3.mp4.part", "rec-4.part"]
    );
    for n in [
        "rec-1.mp4",
        "rec-1.json",
        "rec-2.mp4",
        "rec-2.json",
        "rec-5.mp4",
        "notes.txt",
        "part",
        ".part.bak",
        "x.part.keep",
        "x.PART",
        "a.parts",
        "sub/inner.part",
        "dir.part",
    ] {
        assert!(d.join(n).exists(), "{n} must survive");
    }
    for n in ["rec-3.mp4.part", "rec-4.part", "rec-3.json.part"] {
        assert!(!d.join(n).exists(), "{n} must be gone");
    }
    // a second pass finds nothing
    assert!(remove_partials(&d, Duration::ZERO).is_empty());
}

#[test]
fn young_partials_are_kept() {
    let d = tmp("young");
    fs::write(d.join("live.mp4.part"), b"being written").unwrap();
    assert!(remove_partials(&d, Duration::from_secs(3600)).is_empty());
    assert!(d.join("live.mp4.part").exists());
}

#[test]
fn symlinks_are_never_followed() {
    let d = tmp("links");
    let outside = tmp("links-outside");
    fs::write(outside.join("precious.dat"), b"keep me").unwrap();
    fs::write(outside.join("outer.part"), b"outside partial").unwrap();
    let rec = d.join("recordings");
    fs::create_dir(&rec).unwrap();
    // *.part symlinks to a file and to a directory outside, and a dangling one
    symlink(outside.join("precious.dat"), rec.join("evil.part")).unwrap();
    symlink(&outside, rec.join("evildir.part")).unwrap();
    symlink(outside.join("missing"), rec.join("dangling.part")).unwrap();
    // a plain-named symlink to a directory holding a .part file
    symlink(&outside, rec.join("linked")).unwrap();
    // the recordings dir itself reached through a symlink works as a dir
    let removed = remove_partials(&rec, Duration::ZERO);
    assert!(removed.is_empty(), "{removed:?}");
    assert_eq!(fs::read(outside.join("precious.dat")).unwrap(), b"keep me");
    assert!(outside.join("outer.part").exists());
    for n in ["evil.part", "evildir.part", "dangling.part", "linked"] {
        assert!(
            fs::symlink_metadata(rec.join(n)).is_ok(),
            "{n} link itself must survive"
        );
    }
}

#[test]
fn missing_or_file_dir_is_harmless() {
    let d = tmp("nodir");
    assert!(remove_partials(&d.join("nope"), Duration::ZERO).is_empty());
    fs::write(d.join("f"), b"x").unwrap();
    assert!(remove_partials(&d.join("f"), Duration::ZERO).is_empty());
}

// ---- processes: fake /proc ------------------------------------------------

fn fake(root: &Path, pid: u32, ppid: u32, comm: &str, args: &[&str]) {
    let d = root.join(pid.to_string());
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("comm"), format!("{comm}\n")).unwrap();
    let mut c = Vec::new();
    for a in args {
        c.extend_from_slice(a.as_bytes());
        c.push(0);
    }
    fs::write(d.join("cmdline"), c).unwrap();
    fs::write(d.join("stat"), format!("{pid} ({comm}) S {ppid} 1 1 0\n")).unwrap();
}

#[test]
fn fake_proc_matches_only_recorders_in_video_mode() {
    let r = tmp("fakeproc");
    fake(&r, 10, 1, "systemd", &["/sbin/init"]);
    fake(&r, 11, 1, "tailvision", &["/usr/bin/tailvision"]);
    // orphans: init-parented, parent gone, parent not tailvision
    fake(
        &r,
        20,
        1,
        "cvi-still",
        &["/usr/bin/cvi-still", "--video", "5"],
    );
    fake(
        &r,
        21,
        4242,
        "rpicam-vid",
        &["/usr/bin/rpicam-vid", "--video"],
    );
    fake(&r, 22, 10, "cvi-still", &["cvi-still", "--video"]);
    // supervised by a live tailvision
    fake(&r, 30, 11, "cvi-still", &["cvi-still", "--video"]);
    // a still capture, an unrelated program with the flag, a lookalike name
    fake(&r, 40, 1, "cvi-still", &["cvi-still", "-o", "x.jpg"]);
    fake(&r, 41, 1, "vim", &["vim", "--video"]);
    fake(&r, 42, 1, "cvi-still-x", &["cvi-still-x", "--video"]);
    // the test's own pid and a zombie
    fake(&r, 50, 1, "cvi-still", &["cvi-still", "--video"]);
    fake(&r, 51, 1, "cvi-still", &["cvi-still", "--video"]);
    fs::write(r.join("51/stat"), "51 (cvi-still) Z 1 1 1 0\n").unwrap();
    // non-numeric entries in /proc are ignored
    fs::create_dir(r.join("self")).unwrap();
    fs::write(r.join("uptime"), b"1 1\n").unwrap();

    let o = find_orphans(&r, &["cvi-still", "rpicam-vid"], "--video", 50);
    assert_eq!(
        o.iter().map(|o| o.pid).collect::<Vec<_>>(),
        vec![20, 21, 22]
    );
    assert_eq!(o[1].name, "rpicam-vid");
    assert_eq!(o[1].ppid, 4242);

    // children of the test process are not orphans either
    fake(&r, 60, 50, "cvi-still", &["cvi-still", "--video"]);
    let o = find_orphans(&r, &["cvi-still", "rpicam-vid"], "--video", 50);
    assert!(!o.iter().any(|o| o.pid == 60));
    // no names, no orphans
    assert!(find_orphans(&r, &[], "--video", 50).is_empty());
}

// ---- processes: real stand-ins ---------------------------------------------

/// A stand-in recorder named `name` (argv0), which sleeps. It is this test
/// executable re-run on `standin_sleeper` (not `sleep`: on BusyBox `sleep` is
/// a multicall applet that dispatches on argv0 and would refuse the name).
/// `secs` and `extra` follow as operands (libtest takes them as filters that
/// match nothing), so the marker "30" appears after the program name like
/// `--video` would. No file is created, so nothing is left in TMPDIR.
fn standin(name: &str, secs: &str, extra: &str) -> Child {
    Command::new(std::env::current_exe().expect("current_exe"))
        .arg0(name)
        .args([
            "--exact",
            "standin_sleeper",
            "--test-threads=1",
            secs,
            extra,
        ])
        .env("TV_STANDIN_SLEEP", "30")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn stand-in")
}

/// Does nothing in a normal run; as a stand-in (env set by `standin`) it
/// sleeps until it is signalled.
#[test]
fn standin_sleeper() {
    if let Some(s) = std::env::var_os("TV_STANDIN_SLEEP") {
        let secs = s.to_str().and_then(|s| s.parse().ok()).unwrap_or(30);
        std::thread::sleep(Duration::from_secs(secs));
    }
}

fn alive(c: &mut Child) -> bool {
    c.try_wait().unwrap().is_none()
}

#[test]
fn kills_only_matching_orphans_and_spares_the_rest() {
    let me = std::process::id();
    let name = format!("tvcase-recorder-{me}");
    let other = format!("tvcase-bystander-{me}");
    // target: recorder name with the marker "30"
    let mut target = standin(&name, "30", "30");
    // same name, no marker (a still capture)
    let mut still = standin(&name, "31", "31");
    // other name, with the marker
    let mut bystander = standin(&other, "30", "30");
    std::thread::sleep(Duration::from_millis(200));

    // As the test's own children they are not orphans while own_pid is us.
    let o = find_orphans(Path::new("/proc"), &[name.as_str()], "30", me);
    assert!(
        !o.iter().any(|o| o.pid == target.id()),
        "own children must not be listed"
    );

    // Pretend we are another process: the target is found, nothing else of
    // ours is.
    let found = find_orphans(Path::new("/proc"), &[name.as_str()], "30", u32::MAX);
    let pids: Vec<u32> = found.iter().map(|o| o.pid).collect();
    assert!(pids.contains(&target.id()), "{found:?}");
    assert!(!pids.contains(&still.id()));
    assert!(!pids.contains(&bystander.id()));
    assert!(!pids.contains(&me));

    // Kill only what is ours (the unique name makes anything else unlikely;
    // filter anyway so we never signal a process we did not start).
    let mine: Vec<_> = found.into_iter().filter(|o| o.pid == target.id()).collect();
    let reports = kill(&mine, Duration::from_secs(2));
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].pid, target.id());
    assert!(matches!(
        reports[0].outcome,
        Outcome::Terminated | Outcome::Killed
    ));
    let status = target.wait().unwrap();
    assert!(!status.success());

    // everything else, and this process, is still running
    assert!(alive(&mut still));
    assert!(alive(&mut bystander));
    assert!(Path::new(&format!("/proc/{me}")).exists());

    let _ = still.kill();
    let _ = bystander.kill();
    let _ = still.wait();
    let _ = bystander.wait();
}

#[test]
fn kill_reports_gone_for_a_vanished_process() {
    let me = std::process::id();
    let name = format!("tvcase-gone-{me}");
    let mut c = standin(&name, "30", "30");
    std::thread::sleep(Duration::from_millis(200));
    let found = find_orphans(Path::new("/proc"), &[name.as_str()], "30", u32::MAX);
    let mine: Vec<_> = found.into_iter().filter(|o| o.pid == c.id()).collect();
    assert_eq!(mine.len(), 1);
    c.kill().unwrap();
    c.wait().unwrap(); // reaped: the pid is gone
    let reports = kill(&mine, Duration::from_millis(200));
    assert_eq!(reports[0].outcome, Outcome::Gone);
    assert!(reports[0].message().contains("already gone"));
}

#[test]
fn kill_with_no_orphans_does_nothing() {
    assert!(kill(&[], Duration::from_millis(10)).is_empty());
}
