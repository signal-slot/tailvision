//! Runs deploy/lichee/S95tailscaled with /bin/sh against stub commands in a
//! temp dir. Nothing outside the temp dir is touched: the script's paths are
//! overridden through its environment variables, and `logger`,
//! `tailscale` and `sleep` are stubs found through PATH.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread::sleep;
use std::time::{Duration, Instant};

const SH: &str = "/bin/sh";
const BUSYBOX: &str = "/usr/bin/busybox";

// Appends its -t tag and each stdin line to $T/syslog, as "tag: line".
const LOGGER: &str = r#"#!/bin/sh
echo $$ >> "$T/loggers"
tag=
[ "$1" = -t ] && tag=$2
while IFS= read -r l; do echo "$tag: $l" >> "$T/syslog"; done
"#;

// Records its pid in $T/daemons, prints a line to stdout and one to stderr,
// exits on SIGTERM (after $T/slow-exit seconds
// if that file exists) unless $T/ignore-term exists.
const DAEMON: &str = r#"#!/bin/sh
echo $$ >> "$T/daemons"
echo hello-out
echo hello-err >&2
if [ -f "$T/ignore-term" ]; then trap '' TERM; else
    trap 'if [ -f "$T/slow-exit" ]; then /bin/sleep 0.5; fi; exit 0' TERM
fi
while :; do /bin/sleep 0.05 & wait $!; done
"#;

// Fails like a tailscale that cannot reach the control server yet; logs the
// pid of the loop that called it.
const TAILSCALE: &str = "#!/bin/sh\necho $PPID >> \"$T/up-callers\"\nexit 1\n";
const SLEEP: &str = "#!/bin/sh\nexec /bin/sleep 0.1\n";

/// Owns the rig directory from the moment it exists, so a panic while the
/// rig is still being built (a missing script, a failed write) does not leak
/// it. `Rig`'s own `Drop` runs first (it stops what the rig started), then
/// this removes the directory.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Rig {
    dir: PathBuf,
    /// Run the script as `busybox sh` with BusyBox applets on PATH, as on
    /// the board (where `sleep` is an ash builtin and PATH stubs are bypassed).
    busybox: bool,
    _dir_guard: TempDir,
}

fn script() -> PathBuf {
    paths::repo("deploy/lichee/S95tailscaled")
}

fn write_exec(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

impl Rig {
    /// None when /bin/sh is missing (test is skipped).
    fn new(name: &str) -> Option<Rig> {
        Self::make(name, false)
    }

    /// None when /usr/bin/busybox is missing (test is skipped).
    fn busybox(name: &str) -> Option<Rig> {
        Self::make(name, true)
    }

    fn make(name: &str, busybox: bool) -> Option<Rig> {
        if busybox && !Path::new(BUSYBOX).exists() {
            eprintln!("skipping: {BUSYBOX} missing");
            return None;
        }
        if !Path::new(SH).exists() {
            eprintln!("skipping: {SH} missing");
            return None;
        }
        let tag = if busybox { "bb" } else { "sh" };
        let dir = std::env::temp_dir().join(format!(
            "lichee_s95_{}_{}_{}",
            tag,
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let dir_guard = TempDir(dir.clone());
        for d in ["bin", "run", "state", "boot"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        // Every `sleep N` in the script goes through the stub in bin/ by its
        // path. A bare `sleep` is an ash builtin under BusyBox, so a PATH
        // stub alone would be bypassed there and the key loop would really
        // sleep its 15 s, never calling `tailscale up` inside the settle
        // window. deploy/ is read-only, so the copy is rewritten, not the
        // script.
        let text = fs::read_to_string(script()).unwrap();
        let mut copy = String::new();
        for l in text.lines() {
            match l.trim_start().strip_prefix("sleep ") {
                Some(_) => copy.push_str(&format!(
                    "{}\"$T/bin/sleep\"\n",
                    &l[..l.len() - l.trim_start().len()]
                )),
                None => {
                    copy.push_str(l);
                    copy.push('\n');
                }
            }
        }
        fs::write(dir.join("S95tailscaled"), copy).unwrap();
        if busybox {
            fs::create_dir_all(dir.join("bb")).unwrap();
            let list = Command::new(BUSYBOX).arg("--list").output().unwrap();
            for a in String::from_utf8_lossy(&list.stdout).lines() {
                let _ = std::os::unix::fs::symlink(BUSYBOX, dir.join("bb").join(a));
            }
        }
        write_exec(&dir.join("bin/logger"), LOGGER);
        write_exec(&dir.join("bin/tailscaled"), DAEMON);
        write_exec(&dir.join("bin/tailscale"), TAILSCALE);
        write_exec(&dir.join("bin/sleep"), SLEEP);
        Some(Rig {
            dir,
            busybox,
            _dir_guard: dir_guard,
        })
    }

    fn p(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    fn run(&self, arg: &str) -> Output {
        let path = if self.busybox {
            format!("{}:{}", self.p("bin").display(), self.p("bb").display())
        } else {
            format!("{}:/usr/bin:/bin", self.p("bin").display())
        };
        let mut cmd = if self.busybox {
            let mut c = Command::new(BUSYBOX);
            c.arg("sh");
            c
        } else {
            Command::new(SH)
        };
        cmd.arg(self.p("S95tailscaled"))
            .arg(arg)
            .env("PATH", path)
            .env("T", &self.dir)
            .env("DAEMON", self.p("bin/tailscaled"))
            .env("PIDFILE", self.p("run/tailscaled.pid"))
            .env("LOGGERPIDFILE", self.p("run/logger.pid"))
            .env("LOOPPIDFILE", self.p("run/tailscale-up.pid"))
            .env("STATE_DIR", self.p("state"))
            .env("RUN_DIR", self.p("run/tailscale"))
            .env("AUTHKEY", self.p("boot/tailscale-authkey"))
            .env("STOP_WAIT", "5")
            .output()
            .unwrap()
    }

    fn ok(&self, arg: &str) {
        let o = self.run(arg);
        assert!(o.status.success(), "{arg}: {o:?}");
    }

    fn key(&self) {
        fs::write(self.p("boot/tailscale-authkey"), "tskey-abc\n").unwrap();
    }

    fn lines(&self, f: &str) -> Vec<String> {
        fs::read_to_string(self.p(f))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    fn alive(pid: &str) -> bool {
        Path::new(&format!("/proc/{pid}")).exists()
            && !fs::read_to_string(format!("/proc/{pid}/stat"))
                .map(|s| s.contains(") Z"))
                .unwrap_or(true)
    }

    fn live_daemons(&self) -> usize {
        self.lines("daemons")
            .iter()
            .filter(|p| Self::alive(p))
            .count()
    }

    /// Distinct loops that called `tailscale up` within a settle window.
    fn up_callers(&self) -> usize {
        sleep(Duration::from_millis(600));
        let _ = fs::remove_file(self.p("up-callers"));
        sleep(Duration::from_millis(600));
        let mut v = self.lines("up-callers");
        v.sort();
        v.dedup();
        v.len()
    }

    fn wait_daemon(&self) {
        let t = Instant::now();
        while self.lines("daemons").is_empty() && t.elapsed() < Duration::from_secs(5) {
            sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        for p in self.lines("daemons") {
            let _ = Command::new("kill")
                .args(["-9", &p])
                .stderr(std::process::Stdio::null())
                .status();
        }
        for p in self.lines("loggers") {
            let _ = Command::new("kill")
                .args(["-9", &p])
                .stderr(std::process::Stdio::null())
                .status();
        }
        if let Ok(p) = fs::read_to_string(self.p("run/tailscale-up.pid")) {
            let _ = Command::new("kill")
                .args(["-9", p.trim()])
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
}

#[test]
fn start_twice_runs_one_daemon_and_one_key_loop() {
    if let Some(r) = Rig::new("twice") {
        start_twice(&r);
    }
}

#[test]
fn start_twice_runs_one_daemon_and_one_key_loop_under_busybox() {
    if let Some(r) = Rig::busybox("twice") {
        start_twice(&r);
    }
}

fn start_twice(r: &Rig) {
    r.key();
    r.run("start");
    r.wait_daemon();
    r.run("start");
    sleep(Duration::from_millis(300));
    assert_eq!(r.live_daemons(), 1);
    assert_eq!(r.up_callers(), 1, "second start stacked another key loop");
    r.ok("stop");
}

#[test]
fn stop_when_not_running_succeeds() {
    let Some(r) = Rig::new("notrunning") else {
        return;
    };
    r.ok("stop");
    assert!(!r.p("run/tailscaled.pid").exists());
}

#[test]
fn stale_pidfile_is_cleared_by_stop_and_ignored_by_start() {
    let Some(r) = Rig::new("stale") else { return };
    fs::write(r.p("run/tailscaled.pid"), "999999\n").unwrap();
    r.ok("stop");
    assert!(!r.p("run/tailscaled.pid").exists());
    fs::write(r.p("run/tailscaled.pid"), "999999\n").unwrap();
    r.ok("start");
    r.wait_daemon();
    assert_eq!(r.live_daemons(), 1);
    r.ok("stop");
    assert_eq!(r.live_daemons(), 0);
}

#[test]
fn stop_returns_only_after_the_daemon_is_gone() {
    let Some(r) = Rig::new("waits") else { return };
    fs::write(r.p("slow-exit"), "").unwrap();
    r.ok("start");
    r.wait_daemon();
    r.ok("stop");
    assert_eq!(r.live_daemons(), 0, "stop returned while tailscaled lived");
}

#[test]
fn stop_kills_a_daemon_that_ignores_sigterm() {
    let Some(r) = Rig::new("ignore") else { return };
    fs::write(r.p("ignore-term"), "").unwrap();
    r.ok("start");
    r.wait_daemon();
    sleep(Duration::from_millis(200));
    r.ok("stop");
    sleep(Duration::from_millis(200));
    assert_eq!(r.live_daemons(), 0);
    assert!(!r.p("run/tailscaled.pid").exists());
}

#[test]
fn stop_ends_the_key_loop() {
    let Some(r) = Rig::new("loopstop") else {
        return;
    };
    r.key();
    r.ok("start");
    r.wait_daemon();
    r.ok("stop");
    assert_eq!(r.up_callers(), 0, "key loop survived stop");
}

#[test]
fn twenty_restarts_leave_one_daemon_and_one_loop() {
    if let Some(r) = Rig::new("restart20") {
        twenty_restarts(&r);
    }
}

#[test]
fn twenty_restarts_leave_one_daemon_and_one_loop_under_busybox() {
    if let Some(r) = Rig::busybox("restart20") {
        twenty_restarts(&r);
    }
}

fn twenty_restarts(r: &Rig) {
    r.key();
    r.ok("start");
    for _ in 0..20 {
        r.ok("restart");
        sleep(Duration::from_millis(100));
        // the old daemon is gone by the time restart returns
        assert!(r.live_daemons() <= 1, "overlapping daemons");
    }
    assert_eq!(r.live_daemons(), 1);
    assert_eq!(r.up_callers(), 1, "key loops stacked up across restarts");
    r.ok("stop");
    assert_eq!(r.live_daemons(), 0);
}

#[test]
fn bad_argument_prints_usage_and_fails() {
    let Some(r) = Rig::new("usage") else { return };
    let o = r.run("bogus");
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stdout).contains("Usage:"));
}

#[test]
fn output_reaches_syslog_with_the_tailscaled_tag() {
    let Some(r) = Rig::new("syslog") else { return };
    r.ok("start");
    r.wait_daemon();
    sleep(Duration::from_millis(500));
    let log = r.lines("syslog");
    assert!(
        log.contains(&"tailscaled: hello-out".to_string()),
        "{log:?}"
    );
    assert!(
        log.contains(&"tailscaled: hello-err".to_string()),
        "{log:?}"
    );
    r.ok("stop");
}

#[test]
fn pidfile_names_the_daemon_itself() {
    let Some(r) = Rig::new("pidfile") else { return };
    r.ok("start");
    r.wait_daemon();
    let pid = fs::read_to_string(r.p("run/tailscaled.pid")).unwrap();
    assert_eq!(vec![pid.trim().to_string()], r.lines("daemons"));
    r.ok("stop");
}

#[test]
fn stop_leaves_no_logger_behind() {
    let Some(r) = Rig::new("nologger") else {
        return;
    };
    r.ok("start");
    r.wait_daemon();
    sleep(Duration::from_millis(300));
    r.ok("stop");
    let n = r.lines("loggers").iter().filter(|p| Rig::alive(p)).count();
    assert_eq!(n, 0, "logger survived stop");
}

#[test]
fn restarts_do_not_stack_loggers() {
    let Some(r) = Rig::new("loggers") else { return };
    r.ok("start");
    for _ in 0..20 {
        r.ok("restart");
    }
    sleep(Duration::from_millis(300));
    let n = r.lines("loggers").iter().filter(|p| Rig::alive(p)).count();
    assert_eq!(n, 1, "loggers stacked up");
    r.ok("stop");
    let n = r.lines("loggers").iter().filter(|p| Rig::alive(p)).count();
    assert_eq!(n, 0);
}

/// Regression test for a395f9b (sleep stub under BusyBox ash). Runs the rig's
/// script copy by hand with `/usr/bin/busybox sh` and a PATH of BusyBox
/// applet symlinks (where `sleep` is an ash builtin) behind the stub dir, and
/// asserts the key loop retries `tailscale up` within seconds: the stub's
/// 0.1 s is honoured, not the script's real `sleep 15`. Uses only helpers
/// that exist before and after the fix, so it can be run against the
/// pre-fix file.
#[test]
fn key_loop_retries_at_stub_speed_under_busybox_ash() {
    const BB: &str = "/usr/bin/busybox";
    if !Path::new(BB).exists() {
        eprintln!("busybox missing: skipped");
        return;
    }
    let Some(r) = Rig::new("bbsleep") else { return };
    let applets = r.p("applets");
    fs::create_dir_all(&applets).unwrap();
    let list = Command::new(BB).arg("--list").output().unwrap();
    for a in String::from_utf8_lossy(&list.stdout).lines() {
        let _ = std::os::unix::fs::symlink(BB, applets.join(a));
    }
    r.key();
    let path = format!("{}:{}", r.p("bin").display(), applets.display());
    let o = Command::new(BB)
        .args(["sh"])
        .arg(r.p("S95tailscaled"))
        .arg("start")
        .env("PATH", path)
        .env("T", &r.dir)
        .env("DAEMON", r.p("bin/tailscaled"))
        .env("PIDFILE", r.p("run/tailscaled.pid"))
        .env("LOGGERPIDFILE", r.p("run/logger.pid"))
        .env("LOOPPIDFILE", r.p("run/tailscale-up.pid"))
        .env("STATE_DIR", r.p("state"))
        .env("RUN_DIR", r.p("run/tailscale"))
        .env("AUTHKEY", r.p("boot/tailscale-authkey"))
        .env("STOP_WAIT", "5")
        .output()
        .unwrap();
    assert!(o.status.success(), "start: {o:?}");
    let t = Instant::now();
    while r.lines("up-callers").len() < 3 && t.elapsed() < Duration::from_secs(4) {
        sleep(Duration::from_millis(50));
    }
    let n = r.lines("up-callers").len();
    r.ok("stop");
    assert!(
        n >= 3,
        "only {n} `tailscale up` calls in 4 s: the sleep stub was bypassed (ash builtin sleep)"
    );
}
