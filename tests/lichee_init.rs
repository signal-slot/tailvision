//! Runs deploy/lichee/S96tailvision with /bin/sh against stub programs.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn script() -> String {
    paths::repo("deploy/lichee/S96tailvision")
        .to_string_lossy()
        .into_owned()
}

const KILLALL: &str = r#"#!/bin/sh
sig=TERM
[ "$1" = -9 ] && { sig=KILL; shift; }
rc=1
for d in /proc/[0-9]*; do
    p=${d#/proc/}
    [ "$p" = "$$" ] && continue
    read -r c < "$d/comm" 2>/dev/null || continue
    [ "$c" = "$1" ] || continue
    # only processes the rig started: their environment names this STUB_DIR
    tr '\0' '\n' < "$d/environ" 2>/dev/null | grep -qxF "STUB_DIR=$STUB_DIR" || continue
    kill -$sig "$p" 2>/dev/null && rc=0
done
exit $rc
"#;

const PIDOF: &str = r#"#!/bin/sh
rc=1
for d in /proc/[0-9]*; do
    p=${d#/proc/}
    [ "$p" = "$$" ] && continue
    read -r c < "$d/comm" 2>/dev/null || continue
    [ "$c" = "$1" ] || continue
    # only processes the rig started: their environment names this STUB_DIR
    tr '\0' '\n' < "$d/environ" 2>/dev/null | grep -qxF "STUB_DIR=$STUB_DIR" || continue
    read -r _ _ st _ < "$d/stat" 2>/dev/null
    [ "$st" = Z ] && continue
    echo "$p"; rc=0
done
exit $rc
"#;

// BusyBox without the usleep applet.
const USLEEP: &str = "#!/bin/sh\necho 'usleep: not found' >&2\nexit 127\n";

const LOGGER: &str = "#!/bin/sh\nwhile IFS= read -r l; do echo \"$*: $l\" >> \"$STUB_LOG\"; done\n\
                      echo \"logger-args: $*\" >> \"$STUB_LOG.args\"\n";

// FAKE_IGNORE_TERM=1 ignores TERM; otherwise TERM exits after FAKE_TERM_DELAY s
// and leaves $RUN/clean. FAKE_CVI=1 starts a capture child.
const TAILVISION: &str = r#"#!/bin/sh
echo started
uptime_cs() { read -r up _ < /proc/uptime; echo "${up%.*}${up#*.}"; }
term_wait() {
    end=$(( $(uptime_cs) + ${FAKE_TERM_DELAY:-0} * 100 ))
    while [ "$(uptime_cs)" -lt "$end" ]; do sleep 0.05; done
}
if [ "$FAKE_CVI" = 1 ]; then
    "$STUB_DIR/cvi-still" </dev/null &
fi
if [ "$FAKE_USB_DNSMASQ" = 1 ]; then
    "$STUB_DIR/dnsmasq" </dev/null >/dev/null 2>&1 &
fi
if [ "$FAKE_IGNORE_TERM" = 1 ]; then
    trap '' TERM
else
    # A bare `sleep` can return early (BusyBox ash: SIGCHLD from the loop's
    # sleep), so wait until /proc/uptime says the delay has really passed.
    trap 'term_wait; touch "$STUB_DIR/clean"; exit 0' TERM
fi
while :; do sleep 1 & wait $!; done
"#;

const CVI_STILL: &str = r#"#!/bin/sh
[ "$FAKE_CVI_IGNORE_TERM" = 1 ] && trap '' TERM
while :; do sleep 1 & wait $!; done
"#;

// Like the USB gadget's dnsmasq: stops a previous one named by the pid file
// (as wpa.rs does), then runs on its own, writing its pid file.
const DNSMASQ: &str = r#"#!/bin/sh
f="$STUB_DIR/usb.pid"
[ -f "$f" ] && kill "$(cat "$f")" 2>/dev/null
echo $$ > "$f"
while :; do sleep 1 & wait $!; done
"#;

// killall/pidof work by process name, so the tests must not overlap.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
    _lock: std::sync::MutexGuard<'static, ()>,
    dir: PathBuf,
    stub: PathBuf,
    run: PathBuf,
    aic: PathBuf,
    env: Vec<(String, String)>,
    bb: Option<PathBuf>,
    _dir_guard: TempDir,
}

fn write_exec(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn busybox_bin() -> Option<&'static str> {
    ["/usr/bin/busybox", "/bin/busybox"]
        .into_iter()
        .find(|p| Path::new(p).exists())
}

/// With TAILVISION_TEST_BUSYBOX=1 (or `force`): a directory of symlinks to every BusyBox
/// applet (argv[0] dispatch, `sh` is ash), to be the only PATH entry.
fn busybox_dir(dir: &Path, force: bool) -> Option<PathBuf> {
    if !force && std::env::var_os("TAILVISION_TEST_BUSYBOX").is_none_or(|v| v != "1") {
        return None;
    }
    let busybox = busybox_bin().expect("a BusyBox rig needs a busybox binary");
    let out = Command::new(busybox).arg("--list").output().unwrap();
    let bb = dir.join("bb");
    fs::create_dir_all(&bb).unwrap();
    for applet in String::from_utf8_lossy(&out.stdout).lines() {
        std::os::unix::fs::symlink(busybox, bb.join(applet)).unwrap();
    }
    Some(bb)
}

/// Points a script's `#!/bin/sh` at the BusyBox ash when there is one.
fn with_shell(body: &str, bb: &Option<PathBuf>) -> String {
    match bb {
        Some(b) => body.replacen("#!/bin/sh", &format!("#!{}/sh", b.display()), 1),
        None => body.to_string(),
    }
}

// For BusyBox mode: the stubs shadow the applets of the same name.
const STUB_FUNCS: &str = r#"for n in killall pidof usleep logger; do
    eval "$n() { \"\$STUB_DIR/$n\" \"\$@\"; }"
done
f=$1; shift; . "$f" "$@""#;

/// True when `cmdline` names a path inside `dir`. The rig directory ends in
/// `.d`, so another run's `...-12.d` is not matched by `...-1.d` (a plain
/// substring test killed and counted a concurrent run's processes).
fn in_rig(cmdline: &str, dir: &Path) -> bool {
    cmdline.contains(&dir.display().to_string())
}

impl Rig {
    fn new(name: &str) -> Rig {
        Rig::build(name, false)
    }

    /// A rig that always runs under BusyBox ash and applets, whatever the
    /// environment says; None (after printing why) without a busybox binary.
    fn new_busybox(name: &str) -> Option<Rig> {
        if busybox_bin().is_none() {
            println!("busybox missing: skipped");
            return None;
        }
        Some(Rig::build(name, true))
    }

    fn build(name: &str, force_bb: bool) -> Rig {
        let lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        // pid plus a counter, and no name that is a prefix of another (see
        // `in_rig`): two runs at once must never see each other's processes.
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("tv-init-{}-{}-{}.d", name, std::process::id(), n));
        let _ = fs::remove_dir_all(&dir);
        let dir_guard = TempDir(dir.clone());
        let stub = dir.join("stub");
        let run = dir.join("run");
        fs::create_dir_all(&stub).unwrap();
        fs::create_dir_all(&run).unwrap();
        // TAILVISION_TEST_BUSYBOX=1 runs everything under BusyBox ash with
        // BusyBox applets (like the LicheeRV board) instead of /bin/sh and GNU.
        let bb = busybox_dir(&dir, force_bb);
        for (n, b) in [
            ("killall", KILLALL),
            ("pidof", PIDOF),
            ("usleep", USLEEP),
            ("logger", LOGGER),
            ("tailvision", TAILVISION),
            ("cvi-still", CVI_STILL),
            ("dnsmasq", DNSMASQ),
        ] {
            write_exec(&stub.join(n), &with_shell(b, &bb));
        }
        write_exec(
            &dir.join("S96tailvision"),
            &with_shell(&fs::read_to_string(script()).unwrap(), &bb),
        );
        let aic = dir.join("aic_level");
        fs::write(&aic, "0\n").unwrap();
        let path = match &bb {
            Some(b) => format!("{}:{}", stub.display(), b.display()),
            None => format!("{}:/usr/bin:/bin", stub.display()),
        };
        let env = vec![
            ("PATH".into(), path),
            ("STUB_DIR".into(), stub.display().to_string()),
            ("STUB_LOG".into(), dir.join("log").display().to_string()),
            (
                "TAILVISION_BIN".into(),
                stub.join("tailvision").display().to_string(),
            ),
            ("TAILVISION_RUN_DIR".into(), run.display().to_string()),
            (
                "TAILVISION_DEFAULTS".into(),
                dir.join("nodefaults").display().to_string(),
            ),
            ("TAILVISION_AIC_DBG".into(), aic.display().to_string()),
            (
                "TAILVISION_USB_DNSMASQ_PID".into(),
                stub.join("usb.pid").display().to_string(),
            ),
        ];
        Rig {
            _lock: lock,
            dir,
            stub,
            run,
            aic,
            env,
            bb,
            _dir_guard: dir_guard,
        }
    }

    fn set(&mut self, k: &str, v: &str) {
        self.env.retain(|(a, _)| a != k);
        self.env.push((k.into(), v.into()));
    }

    /// Runs the script; returns how long it took.
    fn init(&self, action: &str) -> Duration {
        let t = Instant::now();
        let mut cmd = match &self.bb {
            // A BusyBox ash built with applets preferred runs `killall`,
            // `pidof` and `logger` as its own applets, never the stubs on
            // PATH. Shell functions come first, so define them for the script.
            Some(b) => {
                let mut c = Command::new(b.join("sh"));
                c.args(["-c", STUB_FUNCS, "S96tailvision"]);
                c
            }
            None => Command::new("/bin/sh"),
        };
        let st = cmd
            .arg(self.dir.join("S96tailvision"))
            .arg(action)
            .env_clear()
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(fs::File::create(self.dir.join("out")).unwrap())
            .stderr(fs::File::create(self.dir.join("err")).unwrap())
            .status()
            .unwrap();
        assert!(st.success(), "{action} failed");
        t.elapsed()
    }

    /// Pids of every process whose command line mentions this rig's directory
    /// and `needle`, not counting a process whose parent is also counted: a
    /// shell's `cmd &` child is a fork that has not exec'd (BusyBox ash runs
    /// `sleep` as a builtin) and so carries the script's command line.
    fn procs(&self, needle: &str) -> Vec<u32> {
        let all = self.raw_procs(needle);
        all.iter()
            .filter(|(_, ppid)| !all.iter().any(|(p, _)| p == ppid))
            .map(|(p, _)| *p)
            .collect()
    }

    /// (pid, ppid) of every matching process.
    fn raw_procs(&self, needle: &str) -> Vec<(u32, u32)> {
        let me = std::process::id();
        let mut v = vec![];
        for e in fs::read_dir("/proc").unwrap().flatten() {
            let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            if pid == me {
                continue;
            }
            let Ok(cl) = fs::read(e.path().join("cmdline")) else {
                continue;
            };
            let cl = String::from_utf8_lossy(&cl).replace('\0', " ");
            let stat = fs::read_to_string(e.path().join("stat")).unwrap_or_default();
            // "pid (comm) S ppid ..."; comm may hold spaces and parentheses
            let mut f = stat.rsplit(") ").next().unwrap_or("").split(' ');
            let zombie = f.next().is_none_or(|s| s.starts_with('Z'));
            let ppid = f.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            if !zombie && in_rig(&cl, &self.dir) && cl.contains(needle) {
                v.push((pid, ppid));
            }
        }
        v
    }

    fn loops(&self) -> usize {
        self.procs("S96tailvision").len()
    }
    fn tailvisions(&self) -> usize {
        self.procs("/tailvision").len()
    }
    fn dnsmasqs(&self) -> usize {
        self.procs("/dnsmasq").len()
    }
    fn cvis(&self) -> usize {
        self.procs("cvi-still").len()
    }

    fn wait_for(&self, what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(60), "timeout: {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// `f` becomes true (a process just killed may still be counted for a
    /// moment under load, e.g. a `sleep` fork not yet exec'd), then stays
    /// true for 300 ms: a real extra process never goes away.
    fn hold(&self, what: &str, f: impl Fn() -> bool) {
        self.wait_for(what, &f);
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(300) {
            assert!(f(), "{what}: changed again");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // Anything still running from this rig (scripts carry its path).
        for _ in 0..3 {
            for (p, _) in self.raw_procs("") {
                let _ = Command::new("kill").args(["-9", &p.to_string()]).status();
            }
        }
        let _ = (&self.stub, &self.run, &self.aic);
    }
}

#[test]
fn stop_gives_tailvision_its_grace_time_without_usleep() {
    let mut r = Rig::new("grace");
    r.set("FAKE_TERM_DELAY", "2");
    r.init("start");
    r.wait_for("tailvision up", || r.tailvisions() == 1);
    let took = r.init("stop");
    assert!(took >= Duration::from_millis(1900), "stop took {took:?}");
    assert!(r.stub.join("clean").exists(), "tailvision was SIGKILLed");
    assert_eq!(r.loops() + r.tailvisions(), 0);
}

#[test]
fn stop_kills_a_tailvision_that_ignores_term_after_about_5s() {
    let mut r = Rig::new("ignore");
    r.set("FAKE_IGNORE_TERM", "1");
    r.init("start");
    r.wait_for("tailvision up", || r.tailvisions() == 1);
    let took = r.init("stop");
    assert!(took >= Duration::from_millis(4500), "stop took {took:?}");
    assert!(took < Duration::from_secs(30), "stop took {took:?}");
    assert_eq!(r.loops() + r.tailvisions(), 0);
}

#[test]
fn second_start_is_a_no_op() {
    let r = Rig::new("twice");
    r.init("start");
    r.wait_for("tailvision up", || r.tailvisions() == 1);
    r.init("start");
    r.hold("one loop, one tailvision", || {
        r.loops() == 1 && r.tailvisions() == 1
    });
    assert_eq!(r.loops(), 1);
    assert_eq!(r.tailvisions(), 1);
    assert!(
        fs::read_to_string(r.dir.join("out"))
            .unwrap()
            .contains("already running")
    );
    r.init("stop");
    assert_eq!(r.loops() + r.tailvisions(), 0);
}

#[test]
fn five_restarts_leave_one_loop_and_one_tailvision() {
    let r = Rig::new("restart");
    r.init("start");
    for _ in 0..5 {
        r.wait_for("tailvision up", || r.tailvisions() == 1);
        r.init("restart");
    }
    r.wait_for("tailvision up", || r.tailvisions() == 1);
    r.hold("one loop, one tailvision", || {
        r.loops() == 1 && r.tailvisions() == 1
    });
    assert_eq!(r.loops(), 1);
    assert_eq!(r.tailvisions(), 1);
    r.init("stop");
    assert_eq!(r.loops() + r.tailvisions() + r.cvis(), 0);
}

#[test]
fn stop_leaves_no_capture_child() {
    let mut r = Rig::new("cvi");
    r.set("FAKE_CVI", "1");
    r.set("FAKE_IGNORE_TERM", "0");
    r.init("start");
    r.wait_for("cvi-still up", || r.cvis() == 1);
    r.init("stop");
    assert_eq!(r.loops() + r.tailvisions() + r.cvis(), 0);
}

#[test]
fn stop_kills_a_capture_child_that_ignores_term() {
    let mut r = Rig::new("cvi9");
    r.set("FAKE_CVI", "1");
    r.set("FAKE_CVI_IGNORE_TERM", "1");
    r.init("start");
    r.wait_for("cvi-still up", || r.cvis() == 1);
    r.init("stop");
    assert_eq!(r.loops() + r.tailvisions() + r.cvis(), 0);
}

#[test]
fn aic_level_is_retried_until_the_driver_appears() {
    let mut r = Rig::new("aic");
    let late = r.dir.join("late_level");
    r.set("TAILVISION_AIC_DBG", &late.display().to_string());
    let t = Instant::now();
    r.init("start");
    assert!(t.elapsed() < Duration::from_secs(15), "start blocked");
    std::thread::sleep(Duration::from_millis(1500));
    fs::write(&late, "0\n").unwrap();
    r.wait_for("level written", || {
        fs::read_to_string(&late)
            .map(|s| s.trim() == "1")
            .unwrap_or(false)
    });
    r.init("stop");
}

#[test]
fn aic_level_set_immediately_when_present() {
    let r = Rig::new("aicnow");
    r.init("start");
    assert_eq!(fs::read_to_string(&r.aic).unwrap().trim(), "1");
    r.init("stop");
}

#[test]
fn aic_failure_is_logged_once() {
    let mut r = Rig::new("aicfail");
    r.set(
        "TAILVISION_AIC_DBG",
        &r.dir.join("never").display().to_string(),
    );
    r.set("TAILVISION_AIC_TRIES", "2");
    r.init("start");
    r.wait_for("logged", || r.dir.join("log.args").exists());
    std::thread::sleep(Duration::from_secs(1));
    let a = fs::read_to_string(r.dir.join("log.args")).unwrap();
    assert_eq!(
        a.lines().filter(|l| l.contains("AIC8800")).count(),
        1,
        "{a}"
    );
    r.init("stop");
}

#[test]
fn stop_leaves_no_usb_dnsmasq() {
    let mut r = Rig::new("dns");
    r.set("FAKE_USB_DNSMASQ", "1");
    r.init("start");
    r.wait_for("dnsmasq up", || r.dnsmasqs() == 1);
    r.init("stop");
    assert_eq!(r.loops() + r.tailvisions() + r.dnsmasqs(), 0);
    assert!(!r.stub.join("usb.pid").exists());
}

#[test]
fn restart_leaves_exactly_one_usb_dnsmasq() {
    let mut r = Rig::new("dnsr");
    r.set("FAKE_USB_DNSMASQ", "1");
    r.init("start");
    for _ in 0..3 {
        r.wait_for("dnsmasq up", || r.dnsmasqs() == 1);
        r.init("restart");
    }
    r.wait_for("dnsmasq up", || r.dnsmasqs() == 1);
    r.hold("one dnsmasq", || r.dnsmasqs() == 1);
    assert_eq!(r.dnsmasqs(), 1);
    r.init("stop");
    assert_eq!(r.dnsmasqs(), 0);
}

#[test]
fn stop_ignores_a_stale_usb_dnsmasq_pid_file() {
    let r = Rig::new("dnsstale");
    // The pid is a live process that is not a dnsmasq: it must survive.
    let mut other = Command::new("sleep").arg("30").spawn().unwrap();
    fs::write(r.stub.join("usb.pid"), format!("{}\n", other.id())).unwrap();
    r.init("start");
    r.init("stop");
    assert!(other.try_wait().unwrap().is_none(), "killed a non-dnsmasq");
    let _ = other.kill();
    let _ = other.wait();
}

#[test]
fn rust_log_silences_rmcp_unless_set() {
    let s = fs::read_to_string(script()).unwrap();
    assert!(s.contains(r#"RUST_LOG="${RUST_LOG:-info,rmcp=warn}""#));
}

#[test]
fn deploy_scripts_call_and_ship_patch_s25wifimod() {
    let root = paths::repo_root();
    let root = root.display();
    let rd = |f: &str| std::fs::read_to_string(format!("{root}/deploy/{f}")).unwrap();
    let install = rd("install-lichee.sh");
    let image = rd("build-image-lichee.sh");
    for (n, s) in [("install", &install), ("image", &image)] {
        assert!(s.contains("patch-s25wifimod"), "{n} calls it");
        assert!(s.contains("S25wifimod"), "{n} targets S25wifimod");
    }
    // install-lichee.sh copies the helper to the unit and runs it on S25wifimod.
    assert!(install.contains("deploy/lichee/patch-s25wifimod\""));
    assert!(install.contains("sh patch-s25wifimod \"$R/etc/init.d/S25wifimod\" 1\n"));
    // Both callers pass level 1 explicitly (not the helper's env default).
    assert!(
        image.contains("sh \"$root/deploy/lichee/patch-s25wifimod\" \"$stage/S25wifimod\" 1\n")
    );
    // The fallback and the S26 script stay.
    assert!(install.contains("S26tailvision-wifilog"));
}

#[test]
fn install_lichee_never_backs_up_inside_init_d() {
    let root = paths::repo_root();
    let root = root.display();
    let install = std::fs::read_to_string(format!("{root}/deploy/install-lichee.sh")).unwrap();
    for l in install.lines() {
        let t = l.trim_start();
        if t.starts_with('#') {
            continue;
        }
        let w: Vec<&str> = t.split_whitespace().collect();
        let Some(cmd) = w.first() else { continue };
        if !matches!(*cmd, "cp" | "mv" | "install") && !t.contains("cp -p ") {
            continue;
        }
        // The destination (last word) must not be a backup in /etc/init.d.
        let dest = w.last().unwrap();
        assert!(
            !(dest.contains("init.d/") && (dest.contains(".orig") || dest.contains(".bak"))),
            "backup inside init.d: {l}"
        );
        assert!(
            !dest.contains("init.d/$f.orig") && !dest.contains("init.d/$n.orig"),
            "{l}"
        );
    }
    assert!(install.contains("cp -p \"$R/etc/init.d/S25wifimod\" \"$ibak/S25wifimod\""));
}

#[test]
fn s96_fallback_writes_level_1_over_a_level_3() {
    let r = Rig::new("aic3to1");
    fs::write(&r.aic, "3\n").unwrap();
    r.init("start");
    assert_eq!(fs::read_to_string(&r.aic).unwrap().trim(), "1");
    r.init("stop");
    let s = fs::read_to_string(script()).unwrap();
    assert!(!s.contains("echo 3 "), "no level-3 write left in S96");
}

/// A process named `tailvision` that the rig did not start (the live service
/// on a board) must be invisible to the stub killall/pidof.
#[test]
fn stubs_ignore_a_foreign_tailvision() {
    let r = Rig::new("foreign");
    // A script, not a copy of sleep: on BusyBox that is busybox itself, which
    // dispatches on argv[0] and exits at once for "tailvision".
    let foreign = r.dir.join("foreign");
    fs::create_dir_all(&foreign).unwrap();
    write_exec(
        &foreign.join("tailvision"),
        "#!/bin/sh\nwhile :; do sleep 1; done\n",
    );
    struct Reap(std::process::Child);
    impl Drop for Reap {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut c = Reap(
        Command::new(foreign.join("tailvision"))
            .arg("60")
            .env_remove("STUB_DIR")
            .spawn()
            .unwrap(),
    );
    r.init("start");
    r.init("stop");
    r.init("restart");
    r.init("stop");
    // The rig's own pidof does not report it, and it is still running.
    let out = Command::new(r.stub.join("pidof"))
        .arg("tailvision")
        .env_clear()
        .envs(r.env.iter().map(|(k, v)| (k, v)))
        .output()
        .unwrap();
    assert!(out.stdout.is_empty(), "pidof saw a foreign process");
    assert!(
        c.0.try_wait().unwrap().is_none(),
        "foreign tailvision was killed"
    );
}

// Default-running regressions for 5ee3b0d (lichee_init rig correct under
// BusyBox ash). They use a rig that is always BusyBox ash plus applets, so
// they guard the rig corrections without TAILVISION_TEST_BUSYBOX=1.

/// Fixed in 5ee3b0d: the fake tailvision's TERM delay is waited out by
/// /proc/uptime, as a bare `sleep` returns early under ash.
#[test]
fn busybox_stop_gives_tailvision_its_grace_time() {
    let Some(mut r) = Rig::new_busybox("bb-grace") else {
        return;
    };
    r.set("FAKE_TERM_DELAY", "2");
    r.init("start");
    r.wait_for("tailvision up", || r.tailvisions() == 1);
    let took = r.init("stop");
    assert!(took >= Duration::from_millis(1900), "stop took {took:?}");
    assert!(r.stub.join("clean").exists(), "tailvision was SIGKILLed");
    assert_eq!(r.loops() + r.tailvisions(), 0);
}

/// Fixed in 5ee3b0d: procs() ignores a `sleep 1 &` fork that carries the
/// script's command line, so one loop and one tailvision count as one each.
#[test]
fn busybox_second_start_is_a_no_op_and_restarts_keep_one_loop() {
    let Some(r) = Rig::new_busybox("bb-twice") else {
        return;
    };
    r.init("start");
    r.wait_for("tailvision up", || r.tailvisions() == 1);
    r.init("start");
    r.hold("one loop, one tailvision", || {
        r.loops() == 1 && r.tailvisions() == 1
    });
    assert_eq!(r.loops(), 1);
    assert_eq!(r.tailvisions(), 1);
    for _ in 0..3 {
        r.init("restart");
        r.wait_for("tailvision up", || r.tailvisions() == 1);
    }
    r.hold("one loop, one tailvision", || {
        r.loops() == 1 && r.tailvisions() == 1
    });
    assert_eq!(r.loops(), 1);
    assert_eq!(r.tailvisions(), 1);
    r.init("stop");
    assert_eq!(r.loops() + r.tailvisions() + r.cvis(), 0);
}

/// Fixed in 5ee3b0d: one USB dnsmasq after a restart and none after a stop.
#[test]
fn busybox_restart_and_stop_leave_the_right_usb_dnsmasq_count() {
    let Some(mut r) = Rig::new_busybox("bb-dnsmasq") else {
        return;
    };
    r.set("FAKE_USB_DNSMASQ", "1");
    r.init("start");
    for _ in 0..3 {
        r.wait_for("dnsmasq up", || r.dnsmasqs() == 1);
        r.init("restart");
    }
    r.wait_for("dnsmasq up", || r.dnsmasqs() == 1);
    r.hold("one dnsmasq", || r.dnsmasqs() == 1);
    assert_eq!(r.dnsmasqs(), 1);
    r.init("stop");
    assert_eq!(r.dnsmasqs(), 0);
}

/// Fixed in 5ee3b0d: a foreign `tailvision` is a script (a copy of sleep is
/// busybox itself on BusyBox, which exits at once), and the rig's stubs
/// still ignore it.
#[test]
fn busybox_stubs_ignore_a_foreign_tailvision() {
    let Some(r) = Rig::new_busybox("bb-foreign") else {
        return;
    };
    let foreign = r.dir.join("foreign");
    fs::create_dir_all(&foreign).unwrap();
    write_exec(
        &foreign.join("tailvision"),
        "#!/bin/sh\nwhile :; do sleep 1; done\n",
    );
    let mut c = Command::new(foreign.join("tailvision"))
        .env_remove("STUB_DIR")
        .spawn()
        .unwrap();
    r.init("start");
    r.init("stop");
    let pid = Command::new(r.stub.join("pidof"))
        .arg("tailvision")
        .env_clear()
        .envs(r.env.iter().map(|(k, v)| (k, v)))
        .output()
        .unwrap();
    let alive = c.try_wait().unwrap().is_none();
    let _ = c.kill();
    let _ = c.wait();
    assert!(pid.stdout.is_empty(), "pidof saw a foreign process");
    assert!(alive, "foreign tailvision was killed");
}

/// A stand-in for the getty on the USB console: its stdin is `tty` (a regular
/// file here). Killed on drop, so a failed assertion leaks nothing.
struct Holder(std::process::Child);

impl Holder {
    fn new(tty: &Path, ignore_term: bool) -> Holder {
        let sh = if ignore_term {
            "trap '' TERM; exec sleep 600"
        } else {
            "exec sleep 600"
        };
        Holder(
            Command::new("/bin/sh")
                .args(["-c", sh])
                .stdin(fs::File::open(tty).unwrap())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    }

    fn gone_within(&mut self, secs: u64) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if self.0.try_wait().unwrap().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts the script with a tty file and (maybe) a marker; returns whether the
/// getty stand-in, one on another stdin and one ignoring TERM were ended.
fn handover(marker: bool) -> (bool, bool, bool) {
    let mut rig = Rig::new(if marker { "hom" } else { "hon" });
    let tty = rig.dir.join("ttyGS0");
    let other = rig.dir.join("other");
    let marker_path = rig.dir.join("usb-console");
    fs::write(&tty, "").unwrap();
    fs::write(&other, "").unwrap();
    if marker {
        fs::write(&marker_path, "").unwrap();
    }
    rig.set("TAILVISION_USB_TTY", &tty.display().to_string());
    rig.set(
        "TAILVISION_USB_CONSOLE_MARKER",
        &marker_path.display().to_string(),
    );
    let mut getty = Holder::new(&tty, false);
    let mut stubborn = Holder::new(&tty, true);
    let mut bystander = Holder::new(&other, false);
    std::thread::sleep(Duration::from_millis(300));
    let took = rig.init("start");
    assert!(took < Duration::from_secs(2), "start took {took:?}");
    let (g, s) = if marker {
        (getty.gone_within(3), stubborn.gone_within(0))
    } else {
        (getty.gone_within(5), stubborn.gone_within(5))
    };
    let b = bystander.gone_within(0);
    assert!(!b, "a process on another stdin was ended");
    rig.init("stop");
    (g, s, b)
}

#[test]
fn without_the_marker_start_ends_whatever_reads_the_usb_tty() {
    let (getty, stubborn, _) = handover(false);
    assert!(getty, "the getty stand-in survived");
    assert!(stubborn, "the TERM-ignoring stand-in survived");
}

#[test]
fn with_the_marker_start_leaves_the_usb_tty_holders_alone() {
    let (getty, stubborn, _) = handover(true);
    assert!(!getty, "the getty stand-in was ended despite the marker");
    assert!(
        !stubborn,
        "the stubborn stand-in was ended despite the marker"
    );
}
