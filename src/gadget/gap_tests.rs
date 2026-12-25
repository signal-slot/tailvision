// SPDX-License-Identifier: MIT
//! Host tests for the cargo-mutants survivors of docs/mutants/gadget.md that
//! need only a temp directory, a fake program or pure arithmetic.

use super::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::time::Instant;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tv-gap-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn first_udc_names_an_entry_of_the_directory() {
    let d = tmp("udc");
    assert_eq!(first_udc(&d.join("missing")), None);
    assert_eq!(first_udc(&d), None);
    fs::write(d.join("fe980000.usb"), "").unwrap();
    assert_eq!(first_udc(&d).as_deref(), Some("fe980000.usb"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn udc_name_reads_sys_class_udc() {
    let listed = fs::read_dir("/sys/class/udc")
        .ok()
        .is_some_and(|mut r| r.next().is_some());
    let got = udc_name();
    assert_eq!(got.is_some(), listed);
    if let Some(g) = got {
        assert!(Path::new("/sys/class/udc").join(g).exists());
    }
}

#[test]
fn rdev_match_needs_both_major_and_minor() {
    let rdev = fs::metadata("/dev/null").unwrap().rdev();
    assert!(rdev_matches(true, rdev, 1, 3));
    assert!(!rdev_matches(true, rdev, 1, 4));
    assert!(!rdev_matches(true, rdev, 2, 3));
    assert!(!rdev_matches(true, rdev, 2, 4));
    // A matching number on something that is not a character device.
    assert!(!rdev_matches(false, rdev, 1, 3));
}

#[test]
fn swipe_sleeps_one_step_not_the_whole_duration_per_step() {
    let dir = tmp("swtime");
    let (touch, kbd) = (dir.join("t"), dir.join("k"));
    fs::write(&touch, "").unwrap();
    fs::write(&kbd, "").unwrap();
    let g = Gadget {
        touch,
        keyboard: kbd,
        lock: Mutex::default(),
    };
    let t0 = Instant::now();
    // 640 ms is 40 steps of 16 ms: about 0.7 s in all. Sleeping the full
    // duration per step would take 25 s.
    g.swipe((0, 0), (100, 100), Duration::from_millis(640))
        .unwrap();
    let took = t0.elapsed();
    assert!(took >= Duration::from_millis(600), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// A fake `systemctl` that records its arguments in `<dir>/ran`.
fn fake_systemctl(dir: &Path) -> PathBuf {
    let prog = dir.join("systemctl");
    fs::write(
        &prog,
        "#!/bin/sh\necho \"$@\" > \"$(dirname \"$0\")/ran\"\n",
    )
    .unwrap();
    fs::set_permissions(&prog, fs::Permissions::from_mode(0o755)).unwrap();
    // A concurrent fork can still hold the write descriptor for a moment
    // (ETXTBSY); run it once ourselves until it starts, then clear the mark.
    for _ in 0..200 {
        if std::process::Command::new(&prog).status().is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = fs::remove_file(dir.join("ran"));
    prog
}

fn run_login(tty: &Path, tries: u32, delay_ms: u64, prog: &Path, on_path: bool) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(console_login(
            tty,
            tries,
            Duration::from_millis(delay_ms),
            prog.to_str().unwrap(),
            move |_| on_path,
        ));
}

#[test]
fn console_login_starts_the_getty_when_the_tty_exists() {
    let d = tmp("login-ok");
    let tty = d.join("ttyGS0");
    fs::write(&tty, "").unwrap();
    let prog = fake_systemctl(&d);
    run_login(&tty, 3, 1, &prog, true);
    assert_eq!(
        fs::read_to_string(d.join("ran")).unwrap().trim(),
        "start serial-getty@ttyGS0.service"
    );
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn console_login_leaves_the_login_to_inittab_without_systemctl() {
    let d = tmp("login-nosys");
    let tty = d.join("ttyGS0");
    fs::write(&tty, "").unwrap();
    let prog = fake_systemctl(&d);
    run_login(&tty, 3, 1, &prog, false);
    assert!(!d.join("ran").exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn console_login_does_nothing_when_the_tty_never_appears() {
    let d = tmp("login-notty");
    let prog = fake_systemctl(&d);
    run_login(&d.join("ttyGS0"), 3, 1, &prog, true);
    assert!(!d.join("ran").exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn console_login_waits_for_a_late_tty() {
    let d = tmp("login-late");
    let tty = d.join("ttyGS0");
    let prog = fake_systemctl(&d);
    let t = tty.clone();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        fs::write(t, "").unwrap();
    });
    run_login(&tty, 400, 5, &prog, true);
    h.join().unwrap();
    assert!(d.join("ran").exists());
    let _ = fs::remove_dir_all(&d);
}
