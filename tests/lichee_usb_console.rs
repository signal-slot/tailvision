// SPDX-License-Identifier: MIT
//! Which of the two gets the Lichee's USB serial port (ttyGS0): the root
//! getty (only with /boot/usb-console) or tailvision's setup console.
//!
//! The inittab line of both deploy scripts is read as text and run with the
//! board paths swapped for a temp dir (fake getty, no real tty, no root);
//! deploy/lichee/S96tailvision runs for real with a stub binary. Nothing here
//! ran on a board and none of it says how a board behaves.
//!
//! The marker is read by the wait script and again by the inittab line right
//! before the getty is exec'd (`getty_is_not_started_when_the_marker_goes_after_the_wait`).

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn read(rel: &str) -> String {
    fs::read_to_string(paths::repo_root().join(rel)).unwrap()
}

/// The acm line `build-image-lichee.sh` writes into /etc/inittab.
fn image_line() -> String {
    let s = read("deploy/build-image-lichee.sh");
    let l = s
        .lines()
        .find(|l| l.starts_with("acm_line='"))
        .expect("acm_line assignment");
    l.trim_start_matches("acm_line='")
        .trim_end_matches('\'')
        .to_string()
}

/// The acm line `install-lichee.sh` writes: its own sed command, run on a
/// sample inittab (so `&` and `\"` are treated exactly as sed treats them).
fn install_line() -> String {
    let s = read("deploy/install-lichee.sh");
    let l = s
        .lines()
        .find(|l| l.trim_start().starts_with("sed -i \"s#^acm::respawn:"))
        .expect("sed line for the acm entry");
    let expr = l
        .trim()
        .strip_prefix("sed -i \"")
        .and_then(|x| x.strip_suffix("\" \"$1\""))
        .expect("sed -i \"...\" \"$1\"")
        .replace("\\\"", "\"");
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let d = tmp(&format!(
        "sedline{}",
        N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let f = d.join("inittab");
    fs::write(
        &f,
        "::sysinit:/bin/true\nacm::respawn:/sbin/getty -L ttyGS0 0 vt100\n",
    )
    .unwrap();
    let st = Command::new("sed")
        .arg("-i")
        .arg(&expr)
        .arg(&f)
        .status()
        .unwrap();
    assert!(st.success());
    let out = fs::read_to_string(&f).unwrap();
    let _ = fs::remove_dir_all(&d);
    out.lines()
        .find(|l| l.starts_with("acm::"))
        .unwrap()
        .to_string()
}

fn exec(p: &Path, body: &str) {
    fs::write(p, body).unwrap();
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tv-lusb-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("bin")).unwrap();
    d
}

// (1) static: the inittab line

#[test]
fn both_scripts_put_the_wait_script_before_the_getty() {
    for (who, line) in [("image", image_line()), ("install", install_line())] {
        let wait = line.find("/etc/ttyGS0_wait.sh").unwrap_or(usize::MAX);
        let getty = line.find("getty").unwrap_or(usize::MAX);
        assert!(
            wait < getty,
            "{who}: wait script not before the getty: {line}"
        );
        // a `;` or `&&` separates them, so the getty only runs after the wait
        let between = &line[wait..getty];
        assert!(
            between.contains(';') || between.contains("&&"),
            "{who}: {line}"
        );
        assert!(!line.contains("||"), "{who}: {line}");
        assert!(!line.contains('&') || line.contains("&&"), "{who}: {line}");
    }
}

#[test]
fn only_the_wait_gated_acm_line_names_the_port_for_a_getty() {
    // No other getty / inittab line in the deploy scripts may start a getty
    // on ttyGS0 (or any acm:: line, which would respawn one on its own).
    for rel in ["deploy/build-image-lichee.sh", "deploy/install-lichee.sh"] {
        let s = read(rel);
        for l in s.lines() {
            let t = l.trim_start();
            if t.starts_with('#') {
                continue;
            }
            if l.contains("getty") && l.contains("ttyGS0") {
                assert!(
                    l.contains("/etc/ttyGS0_wait.sh;"),
                    "{rel}: a getty on ttyGS0 not behind the wait script: {l}"
                );
            }
        }
    }
    // Neither script adds an inittab line of its own for ttyGS0.
    for rel in ["deploy/build-image-lichee.sh", "deploy/install-lichee.sh"] {
        let s = read(rel);
        for l in s.lines() {
            let t = l.trim_start();
            if t.starts_with('#') || !l.contains("inittab") {
                continue;
            }
            assert!(
                !(l.contains(">>") && l.contains("ttyGS0")),
                "{rel}: appends a ttyGS0 line to inittab: {l}"
            );
        }
    }
}

#[test]
fn getty_line_is_respawned_by_init_only_behind_the_wait() {
    for line in [image_line(), install_line()] {
        assert!(line.starts_with("acm::respawn:"), "{line}");
        // a getty directly in the field after respawn: (without sh -c) would
        // not pass through the wait script
        assert!(line.contains("/bin/sh -c"), "{line}");
        assert!(line.contains("exec /sbin/getty -L ttyGS0"), "{line}");
        // the longest command sysvinit accepts is 127 characters
        let cmd = line.trim_start_matches("acm::respawn:");
        assert!(cmd.len() <= 127, "{} chars", cmd.len());
    }
}

#[test]
fn wait_script_tests_both_the_port_and_the_marker() {
    let s = read("deploy/lichee/ttyGS0_wait.sh");
    let code: Vec<&str> = s
        .lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
        .collect();
    assert_eq!(code.len(), 1, "{code:?}");
    assert!(code[0].contains("/dev/ttyGS0"));
    assert!(code[0].contains("/boot/usb-console"));
    assert!(code[0].starts_with("while "));
}

// (2) the wait script and the inittab line, run with fake paths

struct Rig {
    dir: PathBuf,
}

impl Rig {
    fn new(tag: &str) -> Rig {
        let dir = tmp(tag);
        // the "tty" and the fake getty, which records its arguments
        fs::write(dir.join("ttyGS0"), "").unwrap();
        exec(
            &dir.join("bin/getty"),
            "#!/bin/sh\necho \"$@\" > \"$RIG/getty.args\"\n",
        );
        Rig { dir }
    }

    fn marker(&self) -> PathBuf {
        self.dir.join("usb-console")
    }

    fn getty_ran(&self) -> bool {
        self.dir.join("getty.args").exists()
    }

    /// The wait script with the board paths swapped for the rig's and a short
    /// poll interval (the only edits).
    fn wait_script(&self) -> PathBuf {
        let sed = format!(
            "s#/dev/ttyGS0#{}#; s#/boot/usb-console#{}#; s#sleep 5#sleep 0.1#",
            self.dir.join("ttyGS0").display(),
            self.marker().display()
        );
        let out = Command::new("sed")
            .arg(sed)
            .arg(paths::repo("deploy/lichee/ttyGS0_wait.sh"))
            .output()
            .unwrap();
        assert!(out.status.success());
        let p = self.dir.join("wait.sh");
        exec(&p, &String::from_utf8(out.stdout).unwrap());
        p
    }

    /// Runs the inittab line's command (`/bin/sh -c "..."`) with the wait
    /// script and the getty path swapped for the rig's, optionally with
    /// `between` run after the wait and before the getty.
    fn run_line(&self, line: &str, between: &str) -> std::process::Child {
        let cmd = line.trim_start_matches("acm::respawn:");
        let inner = cmd
            .strip_prefix("/bin/sh -c \"")
            .and_then(|s| s.strip_suffix('"'))
            .expect("sh -c \"...\"");
        let wait = self.wait_script();
        let inner = inner
            .replace("/etc/ttyGS0_wait.sh", &wait.display().to_string())
            .replace(
                "/sbin/getty",
                &self.dir.join("bin/getty").display().to_string(),
            )
            // the handler path is only an argument of the fake getty
            .replace("/boot/usb-console", &self.marker().display().to_string())
            .replace("; test -e ", &format!("; {between}; test -e "));
        Command::new("/bin/sh")
            .process_group(0)
            .arg("-c")
            .arg(inner)
            .env("RIG", &self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Ends the line and the wait script it started (one process group).
fn kill_group(c: &mut std::process::Child) {
    let _ = Command::new("kill")
        .args(["-9", "--", &format!("-{}", c.id())])
        .output();
    let _ = c.wait();
}

fn wait_until(secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn with_the_marker_the_line_hands_the_port_to_the_getty() {
    for (i, line) in [image_line(), install_line()].iter().enumerate() {
        let r = Rig::new(&format!("with{i}"));
        fs::write(r.marker(), "").unwrap();
        let mut c = r.run_line(line, ":");
        assert!(wait_until(10, || r.getty_ran()), "getty never ran");
        assert!(c.wait().unwrap().success());
        let args = fs::read_to_string(r.dir.join("getty.args")).unwrap();
        assert!(args.contains("-L ttyGS0"), "{args}");
        assert!(args.contains("-l /etc/ttyGS0_handler.sh"), "{args}");
    }
}

#[test]
fn without_the_marker_the_getty_is_never_started() {
    for (i, line) in [image_line(), install_line()].iter().enumerate() {
        let r = Rig::new(&format!("without{i}"));
        let mut c = r.run_line(line, ":");
        std::thread::sleep(Duration::from_secs(2));
        assert!(c.try_wait().unwrap().is_none(), "line ended without marker");
        assert!(!r.getty_ran(), "getty ran without the marker");
        kill_group(&mut c);
        assert!(!r.getty_ran());
    }
}

#[test]
fn without_the_port_the_getty_is_never_started_even_with_the_marker() {
    let r = Rig::new("noport");
    fs::remove_file(r.dir.join("ttyGS0")).unwrap();
    fs::write(r.marker(), "").unwrap();
    let mut c = r.run_line(&image_line(), ":");
    std::thread::sleep(Duration::from_secs(1));
    assert!(!r.getty_ran());
    fs::write(r.dir.join("ttyGS0"), "").unwrap();
    assert!(wait_until(10, || r.getty_ran()), "getty after port appears");
    let _ = c.wait();
}

/// The marker goes away after the wait script returned and before the getty
/// is exec'd: the line tests it again and the getty does not start. Init
/// would respawn the line; the wait script then blocks until the marker is
/// back, and only then does the getty run.
#[test]
fn getty_is_not_started_when_the_marker_goes_after_the_wait() {
    for (i, line) in [image_line(), install_line()].iter().enumerate() {
        let r = Rig::new(&format!("race{i}"));
        fs::write(r.marker(), "").unwrap();
        let rm = format!("rm -f {}", r.marker().display());
        let mut c = r.run_line(line, &rm);
        assert!(
            !c.wait().unwrap().success(),
            "line must fail without marker"
        );
        assert!(!r.getty_ran(), "getty started although the marker was gone");
        // the respawn: the wait blocks until the marker is back, then the getty runs
        let mut c = r.run_line(line, ":");
        std::thread::sleep(Duration::from_secs(1));
        assert!(!r.getty_ran(), "getty ran without the marker");
        assert!(c.try_wait().unwrap().is_none());
        fs::write(r.marker(), "").unwrap();
        assert!(
            wait_until(10, || r.getty_ran()),
            "getty after marker returns"
        );
        let _ = c.wait();
    }
}

#[test]
fn install_line_equals_image_line() {
    assert_eq!(install_line(), image_line());
}

#[test]
fn both_lines_test_the_marker_right_before_the_getty_exec() {
    for line in [image_line(), install_line()] {
        assert!(
            line.contains("; test -e /boot/usb-console && exec /sbin/getty"),
            "{line}"
        );
    }
}

// (3) S96tailvision and the flags

/// Runs `S96tailvision start` with a stub binary that records its argv.
fn s96_args(tag: &str, marker: bool, defaults: &str) -> String {
    let d = tmp(tag);
    exec(&d.join("bin/logger"), "#!/bin/sh\ncat >/dev/null\n");
    exec(
        &d.join("bin/tailvision"),
        "#!/bin/sh\necho \"$@\" > \"$RUN/argv\"\nexec sleep 1000\n",
    );
    fs::write(d.join("aic"), "").unwrap();
    fs::write(d.join("defaults"), defaults).unwrap();
    let tty = d.join("ttyGS0");
    let mk = d.join("usb-console");
    if marker {
        fs::write(&mk, "").unwrap();
    }
    let path = format!(
        "{}:{}",
        d.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let run = |a: &str| {
        Command::new("/bin/sh")
            .process_group(0)
            .arg("-c")
            .arg("echo $$ > \"$RUN/pgid\"; exec /bin/sh \"$@\"")
            .arg("sh")
            .arg(paths::repo("deploy/lichee/S96tailvision"))
            .arg(a)
            .env("PATH", &path)
            .env("RUN", &d)
            .env("TAILVISION_BIN", d.join("bin/tailvision"))
            .env("TAILVISION_RUN_DIR", &d)
            .env("TAILVISION_DEFAULTS", d.join("defaults"))
            .env("TAILVISION_USB_DNSMASQ_PID", d.join("none.pid"))
            .env("TAILVISION_USB_CONSOLE_MARKER", &mk)
            .env("TAILVISION_USB_TTY", &tty)
            .env("TAILVISION_AIC_DBG", d.join("aic"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
    };
    assert!(run("start").success());
    let argv = d.join("argv");
    let ok = wait_until(20, || argv.exists());
    let _ = fs::write(d.join("tailvision.stop"), "");
    // the service and everything it started share this process group
    let pg = fs::read_to_string(d.join("pgid")).unwrap_or_default();
    let _ = Command::new("kill")
        .args(["-9", "--", &format!("-{}", pg.trim())])
        .output();
    let out = if ok {
        fs::read_to_string(&argv).unwrap()
    } else {
        String::new()
    };
    let _ = fs::remove_dir_all(&d);
    assert!(ok, "stub tailvision never started");
    out
}

#[test]
fn s96_never_adds_usb_flags_of_its_own() {
    let s = read("deploy/lichee/S96tailvision");
    for l in s.lines().filter(|l| !l.trim_start().starts_with('#')) {
        assert!(!l.contains("--usb-console"), "{l}");
        assert!(!l.contains("--no-usb-setup"), "{l}");
    }
}

#[test]
fn s96_passes_the_same_arguments_with_and_without_the_marker() {
    // The marker is read by tailvision itself (--usb-console-file); the
    // script must not turn it into flags, so both runs get the same argv.
    let with = s96_args("argv-with", true, "TAILVISION_ARGS=\"--foo\"\n");
    let without = s96_args("argv-without", false, "TAILVISION_ARGS=\"--foo\"\n");
    assert_eq!(with.trim(), "--foo");
    assert_eq!(with, without);
}

#[test]
fn s96_passes_usb_flags_only_from_the_defaults_file() {
    let a = s96_args("argv-flag", false, "TAILVISION_ARGS=\"--no-usb-setup\"\n");
    assert_eq!(a.trim(), "--no-usb-setup");
    let b = s96_args("argv-none", false, "");
    assert_eq!(b.trim(), "");
}

// (4) install's inittab step on temporary inittab files

/// The `upgrade_inittab` function of install-lichee.sh, run on `file`.
/// Returns whether it reported a change.
fn run_upgrade(file: &Path) -> bool {
    let s = read("deploy/install-lichee.sh");
    let a = s.find("    upgrade_inittab() {").expect("upgrade_inittab");
    let b = s[a..].find("\n    }\n").unwrap() + a + 7;
    let script = format!("{}\nupgrade_inittab \"$1\"\n", &s[a..b]);
    Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg("sh")
        .arg(file)
        .status()
        .unwrap()
        .success()
}

const OLD_LINE: &str = "acm::respawn:/sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh";

fn inittab_with(tag: &str, acm: &str) -> (PathBuf, PathBuf) {
    let d = tmp(tag);
    let f = d.join("inittab");
    fs::write(
        &f,
        format!("::sysinit:/bin/true\n{acm}\nttyS0::respawn:/sbin/getty -L ttyS0 115200 vt100\n::shutdown:/bin/umount -a\n"),
    )
    .unwrap();
    (d, f)
}

fn gs0_lines(s: &str) -> usize {
    s.lines().filter(|l| l.contains("ttyGS0 ")).count()
}

#[test]
fn old_inittab_line_is_replaced_in_place() {
    let (d, f) = inittab_with("up-old", OLD_LINE);
    assert!(run_upgrade(&f));
    let got = fs::read_to_string(&f).unwrap();
    let want = format!(
        "::sysinit:/bin/true\n{}\nttyS0::respawn:/sbin/getty -L ttyS0 115200 vt100\n::shutdown:/bin/umount -a\n",
        image_line()
    );
    assert_eq!(got, want);
    assert_eq!(gs0_lines(&got), 1);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn intermediate_wait_only_line_is_upgraded() {
    let old = "acm::respawn:/bin/sh -c \"/etc/ttyGS0_wait.sh; exec /sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh\"";
    let (d, f) = inittab_with("up-mid", old);
    assert!(run_upgrade(&f));
    let got = fs::read_to_string(&f).unwrap();
    assert!(got.contains(&image_line()) && gs0_lines(&got) == 1);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn new_inittab_line_is_left_alone() {
    let (d, f) = inittab_with("up-new", &image_line());
    let before = fs::read_to_string(&f).unwrap();
    assert!(!run_upgrade(&f));
    assert_eq!(fs::read_to_string(&f).unwrap(), before);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn second_upgrade_changes_nothing() {
    let (d, f) = inittab_with("up-twice", OLD_LINE);
    assert!(run_upgrade(&f));
    let once = fs::read_to_string(&f).unwrap();
    assert!(!run_upgrade(&f));
    let twice = fs::read_to_string(&f).unwrap();
    assert_eq!(once, twice);
    assert_eq!(gs0_lines(&twice), 1);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn inittab_without_acm_line_is_untouched() {
    let d = tmp("up-none");
    let f = d.join("inittab");
    fs::write(&f, "::sysinit:/bin/true\n").unwrap();
    assert!(!run_upgrade(&f));
    assert_eq!(fs::read_to_string(&f).unwrap(), "::sysinit:/bin/true\n");
    let _ = fs::remove_dir_all(&d);
}
