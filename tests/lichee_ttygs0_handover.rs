// SPDX-License-Identifier: MIT
//! F5 on the host: once /boot/usb-console is gone no getty is left on ttyGS0.
//!
//! Runs the real deploy/lichee/S96tailvision (its `hand_over_usb_console`,
//! reached through `start`) and the real wait loop of
//! deploy/lichee/ttyGS0_wait.sh with its paths pointed at a temp dir. The
//! tty is a plain file; a stand-in getty is a shell whose stdin is that file.
//! Nothing here ran on a board.

#[path = "support/paths.rs"]
mod paths;

use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn wait_for(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out waiting for {what}");
}

fn kill9(pid: &str) {
    let _ = Command::new("kill").args(["-9", pid]).output();
}

/// Processes whose fd 0 is `tty`.
fn holders(tty: &Path) -> Vec<u32> {
    let mut v = Vec::new();
    for e in fs::read_dir("/proc").unwrap().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        if fs::read_link(e.path().join("fd/0")).is_ok_and(|l| l == tty) {
            v.push(pid);
        }
    }
    v
}

struct Rig {
    dir: PathBuf,
    tty: PathBuf,
    marker: PathBuf,
    children: Vec<Child>,
}

impl Rig {
    fn new(tag: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("tv-ttygs0-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        let rig = Rig {
            tty: dir.join("ttyGS0"),
            marker: dir.join("usb-console"),
            dir,
            children: Vec::new(),
        };
        fs::write(&rig.tty, "").unwrap();
        let exec = |p: PathBuf, body: &str| {
            fs::write(&p, body).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        };
        exec(rig.dir.join("bin/logger"), "#!/bin/sh\ncat >/dev/null\n");
        exec(
            rig.dir.join("bin/tailvision"),
            "#!/bin/sh\necho $$ > \"$RUN/stub.pid\"\ntouch \"$RUN/started\"\nexec sleep 1000\n",
        );
        fs::write(rig.dir.join("aic"), "").unwrap();
        rig
    }

    /// A stand-in getty: stdin is the fake tty.
    fn standin(&mut self, ignore_term: bool) -> u32 {
        self.standin_body(if ignore_term {
            "trap '' TERM; while :; do sleep 1; done"
        } else {
            "while :; do sleep 1; done"
        })
    }

    /// A TERM-proof stand-in that keeps forking children that hold the tty.
    fn forking_standin(&mut self) -> u32 {
        self.standin_body("exec 3<&0; trap '' TERM; while :; do sleep 3 <&3 & sleep 0.02; done")
    }

    fn standin_body(&mut self, body: &str) -> u32 {
        let c = Command::new("/bin/sh")
            .args(["-c", body])
            .stdin(File::open(&self.tty).unwrap())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = c.id();
        self.children.push(c);
        wait_for("the stand-in to hold the tty", 10, || {
            holders(&self.tty).contains(&pid)
        });
        pid
    }

    /// `S96tailvision start` with the rig's paths; its loop runs
    /// hand_over_usb_console before the stub tailvision, which signals
    /// `started` once the handover is over.
    fn start_service(&self) {
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let st = Command::new("/bin/sh")
            .arg(paths::repo("deploy/lichee/S96tailvision"))
            .arg("start")
            .env("PATH", path)
            .env("RUN", &self.dir)
            .env("TAILVISION_BIN", self.dir.join("bin/tailvision"))
            .env("TAILVISION_RUN_DIR", &self.dir)
            .env("TAILVISION_DEFAULTS", self.dir.join("none"))
            .env("TAILVISION_USB_DNSMASQ_PID", self.dir.join("none.pid"))
            .env("TAILVISION_USB_CONSOLE_MARKER", &self.marker)
            .env("TAILVISION_USB_TTY", &self.tty)
            .env("TAILVISION_AIC_DBG", self.dir.join("aic"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(st.success());
        let started = self.dir.join("started");
        wait_for("tailvision stub to start", 20, || started.exists());
    }

    fn exited(&mut self, pid: u32) -> bool {
        for c in &mut self.children {
            if c.id() == pid {
                return c.try_wait().unwrap().is_some();
            }
        }
        panic!("unknown child");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // the loop first, so it cannot start another run
        let _ = fs::write(self.dir.join("tailvision.stop"), "");
        for f in ["tailvision-loop.pid", "stub.pid"] {
            if let Ok(s) = fs::read_to_string(self.dir.join(f)) {
                kill9(s.trim());
            }
        }
        for c in &mut self.children {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn marker_present_leaves_the_getty_alone() {
    let mut r = Rig::new("keep");
    fs::write(&r.marker, "").unwrap();
    let g = r.standin(false);
    r.start_service();
    assert!(!r.exited(g), "getty was ended with the marker present");
    assert!(holders(&r.tty).contains(&g));
}

#[test]
fn marker_absent_ends_the_getty() {
    let mut r = Rig::new("end");
    let g = r.standin(false);
    r.start_service();
    wait_for("the getty to end", 10, || r.exited(g));
    assert!(holders(&r.tty).is_empty(), "something still holds the tty");
}

#[test]
fn marker_absent_ends_a_getty_that_ignores_term() {
    let mut r = Rig::new("kill");
    let g = r.standin(true);
    r.start_service();
    wait_for("the TERM-proof getty to end", 10, || r.exited(g));
    assert!(holders(&r.tty).is_empty(), "something still holds the tty");
}

#[test]
fn marker_absent_leaves_no_holder_even_when_the_getty_keeps_forking() {
    let mut r = Rig::new("fork");
    let g = r.forking_standin();
    r.start_service();
    wait_for("the forking getty to end", 10, || r.exited(g));
    assert!(
        holders(&r.tty).is_empty(),
        "a forked child still holds the tty"
    );
}

#[test]
fn wait_script_blocks_without_the_marker() {
    let r = Rig::new("wait");
    // The script's first non-comment line, with the board paths swapped for
    // the rig's and a shorter poll interval.
    let sed = format!(
        "s#/dev/ttyGS0#{}#; s#/boot/usb-console#{}#; s#sleep 5#sleep 0.2#",
        r.tty.display(),
        r.marker.display()
    );
    let out = Command::new("sed")
        .arg(&sed)
        .arg(paths::repo("deploy/lichee/ttyGS0_wait.sh"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let script = r.dir.join("wait.sh");
    fs::write(&script, out.stdout).unwrap();
    let mut c = Command::new("/bin/sh")
        .arg(&script)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let still_waiting = c.try_wait().unwrap().is_none();
    fs::write(&r.marker, "").unwrap();
    let mut returned = false;
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if c.try_wait().unwrap().is_some() {
            returned = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if !returned {
        let _ = c.kill();
        let _ = c.wait();
    }
    assert!(still_waiting, "wait script returned without the marker");
    assert!(
        returned,
        "wait script did not return once the marker existed"
    );
}
