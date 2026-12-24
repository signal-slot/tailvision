//! Runs deploy/install-lichee.sh on the host with SSH and SCP replaced by
//! stand-ins that execute the remote side against a fake root (TV_ROOT) in a
//! temp dir. Nothing outside the temp dir is touched.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SSH: &str = "#!/bin/sh\nshift\nexec /bin/sh -c \"$1\"\n";
// scp <files...> host:/dir/ -> copy into $TV_ROOT/dir/
const SCP: &str = "#!/bin/sh\nfor last; do :; done\nd=\"$TV_ROOT${last#*:}\"\nmkdir -p \"$d\"\n\
n=$#\ni=0\nfor a; do i=$((i+1)); [ $i -lt $n ] && cp \"$a\" \"$d\"; done\nexit 0\n";

struct Env {
    tmp: PathBuf,
    // True when the rig lives under std::env::temp_dir(): removed on drop.
    cleanup: bool,
}

impl Drop for Env {
    fn drop(&mut self) {
        if self.cleanup {
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }
}

fn write(p: &Path, s: &str, mode: u32) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
    fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
}

impl Env {
    fn new(name: &str) -> Env {
        // The compile-time path is only used if it exists at runtime (never
        // created); otherwise (e.g. a test executable run on a board) stay
        // inside TMPDIR with a per-process name.
        let built = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let (tmp, cleanup) = if built.is_dir() {
            (built.join(name), false)
        } else {
            let n = format!("tv-install-lichee-{}-{name}", std::process::id());
            (std::env::temp_dir().join(n), true)
        };
        let _ = fs::remove_dir_all(&tmp);
        let e = Env { tmp, cleanup };
        fs::create_dir_all(e.tmp.join("root")).unwrap();
        write(&e.tmp.join("ssh"), SSH, 0o755);
        write(&e.tmp.join("scp"), SCP, 0o755);
        write(&e.tmp.join("stubs/tailscaled"), "#!/bin/sh\n", 0o755);
        e
    }
    fn root(&self) -> PathBuf {
        self.tmp.join("root")
    }
    fn build(&self, tag: &str) {
        let t = self
            .tmp
            .join("target/riscv64gc-unknown-linux-musl/release/tailvision");
        write(&t, &format!("tailvision {tag}"), 0o755);
        write(&self.tmp.join("cvi-still"), &format!("still {tag}"), 0o755);
    }
    fn run(&self, args: &[&str]) -> Output {
        let path = format!(
            "{}:{}",
            self.tmp.join("stubs").display(),
            std::env::var("PATH").unwrap()
        );
        Command::new("/bin/sh")
            .arg(paths::repo("deploy/install-lichee.sh"))
            .args(args)
            .env_remove("TAILVISION_BIN")
            .env("SSH", self.tmp.join("ssh"))
            .env("SCP", self.tmp.join("scp"))
            .env("TV_ROOT", self.root())
            .env("CARGO_TARGET_DIR", self.tmp.join("target"))
            .env("CVI_STILL", self.tmp.join("cvi-still"))
            .env("PATH", path)
            .output()
            .unwrap()
    }
    fn ok(&self, args: &[&str]) {
        let o = self.run(args);
        assert!(
            o.status.success(),
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
    }
    fn read(&self, rel: &str) -> Option<String> {
        fs::read_to_string(self.root().join(rel)).ok()
    }
}

const TV: &str = "usr/bin/tailvision";
const CS: &str = "usr/bin/cvi-still";
const REGS: &str = "usr/share/cvi-still/imx708.regs";

fn seed_original(e: &Env) {
    write(&e.root().join(TV), "tailvision ORIG", 0o755);
    write(&e.root().join(CS), "still ORIG", 0o755);
    write(&e.root().join(REGS), "regs ORIG", 0o644);
}

#[test]
fn first_install_keeps_originals() {
    let e = Env::new("inst1");
    seed_original(&e);
    e.build("v1");
    e.ok(&["root@unit"]);
    assert_eq!(e.read(TV).unwrap(), "tailvision v1");
    assert_eq!(e.read(CS).unwrap(), "still v1");
    assert_eq!(
        e.read("usr/bin/tailvision.orig").unwrap(),
        "tailvision ORIG"
    );
    assert_eq!(e.read("usr/bin/cvi-still.orig").unwrap(), "still ORIG");
    assert_eq!(
        e.read("usr/share/cvi-still/imx708.regs.orig").unwrap(),
        "regs ORIG"
    );
    assert_eq!(e.read("service.log").unwrap(), "stop\nstart\n");
    assert!(e.read("etc/init.d/S96tailvision").is_some());
    assert!(!e.root().join("root/.tv-install").exists());
}

#[test]
fn fresh_unit_has_no_orig() {
    let e = Env::new("inst0");
    e.build("v1");
    e.ok(&["root@unit"]);
    assert!(e.read("usr/bin/tailvision.orig").is_none());
    assert_eq!(e.read(TV).unwrap(), "tailvision v1");
}

#[test]
fn second_install_does_not_overwrite_orig() {
    let e = Env::new("inst2");
    seed_original(&e);
    e.build("v1");
    e.ok(&["root@unit"]);
    e.build("v2");
    e.ok(&["root@unit"]);
    assert_eq!(e.read(TV).unwrap(), "tailvision v2");
    assert_eq!(
        e.read("usr/bin/tailvision.orig").unwrap(),
        "tailvision ORIG"
    );
    assert_eq!(e.read("usr/bin/cvi-still.orig").unwrap(), "still ORIG");
    assert_eq!(
        e.read("usr/share/cvi-still/imx708.regs.orig").unwrap(),
        "regs ORIG"
    );
}

#[test]
fn refresh_orig_replaces_orig() {
    let e = Env::new("refresh");
    seed_original(&e);
    e.build("v1");
    e.ok(&["root@unit"]);
    e.build("v2");
    e.ok(&["--refresh-orig", "root@unit"]);
    assert_eq!(e.read("usr/bin/tailvision.orig").unwrap(), "tailvision v1");
    assert_eq!(e.read("usr/bin/cvi-still.orig").unwrap(), "still v1");
    assert_eq!(e.read(TV).unwrap(), "tailvision v2");
}

#[test]
fn restore_puts_originals_back_and_restarts() {
    let e = Env::new("restore");
    seed_original(&e);
    e.build("v1");
    e.ok(&["root@unit"]);
    fs::remove_file(e.root().join("service.log")).unwrap();
    e.ok(&["--restore", "root@unit"]);
    assert_eq!(e.read(TV).unwrap(), "tailvision ORIG");
    assert_eq!(e.read(CS).unwrap(), "still ORIG");
    assert_eq!(e.read(REGS).unwrap(), "regs ORIG");
    // .orig stays so restore can be repeated
    assert_eq!(
        e.read("usr/bin/tailvision.orig").unwrap(),
        "tailvision ORIG"
    );
    assert_eq!(e.read("service.log").unwrap(), "stop\nstart\n");
}

#[test]
fn restore_without_backups_fails() {
    let e = Env::new("restore_none");
    let o = e.run(&["--restore", "root@unit"]);
    assert!(!o.status.success());
}
