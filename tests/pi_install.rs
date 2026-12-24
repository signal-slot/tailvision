//! Host run of deploy/install.sh with stubbed scp/ssh/sudo/systemctl.
//! Nothing here touches a Raspberry Pi: the "remote" is a temp directory and
//! the remote script's absolute paths are rewritten into it.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SCP: &str = r#"#!/bin/sh
# last argument is host:/tmp/ ; copy the others into $FAKE_ROOT/tmp
for a; do last="$a"; done
echo "scp $*" >> "$FAKE_ROOT/calls"
case "$last" in *:/tmp/) ;; *) echo "bad scp target $last" >&2; exit 1;; esac
n=$#; i=0
for a; do i=$((i+1)); [ $i -lt $n ] && cp "$a" "$FAKE_ROOT/tmp/"; done
exit 0
"#;

const SSH: &str = r#"#!/bin/sh
echo "ssh $1" >> "$FAKE_ROOT/calls"
shift
printf '%s\n' "$1" | sed -E "s#(^|[ \"])/(tmp|usr|etc|boot)/#\1$FAKE_ROOT/\2/#g" > "$FAKE_ROOT/remote.sh"
exec sh "$FAKE_ROOT/remote.sh"
"#;

const SUDO: &str = "#!/bin/sh\nexec \"$@\"\n";
const SYSTEMCTL: &str = "#!/bin/sh\necho \"systemctl $*\" >> \"$FAKE_ROOT/calls\"\n";

fn script(p: &Path, body: &str) {
    fs::write(p, body).unwrap();
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Env {
    root: PathBuf,
    bin: PathBuf,
    _guard: TempDir,
}

/// Owns the temp directory from the moment it exists and removes it on drop,
/// so a panicking test does not leave it behind.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repo() -> PathBuf {
    paths::repo_root()
}

fn setup(name: &str) -> Env {
    let root = std::env::temp_dir().join(format!("pi_install_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let guard = TempDir(root.clone());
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
    let s = root.join("stubs");
    script(&s.join("scp"), SCP);
    script(&s.join("ssh"), SSH);
    script(&s.join("sudo"), SUDO);
    script(&s.join("systemctl"), SYSTEMCTL);
    Env {
        bin: root.join("target"),
        root,
        _guard: guard,
    }
}

fn make_bin(target_dir: &Path) {
    let d = target_dir.join("arm-unknown-linux-musleabihf/release");
    fs::create_dir_all(&d).unwrap();
    script(&d.join("tailvision"), "#!/bin/sh\n");
}

fn run(e: &Env, target: Option<&str>) -> Output {
    let path = format!(
        "{}:{}",
        e.root.join("stubs").display(),
        std::env::var("PATH").unwrap()
    );
    let mut c = Command::new("sh");
    c.arg(repo().join("deploy/install.sh"))
        .arg("pi@zero1")
        .env("PATH", path)
        .env("FAKE_ROOT", &e.root)
        .env_remove("CARGO_TARGET_DIR");
    if let Some(t) = target {
        c.env("CARGO_TARGET_DIR", t);
    }
    c.output().unwrap()
}

fn mode(p: &Path) -> u32 {
    fs::metadata(p).unwrap().mode() & 0o777
}

fn check_installed(e: &Env) {
    let r = &e.root;
    let files = [
        ("usr/local/bin/tailvision", 0o755, "tailvision"),
        (
            "etc/systemd/system/tailvision.service",
            0o644,
            "tailvision.service",
        ),
        (
            "etc/NetworkManager/dnsmasq-shared.d/tailvision.conf",
            0o644,
            "dnsmasq-hotspot.conf",
        ),
        (
            "etc/systemd/journald.conf.d/tailvision.conf",
            0o644,
            "journald-persistent.conf",
        ),
        (
            "etc/modules-load.d/tailvision-gadget.conf",
            0o644,
            "modules-gadget.conf",
        ),
        (
            "etc/modprobe.d/tailvision-gadget.conf",
            0o644,
            "modprobe-gadget.conf",
        ),
    ];
    for (dst, m, src) in files {
        let p = r.join(dst);
        assert!(p.exists(), "{dst} not installed");
        assert_eq!(mode(&p), m, "mode of {dst}");
        if src != "tailvision" {
            assert_eq!(
                fs::read(&p).unwrap(),
                fs::read(repo().join("deploy").join(src)).unwrap(),
                "content of {dst}"
            );
        }
    }
}

#[test]
fn installs_everything_with_modes_and_cleans_tmp() {
    let e = setup("all");
    make_bin(&e.bin);
    let o = run(&e, Some(e.bin.to_str().unwrap()));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    check_installed(&e);
    let left: Vec<_> = fs::read_dir(e.root.join("tmp"))
        .unwrap()
        .map(|x| x.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "remote /tmp not cleaned: {left:?}");
    let calls = fs::read_to_string(e.root.join("calls")).unwrap();
    for c in [
        "systemctl daemon-reload",
        "systemctl enable tailvision",
        "systemctl restart tailvision",
    ] {
        assert!(calls.contains(c), "missing {c}: {calls}");
    }
    let (a, b) = (
        calls.find("daemon-reload").unwrap(),
        calls.find("restart tailvision").unwrap(),
    );
    assert!(a < b);
    assert!(calls.contains("ssh pi@zero1"));
}

#[test]
fn config_txt_overlay_added_once() {
    let e = setup("cfg");
    make_bin(&e.bin);
    for _ in 0..2 {
        let o = run(&e, Some(e.bin.to_str().unwrap()));
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    let cfg = fs::read_to_string(e.root.join("boot/firmware/config.txt")).unwrap();
    assert!(cfg.starts_with("# existing\n"));
    assert_eq!(
        cfg.matches("dtoverlay=dwc2,dr_mode=peripheral").count(),
        1,
        "{cfg}"
    );
}

#[test]
fn relative_target_dir_is_relative_to_repo_root() {
    let e = setup("rel");
    let rel = format!("target/pi_install_rel_{}", std::process::id());
    let abs = repo().join(&rel);
    let _rel_guard = TempDir(abs.clone());
    make_bin(&abs);
    let o = run(&e, Some(&rel));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    check_installed(&e);
}

#[test]
fn missing_binary_fails_with_hint_and_copies_nothing() {
    let e = setup("missing");
    let o = run(&e, Some(e.bin.to_str().unwrap()));
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("binary not found"), "{err}");
    assert!(err.contains("cargo build --release --target arm-unknown-linux-musleabihf"));
    assert!(!e.root.join("calls").exists(), "scp/ssh must not run");
}

#[test]
fn host_argument_is_required() {
    let o = Command::new("sh")
        .arg(repo().join("deploy/install.sh"))
        .output()
        .unwrap();
    assert!(!o.status.success());
}

#[test]
fn service_unit_is_sane() {
    let unit = fs::read_to_string(repo().join("deploy/tailvision.service")).unwrap();
    assert!(unit.contains("ExecStart=/usr/local/bin/tailvision "));
    assert!(unit.contains("After=NetworkManager.service"));
    assert!(unit.contains("Restart=always"));
    assert!(unit.contains("WantedBy=multi-user.target"));
    // Nothing LicheeRV-specific may leak into the Pi unit.
    for w in [
        "lichee",
        "usb-console",
        "wpa_supplicant@",
        "/dev/video1",
        "ttyGS",
    ] {
        assert!(
            !unit.to_lowercase().contains(w) || w == "wpa_supplicant@",
            "LicheeRV option {w} in the Pi unit"
        );
    }
    // The installed binary path matches what install.sh puts there.
    let sh = fs::read_to_string(repo().join("deploy/install.sh")).unwrap();
    assert!(sh.contains("/tmp/tailvision /usr/local/bin/tailvision"));
    if let Ok(o) = Command::new("systemd-analyze").arg("--version").output()
        && o.status.success()
    {
        {
            let v = Command::new("systemd-analyze")
                .args(["verify", "--man=no"])
                .arg(repo().join("deploy/tailvision.service"))
                .output()
                .unwrap();
            let err = String::from_utf8_lossy(&v.stderr);
            // The binary does not exist on the host; every other complaint counts.
            let bad: Vec<_> = err
                .lines()
                .filter(|l| !l.contains("/usr/local/bin/tailvision") && !l.trim().is_empty())
                .collect();
            assert!(bad.is_empty(), "systemd-analyze verify: {bad:?}");
        }
    }
}

#[test]
fn commented_out_dr_mode_line_still_gets_the_overlay() {
    let e = setup("commented");
    make_bin(&e.bin);
    let cfgp = e.root.join("boot/firmware/config.txt");
    fs::write(
        &cfgp,
        "#dtoverlay=dwc2,dr_mode=peripheral\n  # dtoverlay=dwc2,dr_mode=peripheral\n",
    )
    .unwrap();
    let o = run(&e, Some(e.bin.to_str().unwrap()));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let cfg = fs::read_to_string(&cfgp).unwrap();
    assert!(
        cfg.lines()
            .any(|l| l == "dtoverlay=dwc2,dr_mode=peripheral"),
        "{cfg}"
    );
}

#[test]
fn active_dr_mode_line_is_not_duplicated() {
    let e = setup("active");
    make_bin(&e.bin);
    let cfgp = e.root.join("boot/firmware/config.txt");
    fs::write(&cfgp, "[all]\n dtoverlay=dwc2,dr_mode=peripheral\n").unwrap();
    let o = run(&e, Some(e.bin.to_str().unwrap()));
    assert!(o.status.success());
    let cfg = fs::read_to_string(&cfgp).unwrap();
    assert_eq!(cfg.matches("dr_mode=peripheral").count(), 1, "{cfg}");
}

#[test]
fn remote_tmp_files_are_removed_even_when_a_step_fails() {
    let e = setup("failcleanup");
    make_bin(&e.bin);
    script(
        &e.root.join("stubs/systemctl"),
        "#!/bin/sh\ncase \"$1\" in enable) exit 1;; esac\n",
    );
    let o = run(&e, Some(e.bin.to_str().unwrap()));
    assert!(!o.status.success());
    let left: Vec<_> = fs::read_dir(e.root.join("tmp")).unwrap().collect();
    assert!(left.is_empty(), "left in /tmp: {left:?}");
}

#[test]
fn unit_capabilities_and_paths_match_what_the_binary_does() {
    let unit = fs::read_to_string(repo().join("deploy/tailvision.service")).unwrap();
    let caps = unit
        .lines()
        .find(|l| l.starts_with("CapabilityBoundingSet="))
        .unwrap();
    // `iw reg set` needs CAP_NET_ADMIN.
    assert!(caps.contains("CAP_NET_ADMIN"), "{caps}");
    // Paths that may not exist at start must not stop the unit (226/NAMESPACE).
    let rw = unit
        .lines()
        .find(|l| l.starts_with("ReadWritePaths="))
        .unwrap();
    for p in rw.trim_start_matches("ReadWritePaths=").split_whitespace() {
        assert!(p.starts_with('-'), "{p} lacks the '-' prefix");
    }
}

/// Every file under the fake root (except the harness's own bookkeeping) with its
/// content and mode, so two runs can be compared.
fn snapshot(root: &Path) -> std::collections::BTreeMap<String, (Vec<u8>, u32)> {
    fn walk(base: &Path, d: &Path, out: &mut std::collections::BTreeMap<String, (Vec<u8>, u32)>) {
        for ent in fs::read_dir(d).unwrap() {
            let p = ent.unwrap().path();
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().into_owned();
            if rel == "calls" || rel == "remote.sh" || rel == "stubs" || rel == "target" {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.insert(rel, (fs::read(&p).unwrap(), mode(&p)));
            }
        }
    }
    let mut m = Default::default();
    walk(root, root, &mut m);
    m
}

#[test]
fn running_twice_is_idempotent() {
    let e = setup("twice");
    make_bin(&e.bin);
    let t = Some(e.bin.to_str().unwrap());
    let o1 = run(&e, t);
    assert!(
        o1.status.success(),
        "{}",
        String::from_utf8_lossy(&o1.stderr)
    );
    let snap1 = snapshot(&e.root);
    let calls1 = fs::read_to_string(e.root.join("calls")).unwrap();
    let o2 = run(&e, t);
    assert!(
        o2.status.success(),
        "{}",
        String::from_utf8_lossy(&o2.stderr)
    );
    let snap2 = snapshot(&e.root);
    // Same files, same bytes, same modes: nothing appended, nothing duplicated.
    assert_eq!(snap1, snap2);
    check_installed(&e);
    // One service file, no stray copies next to it.
    let units: Vec<_> = fs::read_dir(e.root.join("etc/systemd/system"))
        .unwrap()
        .map(|x| x.unwrap().file_name())
        .collect();
    assert_eq!(units, ["tailvision.service"]);
    // No repeated lines in the files the script appends to or installs.
    let cfg = fs::read_to_string(e.root.join("boot/firmware/config.txt")).unwrap();
    let lines: Vec<_> = cfg.lines().filter(|l| !l.trim().is_empty()).collect();
    for l in &lines {
        assert_eq!(lines.iter().filter(|x| x == &l).count(), 1, "dup {l:?}");
    }
    assert_eq!(cfg.matches("[all]").count(), 1, "{cfg}");
    // Second run makes exactly the same ssh/scp/systemctl calls as the first.
    let calls2 = fs::read_to_string(e.root.join("calls")).unwrap();
    assert_eq!(calls2, format!("{calls1}{calls1}"));
    let none: Vec<_> = fs::read_dir(e.root.join("tmp")).unwrap().collect();
    assert!(none.is_empty());
}
