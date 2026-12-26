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

// ---- load_udc_with ----

mod load_udc_tests {
    use super::*;
    use crate::board::Board;
    use std::cell::Cell;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{ExitStatus, Output};

    const T: Duration = Duration::from_millis(1);

    fn out(code: i32) -> std::io::Result<Output> {
        Ok(Output {
            status: ExitStatus::from_raw(code << 8),
            stdout: vec![],
            stderr: b"boom\n".to_vec(),
        })
    }

    /// A lookup that answers `Some` from the `n`th call on (1-based), and
    /// counts its calls.
    fn after(n: u32, calls: &Cell<u32>) -> impl Fn() -> Option<String> + '_ {
        move || {
            calls.set(calls.get() + 1);
            (calls.get() >= n).then(|| "udc0".to_string())
        }
    }

    #[test]
    fn lichee_switches_a_host_port_to_device() {
        let d = tmp("role-host");
        let role = d.join("otg_role");
        fs::write(&role, "host\n").unwrap();
        let calls = Cell::new(0);
        let r = load_udc_with(
            Board::LicheeRvNano,
            &role,
            &after(1, &calls),
            &|| panic!("no modprobe on a Lichee"),
            3,
            T,
        );
        assert_eq!(r.as_deref(), Some("udc0"));
        assert_eq!(fs::read_to_string(&role).unwrap(), "device");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn lichee_leaves_a_device_port_alone() {
        let d = tmp("role-dev");
        let role = d.join("otg_role");
        fs::write(&role, "device\n").unwrap();
        let r = load_udc_with(
            Board::LicheeRvNano,
            &role,
            &|| Some("u".into()),
            &|| panic!("no modprobe"),
            3,
            T,
        );
        assert_eq!(r.as_deref(), Some("u"));
        // A write would have replaced the trailing newline.
        assert_eq!(fs::read_to_string(&role).unwrap(), "device\n");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn lichee_survives_an_unwritable_role_file() {
        let d = tmp("role-missing");
        let role = d.join("no/such/dir/otg_role");
        let r = load_udc_with(
            Board::LicheeRvNano,
            &role,
            &|| Some("u".into()),
            &|| panic!("no modprobe"),
            3,
            T,
        );
        assert_eq!(r.as_deref(), Some("u"));
        assert!(!role.exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn lichee_polls_until_the_udc_appears() {
        let d = tmp("lichee-poll");
        let role = d.join("otg_role");
        let calls = Cell::new(0);
        let r = load_udc_with(
            Board::LicheeRvNano,
            &role,
            &after(4, &calls),
            &|| panic!("no modprobe"),
            5,
            T,
        );
        assert_eq!(r.as_deref(), Some("udc0"));
        assert_eq!(calls.get(), 4);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn lichee_gives_up_after_the_budget() {
        let d = tmp("lichee-never");
        let role = d.join("otg_role");
        let calls = Cell::new(0);
        let t0 = Instant::now();
        let r = load_udc_with(
            Board::LicheeRvNano,
            &role,
            &|| {
                calls.set(calls.get() + 1);
                None
            },
            &|| panic!("no modprobe"),
            4,
            Duration::from_millis(20),
        );
        assert_eq!(r, None);
        assert_eq!(calls.get(), 4);
        assert!(t0.elapsed() >= Duration::from_millis(80), "slept each poll");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn other_boards_skip_modprobe_when_a_udc_exists() {
        let d = tmp("pi-have");
        let r = load_udc_with(
            Board::Other,
            &d.join("otg_role"),
            &|| Some("u".into()),
            &|| panic!("modprobe must not run"),
            3,
            T,
        );
        assert_eq!(r.as_deref(), Some("u"));
        assert!(!d.join("otg_role").exists(), "no role switch off Lichee");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn other_boards_modprobe_once_then_poll() {
        let d = tmp("pi-poll");
        let calls = Cell::new(0);
        let mods = Cell::new(0);
        // First call (the check before modprobe) misses; appears on the 4th.
        let r = load_udc_with(
            Board::Other,
            &d.join("r"),
            &after(4, &calls),
            &|| {
                mods.set(mods.get() + 1);
                out(0)
            },
            5,
            T,
        );
        assert_eq!(r.as_deref(), Some("udc0"));
        assert_eq!(mods.get(), 1);
        assert_eq!(calls.get(), 4);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn other_boards_never_get_a_udc_even_when_modprobe_fails() {
        let d = tmp("pi-never");
        for modprobe in [out(1), Err(std::io::Error::other("no modprobe"))] {
            let calls = Cell::new(0);
            let mods = Cell::new(0);
            let slot = std::cell::RefCell::new(Some(modprobe));
            let r = load_udc_with(
                Board::Other,
                &d.join("r"),
                &|| {
                    calls.set(calls.get() + 1);
                    None
                },
                &|| {
                    mods.set(mods.get() + 1);
                    slot.borrow_mut().take().unwrap()
                },
                3,
                T,
            );
            assert_eq!(r, None);
            assert_eq!(mods.get(), 1);
            assert_eq!(calls.get(), 1 + 3, "one check plus the budget");
        }
        let _ = fs::remove_dir_all(&d);
    }
}
