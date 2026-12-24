//! deploy/lichee/S24tailvision-aiclevel (early AIC8800 level) and the syslogd
//! sizing file, run with /bin/sh against a fake sysfs file.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn dir() -> String {
    paths::repo("deploy/lichee").to_string_lossy().into_owned()
}

/// Unique temp dir, removed on drop so a failing test leaves nothing behind.
struct TempDir(PathBuf);

impl std::ops::Deref for TempDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tmp(name: &str) -> TempDir {
    let d = std::env::temp_dir().join(format!("tv-boot-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    TempDir(d)
}

fn run(arg: &str, file: &PathBuf, polls: &str) -> Duration {
    let t = Instant::now();
    let st = Command::new("/bin/sh")
        .arg(format!("{}/S24tailvision-aiclevel", dir()))
        .arg(arg)
        .env("TAILVISION_AIC_DBG", file)
        .env("TAILVISION_AIC_WAIT", polls)
        .env("TAILVISION_AIC_SLEEP", "0.1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(st.success());
    t.elapsed()
}

fn level(f: &PathBuf) -> String {
    fs::read_to_string(f).unwrap().trim().to_string()
}

#[test]
fn runs_before_s25wifimod_and_before_the_fallbacks() {
    assert!("S24tailvision-aiclevel" < "S25wifimod");
    assert!("S24tailvision-aiclevel" < "S26tailvision-wifilog");
}

#[test]
fn sets_the_level_at_once_when_the_file_exists() {
    let d = tmp("now");
    let f = d.join("aicwf_dbg_level");
    fs::write(&f, "0\n").unwrap();
    let took = run("start", &f, "10");
    assert_eq!(level(&f), "1");
    assert!(took < Duration::from_secs(1), "{took:?}");
}

#[test]
fn sets_the_level_when_the_file_appears_later_without_blocking() {
    let d = tmp("late");
    let f = d.join("aicwf_dbg_level");
    let took = run("start", &f, "100");
    assert!(took < Duration::from_secs(1), "start blocked: {took:?}");
    assert!(!f.exists());
    std::thread::sleep(Duration::from_millis(300));
    fs::write(&f, "8\n").unwrap();
    let t = Instant::now();
    while level(&f) != "1" {
        assert!(t.elapsed() < Duration::from_secs(5), "never set");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn gives_up_after_its_bound_and_never_blocks() {
    let d = tmp("giveup");
    let f = d.join("aicwf_dbg_level");
    // 5 polls of 0.1 s: the watcher is gone well within 3 s.
    let took = run("start", &f, "5");
    assert!(took < Duration::from_secs(1), "start blocked: {took:?}");
    std::thread::sleep(Duration::from_millis(2500));
    fs::write(&f, "8\n").unwrap();
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(level(&f), "8", "watcher outlived its bound");
}

#[test]
fn stop_does_nothing_and_bad_argument_fails() {
    let d = tmp("stop");
    let f = d.join("aicwf_dbg_level");
    fs::write(&f, "0\n").unwrap();
    run("stop", &f, "10");
    assert_eq!(level(&f), "0");
    let st = Command::new("/bin/sh")
        .arg(format!("{}/S24tailvision-aiclevel", dir()))
        .arg("bogus")
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(!st.success());
}

#[test]
fn syslogd_default_enlarges_and_rotates_the_log() {
    let d = tmp("syslogd");
    let out = Command::new("/bin/sh")
        .arg("-c")
        .arg(format!(
            ". {}/syslogd.default; echo \"$SYSLOGD_ARGS\"",
            dir()
        ))
        .current_dir(&d)
        .output()
        .unwrap();
    let args = String::from_utf8(out.stdout).unwrap();
    let words: Vec<&str> = args.split_whitespace().collect();
    let size: u32 = words[words.iter().position(|w| *w == "-s").unwrap() + 1]
        .parse()
        .unwrap();
    let backups: u32 = words[words.iter().position(|w| *w == "-b").unwrap() + 1]
        .parse()
        .unwrap();
    assert!(size > 200, "{args}");
    assert!(backups >= 1, "{args}");
    assert!(
        size * (backups + 1) <= 8192,
        "RAM-backed log too big: {args}"
    );
}

#[test]
fn install_script_installs_both() {
    let s = fs::read_to_string(paths::repo("deploy/install-lichee.sh")).unwrap();
    assert!(s.contains("S24tailvision-aiclevel"));
    assert!(s.contains("/etc/default/syslogd"));
}
