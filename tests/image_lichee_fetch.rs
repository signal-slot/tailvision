//! Offline tests of lichee/fetch-sdk.sh's cache and download checks.
//!
//! The script runs with logging stubs for git, curl, sfdisk and debugfs first
//! on PATH (tar is the host's own), so no network is used and nothing outside
//! a per-test temporary directory is written.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const GCC: &str = "host-tools/gcc/riscv64-linux-musl-x86_64/bin/riscv64-unknown-linux-musl-gcc";
const DEF_IMG: &str = "2026-11-09-10-23-a4d862";

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Env {
    root: PathBuf,
    cache: PathBuf,
    bin: PathBuf,
    log: PathBuf,
}

fn write_exec(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// fetch-sdk.sh unpacks with `tar xJf`, which BusyBox tar lacks. True when
/// the tar on PATH can read a tar.xz that way.
fn tar_reads_xz() -> bool {
    let dir = std::env::temp_dir().join(format!("lichee-fetch-probe-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let ok = Command::new("sh")
        .arg("-c")
        .arg("echo x > f && tar cf - f | xz -c > a.tar.xz && rm f && tar xJf a.tar.xz && [ -f f ]")
        .current_dir(&dir)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let _ = fs::remove_dir_all(&dir);
    ok
}

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

impl Env {
    fn new() -> Env {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("tv-lichee-fetch-{}-{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&root);
        let bin = root.join("bin");
        let cache = root.join("cache");
        fs::create_dir_all(&bin).unwrap();
        let log = root.join("calls.log");
        fs::write(&log, "").unwrap();
        // git: log; on "clone" create what the real clone would have given.
        write_exec(
            &bin.join("git"),
            r#"#!/bin/sh
echo "git $*" >> "$STUB_LOG"
[ "$1" = clone ] || exit 0
for a; do dest=$a; done
case "$*" in
*host-tools*)
    mkdir -p "$dest/gcc/riscv64-linux-musl-x86_64/bin"
    : > "$dest/gcc/riscv64-linux-musl-x86_64/bin/riscv64-unknown-linux-musl-gcc"
    chmod +x "$dest/gcc/riscv64-linux-musl-x86_64/bin/riscv64-unknown-linux-musl-gcc" ;;
*) mkdir -p "$dest/middleware/v2/include" ;;
esac
"#,
        );
        // curl: log; write $STUB_ARCHIVE (or junk) to the -o file.
        write_exec(
            &bin.join("curl"),
            r#"#!/bin/sh
echo "curl $*" >> "$STUB_LOG"
while [ $# -gt 0 ]; do
    [ "$1" = -o ] && { out=$2; shift; }
    shift
done
if [ -n "${STUB_ARCHIVE:-}" ]; then cp "$STUB_ARCHIVE" "$out"; else echo junk > "$out"; fi
"#,
        );
        // Real names look like "x.img2 : start=..."; make the stub match.
        write_exec(
            &bin.join("sfdisk"),
            r#"#!/bin/sh
echo "sfdisk $*" >> "$STUB_LOG"
echo "label: dos"
echo "x.img1 : start=        1000, size=      100, type=83"
echo "x.img2 : start=        2048, size=      100000, type=83"
"#,
        );
        // debugfs: log; "rdump SRC DESTDIR" makes DESTDIR/lib/libisp.so.
        write_exec(
            &bin.join("debugfs"),
            r#"#!/bin/sh
echo "debugfs $*" >> "$STUB_LOG"
set -- $2
mkdir -p "$3/lib"
: > "$3/lib/libisp.so"
"#,
        );
        Env {
            root,
            cache,
            bin,
            log,
        }
    }

    fn full_cache(&self, img: &str) {
        let gcc = self.cache.join(GCC);
        fs::create_dir_all(gcc.parent().unwrap()).unwrap();
        write_exec(&gcc, "");
        fs::create_dir_all(self.cache.join("sdk/middleware/v2/include")).unwrap();
        fs::create_dir_all(self.cache.join("image")).unwrap();
        fs::write(self.cache.join(format!("image/{img}.img")), "").unwrap();
        fs::create_dir_all(self.cache.join("sysroot/lib")).unwrap();
        fs::write(self.cache.join("sysroot/lib/libisp.so"), "").unwrap();
    }

    /// A tar.xz holding the named files, for the curl stub to hand out.
    fn archive(&self, files: &[&str]) -> PathBuf {
        let src = self.root.join("arc-src");
        fs::create_dir_all(&src).unwrap();
        for f in files {
            fs::write(src.join(f), "img").unwrap();
        }
        let out = self.root.join("fake.tar.xz");
        // `tar cf - | xz`: BusyBox tar has no -J, so compress in a separate step.
        let mut tar = Command::new("tar")
            .arg("cf")
            .arg("-")
            .arg("-C")
            .arg(&src)
            .args(files)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let st = Command::new("xz")
            .arg("-c")
            .stdin(tar.stdout.take().unwrap())
            .stdout(fs::File::create(&out).unwrap())
            .status()
            .unwrap();
        assert!(st.success());
        assert!(tar.wait().unwrap().success());
        out
    }

    fn run(&self, extra: &[(&str, &Path)], vars: &[(&str, &str)]) -> Output {
        let path = format!(
            "{}:{}",
            self.bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut c = Command::new("sh");
        c.arg(paths::repo("lichee/fetch-sdk.sh"))
            .env("PATH", path)
            .env("LICHEE_CACHE", &self.cache)
            .env("STUB_LOG", &self.log)
            .env_remove("STUB_ARCHIVE")
            .env_remove("LICHEE_RELEASE")
            .env_remove("LICHEE_IMAGE");
        for (k, v) in extra {
            c.env(k, v);
        }
        for (k, v) in vars {
            c.env(k, v);
        }
        c.output().unwrap()
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(&self.log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn full_cache_is_a_no_op_twice() {
    let e = Env::new();
    e.full_cache(DEF_IMG);
    for _ in 0..2 {
        let o = e.run(&[], &[]);
        assert!(o.status.success(), "{}", err(&o));
        assert!(out(&o).contains("ready:"), "{}", out(&o));
        assert!(!out(&o).contains(">>"));
    }
    assert!(e.calls().is_empty(), "{:?}", e.calls());
}

#[test]
fn empty_cache_fetches_everything_then_second_run_is_a_no_op() {
    if !have("xz") || !tar_reads_xz() {
        eprintln!("xz or tar -J missing: skipped");
        return;
    }
    let e = Env::new();
    let arc = e.archive(&[&format!("{DEF_IMG}.img")]);
    let o = e.run(&[("STUB_ARCHIVE", &arc)], &[]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("ready:"));
    let calls = e.calls();
    let has = |s: &str| calls.iter().any(|c| c.contains(s));
    assert!(has("git clone") && has("https://github.com/sophgo/host-tools.git"));
    assert!(has("https://github.com/sipeed/LicheeRV-Nano-Build.git"));
    assert!(has("sparse-checkout set gcc/riscv64-linux-musl-x86_64"));
    assert!(has(&format!(
        "curl -L --progress-bar -o {}/image/{DEF_IMG}.tar.xz https://github.com/sipeed/LicheeRV-Nano-Build/releases/download/20261109/{DEF_IMG}.tar.xz",
        e.cache.display()
    )));
    assert!(has("sfdisk -d"));
    assert!(has("debugfs -R rdump /mnt/system/usr/lib"));
    assert!(has("?offset=1048576"), "2048 sectors * 512: {calls:?}");
    assert!(e.cache.join("sysroot/lib/libisp.so").exists());
    // Second run changes nothing and calls nothing.
    let n = calls.len();
    let o = e.run(&[], &[]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(e.calls().len(), n);
}

#[test]
fn archive_without_an_img_fails() {
    if !have("xz") || !tar_reads_xz() {
        eprintln!("xz or tar -J missing: skipped");
        return;
    }
    let e = Env::new();
    e.full_cache(DEF_IMG);
    fs::remove_file(e.cache.join(format!("image/{DEF_IMG}.img"))).unwrap();
    let arc = e.archive(&["readme.txt"]);
    let o = e.run(&[("STUB_ARCHIVE", &arc)], &[]);
    assert!(!o.status.success());
    assert!(
        err(&o).contains("no ") && err(&o).contains("in the archive"),
        "{}",
        err(&o)
    );
    assert!(!out(&o).contains("ready:"));
}

#[test]
fn release_and_image_overrides_change_url_and_file() {
    if !have("xz") || !tar_reads_xz() {
        eprintln!("xz or tar -J missing: skipped");
        return;
    }
    let e = Env::new();
    e.full_cache(DEF_IMG);
    let arc = e.archive(&["custom.img"]);
    let o = e.run(
        &[("STUB_ARCHIVE", &arc)],
        &[("LICHEE_RELEASE", "20270101"), ("LICHEE_IMAGE", "custom")],
    );
    assert!(o.status.success(), "{}", err(&o));
    let calls = e.calls();
    assert!(
        calls
            .iter()
            .any(|c| c.contains("releases/download/20270101/custom.tar.xz")
                && c.contains("image/custom.tar.xz")),
        "{calls:?}"
    );
    assert!(calls.iter().all(|c| !c.contains("20261109")));
    assert!(e.cache.join("image/custom.img").exists());
}

/// Current behaviour: a half-downloaded .tar.xz is kept, curl is not called
/// again, tar fails, and the run fails -- and so does every later run.
#[test]
fn half_downloaded_tarball_is_kept_and_fails() {
    if !have("xz") {
        eprintln!("xz missing: skipped");
        return;
    }
    let e = Env::new();
    e.full_cache(DEF_IMG);
    fs::remove_file(e.cache.join(format!("image/{DEF_IMG}.img"))).unwrap();
    let xz = e.cache.join(format!("image/{DEF_IMG}.tar.xz"));
    fs::write(&xz, "half a do").unwrap();
    for _ in 0..2 {
        let o = e.run(&[], &[]);
        assert!(!o.status.success());
        assert!(!out(&o).contains("ready:"));
    }
    assert!(e.calls().is_empty(), "curl was not retried");
    assert!(xz.exists(), "the bad file is still there");
}

/// Desired behaviour (fault, handoff to plan #714: lichee/fetch-sdk.sh should
/// drop a tar.xz that tar cannot read, or download to a temporary name and
/// rename). Fails today.
#[test]
#[ignore = "fetch-sdk.sh keeps a corrupt tar.xz; fix belongs to plan #714"]
fn corrupt_tarball_is_downloaded_again() {
    if !have("xz") {
        return;
    }
    let e = Env::new();
    e.full_cache(DEF_IMG);
    fs::remove_file(e.cache.join(format!("image/{DEF_IMG}.img"))).unwrap();
    fs::write(e.cache.join(format!("image/{DEF_IMG}.tar.xz")), "half a do").unwrap();
    let arc = e.archive(&[&format!("{DEF_IMG}.img")]);
    let o = e.run(&[("STUB_ARCHIVE", &arc)], &[]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(e.calls().iter().any(|c| c.starts_with("curl")));
}

/// Reads the fixture back without `-J`: `xz -dc | tar xf -`. Returns the
/// member names. Runs under whatever PATH the process has.
fn fixture_members(archive: &Path) -> Vec<String> {
    let mut xz = Command::new("xz")
        .arg("-dc")
        .arg(archive)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let out = Command::new("tar")
        .arg("tf")
        .arg("-")
        .stdin(xz.stdout.take().unwrap())
        .output()
        .unwrap();
    assert!(xz.wait().unwrap().success(), "xz -dc failed");
    assert!(out.status.success(), "tar tf - failed");
    let mut v: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim_start_matches("./").to_string())
        .collect();
    v.sort();
    v
}

/// The fixture builder must work with the PATH's tar. Run directly this is
/// a plain check; `fixture_builds_when_tar_rejects_j` re-runs it with a
/// board-like tar first on PATH.
#[test]
fn fixture_builds_and_reads_back() {
    if !have("xz") {
        eprintln!("xz missing: skipped");
        return;
    }
    let e = Env::new();
    let a = e.archive(&["a.img", "b.img"]);
    assert_eq!(fixture_members(&a), ["a.img", "b.img"]);
}

/// Regression for ef6c1d1: the tar.xz fixture was built with `tar cJf`,
/// which BusyBox tar on the LicheeRV board rejects. Re-runs the builder test
/// in a child process whose PATH starts with a `tar` that is BusyBox's (when
/// /usr/bin/busybox exists) and refuses -J.
#[test]
fn fixture_builds_when_tar_rejects_j() {
    if !have("xz") {
        eprintln!("xz missing: skipped");
        return;
    }
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("tv-lichee-fetch-nj-{}-{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let real = if Path::new("/usr/bin/busybox").exists() {
        "/usr/bin/busybox tar"
    } else {
        "tar"
    };
    // Look at the first option word like BusyBox on the board would for a
    // build without FEATURE_TAR_J: any J in it is an invalid option.
    let tar = dir.join("tar");
    write_exec(
        &tar,
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n*J*) echo \"tar: invalid option -- 'J'\" >&2; exit 1;;\nesac\n\
             PATH=${{TV_REAL_PATH}} exec {real} \"$@\"\n"
        ),
    );
    let real_path = std::env::var("PATH").unwrap_or_default();
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "fixture_builds_and_reads_back", "--nocapture"])
        .env("PATH", format!("{}:{}", dir.display(), real_path))
        .env("TV_REAL_PATH", &real_path)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "fixture build failed with a tar that rejects -J:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "child test did not run"
    );
}
