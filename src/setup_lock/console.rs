//! The setup console's side of the lock (plan #625): what the USB setup
//! console (`setup_console.rs`) asks before it answers, kept free of the
//! port so it can be tested without a tty.
//!
//! - [`Session`]: the console's view of the lock for one service run:
//!   [`LockState::Open`] (the unit is not set up), [`LockState::JustSetUp`]
//!   (set up during this run: still open, and the setup code is shown),
//!   [`LockState::Locked`] and [`LockState::Unlocked`] (a right code or the
//!   boot file). The core ([`SetupLock`]) stays the authority: the session
//!   is derived from its set-up flag and its session lock ([`Session::refresh`])
//!   and only adds what the core cannot know, namely whether the setup
//!   finished while this console watched. [`Session::hangup`] (the port
//!   hung up, or the cable was unplugged) locks a set-up unit again.
//! - [`locked_status`]: the reduced status a locked unit answers, a
//!   whitelist taken from the full status the console builds today.
//! - [`gate`]: per command, whether it may run now; a refusal is a
//!   machine-readable [`Refusal`].
//! - [`unlock`]: `{"cmd":"unlock","code":"..."}` checked through the
//!   core's matcher (case, spaces and the dash do not matter, constant time,
//!   the durable wrong-code delay); the code is never echoed or logged.
//! - the announcement: the setup code, in the run where the setup finishes
//!   only ([`Session::setup_code`], [`Session::take_announcement`],
//!   [`status_answer`]).
//!
//! The wire shape is the one the setup page (web/index.html) reads: a
//! refusal is `{"ok":false,"error":<text for a person>,"reason":<machine
//! reason>,...}` with `retry_after_s` where a wait applies, and the status of
//! a locked unit is a flat object (no `state` key) with `locked: true`.

// Nothing outside the tests calls this yet: the setup console will, once
// plan #613 releases setup_console.rs (plan #625's console items).
#![cfg_attr(not(test), allow(dead_code))]

use std::time::Duration;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{LockError, SetupCode, SetupLock};

// ------------------------------------------------------------ the session

/// Where the console stands with the lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    /// The unit is not set up: everything is allowed, no code is asked.
    Open,
    /// Set up while this service run watched (the first setup, or a setup
    /// after a logout): still open until a hangup, an unplug or a restart,
    /// so the person at the PC can correct a mistake; the code is shown.
    JustSetUp,
    /// Set up and locked: only the reduced status and `unlock`.
    Locked,
    /// Set up and unlocked by the code (or the boot file) until a hangup,
    /// an unplug or a restart. The code is not shown.
    Unlocked,
}

impl LockState {
    /// The state after the core reads `set_up` and `locked`, coming from
    /// `self`. The core wins: locked is locked (also while a migration has
    /// not decided yet), not set up is open. A set-up, unlocked core is
    /// `JustSetUp` only when this run saw the unit unconfigured before.
    fn next(self, set_up: bool, locked: bool) -> LockState {
        match (locked, set_up, self) {
            (true, _, _) => LockState::Locked,
            (false, false, _) => LockState::Open,
            (false, true, LockState::Open | LockState::JustSetUp) => LockState::JustSetUp,
            (false, true, LockState::Locked | LockState::Unlocked) => LockState::Unlocked,
        }
    }

    pub fn is_locked(self) -> bool {
        self == LockState::Locked
    }
}

/// The console's lock state for one service run. Make one when the console
/// starts ([`Session::start`]), keep it across port reopens, call
/// [`Session::refresh`] before each command and [`Session::hangup`] when the
/// port hangs up.
#[derive(Debug)]
pub struct Session {
    state: LockState,
    /// The text announcement of the code went out in this run.
    announced: bool,
}

impl Session {
    /// The session at the console's start, from the core.
    pub fn start(lock: &SetupLock) -> Session {
        Self::start_from(lock.is_set_up(), lock.is_locked())
    }

    /// As [`Session::start`], from the core's two answers. A unit that is
    /// set up and already open (the boot file) is `Unlocked`, never
    /// `JustSetUp`: no setup finished in front of this console, so the code
    /// is not shown.
    pub fn start_from(set_up: bool, locked: bool) -> Session {
        Session {
            state: LockState::Locked.next(set_up, locked),
            announced: false,
        }
    }

    pub fn state(&self) -> LockState {
        self.state
    }

    /// Reads the core again (it may have been set up, relocked by the unplug
    /// watcher, cleared by a logout on the tailnet page, or have decided a
    /// migration) and returns the new state.
    pub fn refresh(&mut self, lock: &SetupLock) -> LockState {
        self.step(lock.is_set_up(), lock.is_locked())
    }

    /// As [`Session::refresh`], from the core's two answers.
    pub fn step(&mut self, set_up: bool, locked: bool) -> LockState {
        self.state = self.state.next(set_up, locked);
        if self.state == LockState::Open {
            // A logout makes the next setup a first setup again.
            self.announced = false;
        }
        self.state
    }

    /// The port hung up or the cable was unplugged: ends this run's unlock
    /// in the core and here. A set-up unit is `Locked` after it (also one
    /// that was just set up), an unconfigured one stays `Open`.
    pub fn hangup(&mut self, lock: &SetupLock) -> LockState {
        lock.relock();
        self.refresh(lock)
    }

    /// The setup code to show: only in `JustSetUp`.
    pub fn setup_code(&self, lock: &SetupLock) -> Option<SetupCode> {
        (self.state == LockState::JustSetUp)
            .then(|| lock.code_for_tailnet())
            .flatten()
    }

    /// The text announcing the setup code, once per run (for the terminal,
    /// after the guided setup ends on the tailnet); `None` after that, and
    /// outside `JustSetUp`.
    pub fn take_announcement(&mut self, lock: &SetupLock) -> Option<String> {
        if self.announced {
            return None;
        }
        let code = self.setup_code(lock)?;
        self.announced = true;
        Some(announcement_text(&code))
    }
}

/// How the setup code is shown to the person who just set the unit up.
pub fn announcement_text(code: &SetupCode) -> String {
    format!(
        "\nSetup code: {}\n\
         Write it down. Once the unit is unplugged from this computer or \
         restarts, its Wi-Fi, name and tailnet can only be changed over USB \
         with this code. You can also read it, or make a new one, on the \
         unit's setup page over the tailnet.\n",
        code.as_str()
    )
}

// ------------------------------------------------------------ the status

/// The status of a locked unit, built from the full status the console
/// answers today (`State` serialised: `product`, `version`, `hostname`,
/// `wifi.state`, `wifi.hotspot`, `tailscale.running`, ...). Only these keys
/// are taken, so nothing added to the full status later leaks: no SSID, no
/// IP, no tailnet or DNS name, no `mcp_add`, no login URL (not even a
/// pending one), no error text.
pub fn locked_status(full: &Value) -> Value {
    let text = |v: &Value| v.as_str().map(|s| Value::String(s.to_string()));
    let mut m = Map::new();
    for (to, from) in [
        ("product", &full["product"]),
        ("name", &full["hostname"]),
        ("version", &full["version"]),
    ] {
        if let Some(v) = text(from) {
            m.insert(to.into(), v);
        }
    }
    m.insert("set_up".into(), Value::Bool(true));
    m.insert("locked".into(), Value::Bool(true));
    let wifi = full["wifi"]["state"].as_str() == Some("connected")
        && full["wifi"]["hotspot"].as_bool() != Some(true);
    m.insert("wifi_connected".into(), Value::Bool(wifi));
    let ts = full["tailscale"]["running"].as_bool() == Some(true);
    m.insert("tailscale_connected".into(), Value::Bool(ts));
    Value::Object(m)
}

/// The text `status` of a locked unit, from [`locked_status`].
pub fn locked_status_text(reduced: &Value) -> String {
    let yes_no = |k: &str| {
        if reduced[k].as_bool() == Some(true) {
            "connected"
        } else {
            "not connected"
        }
    };
    format!(
        "{} {} ({})\n\
         Set up and locked: enter the setup code (type unlock) to change it.\n\
         Wi-Fi:     {}\n\
         Tailscale: {}\n",
        reduced["product"].as_str().unwrap_or_default(),
        reduced["name"].as_str().unwrap_or_default(),
        reduced["version"].as_str().unwrap_or_default(),
        yes_no("wifi_connected"),
        yes_no("tailscale_connected"),
    )
}

/// The answer to `{"cmd":"status"}` (without `ok` and `id`, which the
/// console's `answer` adds) for `full`, the full status: the reduced, flat
/// status while locked; `{"state": full}` otherwise, with `setup_code` in
/// the state in `JustSetUp` (the setup page shows it at the end of setup).
pub fn status_answer(state: LockState, full: Value, code: Option<&SetupCode>) -> Value {
    match state {
        LockState::Locked => locked_status(&full),
        LockState::JustSetUp => {
            let mut full = full;
            if let (Value::Object(m), Some(c)) = (&mut full, code) {
                m.insert("setup_code".into(), Value::String(c.as_str().into()));
            }
            json!({ "state": full })
        }
        LockState::Open | LockState::Unlocked => json!({ "state": full }),
    }
}

// ------------------------------------------------------------ the gate

/// What the console is asked to do, over JSON or as a text command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Status,
    Scan,
    Wifi,
    Hostname,
    Login,
    Unlock,
    /// The text console's guided setup (Enter, `setup`): changes settings.
    Guided,
    /// The text console's `help`.
    Help,
}

impl Cmd {
    /// The command of a JSON request's `cmd`.
    pub fn from_json(cmd: &str) -> Option<Cmd> {
        Some(match cmd {
            "status" => Cmd::Status,
            "scan" => Cmd::Scan,
            "wifi" => Cmd::Wifi,
            "hostname" => Cmd::Hostname,
            "login" => Cmd::Login,
            "unlock" => Cmd::Unlock,
            _ => return None,
        })
    }

    /// The command of a text line (trimmed), as the console reads them.
    pub fn from_text(line: &str) -> Option<Cmd> {
        Some(match line.trim() {
            "" | "setup" => Cmd::Guided,
            "status" => Cmd::Status,
            "wifi" => Cmd::Wifi,
            "name" => Cmd::Hostname,
            "login" => Cmd::Login,
            "unlock" => Cmd::Unlock,
            "help" | "?" => Cmd::Help,
            _ => return None,
        })
    }

    /// Whether it reads or changes a setting the lock protects. `scan`
    /// counts: it shows the networks around the unit and starts a scan.
    fn changes_or_reveals(self) -> bool {
        matches!(
            self,
            Cmd::Scan | Cmd::Wifi | Cmd::Hostname | Cmd::Login | Cmd::Guided
        )
    }
}

/// What the gate says about a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// Run it as today.
    Allow,
    /// `status` while locked: answer [`locked_status`] only.
    Reduced,
    /// Refuse it with this.
    Refuse(Refusal),
}

/// Whether `cmd` may run in `state`. Locked: `status` is reduced, `unlock`
/// and `help` run, everything else is refused with [`Refusal::Locked`].
pub fn gate(state: LockState, cmd: Cmd) -> Gate {
    match (state, cmd) {
        (LockState::Locked, Cmd::Status) => Gate::Reduced,
        (LockState::Locked, c) if c.changes_or_reveals() => Gate::Refuse(Refusal::Locked),
        _ => Gate::Allow,
    }
}

/// Why the console said no. `reason` is the machine-readable part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The unit is set up and locked; unlock it with the setup code.
    Locked,
    /// Not the setup code. The next guess is checked after `retry_after`.
    WrongCode { retry_after: Duration },
    /// The unit has no setup code, so it cannot be unlocked with one.
    NoCode,
    /// No guess was checked: wait `retry_after` (the wrong-code delay runs,
    /// or the guess could not be counted).
    TryLater { retry_after: Duration },
}

/// Whole seconds, rounded up: a wait of 0.2 s is 1 s, not 0.
fn ceil_secs(d: Duration) -> u64 {
    d.as_secs() + u64::from(d.subsec_nanos() > 0)
}

impl Refusal {
    pub fn reason(&self) -> &'static str {
        match self {
            Refusal::Locked => "locked",
            Refusal::WrongCode { .. } => "wrong_code",
            Refusal::NoCode => "no_code",
            Refusal::TryLater { .. } => "try_later",
        }
    }

    fn retry_after(&self) -> Option<Duration> {
        match self {
            Refusal::WrongCode { retry_after } | Refusal::TryLater { retry_after } => {
                Some(*retry_after)
            }
            Refusal::Locked | Refusal::NoCode => None,
        }
    }

    /// For a person (the `error` of the JSON answer, and the text console).
    pub fn message(&self) -> String {
        match self {
            Refusal::Locked => {
                "this unit is set up and locked; unlock it with its setup code".into()
            }
            Refusal::WrongCode { retry_after } if retry_after.is_zero() => {
                "wrong setup code".into()
            }
            Refusal::WrongCode { retry_after } => format!(
                "wrong setup code; next try in {} s",
                ceil_secs(*retry_after)
            ),
            Refusal::NoCode => "this unit has no setup code".into(),
            Refusal::TryLater { retry_after } => format!(
                "the setup code was not checked; try again in {} s",
                ceil_secs(*retry_after)
            ),
        }
    }

    /// The JSON answer without `id`: `{"ok":false,"error":...,"reason":...}`,
    /// with `locked` and, where a wait applies, `retry_after_s`.
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "ok": false,
            "error": self.message(),
            "reason": self.reason(),
            "locked": true,
        });
        if let Some(d) = self.retry_after() {
            v["retry_after_s"] = json!(ceil_secs(d));
        }
        v
    }
}

impl From<LockError> for Refusal {
    fn from(e: LockError) -> Refusal {
        match e {
            LockError::Wrong { retry_after } => Refusal::WrongCode { retry_after },
            LockError::NoCode => Refusal::NoCode,
            LockError::TryLater { retry_after } => Refusal::TryLater { retry_after },
        }
    }
}

// ------------------------------------------------------------ unlock

/// `{"cmd":"unlock","code":"...","id":...}`. `Debug` hides the code.
#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UnlockRequest {
    #[allow(dead_code)] // checked to be "unlock" by `parse_unlock`
    cmd: String,
    #[serde(default)]
    pub id: Value,
    pub code: String,
}

impl std::fmt::Debug for UnlockRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnlockRequest")
            .field("id", &self.id)
            .field("code", &"<redacted>")
            .finish()
    }
}

/// Reads an unlock request: `None` when `line` is not JSON with `cmd`
/// `unlock` (the console's own parser handles it), `Err((id, message))`
/// when it is one but malformed. The message never holds the code.
pub fn parse_unlock(line: &str) -> Option<Result<UnlockRequest, (Value, String)>> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v.get("cmd").and_then(Value::as_str) != Some("unlock") {
        return None;
    }
    let id = v.get("id").cloned().unwrap_or(Value::Null);
    Some(serde_json::from_value::<UnlockRequest>(v).map_err(|e| {
        // serde names fields and types, never a string's content, but say
        // only that, to be sure.
        let what = if e.to_string().contains("unknown field") {
            "unknown field"
        } else {
            "needs a \"code\" string"
        };
        (id, format!("bad command: unlock {what}"))
    }))
}

/// What an unlock attempt came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockOutcome {
    /// The right code: this run is unlocked until a hangup or restart.
    Unlocked,
    /// The console was not locked; no guess was checked or counted.
    NotLocked,
    Refused(Refusal),
}

impl UnlockOutcome {
    /// The JSON answer without `id`. Never holds the code.
    pub fn to_json(&self) -> Value {
        match self {
            UnlockOutcome::Unlocked => json!({ "ok": true, "unlocked": true, "locked": false }),
            UnlockOutcome::NotLocked => json!({ "ok": true, "unlocked": false, "locked": false }),
            UnlockOutcome::Refused(r) => r.to_json(),
        }
    }

    /// For the text console.
    pub fn message(&self) -> String {
        match self {
            UnlockOutcome::Unlocked => "Unlocked until the unit is unplugged or restarts.".into(),
            UnlockOutcome::NotLocked => "The setup console is not locked.".into(),
            UnlockOutcome::Refused(r) => {
                let mut m = r.message();
                if let Some(c) = m.get_mut(..1) {
                    c.make_ascii_uppercase();
                }
                m + "."
            }
        }
    }
}

/// Checks `code` against the unit's setup code. Only a locked session
/// checks anything; while the wrong-code delay runs the guess is not
/// checked and `try_later` comes back at once (the console is not held up
/// for minutes). The core compares in constant time, ignoring case, spaces
/// and dashes, and counts a wrong code on disk before answering.
pub async fn unlock(session: &mut Session, lock: &SetupLock, code: &str) -> UnlockOutcome {
    if !session.refresh(lock).is_locked() {
        return UnlockOutcome::NotLocked;
    }
    if lock.code_for_tailnet().is_none() {
        return UnlockOutcome::Refused(Refusal::NoCode);
    }
    let wait = lock.retry_after();
    if !wait.is_zero() {
        return UnlockOutcome::Refused(Refusal::TryLater { retry_after: wait });
    }
    let r = lock.try_unlock(code).await;
    session.refresh(lock);
    match r {
        Ok(()) => UnlockOutcome::Unlocked,
        Err(e) => UnlockOutcome::Refused(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tailscale::Status;
    use std::path::PathBuf;

    // Made-up data only.
    const SSID: &str = "example-net-7";
    const WIFI_IP: &str = "192.0.2.44";
    const TS_IP: &str = "198.51.100.9";
    const DNS: &str = "unit-x.tailnet.example.com";
    const URL: &str = "https://login.tailscale.com/a/made-up-123";
    const CODE: &str = "ABCD-EFGH";

    /// The full status as the console serialises its `State` today.
    fn full(wifi: &str, hotspot: bool, running: bool, url: Option<&str>) -> Value {
        json!({
            "product": "tailvision",
            "version": "9.9.9",
            "hostname": "unit-x",
            "wifi": { "state": wifi, "ssid": SSID, "ip": WIFI_IP, "hotspot": hotspot },
            "tailscale": {
                "state": if running { "Running" } else { "NeedsLogin" },
                "running": running, "dns_name": DNS, "ip": TS_IP,
            },
            "login": { "url": url, "waiting": url.is_some(), "error": "some error text" },
            "mcp_add": format!("claude mcp add --transport http unit-x http://{DNS}/mcp"),
        })
    }

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!(
                "tailvision-setup-lock-console-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        /// A lock file of a unit set up earlier, with `code` and `wrong`.
        fn set_up(name: &str, code: &str, wrong: u32) -> Dir {
            let d = Dir::new(name);
            std::fs::write(
                d.0.join(super::super::FILE_NAME),
                json!({ "set_up": true, "code": code, "wrong": wrong }).to_string(),
            )
            .unwrap();
            d
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn ts(state: &str) -> Status {
        Status {
            backend_state: state.into(),
            ..Default::default()
        }
    }

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(f)
    }

    // --- the state machine (pure) -------------------------------------

    #[test]
    fn start_states() {
        use LockState::*;
        assert_eq!(Session::start_from(false, false).state(), Open);
        assert_eq!(Session::start_from(true, true).state(), Locked);
        // a migration that has not decided yet: locked
        assert_eq!(Session::start_from(false, true).state(), Locked);
        // set up and open at start (the boot file): unlocked, not just set up
        assert_eq!(Session::start_from(true, false).state(), Unlocked);
    }

    #[test]
    fn every_transition() {
        use LockState::*;
        // (from, set_up, locked) -> to
        let table = [
            (Open, false, false, Open),
            (Open, true, false, JustSetUp),
            (Open, true, true, Locked),
            (Open, false, true, Locked),
            (JustSetUp, true, false, JustSetUp),
            (JustSetUp, true, true, Locked),
            (JustSetUp, false, false, Open),
            (Locked, true, true, Locked),
            (Locked, true, false, Unlocked),
            (Locked, false, false, Open),
            (Unlocked, true, false, Unlocked),
            (Unlocked, true, true, Locked),
            (Unlocked, false, false, Open),
        ];
        for (from, set_up, locked, to) in table {
            let mut s = Session {
                state: from,
                announced: false,
            };
            assert_eq!(s.step(set_up, locked), to, "{from:?} {set_up} {locked}");
        }
    }

    // --- the state machine against the core ---------------------------

    #[test]
    fn first_setup_is_just_set_up_then_a_hangup_locks() {
        let d = Dir::new("first");
        let lock = SetupLock::open(&d.0);
        lock.observe(&ts("NeedsLogin"));
        let mut s = Session::start(&lock);
        assert_eq!(s.state(), LockState::Open);
        assert_eq!(s.setup_code(&lock), None);
        assert_eq!(gate(s.state(), Cmd::Wifi), Gate::Allow);

        lock.observe(&ts("Running"));
        assert_eq!(s.refresh(&lock), LockState::JustSetUp);
        for c in [Cmd::Scan, Cmd::Wifi, Cmd::Hostname, Cmd::Login, Cmd::Guided] {
            assert_eq!(gate(s.state(), c), Gate::Allow, "{c:?}");
        }
        let code = s.setup_code(&lock).expect("code shown after setup");
        let text = s.take_announcement(&lock).unwrap();
        assert!(text.contains(code.as_str()), "{text}");
        assert_eq!(s.take_announcement(&lock), None, "announced once");

        // Tailscale expiring or the Wi-Fi going keeps it set up and open
        lock.observe(&ts("NeedsLogin"));
        assert_eq!(s.refresh(&lock), LockState::JustSetUp);

        assert_eq!(s.hangup(&lock), LockState::Locked);
        assert!(lock.is_locked());
        assert_eq!(s.setup_code(&lock), None, "never shown again");
        assert_eq!(gate(s.state(), Cmd::Wifi), Gate::Refuse(Refusal::Locked));
    }

    #[test]
    fn hangup_of_an_unconfigured_unit_stays_open() {
        let d = Dir::new("open-hangup");
        let lock = SetupLock::open(&d.0);
        lock.observe(&ts("NeedsLogin"));
        let mut s = Session::start(&lock);
        assert_eq!(s.hangup(&lock), LockState::Open);
        assert!(!lock.is_locked());
    }

    #[test]
    fn restart_of_a_set_up_unit_is_locked_and_shows_no_code() {
        let d = Dir::set_up("restart", CODE, 0);
        let lock = SetupLock::open(&d.0);
        let mut s = Session::start(&lock);
        assert_eq!(s.state(), LockState::Locked);
        assert_eq!(s.setup_code(&lock), None);
        assert_eq!(s.take_announcement(&lock), None);
    }

    #[test]
    fn boot_file_unlocks_without_showing_the_code_and_hangup_relocks() {
        let d = Dir::set_up("boot", CODE, 0);
        let boot = d.0.join("usb-setup");
        std::fs::write(&boot, "").unwrap();
        let lock = SetupLock::open_with_boot_file(&d.0, &boot);
        let mut s = Session::start(&lock);
        assert_eq!(s.state(), LockState::Unlocked);
        assert_eq!(s.setup_code(&lock), None);
        assert_eq!(gate(s.state(), Cmd::Wifi), Gate::Allow);
        assert_eq!(s.hangup(&lock), LockState::Locked);
    }

    #[test]
    fn unplug_seen_by_the_core_locks_at_the_next_refresh() {
        let d = Dir::set_up("unplug", CODE, 0);
        let lock = SetupLock::open(&d.0);
        let mut s = Session::start(&lock);
        assert_eq!(
            block_on(unlock(&mut s, &lock, CODE)),
            UnlockOutcome::Unlocked
        );
        assert_eq!(s.state(), LockState::Unlocked);
        lock.relock(); // the unplug watcher
        assert_eq!(s.refresh(&lock), LockState::Locked);
    }

    #[test]
    fn logout_opens_and_the_next_setup_announces_again() {
        let d = Dir::new("logout");
        let lock = SetupLock::open(&d.0);
        lock.observe(&ts("NeedsLogin"));
        let mut s = Session::start(&lock);
        lock.observe(&ts("Running"));
        s.refresh(&lock);
        assert!(s.take_announcement(&lock).is_some());
        s.hangup(&lock);
        assert_eq!(s.state(), LockState::Locked);

        lock.clear(); // "Tailscale, log out" on the tailnet page
        assert_eq!(s.refresh(&lock), LockState::Open);
        lock.observe(&ts("Running")); // may predate the logout: ignored
        lock.observe(&ts("Running"));
        assert_eq!(s.refresh(&lock), LockState::JustSetUp);
        assert!(s.take_announcement(&lock).is_some());
    }

    #[test]
    fn migration_locks_a_unit_that_was_on_a_tailnet() {
        let d = Dir::new("migrate");
        let lock = SetupLock::open(&d.0);
        let mut s = Session::start(&lock);
        assert_eq!(s.state(), LockState::Locked, "undecided counts as locked");
        lock.observe(&ts("Running"));
        assert_eq!(s.refresh(&lock), LockState::Locked);
        assert_eq!(s.setup_code(&lock), None);
    }

    #[test]
    fn migration_of_a_unit_never_on_a_tailnet_opens() {
        let d = Dir::new("migrate-open");
        let lock = SetupLock::open(&d.0);
        let mut s = Session::start(&lock);
        lock.observe(&ts("NeedsLogin"));
        assert_eq!(s.refresh(&lock), LockState::Open);
    }

    // --- the reduced status -------------------------------------------

    #[test]
    fn locked_status_is_the_whitelist_only() {
        for (wifi, hotspot, running, url) in [
            ("connected", false, true, None),
            ("connected", false, false, Some(URL)),
            ("disconnected", false, false, Some(URL)),
            ("connected", true, false, None),
        ] {
            let r = locked_status(&full(wifi, hotspot, running, url));
            let m = r.as_object().unwrap();
            let mut keys: Vec<&str> = m.keys().map(String::as_str).collect();
            keys.sort_unstable();
            assert_eq!(
                keys,
                [
                    "locked",
                    "name",
                    "product",
                    "set_up",
                    "tailscale_connected",
                    "version",
                    "wifi_connected"
                ]
            );
            assert_eq!(r["product"], "tailvision");
            assert_eq!(r["name"], "unit-x");
            assert_eq!(r["version"], "9.9.9");
            assert_eq!(r["set_up"], true);
            assert_eq!(r["locked"], true);
            assert_eq!(r["wifi_connected"], wifi == "connected" && !hotspot);
            assert_eq!(r["tailscale_connected"], running);
            for k in [
                "state",
                "wifi",
                "tailscale",
                "login",
                "mcp_add",
                "ssid",
                "ip",
                "dns_name",
                "url",
                "setup_code",
            ] {
                assert!(!m.contains_key(k), "{k} in {r}");
            }
            let s = r.to_string();
            let t = locked_status_text(&r);
            for secret in [
                SSID,
                WIFI_IP,
                TS_IP,
                DNS,
                URL,
                "example.com",
                "login.tailscale",
                "mcp",
            ] {
                assert!(!s.contains(secret), "{secret} in {s}");
                assert!(!t.contains(secret), "{secret} in {t}");
            }
        }
    }

    #[test]
    fn locked_status_of_odd_input_is_still_the_whitelist() {
        let r = locked_status(&json!({ "hostname": 7, "wifi": "x", "extra": URL }));
        assert_eq!(
            r,
            json!({
                "set_up": true, "locked": true,
                "wifi_connected": false, "tailscale_connected": false
            })
        );
    }

    #[test]
    fn locked_status_text_says_yes_or_no_only() {
        let t = locked_status_text(&locked_status(&full("connected", false, false, Some(URL))));
        assert!(t.contains("tailvision unit-x (9.9.9)"), "{t}");
        assert!(t.contains("locked"), "{t}");
        assert!(t.contains("Wi-Fi:     connected"), "{t}");
        assert!(t.contains("Tailscale: not connected"), "{t}");
    }

    #[test]
    fn status_answer_per_state() {
        let code = SetupCode(CODE.into());
        let f = full("connected", false, true, None);
        let locked = status_answer(LockState::Locked, f.clone(), Some(&code));
        assert_eq!(locked, locked_status(&f));
        assert!(!locked.to_string().contains(CODE));
        for st in [LockState::Open, LockState::Unlocked] {
            let a = status_answer(st, f.clone(), Some(&code));
            assert_eq!(a, json!({ "state": f }), "{st:?}");
        }
        let a = status_answer(LockState::JustSetUp, f.clone(), Some(&code));
        assert_eq!(a["state"]["setup_code"], CODE);
        assert_eq!(a["state"]["mcp_add"], f["mcp_add"]);
        let a = status_answer(LockState::JustSetUp, f.clone(), None);
        assert_eq!(a, json!({ "state": f }));
    }

    // --- the gate ------------------------------------------------------

    #[test]
    fn gate_per_state_and_command() {
        use LockState::*;
        let all = [
            Cmd::Status,
            Cmd::Scan,
            Cmd::Wifi,
            Cmd::Hostname,
            Cmd::Login,
            Cmd::Unlock,
            Cmd::Guided,
            Cmd::Help,
        ];
        for st in [Open, JustSetUp, Unlocked] {
            for c in all {
                assert_eq!(gate(st, c), Gate::Allow, "{st:?} {c:?}");
            }
        }
        assert_eq!(gate(Locked, Cmd::Status), Gate::Reduced);
        assert_eq!(gate(Locked, Cmd::Unlock), Gate::Allow);
        assert_eq!(gate(Locked, Cmd::Help), Gate::Allow);
        for c in [Cmd::Scan, Cmd::Wifi, Cmd::Hostname, Cmd::Login, Cmd::Guided] {
            assert_eq!(gate(Locked, c), Gate::Refuse(Refusal::Locked), "{c:?}");
        }
    }

    #[test]
    fn commands_by_name() {
        for (n, c) in [
            ("status", Cmd::Status),
            ("scan", Cmd::Scan),
            ("wifi", Cmd::Wifi),
            ("hostname", Cmd::Hostname),
            ("login", Cmd::Login),
            ("unlock", Cmd::Unlock),
        ] {
            assert_eq!(Cmd::from_json(n), Some(c));
        }
        assert_eq!(Cmd::from_json("reboot"), None);
        assert_eq!(Cmd::from_text(""), Some(Cmd::Guided));
        assert_eq!(Cmd::from_text(" setup "), Some(Cmd::Guided));
        assert_eq!(Cmd::from_text("name"), Some(Cmd::Hostname));
        assert_eq!(Cmd::from_text("?"), Some(Cmd::Help));
        assert_eq!(Cmd::from_text("unlock"), Some(Cmd::Unlock));
        assert_eq!(Cmd::from_text("sh"), None);
    }

    #[test]
    fn each_refusal_is_machine_readable() {
        let s = Duration::from_secs;
        let cases = [
            (Refusal::Locked, "locked", None),
            (
                Refusal::WrongCode { retry_after: s(0) },
                "wrong_code",
                Some(0),
            ),
            (
                Refusal::WrongCode { retry_after: s(4) },
                "wrong_code",
                Some(4),
            ),
            (Refusal::NoCode, "no_code", None),
            (
                Refusal::TryLater {
                    retry_after: Duration::from_millis(1200),
                },
                "try_later",
                Some(2),
            ),
        ];
        for (r, reason, secs) in cases {
            let v = r.to_json();
            assert_eq!(v["ok"], false, "{v}");
            assert_eq!(v["reason"], reason, "{v}");
            assert!(v["error"].as_str().is_some_and(|e| !e.is_empty()), "{v}");
            assert_eq!(v["locked"], true, "{v}");
            match secs {
                Some(n) => assert_eq!(v["retry_after_s"], n, "{v}"),
                None => assert!(v.get("retry_after_s").is_none(), "{v}"),
            }
            assert!(!v.to_string().contains('\n'));
        }
        assert_eq!(
            Refusal::from(LockError::NoCode),
            Refusal::NoCode,
            "core errors map"
        );
        assert_eq!(
            Refusal::from(LockError::Wrong { retry_after: s(1) }),
            Refusal::WrongCode { retry_after: s(1) }
        );
        assert_eq!(
            Refusal::from(LockError::TryLater { retry_after: s(2) }),
            Refusal::TryLater { retry_after: s(2) }
        );
    }

    // --- unlock --------------------------------------------------------

    #[test]
    fn unlock_requests_parse_and_never_echo_the_code() {
        let r = parse_unlock(r#"{"cmd":"unlock","id":5,"code":"abcd-efgh"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(r.id, json!(5));
        assert_eq!(r.code, "abcd-efgh");
        assert!(!format!("{r:?}").contains("abcd"), "{r:?}");
        assert!(parse_unlock(r#"{"cmd":"status"}"#).is_none());
        assert!(parse_unlock("{nope").is_none());
        for bad in [
            r#"{"cmd":"unlock","id":1}"#,
            r#"{"cmd":"unlock","id":1,"code":7}"#,
            r#"{"cmd":"unlock","id":1,"code":"SECRETXY","exec":"sh"}"#,
        ] {
            let (id, e) = parse_unlock(bad).unwrap().unwrap_err();
            assert_eq!(id, json!(1));
            assert!(e.starts_with("bad command"), "{e}");
            assert!(!e.contains("SECRETXY"), "{e}");
        }
    }

    #[test]
    fn right_code_in_any_case_and_without_dash_unlocks() {
        for typed in ["ABCD-EFGH", "abcdefgh", " abCD efgh "] {
            let d = Dir::set_up("right", CODE, 0);
            let lock = SetupLock::open(&d.0);
            let mut s = Session::start(&lock);
            let o = block_on(unlock(&mut s, &lock, typed));
            assert_eq!(o, UnlockOutcome::Unlocked, "{typed}");
            assert_eq!(s.state(), LockState::Unlocked);
            assert!(!lock.is_locked());
            let v = o.to_json();
            assert_eq!(v, json!({ "ok": true, "unlocked": true, "locked": false }));
            assert_eq!(gate(s.state(), Cmd::Wifi), Gate::Allow);
            // the unlock ends at the hangup
            assert_eq!(s.hangup(&lock), LockState::Locked);
            assert_eq!(gate(s.state(), Cmd::Wifi), Gate::Refuse(Refusal::Locked));
        }
    }

    #[test]
    fn wrong_codes_then_a_wait() {
        let d = Dir::set_up("wrong", CODE, 0);
        let lock = SetupLock::open(&d.0);
        let mut s = Session::start(&lock);
        for _ in 0..super::super::FREE_WRONG - 1 {
            let o = block_on(unlock(&mut s, &lock, "WXYZ-WXYZ"));
            assert_eq!(
                o,
                UnlockOutcome::Refused(Refusal::WrongCode {
                    retry_after: Duration::ZERO
                })
            );
            assert!(!o.to_json().to_string().contains("WXYZ"));
        }
        let o = block_on(unlock(&mut s, &lock, "WXYZ-WXYZ"));
        let v = o.to_json();
        assert_eq!(v["reason"], "wrong_code", "{v}");
        assert_eq!(v["retry_after_s"], 1, "{v}");
        assert_eq!(s.state(), LockState::Locked);
        // during the wait even the right code is not checked
        let o = block_on(unlock(&mut s, &lock, CODE));
        let v = o.to_json();
        assert_eq!(v["reason"], "try_later", "{v}");
        assert_eq!(v["retry_after_s"], 1, "{v}");
        assert!(lock.is_locked());
        assert!(o.message().starts_with("The setup code"), "{}", o.message());
    }

    #[test]
    fn a_restart_keeps_the_wait() {
        let d = Dir::set_up("restart-wait", CODE, super::super::FREE_WRONG + 2);
        let lock = SetupLock::open(&d.0);
        let mut s = Session::start(&lock);
        let v = block_on(unlock(&mut s, &lock, CODE)).to_json();
        assert_eq!(v["reason"], "try_later", "{v}");
        assert_eq!(v["retry_after_s"], 4, "{v}");
    }

    #[test]
    fn unlock_when_not_locked_checks_nothing() {
        let d = Dir::new("not-locked");
        let lock = SetupLock::open(&d.0);
        lock.observe(&ts("NeedsLogin"));
        let mut s = Session::start(&lock);
        let o = block_on(unlock(&mut s, &lock, "WXYZ-WXYZ"));
        assert_eq!(o, UnlockOutcome::NotLocked);
        assert_eq!(o.to_json()["ok"], true);
        assert_eq!(o.to_json()["locked"], false);
    }

    #[test]
    fn unlock_messages_for_the_terminal() {
        assert!(UnlockOutcome::Unlocked.message().starts_with("Unlocked"));
        let m = UnlockOutcome::Refused(Refusal::NoCode).message();
        assert_eq!(m, "This unit has no setup code.");
        assert_eq!(
            UnlockOutcome::Refused(Refusal::NoCode).to_json()["reason"],
            "no_code"
        );
    }
}
