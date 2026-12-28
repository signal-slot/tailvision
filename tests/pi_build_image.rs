//! Runs deploy/build-image.sh (the Raspberry Pi Zero W SD image) under bash
//! against stub programs: no network, no sudo, no loop devices, no real image.
//!
//! The script is copied with the deploy files it installs into a temporary
//! repository, so its `build/` lands there. sudo runs its arguments
//! unprivileged; losetup hands out a fake /dev/loop7; mount fills the mount
//! point from a fake boot or root partition and umount copies what the script
//! wrote there out again, so the tests see exactly what would go into the
//! image. curl serves a fake Raspberry Pi OS image, its checksum and a fake
//! Tailscale tarball; xz "decompresses" with cat; cargo leaves a fake binary.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

fn repo_dir() -> PathBuf {
    paths::repo_root()
}
const TS_VERSION: &str = "9.9.9";
const ARM_BIN: &str = "arm-unknown-linux-musleabihf/release/tailvision";

/// Files the script reads from deploy/.
const DEPLOY_FILES: &[&str] = &[
    "build-image.sh",
    "tailvision.service",
    "tailscale-firstboot.service",
    "modules-gadget.conf",
    "modprobe-gadget.conf",
    "journald-persistent.conf",
    "dnsmasq-hotspot.conf",
    "image.env.example",
];

// Every stub logs its name and arguments, and fails when FAKE_FAIL names it.
const PRELUDE: &str = r#"name="$(basename "$0")"
{ printf '%s' "$name"; printf ' %s' "$@"; echo; } >> "$STUB_LOG"
if [ "${FAKE_FAIL:-}" = "$name" ]; then echo "$name: failing as asked" >&2; exit 1; fi
"#;

const SUDO: &str = r#"exec "$@"
"#;

const CURL: &str = r#"out=""; url=""
while [ $# -gt 0 ]; do
    case "$1" in
        -o) out="$2"; shift 2 ;;
        -*) shift ;;
        *) url="$1"; shift ;;
    esac
done
[ -n "$out" ] || { echo "curl stub: no -o" >&2; exit 2; }
case "$url" in
    https://downloads.raspberrypi.com/*.img.xz.sha256)
        sum="$(sha256sum "$FAKE_DIR/base.img.xz" | cut -d' ' -f1)"
        [ -n "${FAKE_SHA_BAD:-}" ] && sum=0000000000000000000000000000000000000000000000000000000000000000
        printf '%s  %s\n' "$sum" "$(basename "${url%.sha256}")" > "$out" ;;
    https://downloads.raspberrypi.com/*.img.xz)
        if [ -n "${FAKE_CURL_CUT:-}" ]; then printf 'partial' > "$out"; exit 18; fi
        cp "$FAKE_DIR/base.img.xz" "$out" ;;
    https://pkgs.tailscale.com/stable/tailscale_*_arm.tgz)
        cp "$FAKE_DIR/tailscale.tgz" "$out" ;;
    *) echo "curl stub: unexpected URL $url" >&2; exit 99 ;;
esac
"#;

const XZ: &str = r#"case "$1" in
    -dc) cat "$2" ;;
    -dk) cp "$2" "${2%.xz}" ;;
    *) echo "xz stub: unexpected $1" >&2; exit 2 ;;
esac
"#;

const LOSETUP: &str = r#"case "$1" in
    -Pf) [ "$2" = --show ] && [ -f "$3" ] || exit 2; echo /dev/loop7 ;;
    -d) [ "$2" = /dev/loop7 ] || exit 1 ;;
    *) exit 2 ;;
esac
"#;

const MOUNT: &str = r#"case "$1" in
    /dev/loop7p1) part=p1 ;;
    /dev/loop7p2) part=p2 ;;
    *) echo "mount stub: unexpected device $1" >&2; exit 32 ;;
esac
[ -d "$2" ] || exit 32
cp -a "$FAKE_DIR/$part/." "$2/"
echo "$part" > "$STUB_DIR/mnt$(echo "$2" | tr / _)"
"#;

const UMOUNT: &str = r#"rec="$STUB_DIR/mnt$(echo "$1" | tr / _)"
[ -f "$rec" ] || { echo "umount stub: $1 not mounted" >&2; exit 32; }
part="$(cat "$rec")"
rm -rf "$OUT_DIR/$part"
mkdir -p "$OUT_DIR/$part"
cp -a "$1/." "$OUT_DIR/$part/"
find "$1" -mindepth 1 -delete
rm -f "$rec"
"#;

const OPENSSL: &str = r#"[ "$1 $2 $3" = "passwd -6 -stdin" ] || exit 2
IFS= read -r pw
echo "\$6\$stubsalt\$hashed-${#pw}"
"#;

const CARGO: &str = r#"echo "cargo-cwd $PWD" >> "$STUB_LOG"
[ -n "${FAKE_CARGO_NOBIN:-}" ] && exit 0
t="${CARGO_TARGET_DIR:-target}"
mkdir -p "$t/arm-unknown-linux-musleabihf/release"
printf 'BUILT-BY-CARGO\n' > "$t/arm-unknown-linux-musleabihf/release/tailvision"
chmod 755 "$t/arm-unknown-linux-musleabihf/release/tailvision"
"#;

const NOOP: &str = "exit 0\n";

const STUBS: &[(&str, &str)] = &[
    ("sudo", SUDO),
    ("curl", CURL),
    ("xz", XZ),
    ("losetup", LOSETUP),
    ("mount", MOUNT),
    ("umount", UMOUNT),
    ("openssl", OPENSSL),
    ("cargo", CARGO),
    ("parted", NOOP),
    ("truncate", NOOP),
    ("e2fsck", NOOP),
    ("resize2fs", NOOP),
    ("sync", NOOP),
];

const CMDLINE: &str = "console=serial0,115200 console=tty1 root=PARTUUID=1234-02 rootfstype=ext4 fsck.repair=yes rootwait cfg80211.ieee80211_regdom=US quiet\n";
const CONFIG_TXT: &str = "# fake config.txt\ndtparam=audio=on\n[all]\n";

const FSTAB: &str = "proc  /proc  proc  defaults  0  0\n\
PARTUUID=x-01  /boot/firmware  vfat  defaults  0  2\n\
PARTUUID=x-02  /  ext4  defaults,noatime  0  1\n";

fn bash() -> Option<PathBuf> {
    ["/bin/bash", "/usr/bin/bash"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
}

/// Writes `archive` (a gzip tar of `member` under `base`) without GNU-only tar
/// options: plain `tar cf` piped through gzip, as BusyBox tar has no -z.
fn make_tgz(archive: &Path, base: &Path, member: &str) {
    let tar = Command::new("tar")
        .arg("cf")
        .arg("-")
        .arg("-C")
        .arg(base)
        .arg(member)
        .output()
        .expect("tar");
    assert!(tar.status.success(), "tar cf failed");
    let mut gz = Command::new("gzip")
        .arg("-c")
        .stdin(Stdio::piped())
        .stdout(fs::File::create(archive).unwrap())
        .spawn()
        .expect("gzip");
    gz.stdin.take().unwrap().write_all(&tar.stdout).unwrap();
    assert!(gz.wait().unwrap().success(), "gzip failed");
}

/// True when the `tar` the script sees (PATH /usr/bin:/bin) can `xzf` a gzip
/// archive. deploy/build-image.sh runs `tar xzf`, which BusyBox tar built
/// without -z cannot do; then the script itself needs GNU tar.
fn script_tar_reads_gzip() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("tv-pi-image-tarprobe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src/m")).unwrap();
        fs::write(dir.join("src/m/f"), "x").unwrap();
        make_tgz(&dir.join("a.tgz"), &dir.join("src"), "m");
        fs::create_dir_all(dir.join("out")).unwrap();
        let ok = Command::new("tar")
            .env("PATH", "/usr/bin:/bin")
            .args(["xzf"])
            .arg(dir.join("a.tgz"))
            .arg("-C")
            .arg(dir.join("out"))
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            && dir.join("out/m/f").exists();
        let _ = fs::remove_dir_all(&dir);
        ok
    })
}

macro_rules! need_bash {
    () => {
        match bash() {
            Some(b) if script_tar_reads_gzip() => b,
            Some(_) => {
                eprintln!("tar -z missing: skipped (deploy/build-image.sh runs tar xzf)");
                return;
            }
            None => {
                eprintln!("note: bash not found; skipping deploy/build-image.sh test");
                return;
            }
        }
    };
}

fn write_exec(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Rig {
    bash: PathBuf,
    dir: PathBuf,
    repo: PathBuf,
    out: PathBuf,
    env: Vec<(String, String)>,
    _guard: TempDir,
}

/// Owns the rig directory from the moment it exists. It is removed on drop,
/// except that a finished rig (`keep_on_panic`) leaves it behind when its test
/// panics, so a failure can be inspected. A panic during setup always cleans up.
struct TempDir {
    path: PathBuf,
    keep_on_panic: bool,
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if !(self.keep_on_panic && std::thread::panicking()) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

struct Run {
    out: Output,
    log: String,
}

impl Run {
    fn ok(&self) -> bool {
        self.out.status.success()
    }
    fn stdout(&self) -> String {
        String::from_utf8_lossy(&self.out.stdout).into_owned()
    }
    fn stderr(&self) -> String {
        String::from_utf8_lossy(&self.out.stderr).into_owned()
    }
    fn calls(&self, prog: &str) -> Vec<&str> {
        self.log
            .lines()
            .filter(|l| l.split(' ').next() == Some(prog))
            .collect()
    }
    fn expect_ok(&self) {
        assert!(
            self.ok(),
            "build-image.sh failed: {:?}\nstdout:\n{}\nstderr:\n{}\nlog:\n{}",
            self.out.status,
            self.stdout(),
            self.stderr(),
            self.log
        );
    }
}

impl Rig {
    fn new(bash: PathBuf, name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("tv-pi-image-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut guard = TempDir {
            path: dir.clone(),
            keep_on_panic: false,
        };
        let repo = dir.join("repo");
        let stub = dir.join("stub");
        let fake = dir.join("fake");
        let out = dir.join("out");
        for d in [&repo.join("deploy"), &stub, &fake, &out, &dir.join("tmp")] {
            fs::create_dir_all(d).unwrap();
        }
        fs::create_dir_all(dir.join("home/.ssh")).unwrap();
        for f in DEPLOY_FILES {
            fs::copy(
                repo_dir().join("deploy").join(f),
                repo.join("deploy").join(f),
            )
            .unwrap();
        }
        let shebang = format!("#!{}\n", bash.display());
        for (n, body) in STUBS {
            write_exec(&stub.join(n), &format!("{shebang}{PRELUDE}{body}"));
        }

        // The "download": a base image whose .xz is the image itself (xz is cat).
        fs::write(fake.join("base.img.xz"), "FAKE-RASPIOS-IMAGE\n").unwrap();
        let p1 = fake.join("p1");
        fs::create_dir_all(&p1).unwrap();
        fs::write(p1.join("cmdline.txt"), CMDLINE).unwrap();
        fs::write(p1.join("config.txt"), CONFIG_TXT).unwrap();
        let p2 = fake.join("p2");
        for d in [
            "usr/local/bin",
            "usr/sbin",
            "usr/bin",
            "etc/systemd/system",
            "etc/default",
            "etc/modules-load.d",
            "etc/modprobe.d",
        ] {
            fs::create_dir_all(p2.join(d)).unwrap();
        }
        fs::write(p2.join("etc/fstab"), FSTAB).unwrap();
        let ts = dir.join("ts").join(format!("tailscale_{TS_VERSION}_arm"));
        fs::create_dir_all(ts.join("systemd")).unwrap();
        write_exec(&ts.join("tailscaled"), "FAKE-TAILSCALED\n");
        write_exec(&ts.join("tailscale"), "FAKE-TAILSCALE\n");
        fs::write(ts.join("systemd/tailscaled.service"), "[Unit]\n").unwrap();
        fs::write(ts.join("systemd/tailscaled.defaults"), "PORT=41641\n").unwrap();
        make_tgz(
            &fake.join("tailscale.tgz"),
            &dir.join("ts"),
            &format!("tailscale_{TS_VERSION}_arm"),
        );

        let target = dir.join("target");
        let bin = target.join(ARM_BIN);
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        write_exec(&bin, "FAKE-TAILVISION-ARM\n");

        let env = vec![
            ("PATH".into(), format!("{}:/usr/bin:/bin", stub.display())),
            ("HOME".into(), dir.join("home").display().to_string()),
            ("TMPDIR".into(), dir.join("tmp").display().to_string()),
            ("STUB_LOG".into(), dir.join("log").display().to_string()),
            ("STUB_DIR".into(), stub.display().to_string()),
            ("FAKE_DIR".into(), fake.display().to_string()),
            ("OUT_DIR".into(), out.display().to_string()),
            ("CARGO_TARGET_DIR".into(), target.display().to_string()),
            ("TAILSCALE_VERSION".into(), TS_VERSION.into()),
        ];
        guard.keep_on_panic = true;
        Rig {
            bash,
            dir,
            repo,
            out,
            env,
            _guard: guard,
        }
    }

    fn set(&mut self, k: &str, v: &str) {
        self.unset(k);
        self.env.push((k.into(), v.into()));
    }

    fn unset(&mut self, k: &str) {
        self.env.retain(|(a, _)| a != k);
    }

    /// Writes an image.env and points IMAGE_ENV at it.
    fn image_env(&mut self, text: &str) {
        let p = self.dir.join("image.env");
        fs::write(&p, text).unwrap();
        self.set("IMAGE_ENV", &p.display().to_string());
    }

    fn run(&self) -> Run {
        let _ = fs::remove_file(self.dir.join("log"));
        let _ = fs::remove_dir_all(&self.out);
        fs::create_dir_all(&self.out).unwrap();
        // umask 022 like a stock login shell, so a 0600 image is the script's doing.
        let out = Command::new(&self.bash)
            .arg("-c")
            .arg("umask 022; exec \"$0\" \"$@\"")
            .arg(&self.bash)
            .arg(self.repo.join("deploy/build-image.sh"))
            .current_dir(&self.dir)
            .env_clear()
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let log = fs::read_to_string(self.dir.join("log")).unwrap_or_default();
        Run { out, log }
    }

    fn build(&self) -> PathBuf {
        self.repo.join("build")
    }
    fn boot(&self, f: &str) -> PathBuf {
        self.out.join("p1").join(f)
    }
    fn rootfs(&self, f: &str) -> PathBuf {
        self.out.join("p2").join(f)
    }
    fn read_boot(&self, f: &str) -> String {
        fs::read_to_string(self.boot(f)).unwrap_or_else(|e| panic!("boot/{f}: {e}"))
    }
    fn read_root(&self, f: &str) -> String {
        fs::read_to_string(self.rootfs(f)).unwrap_or_else(|e| panic!("root/{f}: {e}"))
    }

    fn images(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(self.build())
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n.ends_with(".img") && !n.contains("raspios"))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    /// The mount points the script made in TMPDIR are gone again.
    fn assert_no_mount_dirs(&self) {
        let left: Vec<_> = fs::read_dir(self.dir.join("tmp"))
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        assert!(left.is_empty(), "left in TMPDIR: {left:?}");
        let recs: Vec<_> = fs::read_dir(self.dir.join("stub"))
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("mnt"))
            .collect();
        assert!(recs.is_empty(), "still mounted: {recs:?}");
    }
}

#[test]
fn default_image_without_image_env() {
    let bash = need_bash!();
    let rig = Rig::new(bash, "default");
    // No deploy/image.env and no IMAGE_ENV; bash sets its own HOSTNAME (the
    // build machine's name), which must not leak into the image.
    let r = rig.run();
    r.expect_ok();
    assert_eq!(rig.images(), ["tailvision.img"]);
    assert_eq!(
        fs::read_to_string(rig.build().join("tailvision.img")).unwrap(),
        "FAKE-RASPIOS-IMAGE\n"
    );

    // Downloads: image, its checksum and Tailscale, nothing else.
    let curls = r.calls("curl");
    assert_eq!(curls.len(), 3, "{curls:?}");
    assert!(
        curls[0].contains("https://downloads.raspberrypi.com/") && curls[0].ends_with(".img.xz")
    );
    assert!(curls[1].ends_with(".img.xz.sha256"));
    assert!(curls[2].ends_with(&format!("/stable/tailscale_{TS_VERSION}_arm.tgz")));
    // cargo runs even though a binary was already there (it is incremental).
    assert_eq!(
        r.calls("cargo"),
        ["cargo build --release --target arm-unknown-linux-musleabihf"]
    );

    // Image steps, in order, on the right partitions.
    let steps: Vec<&str> = r
        .log
        .lines()
        .filter(|l| {
            let p = l.split(' ').next().unwrap();
            [
                "parted",
                "truncate",
                "losetup",
                "e2fsck",
                "resize2fs",
                "mount",
                "umount",
            ]
            .contains(&p)
        })
        .collect();
    // The image is built under a temporary name and moved to its place at the
    // end, so a failed run leaves a previous good image alone.
    assert_eq!(
        steps[0],
        "truncate -s +256M ".to_string()
            + &rig
                .build()
                .join("tailvision.img.part")
                .display()
                .to_string()
    );
    assert!(steps[1].starts_with("parted -s ") && steps[1].ends_with(" resizepart 2 100%"));
    assert!(steps[2].starts_with("losetup -Pf --show "));
    assert_eq!(steps[3], "e2fsck -fp /dev/loop7p2");
    assert_eq!(steps[4], "resize2fs /dev/loop7p2");
    assert!(steps[5].starts_with("mount /dev/loop7p1 "));
    assert!(steps[6].starts_with("mount /dev/loop7p2 "));
    assert_eq!(
        steps[7..9]
            .iter()
            .filter(|s| s.starts_with("umount "))
            .count(),
        2
    );
    assert_eq!(steps[9], "losetup -d /dev/loop7");
    assert_eq!(steps.len(), 10, "{steps:?}");
    rig.assert_no_mount_dirs();
    // Everything privileged went through sudo.
    for prog in ["losetup", "e2fsck", "resize2fs", "mount", "umount"] {
        for call in r.calls(prog) {
            assert!(
                r.log.contains(&format!("sudo {call}")),
                "{call} without sudo"
            );
        }
    }

    // cloud-init.
    let ud = rig.read_boot("user-data");
    assert!(ud.starts_with("#cloud-config\n"), "{ud}");
    assert!(ud.contains("\nhostname: tailvision\n"), "{ud}");
    assert!(ud.contains("\ntimezone: Asia/Tokyo\n"));
    assert!(ud.contains("  - name: pi\n"));
    assert!(ud.contains("    lock_passwd: true\n"));
    assert!(!ud.contains("passwd: \""));
    assert!(!ud.contains("ssh_authorized_keys"));
    assert!(!ud.contains("enable_ssh"), "{ud}");
    assert!(ud.contains("raspi-config nonint do_wifi_country JP"));
    let nc = rig.read_boot("network-config");
    assert!(nc.contains("    eth0:\n      dhcp4: true\n"), "{nc}");
    assert!(!nc.contains("wifis"), "no Wi-Fi was given: {nc}");

    // Boot partition markers and settings.
    assert_eq!(rig.read_boot("wifi-country"), "JP\n");
    let cmdline = rig.read_boot("cmdline.txt");
    assert_eq!(cmdline.lines().count(), 1, "{cmdline:?}");
    assert_eq!(
        cmdline.matches("cfg80211.ieee80211_regdom=").count(),
        1,
        "{cmdline}"
    );
    assert!(
        cmdline
            .trim_end()
            .ends_with(" quiet modprobe.blacklist=dwc2 cfg80211.ieee80211_regdom=JP"),
        "{cmdline}"
    );
    let config = rig.read_boot("config.txt");
    assert!(config.starts_with(CONFIG_TXT));
    assert!(
        config.ends_with("[all]\ndtoverlay=dwc2,dr_mode=peripheral\n"),
        "{config}"
    );
    for absent in [
        "ssh",
        "usb-ethernet",
        "usb-console",
        "tailscale-authkey",
        "hotspot-password",
    ] {
        assert!(!rig.boot(absent).exists(), "boot/{absent} should not exist");
    }

    // Root filesystem.
    assert_eq!(
        rig.read_root("usr/local/bin/tailvision"),
        "BUILT-BY-CARGO\n"
    );
    let mode = fs::metadata(rig.rootfs("usr/local/bin/tailvision"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
    for (dest, src) in [
        (
            "etc/systemd/system/tailvision.service",
            "tailvision.service",
        ),
        (
            "etc/systemd/system/tailscale-firstboot.service",
            "tailscale-firstboot.service",
        ),
        (
            "etc/modules-load.d/tailvision-gadget.conf",
            "modules-gadget.conf",
        ),
        (
            "etc/modprobe.d/tailvision-gadget.conf",
            "modprobe-gadget.conf",
        ),
        (
            "etc/systemd/journald.conf.d/tailvision.conf",
            "journald-persistent.conf",
        ),
        (
            "etc/NetworkManager/dnsmasq-shared.d/tailvision.conf",
            "dnsmasq-hotspot.conf",
        ),
    ] {
        let want = fs::read_to_string(repo_dir().join("deploy").join(src)).unwrap();
        assert_eq!(rig.read_root(dest), want, "{dest}");
        let mode = fs::metadata(rig.rootfs(dest)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644, "{dest}");
    }
    assert_eq!(rig.read_root("usr/sbin/tailscaled"), "FAKE-TAILSCALED\n");
    assert_eq!(rig.read_root("usr/bin/tailscale"), "FAKE-TAILSCALE\n");
    assert_eq!(
        rig.read_root("etc/systemd/system/tailscaled.service"),
        "[Unit]\n"
    );
    assert_eq!(rig.read_root("etc/default/tailscaled"), "PORT=41641\n");
    for unit in [
        "tailvision.service",
        "tailscaled.service",
        "tailscale-firstboot.service",
    ] {
        let link = rig.rootfs(&format!(
            "etc/systemd/system/multi-user.target.wants/{unit}"
        ));
        assert_eq!(
            fs::read_link(&link).unwrap(),
            PathBuf::from(format!("/etc/systemd/system/{unit}"))
        );
    }

    // The default name becomes tailvision-xxxx on the unit itself.
    let so = r.stdout();
    assert!(so.contains(&format!(
        "image ready: {}",
        rig.build().join("tailvision.img").display()
    )));
    // Without Wi-Fi the unit is set up over its USB cable.
    assert!(
        so.contains("plug tailvision-xxxx into a PC with a USB data cable and open https://signal-slot.github.io/tailvision/"),
        "{so}"
    );
    assert!(!so.contains("-setup\""), "{so}");

    // A second run uses what is in build/: no downloads.
    let r = rig.run();
    r.expect_ok();
    assert!(r.calls("curl").is_empty(), "{}", r.log);
    assert!(r.calls("xz").is_empty(), "{}", r.log);
    assert_eq!(rig.images(), ["tailvision.img"]);
}

#[test]
fn per_unit_values_from_image_env() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "unit");
    fs::write(
        rig.dir.join("home/.ssh/keys.pub"),
        "ssh-ed25519 AAAAone alice@desk\n\n# laptop\nssh-ed25519 AAAAtwo alice@laptop\n",
    )
    .unwrap();
    rig.image_env(concat!(
        "HOSTNAME=tv-03\n",
        "USERNAME=alice\n",
        "PASSWORD='s3cret pw'\n",
        "SSH_PUBKEY_FILE=~/.ssh/keys.pub\n",
        "WIFI_SSID='Cafe \"5G\" \\ net'\n",
        "WIFI_PSK='pa\"ss\\word!'\n",
        "WIFI_COUNTRY=de\n",
        "TIMEZONE=Europe/Berlin\n",
        "TAILSCALE_AUTHKEY=tskey-auth-abc\n",
        "HOTSPOT_PASSWORD=label-pass-03\n",
        "USB_ETHERNET=1\n",
        "USB_CONSOLE=1\n",
    ));
    let r = rig.run();
    r.expect_ok();
    assert_eq!(rig.images(), ["tv-03.img"]);

    let ud = rig.read_boot("user-data");
    assert!(ud.contains("\nhostname: tv-03\n"), "{ud}");
    assert!(ud.contains("\ntimezone: Europe/Berlin\n"));
    assert!(ud.contains("  - name: alice\n"));
    assert!(
        ud.contains("    lock_passwd: false\n    passwd: \"$6$stubsalt$hashed-9\"\n"),
        "{ud}"
    );
    assert!(!ud.contains("s3cret"), "plain password in user-data");
    assert!(
        ud.contains(concat!(
            "    ssh_authorized_keys:\n",
            "      - \"ssh-ed25519 AAAAone alice@desk\"\n",
            "      - \"ssh-ed25519 AAAAtwo alice@laptop\"\n",
        )),
        "{ud}"
    );
    assert!(!ud.contains("enable_ssh"), "{ud}");
    assert!(ud.contains("do_wifi_country DE"));
    // The password goes to openssl on stdin, not on its command line.
    assert_eq!(r.calls("openssl"), ["openssl passwd -6 -stdin"]);

    let nc = rig.read_boot("network-config");
    assert!(
        nc.ends_with(concat!(
            "  wifis:\n",
            "    renderer: NetworkManager\n",
            "    wlan0:\n",
            "      dhcp4: true\n",
            "      regulatory-domain: \"DE\"\n",
            "      access-points:\n",
            "        \"Cafe \\\"5G\\\" \\\\ net\":\n",
            "          password: \"pa\\\"ss\\\\word!\"\n",
            "      optional: true\n",
        )),
        "{nc}"
    );

    assert_eq!(rig.read_boot("wifi-country"), "DE\n");
    let cmdline = rig.read_boot("cmdline.txt");
    assert_eq!(
        cmdline.matches("cfg80211.ieee80211_regdom=").count(),
        1,
        "{cmdline}"
    );
    assert!(cmdline.contains(" cfg80211.ieee80211_regdom=DE"));
    assert!(!cmdline.contains("regdom=US"));
    assert_eq!(rig.read_boot("tailscale-authkey"), "tskey-auth-abc\n");
    assert_eq!(rig.read_boot("hotspot-password"), "label-pass-03\n");
    for marker in ["ssh", "usb-ethernet", "usb-console"] {
        assert!(rig.boot(marker).exists(), "boot/{marker} missing");
    }
    // Secrets never show up on a command line (they would in `ps`).
    for secret in ["s3cret", "tskey-auth-abc", "label-pass-03", "word!"] {
        assert!(
            !r.log.contains(secret),
            "{secret} in a command line:\n{}",
            r.log
        );
    }
    let so = r.stdout();
    assert!(!so.contains("xxxx"), "a chosen name stays: {so}");
    rig.assert_no_mount_dirs();
}

#[test]
fn hostname_ignores_the_callers_hostname() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "envhost");
    // A container exports HOSTNAME=<container id>: never the image's name.
    rig.set("HOSTNAME", "3f2a9c1d7b4e");
    let r = rig.run();
    r.expect_ok();
    assert_eq!(rig.images(), ["tailvision.img"]);
    assert!(
        rig.read_boot("user-data")
            .contains("\nhostname: tailvision\n")
    );

    // Also with an image.env that does not name a host.
    fs::remove_file(rig.build().join("tailvision.img")).unwrap();
    rig.image_env("WIFI_COUNTRY=JP\n");
    rig.run().expect_ok();
    assert_eq!(rig.images(), ["tailvision.img"]);

    // image.env's HOSTNAME (the old name) and TV_HOSTNAME both work; the new one wins.
    fs::remove_file(rig.build().join("tailvision.img")).unwrap();
    rig.image_env("HOSTNAME=tv-08\n");
    rig.run().expect_ok();
    assert_eq!(rig.images(), ["tv-08.img"]);
    fs::remove_file(rig.build().join("tv-08.img")).unwrap();
    rig.image_env("HOSTNAME=tv-08\nTV_HOSTNAME=tv-09\n");
    rig.run().expect_ok();
    assert_eq!(rig.images(), ["tv-09.img"]);

    // An empty value in image.env means the default, not the build machine.
    fs::remove_file(rig.build().join("tv-09.img")).unwrap();
    rig.image_env("HOSTNAME=\n");
    rig.run().expect_ok();
    assert_eq!(rig.images(), ["tailvision.img"]);
}

#[test]
fn explicit_hostname_overrides_image_env() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "cli-host");
    // Like the example file, which sets a name; the command line still wins.
    rig.set("HOSTNAME", "3f2a9c1d7b4e");
    rig.set("TV_HOSTNAME", "tv-03");
    rig.image_env("HOSTNAME=tailvision\nTV_HOSTNAME=tailvision\n");
    rig.run().expect_ok();
    assert_eq!(rig.images(), ["tv-03.img"]);
    assert!(rig.read_boot("user-data").contains("\nhostname: tv-03\n"));
}

#[test]
fn a_bad_hostname_is_rejected() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "badhost");
    // netmgr::set_hostname's rule: letters, digits, '-', 1-63, no edge '-'.
    let long = "a".repeat(64);
    for bad in ["-tv", "tv-", "tv_03", "tv 03", "tv.local", "../tv", &long] {
        rig.set("TV_HOSTNAME", bad);
        let r = rig.run();
        assert!(!r.ok(), "{bad:?} was accepted");
        assert!(r.stderr().contains("HOSTNAME"), "{bad:?}: {}", r.stderr());
        assert!(r.log.is_empty(), "{bad:?}: ran {}", r.log);
        assert!(!rig.build().exists(), "{bad:?}: made build/");
    }
    for good in ["a", "Tv-03", &"a".repeat(63)] {
        rig.set("TV_HOSTNAME", good);
        rig.run().expect_ok();
        fs::remove_file(rig.build().join(format!("{good}.img"))).unwrap();
    }
}

#[test]
fn wifi_psk_length_is_checked() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "psk");
    rig.set("WIFI_SSID", "home");
    let bad64 = format!("{}g", "a".repeat(63));
    for bad in [
        "1234567".to_string(),
        "a".repeat(65),
        bad64,
        "pass\u{e9}word1".to_string(),
    ] {
        rig.set("WIFI_PSK", &bad);
        let r = rig.run();
        assert!(!r.ok(), "{bad:?} was accepted");
        assert!(r.stderr().contains("WIFI_PSK"), "{bad:?}: {}", r.stderr());
        assert!(r.log.is_empty(), "{bad:?}: ran {}", r.log);
        assert!(!rig.build().exists(), "{bad:?}: made build/");
    }
    let hex64 = "0123456789abcdefABCDEF".repeat(3)[..64].to_string();
    for good in [
        "12345678".to_string(),
        "a b".repeat(21),
        "a".repeat(63),
        hex64,
    ] {
        rig.set("WIFI_PSK", &good);
        rig.run().expect_ok();
        fs::remove_file(rig.build().join("tailvision.img")).unwrap();
    }
    rig.set("WIFI_PSK", "");
    rig.run().expect_ok();
}

#[test]
fn commented_out_gadget_overlay_does_not_suppress_the_real_one() {
    let bash = need_bash!();
    let rig = Rig::new(bash, "gadget-comment");
    let base = "dtparam=audio=on\n#dtoverlay=dwc2,dr_mode=peripheral\n";
    fs::write(rig.dir.join("fake/p1/config.txt"), base).unwrap();
    rig.run().expect_ok();
    let config = rig.read_boot("config.txt");
    assert!(config.starts_with(base), "{config}");
    assert!(
        config.ends_with("[all]\ndtoverlay=dwc2,dr_mode=peripheral\n"),
        "{config}"
    );

    // An active line already there is left alone.
    let active = "[all]\ndtoverlay=dwc2,dr_mode=peripheral\n";
    fs::write(rig.dir.join("fake/p1/config.txt"), active).unwrap();
    rig.run().expect_ok();
    assert_eq!(rig.read_boot("config.txt"), active);
}

#[test]
fn wifi_ssid_and_psk_with_quotes_and_backslashes_parse_back() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "yaml");
    let ssid = r#"a"b\c\"d'e"#;
    let psk = r#"p"w\\"\x'y"#;
    rig.set("WIFI_SSID", ssid);
    rig.set("WIFI_PSK", psk);
    rig.run().expect_ok();
    let nc = rig.read_boot("network-config");
    let have_yaml = Command::new("python3")
        .args(["-I", "-c", "import yaml"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if have_yaml {
        let script = "import sys, yaml\n\
            d = yaml.safe_load(sys.stdin.read())\n\
            ap = d['network']['wifis']['wlan0']['access-points']\n\
            (k, v), = ap.items()\n\
            sys.stdout.write(k + '\\n' + v['password'])\n";
        let mut child = Command::new("python3")
            .args(["-I", "-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), nc.as_bytes()).unwrap();
        let o = child.wait_with_output().unwrap();
        assert!(o.status.success(), "{nc}");
        assert_eq!(
            String::from_utf8_lossy(&o.stdout),
            format!("{ssid}\n{psk}"),
            "{nc}"
        );
    } else {
        eprintln!("note: python3 yaml missing; checking the exact text");
        assert!(nc.contains(r#"        "a\"b\\c\\\"d'e":"#), "{nc}");
        assert!(nc.contains(r#"password: "p\"w\\\\\"\\x'y""#), "{nc}");
    }
}

#[test]
fn the_example_image_env_builds() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "example");
    let example = rig.repo.join("deploy/image.env.example");
    rig.set("IMAGE_ENV", &example.display().to_string());
    rig.run().expect_ok();
    assert_eq!(rig.images(), ["tailvision.img"]);
    let ud = rig.read_boot("user-data");
    assert!(ud.contains("  - name: pi\n") && ud.contains("timezone: Asia/Tokyo"));
    for absent in [
        "ssh",
        "usb-ethernet",
        "usb-console",
        "tailscale-authkey",
        "hotspot-password",
    ] {
        assert!(!rig.boot(absent).exists(), "boot/{absent} should not exist");
    }
}

#[test]
fn binary_under_cargo_target_dir() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "cargo");
    // Relative CARGO_TARGET_DIR is relative to the repository root (where
    // the script runs cargo), not to the caller's directory.
    rig.set("CARGO_TARGET_DIR", "rel-target");
    let r = rig.run();
    r.expect_ok();
    assert_eq!(
        r.calls("cargo"),
        ["cargo build --release --target arm-unknown-linux-musleabihf"]
    );
    assert!(
        r.log
            .contains(&format!("cargo-cwd {}\n", rig.repo.display())),
        "{}",
        r.log
    );
    assert!(rig.repo.join("rel-target").join(ARM_BIN).exists());
    assert_eq!(
        rig.read_root("usr/local/bin/tailvision"),
        "BUILT-BY-CARGO\n"
    );

    // Already built there: cargo still runs.
    let r = rig.run();
    r.expect_ok();
    assert_eq!(r.calls("cargo").len(), 1);

    // A cargo that leaves no binary stops the build before the image.
    fs::remove_dir_all(rig.repo.join("rel-target")).unwrap();
    fs::remove_file(rig.build().join("tailvision.img")).unwrap();
    rig.set("FAKE_CARGO_NOBIN", "1");
    let r = rig.run();
    assert!(!r.ok());
    assert!(
        r.stderr().contains("cargo did not produce"),
        "{}",
        r.stderr()
    );
    assert!(rig.images().is_empty());
    assert!(r.calls("losetup").is_empty());
}

#[test]
fn build_dir_relocates_the_image_and_downloads() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "build-dir");
    rig.set("TV_HOSTNAME", "tv-x");

    // Absolute BUILD_DIR: the image and the downloads go there; the
    // repository's build/ is not even created.
    let other = rig.dir.join("other");
    rig.set("BUILD_DIR", &other.display().to_string());
    let r = rig.run();
    r.expect_ok();
    assert_eq!(
        fs::read_to_string(other.join("tv-x.img")).unwrap(),
        "FAKE-RASPIOS-IMAGE\n"
    );
    assert!(
        other
            .join(format!("tailscale_{TS_VERSION}_arm/tailscaled"))
            .is_file(),
        "the Tailscale download did not go to BUILD_DIR"
    );
    assert!(
        other
            .join("2026-10-06-raspios-trixie-armhf-lite.img.xz")
            .is_file(),
        "the base image download did not go to BUILD_DIR"
    );
    assert!(
        !rig.build().exists(),
        "the image landed in {}",
        rig.build().display()
    );
    assert!(
        r.stdout().contains(&format!(
            "image ready: {}",
            other.join("tv-x.img").display()
        )),
        "{}",
        r.stdout()
    );

    // A second run finds its inputs in BUILD_DIR: no downloads again.
    let r = rig.run();
    r.expect_ok();
    assert!(r.calls("curl").is_empty(), "{}", r.log);
    assert!(r.calls("xz").is_empty(), "{}", r.log);

    // Relative BUILD_DIR: relative to the repository root, like a relative
    // CARGO_TARGET_DIR, not to the caller's directory.
    rig.set("BUILD_DIR", "rel-build");
    rig.run().expect_ok();
    assert!(rig.repo.join("rel-build/tv-x.img").is_file());
    assert!(
        !rig.dir.join("rel-build").exists(),
        "relative BUILD_DIR resolved against the caller's directory"
    );
}

#[test]
fn invalid_or_missing_values_fail_without_a_terminal() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "invalid");
    for (env, needle) in [
        ("HOSTNAME='tv 03'\n", "HOSTNAME"),
        ("HOSTNAME=-tv\n", "HOSTNAME"),
        ("HOSTNAME=tv_03\n", "HOSTNAME"),
        ("HOSTNAME=../tv\n", "HOSTNAME"),
        ("USERNAME=Alice\n", "USERNAME"),
        ("WIFI_COUNTRY=JPN\n", "WIFI_COUNTRY"),
        ("WIFI_COUNTRY='J/'\n", "WIFI_COUNTRY"),
        ("TIMEZONE='Asia/Tokyo extra'\n", "TIMEZONE"),
        ("HOTSPOT_PASSWORD=short\n", "HOTSPOT_PASSWORD"),
        (
            "HOTSPOT_PASSWORD=0123456789012345678901234567890123456789012345678901234567890123\n",
            "HOTSPOT_PASSWORD",
        ),
        ("SSH_PUBKEY_FILE=~/.ssh/missing.pub\n", "SSH_PUBKEY_FILE"),
    ] {
        rig.image_env(env);
        let r = rig.run();
        assert!(!r.ok(), "{env:?} was accepted");
        assert!(r.stderr().contains(needle), "{env:?}: {}", r.stderr());
        assert!(r.log.is_empty(), "{env:?}: ran {}", r.log);
        assert!(!rig.build().exists(), "{env:?}: made build/");
    }

    // A key file without a key.
    fs::write(rig.dir.join("home/.ssh/empty.pub"), "# nothing\n\n").unwrap();
    rig.image_env("SSH_PUBKEY_FILE=$HOME/.ssh/empty.pub\n");
    let r = rig.run();
    assert!(!r.ok());
    assert!(r.stderr().contains("holds no key"), "{}", r.stderr());

    // An IMAGE_ENV that names a missing file is an error, not the defaults.
    rig.set("IMAGE_ENV", &rig.dir.join("nope.env").display().to_string());
    let r = rig.run();
    assert!(!r.ok());
    assert!(r.stderr().contains("IMAGE_ENV"), "{}", r.stderr());
    assert!(r.log.is_empty());
}

#[test]
fn a_failed_build_leaves_nothing_behind() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "fail");

    // Only the half-built <name>.img.part may be removed, and it is: nothing
    // ending in .part survives a failed run, and no final image is made.
    let left = |rig: &Rig| -> Vec<String> {
        fs::read_dir(rig.build())
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| {
                        n.ends_with(".part") || (n.ends_with(".img") && !n.contains("raspios"))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };

    // After the loop device and the mounts exist.
    rig.set("FAKE_FAIL", "e2fsck");
    let r = rig.run();
    assert!(!r.ok());
    assert!(
        r.stderr().contains("build failed, removing the half-built"),
        "{}",
        r.stderr()
    );
    assert!(rig.images().is_empty(), "{:?}", rig.images());
    assert!(left(&rig).is_empty(), "{:?}", left(&rig));
    assert_eq!(r.calls("losetup").last(), Some(&"losetup -d /dev/loop7"));
    rig.assert_no_mount_dirs();

    // Once mounted.
    rig.set("FAKE_FAIL", "resize2fs");
    let r = rig.run();
    assert!(!r.ok());
    assert!(rig.images().is_empty());
    assert!(left(&rig).is_empty(), "{:?}", left(&rig));
    assert_eq!(r.calls("losetup").last(), Some(&"losetup -d /dev/loop7"));
    rig.assert_no_mount_dirs();

    // Before there is a loop device: the copied image must still go.
    for step in ["truncate", "parted", "losetup"] {
        rig.set("FAKE_FAIL", step);
        let r = rig.run();
        assert!(!r.ok(), "{step}");
        assert!(rig.images().is_empty(), "{step}: {:?}", rig.images());
        assert!(left(&rig).is_empty(), "{step}: {:?}", left(&rig));
        assert!(!r.log.contains("losetup -d"), "{step}: {}", r.log);
        assert!(r.calls("mount").is_empty());
        rig.assert_no_mount_dirs();
    }
}

#[test]
fn a_failed_rebuild_keeps_the_previous_image() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "keep-previous");
    rig.set("TV_HOSTNAME", "tv-x");
    rig.run().expect_ok();
    let img = rig.build().join("tv-x.img");
    let first = fs::read_to_string(&img).unwrap();
    assert_eq!(first, "FAKE-RASPIOS-IMAGE\n");

    // A rebuild that fails half-way leaves the previous good image in place,
    // and no half-built file beside it.
    rig.set("FAKE_FAIL", "resize2fs");
    let r = rig.run();
    assert!(!r.ok());
    assert!(
        r.stderr().contains("build failed, removing the half-built"),
        "{}",
        r.stderr()
    );
    assert!(
        r.stderr().contains("tv-x.img.part"),
        "the message must name the half-built .part file: {}",
        r.stderr()
    );
    assert_eq!(
        fs::read_to_string(&img).unwrap(),
        first,
        "the failed rebuild touched the previous image"
    );
    assert_eq!(rig.images(), ["tv-x.img"]);
    assert!(!rig.build().join("tv-x.img.part").exists());
    rig.assert_no_mount_dirs();

    // The image is not held hostage: the next run rebuilds over it.
    rig.unset("FAKE_FAIL");
    rig.run().expect_ok();
    assert_eq!(rig.images(), ["tv-x.img"]);
    assert_eq!(fs::read_to_string(&img).unwrap(), first);
}

#[test]
fn a_bad_download_is_not_kept() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "download");
    let kept = |rig: &Rig| -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(rig.build())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("raspios"))
            .collect();
        v.sort();
        v
    };

    // Interrupted download.
    rig.set("FAKE_CURL_CUT", "1");
    let r = rig.run();
    assert!(!r.ok());
    assert!(
        kept(&rig)
            .iter()
            .all(|n| !n.ends_with(".img.xz") && !n.ends_with(".img")),
        "{:?}",
        kept(&rig)
    );
    rig.unset("FAKE_CURL_CUT");

    // Checksum mismatch.
    rig.set("FAKE_SHA_BAD", "1");
    let r = rig.run();
    assert!(!r.ok());
    assert!(r.stderr().contains("checksum mismatch"), "{}", r.stderr());
    assert!(
        kept(&rig)
            .iter()
            .all(|n| !n.ends_with(".img.xz") && !n.ends_with(".img")),
        "{:?}",
        kept(&rig)
    );
    assert!(r.calls("xz").is_empty());
    assert!(rig.images().is_empty());
    rig.unset("FAKE_SHA_BAD");

    // The next run downloads again and succeeds.
    let r = rig.run();
    r.expect_ok();
    assert_eq!(r.calls("curl").len(), 3, "{}", r.log);
    assert!(kept(&rig).iter().any(|n| n.ends_with(".img.xz")));
    assert!(kept(&rig).iter().any(|n| n.ends_with(".img")));
    assert!(!kept(&rig).iter().any(|n| n.ends_with(".part")));
}

/// The image's dnsmasq file lists the names tailvision itself writes there
/// on start (netmgr::write_local_dns), so the first boot behaves the same.
#[test]
fn dnsmasq_hotspot_conf_matches_the_probe_list() {
    let web = fs::read_to_string(repo_dir().join("src/web.rs")).unwrap();
    let marker = "CAPTIVE_PROBE_HOSTS: &[&str] = &[";
    let start = web.find(marker).expect("CAPTIVE_PROBE_HOSTS in src/web.rs") + marker.len();
    let list = &web[start..];
    let list = &list[..list.find("];").unwrap()];
    let probes: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
    assert!(!probes.is_empty());
    let mut want = vec!["tailvision".to_string(), "tailvision.local".to_string()];
    want.extend(probes.iter().map(|p| p.to_string()));
    let conf = fs::read_to_string(repo_dir().join("deploy/dnsmasq-hotspot.conf")).unwrap();
    let got: Vec<String> = conf
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            l.strip_prefix("interface-name=")
                .and_then(|r| r.strip_suffix(",wlan0"))
                .unwrap_or_else(|| panic!("unexpected line {l:?}"))
                .to_string()
        })
        .collect();
    assert_eq!(got, want);
}

/// dnsmasq from the Debian dnsmasq-base package, cached by the project's
/// tooling; the checks that need it print a note and pass without it.
fn dnsmasq() -> Option<PathBuf> {
    let deps = std::env::var_os("CONNECTED_DEPS_DIR")?;
    let p = Path::new(&deps).join("dnsmasq-deb/x/usr/sbin/dnsmasq");
    p.is_file().then_some(p)
}

fn dnsmasq_test(conf: &Path) -> String {
    let Some(bin) = dnsmasq() else {
        eprintln!("SKIP: dnsmasq not found in $CONNECTED_DEPS_DIR/dnsmasq-deb/x/usr/sbin");
        return String::new();
    };
    let out = Command::new(bin)
        .arg("--test")
        .arg(format!("--conf-file={}", conf.display()))
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "dnsmasq --test: {text}");
    assert!(text.contains("syntax check OK"), "{text}");
    text
}

/// F-A: the installed file names the image's own hostname, not "tailvision",
/// and dnsmasq accepts it.
#[test]
fn installed_dnsmasq_conf_follows_the_hostname() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash.clone(), "dnshost");
    rig.set("TV_HOSTNAME", "tv-03");
    let r = rig.run();
    r.expect_ok();
    let dest = "etc/NetworkManager/dnsmasq-shared.d/tailvision.conf";
    let conf = rig.read_root(dest);
    assert!(conf.contains("\ninterface-name=tv-03,wlan0\n"), "{conf}");
    assert!(
        conf.contains("\ninterface-name=tv-03.local,wlan0\n"),
        "{conf}"
    );
    assert!(!conf.contains("interface-name=tailvision"), "{conf}");
    assert!(conf.contains("interface-name=captive.apple.com,wlan0\n"));
    let mode = fs::metadata(rig.rootfs(dest)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o644);
    let out = dnsmasq_test(&rig.rootfs(dest));
    eprintln!("dnsmasq --test: {out}");

    // The default hostname leaves the file as it is in the repository.
    let rig = Rig::new(bash, "dnsdef");
    rig.run().expect_ok();
    assert_eq!(
        rig.read_root(dest),
        fs::read_to_string(repo_dir().join("deploy/dnsmasq-hotspot.conf")).unwrap()
    );
    dnsmasq_test(&rig.rootfs(dest));
}

/// The repository file itself passes dnsmasq --test.
#[test]
fn repository_dnsmasq_conf_passes_dnsmasq_test() {
    dnsmasq_test(&repo_dir().join("deploy/dnsmasq-hotspot.conf"));
}

/// F-B: the file carries no address or port of its own (the names resolve to
/// the hotspot interface's address), and that address and the web port are
/// the ones src/netmgr.rs configures and src/web.rs serves.
#[test]
fn dnsmasq_conf_agrees_with_the_hotspot_address_and_web_port() {
    let src = |f: &str| fs::read_to_string(repo_dir().join(f)).unwrap();
    let konst = |text: &str| -> String {
        let l = text
            .lines()
            .find(|l| l.contains("const HOTSPOT_ADDRESS: &str"))
            .expect("HOTSPOT_ADDRESS");
        l.split('"').nth(1).unwrap().to_string()
    };
    let (web, netmgr, main) = (src("src/web.rs"), src("src/netmgr.rs"), src("src/main.rs"));
    let addr = konst(&web);
    assert_eq!(addr, konst(&netmgr), "web.rs and netmgr.rs disagree");
    assert!(netmgr.contains("format!(\"{HOTSPOT_ADDRESS}/24\")"));
    // The setup page is served on port 80 on every address.
    let bind = main
        .lines()
        .find(|l| l.contains("default_value = \"[::]:"))
        .expect("--bind default");
    assert!(bind.contains("[::]:80\""), "{bind}");

    let conf = src("deploy/dnsmasq-hotspot.conf");
    for l in conf
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
    {
        assert!(l.starts_with("interface-name="), "{l}");
        assert!(l.ends_with(",wlan0"), "{l}");
        assert!(!l.contains(&addr) && !l.contains(':'), "{l}");
    }
    assert!(!conf.contains("address=") && !conf.contains("port="));
    // wlan0 is the hotspot interface the supervisor raises it on.
    assert!(main.contains("default_value = \"wlan0\""));
}

#[test]
fn the_image_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "image-mode");
    rig.set("TV_HOSTNAME", "tv-x");
    rig.set("TAILSCALE_AUTHKEY", "tskey-auth-secret");
    rig.run().expect_ok();
    let mode = fs::metadata(rig.build().join("tv-x.img"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0, "image mode is {mode:o}");
}

#[test]
fn boot_partition_is_mounted_root_only() {
    let bash = need_bash!();
    let rig = Rig::new(bash, "fstab-mask");
    rig.run().expect_ok();
    let fstab = rig.read_root("etc/fstab");
    let boot = fstab
        .lines()
        .find(|l| l.contains("/boot/firmware"))
        .unwrap();
    assert_eq!(
        boot.split_whitespace().collect::<Vec<_>>(),
        [
            "PARTUUID=x-01",
            "/boot/firmware",
            "vfat",
            "defaults,fmask=0077,dmask=0077",
            "0",
            "2"
        ],
        "{fstab}"
    );
    assert!(fstab.lines().any(|l| l == FSTAB.lines().nth(2).unwrap()));
    assert!(fstab.lines().any(|l| l == FSTAB.lines().next().unwrap()));

    // A second run over an already-masked fstab changes nothing.
    fs::write(rig.dir.join("fake/p2/etc/fstab"), &fstab).unwrap();
    rig.run().expect_ok();
    assert_eq!(rig.read_root("etc/fstab"), fstab);
}

/// The `groups:` element list of the rendered user-data.
fn user_groups(ud: &str) -> Vec<String> {
    let line = ud
        .lines()
        .find_map(|l| l.trim_start().strip_prefix("groups:"))
        .expect("no groups line");
    line.split(',').map(|g| g.trim().to_string()).collect()
}

#[test]
fn the_user_is_not_in_adm() {
    // /var/log/cloud-init.log holds the Wi-Fi PSK and is readable by adm.
    let bash = need_bash!();
    let mut rig = Rig::new(bash, "no-adm");
    rig.set("TV_HOSTNAME", "tv-x");
    rig.run().expect_ok();
    let groups = user_groups(&rig.read_boot("user-data"));
    assert!(!groups.iter().any(|g| g == "adm"), "{groups:?}");
    assert!(groups.iter().any(|g| g == "sudo"), "{groups:?}");
    assert!(groups.iter().any(|g| g == "dialout"), "{groups:?}");
}

#[test]
fn the_ssh_flag_file_follows_the_ssh_key() {
    // sshd is enabled by the boot partition's `ssh` flag file, not by
    // cloud-init (enable_ssh is not in upstream's schema).
    let bash = need_bash!();
    let mut with = Rig::new(bash.clone(), "ssh-key");
    with.set("TV_HOSTNAME", "tv-x");
    fs::write(
        with.dir.join("home/.ssh/keys.pub"),
        "ssh-ed25519 AAAAone a@b\n",
    )
    .unwrap();
    with.image_env("SSH_PUBKEY_FILE=~/.ssh/keys.pub\n");
    with.run().expect_ok();
    assert!(with.boot("ssh").exists());
    assert!(!with.read_boot("user-data").contains("enable_ssh"));

    let mut without = Rig::new(bash, "ssh-nokey");
    without.set("TV_HOSTNAME", "tv-x");
    without.run().expect_ok();
    assert!(!without.boot("ssh").exists());
    assert!(!without.read_boot("user-data").contains("enable_ssh"));
}

#[test]
fn user_data_passes_cloud_inits_schema() {
    let bash = need_bash!();
    let have = std::process::Command::new("cloud-init")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !have {
        eprintln!("skipped: cloud-init is not on PATH");
        return;
    }
    for key in [false, true] {
        let mut rig = Rig::new(bash.clone(), if key { "schema-key" } else { "schema" });
        rig.set("TV_HOSTNAME", "tv-x");
        if key {
            fs::write(
                rig.dir.join("home/.ssh/keys.pub"),
                "ssh-ed25519 AAAAone a@b\n",
            )
            .unwrap();
            rig.image_env("SSH_PUBKEY_FILE=~/.ssh/keys.pub\n");
        }
        rig.run().expect_ok();
        let ud = rig.boot("user-data");
        // `cloud-init schema -c FILE` checks the file against the installed
        // cloud-init's own schema; no extra flags are needed (checked with
        // cloud-init 26.1). Off a cloud instance it warns "datasource not
        // detected" on stderr, which does not change the exit status.
        let out = std::process::Command::new("cloud-init")
            .args(["schema", "-c"])
            .arg(&ud)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "schema (ssh key: {key}):\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// Builds with `base` as the base image's cmdline.txt and returns the result.
fn dwc2_cmdline(bash: &Path, name: &str, base: &str) -> String {
    let rig = Rig::new(bash.to_path_buf(), name);
    fs::write(rig.dir.join("fake/p1/cmdline.txt"), base).unwrap();
    rig.run().expect_ok();
    rig.read_boot("cmdline.txt")
}

#[test]
fn dwc2_is_blacklisted_once_on_the_kernel_command_line() {
    let bash = need_bash!();
    let c = dwc2_cmdline(&bash, "dwc2-add", CMDLINE);
    assert_eq!(c.lines().count(), 1, "{c:?}");
    assert_eq!(c.matches("modprobe.blacklist=").count(), 1, "{c}");
    assert_eq!(c.matches("modprobe.blacklist=dwc2").count(), 1, "{c}");
    for p in CMDLINE
        .split_whitespace()
        .filter(|p| !p.starts_with("cfg80211"))
    {
        assert!(c.split_whitespace().any(|w| w == p), "lost {p}: {c}");
    }
    // A second pass over its own output changes nothing.
    let again = dwc2_cmdline(&bash, "dwc2-twice", &c);
    assert_eq!(again.matches("modprobe.blacklist=").count(), 1, "{again}");
    assert_eq!(again.lines().count(), 1, "{again:?}");
    assert!(again.contains("modprobe.blacklist=dwc2"), "{again}");
}

#[test]
fn dwc2_joins_an_existing_modprobe_blacklist() {
    let bash = need_bash!();
    let base = CMDLINE.replace("quiet", "modprobe.blacklist=foo,bar quiet");
    let c = dwc2_cmdline(&bash, "dwc2-merge", &base);
    assert_eq!(c.lines().count(), 1, "{c:?}");
    assert_eq!(c.matches("modprobe.blacklist=").count(), 1, "{c}");
    assert!(c.contains(" modprobe.blacklist=foo,bar,dwc2 "), "{c}");
    assert!(c.contains(" quiet "), "{c}");
    // An empty list is filled, not left empty and not given a leading comma.
    let base = CMDLINE.replace("quiet", "modprobe.blacklist= quiet");
    let c = dwc2_cmdline(&bash, "dwc2-empty", &base);
    assert_eq!(c.matches("modprobe.blacklist=").count(), 1, "{c}");
    assert!(c.contains(" modprobe.blacklist=dwc2 quiet "), "{c}");
    // A module that only ends in dwc2 is not dwc2.
    let base = CMDLINE.replace("quiet", "modprobe.blacklist=notdwc2 quiet");
    let c = dwc2_cmdline(&bash, "dwc2-suffix", &base);
    assert!(c.contains(" modprobe.blacklist=notdwc2,dwc2 "), "{c}");
    // Already listed (anywhere in the list): left alone.
    for list in ["dwc2", "dwc2,foo", "foo,dwc2", "foo,dwc2,bar"] {
        let base = CMDLINE.replace("quiet", &format!("modprobe.blacklist={list} quiet"));
        let c = dwc2_cmdline(&bash, "dwc2-listed", &base);
        assert_eq!(c.matches("dwc2").count(), 1, "{list}: {c}");
        assert!(c.contains(&format!(" modprobe.blacklist={list} ")), "{c}");
    }
}

// ---- regression: the tar fixture must not need GNU `tar -z` (d93601a) -------

/// Child-process marker for `fixture_builds_without_gnu_tar_z`.
const TARZ_CHILD: &str = "TV_PI_IMAGE_TAR_NO_Z_CHILD";

/// Runs inside the child: builds the whole rig fixture (which includes the
/// Tailscale tarball) with the PATH the parent set, then checks the tarball is
/// a valid gzip tar. A no-op in a normal run.
#[test]
fn tar_no_z_child() {
    let Some(variant) = std::env::var_os(TARZ_CHILD) else {
        return;
    };
    let Some(bash) = bash() else {
        return;
    };
    let rig = Rig::new(bash, "tar-no-z");
    let tgz = rig.dir.join("fake/tailscale.tgz");
    let gz = Command::new("gzip").arg("-t").arg(&tgz).status().unwrap();
    assert!(
        gz.success(),
        "{variant:?}: gzip -t rejects {}",
        tgz.display()
    );
    // Read back with plain `tar tf` on the decompressed stream (no -z).
    let un = Command::new("gzip").arg("-dc").arg(&tgz).output().unwrap();
    assert!(un.status.success());
    let mut ls = Command::new("tar")
        .arg("tf")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    ls.stdin.take().unwrap().write_all(&un.stdout).unwrap();
    let out = ls.wait_with_output().unwrap();
    let list = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success() && list.contains(&format!("tailscale_{TS_VERSION}_arm/tailscaled")),
        "{variant:?}: archive listing: {list}"
    );
}

/// The fixture builder must work where `tar` is BusyBox without `-z` (the
/// LicheeRV Nano): a `tar` that rejects -z/-j/-J/--gzip is put first on PATH
/// (and, when /usr/bin/busybox exists, a plain BusyBox `tar` symlink too) and
/// the fixture is built in a child process, so the parent's PATH is untouched.
#[test]
fn fixture_builds_without_gnu_tar_z() {
    if bash().is_none() {
        eprintln!("note: bash not found; skipping");
        return;
    }
    let real_tar = ["/usr/bin/tar", "/bin/tar"]
        .iter()
        .find(|p| Path::new(p).exists())
        .expect("a real tar to delegate to");
    let root = std::env::temp_dir().join(format!("tv-pi-image-tarz-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _guard = TempDir {
        path: root.clone(),
        keep_on_panic: false,
    };
    let mut variants = vec!["reject-z"];
    let rej = root.join("reject-z");
    fs::create_dir_all(&rej).unwrap();
    write_exec(
        &rej.join("tar"),
        &format!(
            "#!/bin/sh\n\
             case \"$1\" in -*) ;; *[zjJ]*) echo \"tar: invalid option -- z\" >&2; exit 1;; esac\n\
             for a in \"$@\"; do\n\
             \x20 case \"$a\" in\n\
             \x20   --gzip|--bzip2|--xz|--auto-compress) echo \"tar: unrecognized option $a\" >&2; exit 1;;\n\
             \x20   --*) ;;\n\
             \x20   -*[zjJ]*) echo \"tar: invalid option -- z\" >&2; exit 1;;\n\
             \x20 esac\n\
             done\n\
             exec {real_tar} \"$@\"\n"
        ),
    );
    if Path::new("/usr/bin/busybox").exists() {
        let bb = root.join("busybox");
        fs::create_dir_all(&bb).unwrap();
        std::os::unix::fs::symlink("/usr/bin/busybox", bb.join("tar")).unwrap();
        variants.push("busybox");
    } else {
        eprintln!("note: /usr/bin/busybox missing; only the -z-rejecting tar wrapper is used");
    }
    let exe = std::env::current_exe().unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    for v in variants {
        let out = Command::new(&exe)
            .args([
                "--exact",
                "tar_no_z_child",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(TARZ_CHILD, v)
            .env("PATH", format!("{}:{path}", root.join(v).display()))
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.status.success() && text.contains("1 passed"),
            "variant {v}: fixture did not build with that tar:\n{text}"
        );
    }
}

#[test]
fn usb_switches_use_on_off_semantics() {
    let bash = need_bash!();
    for (v, on) in [
        ("0", false),
        ("no", false),
        ("off", false),
        ("false", false),
        ("", false),
        ("1", true),
        ("yes", true),
    ] {
        let mut rig = Rig::new(bash.clone(), "usbsw");
        rig.image_env(&format!("USB_CONSOLE='{v}'\nUSB_ETHERNET='{v}'\n"));
        let r = rig.run();
        r.expect_ok();
        assert_eq!(rig.boot("usb-console").exists(), on, "USB_CONSOLE={v}");
        assert_eq!(rig.boot("usb-ethernet").exists(), on, "USB_ETHERNET={v}");
    }
}

#[test]
fn closing_hint_follows_usb_console() {
    let bash = need_bash!();
    let mut rig = Rig::new(bash.clone(), "hint");
    rig.image_env("");
    let r = rig.run();
    r.expect_ok();
    let o = r.stdout();
    assert!(
        o.contains("https://signal-slot.github.io/tailvision/"),
        "{o}"
    );

    rig.image_env("USB_CONSOLE=1\n");
    let r = rig.run();
    r.expect_ok();
    let o = r.stdout();
    assert!(o.contains("carries a login"), "{o}");
    assert!(!o.contains("signal-slot.github.io"), "{o}");

    rig.image_env("USB_CONSOLE=off\n");
    let o = rig.run().stdout();
    assert!(o.contains("signal-slot.github.io"), "{o}");
}
