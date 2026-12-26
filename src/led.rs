//! Status on the board's activity LED (`/sys/class/leds/ACT` on a Pi Zero W,
//! `led-user` on a LicheeRV Nano).
//!
//! Blinking uses the kernel's `timer` trigger, so the pattern keeps going
//! without any help from us. A kernel without that trigger (the LicheeRV
//! Nano's) gets a thread that toggles the brightness instead.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    On,
    /// On for `on_ms`, off for `off_ms`, repeated.
    Blink {
        on_ms: u32,
        off_ms: u32,
    },
}

impl Pattern {
    /// Short blip every two seconds: looking for a network.
    pub const SEARCHING: Pattern = Pattern::Blink {
        on_ms: 100,
        off_ms: 1900,
    };
    /// Fast blink: the setup hotspot is up, waiting for someone to configure us.
    pub const HOTSPOT: Pattern = Pattern::Blink {
        on_ms: 200,
        off_ms: 200,
    };
    /// Slow blink: on a network, but Tailscale is not logged in.
    pub const NO_TAILSCALE: Pattern = Pattern::Blink {
        on_ms: 1000,
        off_ms: 1000,
    };
    /// Solid: network and Tailscale are both up.
    pub const READY: Pattern = Pattern::On;
}

pub struct Led {
    dir: PathBuf,
    current: Option<Pattern>,
    /// Trigger that was active before we took over (`actpwr` on a Pi Zero,
    /// `mmc0` on most other boards), restored on exit.
    original_trigger: String,
    /// Brightness before we took over, restored on exit on the software path.
    original_brightness: Option<String>,
    /// Where the originals are persisted (removed on a clean exit).
    state_file: PathBuf,
    /// Pattern whose last update failed and has not been followed by a success.
    failed: Option<Pattern>,
    /// How many failures were logged (one per failing streak).
    failures_logged: u32,
    /// Set when the kernel has no `timer` trigger: the blinking thread and
    /// the state it follows.
    soft: Option<(Arc<Mutex<Soft>>, std::thread::JoinHandle<()>)>,
    /// Every sysfs write made through `write`, in order (test seam: the fake
    /// sysfs cannot show the kernel's side effects, only the order).
    #[cfg(test)]
    write_log: Arc<Mutex<Vec<(String, String)>>>,
}

/// What the software blinking thread does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Soft {
    Idle,
    Show(Pattern),
    Stop,
}

/// The `trigger` file lists every trigger with the active one in brackets:
/// `none rc-feedback [actpwr] mmc0 timer ...`.
fn active_trigger(list: &str) -> Option<String> {
    let start = list.find('[')? + 1;
    let end = list[start..].find(']')? + start;
    Some(list[start..end].to_string())
}

/// Where the board's original LED state survives an unclean exit (tmpfs).
const RUN_DIR: &str = "/run/tailvision";
const STATE_NAME: &str = "led-original";

/// State file: LED directory, trigger, brightness (possibly empty), one per line.
fn read_state(file: &Path, dir: &Path) -> Option<(String, Option<String>)> {
    let text = std::fs::read_to_string(file).ok()?;
    let mut lines = text.lines();
    if Path::new(lines.next()?) != dir {
        return None;
    }
    let trigger = lines.next()?.to_string();
    if trigger.is_empty() {
        return None;
    }
    let brightness = lines.next().filter(|b| !b.is_empty()).map(String::from);
    Some((trigger, brightness))
}

impl Led {
    /// Picks the first LED directory that exists. Pi OS names the activity LED
    /// `ACT`; older kernels used `led0`.
    pub fn find(preferred: Option<&Path>) -> Option<Self> {
        Self::find_in(preferred, Path::new(RUN_DIR))
    }

    /// Like [`Led::find`], with the directory that holds the persisted
    /// original state.
    pub fn find_in(preferred: Option<&Path>, run_dir: &Path) -> Option<Self> {
        let candidates = preferred.map(Path::to_path_buf).into_iter().chain(
            [
                "/sys/class/leds/ACT",
                "/sys/class/leds/led0",
                "/sys/class/leds/led-user",
            ]
            .iter()
            .map(PathBuf::from),
        );
        candidates
            .filter(|d| d.join("trigger").exists())
            .map(|dir| {
                let list = std::fs::read_to_string(dir.join("trigger")).unwrap_or_default();
                let state_file = run_dir.join(STATE_NAME);
                let (original_trigger, original_brightness) = match read_state(&state_file, &dir) {
                    // A previous run died without restoring: its record is the
                    // board's real original, what sysfs shows now is ours.
                    Some(saved) => saved,
                    None => {
                        let trigger = active_trigger(&list).unwrap_or_else(|| "none".into());
                        let brightness = std::fs::read_to_string(dir.join("brightness"))
                            .ok()
                            .map(|b| b.trim().to_string())
                            .filter(|b| !b.is_empty());
                        let _ = std::fs::create_dir_all(run_dir);
                        let _ = std::fs::write(
                            &state_file,
                            format!(
                                "{}\n{trigger}\n{}\n",
                                dir.display(),
                                brightness.as_deref().unwrap_or("")
                            ),
                        );
                        (trigger, brightness)
                    }
                };
                let has_timer = list
                    .split_whitespace()
                    .any(|t| t.trim_matches(|c| c == '[' || c == ']') == "timer");
                let soft = (!has_timer).then(|| soft_blink(dir.clone()));
                Led {
                    dir,
                    current: None,
                    original_trigger,
                    original_brightness,
                    state_file,
                    failed: None,
                    failures_logged: 0,
                    soft,
                    #[cfg(test)]
                    write_log: Default::default(),
                }
            })
            .next()
    }

    pub fn set(&mut self, pattern: Pattern) {
        if self.current == Some(pattern) {
            return;
        }
        match self.apply(pattern) {
            Ok(()) => {
                self.current = Some(pattern);
                self.failed = None;
            }
            Err(e) => {
                // The supervisor retries every tick: log a failing pattern once.
                if self.failed != Some(pattern) {
                    self.failed = Some(pattern);
                    self.failures_logged += 1;
                    tracing::warn!(error = %e, led = %self.dir.display(), ?pattern, "led update failed");
                }
            }
        }
    }

    fn write(&self, file: &str, value: &str) -> std::io::Result<()> {
        #[cfg(test)]
        self.write_log
            .lock()
            .unwrap()
            .push((file.to_string(), value.to_string()));
        std::fs::write(self.dir.join(file), value)
    }

    fn apply(&self, pattern: Pattern) -> std::io::Result<()> {
        if let Some((soft, _)) = &self.soft {
            self.write("trigger", "none")?;
            *soft.lock().unwrap_or_else(|e| e.into_inner()) = Soft::Show(pattern);
            return Ok(());
        }
        match pattern {
            Pattern::On => {
                self.write("trigger", "none")?;
                self.write("brightness", "1")
            }
            Pattern::Blink { on_ms, off_ms } => {
                self.write("trigger", "timer")?;
                self.write("delay_on", &on_ms.to_string())?;
                self.write("delay_off", &off_ms.to_string())
            }
        }
    }
}

/// Starts the thread that blinks `dir` for a kernel without the `timer`
/// trigger. It follows the returned state and ends on `Soft::Stop`.
fn soft_blink(dir: PathBuf) -> (Arc<Mutex<Soft>>, std::thread::JoinHandle<()>) {
    let state = Arc::new(Mutex::new(Soft::Idle));
    let shared = state.clone();
    let handle = std::thread::spawn(move || {
        let brightness = dir.join("brightness");
        let mut lit = None;
        let mut set = |on: bool| {
            if lit != Some(on) {
                let _ = std::fs::write(&brightness, if on { "1" } else { "0" });
                lit = Some(on);
            }
        };
        loop {
            let now = *shared.lock().unwrap_or_else(|e| e.into_inner());
            match now {
                Soft::Stop => return,
                Soft::Idle => std::thread::sleep(Duration::from_millis(100)),
                Soft::Show(Pattern::On) => {
                    set(true);
                    std::thread::sleep(Duration::from_millis(100));
                }
                Soft::Show(Pattern::Blink { on_ms, off_ms }) => {
                    set(true);
                    if !sleep_while(&shared, now, on_ms) {
                        continue;
                    }
                    set(false);
                    sleep_while(&shared, now, off_ms);
                }
            }
        }
    });
    (state, handle)
}

/// Sleeps `ms`; false when the state changed meanwhile (cut short).
fn sleep_while(state: &Mutex<Soft>, was: Soft, ms: u32) -> bool {
    sleep_while_with(state, was, ms, 50, |step| {
        std::thread::sleep(Duration::from_millis(step.into()))
    })
}

/// `sleep_while` with the step length and the sleeper injected, so tests can
/// drive it with a fake sleeper and no real waiting.
fn sleep_while_with(
    state: &Mutex<Soft>,
    was: Soft,
    ms: u32,
    step_ms: u32,
    mut sleep: impl FnMut(u32),
) -> bool {
    let mut left = ms;
    while left > 0 {
        let step = left.min(step_ms);
        sleep(step);
        left -= step;
        if *state.lock().unwrap_or_else(|e| e.into_inner()) != was {
            return false;
        }
    }
    true
}

impl Drop for Led {
    fn drop(&mut self) {
        if let Some((soft, thread)) = self.soft.take() {
            *soft.lock().unwrap_or_else(|e| e.into_inner()) = Soft::Stop;
            let _ = thread.join();
        }
        // The kernel removes an LED's trigger when 0 is written to brightness,
        // so the original brightness goes back first and only when the original
        // trigger was `none` (soft or hardware path); any other trigger drives
        // brightness itself. Restoring `none` does not restore the level.
        // Board check (tailvision-01, 2026-12-15): with heartbeat as the original
        // trigger the old order lost the trigger after a clean stop; this one kept it.
        if self.original_trigger == "none"
            && let Some(b) = &self.original_brightness
        {
            let _ = self.write("brightness", b);
        }
        // Hand the LED back to whatever drove it before.
        let _ = self.write("trigger", &self.original_trigger);
        let _ = std::fs::remove_file(&self.state_file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOLD: Soft = Soft::Show(Pattern::On);

    /// Runs `sleep_while_with` with a recording sleeper that panics past 20
    /// calls (a mutant that never ends fails at once, with no real wait).
    /// `flip_at`: the state changes during that (1-based) sleep call.
    fn run(ms: u32, step: u32, flip_at: Option<usize>) -> (bool, Vec<u32>) {
        let state = Mutex::new(HOLD);
        let mut steps = Vec::new();
        let r = sleep_while_with(&state, HOLD, ms, step, |s| {
            steps.push(s);
            assert!(steps.len() <= 20, "runaway sleep loop: {steps:?}");
            if Some(steps.len()) == flip_at {
                *state.lock().unwrap() = Soft::Stop;
            }
        });
        (r, steps)
    }

    #[test]
    fn fake_sleep_steps_are_capped_and_sum_to_the_wait() {
        assert_eq!(run(125, 50, None), (true, vec![50, 50, 25]));
        assert_eq!(run(100, 50, None), (true, vec![50, 50]));
        assert_eq!(run(30, 50, None), (true, vec![30]));
        assert_eq!(run(1, 50, None), (true, vec![1]));
        assert_eq!(run(0, 50, None), (true, vec![]));
    }

    #[test]
    fn fake_sleep_stops_after_the_step_that_saw_the_change() {
        assert_eq!(run(200, 50, Some(1)), (false, vec![50]));
        assert_eq!(run(200, 50, Some(3)), (false, vec![50, 50, 50]));
        // Changed during the very last step: still reported as cut short.
        assert_eq!(run(100, 50, Some(2)), (false, vec![50, 50]));
    }

    /// Runs the production `sleep_while` on a helper thread and gives up after
    /// 5 s: a mutant that never ends fails the test instead of hanging the run.
    fn real(state: Arc<Mutex<Soft>>, ms: u32) -> bool {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(sleep_while(&state, HOLD, ms));
        });
        rx.recv_timeout(Duration::from_secs(5))
            .expect("sleep_while did not return")
    }

    #[test]
    fn sleep_while_waits_the_full_time_while_the_state_holds() {
        let t = std::time::Instant::now();
        assert!(real(Arc::new(Mutex::new(HOLD)), 120));
        // A lower bound only: a loaded host may take longer, never less.
        assert!(
            t.elapsed() >= Duration::from_millis(120),
            "{:?}",
            t.elapsed()
        );
        assert!(real(Arc::new(Mutex::new(HOLD)), 0));
    }

    #[test]
    fn sleep_while_returns_false_once_the_state_changes() {
        assert!(!real(Arc::new(Mutex::new(Soft::Stop)), 200));
    }

    #[test]
    fn writes_trigger_files() {
        let dir = std::env::temp_dir().join(format!("tailvision-led-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["brightness", "delay_on", "delay_off"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        std::fs::write(dir.join("trigger"), "none [actpwr] mmc0 timer").unwrap();
        assert_eq!(
            active_trigger("none [actpwr] mmc0 timer").as_deref(),
            Some("actpwr")
        );
        assert_eq!(active_trigger("none mmc0"), None);
        let mut led = find_t(&dir).expect("fake led found");
        led.set(Pattern::HOTSPOT);
        assert_eq!(
            std::fs::read_to_string(dir.join("trigger")).unwrap(),
            "timer"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("delay_on")).unwrap(),
            "200"
        );
        led.set(Pattern::READY);
        assert_eq!(
            std::fs::read_to_string(dir.join("trigger")).unwrap(),
            "none"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("brightness")).unwrap(),
            "1"
        );
        drop(led);
        assert_eq!(
            std::fs::read_to_string(dir.join("trigger")).unwrap(),
            "actpwr"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        // find_in falls back to the board's own LEDs; never construct a Led
        // there, it would drive real hardware.
        if !real_leds_present() {
            assert!(find_t(&dir).is_none());
        }
    }

    /// Whether any of the LED directories `find_in` falls back to exists.
    fn real_leds_present() -> bool {
        ["ACT", "led0", "led-user"].iter().any(|n| {
            Path::new("/sys/class/leds")
                .join(n)
                .join("trigger")
                .exists()
        })
    }

    #[test]
    fn blinks_without_a_timer_trigger() {
        let dir = std::env::temp_dir().join(format!("tailvision-led-soft-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("brightness"), "0").unwrap();
        std::fs::write(dir.join("trigger"), "none [activity] heartbeat").unwrap();
        let mut led = find_t(&dir).expect("fake led found");
        led.set(Pattern::READY);
        wait_for(&dir, "brightness", "1");
        assert_eq!(
            std::fs::read_to_string(dir.join("trigger")).unwrap(),
            "none"
        );
        led.set(Pattern::Blink {
            on_ms: 50,
            off_ms: 2000,
        });
        wait_for(&dir, "brightness", "0");
        drop(led);
        assert_eq!(
            std::fs::read_to_string(dir.join("trigger")).unwrap(),
            "activity"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    use std::sync::atomic::{AtomicU32, Ordering};

    /// `Led::find` with the run directory inside the fake LED directory, so
    /// no test touches the real /run/tailvision.
    fn find_t(dir: &Path) -> Option<Led> {
        Led::find_in(Some(dir), &dir.join("run"))
    }

    static N: AtomicU32 = AtomicU32::new(0);

    /// A fake sysfs LED directory with the given trigger list.
    fn fake(trigger: &str, files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tailvision-led-t{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for f in files {
            std::fs::write(dir.join(f), "").unwrap();
        }
        std::fs::write(dir.join("trigger"), trigger).unwrap();
        dir
    }

    /// Polls `dir/f` until it holds `want`, up to 5 s, instead of a fixed
    /// sleep that a loaded machine can overrun.
    fn wait_for(dir: &Path, f: &str, want: &str) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::fs::read_to_string(dir.join(f)).ok().as_deref() != Some(want) {
            assert!(
                std::time::Instant::now() < deadline,
                "{f} never became {want:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn read(dir: &Path, f: &str) -> String {
        std::fs::read_to_string(dir.join(f)).unwrap()
    }

    const PI: &[&str] = &["brightness", "delay_on", "delay_off"];

    #[test]
    fn active_trigger_parses_brackets() {
        assert_eq!(
            active_trigger("[none] heartbeat timer").as_deref(),
            Some("none")
        );
        assert_eq!(
            active_trigger("none [heartbeat] timer").as_deref(),
            Some("heartbeat")
        );
        assert_eq!(
            active_trigger("none heartbeat [timer]").as_deref(),
            Some("timer")
        );
        assert_eq!(active_trigger(""), None);
        assert_eq!(active_trigger("none [broken"), None);
    }

    #[test]
    fn saves_bracketed_trigger_at_start() {
        let dir = fake("none [heartbeat] timer\n", PI);
        let led = find_t(&dir).unwrap();
        assert_eq!(led.original_trigger, "heartbeat");
        assert!(led.soft.is_none(), "timer present: hardware blinking");
        // Finding the LED does not write anything.
        assert_eq!(read(&dir, "trigger"), "none [heartbeat] timer\n");
        drop(led);
        assert_eq!(read(&dir, "trigger"), "heartbeat");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_brackets_saves_none() {
        let dir = fake("none mmc0 timer", PI);
        let led = find_t(&dir).unwrap();
        assert_eq!(led.original_trigger, "none");
        drop(led);
        assert_eq!(read(&dir, "trigger"), "none");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bracketed_timer_still_counts_as_timer_available() {
        let dir = fake("none mmc0 [timer]", PI);
        let led = find_t(&dir).unwrap();
        assert!(led.soft.is_none());
        assert_eq!(led.original_trigger, "timer");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pi_writes_for_every_pattern() {
        let dir = fake("none [actpwr] timer", PI);
        let mut led = find_t(&dir).unwrap();
        for (p, on, off) in [
            (Pattern::SEARCHING, "100", "1900"),
            (Pattern::HOTSPOT, "200", "200"),
            (Pattern::NO_TAILSCALE, "1000", "1000"),
        ] {
            led.set(p);
            assert_eq!(read(&dir, "trigger"), "timer");
            assert_eq!(read(&dir, "delay_on"), on);
            assert_eq!(read(&dir, "delay_off"), off);
        }
        led.set(Pattern::READY);
        assert_eq!(read(&dir, "trigger"), "none");
        assert_eq!(read(&dir, "brightness"), "1");
        drop(led);
        assert_eq!(read(&dir, "trigger"), "actpwr");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn same_pattern_is_not_rewritten() {
        let dir = fake("none [actpwr] timer", PI);
        let mut led = find_t(&dir).unwrap();
        led.set(Pattern::HOTSPOT);
        std::fs::write(dir.join("delay_on"), "sentinel").unwrap();
        led.set(Pattern::HOTSPOT);
        assert_eq!(read(&dir, "delay_on"), "sentinel");
        led.set(Pattern::SEARCHING);
        assert_eq!(read(&dir, "delay_on"), "100");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn licheerv_soft_blink_leaves_timer_files_alone_and_restores() {
        let dir = fake("none [heartbeat] activity", &["brightness"]);
        let mut led = find_t(&dir).unwrap();
        assert!(led.soft.is_some());
        led.set(Pattern::HOTSPOT);
        wait_for(&dir, "brightness", "1");
        assert_eq!(read(&dir, "trigger"), "none");
        assert!(!dir.join("delay_on").exists());
        assert!(!dir.join("delay_off").exists());
        drop(led);
        assert_eq!(read(&dir, "trigger"), "heartbeat");
        // The thread is joined: brightness no longer changes.
        let b = read(&dir, "brightness");
        assert_eq!(read(&dir, "brightness"), b);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn licheerv_soft_blink_toggles_brightness() {
        let dir = fake("none [heartbeat] activity", &["brightness"]);
        let mut led = find_t(&dir).unwrap();
        led.set(Pattern::Blink {
            on_ms: 100,
            off_ms: 100,
        });
        // Each level lasts 100 ms, so polling every 5 ms sees both; the
        // 5 s deadline in `wait_for` only matters on a starved machine.
        wait_for(&dir, "brightness", "1");
        wait_for(&dir, "brightness", "0");
        wait_for(&dir, "brightness", "1");
        drop(led);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_led_directory_is_none() {
        let dir = std::env::temp_dir().join("tailvision-led-does-not-exist");
        let _ = std::fs::remove_dir_all(&dir);
        // Only meaningful where the board's own LEDs are absent too.
        if !real_leds_present() {
            assert!(find_t(&dir).is_none());
        }
    }

    #[test]
    fn directory_without_trigger_file_is_skipped() {
        let dir = fake("x", PI);
        std::fs::remove_file(dir.join("trigger")).unwrap();
        let found = find_t(&dir);
        assert!(found.as_ref().is_none_or(|l| l.dir != dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unwritable_file_keeps_current_unset_and_retries() {
        let dir = fake("none [actpwr] timer", PI);
        // A directory in place of delay_on makes the write fail even as root.
        std::fs::remove_file(dir.join("delay_on")).unwrap();
        std::fs::create_dir(dir.join("delay_on")).unwrap();
        let mut led = find_t(&dir).unwrap();
        led.set(Pattern::HOTSPOT);
        assert_eq!(led.current, None, "failed update is not remembered");
        std::fs::remove_dir(dir.join("delay_on")).unwrap();
        led.set(Pattern::HOTSPOT);
        assert_eq!(led.current, Some(Pattern::HOTSPOT));
        assert_eq!(read(&dir, "delay_on"), "200");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn directory_vanishing_does_not_panic() {
        let dir = fake("none [actpwr] timer", PI);
        let mut led = find_t(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        led.set(Pattern::READY);
        assert_eq!(led.current, None);
        drop(led);
    }

    #[test]
    fn vanishing_directory_does_not_hang_soft_blink() {
        let dir = fake("none [heartbeat] activity", &["brightness"]);
        let mut led = find_t(&dir).unwrap();
        led.set(Pattern::HOTSPOT);
        // The blink thread may recreate `brightness` while the tree is being
        // removed (DirectoryNotEmpty); retry until the directory is gone.
        for attempt in 0.. {
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => break,
                Err(_) if !dir.exists() => break,
                Err(e) => {
                    assert!(attempt < 100, "directory would not go away: {e}");
                    std::thread::yield_now();
                }
            }
        }
        drop(led); // joins the thread
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_start_after_restoring_stop_saves_the_real_original() {
        let dir = fake("none [actpwr] timer", PI);
        let mut led = find_t(&dir).unwrap();
        led.set(Pattern::HOTSPOT);
        drop(led);
        // sysfs shows the restored trigger in brackets again.
        std::fs::write(dir.join("trigger"), "none [actpwr] timer").unwrap();
        let led = find_t(&dir).unwrap();
        assert_eq!(led.original_trigger, "actpwr");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn run_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "tailvision-led-run{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn find_after_unclean_exit_keeps_first_original() {
        let dir = fake("none [heartbeat] timer", PI);
        let run = run_dir();
        let mut led = Led::find_in(Some(&dir), &run).unwrap();
        led.set(Pattern::HOTSPOT);
        std::mem::forget(led); // kill -9: no Drop
        assert_eq!(read(&dir, "trigger"), "timer");
        // The kernel now lists our own trigger as active.
        std::fs::write(dir.join("trigger"), "none heartbeat [timer]").unwrap();
        let led = Led::find_in(Some(&dir), &run).unwrap();
        assert_eq!(led.original_trigger, "heartbeat");
        drop(led);
        assert_eq!(read(&dir, "trigger"), "heartbeat");
        assert!(
            !run.join(STATE_NAME).exists(),
            "clean exit removes the record"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&run);
    }

    #[test]
    fn find_after_unclean_exit_soft_keeps_first_original() {
        let dir = fake("none [heartbeat] activity", &["brightness"]);
        std::fs::write(dir.join("brightness"), "0").unwrap();
        let run = run_dir();
        let mut led = Led::find_in(Some(&dir), &run).unwrap();
        led.set(Pattern::READY);
        wait_for(&dir, "brightness", "1");
        // Leak without stopping the thread's owner; stop the thread by hand.
        let (soft, thread) = led.soft.take().unwrap();
        *soft.lock().unwrap() = Soft::Stop;
        thread.join().unwrap();
        std::mem::forget(led);
        std::fs::write(dir.join("trigger"), "[none] heartbeat activity").unwrap();
        let led = Led::find_in(Some(&dir), &run).unwrap();
        assert_eq!(led.original_trigger, "heartbeat");
        assert_eq!(led.original_brightness.as_deref(), Some("0"));
        drop(led);
        assert_eq!(read(&dir, "trigger"), "heartbeat");
        std::fs::remove_dir_all(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&run);
    }

    #[test]
    fn record_is_written_only_when_absent() {
        let dir = fake("none [actpwr] timer", PI);
        let run = run_dir();
        let led = Led::find_in(Some(&dir), &run).unwrap();
        let first = std::fs::read_to_string(run.join(STATE_NAME)).unwrap();
        assert!(first.contains("actpwr"));
        std::fs::write(dir.join("trigger"), "none actpwr [timer]").unwrap();
        let led2 = Led::find_in(Some(&dir), &run).unwrap();
        assert_eq!(
            std::fs::read_to_string(run.join(STATE_NAME)).unwrap(),
            first
        );
        std::mem::forget(led2);
        drop(led);
        std::fs::remove_dir_all(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&run);
    }

    #[test]
    fn drop_restores_brightness() {
        let dir = fake("[none] heartbeat activity", &["brightness"]);
        std::fs::write(dir.join("brightness"), "0").unwrap();
        let run = run_dir();
        let mut led = Led::find_in(Some(&dir), &run).unwrap();
        led.set(Pattern::READY);
        wait_for(&dir, "brightness", "1");
        drop(led);
        assert_eq!(read(&dir, "trigger"), "none");
        assert_eq!(read(&dir, "brightness"), "0");
        std::fs::remove_dir_all(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&run);
    }

    #[test]
    fn hardware_path_restores_brightness_when_original_trigger_is_none() {
        let dir = fake("[none] timer", PI);
        std::fs::write(dir.join("brightness"), "0").unwrap();
        let run = run_dir();
        let mut led = Led::find_in(Some(&dir), &run).unwrap();
        assert!(led.soft.is_none());
        led.set(Pattern::READY);
        assert_eq!(read(&dir, "brightness"), "1");
        drop(led);
        assert_eq!(read(&dir, "trigger"), "none");
        assert_eq!(read(&dir, "brightness"), "0");
        std::fs::remove_dir_all(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&run);
    }

    #[test]
    fn soft_restore_does_not_clear_original_trigger() {
        // READY leaves the soft thread's last write at "1". The old Drop wrote
        // the sampled 0 after handing the trigger back, which a real kernel
        // answers by removing the trigger; the fake shows it as a "0" here.
        let dir = fake("none [heartbeat] activity", &["brightness"]);
        std::fs::write(dir.join("brightness"), "0").unwrap();
        let run = run_dir();
        let mut led = Led::find_in(Some(&dir), &run).unwrap();
        led.set(Pattern::READY);
        wait_for(&dir, "brightness", "1");
        drop(led);
        assert_eq!(read(&dir, "trigger"), "heartbeat");
        assert_eq!(
            read(&dir, "brightness"),
            "1",
            "0 must not be written after the trigger is handed back"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&run);
    }

    #[test]
    fn repeated_failure_logs_once() {
        let dir = fake("none [actpwr] timer", PI);
        std::fs::remove_file(dir.join("delay_on")).unwrap();
        std::fs::create_dir(dir.join("delay_on")).unwrap();
        let run = run_dir();
        let mut led = Led::find_in(Some(&dir), &run).unwrap();
        for _ in 0..5 {
            led.set(Pattern::HOTSPOT);
        }
        assert_eq!(led.failures_logged, 1);
        led.set(Pattern::SEARCHING);
        assert_eq!(led.failures_logged, 2, "a different pattern logs again");
        std::fs::remove_dir(dir.join("delay_on")).unwrap();
        led.set(Pattern::HOTSPOT);
        assert_eq!(led.current, Some(Pattern::HOTSPOT));
        std::fs::remove_file(dir.join("delay_on")).unwrap();
        std::fs::create_dir(dir.join("delay_on")).unwrap();
        led.set(Pattern::SEARCHING);
        led.set(Pattern::SEARCHING);
        assert_eq!(led.failures_logged, 3, "logs again after a success");
        drop(led);
        std::fs::remove_dir_all(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&run);
    }

    /// The fake sysfs cannot show the kernel's side effect (a `0` written to
    /// `brightness` clears the active trigger), so the seam in `write` pins the
    /// order that avoids it: brightness first — only when the original trigger
    /// was `none` — and the trigger handed back last
    /// (docs/lichee-reliability.md D6, fixed by a13bfb7).
    #[test]
    fn drop_writes_brightness_first_and_trigger_last() {
        let cases = [
            // (trigger list, fake files, brightness restored: original trigger `none`)
            (
                "[none] timer",
                &["brightness", "delay_on", "delay_off"][..],
                true,
            ),
            (
                "none [heartbeat] timer",
                &["brightness", "delay_on", "delay_off"][..],
                false,
            ),
            ("[none] heartbeat activity", &["brightness"][..], true),
            ("none [heartbeat] activity", &["brightness"][..], false),
        ];
        for (list, files, brightness_expected) in cases {
            let dir = fake(list, files);
            std::fs::write(dir.join("brightness"), "0").unwrap();
            let run = run_dir();
            let mut led = Led::find_in(Some(&dir), &run).unwrap();
            let orig = led.original_trigger.clone();
            led.set(Pattern::READY);
            let log = led.write_log.clone();
            log.lock().unwrap().clear();
            drop(led);
            let mut want = Vec::new();
            if brightness_expected {
                want.push(("brightness".to_string(), "0".to_string()));
            }
            want.push(("trigger".to_string(), orig));
            assert_eq!(*log.lock().unwrap(), want, "{list}");
            std::fs::remove_dir_all(&dir).unwrap();
            let _ = std::fs::remove_dir_all(&run);
        }
    }
}
