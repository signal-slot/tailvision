//! deploy/lichee/patch-s25wifimod adds aicwf_dbg_level to S25wifimod's insmod.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn script() -> String {
    paths::repo("deploy/lichee/patch-s25wifimod")
        .to_string_lossy()
        .into_owned()
}

const S25: &str = "#!/bin/sh\nif [ \"$1\" = \"start\" ]\nthen\n\t. /etc/profile\n\tprintf \"load wifi kernel module: \"\n\tcd /mnt/system/ko/\n\tinsmod cfg80211.ko\n\tinsmod 3rd/aic8800_bsp.ko\n\tinsmod 3rd/aic8800_fdrv.ko\n\tinsmod 3rd/8733bs.ko\n\techo \"OK\"\n\texit 0\nfi\n";

/// Removes the directory when dropped, also when a test panics early.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tmp(name: &str) -> TempDir {
    let d = std::env::temp_dir().join(format!("tv-s25-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let guard = TempDir(d);
    fs::create_dir_all(guard.0.join("etc")).unwrap();
    guard
}

fn fixture(name: &str, text: &str) -> (TempDir, PathBuf) {
    let d = tmp(name);
    let f = d.0.join("etc/S25wifimod");
    fs::write(&f, text).unwrap();
    fs::set_permissions(&f, fs::Permissions::from_mode(0o755)).unwrap();
    (d, f)
}

fn run(f: &Path, level: Option<&str>, env: Option<&str>) -> Output {
    let mut c = Command::new("/bin/sh");
    c.arg(script()).arg(f).env_remove("TAILVISION_AIC_DBG");
    if let Some(l) = level {
        c.arg(l);
    }
    if let Some(e) = env {
        c.env("TAILVISION_AIC_DBG", e);
    }
    let o = c.output().unwrap();
    assert!(o.status.success(), "{o:?}");
    o
}

fn lines_except_fdrv(s: &str) -> Vec<&str> {
    s.lines().filter(|l| !l.contains("aic8800_fdrv")).collect()
}

fn fdrv_line(s: &str) -> &str {
    s.lines().find(|l| l.contains("aic8800_fdrv")).unwrap()
}

#[test]
fn patches_only_the_fdrv_line() {
    let (_d, f) = fixture("patch", S25);
    run(&f, None, None);
    let out = fs::read_to_string(&f).unwrap();
    assert_eq!(
        fdrv_line(&out),
        "\tinsmod 3rd/aic8800_fdrv.ko aicwf_dbg_level=1"
    );
    assert_eq!(out.matches("aicwf_dbg_level").count(), 1);
    assert_eq!(lines_except_fdrv(&out), lines_except_fdrv(S25));
    assert_eq!(out.lines().count(), S25.lines().count());
}

#[test]
fn rerun_is_a_noop() {
    let (_d, f) = fixture("idem", S25);
    run(&f, None, None);
    let once = fs::read(&f).unwrap();
    run(&f, None, None);
    assert_eq!(fs::read(&f).unwrap(), once);
}

#[test]
fn level_argument_and_env() {
    let (_d, f) = fixture("lvl", S25);
    run(&f, Some("5"), None);
    assert!(fdrv_line(&fs::read_to_string(&f).unwrap()).ends_with(" aicwf_dbg_level=5"));
    let (_d2, g) = fixture("env", S25);
    run(&g, None, Some("4"));
    assert!(fdrv_line(&fs::read_to_string(&g).unwrap()).ends_with(" aicwf_dbg_level=4"));
    // an explicit argument wins over the environment
    let (_d3, h) = fixture("both", S25);
    run(&h, Some("6"), Some("4"));
    assert!(fdrv_line(&fs::read_to_string(&h).unwrap()).ends_with(" aicwf_dbg_level=6"));
}

#[test]
fn existing_level_is_replaced_not_duplicated() {
    let text = S25.replace("aic8800_fdrv.ko", "aic8800_fdrv.ko aicwf_dbg_level=7 foo=1");
    let (_d, f) = fixture("exist", &text);
    run(&f, None, None);
    let out = fs::read_to_string(&f).unwrap();
    assert_eq!(out.matches("aicwf_dbg_level").count(), 1);
    assert!(fdrv_line(&out).contains("aicwf_dbg_level=1"));
    assert!(fdrv_line(&out).contains("foo=1"));
    assert!(!out.contains("=7"));
    assert_eq!(lines_except_fdrv(&out), lines_except_fdrv(S25));
    let once = fs::read(&f).unwrap();
    run(&f, None, None);
    assert_eq!(fs::read(&f).unwrap(), once);
}

#[test]
fn absolute_path_and_other_args() {
    let text = S25.replace(
        "3rd/aic8800_fdrv.ko",
        "/mnt/system/ko/3rd/aic8800_fdrv.ko  x=1  ",
    );
    let (_d, f) = fixture("abs", &text);
    run(&f, None, None);
    assert_eq!(
        fdrv_line(&fs::read_to_string(&f).unwrap()),
        "\tinsmod /mnt/system/ko/3rd/aic8800_fdrv.ko  x=1 aicwf_dbg_level=1"
    );
}

#[test]
fn no_match_is_unchanged() {
    let text = S25.replace("aic8800_fdrv", "other");
    let (_d, f) = fixture("nomatch", &text);
    let o = run(&f, None, None);
    assert_eq!(fs::read_to_string(&f).unwrap(), text);
    assert!(!o.stderr.is_empty());
}

#[test]
fn missing_file_exits_zero() {
    let d = tmp("missing");
    let f = d.0.join("etc/nope");
    let o = run(&f, None, None);
    assert!(!f.exists());
    assert!(!o.stderr.is_empty());
}

#[test]
fn mode_kept_and_no_new_files() {
    let (_d, f) = fixture("mode", S25);
    fs::set_permissions(&f, fs::Permissions::from_mode(0o750)).unwrap();
    run(&f, None, None);
    assert_eq!(
        fs::metadata(&f).unwrap().permissions().mode() & 0o7777,
        0o750
    );
    let names: Vec<_> = fs::read_dir(f.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["S25wifimod"]);
}

#[test]
fn script_header_and_git_mode() {
    let text = fs::read_to_string(script()).unwrap();
    assert!(text.starts_with("#!/bin/sh\n# SPDX-License-Identifier: MIT\n"));
    if !paths::repo_root().join(".git").exists() {
        // A shipped subset (board run) has no git index: check the file mode.
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(script()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755, "file mode: {mode:o}");
        return;
    }
    let o = Command::new("git")
        .args(["ls-files", "-s", "deploy/lichee/patch-s25wifimod"])
        .current_dir(paths::repo_root())
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(s.starts_with("100755 "), "git mode: {s:?}");
}

/// What install-lichee.sh and build-image-lichee.sh do: pass 1 explicitly.
/// A stock line already carrying level 3 ends with exactly one level 1, even
/// with a numeric TAILVISION_AIC_DBG in the environment; a second run changes
/// nothing; a file without the fdrv insmod line is left byte for byte.
#[test]
fn explicit_level_1_upgrades_a_level_3_once() {
    let text = S25.replace("aic8800_fdrv.ko", "aic8800_fdrv.ko aicwf_dbg_level=3");
    let (_d, f) = fixture("up3", &text);
    run(&f, Some("1"), Some("3"));
    let once = fs::read_to_string(&f).unwrap();
    assert_eq!(
        fdrv_line(&once),
        "\tinsmod 3rd/aic8800_fdrv.ko aicwf_dbg_level=1"
    );
    assert_eq!(once.matches("aicwf_dbg_level=").count(), 1);
    assert_eq!(lines_except_fdrv(&once), lines_except_fdrv(S25));
    run(&f, Some("1"), None);
    assert_eq!(fs::read_to_string(&f).unwrap(), once);

    let other = S25.replace("\tinsmod 3rd/aic8800_fdrv.ko\n", "");
    let (_e, g) = fixture("nofdrv1", &other);
    run(&g, Some("1"), None);
    assert_eq!(fs::read_to_string(&g).unwrap(), other);
}
