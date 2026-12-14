//! The AIC8800 driver floods the syslog from the moment S25wifimod loads it,
//! so an init script numbered below S30 must lower aicwf_dbg_level.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/deploy/lichee/S26tailvision-wifilog"
);

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tv-wifilog-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn run(arg: &str, dbg: &Path) -> (std::process::ExitStatus, Duration) {
    let t = Instant::now();
    let st = Command::new("/bin/sh")
        .args([SCRIPT, arg])
        .env("TAILVISION_AIC_DBG", dbg)
        .env("TAILVISION_AIC_TRIES", "1")
        .status()
        .unwrap();
    (st, t.elapsed())
}

#[test]
fn aic8800_log_level_is_set_before_s96() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("deploy/lichee");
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

#[test]
fn start_writes_3_to_the_level_file() {
    let d = temp_dir("write");
    let f = d.join("aicwf_dbg_level");
    fs::write(&f, "0\n").unwrap();
    let (st, _) = run("start", &f);
    assert!(st.success());
    assert_eq!(fs::read_to_string(&f).unwrap().trim(), "3");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn start_with_missing_path_returns_promptly_and_succeeds() {
    let d = temp_dir("missing");
    let (st, took) = run("start", &d.join("nope"));
    assert!(st.success());
    assert!(took < Duration::from_secs(1), "start blocked for {took:?}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn stop_is_a_noop_and_unknown_argument_fails() {
    let d = temp_dir("stop");
    let f = d.join("aicwf_dbg_level");
    fs::write(&f, "0\n").unwrap();
    let (st, _) = run("stop", &f);
    assert!(st.success());
    assert_eq!(fs::read_to_string(&f).unwrap().trim(), "0");
    let (st, _) = run("bogus", &f);
    assert!(!st.success());
    let _ = fs::remove_dir_all(&d);
}
