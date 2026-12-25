// SPDX-License-Identifier: MIT
//! Startup cleanup after a crashed or restarted tailvision: kills recorder
//! processes (`cvi-still` in video mode, `rpicam-vid`) that were left behind
//! and still hold the camera, and removes partial `*.part` recordings.
//!
//! The /proc root is a parameter so tests can use a fake tree.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// comm of a live tailvision; a recorder whose parent is one is not orphaned.
const OWN_NAME: &str = "tailvision";

/// A recorder process that nobody is supervising.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Orphan {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub cmdline: Vec<String>,
}

/// What `kill` did to one orphan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Already gone when we got to it.
    Gone,
    /// Exited after SIGTERM.
    Terminated,
    /// Needed SIGKILL after the grace period.
    Killed,
    /// A signal could not be sent (errno).
    Failed(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillReport {
    pub pid: u32,
    pub name: String,
    pub outcome: Outcome,
}

impl KillReport {
    /// A plain log line.
    pub fn message(&self) -> String {
        let what = match &self.outcome {
            Outcome::Gone => "was already gone".to_string(),
            Outcome::Terminated => "stopped with SIGTERM".to_string(),
            Outcome::Killed => "did not stop, killed with SIGKILL".to_string(),
            Outcome::Failed(e) => format!("could not be signalled (errno {e})"),
        };
        format!(
            "orphaned recorder {} (pid {}) {}",
            self.name, self.pid, what
        )
    }
}

fn read_cmdline(dir: &Path) -> Vec<String> {
    fs::read(dir.join("cmdline"))
        .map(|b| {
            b.split(|&c| c == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn read_comm(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join("comm"))
        .ok()
        .map(|s| s.trim_end().to_string())
}

/// Parent pid and state letter from `stat` (the name in it may hold spaces
/// and parentheses, so parse after the last `)`).
fn read_stat(dir: &Path) -> Option<(u32, char)> {
    let s = fs::read_to_string(dir.join("stat")).ok()?;
    let rest = &s[s.rfind(')')? + 1..];
    let mut it = rest.split_whitespace();
    let state = it.next()?.chars().next()?;
    let ppid = it.next()?.parse().ok()?;
    Some((ppid, state))
}

fn basename(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

/// Finds recorder processes named in `names` whose command line contains the
/// video-mode `marker` argument (`--video`, say; a still capture never has
/// it) and whose parent is pid 1, gone, or not a tailvision. Our own pid and
/// our own children are never returned.
pub fn find_orphans(proc_root: &Path, names: &[&str], marker: &str, own_pid: u32) -> Vec<Orphan> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(proc_root) else {
        return out;
    };
    for e in rd.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if pid == own_pid {
            continue;
        }
        let dir = e.path();
        let cmdline = read_cmdline(&dir);
        let comm = read_comm(&dir).unwrap_or_default();
        let argv0 = cmdline.first().map(|a| basename(a)).unwrap_or("");
        let Some(name) = names
            .iter()
            .find(|n| comm == **n || argv0 == **n)
            .map(|n| n.to_string())
        else {
            continue;
        };
        if !cmdline.iter().skip(1).any(|a| a == marker) {
            continue;
        }
        let Some((ppid, state)) = read_stat(&dir) else {
            continue;
        };
        if state == 'Z' || state == 'X' || ppid == own_pid {
            continue;
        }
        let live_tailvision =
            ppid > 1 && read_comm(&proc_root.join(ppid.to_string())).is_some_and(|c| c == OWN_NAME);
        if live_tailvision {
            continue;
        }
        out.push(Orphan {
            pid,
            ppid,
            name,
            cmdline,
        });
    }
    out.sort_by_key(|o| o.pid);
    out
}

/// The pid as something `kill(2)` takes for one process: `None` for 0 (our
/// own process group), for 1 (init) and for values above `i32::MAX`
/// (negative: a group, or every process for -1).
fn signal_target(pid: u32) -> Option<libc::pid_t> {
    libc::pid_t::try_from(pid).ok().filter(|p| *p > 1)
}

/// Is `/proc/<pid>` still the process `o` was found as? A pid can be reused
/// once the recorder is gone, so the command line recorded by `find_orphans`
/// must match the live one. An unreadable or empty command line is not a
/// match.
fn same_process(o: &Orphan) -> bool {
    let live = read_cmdline(&Path::new("/proc").join(o.pid.to_string()));
    !live.is_empty() && live == o.cmdline
}

fn alive(pid: u32) -> bool {
    let Some(target) = signal_target(pid) else {
        return false;
    };
    // A zombie answers kill(pid, 0) but is dead for our purposes.
    if let Some((_, state)) = read_stat(&Path::new("/proc").join(pid.to_string())) {
        return state != 'Z' && state != 'X';
    }
    // SAFETY: signal 0 only checks for existence.
    unsafe { libc::kill(target, 0) == 0 }
}

fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

/// SIGTERM every orphan, wait up to `grace` for all of them, then SIGKILL
/// the rest. Returns one report per orphan.
pub fn kill(orphans: &[Orphan], grace: Duration) -> Vec<KillReport> {
    let mut reports: Vec<(KillReport, bool)> = Vec::new();
    let mut recorded: Vec<&Orphan> = Vec::new();
    for o in orphans {
        let (outcome, pending) = if !alive(o.pid) || !same_process(o) {
            (Outcome::Gone, false)
        } else {
            // `alive` is true only for a pid `signal_target` accepts.
            let target = signal_target(o.pid).unwrap_or(0);
            // SAFETY: plain signal send to a pid we found in /proc.
            if target > 0 && unsafe { libc::kill(target, libc::SIGTERM) } == 0 {
                (Outcome::Terminated, true)
            } else if errno() == libc::ESRCH {
                (Outcome::Gone, false)
            } else {
                (Outcome::Failed(errno()), false)
            }
        };
        reports.push((
            KillReport {
                pid: o.pid,
                name: o.name.clone(),
                outcome,
            },
            pending,
        ));
        recorded.push(o);
    }
    let deadline = std::time::Instant::now() + grace;
    while reports.iter().any(|(_, p)| *p) && std::time::Instant::now() < deadline {
        for (r, p) in reports.iter_mut() {
            if *p && !alive(r.pid) {
                *p = false;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for ((r, p), o) in reports.iter_mut().zip(&recorded) {
        if !*p {
            continue;
        }
        if !alive(r.pid) || !same_process(o) {
            *p = false;
            continue;
        }
        let target = signal_target(r.pid).unwrap_or(0);
        // SAFETY: as above.
        r.outcome = if target > 0 && unsafe { libc::kill(target, libc::SIGKILL) } == 0 {
            // Give the kernel a moment to reap it.
            for _ in 0..50 {
                if !alive(r.pid) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Outcome::Killed
        } else if errno() == libc::ESRCH {
            Outcome::Terminated
        } else {
            Outcome::Failed(errno())
        };
    }
    reports.into_iter().map(|(r, _)| r).collect()
}

/// Deletes `*.part` files in `dir` (not recursive) last modified more than
/// `older_than` ago. Never touches anything else. Returns the removed paths.
pub fn remove_partials(dir: &Path, older_than: Duration) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return removed;
    };
    let now = SystemTime::now();
    for e in rd.flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) != Some("part") {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        if !md.is_file() {
            continue;
        }
        let age = md
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .unwrap_or(Duration::ZERO);
        if age >= older_than && fs::remove_file(&path).is_ok() {
            removed.push(path);
        }
    }
    removed.sort();
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;

    #[test]
    fn pids_that_are_not_a_single_process_are_never_probed() {
        assert!(!alive(0), "pid 0 would probe our own process group");
        assert!(!alive(u32::MAX), "u32::MAX wraps to -1: every process");
        assert!(!alive(i32::MAX as u32 + 1));
        assert_eq!(signal_target(0), None);
        assert_eq!(signal_target(u32::MAX), None);
        assert_eq!(signal_target(1), None, "pid 1 is init, never a recorder");
        assert_eq!(signal_target(2), Some(2));
        for bad in [0i64, 1, -1, i64::MAX] {
            let pid = u32::try_from(bad).ok();
            assert_eq!(pid.and_then(signal_target), None, "{bad}");
        }
        assert_eq!(signal_target(i32::MAX as u32), Some(i32::MAX));
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tv-cleanup-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn fake(root: &Path, pid: u32, ppid: u32, comm: &str, args: &[&str]) {
        let d = root.join(pid.to_string());
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("comm"), format!("{comm}\n")).unwrap();
        let mut c = Vec::new();
        for a in args {
            c.extend_from_slice(a.as_bytes());
            c.push(0);
        }
        fs::write(d.join("cmdline"), c).unwrap();
        fs::write(d.join("stat"), format!("{pid} ({comm}) S {ppid} 1 1 0\n")).unwrap();
    }

    #[test]
    fn marker_filter() {
        let r = tmp("marker");
        fake(
            &r,
            100,
            1,
            "cvi-still",
            &["/usr/bin/cvi-still", "--video", "10"],
        );
        fake(
            &r,
            101,
            1,
            "cvi-still",
            &["/usr/bin/cvi-still", "-o", "x.jpg"],
        );
        fake(&r, 102, 1, "rpicam-vid", &["rpicam-vid", "-t", "5000"]);
        fake(&r, 103, 1, "other", &["other", "--video"]);
        let o = find_orphans(&r, &["cvi-still", "rpicam-vid"], "--video", 5);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].pid, 100);
        assert_eq!(o[0].name, "cvi-still");
        // Marker on the first argument (the program itself) does not count.
        fake(&r, 104, 1, "rpicam-vid", &["rpicam-vid", "--video"]);
        let o = find_orphans(&r, &["rpicam-vid"], "--video", 5);
        assert_eq!(o.iter().map(|o| o.pid).collect::<Vec<_>>(), vec![104]);
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn live_tailvision_parent_is_left_alone() {
        let r = tmp("parent");
        fake(&r, 50, 1, "tailvision", &["tailvision"]);
        fake(&r, 51, 1, "bash", &["bash"]);
        fake(&r, 200, 50, "cvi-still", &["cvi-still", "--video"]); // supervised
        fake(&r, 201, 1, "cvi-still", &["cvi-still", "--video"]); // init child
        fake(&r, 202, 9999, "cvi-still", &["cvi-still", "--video"]); // parent gone
        fake(&r, 203, 51, "cvi-still", &["cvi-still", "--video"]); // not tailvision
        fake(&r, 204, 7, "cvi-still", &["cvi-still", "--video"]); // child of us
        let o = find_orphans(&r, &["cvi-still"], "--video", 7);
        assert_eq!(
            o.iter().map(|o| o.pid).collect::<Vec<_>>(),
            vec![201, 202, 203]
        );
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn own_pid_and_zombies_skipped() {
        let r = tmp("own");
        fake(&r, 300, 1, "cvi-still", &["cvi-still", "--video"]);
        fake(&r, 301, 1, "cvi-still", &["cvi-still", "--video"]);
        fs::write(r.join("301/stat"), "301 (cvi-still) Z 1 1 1 0\n").unwrap();
        assert!(find_orphans(&r, &["cvi-still"], "--video", 300).is_empty());
        assert!(find_orphans(&r.join("missing"), &["cvi-still"], "--video", 1).is_empty());
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn remove_partials_only_part_files() {
        let d = tmp("partials");
        for n in ["a.mp4.part", "b.mp4", "b.json", "c.part", "d.part.keep"] {
            fs::write(d.join(n), b"x").unwrap();
        }
        fs::create_dir(d.join("dir.part")).unwrap();
        // Too young to delete yet.
        assert!(remove_partials(&d, Duration::from_secs(3600)).is_empty());
        let removed = remove_partials(&d, Duration::ZERO);
        let names: Vec<_> = removed
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
            .collect();
        assert_eq!(names, vec!["a.mp4.part", "c.part"]);
        for keep in ["b.mp4", "b.json", "d.part.keep", "dir.part"] {
            assert!(d.join(keep).exists(), "{keep}");
        }
        assert!(remove_partials(&d.join("nope"), Duration::ZERO).is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn log_messages_are_plain() {
        let m = |o| {
            KillReport {
                pid: 42,
                name: "cvi-still".into(),
                outcome: o,
            }
            .message()
        };
        assert_eq!(
            m(Outcome::Terminated),
            "orphaned recorder cvi-still (pid 42) stopped with SIGTERM"
        );
        assert!(m(Outcome::Killed).contains("killed with SIGKILL"));
        assert!(m(Outcome::Gone).contains("already gone"));
        assert!(m(Outcome::Failed(1)).contains("errno 1"));
    }

    /// Does nothing in a normal run; as a stand-in (env set by
    /// `kills_a_real_process`) it sleeps until it is signalled.
    #[test]
    fn standin_sleeper() {
        if let Some(s) = std::env::var_os("TV_STANDIN_SLEEP") {
            let secs = s.to_str().and_then(|s| s.parse().ok()).unwrap_or(30);
            std::thread::sleep(Duration::from_secs(secs));
        }
    }

    /// A pid that was reused by an unrelated process is not signalled: the
    /// orphan records another command line than the live process has.
    #[test]
    fn a_reused_pid_is_not_killed() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let stale = Orphan {
            pid: child.id(),
            ppid: 1,
            name: "cvi-still".into(),
            cmdline: vec!["cvi-still".into(), "--video".into()],
        };
        let r = kill(&[stale], Duration::from_millis(300));
        let still_running = child.try_wait().unwrap().is_none();
        let _ = child.kill();
        let _ = child.wait();
        assert!(still_running, "an unrelated process was signalled: {r:?}");
        assert_eq!(r[0].outcome, Outcome::Gone);
    }

    #[test]
    fn kills_a_real_process() {
        let name = format!("tvtest-recorder-{}", std::process::id());
        // This test executable re-run under the wanted argv0 (not `sh`: on
        // BusyBox `sh` is a multicall applet that dispatches on argv0 and
        // answers "applet not found"). `--skip --video` puts the marker in
        // the command line as the value of a libtest option. No file is
        // created, so nothing is left in TMPDIR.
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg0(&name)
            .args([
                "--exact",
                "record_cleanup::tests::standin_sleeper",
                "--test-threads=1",
                "--skip",
                "--video",
            ])
            .env("TV_STANDIN_SLEEP", "30")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        // Killed on a failed assertion too, so no 30 s sleeper is left over.
        struct Reap(u32);
        impl Drop for Reap {
            fn drop(&mut self) {
                // SAFETY: our own just-spawned child.
                unsafe { libc::kill(self.0 as libc::pid_t, libc::SIGKILL) };
            }
        }
        let _reap = Reap(pid);
        std::thread::sleep(Duration::from_millis(200));
        let o = find_orphans(Path::new("/proc"), &[name.as_str()], "--video", u32::MAX);
        assert!(o.iter().any(|o| o.pid == child.id()), "{o:?}");
        let mine: Vec<_> = o.into_iter().filter(|o| o.pid == child.id()).collect();
        let r = kill(&mine, Duration::from_secs(2));
        assert_eq!(r.len(), 1);
        // A plain sleeper dies of SIGTERM: no SIGKILL is needed.
        assert_eq!(r[0].outcome, Outcome::Terminated, "{r:?}");
        assert!(child.wait().is_ok());
    }

    /// A shell stand-in blocked in `read`, with `script` run first. Its stdin
    /// is a pipe the test holds, so nothing outlives the test; the guard
    /// kills it on drop even when an assertion fails.
    struct Shell {
        child: std::process::Child,
        orphan: Orphan,
    }

    impl Drop for Shell {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    fn shell(script: &str) -> Shell {
        let child = std::process::Command::new("sh")
            .args(["-c", &format!("{script}; read x")])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let dir = Path::new("/proc").join(pid.to_string());
        // Wait for the exec to show in /proc.
        let mut cmdline = Vec::new();
        for _ in 0..200 {
            cmdline = read_cmdline(&dir);
            // Until the exec has happened /proc shows the parent's arguments.
            if cmdline.first().map(String::as_str) == Some("sh") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            cmdline.first().is_some_and(|a| a == "sh"),
            "{pid}: {cmdline:?}"
        );
        // Let the shell reach `read` so the trap is in place.
        std::thread::sleep(Duration::from_millis(150));
        Shell {
            child,
            orphan: Orphan {
                pid,
                ppid: 1,
                name: "stand-in".into(),
                cmdline,
            },
        }
    }

    #[test]
    fn a_process_that_ignores_sigterm_is_killed_after_the_grace() {
        let mut sh = shell("trap '' TERM");
        let started = std::time::Instant::now();
        let r = kill(std::slice::from_ref(&sh.orphan), Duration::from_millis(300));
        assert_eq!(r[0].outcome, Outcome::Killed, "{r:?}");
        assert!(
            started.elapsed() >= Duration::from_millis(250),
            "SIGKILL came before the grace ran out"
        );
        // SIGKILL was really sent, and kill() waited for the kernel to reap.
        assert!(sh.child.try_wait().unwrap().is_some());
    }

    #[test]
    fn a_process_that_exits_within_the_grace_is_terminated_not_killed() {
        let mut sh = shell("trap 'sleep 0.4; exit 0' TERM");
        let started = std::time::Instant::now();
        let r = kill(std::slice::from_ref(&sh.orphan), Duration::from_secs(4));
        assert_eq!(r[0].outcome, Outcome::Terminated, "{r:?}");
        // Returns as soon as the process is gone, not when the grace ends.
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
        assert!(sh.child.wait().is_ok());
    }

    /// The process answers SIGTERM by turning into another program (what a
    /// reused pid looks like): SIGKILL must not follow.
    #[test]
    fn a_pid_that_changed_program_during_the_grace_is_not_sigkilled() {
        let mut sh = shell("trap 'exec sleep 30' TERM");
        let r = kill(std::slice::from_ref(&sh.orphan), Duration::from_millis(300));
        assert_eq!(r[0].outcome, Outcome::Terminated, "{r:?}");
        assert!(sh.child.try_wait().unwrap().is_none(), "was SIGKILLed");
    }

    #[test]
    fn sigterm_is_really_sent_and_reported_per_orphan() {
        let mut sh = shell(":");
        let gone = Orphan {
            pid: 4_194_000,
            ppid: 1,
            name: "gone".into(),
            cmdline: vec!["gone".into()],
        };
        let r = kill(&[gone, sh.orphan.clone()], Duration::from_secs(5));
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].pid, r[0].outcome.clone()), (4_194_000, Outcome::Gone));
        assert_eq!(r[1].pid, sh.orphan.pid);
        assert_eq!(r[1].name, "stand-in");
        assert_eq!(r[1].outcome, Outcome::Terminated, "{r:?}");
        assert!(sh.child.wait().is_ok());
    }

    /// A signal that cannot be sent is reported with its errno, not as gone.
    /// Needs a live process of another user with a command line; the test
    /// checks with signal 0 that SIGTERM would be refused too, and returns
    /// early where there is none (a root run, or an empty container).
    #[test]
    fn a_refused_signal_is_reported_with_its_errno() {
        let me = unsafe { libc::geteuid() };
        let mut target = None;
        for e in fs::read_dir("/proc").unwrap().flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let cmdline = read_cmdline(&e.path());
            if pid <= 1 || cmdline.is_empty() || me == 0 {
                continue;
            }
            let t = signal_target(pid).unwrap();
            // SAFETY: signal 0 only checks permission and existence.
            let refused = unsafe { libc::kill(t, 0) } == -1
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
            if refused {
                target = Some(Orphan {
                    pid,
                    ppid: 1,
                    name: "foreign".into(),
                    cmdline,
                });
                break;
            }
        }
        let Some(o) = target else {
            eprintln!("no foreign process to refuse a signal; skipped");
            return;
        };
        let r = kill(&[o], Duration::from_millis(100));
        assert_eq!(r[0].outcome, Outcome::Failed(libc::EPERM), "{r:?}");
    }

    #[test]
    fn alive_is_false_for_a_zombie_and_for_a_reaped_pid() {
        let mut child = std::process::Command::new("sh")
            .args(["-c", "exit 0"])
            .spawn()
            .unwrap();
        let pid = child.id();
        // Not waited for yet: a zombie once it has exited.
        let stat = Path::new("/proc").join(pid.to_string());
        for _ in 0..200 {
            if read_stat(&stat).is_some_and(|(_, s)| s == 'Z') {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(read_stat(&stat).map(|(_, s)| s), Some('Z'));
        assert!(!alive(pid), "a zombie is dead for our purposes");
        child.wait().unwrap();
        assert!(!alive(pid), "a reaped pid has no process");
        let mut live = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        assert!(alive(live.id()));
        let _ = live.kill();
        let _ = live.wait();
    }

    #[test]
    fn a_recorder_whose_parent_is_pid_1_is_an_orphan_even_if_pid_1_is_tailvision() {
        let r = tmp("init-is-tailvision");
        fake(&r, 1, 0, "tailvision", &["tailvision"]);
        fake(&r, 400, 1, "cvi-still", &["cvi-still", "--video"]);
        let o = find_orphans(&r, &["cvi-still"], "--video", 7);
        assert_eq!(o.iter().map(|o| o.pid).collect::<Vec<_>>(), vec![400]);
        let _ = fs::remove_dir_all(&r);
    }
}
