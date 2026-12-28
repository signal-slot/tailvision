//! Offline tests of deploy/build-image-lichee.sh.
//!
//! The script runs from a copy of deploy/ and lichee/ in a per-test temporary
//! directory, with logging stubs for git, curl, debugfs, e2fsck, sfdisk, cargo
//! and make first on PATH (openssl and tar are the host's own). No network,
//! root or device is used, and nothing outside the temporary directory is
//! written. The debugfs stub keeps the command file and every file that the
//! command file would write into the image, so the tests can read them.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

const GCC: &str = "host-tools/gcc/riscv64-linux-musl-x86_64/bin/riscv64-unknown-linux-musl-gcc";
const IMG: &str = "2026-11-09-10-23-a4d862";
const TS: &str = "1.104.1";

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn write_exec(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Runs `sh -c script` in a fresh scratch directory; true when it succeeds.
fn probe(script: &str) -> bool {
    probe_with(script, None)
}

/// `probe`, with `prefix` (when given) first on PATH.
fn probe_with(script: &str, prefix: Option<&Path>) -> bool {
    let d = std::env::temp_dir().join(format!(
        "image-lichee-build-probe-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let mut cmd = Command::new("sh");
    if let Some(p) = prefix {
        let old = std::env::var("PATH").unwrap_or_default();
        cmd.env("PATH", format!("{}:{old}", p.display()));
    }
    let ok = cmd
        .arg("-c")
        .arg(script)
        .current_dir(&d)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let _ = fs::remove_dir_all(&d);
    ok
}

/// The script under test uses `cp --reflink=auto`, which BusyBox cp lacks.
fn have_gnu_cp() -> bool {
    have_gnu_cp_with(None)
}

fn have_gnu_cp_with(prefix: Option<&Path>) -> bool {
    probe_with("echo x > a && cp --reflink=auto a b && [ -s b ]", prefix)
}

/// Packs `$2` under `$1` into the gzip tarball `$3` without tar's -z, since
/// BusyBox tar may lack it.
const TGZ_FIXTURE: &str = "tar cf - -C \"$1\" \"$2\" | gzip > \"$3\"";

/// Builds the fixture tarball `tgz` of `name` under `dir`.
fn build_tgz_fixture(dir: &Path, name: &str, tgz: &Path) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(TGZ_FIXTURE)
        .arg("sh")
        .arg(dir)
        .arg(name)
        .arg(tgz)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// The script under test unpacks with `tar xzf`.
fn have_tar_xz() -> bool {
    probe(
        "mkdir d && echo x > d/f && tar cf - d | gzip > t.tgz && rm -r d && tar xzf t.tgz && [ -s d/f ]",
    )
}

fn repo() -> PathBuf {
    paths::repo_root()
}

fn sh_quote(v: &str) -> String {
    format!("'{}'", v.replace('\'', "'\\''"))
}

/// Removes the directory on drop unless disarmed.
struct TopGuard(Option<PathBuf>);

impl Drop for TopGuard {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = fs::remove_dir_all(p);
        }
    }
}

struct Env {
    root: PathBuf,
    bin: PathBuf,
    cache: PathBuf,
    build: PathBuf,
    stub: PathBuf,
    log: PathBuf,
    env_file: PathBuf,
}

impl Env {
    /// None (with a printed reason) when bash is missing.
    fn new() -> Option<Env> {
        if !have("bash") {
            eprintln!("skipped: bash is not installed");
            return None;
        }
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let top =
            std::env::temp_dir().join(format!("tv-lichee-build-{}-{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&top);
        // Owns the directory while the rig is built, so a panic before `Env`
        // exists (a missing script) does not leak it.
        let mut guard = TopGuard(Some(top.clone()));
        let root = top.join("repo");
        let bin = top.join("bin");
        let stub = top.join("stub");
        for d in [
            "repo/deploy",
            "repo/lichee/cvi-still",
            "repo/src",
            "bin",
            "stub",
            "cache",
            "build",
            "target",
            "home",
        ] {
            fs::create_dir_all(top.join(d)).unwrap();
        }
        // The script and what it installs come from the repository, as copies.
        let src = repo();
        let cp = |rel: &str| {
            fs::copy(src.join(rel), root.join(rel)).unwrap();
        };
        cp("deploy/build-image-lichee.sh");
        cp("lichee/fetch-sdk.sh");
        cp("lichee/cvi-still/imx708.regs");
        fs::create_dir_all(root.join("deploy/lichee")).unwrap();
        for s in [
            "S05tailvision-boot",
            "S24tailvision-aiclevel",
            "S26tailvision-wifilog",
            "S95tailscaled",
            "S96tailvision",
            "patch-s25wifimod",
        ] {
            cp(&format!("deploy/lichee/{s}"));
        }
        cp("deploy/lichee/ttyGS0_handler.sh");
        cp("deploy/lichee/ttyGS0_wait.sh");
        for f in ["src/main.rs", "Cargo.toml", "Cargo.lock"] {
            fs::write(root.join(f), "").unwrap();
        }
        let log = top.join("calls.log");
        fs::write(&log, "").unwrap();

        write_exec(
            &bin.join("git"),
            "#!/bin/sh\necho \"git $*\" >> \"$STUB_LOG\"\n",
        );
        write_exec(
            &bin.join("curl"),
            r#"#!/bin/sh
echo "curl $*" >> "$STUB_LOG"
while [ $# -gt 0 ]; do
    [ "$1" = -o ] && { out=$2; shift; }
    shift
done
if [ -n "${STUB_TGZ:-}" ]; then cp "$STUB_TGZ" "$out"; else echo junk > "$out"; fi
"#,
        );
        write_exec(
            &bin.join("cargo"),
            "#!/bin/sh\necho \"cargo $*\" >> \"$STUB_LOG\"\nexit 1\n",
        );
        write_exec(
            &bin.join("make"),
            "#!/bin/sh\necho \"make $*\" >> \"$STUB_LOG\"\nwhile [ $# -gt 0 ]; do [ \"$1\" = -C ] && d=$2; shift; done\necho CVISTILL > \"$d/cvi-still\"\n",
        );
        write_exec(
            &bin.join("sfdisk"),
            r#"#!/bin/sh
echo "sfdisk $*" >> "$STUB_LOG"
echo "label: dos"
echo "x.img1 : start=        1000, size=      100, type=c"
echo "x.img2 : start=        2048, size=      100000, type=83"
"#,
        );
        write_exec(
            &bin.join("e2fsck"),
            "#!/bin/sh\necho \"e2fsck $*\" >> \"$STUB_LOG\"\n",
        );
        write_exec(
            &bin.join("debugfs"),
            r#"#!/bin/sh
echo "debugfs $*" >> "$STUB_LOG"
if [ "$1" = -R ]; then
    set -- $2
    case "$1 $2" in
    "cat /etc/shadow") printf 'root:$1$old$hash:19000:0:99999:7:::\ndaemon:*:19000:0:99999:7:::\n' ;;
    "cat /etc/ssh/sshd_config") printf '#PermitRootLogin yes\nPasswordAuthentication yes\nPort 22\n' ;;
    "cat /etc/init.d/S25wifimod") [ -f "$STUB_DIR/written/etc/init.d/S25wifimod" ] && cat "$STUB_DIR/written/etc/init.d/S25wifimod" || printf '#!/bin/sh\ncd /mnt/system/ko/\n\tinsmod 3rd/aic8800_fdrv.ko\n' ;;
    "cat /etc/inittab") printf '::sysinit:/etc/init.d/rcS\nacm::respawn:/sbin/getty ttyGS0\n' ;;
    stat*) echo "User:     0   Group:     0   Size: 1" ;;
    esac
    exit 0
fi
if [ "$1" = -w ]; then
    [ "${STUB_DEBUGFS_FAIL:-}" != 1 ] || exit 1
    [ "${STUB_DEBUGFS_FAIL:-}" != soft ] || { echo "write: boom"; exit 0; }
    cp "$3" "$STUB_DIR/debugfs.cmds"
    mkdir -p "$STUB_DIR/written"
    sed -n 's/^write "\(.*\)" "\(.*\)"$/\1\t\2/p' "$3" | while IFS="$(printf '\t')" read -r s d; do
        mkdir -p "$STUB_DIR/written$(dirname "$d")"
        cp "$s" "$STUB_DIR/written$d"
    done
fi
"#,
        );

        let e = Env {
            env_file: top.join("image.env"),
            root,
            bin,
            cache: top.join("cache"),
            build: top.join("build"),
            stub,
            log,
        };
        // `Env` owns the directory from here on.
        guard.0 = None;
        e.full_cache();
        e.fake_binary();
        e.image_env(&[]);
        Some(e)
    }

    fn top(&self) -> &Path {
        self.bin.parent().unwrap()
    }

    fn full_cache(&self) {
        let gcc = self.cache.join(GCC);
        fs::create_dir_all(gcc.parent().unwrap()).unwrap();
        write_exec(&gcc, "");
        fs::create_dir_all(self.cache.join("sdk/middleware/v2/include")).unwrap();
        fs::create_dir_all(self.cache.join("image")).unwrap();
        fs::write(self.cache.join(format!("image/{IMG}.img")), "BASEIMAGE").unwrap();
        fs::create_dir_all(self.cache.join("sysroot/lib")).unwrap();
        fs::write(self.cache.join("sysroot/lib/libisp.so"), "").unwrap();
        let ts = self.cache.join(format!("tailscale_{TS}_riscv64"));
        fs::create_dir_all(&ts).unwrap();
        write_exec(&ts.join("tailscale"), "TS");
        write_exec(&ts.join("tailscaled"), "TSD");
    }

    /// A riscv64 "tailvision" newer than every source, so cargo is not run.
    fn fake_binary(&self) {
        let p = self
            .top()
            .join("target/riscv64gc-unknown-linux-musl/release/tailvision");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        write_exec(&p, "FAKE-RISCV64");
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::now() + Duration::from_secs(3600))
            .unwrap();
    }

    fn image_env(&self, vars: &[(&str, &str)]) {
        let body: String = vars
            .iter()
            .map(|(k, v)| format!("{k}={}\n", sh_quote(v)))
            .collect();
        fs::write(&self.env_file, body).unwrap();
    }

    fn run(&self, extra: &[(&str, &str)]) -> Output {
        let path = format!(
            "{}:{}",
            self.bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut c = Command::new("bash");
        c.arg(self.root.join("deploy/build-image-lichee.sh"))
            .current_dir(self.top())
            .env("PATH", path)
            .env("HOME", self.top().join("home"))
            .env("TMPDIR", self.top())
            .env("IMAGE_ENV", &self.env_file)
            .env("LICHEE_CACHE", &self.cache)
            .env("LICHEE_BUILD_DIR", &self.build)
            .env("CARGO_TARGET_DIR", self.top().join("target"))
            .env("STUB_LOG", &self.log)
            .env("STUB_DIR", &self.stub);
        for v in [
            "HOSTNAME",
            "TV_HOSTNAME",
            "USB_ETHERNET",
            "USB_CONSOLE",
            "LICHEE_USB_NETWORK",
            "LICHEE_IMAGE",
            "TAILSCALE_VERSION",
            "SSH_PUBKEY_FILE",
            "STUB_DEBUGFS_FAIL",
            "STUB_TGZ",
        ] {
            c.env_remove(v);
        }
        for (k, v) in extra {
            c.env(k, v);
        }
        c.output().unwrap()
    }

    fn ok(&self) -> Output {
        let o = self.run(&[]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        o
    }

    fn calls(&self) -> String {
        fs::read_to_string(&self.log).unwrap()
    }

    fn cmds(&self) -> String {
        fs::read_to_string(self.stub.join("debugfs.cmds")).unwrap()
    }

    /// What the command file writes to `dest` in the image.
    fn written(&self, dest: &str) -> String {
        let p = self.stub.join("written").join(dest.trim_start_matches('/'));
        fs::read_to_string(&p).unwrap_or_else(|_| panic!("{dest} not written"))
    }

    fn boot_remove(&self) -> Vec<String> {
        self.written("/etc/tailvision/boot.remove")
            .lines()
            .map(String::from)
            .collect()
    }

    fn image(&self, host: &str) -> PathBuf {
        self.build.join(format!("{host}-lichee.img"))
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.top());
    }
}

macro_rules! env {
    () => {
        match Env::new() {
            Some(e) => e,
            None => return,
        }
    };
}

/// Like `env!`, and skips where `cp --reflink=auto` is not available.
macro_rules! env_gnu_cp {
    () => {{
        if !have_gnu_cp() {
            eprintln!("cp --reflink=auto unsupported: skipped");
            return;
        }
        env!()
    }};
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn values_from_image_env_reach_the_staged_files() {
    let e = env_gnu_cp!();
    e.image_env(&[
        ("HOSTNAME", "unit-7"),
        ("WIFI_COUNTRY", "de"),
        ("WIFI_SSID", "My Net"),
        ("WIFI_PSK", "pa$$ word'1"),
        ("TAILSCALE_AUTHKEY", "tskey-auth-abc123"),
        ("HOTSPOT_PASSWORD", "hotspot-pass"),
        ("PASSWORD", "s3cret pw"),
    ]);
    let o = e.ok();
    assert!(String::from_utf8_lossy(&o.stdout).contains("unit-7-lichee.img"));
    assert!(e.image("unit-7").is_file());
    assert_eq!(e.written("/etc/tailvision/boot/hostname"), "unit-7\n");
    assert_eq!(e.written("/etc/tailvision/boot/wifi-country"), "de\n");
    assert_eq!(
        e.written("/etc/tailvision/boot/tailscale-authkey"),
        "tskey-auth-abc123\n"
    );
    assert_eq!(
        e.written("/etc/tailvision/boot/hotspot-password"),
        "hotspot-pass\n"
    );
    let wpa = e.written("/etc/wpa_supplicant.conf");
    assert!(wpa.contains("country=de\n"), "{wpa}");
    assert!(wpa.contains("\tssid=\"My Net\"\n"), "{wpa}");
    assert!(wpa.contains("\tpsk=\"pa$$ word'1\"\n"), "{wpa}");
    let shadow = e.written("/etc/shadow");
    assert!(shadow.starts_with("root:$5$"), "{shadow}");
    assert!(shadow.contains("\ndaemon:*:19000"), "{shadow}");
    assert!(!shadow.contains("$1$old"));
    // The hash is of the given password.
    let hash = shadow.lines().next().unwrap().split(':').nth(1).unwrap();
    let salt = hash.split('$').nth(2).unwrap();
    let o = Command::new("openssl")
        .args(["passwd", "-5", "-salt", salt, "s3cret pw"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), hash);
}

fn hostname_written(e: &Env, name: &str, o: &Output) {
    assert!(o.status.success(), "{}", stderr(o));
    assert_eq!(
        e.written("/etc/tailvision/boot/hostname"),
        format!("{name}\n")
    );
    assert!(e.image(name).is_file());
}

#[test]
fn tv_hostname_in_the_env_file_names_the_image() {
    let e = env_gnu_cp!();
    e.image_env(&[("TV_HOSTNAME", "unit-9")]);
    let o = e.run(&[]);
    hostname_written(&e, "unit-9", &o);
}

#[test]
fn tv_hostname_on_the_command_line_beats_the_env_file() {
    let e = env_gnu_cp!();
    e.image_env(&[("TV_HOSTNAME", "from-file"), ("HOSTNAME", "alias")]);
    let o = e.run(&[("TV_HOSTNAME", "from-cli")]);
    hostname_written(&e, "from-cli", &o);
}

#[test]
fn tv_hostname_in_the_file_beats_the_hostname_alias() {
    let e = env_gnu_cp!();
    e.image_env(&[("HOSTNAME", "alias"), ("TV_HOSTNAME", "unit-9")]);
    let o = e.run(&[]);
    hostname_written(&e, "unit-9", &o);
}

#[test]
fn the_shells_exported_hostname_is_never_used() {
    let e = env_gnu_cp!();
    e.image_env(&[]);
    let o = e.run(&[("HOSTNAME", "container-id")]);
    hostname_written(&e, "tailvision", &o);
    let e = env_gnu_cp!();
    e.image_env(&[("TV_HOSTNAME", "unit-9")]);
    let o = e.run(&[("HOSTNAME", "container-id")]);
    hostname_written(&e, "unit-9", &o);
}

#[test]
fn the_hostname_alias_in_the_env_file_still_works() {
    let e = env_gnu_cp!();
    e.image_env(&[("HOSTNAME", "unit-7")]);
    let o = e.run(&[]);
    hostname_written(&e, "unit-7", &o);
}

#[test]
fn no_password_locks_root_and_empty_settings_write_nothing() {
    let e = env_gnu_cp!();
    e.ok();
    assert!(e.written("/etc/shadow").starts_with("root:*:19000"));
    let wpa = e.written("/etc/wpa_supplicant.conf");
    assert!(
        wpa.contains("country=JP\n") && !wpa.contains("network="),
        "{wpa}"
    );
    assert_eq!(e.written("/etc/tailvision/boot/hostname"), "tailvision\n");
    let c = e.cmds();
    assert!(!c.contains("tailscale-authkey"), "{c}");
    assert!(!c.contains("hotspot-password"), "{c}");
    assert!(e.image("tailvision").is_file());
}

#[test]
fn open_network_and_special_ssid() {
    let e = env_gnu_cp!();
    e.image_env(&[("WIFI_SSID", "a\"b")]);
    e.ok();
    let wpa = e.written("/etc/wpa_supplicant.conf");
    assert!(wpa.contains("\tssid=612262\n"), "{wpa}");
    assert!(wpa.contains("key_mgmt=NONE"), "{wpa}");
}

#[test]
fn installs_files_with_modes() {
    let e = env_gnu_cp!();
    e.ok();
    let c = e.cmds();
    for (dest, mode) in [
        ("/usr/bin/tailvision", "0100755"),
        ("/usr/bin/cvi-still", "0100755"),
        ("/usr/share/cvi-still/imx708.regs", "0100644"),
        ("/usr/bin/tailscale", "0100755"),
        ("/usr/sbin/tailscaled", "0100755"),
        ("/etc/init.d/S05tailvision-boot", "0100755"),
        ("/etc/init.d/S24tailvision-aiclevel", "0100755"),
        ("/etc/init.d/S26tailvision-wifilog", "0100755"),
        ("/etc/init.d/S95tailscaled", "0100755"),
        ("/etc/init.d/S96tailvision", "0100755"),
        ("/etc/shadow", "0100600"),
        ("/etc/wpa_supplicant.conf", "0100600"),
    ] {
        assert!(c.contains(&format!("rm \"{dest}\"\n")), "rm {dest}\n{c}");
        assert!(
            c.contains(&format!("sif \"{dest}\" mode {mode}\n")),
            "{dest} {mode}\n{c}"
        );
        assert!(c.contains(&format!("sif \"{dest}\" uid 0\n")), "{dest}");
    }
    assert!(c.contains("mkdir \"/usr/share/cvi-still\"\n"));
    assert!(c.contains("mkdir \"/etc/tailvision/boot\"\n"));
    assert_eq!(e.written("/usr/bin/tailvision"), "FAKE-RISCV64");
    assert_eq!(e.written("/usr/bin/cvi-still"), "CVISTILL\n");
    assert_eq!(
        e.written("/usr/share/cvi-still/imx708.regs"),
        fs::read_to_string(repo().join("lichee/cvi-still/imx708.regs")).unwrap()
    );
    assert_eq!(
        e.written("/etc/init.d/S96tailvision"),
        fs::read_to_string(repo().join("deploy/lichee/S96tailvision")).unwrap()
    );
    assert_eq!(
        e.written("/etc/init.d/S26tailvision-wifilog"),
        fs::read_to_string(repo().join("deploy/lichee/S26tailvision-wifilog")).unwrap()
    );
    assert_eq!(
        e.written("/etc/init.d/S25wifimod"),
        "#!/bin/sh\ncd /mnt/system/ko/\n\tinsmod 3rd/aic8800_fdrv.ko aicwf_dbg_level=1\n"
    );
    assert!(
        c.contains("sif \"/etc/init.d/S25wifimod\" mode 0100755\n"),
        "{c}"
    );
    let s25 = e.written("/etc/init.d/S25wifimod");
    assert_eq!(
        s25.matches("insmod 3rd/aic8800_fdrv.ko aicwf_dbg_level=1")
            .count(),
        1,
        "{s25}"
    );
    assert_eq!(
        e.written("/usr/bin/patch-s25wifimod"),
        fs::read_to_string(repo().join("deploy/lichee/patch-s25wifimod")).unwrap()
    );
    // rcS runs every S??* file: no backup of the stock file may sit there.
    assert!(!c.contains("S25wifimod.orig"), "{c}");
    let initd = e.stub.join("written/etc/init.d");
    for f in fs::read_dir(&initd).unwrap() {
        let n = f.unwrap().file_name().into_string().unwrap();
        assert!(!n.ends_with(".orig"), "{n}");
    }
    // The final read-back covers S24 and the patched S25.
    let calls = e.calls();
    assert!(
        calls.contains("stat \"/etc/init.d/S24tailvision-aiclevel\""),
        "{calls}"
    );
    assert!(calls.contains("cat /etc/init.d/S25wifimod"), "{calls}");
    // sshd and inittab edits.
    let sshd = e.written("/etc/ssh/sshd_config");
    assert!(sshd.contains("PermitRootLogin prohibit-password"), "{sshd}");
    assert!(sshd.contains("PasswordAuthentication no"), "{sshd}");
    let inittab = e.written("/etc/inittab");
    assert!(inittab.contains("ttyGS0 0 vt100"), "{inittab}");
    // The image is checked and the repository's cvi-still is untouched.
    assert!(e.calls().contains("e2fsck -fn"));
    assert!(e.calls().contains("make -s -C"));
    assert!(!e.calls().contains("cargo"), "{}", e.calls());
}

#[test]
fn boot_remove_follows_the_switches() {
    if !have_gnu_cp() {
        eprintln!("cp --reflink=auto unsupported: skipped");
        return;
    }
    type Case<'a> = (&'a [(&'a str, &'a str)], &'a [&'a str]);
    let cases: [Case; 6] = [
        (
            &[],
            &[
                "wpa_supplicant.conf",
                "usb.dev",
                "usb.rndis",
                "usb.ncm",
                "usb-ethernet",
                "usb-console",
            ],
        ),
        (
            &[("LICHEE_USB_NETWORK", "1")],
            &["wpa_supplicant.conf", "usb-ethernet", "usb-console"],
        ),
        (
            &[("USB_CONSOLE", "1")],
            &[
                "wpa_supplicant.conf",
                "usb.dev",
                "usb.rndis",
                "usb.ncm",
                "usb-ethernet",
            ],
        ),
        (
            &[("USB_ETHERNET", "1")],
            &[
                "wpa_supplicant.conf",
                "usb.dev",
                "usb.rndis",
                "usb.ncm",
                "usb-console",
            ],
        ),
        (
            &[
                ("USB_ETHERNET", "1"),
                ("USB_CONSOLE", "yes"),
                ("LICHEE_USB_NETWORK", "true"),
            ],
            &["wpa_supplicant.conf"],
        ),
        (
            // 0 and off are off.
            &[
                ("USB_ETHERNET", "0"),
                ("USB_CONSOLE", "off"),
                ("LICHEE_USB_NETWORK", "no"),
            ],
            &[
                "wpa_supplicant.conf",
                "usb.dev",
                "usb.rndis",
                "usb.ncm",
                "usb-ethernet",
                "usb-console",
            ],
        ),
    ];
    for (vars, want) in cases {
        let e = env!();
        e.image_env(vars);
        e.ok();
        assert_eq!(e.boot_remove(), want, "{vars:?}");
        // The marker files exist exactly for the switches that are on.
        let on = |k: &str| {
            vars.iter()
                .any(|(n, v)| *n == k && !["0", "no", "off"].contains(v))
        };
        let c = e.cmds();
        assert_eq!(
            c.contains("/etc/tailvision/boot/usb-ethernet\""),
            on("USB_ETHERNET")
        );
        assert_eq!(
            c.contains("/etc/tailvision/boot/usb-console\""),
            on("USB_CONSOLE")
        );
    }
}

#[test]
fn ssh_key_decides_sshd_and_authorized_keys() {
    let e = env_gnu_cp!();
    e.ok();
    let c = e.cmds();
    assert!(c.contains("rm /etc/init.d/S50sshd\n"), "{c}");
    assert!(!c.contains("authorized_keys"), "{c}");
    assert!(c.contains("rm /etc/init.d/S70vsftpd\n"), "{c}");

    let e = env!();
    let key = e.top().join("id.pub");
    fs::write(&key, "ssh-ed25519 AAAAC3 me@host\n").unwrap();
    e.image_env(&[("SSH_PUBKEY_FILE", key.to_str().unwrap())]);
    e.ok();
    let c = e.cmds();
    assert!(!c.contains("S50sshd"), "{c}");
    assert!(c.contains("mkdir \"/root/.ssh\"\n"), "{c}");
    assert!(
        c.contains("sif \"/root/.ssh/authorized_keys\" mode 0100600\n"),
        "{c}"
    );
    assert!(c.contains("sif \"/root/.ssh\" mode 040700\n"), "{c}");
    assert_eq!(
        e.written("/root/.ssh/authorized_keys"),
        "ssh-ed25519 AAAAC3 me@host\n"
    );
    assert!(c.contains("rm /etc/init.d/S70vsftpd\n"), "{c}");
}

#[test]
fn rejected_input_exits_non_zero_and_leaves_no_image() {
    let long_ssid = "s".repeat(33);
    let cases: Vec<(&str, Vec<(&str, String)>)> = vec![
        ("HOSTNAME", vec![("HOSTNAME", "bad_name".into())]),
        ("HOSTNAME", vec![("HOSTNAME", "-x".into())]),
        ("HOSTNAME", vec![("HOSTNAME", "a".repeat(64))]),
        ("HOSTNAME", vec![("HOSTNAME", "../x".into())]),
        ("WIFI_PSK", vec![("WIFI_PSK", "short".into())]),
        ("WIFI_PSK", vec![("WIFI_PSK", "has\"quote12".into())]),
        ("WIFI_PSK", vec![("WIFI_PSK", "back\\slash12".into())]),
        ("WIFI_PSK", vec![("WIFI_PSK", "new\nline1234".into())]),
        ("WIFI_SSID", vec![("WIFI_SSID", long_ssid)]),
        ("WIFI_SSID", vec![("WIFI_SSID", "a\nb".into())]),
        ("WIFI_COUNTRY", vec![("WIFI_COUNTRY", "J".into())]),
        (
            "HOTSPOT_PASSWORD",
            vec![("HOTSPOT_PASSWORD", "short".into())],
        ),
        (
            "TAILSCALE_AUTHKEY",
            vec![("TAILSCALE_AUTHKEY", "k\nl".into())],
        ),
        ("PASSWORD", vec![("PASSWORD", "a\nb".into())]),
        (
            "SSH_PUBKEY_FILE",
            vec![("SSH_PUBKEY_FILE", "/nonexistent/key.pub".into())],
        ),
    ];
    for (name, vars) in cases {
        let e = env!();
        let v: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
        e.image_env(&v);
        let o = e.run(&[]);
        assert!(!o.status.success(), "{name} {vars:?} was accepted");
        assert!(stderr(&o).contains(name), "{name}: {}", stderr(&o));
        let left: Vec<_> = fs::read_dir(&e.build).unwrap().collect();
        assert!(left.is_empty(), "{name}: left {left:?}");
        assert!(!e.calls().contains("debugfs"), "{name}");
    }
}

#[test]
fn an_empty_ssh_key_file_is_rejected() {
    let e = env!();
    let key = e.top().join("empty.pub");
    fs::write(&key, "").unwrap();
    e.image_env(&[("SSH_PUBKEY_FILE", key.to_str().unwrap())]);
    let o = e.run(&[]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("empty"), "{}", stderr(&o));
}

#[test]
fn a_second_run_succeeds_and_replaces_the_image() {
    let e = env_gnu_cp!();
    e.ok();
    let img = e.image("tailvision");
    fs::write(&img, "OLD").unwrap();
    e.ok();
    assert_eq!(fs::read_to_string(&img).unwrap(), "BASEIMAGE");
    assert!(!e.build.join("tailvision-lichee.img.part").exists());
    // The cache was not fetched again.
    assert!(!e.calls().contains("git "), "{}", e.calls());
    assert!(!e.calls().contains("curl "), "{}", e.calls());
}

#[test]
fn failing_debugfs_removes_the_half_built_image_and_keeps_an_older_one() {
    let e = env!();
    let img = e.image("tailvision");
    fs::write(&img, "OLD").unwrap();
    let o = e.run(&[("STUB_DEBUGFS_FAIL", "1")]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("build failed"), "{}", stderr(&o));
    assert!(!e.build.join("tailvision-lichee.img.part").exists());
    assert_eq!(fs::read_to_string(&img).unwrap(), "OLD");
    let names: Vec<_> = fs::read_dir(&e.build).unwrap().collect();
    assert_eq!(names.len(), 1);
}

#[test]
fn a_debugfs_error_message_fails_the_build_too() {
    let e = env_gnu_cp!();
    let o = e.run(&[("STUB_DEBUGFS_FAIL", "soft")]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("write: boom"), "{}", stderr(&o));
    assert!(fs::read_dir(&e.build).unwrap().next().is_none());
}

#[test]
fn an_empty_cache_clones_and_downloads_from_the_documented_urls() {
    let e = env!();
    fs::remove_dir_all(&e.cache).unwrap();
    let o = e.run(&[]);
    // The stubs fetch nothing, so the run fails; only the commands count.
    assert!(!o.status.success());
    let c = e.calls();
    let cache = e.cache.display();
    assert!(
        c.contains(&format!(
            "git clone --filter=blob:none --sparse --depth 1 https://github.com/sophgo/host-tools.git {cache}/host-tools"
        )),
        "{c}"
    );
    assert!(
        c.contains(&format!(
            "git clone --filter=blob:none --sparse --depth 1 https://github.com/sipeed/LicheeRV-Nano-Build.git {cache}/sdk"
        )),
        "{c}"
    );
    assert!(
        c.contains(&format!(
            "curl -L --progress-bar -o {cache}/image/{IMG}.tar.xz https://github.com/sipeed/LicheeRV-Nano-Build/releases/download/20261109/{IMG}.tar.xz"
        )),
        "{c}"
    );
    assert!(!e.image("tailvision").exists());
    assert!(!c.contains("cargo") && !c.contains("make"), "{c}");
}

#[test]
fn tailscale_is_downloaded_when_missing() {
    if !have_tar_xz() {
        eprintln!("tar xzf unsupported: skipped");
        return;
    }
    let e = env_gnu_cp!();
    let ts = format!("tailscale_{TS}_riscv64");
    fs::remove_dir_all(e.cache.join(&ts)).unwrap();
    // A tarball like pkgs.tailscale.com's, for the curl stub to hand out.
    let src = e.top().join("tgz-src").join(&ts);
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("tailscale"), "NEWTS").unwrap();
    fs::write(src.join("tailscaled"), "NEWTSD").unwrap();
    let tgz = e.top().join("ts.tgz");
    let st = build_tgz_fixture(&e.top().join("tgz-src"), &ts, &tgz);
    assert!(st);
    let o = e.run(&[("STUB_TGZ", tgz.to_str().unwrap())]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        e.calls().contains(&format!(
            "curl -fL --progress-bar -o {}/{ts}.tgz.part https://pkgs.tailscale.com/stable/{ts}.tgz",
            e.cache.display()
        )),
        "{}",
        e.calls()
    );
    assert_eq!(e.written("/usr/bin/tailscale"), "NEWTS");
    assert_eq!(e.written("/usr/sbin/tailscaled"), "NEWTSD");

    // Junk instead of a tarball: refused, no image.
    let e = env!();
    fs::remove_dir_all(e.cache.join(&ts)).unwrap();
    let o = e.run(&[]);
    assert!(!o.status.success());
    assert!(!e.image("tailvision").exists());
}

#[test]
fn a_stale_binary_is_rebuilt_with_cargo() {
    let e = env!();
    let p = e
        .top()
        .join("target/riscv64gc-unknown-linux-musl/release/tailvision");
    fs::remove_file(p).unwrap();
    let o = e.run(&[]);
    // The cargo stub fails: no image.
    assert!(!o.status.success());
    assert!(
        e.calls()
            .contains("cargo build --release --target riscv64gc-unknown-linux-musl"),
        "{}",
        e.calls()
    );
    assert!(!e.image("tailvision").exists());
}

const BUSYBOX: &str = "/usr/bin/busybox";

/// A scratch dir holding `tool`, a wrapper that runs BusyBox's applet and
/// refuses what `reject` (a shell `case` pattern over each argument) matches.
///
/// `reject` is checked against every argument; `reject_first` also against
/// the first only (tar's bundled `czf` mode word).
fn busybox_wrapper(tool: &str, reject: &str, reject_first: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "image-lichee-build-wrap-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    write_exec(
        &d.join(tool),
        &format!(
            "#!/bin/sh\ncase \"$1\" in {reject_first}) echo \"{tool}: unrecognized option $1\" >&2; exit 1;; esac\nfor a in \"$@\"; do case \"$a\" in {reject}) echo \"{tool}: unrecognized option $a\" >&2; exit 1;; esac; done\nexec {BUSYBOX} {tool} \"$@\"\n"
        ),
    );
    d
}

/// Regression for c62a439: the tarball fixture must build where tar has no
/// -z/-J/-j (BusyBox tar as shipped on the LicheeRV board).
#[test]
fn tar_fixture_builds_with_a_tar_that_rejects_compression_flags() {
    if !Path::new(BUSYBOX).exists() {
        eprintln!("{BUSYBOX} missing: skipped");
        return;
    }
    let wrap = busybox_wrapper(
        "tar",
        "--gzip|--xz|--bzip2|-[a-zA-Z]*[zJjZ]*",
        "[a-zA-Z]*[zJjZ]*",
    );
    let top = std::env::temp_dir().join(format!(
        "image-lichee-build-tgz-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&top);
    let src = top.join("src/pkg");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("f"), "x").unwrap();
    let tgz = top.join("t.tgz");
    // The wrapper must really refuse the GNU-only form it stands in for.
    assert!(!probe_with("echo x > f && tar czf t.tgz f", Some(&wrap)));
    let old = std::env::var("PATH").unwrap_or_default();
    let ok = Command::new("sh")
        .env("PATH", format!("{}:{old}", wrap.display()))
        .arg("-c")
        .arg(TGZ_FIXTURE)
        .arg("sh")
        .arg(top.join("src"))
        .arg("pkg")
        .arg(&tgz)
        .status()
        .unwrap()
        .success();
    let len = fs::metadata(&tgz).map(|m| m.len()).unwrap_or(0);
    let _ = fs::remove_dir_all(&top);
    let _ = fs::remove_dir_all(&wrap);
    assert!(ok && len > 0, "fixture not built with a restricted tar");
}

/// Whether BusyBox's own cp takes `--reflink=auto`.
fn busybox_cp_has_reflink() -> bool {
    let d = std::env::temp_dir().join(format!(
        "image-lichee-build-bbcp-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("a"), "x").unwrap();
    let ok = Command::new(BUSYBOX)
        .args(["cp", "--reflink=auto", "a", "b"])
        .current_dir(&d)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let _ = fs::remove_dir_all(&d);
    ok
}

/// Regression for c62a439: with a cp that rejects --reflink first on PATH the
/// capability probe says unsupported (so the dependent tests skip), and with
/// an accepting cp it says supported.
#[test]
fn reflink_probe_reports_unsupported_when_cp_rejects_it() {
    if !Path::new(BUSYBOX).exists() {
        eprintln!("{BUSYBOX} missing: skipped");
        return;
    }
    let no = busybox_wrapper("cp", "--reflink*", "--reflink*");
    let yes = busybox_wrapper("cp", "--no-such-flag", "--no-such-flag");
    let rejected = have_gnu_cp_with(Some(&no));
    let accepted = have_gnu_cp_with(Some(&yes));
    let _ = fs::remove_dir_all(&no);
    let _ = fs::remove_dir_all(&yes);
    assert!(!rejected, "probe must report unsupported");
    // The accepting wrapper only passes through to BusyBox's cp; where that
    // cp has no --reflink (the LicheeRV board) there is nothing to accept.
    if !busybox_cp_has_reflink() {
        eprintln!("cp --reflink=auto unsupported: skipped");
        return;
    }
    assert!(accepted, "probe must report supported when cp takes it");
}

#[test]
fn closing_hint_follows_the_usb_switches() {
    let e = env_gnu_cp!();
    let said = |vars: &[(&str, &str)]| {
        e.image_env(vars);
        String::from_utf8_lossy(&e.ok().stdout).into_owned()
    };
    let o = said(&[]);
    assert!(o.contains("plug tailvision-xxxx into a PC"), "{o}");
    assert!(
        o.contains("https://signal-slot.github.io/tailvision/"),
        "{o}"
    );
    let o = said(&[("USB_CONSOLE", "1")]);
    assert!(o.contains("carries a login"), "{o}");
    assert!(!o.contains("signal-slot.github.io"), "{o}");
    let o = said(&[("LICHEE_USB_NETWORK", "1")]);
    assert!(o.contains("no USB setup console"), "{o}");
    assert!(!o.contains("signal-slot.github.io"), "{o}");
    // Off values keep the normal hint.
    let o = said(&[("USB_CONSOLE", "0"), ("LICHEE_USB_NETWORK", "off")]);
    assert!(o.contains("signal-slot.github.io"), "{o}");
}
