//! Host run of deploy/record-soak.sh with curl, ffprobe and ssh replaced by
//! stand-in scripts placed first on PATH. No unit or network is involved.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn stub(dir: &Path, name: &str, body: &str) {
    let p = dir.join(name);
    fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Env {
    dir: PathBuf,
}

impl Env {
    fn new(name: &str) -> Env {
        let dir = std::env::temp_dir().join(format!("record_soak_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::create_dir_all(dir.join("tmp")).unwrap();
        let bin = dir.join("bin");
        // curl: writes the -o file; fails on the run named in FAIL_RUN.
        stub(
            &bin,
            "curl",
            "n=$(cat \"$STATE/curl\" 2>/dev/null || echo 0); n=$((n+1)); echo $n > \"$STATE/curl\"\n\
             [ \"$n\" != \"${FAIL_RUN:-}\" ] || { echo 'curl: (22) 503' >&2; exit 22; }\n\
             while [ $# -gt 0 ]; do [ \"$1\" != -o ] || out=$2; shift; done\n\
             echo data > \"$out\"\n",
        );
        stub(
            &bin,
            "ffprobe",
            "echo codec_name=${CODEC:-h264}\necho duration=${DURATION:-10.04}\n",
        );
        // ssh: MemAvailable drops by MEM_STEP_KB per sample, disk by DISK_STEP_KB.
        stub(
            &bin,
            "ssh",
            "n=$(cat \"$STATE/ssh\" 2>/dev/null || echo 0); n=$((n+1)); echo $n > \"$STATE/ssh\"\n\
             echo \"$((60000 - n * ${MEM_STEP_KB:-0})) 12000 $((100000 + n * ${DISK_STEP_KB:-0}))\"\n",
        );
        Env { dir }
    }

    fn run(&self, args: &[&str], envs: &[(&str, &str)]) -> Output {
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut c = Command::new("sh");
        c.arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/deploy/record-soak.sh"
        ))
        .args(args)
        .env("PATH", path)
        .env("TMPDIR", self.dir.join("tmp"))
        .env("STATE", &self.dir);
        for (k, v) in envs {
            c.env(k, v);
        }
        c.output().unwrap()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

const BASE: &[&str] = &[
    "--url",
    "http://unit",
    "--key",
    "k",
    "--count",
    "3",
    "--seconds",
    "10",
];

fn with_ssh() -> Vec<&'static str> {
    let mut a = BASE.to_vec();
    a.extend(["--ssh", "root@unit"]);
    a
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn passing_soak() {
    let e = Env::new("pass");
    let o = e.run(&with_ssh(), &[("MEM_STEP_KB", "100")]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert_eq!(t.matches("PASS soak: run ").count(), 3, "{t}");
    assert!(!t.contains("FAIL"), "{t}");
    assert!(t.contains("PASS soak: memory"), "{t}");
    assert!(t.contains("PASS soak: disk"), "{t}");
    assert!(t.contains("PASS soak: downloads all 3"), "{t}");
    assert!(
        t.trim_end().ends_with("PASS soak: summary 3 run(s) ok"),
        "{t}"
    );
    // Temporary recordings are gone.
    assert_eq!(fs::read_dir(e.dir.join("tmp")).unwrap().count(), 0);
}

#[test]
fn memory_leak_fails() {
    let e = Env::new("leak");
    // One sample up front plus one per run: 3 intervals between the first and
    // last sample, 3 * 5 MB lost = 15 MB over the 8 MB limit.
    let o = e.run(&with_ssh(), &[("MEM_STEP_KB", "5120")]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("FAIL soak: memory"), "{t}");
    assert!(t.contains("FAIL soak: summary"), "{t}");
    // The runs themselves were fine.
    assert_eq!(t.matches("PASS soak: run ").count(), 3, "{t}");
}

#[test]
fn disk_growth_fails() {
    let e = Env::new("disk");
    let o = e.run(&with_ssh(), &[("DISK_STEP_KB", "51200")]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("FAIL soak: disk"), "{t}");
}

#[test]
fn failed_download_and_bad_probe_fail() {
    let e = Env::new("dl");
    let o = e.run(BASE, &[("FAIL_RUN", "2")]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("FAIL soak: run 2/3 download failed"), "{t}");
    assert!(t.contains("FAIL soak: downloads 1 of 3 failed"), "{t}");

    let o = e.run(BASE, &[("DURATION", "7.0")]);
    assert!(
        text(&o).contains("FAIL soak: run 1/3 duration=7.0s"),
        "{}",
        text(&o)
    );
    let o = e.run(BASE, &[("CODEC", "hevc")]);
    assert!(
        text(&o).contains("FAIL soak: run 1/3 codec=hevc"),
        "{}",
        text(&o)
    );
}

#[test]
fn help_and_usage_errors() {
    let e = Env::new("help");
    let o = e.run(&["--help"], &[]);
    assert!(o.status.success());
    assert!(text(&o).contains("--max-mem-drop-mb"));
    let o = e.run(&["--url", "http://unit"], &[]);
    assert_eq!(o.status.code(), Some(2));
}
