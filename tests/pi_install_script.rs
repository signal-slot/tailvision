// SPDX-License-Identifier: MIT
//! deploy/install.sh puts `modprobe.blacklist=dwc2` on the kernel command line
//! of an already-running Raspberry Pi OS, as build-image.sh does for the image
//! (the initramfs loads dwc2 before modprobe.d applies). Run on the host
//! against stub scp/ssh/sudo; nothing here touches a Raspberry Pi.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCP: &str = "#!/bin/sh\nfor a; do last=\"$a\"; done\nn=$#; i=0\nfor a; do i=$((i+1)); [ $i -lt $n ] && cp \"$a\" \"$FAKE_ROOT/tmp/\"; done\nexit 0\n";
const SSH: &str = "#!/bin/sh\nshift\nprintf '%s\\n' \"$1\" | sed -E \"s#(^|[ \\\"])/(tmp|usr|etc|boot)/#\\1$FAKE_ROOT/\\2/#g\" > \"$FAKE_ROOT/remote.sh\"\nexec sh \"$FAKE_ROOT/remote.sh\"\n";

struct Rig(PathBuf);

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn exe(p: &Path, body: &str) {
    fs::write(p, body).unwrap();
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A fake root whose `boot_dir` ("boot/firmware" or "boot") holds the given cmdline.txt.
fn rig(name: &str, boot_dir: &str, cmdline: &str) -> Rig {
    let root =
        std::env::temp_dir().join(format!("pi_install_script_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let r = Rig(root.clone());
    for d in [
        "tmp",
        "usr/local/bin",
        "etc/systemd/system",
        "etc/modules-load.d",
        "etc/modprobe.d",
        "boot/firmware",
        "stubs",
    ] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("boot/firmware/config.txt"), "# existing\n").unwrap();
    fs::write(root.join(boot_dir).join("cmdline.txt"), cmdline).unwrap();
    for (n, b) in [
        ("scp", SCP),
        ("ssh", SSH),
        ("sudo", "#!/bin/sh\nexec \"$@\"\n"),
        ("systemctl", "#!/bin/sh\nexit 0\n"),
    ] {
        exe(&root.join("stubs").join(n), b);
    }
    let d = root.join("target/arm-unknown-linux-musleabihf/release");
    fs::create_dir_all(&d).unwrap();
    exe(&d.join("tailvision"), "#!/bin/sh\n");
    r
}

fn install(r: &Rig) {
    let root = &r.0;
    let path = format!(
        "{}:{}",
        root.join("stubs").display(),
        std::env::var("PATH").unwrap()
    );
    let o = Command::new("sh")
        .arg(paths::repo("deploy/install.sh"))
        .arg("pi@zero1")
        .env("PATH", path)
        .env("FAKE_ROOT", root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

fn cmdline(r: &Rig, boot_dir: &str) -> String {
    fs::read_to_string(r.0.join(boot_dir).join("cmdline.txt")).unwrap()
}

const BASE: &str = "console=serial0,115200 root=PARTUUID=1234-02 rootwait quiet\n";

#[test]
fn dwc2_token_added_once_to_a_single_line() {
    let r = rig("add", "boot/firmware", BASE);
    install(&r);
    install(&r);
    let c = cmdline(&r, "boot/firmware");
    assert_eq!(c.matches("modprobe.blacklist=dwc2").count(), 1, "{c}");
    assert_eq!(
        c,
        "console=serial0,115200 root=PARTUUID=1234-02 rootwait quiet modprobe.blacklist=dwc2\n"
    );
}

#[test]
fn dwc2_token_goes_into_old_boot_layout() {
    let r = rig("old", "boot", BASE);
    // Old releases have no /boot/firmware/cmdline.txt.
    install(&r);
    install(&r);
    let c = cmdline(&r, "boot");
    assert_eq!(c.matches("modprobe.blacklist=dwc2").count(), 1, "{c}");
    assert_eq!(c.lines().count(), 1, "{c}");
}

#[test]
fn existing_blacklist_parameter_is_merged_not_duplicated() {
    let r = rig(
        "merge",
        "boot/firmware",
        "rootwait modprobe.blacklist=foo quiet\n",
    );
    install(&r);
    install(&r);
    let c = cmdline(&r, "boot/firmware");
    assert_eq!(c, "rootwait modprobe.blacklist=foo,dwc2 quiet\n");
    let r = rig(
        "have",
        "boot/firmware",
        "rootwait modprobe.blacklist=a,dwc2,b quiet\n",
    );
    install(&r);
    assert_eq!(
        cmdline(&r, "boot/firmware"),
        "rootwait modprobe.blacklist=a,dwc2,b quiet\n"
    );
}
