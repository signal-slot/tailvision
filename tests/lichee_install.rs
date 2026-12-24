//! Runs deploy/install-lichee.sh with /bin/sh against a temporary TV_ROOT and stub ssh/scp.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn script() -> String {
    paths::repo("deploy/install-lichee.sh")
        .to_string_lossy()
        .into_owned()
}
const INITS: [&str; 5] = [
    "S05tailvision-boot",
    "S24tailvision-aiclevel",
    "S26tailvision-wifilog",
    "S95tailscaled",
    "S96tailvision",
];

fn write(p: &Path, body: &str, mode: u32) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
    fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
}

/// Removes its directory on drop, so a panicking test leaves nothing behind.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Fixture {
    dir: PathBuf,
    _guard: TempDir,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tv-install-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let guard = TempDir(dir.clone());
        fs::create_dir_all(&dir).unwrap();
        Fixture { dir, _guard: guard }
    }
    fn root(&self) -> PathBuf {
        self.dir.join("root")
    }
    fn run(&self) {
        let stubs = self.dir.join("stubs");
        // ssh: run the remote script locally; scp: copy sources into $TV_ROOT/root/.tv-install.
        write(
            &stubs.join("ssh"),
            "#!/bin/sh\nshift\nexec sh -c \"$1\"\n",
            0o755,
        );
        write(
            &stubs.join("scp"),
            "#!/bin/sh\nargs=\"$#\"; i=0; dest=\nfor a; do i=$((i+1)); [ $i = $args ] && dest=$a; done\n\
             i=0; for a; do i=$((i+1)); [ $i = $args ] && break; cp \"$a\" \"$TV_ROOT/root/.tv-install/\"; done\n",
            0o755,
        );
        write(&stubs.join("tailscaled"), "#!/bin/sh\n", 0o755); // so the script skips fetching Tailscale
        write(&self.dir.join("tailvision"), "bin", 0o755);
        write(&self.dir.join("cvi-still"), "still", 0o755);
        let target = self.dir.join("target");
        write(
            &target.join("riscv64gc-unknown-linux-musl/release/tailvision"),
            "new-tailvision",
            0o755,
        );
        let out = Command::new("sh")
            .arg(script())
            .arg("root@board")
            .env_remove("TAILVISION_BIN")
            .env("TV_ROOT", self.root())
            .env("SSH", stubs.join("ssh"))
            .env("SCP", stubs.join("scp"))
            .env("CARGO_TARGET_DIR", &target)
            .env("CVI_STILL", self.dir.join("cvi-still"))
            .env(
                "PATH",
                format!("{}:{}", stubs.display(), std::env::var("PATH").unwrap()),
            )
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "install failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    fn init_orig_strays(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(self.root().join("etc/init.d"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with('S') && n.ends_with(".orig"))
            .collect();
        v.sort();
        v
    }
}

fn seed(fx: &Fixture) {
    let r = fx.root();
    for f in INITS {
        write(&r.join("etc/init.d").join(f), &format!("old-{f}"), 0o755);
    }
    write(&r.join("usr/bin/tailvision"), "old-tailvision", 0o755);
    write(&r.join("usr/bin/cvi-still"), "old-still", 0o755);
    write(
        &r.join("usr/share/cvi-still/imx708.regs"),
        "old-regs",
        0o644,
    );
}

#[test]
fn install_over_existing_keeps_init_backups_out_of_init_d() {
    let fx = Fixture::new("fresh");
    seed(&fx);
    fx.run();
    let r = fx.root();
    assert_eq!(fx.init_orig_strays(), Vec::<String>::new());
    for f in INITS {
        assert_eq!(
            fs::read_to_string(r.join("etc/init.d.orig").join(f)).unwrap(),
            format!("old-{f}")
        );
        assert_ne!(
            fs::read_to_string(r.join("etc/init.d").join(f)).unwrap(),
            format!("old-{f}")
        );
    }
    // Binary backups stay where other checks look for them.
    assert_eq!(
        fs::read_to_string(r.join("usr/bin/tailvision.orig")).unwrap(),
        "old-tailvision"
    );
    assert_eq!(
        fs::read_to_string(r.join("usr/bin/cvi-still.orig")).unwrap(),
        "old-still"
    );
    assert_eq!(
        fs::read_to_string(r.join("usr/share/cvi-still/imx708.regs.orig")).unwrap(),
        "old-regs"
    );
}

#[test]
fn old_init_d_orig_files_are_moved_and_reinstall_is_idempotent() {
    let fx = Fixture::new("legacy");
    seed(&fx);
    let r = fx.root();
    write(
        &r.join("etc/init.d/S96tailvision.orig"),
        "known-good-96",
        0o755,
    );
    write(
        &r.join("etc/init.d/S95tailscaled.orig"),
        "known-good-95",
        0o755,
    );
    fx.run();
    assert_eq!(fx.init_orig_strays(), Vec::<String>::new());
    // The earlier known-good backup wins over the current script.
    assert_eq!(
        fs::read_to_string(r.join("etc/init.d.orig/S96tailvision")).unwrap(),
        "known-good-96"
    );
    assert_eq!(
        fs::read_to_string(r.join("etc/init.d.orig/S95tailscaled")).unwrap(),
        "known-good-95"
    );
    // A second install changes nothing and leaves nothing behind.
    fx.run();
    assert_eq!(fx.init_orig_strays(), Vec::<String>::new());
    assert_eq!(
        fs::read_to_string(r.join("etc/init.d.orig/S96tailvision")).unwrap(),
        "known-good-96"
    );
    assert_eq!(
        fs::read_to_string(r.join("usr/bin/tailvision.orig")).unwrap(),
        "old-tailvision"
    );
}

#[test]
fn s25wifimod_is_patched_once_with_backup_outside_init_d() {
    let fx = Fixture::new("s25");
    seed(&fx);
    let stock = "#!/bin/sh\ncd /mnt/system/ko/\n\tinsmod 3rd/aic8800_fdrv.ko\n";
    let s25 = fx.root().join("etc/init.d/S25wifimod");
    write(&s25, stock, 0o755);
    fx.run();
    fx.run();
    let got = fs::read_to_string(&s25).unwrap();
    assert_eq!(got.matches("aicwf_dbg_level=1").count(), 1, "{got}");
    assert_eq!(
        fs::read_to_string(fx.root().join("etc/init.d.orig/S25wifimod")).unwrap(),
        stock
    );
    assert!(fx.init_orig_strays().is_empty());
}
