//! Host run of deploy/update-via-bridge.sh with every external command
//! stubbed on PATH. No serial port, NBD or sudo is involved: `mount` copies a
//! prepared fake partition into the temp mount point and `umount` copies it
//! back, so the assertions look at the fake partitions.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const STUBS: &[(&str, &str)] = &[
    ("sudo", "echo \"sudo $*\" >> \"$LOG\"\nexec \"$@\"\n"),
    ("modprobe", "echo \"modprobe $*\" >> \"$LOG\"\n"),
    ("sleep", "exit 0\n"),
    ("sync", "exit 0\n"),
    (
        "partprobe",
        "echo \"partprobe $*\" >> \"$LOG\"\n[ -z \"${FAIL_PARTPROBE:-}\" ] || exit 1\n",
    ),
    ("nbd-client", "echo \"nbd-client $*\" >> \"$LOG\"\n"),
    ("kill", "echo \"kill $*\" >> \"$LOG\"\n"),
    ("pkill", "echo \"pkill $*\" >> \"$LOG\"\n"),
    ("sdusb", "echo \"sdusb $*\" >> \"$LOG\"\n"),
    (
        "mount",
        "echo \"mount $*\" >> \"$LOG\"\nd=$(basename \"$1\")\n\
         echo \"$2 $d\" >> \"$FAKE/mounts\"\ncp -a \"$FAKE/$d/.\" \"$2\"\n",
    ),
    (
        "umount",
        "echo \"umount $*\" >> \"$LOG\"\n\
         d=$(grep \"^$1 \" \"$FAKE/mounts\" | tail -1 | cut -d' ' -f2)\n\
         [ -n \"$d\" ] || exit 1\ncp -a \"$1/.\" \"$FAKE/$d/\"\nrm -rf \"$1\"/* \"$1\"/.[!.]* \"$1\"/..?*\n",
    ),
];

struct Env {
    dir: PathBuf,
}

impl Env {
    fn new(name: &str) -> Env {
        let dir = std::env::temp_dir().join(format!("pi_bridge_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for d in [
            "stubs",
            "fake/nbd0p1",
            "fake/nbd0p2/usr/local/bin",
            "fake/nbd0p2/etc/systemd/system",
            "target",
        ] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        for (n, body) in STUBS {
            let p = dir.join("stubs").join(n);
            fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::write(dir.join("fake/nbd0p1/config.txt"), "# pi config\n").unwrap();
        fs::write(dir.join("log"), "").unwrap();
        Env { dir }
    }

    fn fake_bin(&self, target: &Path) {
        let b = target.join("arm-unknown-linux-musleabihf/release");
        fs::create_dir_all(&b).unwrap();
        let p = b.join("tailvision");
        fs::write(&p, "fake binary").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn run(&self, args: &[&str], target: Option<&str>, with_sdusb: bool) -> Output {
        let stubs = self.dir.join("stubs");
        if !with_sdusb {
            let _ = fs::remove_file(stubs.join("sdusb"));
        }
        let mut c = Command::new("bash");
        c.arg(paths::repo("deploy/update-via-bridge.sh"))
            .args(args)
            .env("PATH", stub_path(&stubs))
            .env("LOG", self.dir.join("log"))
            .env("FAKE", self.dir.join("fake"))
            .env("TMPDIR", &self.dir);
        match target {
            Some(t) => c.env("CARGO_TARGET_DIR", t),
            None => c.env_remove("CARGO_TARGET_DIR"),
        };
        c.output().unwrap()
    }

    fn log(&self) -> String {
        fs::read_to_string(self.dir.join("log")).unwrap()
    }

    fn root(&self, p: &str) -> PathBuf {
        self.dir.join("fake/nbd0p2").join(p)
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Stubs first, then the caller's PATH (so a run with BusyBox applets first
/// on PATH exercises them), then the usual system directories.
fn stub_path(stubs: &Path) -> String {
    let inherited = std::env::var("PATH").unwrap_or_default();
    format!("{}:{inherited}:/usr/bin:/bin", stubs.display())
}

fn mode(p: &Path) -> u32 {
    fs::metadata(p).unwrap().permissions().mode() & 0o777
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn bad_option_prints_usage() {
    let e = Env::new("badopt");
    let o = e.run(&["-x"], None, true);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("usage:"));
    assert!(!e.log().contains("modprobe"));
}

#[test]
fn port_without_value_prints_usage() {
    let e = Env::new("noval");
    let o = e.run(&["-p"], None, true);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("usage:"));
}

#[test]
fn missing_binary_exits_before_touching_anything() {
    let e = Env::new("nobin");
    let t = e.dir.join("target");
    let o = e.run(&[], Some(t.to_str().unwrap()), true);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("build first"));
    assert!(e.log().is_empty());
}

#[test]
fn missing_sdusb_exits() {
    let e = Env::new("nosdusb");
    let t = e.dir.join("target");
    e.fake_bin(&t);
    let o = e.run(&[], Some(t.to_str().unwrap()), false);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("sdusb not found"));
    assert!(e.log().is_empty());
}

#[test]
fn installs_files_with_install_sh_paths_and_modes() {
    let e = Env::new("ok");
    let t = e.dir.join("target");
    e.fake_bin(&t);
    let o = e.run(&["-p", "/dev/ttyUSB7"], Some(t.to_str().unwrap()), true);
    assert!(o.status.success(), "{}", stderr(&o));
    let repo = paths::repo("deploy");

    let files: &[(&str, &str, u32)] = &[
        ("usr/local/bin/tailvision", "", 0o755),
        (
            "etc/systemd/system/tailvision.service",
            "tailvision.service",
            0o644,
        ),
        (
            "etc/systemd/system/tailscale-firstboot.service",
            "tailscale-firstboot.service",
            0o644,
        ),
        (
            "etc/NetworkManager/dnsmasq-shared.d/tailvision.conf",
            "dnsmasq-hotspot.conf",
            0o644,
        ),
        (
            "etc/systemd/journald.conf.d/tailvision.conf",
            "journald-persistent.conf",
            0o644,
        ),
        (
            "etc/modules-load.d/tailvision-gadget.conf",
            "modules-gadget.conf",
            0o644,
        ),
        (
            "etc/modprobe.d/tailvision-gadget.conf",
            "modprobe-gadget.conf",
            0o644,
        ),
    ];
    for (dst, src, m) in files {
        let p = e.root(dst);
        assert_eq!(mode(&p), *m, "{dst}");
        if src.is_empty() {
            assert_eq!(fs::read_to_string(&p).unwrap(), "fake binary");
        } else {
            assert_eq!(
                fs::read(&p).unwrap(),
                fs::read(repo.join(src)).unwrap(),
                "{dst}"
            );
        }
    }
    // Every path deploy/install.sh installs must be in the bridge update too
    // (the firstboot unit is image-only: build-image.sh installs it).
    let install = fs::read_to_string(repo.join("install.sh")).unwrap();
    for (dst, _, _) in files.iter().filter(|f| !f.0.contains("firstboot")) {
        let abs = format!("/{dst}");
        assert!(install.contains(&abs), "install.sh lacks {abs}");
    }

    // Boot partition: the dwc2 gadget overlay, appended once.
    let cfg = fs::read_to_string(e.dir.join("fake/nbd0p1/config.txt")).unwrap();
    assert!(cfg.starts_with("# pi config\n"));
    assert_eq!(cfg.matches("dtoverlay=dwc2,dr_mode=peripheral").count(), 1);

    let log = e.log();
    assert!(log.contains("modprobe nbd max_part=8"));
    assert!(log.contains("sdusb -p /dev/ttyUSB7 --force nbd /dev/nbd0"));
    assert!(log.contains("partprobe /dev/nbd0"));
    assert!(log.contains("mount /dev/nbd0p1 "));
    assert!(log.contains("mount /dev/nbd0p2 "));
    assert!(log.contains("nbd-client -d /dev/nbd0"));
    assert!(log.contains("sdusb -p /dev/ttyUSB7 unlock"));
    // Both partitions are unmounted, and the mount points are removed.
    // the explicit unmounts, then the trap's harmless repeats
    assert!(log.lines().filter(|l| l.starts_with("umount ")).count() >= 2);
    assert!(
        fs::read_dir(&e.dir).unwrap().all(|d| !d
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("tmp."))
    );
}

#[test]
fn card_without_config_directories_works() {
    // F7: an older image lacks these directories; install -d must make them.
    let e = Env::new("nodirs");
    for d in [
        "etc/NetworkManager",
        "etc/systemd/journald.conf.d",
        "etc/modules-load.d",
        "etc/modprobe.d",
    ] {
        assert!(!e.root(d).exists(), "{d} should be absent on the fake card");
    }
    let t = e.dir.join("target");
    e.fake_bin(&t);
    let o = e.run(&[], Some(t.to_str().unwrap()), true);
    assert!(o.status.success(), "{}", stderr(&o));
    let deploy = paths::repo("deploy");
    for (dst, src) in [
        (
            "etc/NetworkManager/dnsmasq-shared.d/tailvision.conf",
            "dnsmasq-hotspot.conf",
        ),
        (
            "etc/systemd/journald.conf.d/tailvision.conf",
            "journald-persistent.conf",
        ),
        (
            "etc/modules-load.d/tailvision-gadget.conf",
            "modules-gadget.conf",
        ),
        (
            "etc/modprobe.d/tailvision-gadget.conf",
            "modprobe-gadget.conf",
        ),
    ] {
        assert_eq!(
            fs::read(e.root(dst)).unwrap(),
            fs::read(deploy.join(src)).unwrap(),
            "{dst}"
        );
    }
}

#[test]
fn card_with_existing_directories_and_old_files_is_overwritten() {
    let e = Env::new("olddirs");
    let dst = "etc/NetworkManager/dnsmasq-shared.d/tailvision.conf";
    fs::create_dir_all(e.root("etc/NetworkManager/dnsmasq-shared.d")).unwrap();
    fs::write(e.root(dst), "stale").unwrap();
    let t = e.dir.join("target");
    e.fake_bin(&t);
    let o = e.run(&[], Some(t.to_str().unwrap()), true);
    assert!(o.status.success(), "{}", stderr(&o));
    let deploy = paths::repo("deploy");
    assert_eq!(
        fs::read(e.root(dst)).unwrap(),
        fs::read(deploy.join("dnsmasq-hotspot.conf")).unwrap()
    );
}

#[test]
fn existing_overlay_is_not_appended_again() {
    let e = Env::new("overlay");
    fs::write(
        e.dir.join("fake/nbd0p1/config.txt"),
        "[all]\ndtoverlay=dwc2,dr_mode=peripheral\n",
    )
    .unwrap();
    let t = e.dir.join("target");
    e.fake_bin(&t);
    let o = e.run(&[], Some(t.to_str().unwrap()), true);
    assert!(o.status.success(), "{}", stderr(&o));
    let cfg = fs::read_to_string(e.dir.join("fake/nbd0p1/config.txt")).unwrap();
    assert_eq!(cfg.matches("dr_mode=peripheral").count(), 1);
    assert!(e.log().contains("sdusb -p /dev/ttyUSB1 --force nbd"));
}

#[test]
fn commented_overlay_does_not_count_as_present() {
    let e = Env::new("commented_overlay");
    fs::write(
        e.dir.join("fake/nbd0p1/config.txt"),
        "[all]\n#dtoverlay=dwc2,dr_mode=peripheral\n",
    )
    .unwrap();
    let t = e.dir.join("target");
    e.fake_bin(&t);
    let o = e.run(&[], Some(t.to_str().unwrap()), true);
    assert!(o.status.success(), "{}", stderr(&o));
    let cfg = fs::read_to_string(e.dir.join("fake/nbd0p1/config.txt")).unwrap();
    assert!(
        cfg.lines()
            .any(|l| l == "dtoverlay=dwc2,dr_mode=peripheral"),
        "{cfg}"
    );
}

#[test]
fn relative_target_dir_is_relative_to_repo_root() {
    let e = Env::new("rel");
    let root = paths::repo_root();
    let rel = format!("target/pi_bridge_rel_{}", std::process::id());
    let abs = root.join(&rel);
    e.fake_bin(&abs);
    let o = e.run(&[], Some(&rel), true);
    let _ = fs::remove_dir_all(&abs);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        fs::read_to_string(e.root("usr/local/bin/tailvision")).unwrap(),
        "fake binary"
    );
}

#[test]
fn failure_still_cleans_up() {
    let e = Env::new("fail");
    let t = e.dir.join("target");
    e.fake_bin(&t);
    let stubs = e.dir.join("stubs");
    // partprobe fails: nothing is mounted yet, but the NBD export must be
    // stopped, disconnected and the card unlocked.
    let mut c = Command::new("bash");
    c.arg(paths::repo("deploy/update-via-bridge.sh"))
        .env("PATH", stub_path(&stubs))
        .env("LOG", e.dir.join("log"))
        .env("FAKE", e.dir.join("fake"))
        .env("TMPDIR", &e.dir)
        .env("FAIL_PARTPROBE", "1")
        .env("CARGO_TARGET_DIR", &t);
    let o = c.output().unwrap();
    assert!(!o.status.success());
    let log = e.log();
    assert!(log.contains("kill "));
    assert!(log.contains("nbd-client -d /dev/nbd0"));
    assert!(log.contains("sdusb -p /dev/ttyUSB1 unlock"));
    assert!(!log.contains("mount /dev/nbd0p2"));
    assert!(!e.root("usr/local/bin/tailvision").exists());
    assert!(
        fs::read_dir(&e.dir).unwrap().all(|d| !d
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("tmp."))
    );
}

/// Regression test for 14ec3b5: the umount stub used GNU `find -mindepth 1
/// -delete`, which BusyBox `find` (the LicheeRV Nano's userland) rejects. A
/// `find` that refuses -delete is put first on PATH; the whole update flow
/// must still succeed, with the mount cleared by the stub through POSIX rm.
#[test]
fn flow_succeeds_with_a_find_that_rejects_delete() {
    const BUSYBOX: &str = "/usr/bin/busybox";
    if !Path::new(BUSYBOX).exists() {
        eprintln!("skipped: {BUSYBOX} is missing");
        return;
    }
    let e = Env::new("busybox_find");
    let t = e.dir.join("target");
    e.fake_bin(&t);
    let find = e.dir.join("stubs/find");
    fs::write(
        &find,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do\n  case \"$a\" in\n    -delete) echo \"find: unrecognized: -delete\" >&2\n      echo \"find-rejected-delete\" >> \"$LOG\"; exit 1;;\n  esac\ndone\nexec {BUSYBOX} find \"$@\"\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&find, fs::Permissions::from_mode(0o755)).unwrap();

    let o = e.run(&["-p", "/dev/ttyUSB7"], Some(t.to_str().unwrap()), true);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        !e.log().contains("find-rejected-delete"),
        "the umount stub called find -delete"
    );
    assert_eq!(
        fs::read_to_string(e.root("usr/local/bin/tailvision")).unwrap(),
        "fake binary"
    );
}
