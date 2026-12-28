// SPDX-License-Identifier: MIT
//! deploy/lichee/ttyGS0_wait.sh hands ttyGS0 back to tailvision: once
//! /boot/usb-console is gone, the process that became the getty is ended.
//! The real script runs under /bin/sh with its two paths pointed into a temp
//! dir and a `sleep` standing in for the getty. No board, root or network.

#[path = "support/paths.rs"]
mod paths;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const WHILE: &str = "while [ ! -e /dev/ttyGS0 ] || [ ! -e /boot/usb-console ]; do sleep 5; done";

fn script() -> String {
    std::fs::read_to_string(paths::repo_root().join("deploy/lichee/ttyGS0_wait.sh")).unwrap()
}

fn alive(pid: u32) -> bool {
    // A zombie counts as gone.
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(s) => !s.rsplit(") ").next().unwrap_or("").starts_with('Z'),
        Err(_) => false,
    }
}

fn wait_until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tv-handover-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fake_script(dir: &Path) -> PathBuf {
    let s = script()
        .replace(
            "/boot/usb-console",
            dir.join("usb-console").to_str().unwrap(),
        )
        .replace("/dev/ttyGS0", dir.join("ttyGS0").to_str().unwrap());
    let p = dir.join("wait.sh");
    std::fs::write(&p, s).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[test]
fn while_line_is_verbatim() {
    assert!(script().lines().any(|l| l == WHILE));
}

#[test]
fn getty_is_ended_once_the_marker_is_gone() {
    if !Path::new("/proc/self/stat").exists() {
        eprintln!("skipped: no /proc");
        return;
    }
    let dir = scratch("kill");
    std::fs::write(dir.join("usb-console"), "").unwrap();
    std::fs::write(dir.join("ttyGS0"), "").unwrap();
    let wait = fake_script(&dir);
    // Like the inittab line: the sh runs the wait script, then execs the
    // "getty" (a sleep with a marker argument).
    let mut child = Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("{} ; exec sleep 600", wait.display()))
        .env("TTYGS0_POLL", "0.2")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    // The script returned (the sh became sleep) and the watcher runs.
    wait_until("stand-in becomes sleep", || {
        std::fs::read_to_string(format!("/proc/{pid}/cmdline"))
            .map(|c| c.starts_with("sleep"))
            .unwrap_or(false)
    });
    let watcher = || {
        std::fs::read_dir("/proc")
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let p: u32 = e.file_name().to_str()?.parse().ok()?;
                let c = std::fs::read(format!("/proc/{p}/cmdline")).ok()?;
                let c = String::from_utf8_lossy(&c).replace('\0', " ");
                (c.contains(wait.to_str().unwrap()) && alive(p)).then_some(p)
            })
            .count()
    };
    std::thread::sleep(Duration::from_millis(1000));
    assert!(alive(pid), "stand-in must keep running with the marker");
    assert!(watcher() > 0, "watcher should be running");

    std::fs::remove_file(dir.join("usb-console")).unwrap();
    wait_until("stand-in ended", || {
        child.try_wait().unwrap().is_some() || !alive(pid)
    });
    let _ = child.wait();
    wait_until("watcher gone", || watcher() == 0);
    let _ = std::fs::remove_dir_all(&dir);
}
