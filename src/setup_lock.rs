//! The lock of the USB setup console (plan #625, owner-approved 2026-12-28).
//!
//! An unconfigured unit has an open setup console: whoever plugs it into a
//! PC sets up Wi-Fi, the name and the tailnet. Once it is set up, the cable
//! goes to the device under test, which is the USB host and must not be able
//! to change those settings. This module holds what decides that:
//!
//! - the **setup code**: 8 symbols in two groups (`K7QM-4XRD`) from an
//!   alphabet without look-alikes, drawn from `/dev/urandom` without modulo
//!   bias. It is kept in `<state-dir>/setup-lock.json` (mode 0600, written
//!   atomically), never logged (`SetupCode`'s `Debug` is redacted and no
//!   tracing field holds it) and never put in the status file.
//! - the persistent **set-up flag**, set the first time Tailscale reports
//!   `Running` (`observe`). Expiry, `NeedsLogin`, `Stopped` or a lost Wi-Fi
//!   never clear it; only `clear` does (the tailnet page's "Tailscale, log
//!   out").
//! - the **session**, in memory: locked or unlocked. A service start begins
//!   locked when the unit is set up. A right code (`try_unlock`) or being set
//!   up in this session unlocks it, so the person still at the PC can correct
//!   a mistake; `relock` (the cable was unplugged) locks it again.
//! - the **unplug watcher** (`watch_unplug`, `UdcWatch`): reads
//!   `/sys/class/udc/<udc>/state` about once a second and calls `relock`
//!   when it leaves `configured` (to `not attached`, `suspended`, anything
//!   else, or no UDC at all; the first read only records the state). Plan
//!   #625's udc-detect read the state as `configured` throughout on
//!   tailvision-01 and found that no uevent is sent, hence the polling. A
//!   host suspend, USB reset or re-enumeration relocks too, which is safe.
//!   Its limit: a replug faster than one poll can read `configured` again
//!   before the watcher sees the change, so the primary trigger is meant to
//!   be the setup console's own hangup/EIO on `/dev/ttyGS0`
//!   (`gserial_disconnect`), which is the console item's wiring, not this
//!   module's. Where the USB-C port is also the unit's supply, unplugging
//!   powers it off and the restart locks anyway. Not seen on hardware yet:
//!   an actual unplug of tailvision-01 with a separate supply attached; the
//!   transitions are driven by host tests over a temp sysfs only.
//! - the **wrong-code delay** (`delay_after`): free for the first
//!   `FREE_WRONG` wrong codes, then doubling from 1 s up to 15 minutes. The
//!   count is on disk before a wrong answer is returned, and a service start
//!   with a count above the threshold waits the full current delay again from
//!   the start, so restarting gives no free guesses. Only monotonic time is
//!   used: the LicheeRV may boot without the clock set. The lock file is
//!   fsynced and so is its directory after the rename; if the higher count
//!   cannot be written, the guess is answered `TryLater` (not `Wrong`) and
//!   the delay stands, so a power cut right after an answer cannot drop it.
//! - the **migration** of units set up before this version: with no lock file
//!   yet, a unit whose Tailscale is logged in (`Running`, `Stopped` or
//!   `Starting`) counts as set up, gets a code and starts locked, even when
//!   Tailscale says so only after `MIGRATION_WAIT`. Only `NeedsLogin` and
//!   `NeedsMachineAuth` mean never on a tailnet: the unit stays unconfigured
//!   and is never locked. While Tailscale says neither (the command fails or
//!   reports no state, e.g. at boot) the unit counts as locked, at most
//!   `MIGRATION_WAIT`; after that the session opens but nothing is written,
//!   so the next start migrates again and a later logged-in answer in this
//!   session still locks.
//! - **after `clear`** (logout) the next observation may be a `Running` read
//!   before the logout (the supervisor reads the status, then calls
//!   `observe`); a `Running` in that first observation does not set the unit
//!   up again. Any later observation counts as usual.
//!
//! - the **boot file** (offline recovery for a forgotten code): a file named
//!   `usb-setup` on the boot partition (`board::boot_file`). When the service
//!   opens the lock (`of`, at start) and finds it, the session is unlocked
//!   (`unlock_for_session`) and the file is deleted, so it works once; the
//!   partition is writable on the LicheeRV image. If the delete fails the
//!   file is kept, a warning is logged and the console stays open for this
//!   run (the file would open it again after a restart). The unlock ends like
//!   a code unlock: at `relock` (unplug) or restart, also when it was given
//!   during the migration wait. It changes nothing else: the set-up flag, the
//!   code and the wrong-code count stay. An unconfigured unit is open
//!   anyway; the file is still removed. Tests use `open_with_boot_file`.
//!
//! Where it lives: the lock is not a field of `App` (the App builders of
//! web.rs, main.rs and the setup console's tests stay as they are). It sits
//! in `supervisor::NetState`, which those builders already create with
//! `Default`, as a `OnceLock` opened on first use from `app.cli.state_dir`;
//! reach it with [`of`].

pub mod console;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

/// Symbols of a setup code: no 0 O 1 I L.
const ALPHABET: &[u8; 31] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
/// Symbols in a code, without the dash.
pub const CODE_LEN: usize = 8;
/// Wrong codes in a row that cost no delay.
pub const FREE_WRONG: u32 = 3;
/// The longest wait between two guesses.
pub const MAX_DELAY: Duration = Duration::from_secs(15 * 60);
/// How long a first start without a lock file waits for Tailscale to say
/// whether the unit is on a tailnet before it counts as unconfigured.
const MIGRATION_WAIT: Duration = Duration::from_secs(180);
/// The offline-recovery file on the boot partition.
pub const BOOT_FILE_NAME: &str = "usb-setup";
/// The lock file in the state directory.
pub const FILE_NAME: &str = "setup-lock.json";
/// setup-lock.json holds a flag, a code and a number: far below this.
const MAX_FILE_BYTES: u64 = 4 * 1024;

/// A setup code in its display form (`XXXX-XXXX`). `Debug` does not show
/// it, so it cannot reach a log by `?code`; read it with `as_str` only where
/// it is meant to be shown.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct SetupCode(String);

impl std::fmt::Debug for SetupCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SetupCode(<redacted>)")
    }
}

impl SetupCode {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The display form of `s`, if it normalises to a valid code.
    fn parse(s: &str) -> Option<SetupCode> {
        let n = normalize(s);
        (n.len() == CODE_LEN && n.bytes().all(|b| ALPHABET.contains(&b)))
            .then(|| SetupCode(format!("{}-{}", &n[..4], &n[4..])))
    }
}

/// A fresh code from the kernel's RNG.
pub fn generate_code() -> Result<SetupCode> {
    let mut urandom = std::fs::File::open("/dev/urandom").context("open /dev/urandom")?;
    code_from(|buf| std::io::Read::read_exact(&mut urandom, buf).context("read /dev/urandom"))
}

/// Draws a code from `fill` by rejection sampling: a byte counts only below
/// the largest multiple of the alphabet's length, so every symbol is equally
/// likely (no modulo bias).
fn code_from(mut fill: impl FnMut(&mut [u8]) -> Result<()>) -> Result<SetupCode> {
    let limit = 256 - 256 % ALPHABET.len();
    let mut symbols = Vec::with_capacity(CODE_LEN);
    let mut buf = [0u8; 32];
    // Each byte is kept with probability 248/256; 64 rounds of 32 bytes
    // failing to yield 8 means `fill` is broken, not unlucky.
    for _ in 0..64 {
        fill(&mut buf)?;
        for &b in &buf {
            if usize::from(b) < limit && symbols.len() < CODE_LEN {
                symbols.push(ALPHABET[usize::from(b) % ALPHABET.len()]);
            }
        }
        if symbols.len() == CODE_LEN {
            let s = String::from_utf8(symbols).expect("ASCII alphabet");
            return Ok(SetupCode(format!("{}-{}", &s[..4], &s[4..])));
        }
    }
    anyhow::bail!("the random source yields no usable bytes")
}

/// What a typed code is compared as: uppercase, without dashes and spaces.
/// Bounded, so a huge input costs nothing (it cannot match anyway).
pub fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .take(4 * CODE_LEN)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Whether `typed` is `stored`, ignoring case, dashes and spaces. Compares
/// the normalised forms over a fixed length with an XOR fold and no early
/// return, so the time does not tell how much of a guess was right. (The
/// length of a code is public.)
pub fn codes_match(stored: &str, typed: &str) -> bool {
    let a = normalize(stored);
    let b = normalize(typed);
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = 0u8;
    for i in 0..CODE_LEN {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= x ^ y;
    }
    let lengths_ok = (a.len() == CODE_LEN) & (b.len() == CODE_LEN);
    std::hint::black_box(diff) == 0 && lengths_ok
}

/// The wait before the next guess after `wrong` wrong codes in a row: none
/// for the first `FREE_WRONG`, then 1 s, 2 s, 4 s, ... up to `MAX_DELAY`.
pub fn delay_after(wrong: u32) -> Duration {
    if wrong < FREE_WRONG {
        return Duration::ZERO;
    }
    let doublings = wrong - FREE_WRONG;
    if doublings >= 32 {
        return MAX_DELAY;
    }
    Duration::from_secs(1u64 << doublings).min(MAX_DELAY)
}

/// Why `try_unlock` did not unlock.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // used by the console wiring (plan #625)
pub enum LockError {
    /// Not the code. The next guess is checked after `retry_after`.
    Wrong { retry_after: Duration },
    /// The unit has no code (not set up, or none could be generated): there
    /// is nothing to unlock with.
    NoCode,
    /// The guess was not answered: counting it on disk failed, so it is
    /// neither right nor wrong. Try again after `retry_after`.
    TryLater { retry_after: Duration },
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LockError::Wrong { retry_after } => write!(
                f,
                "wrong setup code; next try in {} s",
                retry_after.as_secs()
            ),
            LockError::NoCode => f.write_str("this unit has no setup code"),
            LockError::TryLater { retry_after } => write!(
                f,
                "the setup code could not be checked; try again in {} s",
                retry_after.as_secs()
            ),
        }
    }
}

impl std::error::Error for LockError {}

/// What setup-lock.json holds.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
struct Persisted {
    #[serde(default)]
    set_up: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    code: Option<SetupCode>,
    /// Wrong codes in a row.
    #[serde(default)]
    wrong: u32,
}

struct Inner {
    file: Persisted,
    /// No lock file at start and Tailscale has not yet said whether the unit
    /// is on a tailnet: the migration is open until this deadline.
    migrating_until: Option<Instant>,
    /// The migration's deadline passed while Tailscale said nothing: the
    /// session is open, nothing is written, and a later answer still decides.
    migration_waited: bool,
    /// `clear` ran and no observation came since: the next one may have been
    /// read before the logout, so its `Running` does not set the unit up.
    after_clear: bool,
    /// Unlocked by the boot file: stays so through the migration until `relock`.
    boot_open: bool,
    /// The session: false once unlocked (or never locked) until `relock`.
    locked: bool,
    /// The earliest moment the next guess is checked.
    next_guess: Instant,
    /// A change that could not be written yet; retried by `observe`.
    dirty: bool,
}

pub struct SetupLock {
    path: PathBuf,
    inner: Mutex<Inner>,
    /// One guess at a time: held across the wait and the check, so parallel
    /// callers cannot share one wait.
    guess: tokio::sync::Mutex<()>,
}

/// The unit's setup lock, opened on first use from `--state-dir`.
pub fn of(app: &crate::App) -> &SetupLock {
    app.net.setup_lock.get_or_init(|| {
        SetupLock::open_with_boot_file(
            &app.cli.state_dir,
            Path::new(&crate::board::boot_file(BOOT_FILE_NAME)),
        )
    })
}

impl SetupLock {
    /// Opens the lock file in `state_dir`. A missing file starts the
    /// migration (see `observe`); one that cannot be read or parsed is
    /// treated the same way, so the unit's Tailscale state decides.
    pub fn open(state_dir: &Path) -> SetupLock {
        Self::open_with(state_dir, MIGRATION_WAIT)
    }

    fn open_with(state_dir: &Path, migration_wait: Duration) -> SetupLock {
        let path = state_dir.join(FILE_NAME);
        let now = Instant::now();
        let (file, migrating_until) = match load(&path) {
            Ok(Some(file)) => (file, None),
            Ok(None) => (Persisted::default(), Some(now + migration_wait)),
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "setup lock unreadable; deciding from Tailscale again");
                (Persisted::default(), Some(now + migration_wait))
            }
        };
        // A restart costs the full current delay again: no free guesses.
        let next_guess = now + delay_after(file.wrong);
        let lock = SetupLock {
            path,
            inner: Mutex::new(Inner {
                locked: file.set_up || migrating_until.is_some(),
                file,
                migrating_until,
                migration_waited: false,
                after_clear: false,
                boot_open: false,
                next_guess,
                dirty: false,
            }),
            guess: tokio::sync::Mutex::new(()),
        };
        {
            let mut g = lock.inner();
            lock.ensure_code(&mut g);
        }
        lock
    }

    /// Like `open`, then handles the offline-recovery file at `boot_file`: if
    /// it exists the session is unlocked and the file deleted (kept, with a
    /// warning, if that fails).
    pub fn open_with_boot_file(state_dir: &Path, boot_file: &Path) -> SetupLock {
        let lock = Self::open(state_dir);
        lock.take_boot_file(boot_file);
        lock
    }

    fn take_boot_file(&self, path: &Path) {
        // symlink_metadata: a dangling link still counts as a file to remove.
        if std::fs::symlink_metadata(path).is_err() {
            return;
        }
        self.unlock_for_session();
        match std::fs::remove_file(path) {
            Ok(()) => tracing::info!(
                file = %path.display(),
                "setup console unlocked by the boot file; the file is deleted"
            ),
            Err(e) => tracing::warn!(
                file = %path.display(),
                error = %e,
                "setup console unlocked by the boot file, which could not be deleted; it stays open at every start while the file exists"
            ),
        }
    }

    /// Unlocks this session without a code (the boot file). Keeps the set-up
    /// flag, the code and the wrong-code count; ends at `relock` or restart.
    pub fn unlock_for_session(&self) {
        let mut g = self.inner();
        g.boot_open = true;
        g.locked = false;
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        // The state stays consistent even if a holder panicked.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes the state; on failure keeps it in memory and retries later.
    fn save(&self, g: &mut Inner) {
        match store(&self.path, &g.file) {
            Ok(()) => g.dirty = false,
            Err(e) => {
                g.dirty = true;
                tracing::warn!(error = %format!("{e:#}"), "could not write the setup lock");
            }
        }
    }

    /// A set-up unit always has a code (a missing or invalid one is replaced).
    fn ensure_code(&self, g: &mut Inner) {
        if g.file.set_up && g.file.code.is_none() {
            match generate_code() {
                Ok(c) => {
                    g.file.code = Some(c);
                    self.save(g);
                    tracing::info!(
                        "generated a setup code; read it on the setup page over the tailnet"
                    );
                }
                Err(e) => {
                    tracing::warn!(error = %format!("{e:#}"), "could not generate a setup code")
                }
            }
        }
    }

    /// Opens the session of a migration whose time is up while Tailscale has
    /// not said whether the unit is on a tailnet (the command fails or
    /// reports no state): a unit that was never on one is never locked out.
    /// Nothing is written and the migration stays undecided, so a later
    /// logged-in answer still sets up and locks (`observe`), and the next
    /// start asks again.
    fn settle(&self, g: &mut Inner) {
        if !g.migration_waited && g.migrating_until.is_some_and(|t| Instant::now() >= t) {
            tracing::info!(
                "setup lock: Tailscale has not said whether the unit is on a tailnet; the setup console is open for now"
            );
            g.migration_waited = true;
            g.locked = false;
        }
    }

    fn finish_migration(&self, g: &mut Inner, set_up: bool) {
        g.migrating_until = None;
        g.migration_waited = false;
        g.file.set_up = set_up;
        g.locked = set_up && !g.boot_open;
        self.save(g);
        self.ensure_code(g);
    }

    /// Takes one look at Tailscale (the supervisor's tick, and once at
    /// start). The first `Running` marks the unit set up and gives it a code;
    /// the session stays unlocked, unless this is the migration of a unit set
    /// up before this version, which starts locked (there `Stopped` and
    /// `Starting` count as set up too). Nothing here ever clears the flag:
    /// expiry, `NeedsLogin`, `Stopped` and a lost Wi-Fi leave it. The first
    /// observation after `clear` cannot set the unit up (it may be stale).
    pub fn observe(&self, ts: &crate::tailscale::Status) {
        let mut g = self.inner();
        let maybe_stale = std::mem::take(&mut g.after_clear);
        if g.migrating_until.is_some() {
            match on_a_tailnet(ts) {
                Some(true) => {
                    tracing::info!(
                        state = %ts.backend_state,
                        "setup lock: set up before this version (Tailscale is logged in); the setup console is locked"
                    );
                    self.finish_migration(&mut g, true);
                }
                Some(false) => self.finish_migration(&mut g, false),
                None => self.settle(&mut g),
            }
            return;
        }
        if ts.is_running() && !g.file.set_up && maybe_stale {
            tracing::info!(
                "setup lock: Running right after the logout may predate it; not set up until the next look"
            );
        } else if ts.is_running() && !g.file.set_up {
            g.file.set_up = true;
            self.save(&mut g);
            tracing::info!(
                "setup lock: the unit is set up; the setup console locks at the next restart or unplug"
            );
        }
        self.ensure_code(&mut g);
        if g.dirty {
            self.save(&mut g);
        }
    }

    pub fn is_set_up(&self) -> bool {
        let mut g = self.inner();
        self.settle(&mut g);
        g.file.set_up
    }

    /// Whether the console must refuse changes now.
    #[cfg_attr(not(test), allow(dead_code))] // used by the console wiring (plan #625)
    pub fn is_locked(&self) -> bool {
        let mut g = self.inner();
        self.settle(&mut g);
        g.locked
    }

    /// Ends this session's unlock (the cable was unplugged). An unconfigured
    /// unit stays open.
    pub fn relock(&self) {
        let mut g = self.inner();
        g.boot_open = false;
        g.locked = g.file.set_up || (g.migrating_until.is_some() && !g.migration_waited);
    }

    /// How long until the next guess is checked.
    #[cfg_attr(not(test), allow(dead_code))] // used by the console wiring (plan #625)
    pub fn retry_after(&self) -> Duration {
        self.inner()
            .next_guess
            .saturating_duration_since(Instant::now())
    }

    /// Checks `code` after waiting the current delay; a right one unlocks
    /// the session. Cancel-safe: dropped while waiting, it has changed
    /// nothing and the wait still stands for the next caller.
    #[cfg_attr(not(test), allow(dead_code))] // used by the console wiring (plan #625)
    pub async fn try_unlock(&self, code: &str) -> Result<(), LockError> {
        let _turn = self.guess.lock().await;
        let next = {
            let g = self.inner();
            if g.file.code.is_none() {
                return Err(LockError::NoCode);
            }
            g.next_guess
        };
        tokio::time::sleep_until(tokio::time::Instant::from_std(next)).await;
        let mut g = self.inner();
        let Some(stored) = g.file.code.clone() else {
            return Err(LockError::NoCode);
        };
        if codes_match(stored.as_str(), code) {
            g.locked = false;
            g.next_guess = Instant::now();
            if g.file.wrong != 0 {
                g.file.wrong = 0;
                self.save(&mut g);
            }
            tracing::info!("setup console unlocked with the setup code");
            Ok(())
        } else {
            g.file.wrong = g.file.wrong.saturating_add(1);
            let retry_after = delay_after(g.file.wrong);
            g.next_guess = Instant::now() + retry_after;
            // On disk before the answer goes out. If it cannot be written the
            // guess gets no answer: a "wrong" whose count a power cut could
            // drop would be a free guess. The count and the delay stay in
            // memory (written again by the next save).
            if let Err(e) = store(&self.path, &g.file) {
                g.dirty = true;
                tracing::warn!(error = %format!("{e:#}"), "could not count a setup code guess; not answered");
                return Err(LockError::TryLater { retry_after });
            }
            g.dirty = false;
            tracing::warn!(wrong = g.file.wrong, "wrong setup code");
            Err(LockError::Wrong { retry_after })
        }
    }

    /// "Tailscale, log out" on the tailnet page: the unit is no longer set
    /// up, the code is gone and the next setup needs none.
    pub fn clear(&self) {
        let mut g = self.inner();
        g.file = Persisted::default();
        g.migrating_until = None;
        g.migration_waited = false;
        g.after_clear = true;
        g.locked = false;
        g.next_guess = Instant::now();
        self.save(&mut g);
        tracing::info!("setup lock cleared; the unit can be set up anew without a code");
    }

    /// Replaces the code (the tailnet page's "new code") and forgives the
    /// wrong codes counted so far: whoever asks is on the tailnet.
    pub fn new_code(&self) -> Result<SetupCode> {
        let code = generate_code()?;
        let mut g = self.inner();
        g.file.code = Some(code.clone());
        g.file.wrong = 0;
        g.next_guess = Instant::now();
        store(&self.path, &g.file).inspect_err(|_| g.dirty = true)?;
        g.dirty = false;
        tracing::info!("generated a new setup code");
        Ok(code)
    }

    /// The current code, for the setup page over the tailnet only (exactly
    /// like the access key: never the hotspot, the LAN or the USB console).
    pub fn code_for_tailnet(&self) -> Option<SetupCode> {
        self.inner().file.code.clone()
    }
}

/// What a migration learns from Tailscale: `Some(true)` when it is logged in
/// (`Running`, or `Stopped`/`Starting`, which need a node key), `Some(false)`
/// when it says it has no (valid) login, `None` when it says neither (the
/// command failed, no state yet, or a state this version does not know).
fn on_a_tailnet(ts: &crate::tailscale::Status) -> Option<bool> {
    match ts.backend_state.as_str() {
        "Running" | "Stopped" | "Starting" => Some(true),
        "NeedsLogin" | "NeedsMachineAuth" => Some(false),
        _ => None,
    }
}

/// `None` when there is no lock file yet.
fn load(path: &Path) -> Result<Option<Persisted>> {
    use std::io::Read;
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("read {}", path.display()))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        anyhow::bail!(
            "parse {}: larger than {MAX_FILE_BYTES} bytes",
            path.display()
        );
    }
    // No `with_context` naming the content: the file holds the code.
    let mut p: Persisted =
        serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))?;
    p.code = p.code.and_then(|c| SetupCode::parse(c.as_str()));
    Ok(Some(p))
}

/// Writes `p` to `path` with mode 0600 through a temp file and a rename.
fn store(path: &Path, p: &Persisted) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .with_context(|| format!("write {}", tmp.display()))?;
    // `mode` only applies on creation; a stale temp file may be wider.
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    f.write_all(&serde_json::to_vec_pretty(p)?)?;
    f.sync_all()?;
    std::fs::rename(&tmp, path).with_context(|| format!("rename to {}", path.display()))?;
    // The rename is durable only once the directory entry is.
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    std::fs::File::open(dir)
        .and_then(|d| d.sync_all())
        .with_context(|| format!("sync {}", dir.display()))
}

/// How often the unplug watcher reads the UDC state.
const UDC_POLL: Duration = Duration::from_secs(1);
/// The UDC state while a host has the gadget configured.
const UDC_CONFIGURED: &str = "configured";

/// Follows the state of the first UDC under a `/sys/class/udc`-like root
/// and says when the cable was unplugged (the state left `configured`).
pub struct UdcWatch {
    root: PathBuf,
    /// The last state read; `None` before the first read, `Some(None)`
    /// while there is no UDC or no readable state.
    last: Option<Option<String>>,
}

impl UdcWatch {
    pub fn new(root: &Path) -> UdcWatch {
        UdcWatch {
            root: root.to_path_buf(),
            last: None,
        }
    }

    fn read(&self) -> Option<String> {
        let udc = crate::gadget::first_udc(&self.root)?;
        let s = std::fs::read_to_string(self.root.join(udc).join("state")).ok()?;
        Some(s.trim().to_string())
    }

    /// Reads the state once; true when it left `configured` since the last
    /// read. The first read only records the state.
    pub fn step(&mut self) -> bool {
        let now = self.read();
        let was_configured = matches!(&self.last, Some(Some(s)) if s == UDC_CONFIGURED);
        let left = was_configured && now.as_deref() != Some(UDC_CONFIGURED);
        if self.last.as_ref() != Some(&now) {
            tracing::debug!(state = ?now, "USB device controller state");
        }
        self.last = Some(now);
        left
    }

    /// One read: relocks `lock` when the cable was unplugged.
    pub fn poll(&mut self, lock: &SetupLock) {
        if self.step() {
            tracing::info!("USB cable unplugged from the host: setup console locked again");
            lock.relock();
        }
    }
}

/// Relocks the setup console's session whenever the UDC state under
/// `/sys/class/udc` leaves `configured`. Runs for the service's life.
pub async fn watch_unplug(app: crate::App) {
    let mut w = UdcWatch::new(Path::new("/sys/class/udc"));
    let mut tick = tokio::time::interval(UDC_POLL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        w.poll(of(&app));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tailscale::Status;

    /// A fresh scratch state directory, removed when the guard drops.
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!(
                "tailvision-setup-lock-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn file(&self) -> PathBuf {
            self.0.join(FILE_NAME)
        }
        fn text(&self) -> String {
            std::fs::read_to_string(self.file()).unwrap()
        }
        fn persisted(&self) -> Persisted {
            load(&self.file()).unwrap().unwrap()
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

    /// A unit set up in an earlier session: locked on open.
    fn set_up_unit(d: &Dir) -> SetupLock {
        let l = SetupLock::open(&d.0);
        l.observe(&ts("NeedsLogin"));
        l.observe(&ts("Running"));
        drop(l);
        SetupLock::open(&d.0)
    }

    fn code_of(l: &SetupLock) -> String {
        l.code_for_tailnet().unwrap().as_str().to_string()
    }

    // --- the boot file ----------------------------------------------------

    #[test]
    fn boot_file_unlocks_once_and_is_deleted() {
        let d = Dir::new("boot-present");
        drop(set_up_unit(&d));
        let code = code_of(&SetupLock::open(&d.0));
        let f = d.0.join("usb-setup");
        std::fs::write(&f, "").unwrap();
        let l = SetupLock::open_with_boot_file(&d.0, &f);
        assert!(!l.is_locked());
        assert!(!f.exists());
        assert!(l.is_set_up());
        assert_eq!(code_of(&l), code);
        drop(l);
        // Restart with the file gone: locked again.
        assert!(SetupLock::open_with_boot_file(&d.0, &f).is_locked());
    }

    #[test]
    fn boot_file_keeps_the_wrong_count() {
        let d = Dir::new("boot-wrong");
        drop(set_up_unit(&d));
        let mut p = d.persisted();
        p.wrong = 5;
        store(&d.file(), &p).unwrap();
        let f = d.0.join("usb-setup");
        std::fs::write(&f, "").unwrap();
        let l = SetupLock::open_with_boot_file(&d.0, &f);
        assert!(!l.is_locked());
        assert_eq!(d.persisted().wrong, 5);
    }

    #[test]
    fn boot_file_that_cannot_be_deleted_stays_and_console_stays_open() {
        use std::os::unix::fs::PermissionsExt;
        let d = Dir::new("boot-ro");
        drop(set_up_unit(&d));
        let boot = d.0.join("boot");
        std::fs::create_dir(&boot).unwrap();
        let f = boot.join("usb-setup");
        std::fs::write(&f, "").unwrap();
        std::fs::set_permissions(&boot, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Root ignores the mode: nothing to test then.
        let root = std::fs::write(boot.join("probe"), "").is_ok();
        if !root {
            let l = SetupLock::open_with_boot_file(&d.0, &f);
            assert!(!l.is_locked());
            assert!(f.exists());
            assert!(l.is_set_up());
        }
        std::fs::set_permissions(&boot, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn no_boot_file_stays_locked() {
        let d = Dir::new("boot-none");
        drop(set_up_unit(&d));
        let f = d.0.join("usb-setup");
        assert!(SetupLock::open_with_boot_file(&d.0, &f).is_locked());
    }

    #[test]
    fn boot_file_on_an_unconfigured_unit_is_handled() {
        let d = Dir::new("boot-unconfigured");
        let f = d.0.join("usb-setup");
        std::fs::write(&f, "").unwrap();
        let l = SetupLock::open_with_boot_file(&d.0, &f);
        assert!(!l.is_locked());
        assert!(!l.is_set_up());
        assert!(!f.exists());
    }

    #[test]
    fn relock_ends_the_boot_file_unlock() {
        let d = Dir::new("boot-relock");
        drop(set_up_unit(&d));
        let f = d.0.join("usb-setup");
        std::fs::write(&f, "").unwrap();
        let l = SetupLock::open_with_boot_file(&d.0, &f);
        assert!(!l.is_locked());
        l.relock();
        assert!(l.is_locked());
    }

    #[test]
    fn boot_file_unlock_survives_the_migration_until_relock() {
        let d = Dir::new("boot-migration");
        let f = d.0.join("usb-setup");
        std::fs::write(&f, "").unwrap();
        let l = SetupLock::open_with_boot_file(&d.0, &f);
        l.observe(&ts("Running")); // migration: set up before this version
        assert!(l.is_set_up());
        assert!(!l.is_locked());
        l.relock();
        assert!(l.is_locked());
    }

    // --- the code ---------------------------------------------------------

    #[test]
    fn code_has_two_groups_of_four_from_the_alphabet() {
        for _ in 0..200 {
            let c = generate_code().unwrap();
            let s = c.as_str();
            assert_eq!(s.len(), 9, "{s}");
            assert_eq!(&s[4..5], "-", "{s}");
            for b in s.bytes().filter(|&b| b != b'-') {
                assert!(ALPHABET.contains(&b), "{s}");
            }
        }
    }

    #[test]
    fn alphabet_has_no_look_alikes_and_no_repeats() {
        for b in b"0O1IL" {
            assert!(!ALPHABET.contains(b), "{}", *b as char);
        }
        let mut v = ALPHABET.to_vec();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), ALPHABET.len());
    }

    #[test]
    fn codes_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..1000 {
            assert!(seen.insert(generate_code().unwrap().0));
        }
    }

    #[test]
    fn rejection_sampling_skips_bytes_above_the_last_full_multiple() {
        // 248..=255 would bias the first symbols; they must be skipped.
        let mut round = 0;
        let c = code_from(|buf| {
            round += 1;
            for (i, b) in buf.iter_mut().enumerate() {
                *b = if i % 2 == 0 { 248 + (i as u8 % 8) } else { 31 };
            }
            Ok(())
        })
        .unwrap();
        // Only the 31s were used: 31 % 31 == 0, the first symbol.
        assert_eq!(c.as_str(), "AAAA-AAAA");
        assert_eq!(round, 1);
        // A source with nothing usable is an error, not a hang.
        assert!(
            code_from(|buf| {
                buf.fill(255);
                Ok(())
            })
            .is_err()
        );
    }

    #[test]
    fn rejection_sampling_maps_every_byte_below_the_limit() {
        let mut next = 0u8;
        let c = code_from(|buf| {
            for b in buf.iter_mut() {
                *b = next;
                next = next.wrapping_add(31);
            }
            Ok(())
        })
        .unwrap();
        // 0, 31, 62, ... are all multiples of 31: symbol 0 each time.
        assert_eq!(c.as_str(), "AAAA-AAAA");
        let mut v = 0u8;
        let c = code_from(|buf| {
            for b in buf.iter_mut() {
                *b = v;
                v += 1;
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(c.as_str(), "ABCD-EFGH");
    }

    #[test]
    fn debug_does_not_show_the_code() {
        let c = SetupCode::parse("abcd-efgh").unwrap();
        let s = format!("{c:?} {:?}", Some(c.clone()));
        assert!(!s.contains("ABCD") && !s.contains("EFGH"), "{s}");
    }

    #[test]
    fn normalize_ignores_case_dashes_and_spaces() {
        assert_eq!(normalize("k7qm-4xrd"), "K7QM4XRD");
        assert_eq!(normalize(" K7QM 4XRD\n"), "K7QM4XRD");
        assert_eq!(normalize("k-7-q-m-4-x-r-d"), "K7QM4XRD");
        assert_eq!(normalize(""), "");
        assert!(normalize(&"A".repeat(10_000)).len() <= 4 * CODE_LEN);
    }

    #[test]
    fn compare_accepts_any_spelling_and_rejects_everything_else() {
        let stored = "K7QM-4XRD";
        for ok in ["K7QM-4XRD", "k7qm4xrd", " k7qm - 4xrd ", "K7QM4XRD"] {
            assert!(codes_match(stored, ok), "{ok}");
        }
        for bad in [
            "",
            "K7QM",
            "K7QM-4XR",
            "K7QM-4XRE",
            // Differs only in the high nibble (D 0x44, T 0x54).
            "K7QM-4XRT",
            "J7QM-4XRD",
            "K7QM-4XRDA",
            "K7QM-4XRD-K7QM-4XRD",
            "K7QM\u{0}4XRD",
        ] {
            assert!(!codes_match(stored, bad), "{bad:?}");
        }
        // Two short inputs are never equal, not even to each other.
        assert!(!codes_match("", ""));
        assert!(!codes_match("AB", "AB"));
    }

    #[test]
    fn parse_keeps_only_valid_codes() {
        assert_eq!(SetupCode::parse("k7qm4xrd").unwrap().as_str(), "K7QM-4XRD");
        for bad in ["K7QM-4XR0", "K7QM-4XRO", "short", "K7QM-4XRD-X"] {
            assert!(SetupCode::parse(bad).is_none(), "{bad}");
        }
    }

    // --- the delay ----------------------------------------------------------

    #[test]
    fn delay_schedule() {
        let s = |n| Duration::from_secs(n);
        for (wrong, want) in [
            (0, s(0)),
            (1, s(0)),
            (2, s(0)),
            (3, s(1)),
            (4, s(2)),
            (5, s(4)),
            (6, s(8)),
            (12, s(512)),
            (13, MAX_DELAY),
            (14, MAX_DELAY),
            (40, MAX_DELAY),
            (u32::MAX, MAX_DELAY),
        ] {
            assert_eq!(delay_after(wrong), want, "after {wrong} wrong");
        }
        assert_eq!(MAX_DELAY, s(900));
    }

    // --- storage ------------------------------------------------------------

    #[test]
    fn file_is_mode_0600_and_tmp_is_gone() {
        use std::os::unix::fs::PermissionsExt;
        let d = Dir::new("mode");
        // A stale, wider temp file from a crash must not widen the result.
        std::fs::write(d.file().with_extension("json.tmp"), "x").unwrap();
        std::fs::set_permissions(
            d.file().with_extension("json.tmp"),
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        let _l = set_up_unit(&d);
        let mode = std::fs::metadata(d.file()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{mode:o}");
        assert!(!d.file().with_extension("json.tmp").exists());
    }

    #[test]
    fn creates_a_missing_state_dir() {
        let d = Dir::new("mkdir");
        let nested = d.0.join("a/b");
        let l = SetupLock::open(&nested);
        l.observe(&ts("Running"));
        assert!(nested.join(FILE_NAME).is_file());
    }

    #[test]
    fn persistence_round_trip() {
        let d = Dir::new("roundtrip");
        let p = Persisted {
            set_up: true,
            code: SetupCode::parse("ABCD-EFGH"),
            wrong: 7,
        };
        store(&d.file(), &p).unwrap();
        let back = d.persisted();
        assert!(back.set_up);
        assert_eq!(back.code.unwrap().as_str(), "ABCD-EFGH");
        assert_eq!(back.wrong, 7);
        // An invalid code in the file is dropped, and a set-up unit gets a
        // fresh one on open.
        std::fs::write(d.file(), r#"{"set_up":true,"code":"0000-0000","wrong":0}"#).unwrap();
        let l = SetupLock::open(&d.0);
        let c = code_of(&l);
        assert_ne!(c, "0000-0000");
        assert!(SetupCode::parse(&c).is_some());
        assert_eq!(d.persisted().code.unwrap().as_str(), c);
    }

    #[test]
    fn an_unreadable_file_decides_from_tailscale_again() {
        let d = Dir::new("garbage");
        std::fs::write(d.file(), "not json").unwrap();
        let l = SetupLock::open(&d.0);
        l.observe(&ts("NeedsLogin"));
        assert!(!l.is_locked() && !l.is_set_up());
        let d = Dir::new("garbage2");
        std::fs::write(d.file(), "x".repeat(10_000)).unwrap();
        let l = SetupLock::open(&d.0);
        l.observe(&ts("Running"));
        assert!(l.is_locked() && l.is_set_up());
    }

    // --- set up, session, restart -------------------------------------------

    #[test]
    fn unconfigured_unit_is_open_and_has_no_code() {
        let d = Dir::new("fresh");
        let l = SetupLock::open(&d.0);
        l.observe(&ts("NeedsLogin"));
        assert!(!l.is_set_up());
        assert!(!l.is_locked());
        assert!(l.code_for_tailnet().is_none());
        assert!(!d.persisted().set_up);
    }

    #[test]
    fn set_up_in_this_session_stays_unlocked_until_restart() {
        let d = Dir::new("session");
        let l = SetupLock::open(&d.0);
        l.observe(&ts("NeedsLogin"));
        l.observe(&ts("Running"));
        assert!(l.is_set_up());
        assert!(
            !l.is_locked(),
            "the person at the PC may still correct a mistake"
        );
        let code = code_of(&l);
        assert!(SetupCode::parse(&code).is_some());
        // Another Running keeps the same code.
        l.observe(&ts("Running"));
        assert_eq!(code_of(&l), code);
        let p = d.persisted();
        assert!(p.set_up);
        assert_eq!(p.code.unwrap().as_str(), code);
        drop(l);
        // A restart locks, with the same code.
        let l = SetupLock::open(&d.0);
        assert!(l.is_set_up());
        assert!(l.is_locked());
        assert_eq!(code_of(&l), code);
    }

    #[test]
    fn relock_locks_a_set_up_unit_only() {
        let d = Dir::new("relock");
        let l = SetupLock::open(&d.0);
        l.observe(&ts("NeedsLogin"));
        l.relock();
        assert!(!l.is_locked(), "an unconfigured unit stays open");
        l.observe(&ts("Running"));
        assert!(!l.is_locked());
        l.relock();
        assert!(l.is_locked());
    }

    /// A temp `/sys/class/udc` with one UDC whose state the test sets.
    fn udc_state(d: &Dir, state: Option<&str>) {
        let u = d.0.join("udc").join("4340000.usb");
        match state {
            Some(s) => {
                std::fs::create_dir_all(&u).unwrap();
                std::fs::write(u.join("state"), format!("{s}\n")).unwrap();
            }
            None => {
                let _ = std::fs::remove_dir_all(&u);
            }
        }
    }

    #[test]
    fn udc_watch_first_read_only_records() {
        let d = Dir::new("udc-first");
        udc_state(&d, Some("not attached"));
        let mut w = UdcWatch::new(&d.0.join("udc"));
        assert!(!w.step(), "the first read records");
        udc_state(&d, Some("configured"));
        assert!(!w.step(), "plugging in is no unplug");
        assert!(!w.step(), "staying configured is no unplug");
        let mut w = UdcWatch::new(&d.0.join("udc"));
        assert!(!w.step(), "configured at the first read records only");
        udc_state(&d, Some("not attached"));
        assert!(w.step());
    }

    #[test]
    fn udc_watch_relocks_when_the_state_leaves_configured() {
        let d = Dir::new("udc-leave");
        let root = d.0.join("udc");
        for (to, why) in [
            (Some("not attached"), "unplugged"),
            (
                Some("suspended"),
                "a host suspend relocks too (udc-detect: leaves configured)",
            ),
            (Some("default"), "a USB reset relocks too"),
            (None, "the UDC is gone"),
        ] {
            udc_state(&d, Some("configured"));
            let mut w = UdcWatch::new(&root);
            assert!(!w.step());
            udc_state(&d, to);
            assert!(w.step(), "{why}");
            assert!(!w.step(), "{why}: once per transition");
        }
        // No UDC at all (host mode) never relocks.
        udc_state(&d, None);
        let mut w = UdcWatch::new(&root);
        assert!(!w.step());
        assert!(!w.step());
    }

    #[test]
    fn udc_watch_poll_relocks_the_session() {
        let d = Dir::new("udc-poll");
        let l = set_up_unit(&d);
        let code = code_of(&l);
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(l.try_unlock(&code))
            .unwrap();
        assert!(!l.is_locked());
        udc_state(&d, Some("configured"));
        let mut w = UdcWatch::new(&d.0.join("udc"));
        w.poll(&l);
        assert!(!l.is_locked(), "the first read does not relock");
        udc_state(&d, Some("not attached"));
        w.poll(&l);
        assert!(l.is_locked(), "unplugging relocks");

        // An unconfigured unit stays open on unplug.
        let d = Dir::new("udc-poll-open");
        let l = SetupLock::open(&d.0);
        l.observe(&ts("NeedsLogin"));
        udc_state(&d, Some("configured"));
        let mut w = UdcWatch::new(&d.0.join("udc"));
        w.poll(&l);
        udc_state(&d, Some("not attached"));
        w.poll(&l);
        assert!(!l.is_locked());
    }

    #[test]
    fn expiry_stop_and_wifi_loss_never_clear_the_flag() {
        let d = Dir::new("expiry");
        let l = set_up_unit(&d);
        let code = code_of(&l);
        for s in [
            "NeedsLogin",
            "NeedsMachineAuth",
            "Stopped",
            "Starting",
            "NoState",
            "unavailable",
        ] {
            l.observe(&ts(s));
            assert!(l.is_set_up(), "{s}");
            assert!(l.is_locked(), "{s}");
            assert_eq!(code_of(&l), code, "{s}");
        }
        drop(l);
        let l = SetupLock::open(&d.0);
        assert!(l.is_set_up() && l.is_locked());
        assert_eq!(code_of(&l), code);
    }

    #[test]
    fn clear_forgets_everything_and_opens() {
        let d = Dir::new("clear");
        let l = set_up_unit(&d);
        l.clear();
        assert!(!l.is_set_up());
        assert!(!l.is_locked());
        assert!(l.code_for_tailnet().is_none());
        let p = d.persisted();
        assert!(!p.set_up && p.code.is_none() && p.wrong == 0);
        drop(l);
        let l = SetupLock::open(&d.0);
        assert!(!l.is_locked());
        // Set up anew: a new code, unlocked in this session.
        l.observe(&ts("Running"));
        assert!(l.is_set_up() && !l.is_locked());
        assert!(l.code_for_tailnet().is_some());
    }

    #[tokio::test]
    async fn new_code_replaces_the_old_one_and_forgives_wrong_codes() {
        let d = Dir::new("newcode");
        let l = set_up_unit(&d);
        let old = code_of(&l);
        for _ in 0..2 {
            let _ = l.try_unlock("ZZZZ-ZZZZ").await;
        }
        let new = l.new_code().unwrap();
        assert_ne!(new.as_str(), old);
        assert_eq!(code_of(&l), new.as_str());
        let p = d.persisted();
        assert_eq!(p.code.unwrap().as_str(), new.as_str());
        assert_eq!(p.wrong, 0);
        assert_eq!(
            l.try_unlock(&old).await,
            Err(LockError::Wrong {
                retry_after: Duration::ZERO
            })
        );
        assert!(l.try_unlock(new.as_str()).await.is_ok());
    }

    // --- unlocking ------------------------------------------------------------

    #[tokio::test]
    async fn right_code_unlocks_in_any_spelling_and_resets_the_count() {
        let d = Dir::new("unlock");
        let l = set_up_unit(&d);
        let code = code_of(&l);
        let r = l.try_unlock("ZZZZ-ZZZZ").await;
        assert_eq!(
            r,
            Err(LockError::Wrong {
                retry_after: Duration::ZERO
            })
        );
        assert!(l.is_locked());
        assert_eq!(d.persisted().wrong, 1);
        let typed = code.to_lowercase().replace('-', " ");
        assert_eq!(l.try_unlock(&typed).await, Ok(()));
        assert!(!l.is_locked());
        assert_eq!(d.persisted().wrong, 0);
        // The unlock lasts until relock (unplug) or a restart.
        l.relock();
        assert!(l.is_locked());
        drop(l);
        assert!(SetupLock::open(&d.0).is_locked());
    }

    #[tokio::test]
    async fn no_code_on_an_unconfigured_unit() {
        let d = Dir::new("nocode");
        let l = SetupLock::open(&d.0);
        l.observe(&ts("NeedsLogin"));
        assert_eq!(l.try_unlock("ABCD-EFGH").await, Err(LockError::NoCode));
    }

    #[tokio::test]
    async fn wrong_codes_are_counted_on_disk_and_slow_down() {
        let d = Dir::new("wrong");
        let l = set_up_unit(&d);
        let mut window = (Instant::now(), Instant::now());
        for n in 1..=3u32 {
            let before = Instant::now();
            let r = l.try_unlock("ZZZZ-ZZZZ").await;
            window = (before, Instant::now());
            assert_eq!(
                r,
                Err(LockError::Wrong {
                    retry_after: delay_after(n)
                })
            );
            // Written before the answer came back.
            assert_eq!(d.persisted().wrong, n);
        }
        // After three, the next guess waits 1 s before it is even checked.
        // Checked against the stored deadline, not against how much of the
        // second is left now, which a loaded machine can eat.
        let deadline = l.inner().next_guess;
        assert_eq!(delay_after(3), Duration::from_secs(1));
        assert!(
            deadline >= window.0 + Duration::from_secs(1)
                && deadline <= window.1 + Duration::from_secs(1),
            "deadline is one second after the third wrong guess"
        );
        let code = code_of(&l);
        assert_eq!(l.try_unlock(&code).await, Ok(()));
        // The right code was not checked before the deadline.
        assert!(Instant::now() >= deadline);
        assert_eq!(d.persisted().wrong, 0);
        assert_eq!(l.retry_after(), Duration::ZERO);
    }

    #[tokio::test]
    async fn a_cancelled_guess_changes_nothing() {
        let d = Dir::new("cancel");
        let l = set_up_unit(&d);
        for _ in 0..3 {
            let _ = l.try_unlock("ZZZZ-ZZZZ").await;
        }
        let code = code_of(&l);
        // After three the wait is only 1 s, which a loaded machine can eat
        // between two statements. Take it to 4 s the way a restart would
        // (a count the file knows), so the wait cannot run out by accident.
        store(
            &d.file(),
            &Persisted {
                wrong: 5,
                ..d.persisted()
            },
        )
        .unwrap();
        drop(l);
        let l = SetupLock::open(&d.0);
        let r = tokio::time::timeout(Duration::from_millis(50), l.try_unlock(&code)).await;
        assert!(r.is_err(), "the guess had to wait");
        assert!(l.is_locked());
        assert_eq!(d.persisted().wrong, 5);
        assert!(l.retry_after() > Duration::ZERO, "the wait still stands");
    }

    #[tokio::test]
    async fn a_restart_keeps_the_count_and_the_full_delay() {
        let d = Dir::new("restart");
        let l = set_up_unit(&d);
        // Three free wrong codes in this session, then a fourth counted
        // by hand (as if its 1 s wait had been served).
        for _ in 0..3 {
            let _ = l.try_unlock("ZZZZ-ZZZZ").await;
        }
        store(
            &d.file(),
            &Persisted {
                wrong: 5,
                ..d.persisted()
            },
        )
        .unwrap();
        let wrong = d.persisted().wrong;
        assert_eq!(wrong, 5);
        drop(l);
        let l = SetupLock::open(&d.0);
        let r = l.retry_after();
        let full = delay_after(wrong);
        assert!(
            r > full - Duration::from_millis(500) && r <= full,
            "{r:?} vs {full:?}"
        );
        // Also from a count that only the file knows (a long-dead attacker).
        store(
            &d.file(),
            &Persisted {
                wrong: 20,
                ..d.persisted()
            },
        )
        .unwrap();
        drop(l);
        let l = SetupLock::open(&d.0);
        assert!(l.retry_after() > MAX_DELAY - Duration::from_secs(1));
    }

    // --- migration -------------------------------------------------------------

    #[test]
    fn migration_of_a_running_unit_sets_up_and_locks() {
        let d = Dir::new("mig-running");
        assert!(!d.file().exists());
        let l = SetupLock::open(&d.0);
        l.observe(&ts("Running"));
        assert!(l.is_set_up());
        assert!(l.is_locked(), "an existing unit starts locked");
        assert!(l.code_for_tailnet().is_some());
        assert!(d.persisted().set_up);
    }

    #[test]
    fn migration_of_a_unit_that_needs_a_login_stays_unconfigured() {
        let d = Dir::new("mig-login");
        let l = SetupLock::open(&d.0);
        l.observe(&ts("NeedsLogin"));
        assert!(!l.is_set_up() && !l.is_locked());
        assert!(l.code_for_tailnet().is_none());
        assert!(!d.persisted().set_up, "settled for good");
        // Later set up for the first time: unlocked in this session.
        l.observe(&ts("Running"));
        assert!(l.is_set_up() && !l.is_locked());
    }

    #[test]
    fn migration_waits_for_tailscale_then_settles_unconfigured() {
        let d = Dir::new("mig-wait");
        let l = SetupLock::open(&d.0);
        l.observe(&ts("NoState"));
        assert!(l.is_locked(), "undecided: locked for now");
        assert!(!d.file().exists());
        // Running while still undecided is the migration: locked.
        l.observe(&ts("Running"));
        assert!(l.is_set_up() && l.is_locked());

        let d = Dir::new("mig-timeout");
        let l = SetupLock::open_with(&d.0, Duration::ZERO);
        // Time is up: never on a tailnet, never locked out.
        assert!(!l.is_locked());
        assert!(!l.is_set_up());
        // Undecided, so nothing is written: the next start asks again.
        assert!(!d.file().exists());
    }

    #[tokio::test]
    async fn migration_through_the_real_status_call_without_tailscale() {
        // Under cfg(test) tailscale::status() reaches no real CLI: it is
        // "unavailable", i.e. not Running.
        let d = Dir::new("mig-real");
        let l = SetupLock::open_with(&d.0, Duration::ZERO);
        let st = crate::tailscale::status().await;
        assert!(!st.is_running(), "{st:?}");
        l.observe(&st);
        assert!(!l.is_set_up() && !l.is_locked());
        assert!(l.code_for_tailnet().is_none());
    }

    #[test]
    fn an_existing_file_is_no_migration() {
        let d = Dir::new("mig-done");
        store(&d.file(), &Persisted::default()).unwrap();
        let l = SetupLock::open(&d.0);
        assert!(
            !l.is_locked(),
            "a file that says not set up is not undecided"
        );
        // Only Running sets up.
        for st in [
            "NeedsLogin",
            "Stopped",
            "Starting",
            "NoState",
            "unavailable",
        ] {
            l.observe(&ts(st));
            assert!(!l.is_set_up() && !l.is_locked(), "{st}");
            assert!(l.code_for_tailnet().is_none(), "{st}");
        }
        // Running later is a first setup in this session, not a migration.
        l.observe(&ts("Running"));
        assert!(l.is_set_up() && !l.is_locked());
    }

    // --- the code stays out of the status file and the logs --------------------

    #[test]
    fn status_file_does_not_hold_the_code() {
        let d = Dir::new("status");
        let l = set_up_unit(&d);
        let code = code_of(&l);
        assert!(d.text().contains(&code), "the lock file is where it lives");
        let wifi = crate::netmgr::WifiStatus {
            state: "connected".into(),
            connection: Some("net-a".into()),
            ip: Some("addr-a".into()),
        };
        let st = Status {
            backend_state: "Running".into(),
            dns_name: Some("unit-a".into()),
            ..Default::default()
        };
        let text = crate::supervisor::status_text("unit-a", &wifi, true, &st, None);
        assert!(text.starts_with("tailvision status\n"), "{text}");
        assert!(!text.contains(&code), "{text}");
        assert!(!text.contains(&normalize(&code)), "{text}");
    }

    // --- lock-review fixes (plan #625 lockfix-core) ----------------------------

    /// Collects everything traced on this thread while it lives.
    struct Logs {
        buf: std::sync::Arc<Mutex<Vec<u8>>>,
        _guard: tracing::subscriber::DefaultGuard,
    }

    struct LogWriter(std::sync::Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for LogWriter {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Logs {
        fn capture() -> Logs {
            let buf = std::sync::Arc::new(Mutex::new(Vec::new()));
            let w = buf.clone();
            let sub = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::TRACE)
                .with_writer(move || LogWriter(w.clone()))
                .finish();
            Logs {
                buf,
                _guard: tracing::subscriber::set_default(sub),
            }
        }

        fn text(&self) -> String {
            String::from_utf8(self.buf.lock().unwrap().clone()).unwrap()
        }
    }

    /// A set-up unit restarted with `wrong` wrong codes on disk.
    fn with_wrong(d: &Dir, wrong: u32) -> SetupLock {
        drop(set_up_unit(d));
        store(
            &d.file(),
            &Persisted {
                wrong,
                ..d.persisted()
            },
        )
        .unwrap();
        SetupLock::open(&d.0)
    }

    #[test]
    fn migration_counts_stopped_and_starting_as_set_up() {
        for st in ["Running", "Stopped", "Starting"] {
            let d = Dir::new(&format!("mig-in-{st}"));
            let l = SetupLock::open(&d.0);
            l.observe(&ts(st));
            assert!(l.is_set_up(), "{st}");
            assert!(l.is_locked(), "{st}: an existing unit starts locked");
            assert!(l.code_for_tailnet().is_some(), "{st}");
            assert!(d.persisted().set_up, "{st}");
            drop(l);
            assert!(SetupLock::open(&d.0).is_locked(), "{st}: after a restart");
        }
    }

    #[test]
    fn migration_never_locks_a_unit_that_needs_a_login() {
        for st in ["NeedsLogin", "NeedsMachineAuth"] {
            for wait in [MIGRATION_WAIT, Duration::ZERO] {
                let d = Dir::new(&format!("mig-out-{st}-{}", wait.as_secs()));
                let l = SetupLock::open_with(&d.0, wait);
                l.observe(&ts(st));
                assert!(!l.is_set_up() && !l.is_locked(), "{st} {wait:?}");
                assert!(l.code_for_tailnet().is_none(), "{st} {wait:?}");
                assert!(!d.persisted().set_up, "{st} {wait:?}: decided for good");
                l.relock();
                assert!(!l.is_locked(), "{st} {wait:?}: relock keeps it open");
                // Decided: a later Stopped is no migration and sets nothing up.
                l.observe(&ts("Stopped"));
                assert!(!l.is_set_up() && !l.is_locked(), "{st} {wait:?}");
                drop(l);
                assert!(!SetupLock::open(&d.0).is_locked(), "{st} {wait:?}");
            }
        }
    }

    #[test]
    fn migration_waits_only_while_tailscale_says_nothing() {
        for st in ["unavailable", "NoState", "unknown", ""] {
            let d = Dir::new(&format!("mig-none-{}", st.len()));
            let l = SetupLock::open(&d.0);
            l.observe(&ts(st));
            assert!(l.is_locked(), "{st:?}: undecided, locked for now");
            assert!(!l.is_set_up(), "{st:?}");
            assert!(!d.file().exists(), "{st:?}");
        }
    }

    #[test]
    fn migration_after_the_deadline_still_locks_a_logged_in_unit() {
        for st in ["Running", "Stopped", "Starting"] {
            let d = Dir::new(&format!("mig-late-{st}"));
            let l = SetupLock::open_with(&d.0, Duration::ZERO);
            l.observe(&ts("unavailable"));
            assert!(!l.is_locked(), "{st}: time is up, open for now");
            l.relock();
            assert!(!l.is_locked(), "{st}: an unplug does not close it again");
            assert!(!d.file().exists(), "{st}: nothing decided, nothing written");
            l.observe(&ts(st));
            assert!(l.is_set_up() && l.is_locked(), "{st}: late, still locked");
            assert!(l.code_for_tailnet().is_some(), "{st}");
            assert!(d.persisted().set_up, "{st}");
        }
        // A restart while still undecided migrates again.
        let d = Dir::new("mig-late-restart");
        let l = SetupLock::open_with(&d.0, Duration::ZERO);
        l.observe(&ts("NoState"));
        assert!(!l.is_locked());
        drop(l);
        let l = SetupLock::open(&d.0);
        assert!(l.is_locked(), "undecided again: locked for now");
        l.observe(&ts("Stopped"));
        assert!(l.is_set_up() && l.is_locked());
    }

    #[test]
    fn a_stale_running_after_clear_does_not_set_up() {
        let d = Dir::new("stale-clear");
        let l = set_up_unit(&d);
        l.clear();
        // Read before the logout, observed after it.
        l.observe(&ts("Running"));
        assert!(!l.is_set_up() && !l.is_locked());
        assert!(l.code_for_tailnet().is_none());
        assert!(!d.persisted().set_up);
        // The unit after the logout, then set up anew: unlocked in this session.
        l.observe(&ts("NeedsLogin"));
        assert!(!l.is_set_up());
        l.observe(&ts("Running"));
        assert!(l.is_set_up() && !l.is_locked());
        assert!(l.code_for_tailnet().is_some());

        // Only the first observation after clear is suspect: a fast re-login
        // seen twice as Running is set up, not left open for good.
        let d = Dir::new("stale-clear-twice");
        let l = set_up_unit(&d);
        l.clear();
        l.observe(&ts("Running"));
        assert!(!l.is_set_up());
        l.observe(&ts("Running"));
        assert!(l.is_set_up() && d.persisted().set_up);
        drop(l);
        assert!(SetupLock::open(&d.0).is_locked());
    }

    #[tokio::test]
    async fn a_guess_that_cannot_be_counted_is_not_answered_wrong() {
        let d = Dir::new("save-fail");
        let l = with_wrong(&d, 2);
        let code = code_of(&l);
        // The state directory becomes a file: no write can succeed, not even
        // as root.
        std::fs::remove_dir_all(&d.0).unwrap();
        std::fs::write(&d.0, "").unwrap();
        let r = l.try_unlock("ZZZZ-ZZZZ").await;
        assert_eq!(
            r,
            Err(LockError::TryLater {
                retry_after: delay_after(3)
            })
        );
        assert!(r.unwrap_err().to_string().contains("try again"));
        assert!(l.is_locked());
        // The full delay stands for the next guess.
        let wait = l.retry_after();
        assert!(wait > Duration::from_millis(500), "{wait:?}");
        // Writable again: the count kept in memory is written with the next
        // wrong guess (3 + 1), after the delay.
        std::fs::remove_file(&d.0).unwrap();
        std::fs::create_dir_all(&d.0).unwrap();
        let t = Instant::now();
        assert_eq!(
            l.try_unlock("ZZZZ-ZZZZ").await,
            Err(LockError::Wrong {
                retry_after: delay_after(4)
            })
        );
        assert!(
            t.elapsed() >= Duration::from_millis(400),
            "{:?}",
            t.elapsed()
        );
        let p = d.persisted();
        assert_eq!(p.wrong, 4);
        assert_eq!(p.code.unwrap().as_str(), code);
    }

    #[tokio::test]
    async fn concurrent_guesses_are_served_one_at_a_time() {
        let d = Dir::new("concurrent");
        // Two free guesses gone: the next is free, the one after waits 1 s.
        let l = with_wrong(&d, 2);
        let t = Instant::now();
        let (a, b) = tokio::join!(l.try_unlock("ZZZZ-ZZZZ"), l.try_unlock("YYYY-YYYY"));
        assert_eq!(
            a,
            Err(LockError::Wrong {
                retry_after: delay_after(3)
            })
        );
        assert_eq!(
            b,
            Err(LockError::Wrong {
                retry_after: delay_after(4)
            })
        );
        // The second waited out the delay the first one earned.
        assert!(
            t.elapsed() >= Duration::from_millis(900),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(d.persisted().wrong, 4);
    }

    /// Codes generated, rejected, accepted and replaced, under a log capture.
    /// Returns every code that existed.
    async fn log_scenario(name: &str) -> Vec<String> {
        let d = Dir::new(name);
        // Generated by the migration, then by a first setup after clear.
        let l = SetupLock::open(&d.0);
        l.observe(&ts("Running"));
        let first = code_of(&l);
        assert_eq!(
            l.try_unlock("ZZZZ-ZZZZ").await,
            Err(LockError::Wrong {
                retry_after: Duration::ZERO
            })
        );
        assert_eq!(l.try_unlock(&first.to_lowercase()).await, Ok(()));
        let second = l.new_code().unwrap().as_str().to_string();
        let _ = l.try_unlock(&first).await;
        assert_eq!(l.try_unlock(&second).await, Ok(()));
        l.clear();
        l.observe(&ts("NeedsLogin"));
        l.observe(&ts("Running"));
        let third = code_of(&l);
        // An invalid code on disk is replaced on open.
        drop(l);
        std::fs::write(d.file(), r#"{"set_up":true,"code":"bad","wrong":0}"#).unwrap();
        let l = SetupLock::open(&d.0);
        let fourth = code_of(&l);
        vec![first, second, third, fourth]
    }

    #[tokio::test]
    async fn the_code_never_reaches_the_logs() {
        let logs = Logs::capture();
        // Other tests hit the same call sites at the same time from threads
        // with no subscriber; until that settles a call site may be cached as
        // uninteresting and an event missed (as in web.rs's
        // shot_key_not_logged). The absence of the code is checked on every
        // run; runs repeat until the capture provably saw every step.
        let want = [
            "generated a setup code",
            "generated a new setup code",
            "wrong setup code",
            "unlocked with the setup code",
            "setup lock cleared",
        ];
        let mut text = String::new();
        for run in 0..50 {
            tracing::callsite::rebuild_interest_cache();
            logs.buf.lock().unwrap().clear();
            let codes = log_scenario(&format!("logs-{run}")).await;
            text = logs.text();
            for code in &codes {
                assert!(!text.contains(code.as_str()), "{text}");
                assert!(!text.contains(&normalize(code)), "{text}");
                assert!(!text.contains(&code.to_lowercase()), "{text}");
            }
            if want.iter().all(|w| text.contains(w)) {
                return;
            }
        }
        panic!("the capture never saw every step: {text}");
    }
}
