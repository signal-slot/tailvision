//! Pi deployment facts for setup over the USB cable: the options that switch
//! it, the service unit's access to ttyGS0, the usb-console marker and the
//! absence of any getty enabled on ttyGS0 by the Pi image. Files are read and
//! `--help` is run; nothing is started and no device is touched.

use std::process::Command;

#[path = "support/paths.rs"]
mod paths;

fn read(rel: &str) -> String {
    std::fs::read_to_string(paths::repo(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

/// Non-comment lines of a unit or conf file, trimmed.
fn active_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

fn help() -> String {
    let out = Command::new(paths::tailvision_bin())
        .arg("--help")
        .output()
        .expect("run tailvision");
    assert!(out.status.success(), "--help failed: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

// ---- (1) --help ----

#[test]
fn help_lists_no_usb_setup_and_hotspot() {
    let h = help();
    for opt in ["--no-usb-setup", "--hotspot"] {
        assert!(
            h.lines().any(|l| l.contains(&format!("{opt} "))
                || l.trim_end().ends_with(opt)
                || l.contains(&format!("{opt},"))),
            "{opt} missing from --help:\n{h}"
        );
    }
}

// ---- (2) the service unit and ttyGS0 ----

fn unit_lines() -> Vec<String> {
    active_lines(&read("deploy/tailvision.service"))
}

fn setting<'a>(lines: &'a [String], key: &str) -> Option<&'a str> {
    lines
        .iter()
        .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
        .map(str::trim)
}

#[test]
fn unit_does_not_hide_dev() {
    let u = unit_lines();
    for l in &u {
        assert!(
            !l.starts_with("PrivateDevices=")
                || matches!(setting(&u, "PrivateDevices"), Some("no" | "false" | "0")),
            "PrivateDevices hides /dev/ttyGS0: {l}"
        );
    }
    for hide in ["InaccessiblePaths", "TemporaryFileSystem"] {
        let v = setting(&u, hide).unwrap_or("");
        assert!(!v.contains("/dev"), "{hide} hides /dev: {v}");
    }
}

#[test]
fn unit_device_policy_allows_ttygs0() {
    let u = unit_lines();
    match setting(&u, "DevicePolicy") {
        None | Some("auto") => {}
        Some(p) => {
            // closed or strict: ttyGS0 must be allowed explicitly.
            let allowed = u.iter().any(|l| {
                l.starts_with("DeviceAllow=")
                    && (l.contains("/dev/ttyGS0") || l.contains("char-ttyGS"))
                    && l.contains('r')
                    && l.contains('w')
            });
            assert!(allowed, "DevicePolicy={p} without a ttyGS0 DeviceAllow");
        }
    }
}

#[test]
fn unit_protect_system_leaves_dev_alone() {
    let u = unit_lines();
    // strict/full/true make /usr, /boot, /etc (and with strict all of the
    // file system) read-only but never /dev, which stays the real devtmpfs;
    // only PrivateDevices swaps it.
    let ps = setting(&u, "ProtectSystem").unwrap_or("no");
    assert!(
        matches!(ps, "strict" | "full" | "yes" | "true" | "no" | "false"),
        "unexpected ProtectSystem={ps}"
    );
    assert!(
        !u.iter()
            .any(|l| l.starts_with("ReadOnlyPaths=") && l.contains("/dev")),
        "ReadOnlyPaths covers /dev"
    );
    assert!(
        !u.iter().any(|l| l.starts_with("ProtectKernelModules=")
            && matches!(l.split('=').nth(1), Some("yes" | "true"))),
        "ProtectKernelModules would block modprobe dwc2"
    );
}

#[test]
fn unit_keeps_cap_sys_module_for_modprobe_dwc2() {
    let u = unit_lines();
    let caps = setting(&u, "CapabilityBoundingSet").expect("CapabilityBoundingSet");
    assert!(
        caps.split_whitespace().any(|c| c == "CAP_SYS_MODULE"),
        "CAP_SYS_MODULE missing: {caps}"
    );
}

// ---- (3) the marker and the getty ----

#[test]
fn build_image_writes_marker_at_boot_firmware_usb_console() {
    // src/board.rs boot_file("usb-console") is <boot_dir>/usb-console, and a
    // Pi image's boot partition is mounted at /boot/firmware.
    let board = read("src/board.rs");
    assert!(
        board.contains("\"/boot/firmware\"") && board.contains("pub fn boot_file"),
        "board.rs boot_file/boot_dir changed"
    );
    let sh = read("deploy/build-image.sh");
    let touches = sh
        .lines()
        .any(|l| l.contains("touch") && l.contains("usb-console"));
    assert!(
        touches,
        "build-image.sh does not write the usb-console marker"
    );
    // The marker lives in the boot partition mount, which is the one that
    // ends up at /boot/firmware.
    assert!(
        sh.contains("$bootmnt/usb-console"),
        "marker is not written into the boot mount"
    );
    assert!(
        sh.contains("/boot/firmware"),
        "build-image.sh no longer names /boot/firmware"
    );
}

#[test]
fn nothing_in_pi_deploy_enables_serial_getty_on_ttygs0() {
    let mut files: Vec<String> = ["deploy/build-image.sh", "deploy/install.sh"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for e in std::fs::read_dir(paths::repo("deploy")).expect("read deploy") {
        let p = e.unwrap().path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        if ext == "service" || ext == "conf" {
            files.push(format!(
                "deploy/{}",
                p.file_name().unwrap().to_string_lossy()
            ));
        }
    }
    assert!(files.len() >= 5, "too few files scanned: {files:?}");
    for f in files {
        for (i, l) in read(&f).lines().enumerate() {
            let t = l.trim();
            if t.starts_with('#') {
                continue;
            }
            let getty = t.contains("serial-getty") || t.contains("getty@ttyGS0");
            assert!(
                !(getty && t.contains("ttyGS0")),
                "{f}:{}: enables a getty on ttyGS0: {t}",
                i + 1
            );
            for verb in ["enable", "start", "systemctl"] {
                assert!(
                    !(t.contains(verb) && t.contains("serial-getty@")),
                    "{f}:{}: touches serial-getty: {t}",
                    i + 1
                );
            }
        }
    }
}
