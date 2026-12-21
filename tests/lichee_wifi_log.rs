//! deploy/lichee/S26tailvision-wifilog lowers the AIC8800 debug level early.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/deploy/lichee");
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/deploy/lichee/S26tailvision-wifilog"
);

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tv-wifilog-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn run(arg: &str, file: &PathBuf) -> Duration {
    let t = Instant::now();
    let st = Command::new("/bin/sh")
        .arg(SCRIPT)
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
    let setters: Vec<String> = fs::read_dir(DIR)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            fs::read_to_string(PathBuf::from(DIR).join(n))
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
    let dir = std::path::Path::new(DIR);
    let setters: Vec<String> = fs::read_dir(dir)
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
fn s24_writes_one_over_an_existing_three() {
    let d = tmp("s24");
    let f = d.join("aicwf_dbg_level");
    fs::write(&f, "3\n").unwrap();
    let st = Command::new("/bin/sh")
        .arg(format!("{DIR}/S24tailvision-aiclevel"))
        .arg("start")
        .env("TAILVISION_AIC_DBG", &f)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(st.success());
    assert_eq!(fs::read_to_string(&f).unwrap().trim(), "1");
}

#[test]
fn no_script_writes_level_three() {
    for n in [
        "S24tailvision-aiclevel",
        "S26tailvision-wifilog",
        "S96tailvision",
    ] {
        let t = fs::read_to_string(format!("{DIR}/{n}")).unwrap();
        assert!(!t.contains("echo 3 >"), "{n} still writes 3");
        assert!(t.contains("echo 1 >"), "{n} writes 1");
    }
}
