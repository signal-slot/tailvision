//! deploy/lichee/S26tailvision-wifilog lowers the AIC8800 debug level early.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn dir() -> String {
    paths::repo("deploy/lichee").to_string_lossy().into_owned()
}
fn script() -> String {
    paths::repo("deploy/lichee/S26tailvision-wifilog")
        .to_string_lossy()
        .into_owned()
}

/// A unique temp directory, removed on drop so an early panic leaves nothing.
struct TempDir(PathBuf);

impl std::ops::Deref for TempDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tmp(name: &str) -> TempDir {
    let d = std::env::temp_dir().join(format!("tv-wifilog-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let guard = TempDir(d);
    fs::create_dir_all(&guard.0).unwrap();
    guard
}

fn run(arg: &str, file: &PathBuf) -> Duration {
    let t = Instant::now();
    let st = Command::new("/bin/sh")
        .arg(script())
        .arg(arg)
        .env("TAILVISION_AIC_DBG", file)
        .env("TAILVISION_AIC_TRIES", "10")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(st.success());
    t.elapsed()
}

#[test]
fn aic8800_log_level_is_set_between_s25_and_s96() {
    let setters: Vec<String> = fs::read_dir(dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            fs::read_to_string(PathBuf::from(dir()).join(n))
                .unwrap_or_default()
                .contains("aicwf_dbg_level")
        })
        .collect();
    assert!(
        setters
            .iter()
            .any(|n| n.starts_with('S') && n[1..3] > *"25" && n[1..3] < *"96"),
        "aicwf_dbg_level only set by {setters:?}"
    );
    assert!(
        setters.iter().any(|n| n == "S96tailvision"),
        "fallback kept"
    );
}

#[test]
fn sets_the_level_at_once_when_the_file_exists() {
    let d = tmp("now");
    let f = d.join("aicwf_dbg_level");
    fs::write(&f, "0\n").unwrap();
    let took = run("start", &f);
    assert_eq!(fs::read_to_string(&f).unwrap().trim(), "1");
    assert!(took < Duration::from_secs(1), "{took:?}");
}

#[test]
fn sets_the_level_after_a_delay_when_the_file_appears_later() {
    let d = tmp("late");
    let f = d.join("aicwf_dbg_level");
    let took = run("start", &f);
    assert!(took < Duration::from_secs(1), "start blocked: {took:?}");
    assert!(!f.exists());
    fs::write(&f, "0\n").unwrap();
    let t = Instant::now();
    while fs::read_to_string(&f).unwrap().trim() != "1" {
        assert!(t.elapsed() < Duration::from_secs(8), "never set");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn stop_does_nothing() {
    let d = tmp("stop");
    let f = d.join("aicwf_dbg_level");
    fs::write(&f, "0\n").unwrap();
    run("stop", &f);
    assert_eq!(fs::read_to_string(&f).unwrap().trim(), "0");
}

#[test]
fn aic8800_log_level_is_set_before_s96() {
    let dir = paths::repo("deploy/lichee");
    let setters: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            fs::read_to_string(dir.join(n))
                .unwrap_or_default()
                .contains("aicwf_dbg_level")
        })
        .collect();
    assert!(
        setters
            .iter()
            .any(|n| n.starts_with('S') && n.get(1..3).is_some_and(|k| k < "30")),
        "aicwf_dbg_level only set by {setters:?}; the driver floods the boot log"
    );
}

fn patch_path() -> String {
    paths::repo("deploy/lichee/patch-s25wifimod")
        .to_string_lossy()
        .into_owned()
}
const VENDOR: &str = "#!/bin/sh\ncd /mnt/system/ko/\n\tinsmod 3rd/aic8800_fdrv.ko\n";

fn patch(name: &str, body: &str) -> (String, String) {
    let d = tmp(name);
    let f = d.join("S25wifimod");
    fs::write(&f, body).unwrap();
    let go = || {
        let st = Command::new("/bin/sh")
            .arg(patch_path())
            .arg(&f)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(st.success());
        fs::read_to_string(&f).unwrap()
    };
    (go(), go())
}

#[test]
fn patch_vendor_line_once_and_idempotent() {
    let (a, b) = patch("vendor", VENDOR);
    assert_eq!(
        a,
        "#!/bin/sh\ncd /mnt/system/ko/\n\tinsmod 3rd/aic8800_fdrv.ko aicwf_dbg_level=1\n"
    );
    assert_eq!(a, b);
    assert_eq!(b.matches("aicwf_dbg_level=1").count(), 1);
}

#[test]
fn patch_leaves_other_files_alone() {
    for body in ["cd /mnt/system/ko/\n", "\tinsmod 3rd/aic8800_bsp.ko\n"] {
        let (a, b) = patch("same", body);
        assert_eq!(a, body);
        assert_eq!(b, body);
    }
}

#[test]
fn patch_replaces_an_existing_level() {
    let (a, b) = patch("level", "\tinsmod 3rd/aic8800_fdrv.ko aicwf_dbg_level=5\n");
    assert_eq!(a, "\tinsmod 3rd/aic8800_fdrv.ko aicwf_dbg_level=1\n");
    assert_eq!(a, b);
}

#[test]
fn patch_keeps_trailing_args_and_mode_and_missing_file_is_ok() {
    let d = tmp("mode");
    let f = d.join("S25wifimod");
    fs::write(&f, "insmod /a/aic8800_fdrv.ko foo=1\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&f, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        Command::new("/bin/sh")
            .arg(patch_path())
            .arg(&f)
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(
        fs::read_to_string(&f).unwrap(),
        "insmod /a/aic8800_fdrv.ko foo=1 aicwf_dbg_level=1\n"
    );
    assert_eq!(
        fs::metadata(&f).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert!(
        Command::new("/bin/sh")
            .arg(patch_path())
            .arg(d.join("nope"))
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
}

/// S24 and S26 write 1 (not 3) into the file TAILVISION_AIC_DBG names, also
/// over a level 3 left from an older install.
#[test]
fn s24_and_s26_write_level_1_over_a_level_3() {
    for (n, extra) in [
        (
            "S24tailvision-aiclevel",
            [
                ("TAILVISION_AIC_WAIT", "10"),
                ("TAILVISION_AIC_SLEEP", "0.1"),
            ],
        ),
        (
            "S26tailvision-wifilog",
            [
                ("TAILVISION_AIC_TRIES", "10"),
                ("TAILVISION_AIC_SLEEP", "0.1"),
            ],
        ),
    ] {
        let d = tmp(&format!("lvl1-{n}"));
        let f = d.join("aicwf_dbg_level");
        fs::write(&f, "3\n").unwrap();
        let st = Command::new("/bin/sh")
            .arg(PathBuf::from(dir()).join(n))
            .arg("start")
            .env("TAILVISION_AIC_DBG", &f)
            .envs(extra)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(st.success(), "{n}");
        assert_eq!(fs::read_to_string(&f).unwrap().trim(), "1", "{n}");
        let text = fs::read_to_string(PathBuf::from(dir()).join(n)).unwrap();
        assert!(!text.contains("echo 3 "), "{n} still writes 3");
    }
}

#[test]
fn patch_turns_a_level_3_into_exactly_one_level_1() {
    let (a, b) = patch(
        "lvl3",
        "#!/bin/sh\ncd /mnt/system/ko/\n\tinsmod 3rd/aic8800_fdrv.ko aicwf_dbg_level=3\n",
    );
    assert_eq!(
        a,
        "#!/bin/sh\ncd /mnt/system/ko/\n\tinsmod 3rd/aic8800_fdrv.ko aicwf_dbg_level=1\n"
    );
    assert_eq!(a, b);
    assert_eq!(b.matches("aicwf_dbg_level=").count(), 1);
    assert!(!b.contains("aicwf_dbg_level=3"));
}
