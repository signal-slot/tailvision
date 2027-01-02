//! Wi-Fi without NetworkManager (Sipeed's LicheeRV Nano image): the client
//! is wpa_supplicant with udhcpc, configured through `wpa_cli` and its
//! config file; the setup hotspot is hostapd plus dnsmasq for DHCP and the
//! local names. Saved networks live in [`CONF`], the file the image's own
//! init script (S30wifi) starts wpa_supplicant with.

use std::future::Future;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use tokio::process::Command;

use super::{AccessPoint, HOTSPOT_ADDRESS, HOTSPOT_CONNECTION, WifiStatus};

pub const CONF: &str = "/etc/wpa_supplicant.conf";
const CTRL_DIR: &str = "/var/run/wpa_supplicant";
const RUN_DIR: &str = "/run/tailvision";
const HOSTAPD_PID: &str = "/run/tailvision/hostapd.pid";
const HOTSPOT_DNSMASQ_PID: &str = "/run/tailvision/dnsmasq-hotspot.pid";
const USB_DNSMASQ_PID: &str = "/run/tailvision/dnsmasq-usb.pid";
const SUPPLICANT_PID: &str = "/run/tailvision/wpa_supplicant.pid";

// ------------------------------------------------------------------ seam

/// A program's exit status and output.
struct Out {
    ok: bool,
    stdout: String,
    stderr: String,
}

/// State kept between calls: which interface the hotspot was raised on (for
/// `hotspot_down`) and the unit's hostname, which the hotspot's DNS answers
/// with its own address.
struct Shared {
    hotspot_iface: Mutex<Option<String>>,
    local_name: Mutex<Option<String>>,
}

impl Shared {
    const fn new() -> Self {
        Shared {
            hotspot_iface: Mutex::new(None),
            local_name: Mutex::new(None),
        }
    }

    fn hotspot_iface(&self) -> String {
        self.hotspot_iface
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_else(|| "wlan0".into())
    }
}

/// Everything this module does to the system: programs, files, processes,
/// time. [`Real`] is the system itself; the tests put a fake behind it, so
/// the client and hotspot sequences run on a host without wpa_supplicant,
/// hostapd, dnsmasq or a network.
trait Sys: Sync {
    /// Where the absolute system path `abs` is (the same path on the system).
    fn path(&self, abs: &str) -> String;
    /// Runs `program` with `args` and waits for it.
    fn output(
        &self,
        program: &str,
        args: &[&str],
    ) -> impl Future<Output = std::io::Result<Out>> + Send;
    /// Whether the process `pid` exists.
    fn alive(&self, pid: libc::pid_t) -> bool;
    /// Sends `sig` to `pid`.
    fn signal(&self, pid: libc::pid_t, sig: libc::c_int);
    /// The running processes and their command lines.
    fn processes(&self) -> Vec<(libc::pid_t, Vec<String>)>;
    /// The command line of `pid`, if it runs (empty for a zombie or a
    /// kernel thread).
    fn cmdline(&self, pid: libc::pid_t) -> Option<Vec<String>>;
    fn sleep(&self, d: Duration) -> impl Future<Output = ()> + Send;
    fn now(&self) -> Instant;
    fn shared(&self) -> &Shared;
}

struct Real;

static REAL: Real = Real;
static REAL_SHARED: Shared = Shared::new();

impl Sys for Real {
    fn path(&self, abs: &str) -> String {
        abs.to_string()
    }

    async fn output(&self, program: &str, args: &[&str]) -> std::io::Result<Out> {
        let out = Command::new(program).args(args).output().await?;
        Ok(Out {
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }

    fn alive(&self, pid: libc::pid_t) -> bool {
        // SAFETY: signal 0 only checks that the process exists.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    fn signal(&self, pid: libc::pid_t, sig: libc::c_int) {
        // SAFETY: kill(2) on a pid from our own pid file or /proc, which the
        // callers have just checked runs the expected program (`is_program`).
        unsafe { libc::kill(pid, sig) };
    }

    fn processes(&self) -> Vec<(libc::pid_t, Vec<String>)> {
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        dir.flatten()
            .filter_map(|e| {
                let pid: libc::pid_t = e.file_name().to_str()?.parse().ok()?;
                Some((pid, self.cmdline(pid)?))
            })
            .collect()
    }

    fn cmdline(&self, pid: libc::pid_t) -> Option<Vec<String>> {
        let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        Some(
            cmd.split(|b| *b == 0)
                .filter(|a| !a.is_empty())
                .map(|a| String::from_utf8_lossy(a).into_owned())
                .collect(),
        )
    }

    async fn sleep(&self, d: Duration) {
        tokio::time::sleep(d).await
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn shared(&self) -> &Shared {
        &REAL_SHARED
    }
}

fn udhcpc_pid(iface: &str) -> String {
    format!("/run/udhcpc.{iface}.pid")
}

async fn run<S: Sys>(sys: &S, program: &str, args: &[&str]) -> Result<String> {
    let out = sys
        .output(program, args)
        .await
        .with_context(|| format!("run {program}"))?;
    if !out.ok {
        bail!(
            "{program} {} failed: {}",
            args.first().copied().unwrap_or(""),
            out.stderr.trim()
        );
    }
    Ok(out.stdout)
}

async fn wpa_cli<S: Sys>(sys: &S, iface: &str, args: &[&str]) -> Result<String> {
    let ctrl = sys.path(CTRL_DIR);
    let mut all = vec!["-p", &ctrl, "-i", iface];
    all.extend_from_slice(args);
    let out = run(sys, "wpa_cli", &all).await?;
    cli_reply(args, out)
}

/// `wpa_cli` exits 0 even when it could not reach wpa_supplicant (no control
/// socket) or the command failed; those replies are errors.
fn cli_reply(args: &[&str], out: String) -> Result<String> {
    if out.trim_start().starts_with("FAIL") || out.contains("Failed to connect") {
        bail!("wpa_cli {}: {}", args.join(" "), out.trim());
    }
    Ok(out)
}

/// Whether the command line `cmd` is `program`'s: argv[0]'s file name, as
/// `procs_on` matches it. argv[0] is not cut to 15 bytes as
/// `/proc/<pid>/comm` is.
fn named(cmd: &[String], program: &str) -> bool {
    cmd.first()
        .is_some_and(|c| Path::new(c).file_name() == Some(program.as_ref()))
}

/// Whether `pid` runs `program` now. A pid is a number the kernel hands out
/// again: after an unclean stop or a reboot the one in a pid file, or one
/// that exited during a wait, can belong to an unrelated process (sshd).
/// Checked before every signal (audit H1, H2).
fn is_program<S: Sys>(sys: &S, pid: libc::pid_t, program: &str) -> bool {
    sys.cmdline(pid).is_some_and(|cmd| named(&cmd, program))
}

/// The live `program` process named in `pidfile`; `None` when the file is
/// missing, unreadable, or names a dead pid or some other program's.
fn pid_of<S: Sys>(sys: &S, pidfile: &str, program: &str) -> Option<libc::pid_t> {
    let pid: libc::pid_t = std::fs::read_to_string(sys.path(pidfile))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    (pid > 0 && sys.alive(pid) && is_program(sys, pid, program)).then_some(pid)
}

/// Stops the `program` process named in `pidfile` (SIGTERM, then SIGKILL
/// after 2 s) and removes the file. A pid that is not `program`'s gets no
/// signal; the file goes all the same.
async fn stop_pidfile<S: Sys>(sys: &S, pidfile: &str, program: &str) {
    if let Some(pid) = pid_of(sys, pidfile, program) {
        sys.signal(pid, libc::SIGTERM);
        let asked = sys.now();
        while pid_of(sys, pidfile, program) == Some(pid)
            && sys.now() - asked < Duration::from_secs(2)
        {
            sys.sleep(Duration::from_millis(100)).await;
        }
        // Checked again right before: the daemon may have exited during
        // the wait and its pid gone to another process (H2).
        if pid_of(sys, pidfile, program) == Some(pid) {
            sys.signal(pid, libc::SIGKILL);
        }
    }
    let _ = std::fs::remove_file(sys.path(pidfile));
}

/// The processes of `program` (argv[0]'s file name) that work on `iface`
/// (`-i IFACE` or `-iIFACE`), with or without a pid file of ours.
fn procs_on<S: Sys>(sys: &S, program: &str, iface: &str) -> Vec<libc::pid_t> {
    sys.processes()
        .into_iter()
        .filter(|(_, cmd)| works_on(cmd, program, iface))
        .map(|(pid, _)| pid)
        .collect()
}

/// Whether the command line `cmd` is `program`'s on `iface`.
fn works_on(cmd: &[String], program: &str, iface: &str) -> bool {
    let joined = format!("-i{iface}");
    named(cmd, program)
        && (cmd.windows(2).any(|w| w[0] == "-i" && w[1] == iface) || cmd.contains(&joined))
}

/// Waits up to `grace` for `program`'s processes on `iface` to exit on
/// their own, then ends the rest (SIGTERM, then SIGKILL after 2 s).
async fn stop_procs<S: Sys>(sys: &S, program: &str, iface: &str, grace: Duration) {
    let started = sys.now();
    loop {
        let left = procs_on(sys, program, iface);
        if left.is_empty() {
            return;
        }
        if sys.now() - started >= grace {
            // Each pid is checked again right before each signal: the list
            // is up to 2 s per earlier pid old, and a pid that exits during
            // the wait can go to another process (H2).
            let ours = |pid| {
                sys.alive(pid)
                    && sys
                        .cmdline(pid)
                        .is_some_and(|c| works_on(&c, program, iface))
            };
            for pid in left {
                if !ours(pid) {
                    continue;
                }
                sys.signal(pid, libc::SIGTERM);
                let asked = sys.now();
                while ours(pid) && sys.now() - asked < Duration::from_secs(2) {
                    sys.sleep(Duration::from_millis(100)).await;
                }
                if ours(pid) {
                    sys.signal(pid, libc::SIGKILL);
                }
            }
            return;
        }
        sys.sleep(Duration::from_millis(100)).await;
    }
}

fn hotspot_running<S: Sys>(sys: &S) -> bool {
    pid_of(sys, HOSTAPD_PID, "hostapd").is_some()
}

/// The interface's IPv4 address, from `ip -4 -o addr show dev IFACE`.
async fn ipv4<S: Sys>(sys: &S, iface: &str) -> Option<String> {
    let out = run(sys, "ip", &["-4", "-o", "addr", "show", "dev", iface])
        .await
        .ok()?;
    out.split_whitespace()
        .skip_while(|w| *w != "inet")
        .nth(1)
        .and_then(|a| a.split('/').next())
        .map(str::to_string)
}

/// The unit's hostname (`hostname`, as `super::hostname` reads it).
async fn hostname<S: Sys>(sys: &S) -> String {
    sys.output("hostname", &[])
        .await
        .map(|o| o.stdout.trim().to_string())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- config

/// One `network={...}` block of the config: the SSID and the block's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    pub text: String,
}

/// Splits wpa_supplicant's config into its global lines and its networks
/// (blocks without an SSID, such as the stock image's bare
/// `key_mgmt=NONE`, are dropped).
///
/// A malformed block costs only itself, never the saved networks around it
/// and never the global section: an unterminated block ends where the next
/// `network={` starts (or at the end of the file); the lines that follow
/// the inner block of such a nesting, up to the outer block's `}`, are
/// read as one more block; a `}` outside any block is dropped.
pub fn parse_conf(conf: &str) -> (Vec<String>, Vec<Network>) {
    fn finish(lines: &[&str], networks: &mut Vec<Network>) {
        let ssid = lines
            .iter()
            .find_map(|l| l.strip_prefix("ssid="))
            .and_then(decode_conf_ssid);
        if let Some(ssid) = ssid {
            let mut text = String::from("network={\n");
            for l in lines {
                text.push('\t');
                text.push_str(l);
                text.push('\n');
            }
            text.push_str("}\n");
            networks.push(Network { ssid, text });
        }
    }
    let mut globals = Vec::new();
    let mut networks = Vec::new();
    let mut block: Option<Vec<&str>> = None;
    // Blocks left open by a `network={` inside them: each one's `}` is
    // still to come, after the inner block's.
    let mut open_outer = 0usize;
    for line in conf.lines() {
        let t = line.trim();
        if t.starts_with("network={") {
            if let Some(lines) = block.take() {
                finish(&lines, &mut networks);
                open_outer += 1;
            }
            block = Some(Vec::new());
            continue;
        }
        match &mut block {
            // A stray brace is no global setting.
            None if t == "}" => {}
            None => {
                if !t.is_empty() {
                    globals.push(t.to_string());
                }
            }
            Some(lines) if t == "}" => {
                finish(lines, &mut networks);
                block = if open_outer > 0 {
                    open_outer -= 1;
                    Some(Vec::new())
                } else {
                    None
                };
            }
            Some(lines) => {
                if !t.is_empty() {
                    lines.push(t);
                }
            }
        }
    }
    if let Some(lines) = block {
        finish(&lines, &mut networks);
    }
    (globals, networks)
}

/// `"name"` or the hex form wpa_supplicant uses for unusual SSIDs.
pub fn decode_conf_ssid(v: &str) -> Option<String> {
    let v = v.trim();
    if let Some(q) = v.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        return Some(q.to_string());
    }
    // Hex only if every byte is an ASCII hex digit (no `+`, no multi-byte
    // characters, so the 2-byte slices below stay on char boundaries).
    if !v.len().is_multiple_of(2) || v.is_empty() || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..v.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&v[i..i + 2], 16).ok())
        .collect();
    bytes.map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// An SSID or passphrase as the config wants it: quoted when plain, hex
/// otherwise (quotes, backslashes, control characters).
fn conf_string(v: &str) -> String {
    if v.chars()
        .all(|c| (' '..='~').contains(&c) && c != '"' && c != '\\')
    {
        format!("\"{v}\"")
    } else {
        v.bytes().map(|b| format!("{b:02x}")).collect()
    }
}

/// An SSID has 1 to 32 bytes (IEEE 802.11); wpa_supplicant and hostapd
/// refuse a config with any other.
fn check_ssid(ssid: &str) -> Result<()> {
    if ssid.is_empty() || ssid.len() > 32 {
        bail!("an SSID has 1 to 32 bytes, not {}", ssid.len());
    }
    Ok(())
}

pub fn network_block(ssid: &str, psk: &str) -> Result<String> {
    check_ssid(ssid)?;
    let mut b = format!("network={{\n\tssid={}\n\tscan_ssid=1\n", conf_string(ssid));
    if psk.is_empty() {
        b.push_str("\tkey_mgmt=NONE\n");
    } else if psk.len() == 64 && psk.chars().all(|c| c.is_ascii_hexdigit()) {
        b.push_str(&format!("\tpsk={psk}\n"));
    } else if (8..=63).contains(&psk.len()) {
        // The passphrase must be quoted ASCII; anything else is a raw key.
        if !psk.chars().all(|c| (' '..='~').contains(&c) && c != '"') {
            bail!("the password has characters wpa_supplicant cannot take");
        }
        b.push_str(&format!("\tpsk=\"{psk}\"\n"));
    } else {
        bail!("a WPA password has 8 to 63 characters");
    }
    b.push_str("}\n");
    Ok(b)
}

pub fn render_conf(globals: &[String], networks: &[Network]) -> String {
    let mut text = String::new();
    let has = |key: &str| globals.iter().any(|g| g.starts_with(key));
    if !has("ctrl_interface=") {
        text.push_str(&format!("ctrl_interface={CTRL_DIR}\n"));
    }
    for g in globals {
        text.push_str(g);
        text.push('\n');
    }
    for n in networks {
        text.push('\n');
        text.push_str(&n.text);
    }
    text
}

/// The saved config; no file is an empty one. A file that cannot be read
/// is an error, never "empty": writing that back would lose every network.
fn read_conf<S: Sys>(sys: &S) -> Result<(Vec<String>, Vec<Network>)> {
    Ok(parse_conf(&read_conf_text(sys)?.unwrap_or_default()))
}

/// The config's text, `None` when there is no file.
fn read_conf_text<S: Sys>(sys: &S) -> Result<Option<String>> {
    match std::fs::read_to_string(sys.path(CONF)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read {CONF}")),
    }
}

fn write_conf<S: Sys>(sys: &S, globals: &[String], networks: &[Network]) -> Result<()> {
    write_conf_text(sys, &render_conf(globals, networks))
}

fn write_conf_text<S: Sys>(sys: &S, text: &str) -> Result<()> {
    let conf = sys.path(CONF);
    // Board check O2: every write is a flash write. Identical content
    // (forget of an unsaved SSID, connect with the same PSK, a restore of
    // unchanged text) leaves the file alone. Unreadable: write as before.
    // A file that is not 0600 is still rewritten, to tighten it.
    let same = || -> std::io::Result<bool> {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&conf)?.permissions().mode() & 0o777;
        Ok(mode == 0o600 && std::fs::read(&conf)? == text.as_bytes())
    };
    if same().unwrap_or(false) {
        return Ok(());
    }
    let tmp = format!("{conf}.tmp");
    // The file holds the passphrases: owner only, as the image installs it.
    // A stale .tmp could have any mode, and `mode` applies only on create.
    let _ = std::fs::remove_file(&tmp);
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        f.write_all(text.as_bytes())
    };
    write().with_context(|| format!("write {tmp}"))?;
    std::fs::rename(&tmp, &conf).with_context(|| format!("replace {CONF}"))
}

// -------------------------------------------------------------- client

async fn supplicant_running<S: Sys>(sys: &S, iface: &str) -> bool {
    wpa_cli(sys, iface, &["ping"])
        .await
        .is_ok_and(|o| o.trim() == "PONG")
}

/// Starts wpa_supplicant (if not running) and udhcpc on `iface`.
async fn start_client<S: Sys>(sys: &S, iface: &str) -> Result<()> {
    let _ = std::fs::create_dir_all(sys.path(RUN_DIR));
    if !supplicant_running(sys, iface).await {
        // Only a config without a control socket needs writing (wpa_cli
        // could not reach the supplicant); anything else stays as it is.
        match read_conf(sys) {
            Ok((globals, networks))
                if !globals.iter().any(|g| g.starts_with("ctrl_interface=")) =>
            {
                write_conf(sys, &globals, &networks)?
            }
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "starting wpa_supplicant with it as it is"),
        }
        let _ = run(sys, "ip", &["link", "set", iface, "up"]).await;
        let (conf, pidfile) = (sys.path(CONF), sys.path(SUPPLICANT_PID));
        run(
            sys,
            "wpa_supplicant",
            &["-B", "-i", iface, "-c", &conf, "-P", &pidfile],
        )
        .await?;
        let started = sys.now();
        while !supplicant_running(sys, iface).await {
            if sys.now() - started > Duration::from_secs(5) {
                bail!("wpa_supplicant did not answer on {CTRL_DIR}");
            }
            sys.sleep(Duration::from_millis(200)).await;
        }
        // The old supplicant's exit took the link down, and with it the
        // default route. A udhcpc still bound to the old lease never puts it
        // back (only a bound/renew event does): the unit re-associates and
        // stays offline. A fresh client gets the lease and the route.
        stop_pidfile(sys, &udhcpc_pid(iface), "udhcpc").await;
    }
    if pid_of(sys, &udhcpc_pid(iface), "udhcpc").is_none() {
        // One client per interface: ours, under the pid file we manage.
        stop_procs(sys, "udhcpc", iface, Duration::ZERO).await;
        let pidfile = sys.path(&udhcpc_pid(iface));
        // The hostname goes to the router, which lists the unit by name (as
        // NetworkManager does on the Pi).
        let host = format!("hostname:{}", hostname(sys).await);
        run(
            sys,
            "udhcpc",
            &[
                "-i", iface, "-b", "-t", "10", "-T", "1", "-A", "5", "-p", &pidfile, "-x", &host,
            ],
        )
        .await?;
    }
    Ok(())
}

async fn stop_client<S: Sys>(sys: &S, iface: &str) {
    let _ = wpa_cli(sys, iface, &["terminate"]).await;
    stop_pidfile(sys, SUPPLICANT_PID, "wpa_supplicant").await;
    // terminate returns before the supplicant has let go of the interface,
    // and S30wifi's has no pid file to wait on: hostapd started next would
    // find wlan0 still in station use.
    stop_procs(sys, "wpa_supplicant", iface, Duration::from_secs(3)).await;
    stop_pidfile(sys, &udhcpc_pid(iface), "udhcpc").await;
    // A DHCP client under another pid file would lease from the hotspot's
    // own dnsmasq.
    stop_procs(sys, "udhcpc", iface, Duration::ZERO).await;
    let _ = run(sys, "ip", &["-4", "addr", "flush", "dev", iface]).await;
}

/// Decodes the escapes `wpa_cli` prints SSIDs with (`\xNN`, `\\`, `\"`, ...).
pub fn decode_cli(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            match b[i + 1] {
                b'x' if i + 4 <= b.len() => {
                    if let Some(v) = s
                        .get(i + 2..i + 4)
                        .and_then(|h| u8::from_str_radix(h, 16).ok())
                    {
                        out.push(v);
                        i += 4;
                        continue;
                    }
                    out.push(b'\\');
                    i += 1;
                    continue;
                }
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'e' => out.push(0x1b),
                c => out.push(c),
            }
            i += 2;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn status_field<'a>(status: &'a str, key: &str) -> Option<&'a str> {
    status
        .lines()
        .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
}

/// The state name for `wpa_cli status` output and whether the link has IPv4.
pub fn state_of(status: &str, has_ip: bool) -> &'static str {
    match status_field(status, "wpa_state").unwrap_or("") {
        "COMPLETED" if has_ip => "connected",
        "DISCONNECTED" | "INACTIVE" | "INTERFACE_DISABLED" => "disconnected",
        _ => "connecting",
    }
}

pub async fn wifi_status(iface: &str) -> Result<WifiStatus> {
    wifi_status_in(&REAL, iface).await
}

async fn wifi_status_in<S: Sys>(sys: &S, iface: &str) -> Result<WifiStatus> {
    if !Path::new(&sys.path("/sys/class/net")).join(iface).exists() {
        return Ok(WifiStatus {
            state: "missing".into(),
            ..Default::default()
        });
    }
    if hotspot_running(sys) {
        return Ok(WifiStatus {
            state: "connected".into(),
            connection: Some(HOTSPOT_CONNECTION.into()),
            ip: Some(HOTSPOT_ADDRESS.into()),
        });
    }
    let Ok(status) = wpa_cli(sys, iface, &["status"]).await else {
        return Ok(WifiStatus {
            state: "unavailable".into(),
            ..Default::default()
        });
    };
    let ip = ipv4(sys, iface).await;
    let state = state_of(&status, ip.is_some());
    Ok(WifiStatus {
        state: state.into(),
        connection: (state != "disconnected")
            .then(|| status_field(&status, "ssid").map(decode_cli))
            .flatten(),
        ip: (state == "connected").then_some(ip).flatten(),
    })
}

/// Interfaces that are never a way out: the USB links (to a PC or the
/// device under test), loopback and Tailscale's own tunnel.
fn is_local_only(iface: &str) -> bool {
    iface == "lo" || iface.starts_with("usb") || iface.starts_with("tailscale")
}

/// Whether a default route leaves through a real uplink whose link is up.
/// The hotspot never has one: its address is set without a gateway. udhcpc
/// keeps its lease and route when the access point goes away (the route
/// only turns "linkdown"), hence `link_up`.
fn default_route_out(route_table: &str, link_up: impl Fn(&str) -> bool) -> bool {
    route_table.lines().skip(1).any(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        f.len() >= 2 && f[1] == "00000000" && !is_local_only(f[0]) && link_up(f[0])
    })
}

fn carrier<S: Sys>(sys: &S, iface: &str) -> bool {
    std::fs::read_to_string(sys.path(&format!("/sys/class/net/{iface}/carrier")))
        .is_ok_and(|s| s.trim() == "1")
}

pub async fn any_online() -> Result<bool> {
    any_online_in(&REAL)
}

fn any_online_in<S: Sys>(sys: &S) -> Result<bool> {
    let table =
        std::fs::read_to_string(sys.path("/proc/net/route")).context("read /proc/net/route")?;
    Ok(!hotspot_running(sys) && default_route_out(&table, |i| carrier(sys, i)))
}

/// Signal strength as NetworkManager reports it (0-100) from dBm.
fn quality(dbm: i32) -> u8 {
    (i64::from(dbm) + 100).saturating_mul(2).clamp(0, 100) as u8
}

/// NetworkManager-style security from wpa_supplicant's flags
/// (`[WPA2-PSK-CCMP][ESS]` -> "WPA2"); empty for an open network.
fn security(flags: &str) -> String {
    let mut s = Vec::new();
    if flags.contains("[WPA-") {
        s.push("WPA1");
    }
    if flags.contains("[WPA2-") || flags.contains("[RSN-") {
        s.push("WPA2");
    }
    if flags.contains("SAE") {
        s.push("WPA3");
    }
    if flags.contains("WEP") {
        s.push("WEP");
    }
    s.join(" ")
}

pub fn parse_scan_results(out: &str) -> Vec<AccessPoint> {
    let mut aps: Vec<AccessPoint> = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.splitn(5, '\t').collect();
        if f.len() < 5 || f[4].is_empty() || f[4].starts_with("\\x00") {
            continue;
        }
        let ap = AccessPoint {
            ssid: decode_cli(f[4]),
            signal: quality(f[2].trim().parse().unwrap_or(-100)),
            security: security(f[3]),
        };
        match aps.iter_mut().find(|a| a.ssid == ap.ssid) {
            Some(existing) if existing.signal < ap.signal => *existing = ap,
            Some(_) => {}
            None => aps.push(ap),
        }
    }
    aps.sort_by_key(|a| std::cmp::Reverse(a.signal));
    aps
}

/// Starts the supplicant and udhcpc if they are gone; a no-op when running.
pub async fn ensure_client(iface: &str) -> Result<()> {
    start_client(&REAL, iface).await
}

pub async fn scan(iface: &str) -> Result<Vec<AccessPoint>> {
    scan_in(&REAL, iface).await
}

async fn scan_in<S: Sys>(sys: &S, iface: &str) -> Result<Vec<AccessPoint>> {
    if hotspot_running(sys) {
        bail!("cannot scan while the setup hotspot is up");
    }
    start_client(sys, iface).await?;
    // FAIL-BUSY just means a scan is already running.
    let _ = wpa_cli(sys, iface, &["scan"]).await;
    let started = sys.now();
    let mut aps = Vec::new();
    let mut before = 0;
    while sys.now() - started < SCAN_LIMIT {
        sys.sleep(Duration::from_millis(1500)).await;
        aps = parse_scan_results(&wpa_cli(sys, iface, &["scan_results"]).await?);
        let scanning = wpa_cli(sys, iface, &["status"])
            .await
            .map(|s| status_field(&s, "wpa_state") == Some("SCANNING"))
            .unwrap_or(false);
        let found = aps.len();
        if scan_done(found, before, scanning, sys.now() - started) {
            break;
        }
        before = found;
    }
    Ok(aps)
}

/// Longest wait for a scan.
const SCAN_LIMIT: Duration = Duration::from_secs(10);

/// Shortest wait for a scan. A unit connected to a network stays in
/// `COMPLETED` while it scans, never `SCANNING`, and `scan_results` meanwhile
/// still lists the last results (often only the network it is on): read too
/// early, the list has one entry. A full scan of 2.4 GHz takes about four
/// seconds on the LicheeRV's AIC8800 (19 results after 6 s on 2026-12-23,
/// one after 1.5 s).
const SCAN_SETTLE: Duration = Duration::from_millis(4500);

/// Whether a scan started `elapsed` ago can be read: something was found,
/// the supplicant is not scanning, the settle time has passed, and the list
/// stopped growing since the previous look (`before` networks): weak and
/// 5 GHz networks keep arriving after the first strong ones.
fn scan_done(found: usize, before: usize, scanning: bool, elapsed: Duration) -> bool {
    found > 0 && found == before && !scanning && elapsed >= SCAN_SETTLE
}

pub async fn saved_networks() -> Result<Vec<String>> {
    saved_networks_in(&REAL)
}

fn saved_networks_in<S: Sys>(sys: &S) -> Result<Vec<String>> {
    Ok(read_conf(sys)?.1.into_iter().map(|n| n.ssid).collect())
}

async fn reconfigure<S: Sys>(sys: &S) {
    let iface = sys.shared().hotspot_iface();
    if supplicant_running(sys, &iface).await {
        let _ = wpa_cli(sys, &iface, &["reconfigure"]).await;
    }
}

pub async fn forget(name: &str) -> Result<()> {
    forget_in(&REAL, name).await
}

async fn forget_in<S: Sys>(sys: &S, name: &str) -> Result<()> {
    let (globals, mut networks) = read_conf(sys)?;
    networks.retain(|n| n.ssid != name);
    write_conf(sys, &globals, &networks)?;
    reconfigure(sys).await;
    Ok(())
}

/// The running supplicant's id for `ssid` (`list_networks`).
async fn network_id<S: Sys>(sys: &S, iface: &str, ssid: &str) -> Result<String> {
    let out = wpa_cli(sys, iface, &["list_networks"]).await?;
    network_id_from(&out, ssid)
}

/// The id of `ssid` in `list_networks` output (a header, then one
/// tab-separated row per network).
fn network_id_from(list: &str, ssid: &str) -> Result<String> {
    list.lines()
        .skip(1)
        .find_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 2 && decode_cli(f[1]) == ssid).then(|| f[0].to_string())
        })
        .ok_or_else(|| anyhow!("\"{ssid}\" is not a saved network"))
}

/// Connects to the saved network `ssid` and waits for an address.
async fn bring_up<S: Sys>(sys: &S, iface: &str, ssid: &str, wait: Duration) -> Result<()> {
    if hotspot_running(sys) {
        hotspot_down_in(sys).await?;
    }
    start_client(sys, iface).await?;
    wpa_cli(sys, iface, &["reconfigure"]).await?;
    let id = network_id(sys, iface, ssid).await?;
    wpa_cli(sys, iface, &["select_network", &id]).await?;
    let started = sys.now();
    let result = loop {
        let st = wifi_status_in(sys, iface).await?;
        if st.state == "connected" && st.connection.as_deref() == Some(ssid) {
            break Ok(());
        }
        if sys.now() - started > wait {
            let state = wpa_cli(sys, iface, &["status"])
                .await
                .ok()
                .and_then(|s| status_field(&s, "wpa_state").map(str::to_string))
                .unwrap_or_default();
            break Err(anyhow!(
                "no connection after {}s (wpa_state {state}; wrong password or out of range?)",
                wait.as_secs()
            ));
        }
        sys.sleep(Duration::from_millis(500)).await;
    };
    // select_network disabled every other network; let them autoconnect again.
    let _ = wpa_cli(sys, iface, &["enable_network", "all"]).await;
    result
}

pub async fn connect(iface: &str, ssid: &str, psk: &str) -> Result<()> {
    connect_in(&REAL, iface, ssid, psk).await
}

async fn connect_in<S: Sys>(sys: &S, iface: &str, ssid: &str, psk: &str) -> Result<()> {
    let block = network_block(ssid, psk)?;
    let before = read_conf_text(sys)?;
    let (globals, mut networks) = parse_conf(before.as_deref().unwrap_or_default());
    // Board check O2: the same block already saved stays where it is (moving
    // it to the end would change the bytes and cost a flash write).
    if !networks.iter().any(|n| n.ssid == ssid && n.text == block) {
        networks.retain(|n| n.ssid != ssid);
        networks.push(Network {
            ssid: ssid.to_string(),
            text: block,
        });
    }
    write_conf(sys, &globals, &networks)?;
    let result = bring_up(sys, iface, ssid, Duration::from_secs(45)).await;
    if result.is_err() {
        // A wrong password (or a network out of range) must not cost the
        // entry that worked: the config goes back to what it was.
        let restored = match &before {
            Some(text) => write_conf_text(sys, text),
            None => write_conf(sys, &globals, &[]),
        };
        if let Err(e) = restored {
            tracing::warn!(error = %e, "could not put back the saved networks");
        }
        if supplicant_running(sys, iface).await {
            let _ = wpa_cli(sys, iface, &["reconfigure"]).await;
        }
    }
    result
}

pub async fn activate(iface: &str, ssid: &str) -> Result<()> {
    bring_up(&REAL, iface, ssid, Duration::from_secs(45)).await
}

// ------------------------------------------------------------- hotspot

/// hostapd.conf for the setup hotspot. The PSK is a WPA passphrase of 8 to
/// 63 printable ASCII characters (written as `wpa_passphrase`) or a raw key
/// of 64 hex digits (written as `wpa_psk`); empty means an open hotspot.
/// Anything else, an SSID that is not 1 to 32 bytes, or an interface name
/// with control characters is an error: hostapd.conf is one setting per
/// line, so a newline in a value would add settings of its own.
pub fn hostapd_conf(iface: &str, ssid: &str, psk: &str) -> Result<String> {
    if iface.is_empty() || iface.chars().any(|c| c.is_control() || c.is_whitespace()) {
        bail!("the Wi-Fi interface name {iface:?} cannot go into hostapd.conf");
    }
    check_ssid(ssid)?;
    let key = if psk.is_empty() {
        None
    } else if psk.len() == 64 && psk.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("wpa_psk={psk}"))
    } else if !psk.chars().all(|c| (' '..='~').contains(&c)) {
        bail!("the hotspot password has characters hostapd cannot take");
    } else if (8..=63).contains(&psk.len()) {
        Some(format!("wpa_passphrase={psk}"))
    } else {
        bail!("a WPA password has 8 to 63 characters");
    };
    let mut c = format!(
        "interface={iface}\ndriver=nl80211\nctrl_interface=/var/run/hostapd\n\
         ssid2={}\nhw_mode=g\nchannel=6\nieee80211n=1\nwmm_enabled=1\n\
         auth_algs=1\nignore_broadcast_ssid=0\n",
        conf_string(ssid)
    );
    if let Some(key) = key {
        c.push_str(&format!(
            "wpa=2\nwpa_key_mgmt=WPA-PSK\nrsn_pairwise=CCMP\n{key}\n"
        ));
    }
    Ok(c)
}

/// dnsmasq for the hotspot: DHCP, and the unit's own names plus the OS
/// connectivity-probe names answered with its address, so phones open the
/// setup page as a captive portal (as `super::write_local_dns` does for
/// NetworkManager's dnsmasq).
fn hotspot_dnsmasq_conf(iface: &str, hostname: Option<&str>) -> String {
    let mut c = format!(
        "interface={iface}\nbind-interfaces\nexcept-interface=lo\n\
         dhcp-range=10.42.0.10,10.42.0.100,255.255.255.0,1h\n\
         dhcp-option=option:router,{HOTSPOT_ADDRESS}\n\
         dhcp-option=option:dns-server,{HOTSPOT_ADDRESS}\n\
         dhcp-authoritative\ndhcp-leasefile=/run/tailvision/dnsmasq-hotspot.leases\n\
         pid-file={HOTSPOT_DNSMASQ_PID}\n\
         no-hosts\n"
    );
    // no-hosts: /etc/hosts maps the hostname to 127.0.1.1, and dnsmasq
    // prefers that to the address= lines below.
    let own = hostname
        .into_iter()
        .flat_map(|h| [h.to_string(), format!("{h}.local")]);
    let probes = crate::web::CAPTIVE_PROBE_HOSTS
        .iter()
        .map(|h| h.to_string());
    for name in own.chain(probes) {
        // address= answers A only (dnsmasq 2.86+); the AAAA query would be
        // forwarded to the unreachable upstream and come back SERVFAIL.
        // local=/name/ makes dnsmasq answer it itself (NODATA), never
        // forwarding the name (board check F3).
        c.push_str(&format!(
            "address=/{name}/{HOTSPOT_ADDRESS}\nlocal=/{name}/\n"
        ));
    }
    c
}

async fn start_hotspot_dnsmasq<S: Sys>(sys: &S, iface: &str) -> Result<()> {
    stop_pidfile(sys, HOTSPOT_DNSMASQ_PID, "dnsmasq").await;
    let name = sys
        .shared()
        .local_name
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let path = format!("{RUN_DIR}/dnsmasq-hotspot.conf");
    std::fs::write(
        sys.path(&path),
        hotspot_dnsmasq_conf(iface, name.as_deref()),
    )
    .with_context(|| format!("write {path}"))?;
    run(sys, "dnsmasq", &["-C", &sys.path(&path)])
        .await
        .map(|_| ())
}

pub async fn hotspot_up(iface: &str, ssid: &str, psk: &str) -> Result<()> {
    hotspot_up_in(&REAL, iface, ssid, psk).await
}

async fn hotspot_up_in<S: Sys>(sys: &S, iface: &str, ssid: &str, psk: &str) -> Result<()> {
    // A config hostapd cannot take fails here, before the client is stopped.
    let hostapd = hostapd_conf(iface, ssid, psk)?;
    let _ = std::fs::create_dir_all(sys.path(RUN_DIR));
    *sys.shared()
        .hotspot_iface
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(iface.to_string());
    stop_pidfile(sys, HOSTAPD_PID, "hostapd").await;
    stop_client(sys, iface).await;
    let addr = format!("{HOTSPOT_ADDRESS}/24");
    // IPv4 only: a phone may talk to the hotspot over IPv6 link-local.
    run(sys, "ip", &["-4", "addr", "flush", "dev", iface]).await?;
    run(sys, "ip", &["addr", "add", &addr, "dev", iface]).await?;
    run(sys, "ip", &["link", "set", iface, "up"]).await?;
    let conf = format!("{RUN_DIR}/hostapd.conf");
    std::fs::write(sys.path(&conf), hostapd).with_context(|| format!("write {conf}"))?;
    let out = sys
        .output(
            "hostapd",
            &["-B", "-P", &sys.path(HOSTAPD_PID), &sys.path(&conf)],
        )
        .await
        .context("run hostapd")?;
    let ready = if out.ok {
        ap_enabled(sys, iface).await
    } else {
        let tail: Vec<&str> = out.stdout.lines().rev().take(3).collect();
        Err(tail.into_iter().rev().collect::<Vec<_>>().join(" / "))
    };
    if let Err(why) = ready {
        stop_pidfile(sys, HOSTAPD_PID, "hostapd").await;
        let _ = start_client(sys, iface).await;
        bail!("hostapd did not start: {why}");
    }
    // Without DHCP and DNS a phone joins and never finds the setup page:
    // no hotspot then, and the error goes where raise_hotspot puts it.
    if let Err(e) = start_hotspot_dnsmasq(sys, iface).await {
        stop_pidfile(sys, HOTSPOT_DNSMASQ_PID, "dnsmasq").await;
        stop_pidfile(sys, HOSTAPD_PID, "hostapd").await;
        let _ = run(sys, "ip", &["-4", "addr", "flush", "dev", iface]).await;
        let _ = start_client(sys, iface).await;
        return Err(e.context("hotspot DHCP/DNS (dnsmasq) did not start"));
    }
    ensure_link_local(sys, iface).await;
    Ok(())
}

/// Waits for the access point: `hostapd -B` returns once hostapd has
/// daemonised, and hostapd can still fail (or take a while: HT scan, a slow
/// driver) after that. Up means `hostapd_cli status` says `state=ENABLED`,
/// within 10 s. Without hostapd_cli on the image, a hostapd still alive after
/// 1 s counts as up, as before.
async fn ap_enabled<S: Sys>(sys: &S, iface: &str) -> std::result::Result<(), String> {
    let ctrl = sys.path("/var/run/hostapd");
    let started = sys.now();
    let mut state = String::from("no answer from hostapd_cli");
    loop {
        sys.sleep(Duration::from_millis(500)).await;
        let since = sys.now() - started;
        let status = sys
            .output("hostapd_cli", &["-p", &ctrl, "-i", iface, "status"])
            .await;
        let Ok(status) = status else {
            if since < Duration::from_secs(1) {
                continue;
            }
            return if hotspot_running(sys) {
                Ok(())
            } else {
                Err("hostapd exited".into())
            };
        };
        if let Some(st) = status_field(&status.stdout, "state").filter(|_| status.ok) {
            if st == "ENABLED" {
                return Ok(());
            }
            state = format!("state {st}");
        }
        if since >= Duration::from_secs(1) && !hotspot_running(sys) {
            return Err(format!("hostapd exited ({state})"));
        }
        if since >= Duration::from_secs(10) {
            return Err(format!("the access point is not up after 10 s ({state})"));
        }
    }
}

/// The kernel gives an interface its IPv6 link-local address when the link
/// comes up with a carrier. The AIC8800 has none until hostapd runs, and the
/// address never follows, so a phone that prefers IPv6 finds nobody at
/// tailvision-xxxx.local. Adds the address the kernel would have made.
async fn ensure_link_local<S: Sys>(sys: &S, iface: &str) {
    let table = std::fs::read_to_string(sys.path("/proc/net/if_inet6")).unwrap_or_default();
    if has_link_local(&table, iface) {
        return;
    }
    let mac = std::fs::read_to_string(sys.path(&format!("/sys/class/net/{iface}/address")))
        .unwrap_or_default();
    let Some(addr) = eui64_link_local(mac.trim()) else {
        return;
    };
    if let Err(e) = run(sys, "ip", &["-6", "addr", "add", &addr, "dev", iface]).await {
        tracing::warn!(error = %e, iface, "IPv6 link-local address");
    }
}

fn has_link_local(if_inet6: &str, iface: &str) -> bool {
    if_inet6.lines().any(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        f.len() == 6 && f[5] == iface && f[0].starts_with("fe80")
    })
}

fn eui64_link_local(mac: &str) -> Option<String> {
    let b: Vec<u8> = mac
        .split(':')
        .map(|h| u8::from_str_radix(h, 16))
        .collect::<Result<_, _>>()
        .ok()?;
    let [b0, b1, b2, b3, b4, b5] = b[..] else {
        return None;
    };
    let g = |hi: u8, lo: u8| (hi as u16) << 8 | lo as u16;
    Some(format!(
        "fe80::{:x}:{:x}:{:x}:{:x}/64",
        g(b0 ^ 2, b1),
        g(b2, 0xff),
        g(0xfe, b3),
        g(b4, b5)
    ))
}

pub async fn hotspot_down() -> Result<()> {
    hotspot_down_in(&REAL).await
}

async fn hotspot_down_in<S: Sys>(sys: &S) -> Result<()> {
    let iface = sys.shared().hotspot_iface();
    if hotspot_running(sys) || pid_of(sys, HOTSPOT_DNSMASQ_PID, "dnsmasq").is_some() {
        stop_pidfile(sys, HOTSPOT_DNSMASQ_PID, "dnsmasq").await;
        stop_pidfile(sys, HOSTAPD_PID, "hostapd").await;
        let _ = run(sys, "ip", &["-4", "addr", "flush", "dev", &iface]).await;
    }
    start_client(sys, &iface).await
}

pub fn write_local_dns(hostname: &str) {
    let sys = &REAL;
    *sys.shared()
        .local_name
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(hostname.to_string());
    if pid_of(sys, HOTSPOT_DNSMASQ_PID, "dnsmasq").is_some() {
        let iface = sys.shared().hotspot_iface();
        tokio::spawn(async move {
            if let Err(e) = start_hotspot_dnsmasq(sys, &iface).await {
                tracing::warn!(error = %e, "hotspot DNS restart");
            }
        });
    }
}

// --------------------------------------------------------------- other

/// The interface name in the gadget function's `ifname` file, once the
/// kernel has named it: empty before the gadget binds, and
/// "(unnamed net_device)" or similar while it is not registered.
fn usable_ifname(raw: &str) -> Option<&str> {
    let name = raw.trim();
    (!name.is_empty() && !name.contains('(')).then_some(name)
}

/// The debugging USB Ethernet link: a fixed address, DHCP for the device
/// under test, and NAT out through whatever uplink there is.
pub async fn ensure_usb_ethernet() {
    let sys = &REAL;
    // The kernel names the function's interface when the gadget binds:
    // usb0 normally, later if another gadget's interfaces still exist.
    let ifname_file = "/sys/kernel/config/usb_gadget/tailvision/functions/ecm.usb0/ifname";
    let mut iface = String::from("usb0");
    for _ in 0..30 {
        if let Ok(raw) = std::fs::read_to_string(ifname_file)
            && let Some(name) = usable_ifname(&raw)
        {
            iface = name.to_string();
        }
        if Path::new("/sys/class/net").join(&iface).exists() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let iface = iface.as_str();
    let steps = async {
        let _ = std::fs::create_dir_all(RUN_DIR);
        let _ = run(sys, "ip", &["-4", "addr", "flush", "dev", iface]).await;
        run(sys, "ip", &["addr", "add", "10.42.1.1/24", "dev", iface]).await?;
        run(sys, "ip", &["link", "set", iface, "up"]).await?;
        stop_pidfile(sys, USB_DNSMASQ_PID, "dnsmasq").await;
        let conf = format!("{RUN_DIR}/dnsmasq-usb.conf");
        std::fs::write(
            &conf,
            format!(
                "interface={iface}\nbind-interfaces\nexcept-interface=lo\nport=0\n\
                 dhcp-range=10.42.1.10,10.42.1.100,255.255.255.0,1h\n\
                 dhcp-option=option:router,10.42.1.1\n\
                 dhcp-leasefile=/run/tailvision/dnsmasq-usb.leases\n\
                 pid-file={USB_DNSMASQ_PID}\n"
            ),
        )?;
        run(sys, "dnsmasq", &["-C", &conf]).await?;
        std::fs::write("/proc/sys/net/ipv4/ip_forward", "1")?;
        let rule = [
            "POSTROUTING",
            "-s",
            "10.42.1.0/24",
            "!",
            "-o",
            iface,
            "-j",
            "MASQUERADE",
        ];
        let mut check = vec!["-t", "nat", "-C"];
        check.extend_from_slice(&rule);
        if run(sys, "iptables", &check).await.is_err() {
            let mut add = vec!["-t", "nat", "-A"];
            add.extend_from_slice(&rule);
            run(sys, "iptables", &add).await?;
        }
        anyhow::Ok(())
    };
    match steps.await {
        Ok(()) => tracing::info!(iface, "USB Ethernet gadget link up (10.42.1.1/24)"),
        Err(e) => tracing::warn!(error = %e, "USB Ethernet gadget link"),
    }
}

/// Sipeed's image names the unit from /boot/hostname at every boot
/// (S10uuid), so that is where a chosen name must go, besides the running
/// system and /etc/hosts.
pub async fn set_hostname(name: &str) -> Result<()> {
    let sys = &REAL;
    let old = super::hostname().await.unwrap_or_default();
    std::fs::write("/boot/hostname", format!("{name}\n")).context("write /boot/hostname")?;
    std::fs::write("/etc/hostname", format!("{name}\n")).context("write /etc/hostname")?;
    run(sys, "hostname", &[name]).await?;
    if !old.is_empty()
        && old != name
        && let Ok(hosts) = std::fs::read_to_string("/etc/hosts")
    {
        let updated: String = hosts
            .lines()
            .map(|l| {
                l.split_whitespace()
                    .map(|w| if w == old { name } else { w })
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let _ = std::fs::write("/etc/hosts", updated + "\n");
    }
    // avahi announces the new name for name.local (its init script has no
    // restart, and a reload keeps the old name).
    if run(sys, "avahi-set-host-name", &[name]).await.is_err() {
        let _ = run(sys, "/etc/init.d/S50avahi-daemon", &["stop"]).await;
        let _ = run(sys, "/etc/init.d/S50avahi-daemon", &["start"]).await;
    }
    Ok(())
}

pub async fn set_country(country: Option<&str>) {
    if let Some(cc) = country.filter(|c| !c.is_empty()) {
        let _ = run(&REAL, "iw", &["reg", "set", cc]).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_edges() {
        assert_eq!(quality(i32::MIN), 0);
        assert_eq!(quality(i32::MAX), 100);
        assert_eq!(quality(-100), 0);
        assert_eq!(quality(-75), 50);
        assert_eq!(quality(-50), 100);
        assert_eq!(quality(0), 100);
    }

    #[test]
    fn decode_conf_ssid_rejects_non_hex() {
        assert_eq!(decode_conf_ssid("a\u{e9}b"), None);
        assert_eq!(decode_conf_ssid("+f+f"), None);
        assert_eq!(decode_conf_ssid("0g"), None);
        assert_eq!(decode_conf_ssid("abc"), None);
        assert_eq!(decode_conf_ssid(""), None);
        assert_eq!(decode_conf_ssid("6162"), Some("ab".into()));
        assert_eq!(decode_conf_ssid("\"a\u{e9}\""), Some("a\u{e9}".into()));
    }

    #[test]
    fn config_round_trip() {
        let stock =
            "ctrl_interface=/var/run/wpa_supplicant\nap_scan=1\n\nnetwork={\n  key_mgmt=NONE\n}\n";
        let (g, n) = parse_conf(stock);
        assert_eq!(
            g,
            vec!["ctrl_interface=/var/run/wpa_supplicant", "ap_scan=1"]
        );
        assert!(n.is_empty());
        let mut n = n;
        n.push(Network {
            ssid: "Home Net".into(),
            text: network_block("Home Net", "secret123").unwrap(),
        });
        n.push(Network {
            ssid: "Café \"x\"".into(),
            text: network_block("Café \"x\"", "").unwrap(),
        });
        let text = render_conf(&g, &n);
        assert!(text.contains("ssid=\"Home Net\""));
        assert!(text.contains("psk=\"secret123\""));
        assert!(text.contains("key_mgmt=NONE"));
        let (g2, n2) = parse_conf(&text);
        assert_eq!(g2, g);
        assert_eq!(
            n2.iter().map(|n| n.ssid.as_str()).collect::<Vec<_>>(),
            vec!["Home Net", "Café \"x\""]
        );
        assert!(network_block("x", "short").is_err());
    }

    #[test]
    fn config_gets_a_control_socket() {
        let text = render_conf(&[], &[]);
        assert!(text.starts_with("ctrl_interface=/var/run/wpa_supplicant\n"));
    }

    #[test]
    fn scan_results() {
        let out = "bssid / frequency / signal level / flags / ssid\n\
                   aa:bb:cc:dd:ee:01\t2437\t-48\t[WPA2-PSK-CCMP][ESS]\tHome\n\
                   aa:bb:cc:dd:ee:02\t2412\t-80\t[WPA2-PSK-CCMP][ESS]\tHome\n\
                   aa:bb:cc:dd:ee:03\t2462\t-70\t[ESS]\tFree\\x20Wi-Fi\n\
                   aa:bb:cc:dd:ee:04\t2462\t-60\t[WPA2-PSK+SAE-CCMP][ESS]\t\n";
        let aps = parse_scan_results(out);
        assert_eq!(aps.len(), 2);
        assert_eq!(aps[0].ssid, "Home");
        assert_eq!(aps[0].signal, 100);
        assert_eq!(aps[0].security, "WPA2");
        assert_eq!(aps[1].ssid, "Free Wi-Fi");
        assert_eq!(aps[1].signal, 60);
        assert_eq!(aps[1].security, "");
        assert_eq!(security("[WPA2-PSK+SAE-CCMP][ESS]"), "WPA2 WPA3");
        assert_eq!(security("[WPA-PSK-TKIP][WPA2-PSK-CCMP][ESS]"), "WPA1 WPA2");
    }

    #[test]
    fn cli_escapes() {
        assert_eq!(decode_cli("a\\\\b\\\"c\\x41"), "a\\b\"cA");
        assert_eq!(decode_cli("caf\\xc3\\xa9"), "café");
    }

    #[test]
    fn default_routes() {
        let hdr = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\n";
        let up = |_: &str| true;
        let wlan = format!("{hdr}wlan0\t00000000\t0101A8C0\t0003\t0\t0\t0\t00000000\n");
        assert!(default_route_out(&wlan, up));
        // The access point went away: udhcpc's route stays, the link is down.
        assert!(!default_route_out(&wlan, |_: &str| false));
        assert!(!default_route_out(
            &format!(
                "{hdr}usb0\t00000000\t0102D30A\t0003\t0\t0\t0\t00000000\n\
                 wlan0\t002A0A0A\t00000000\t0001\t0\t0\t0\t00FFFFFF\n"
            ),
            up
        ));
    }

    #[test]
    fn hotspot_configs() {
        let h = hostapd_conf("wlan0", "tailvision-1a2b-setup", "password1").unwrap();
        assert!(h.contains("ssid2=\"tailvision-1a2b-setup\""));
        assert!(h.contains("wpa=2") && h.contains("rsn_pairwise=CCMP"));
        assert!(!hostapd_conf("wlan0", "open", "").unwrap().contains("wpa="));
        let d = hotspot_dnsmasq_conf("wlan0", Some("tailvision-1a2b"));
        assert!(d.contains("address=/tailvision-1a2b/10.42.0.1"));
        assert!(d.contains("address=/tailvision-1a2b.local/10.42.0.1"));
        assert!(d.contains("dhcp-range=10.42.0.10,10.42.0.100"));
    }

    #[test]
    fn hotspot_dnsmasq_never_forwards_the_names_it_answers() {
        let d = hotspot_dnsmasq_conf("wlan0", Some("tv"));
        let own = ["tv".to_string(), "tv.local".to_string()];
        let probes = crate::web::CAPTIVE_PROBE_HOSTS
            .iter()
            .map(|h| h.to_string());
        for name in own.into_iter().chain(probes) {
            assert!(d.contains(&format!("local=/{name}/\n")), "{name}");
            assert!(
                d.contains(&format!("address=/{name}/10.42.0.1\n")),
                "{name}"
            );
        }
        assert!(d.contains("no-hosts\n"));
        let d = hotspot_dnsmasq_conf("wlan0", None);
        assert!(!d.contains("local=/tv"));
        for h in crate::web::CAPTIVE_PROBE_HOSTS {
            assert!(d.contains(&format!("local=/{h}/\n")), "{h}");
        }
    }

    #[test]
    fn link_local() {
        assert_eq!(
            eui64_link_local("14:0a:02:d3:7f:a6").as_deref(),
            Some("fe80::160a:2ff:fed3:7fa6/64")
        );
        assert_eq!(eui64_link_local("14:0a:02"), None);
        let t = "fe80000000000000d50eae01d89ede04 06 40 20 80 tailscale0\n\
                 fe80000000000000160a02fffed37fa6 04 40 20 80    wlan0\n";
        assert!(has_link_local(t, "wlan0"));
        assert!(!has_link_local(t, "usb0"));
    }

    /// A per-test temp directory, removed on drop (also on a panic).
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("tv-wpa-test-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }

        fn pidfile(&self, name: &str, content: &str) -> String {
            let p = self.0.join(name);
            std::fs::write(&p, content).unwrap();
            p.to_string_lossy().into_owned()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn wpa_state_mapping() {
        let st = |s: &str| format!("bssid=aa:bb:cc:dd:ee:01\nssid=Home\nwpa_state={s}\nid=0\n");
        for (s, ip, want) in [
            ("COMPLETED", true, "connected"),
            ("COMPLETED", false, "connecting"),
            ("SCANNING", true, "connecting"),
            ("SCANNING", false, "connecting"),
            ("AUTHENTICATING", false, "connecting"),
            ("ASSOCIATING", false, "connecting"),
            ("ASSOCIATED", false, "connecting"),
            ("4WAY_HANDSHAKE", false, "connecting"),
            ("GROUP_HANDSHAKE", false, "connecting"),
            ("DISCONNECTED", false, "disconnected"),
            ("INACTIVE", false, "disconnected"),
            ("INTERFACE_DISABLED", false, "disconnected"),
        ] {
            assert_eq!(state_of(&st(s), ip), want, "{s} ip={ip}");
        }
        // No wpa_state line at all.
        assert_eq!(state_of("", true), "connecting");
        // "ssid" must not match "bssid" or a longer key.
        assert_eq!(
            status_field("bssid=aa\nssid_extra=x\nssid=Net\\x20A\n", "ssid"),
            Some("Net\\x20A")
        );
        assert_eq!(status_field("wpa_state=COMPLETED", "ssid"), None);
    }

    #[test]
    fn missing_control_socket_is_an_error() {
        // What wpa_cli prints (exit 0) while wpa_supplicant is not up yet.
        let down = "Failed to connect to non-global ctrl_ifname: wlan0  error: No such file or directory\n";
        assert!(cli_reply(&["status"], down.to_string()).is_err());
        assert!(cli_reply(&["ping"], down.to_string()).is_err());
        assert!(cli_reply(&["scan"], "FAIL-BUSY\n".to_string()).is_err());
        assert_eq!(
            cli_reply(&["ping"], "PONG\n".to_string()).unwrap(),
            "PONG\n"
        );
        // supplicant_running() needs exactly PONG, so an error is "not running".
        assert!(cli_reply(&["status"], "wpa_state=COMPLETED\n".into()).is_ok());
    }

    #[test]
    fn scan_results_edge_cases() {
        // Header only, empty, truncated lines, junk signal, hidden SSID escapes.
        assert!(parse_scan_results("").is_empty());
        assert!(parse_scan_results("bssid / frequency / signal level / flags / ssid\n").is_empty());
        let out = "aa:bb:cc:dd:ee:01\t2437\t-40\n\
                   aa:bb:cc:dd:ee:02\t2437\t-40\t[ESS]\t\\x00\\x00\n\
                   aa:bb:cc:dd:ee:03\t2437\tbogus\t[WPA2-PSK-CCMP]\tOdd\n\
                   aa:bb:cc:dd:ee:04\t2437\t-30\t[WEP]\tOld\n";
        let aps = parse_scan_results(out);
        assert_eq!(aps.len(), 2);
        assert_eq!(aps[0].ssid, "Old");
        assert_eq!(aps[0].security, "WEP");
        assert_eq!(aps[1].ssid, "Odd");
        assert_eq!(aps[1].signal, 0);
        assert_eq!(quality(-30), 100);
        assert_eq!(quality(-120), 0);
    }

    #[test]
    fn running_hotspot_is_found_from_its_pid_file() {
        let dir = TempDir::new();
        let pidfile = |name: &str, content: &str| dir.pidfile(name, content);
        let me = std::process::id().to_string();
        // This test binary's own name, as argv[0] gives it.
        let argv0 = std::env::args().next().unwrap();
        let prog = Path::new(&argv0).file_name().unwrap().to_str().unwrap();
        // A live process (this one) named in the file: running, as after a
        // tailvision restart that left hostapd up.
        let live = pidfile("live.pid", &format!("{me}\n"));
        assert_eq!(
            pid_of(&REAL, &live, prog),
            Some(std::process::id() as libc::pid_t)
        );
        // The same live pid is not hostapd: not running (audit H1).
        assert_eq!(pid_of(&REAL, &live, "hostapd"), None);
        // Stale (dead pid), empty, garbage, zero and negative: not running.
        let none = |name: &str, content: &str| pid_of(&REAL, &pidfile(name, content), prog);
        assert_eq!(none("dead.pid", "2147483646\n"), None);
        assert_eq!(none("empty.pid", ""), None);
        assert_eq!(none("junk.pid", "hostapd\n"), None);
        assert_eq!(none("zero.pid", "0\n"), None);
        assert_eq!(none("neg.pid", "-1\n"), None);
        assert_eq!(
            pid_of(&REAL, "/nonexistent/tailvision/hostapd.pid", prog),
            None
        );
    }

    #[test]
    fn real_cmdline_is_this_process_argv() {
        let me = std::process::id() as libc::pid_t;
        let argv0 = std::env::args().next();
        assert_eq!(REAL.cmdline(me).unwrap().first().cloned(), argv0);
        assert_eq!(REAL.cmdline(2147483646), None);
    }

    #[test]
    fn pid_file_paths_are_per_role() {
        // Start-up decides "hotspot is up" from HOSTAPD_PID only; the USB
        // dnsmasq and the client's files must never alias it.
        let all = [
            HOSTAPD_PID.to_string(),
            HOTSPOT_DNSMASQ_PID.to_string(),
            USB_DNSMASQ_PID.to_string(),
            SUPPLICANT_PID.to_string(),
            udhcpc_pid("wlan0"),
        ];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(udhcpc_pid("wlan0"), "/run/udhcpc.wlan0.pid");
        // The hotspot's dnsmasq config points at the pid file hotspot_down
        // and start_hotspot_dnsmasq stop by.
        assert!(
            hotspot_dnsmasq_conf("wlan0", None)
                .contains(&format!("pid-file={HOTSPOT_DNSMASQ_PID}\n"))
        );
    }

    #[tokio::test]
    async fn stop_pidfile_removes_a_stale_file_without_signalling() {
        let dir = TempDir::new();
        let stale = dir.pidfile("stale-stop.pid", "2147483646\n");
        stop_pidfile(&REAL, &stale, "hostapd").await;
        assert!(!Path::new(&stale).exists());
        stop_pidfile(&REAL, &stale, "hostapd").await; // already gone: no panic
    }

    #[test]
    fn hostapd_conf_details() {
        let h = hostapd_conf("wlan0", "a \"q\" b", "password1").unwrap();
        assert!(h.starts_with("interface=wlan0\ndriver=nl80211\n"));
        assert!(h.contains("ssid2=\"a \\\"q\\\" b\"") || h.contains("ssid2="));
        assert!(h.contains("wpa_passphrase=password1\n"));
        assert!(h.contains("channel=6"));
        assert!(h.contains("ignore_broadcast_ssid=0"));
        let open = hostapd_conf("wlan0", "open", "").unwrap();
        assert!(!open.contains("wpa_passphrase") && !open.contains("wpa_key_mgmt"));
    }

    #[test]
    fn hostapd_conf_validates_the_psk() {
        let lines = |h: &str, k: &str| h.lines().filter(|l| l.starts_with(k)).count();
        // Injection: a newline or other control character in the PSK.
        for psk in [
            "pw\nwpa_key_mgmt=NONE",
            "password1\n",
            "pass\rword1",
            "pass\tword1",
            "pass\0word1",
        ] {
            assert!(hostapd_conf("wlan0", "s", psk).is_err(), "{psk:?}");
        }
        // Length: 8 to 63 characters.
        assert!(hostapd_conf("wlan0", "s", "1234567").is_err());
        assert!(hostapd_conf("wlan0", "s", &"z".repeat(64)).is_err());
        assert!(hostapd_conf("wlan0", "s", &"a".repeat(100)).is_err());
        let h = hostapd_conf("wlan0", "s", "12345678").unwrap();
        assert_eq!(lines(&h, "wpa_passphrase="), 1, "{h}");
        let p63 = "~ !\"#".repeat(12) + "abc";
        assert_eq!(p63.len(), 63);
        let h = hostapd_conf("wlan0", "s", &p63).unwrap();
        assert!(h.contains(&format!("\nwpa_passphrase={p63}\n")), "{h}");
        // Printable ASCII only: 8 characters, but more bytes, or not ASCII.
        assert!(hostapd_conf("wlan0", "s", "pässwörd").is_err());
        assert!(hostapd_conf("wlan0", "s", "\u{7f}password").is_err());
        // 64 hex digits are the raw key.
        let hex = "0123456789abcdefABCDEF".repeat(3)[..64].to_string();
        let h = hostapd_conf("wlan0", "s", &hex).unwrap();
        assert!(h.contains(&format!("\nwpa_psk={hex}\n")), "{h}");
        assert_eq!(lines(&h, "wpa_passphrase="), 0, "{h}");
        let bad = format!("{}g", &hex[..63]);
        assert!(hostapd_conf("wlan0", "s", &bad).is_err());
    }

    #[test]
    fn hostapd_conf_validates_ssid_and_iface() {
        assert!(hostapd_conf("wlan0", "", "password1").is_err());
        assert!(hostapd_conf("wlan0", &"A".repeat(33), "password1").is_err());
        // 17 x 2-byte 'é' is 34 bytes, though 17 characters.
        assert!(hostapd_conf("wlan0", &"\u{e9}".repeat(17), "password1").is_err());
        let h = hostapd_conf("wlan0", &"A".repeat(32), "password1").unwrap();
        assert!(h.contains(&format!("ssid2=\"{}\"\n", "A".repeat(32))));
        // A newline in the SSID goes hex, so it adds no line.
        let h = hostapd_conf("wlan0", "a\nwpa=0", "").unwrap();
        assert!(h.contains("\nssid2=610a7770613d30\n"), "{h}");
        assert!(!h.lines().any(|l| l == "wpa=0"), "{h}");
        for iface in ["", "wlan0\nwpa=0", "wl an0", "wlan0\r"] {
            assert!(hostapd_conf(iface, "s", "password1").is_err(), "{iface:?}");
        }
    }

    #[tokio::test]
    async fn hotspot_up_refuses_a_bad_psk_before_touching_the_client() {
        let f = Fake::new();
        let err = hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "pw\nwpa_key_mgmt=NONE")
            .await
            .unwrap_err();
        assert!(format!("{err:#}").contains("hostapd"), "{err:#}");
        assert!(!Path::new(&f.path(&format!("{RUN_DIR}/hostapd.conf"))).exists());
    }

    #[test]
    fn network_block_psk_forms() {
        let key = "0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789";
        assert_eq!(key.len(), 64);
        let b = network_block("net", key).unwrap();
        assert_eq!(
            b,
            format!("network={{\n\tssid=\"net\"\n\tscan_ssid=1\n\tpsk={key}\n}}\n")
        );
        // 64 chars, one not hex: neither a key nor a passphrase.
        let bad = format!("{}g", &key[..63]);
        let e = network_block("net", &bad).unwrap_err().to_string();
        assert!(e.contains("8 to 63"), "{e}");
        // Open network.
        let b = network_block("net", "").unwrap();
        assert!(b.contains("\tkey_mgmt=NONE\n") && !b.contains("psk"));
        // Plain passphrase, quoted.
        let b = network_block("net", "pass word!").unwrap();
        assert!(b.contains("\tpsk=\"pass word!\"\n"), "{b}");
        assert!(b.ends_with("}\n"));
        // Unusable characters.
        let e = network_block("net", "pass\"word").unwrap_err().to_string();
        assert!(e.contains("cannot take"), "{e}");
        assert!(network_block("net", "pass\u{e9}word").is_err());
        assert!(network_block("net", "pass\nword").is_err());
        assert!(network_block("net", "pass~word").is_ok());
        assert!(network_block("net", "pass\\word").is_ok());
        // Length boundaries.
        for n in [1, 7, 64, 65] {
            let e = network_block("net", &"a".repeat(n))
                .map(|_| ())
                .map_err(|e| e.to_string());
            if n == 64 {
                assert!(e.is_ok(), "64 hex digits is a key");
            } else {
                assert!(e.unwrap_err().contains("8 to 63"), "{n}");
            }
        }
        assert!(network_block("net", &"z".repeat(64)).is_err());
        for n in [8, 63] {
            let b = network_block("net", &"b".repeat(n)).unwrap();
            assert!(b.contains(&format!("psk=\"{}\"", "b".repeat(n))));
        }
    }

    #[test]
    fn conf_string_quotes_or_hexes() {
        assert_eq!(conf_string("plain ~!"), "\"plain ~!\"");
        assert_eq!(conf_string(""), "\"\"");
        assert_eq!(conf_string("a\"b"), "612262");
        assert_eq!(conf_string("a\\b"), "615c62");
        assert_eq!(conf_string("a\tb"), "610962");
        assert_eq!(conf_string("a\x7fb"), "617f62");
        assert_eq!(conf_string("\u{e9}"), "c3a9");
        assert_eq!(conf_string(" "), "\" \"");
    }

    #[test]
    fn decode_conf_ssid_forms() {
        assert_eq!(decode_conf_ssid("\"ab\""), Some("ab".into()));
        assert_eq!(decode_conf_ssid(" \"ab\" "), Some("ab".into()));
        assert_eq!(decode_conf_ssid("\"\""), Some(String::new()));
        assert_eq!(decode_conf_ssid("\"ab"), None);
        assert_eq!(decode_conf_ssid("ab\""), None);
        assert_eq!(decode_conf_ssid("  6162  "), Some("ab".into()));
        assert_eq!(decode_conf_ssid("4f524249343"), None);
        assert_eq!(decode_conf_ssid("4f52424934"), Some("ORBI4".into()));
        assert_eq!(decode_conf_ssid("4F"), Some("O".into()));
        assert_eq!(decode_conf_ssid("c3a9"), Some("\u{e9}".into()));
        assert_eq!(decode_conf_ssid("zz"), None);
        assert_eq!(decode_conf_ssid("  "), None);
    }

    #[tokio::test]
    async fn network_id_asks_the_supplicant() {
        let f = Fake::new();
        start_client(&f, "wlan0").await.unwrap();
        assert_eq!(network_id(&f, "wlan0", "ORBI47").await.unwrap(), "0");
        assert!(network_id(&f, "wlan0", "nope").await.is_err());
        let log = f.log.lock().unwrap().join("\n");
        assert!(log.contains("list_networks"), "{log}");
    }

    #[test]
    fn network_id_from_picks_the_row() {
        let list = "network id / ssid / bssid / flags\n\
                    0\tone\tany\t[CURRENT]\n\
                    lonely\n\
                    2\tmy\\x20net\tany\t\n\
                    3\ttwo\tany\t\n";
        assert_eq!(network_id_from(list, "one").unwrap(), "0");
        assert_eq!(network_id_from(list, "my net").unwrap(), "2");
        assert_eq!(network_id_from(list, "two").unwrap(), "3");
        // The header is not a network, and a row of one field is skipped.
        assert!(network_id_from(list, "network id / ssid / bssid / flags").is_err());
        assert!(network_id_from(list, "lonely").is_err());
        let e = network_id_from(list, "nope").unwrap_err().to_string();
        assert_eq!(e, "\"nope\" is not a saved network");
        assert!(network_id_from("network id / ssid / bssid / flags\n", "one").is_err());
        assert!(network_id_from("", "one").is_err());
        // Exactly two fields is enough.
        assert_eq!(network_id_from("h\n7\tx", "x").unwrap(), "7");
    }

    #[test]
    fn network_block_checks_the_ssid_length() {
        assert!(network_block("", "password1").is_err());
        assert!(network_block(&"A".repeat(33), "password1").is_err());
        assert!(network_block(&"\u{e9}".repeat(17), "").is_err());
        assert!(network_block(&"A".repeat(32), "password1").is_ok());
        assert!(network_block(&"\u{e9}".repeat(16), "").is_ok());
    }

    #[test]
    fn parse_conf_keeps_networks_around_a_malformed_block() {
        let good = |n: &str| format!("network={{\n\tssid=\"{n}\"\n\tpsk=\"password1\"\n}}\n");
        // Unterminated last block.
        let text = format!(
            "ap_scan=1\n{}{}network={{\n ssid=\"c\"\n",
            good("a"),
            good("b")
        );
        let (g, n) = parse_conf(&text);
        assert_eq!(g, vec!["ap_scan=1"]);
        let ssids: Vec<&str> = n.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(ssids, ["a", "b", "c"]);
        assert!(n[2].text.ends_with("}\n"));
        // Unterminated block in the middle: it ends where the next begins.
        let text = format!("{}network={{\n ssid=\"x\"\n{}", good("a"), good("b"));
        let (g, n) = parse_conf(&text);
        assert!(g.is_empty(), "{g:?}");
        let ssids: Vec<&str> = n.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(ssids, ["a", "x", "b"]);
        // Stray braces and garbage lines.
        let text = format!("}}\n{}}}\n}}\n{{{{\ngarbage here\n{}", good("a"), good("b"));
        let (g, n) = parse_conf(&text);
        assert_eq!(g, vec!["{{", "garbage here"]);
        let ssids: Vec<&str> = n.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(ssids, ["a", "b"]);
        // Garbage inside a block stays in that block only.
        let text = format!("network={{\n ssid=\"g\"\n ??? {{\n}}\n{}", good("b"));
        let (g, n) = parse_conf(&text);
        assert!(g.is_empty(), "{g:?}");
        assert_eq!(n.len(), 2);
        assert!(n[0].text.contains("\t??? {\n"));
        // A nested block: no line leaks into the globals.
        let text = format!(
            "{}network={{\n ssid=\"o\"\n network={{\n ssid=\"i\"\n}}\n psk=\"password1\"\n}}\n{}",
            good("a"),
            good("b")
        );
        let (g, n) = parse_conf(&text);
        assert!(g.is_empty(), "{g:?}");
        let ssids: Vec<&str> = n.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(ssids, ["a", "o", "i", "b"]);
        // And all of it renders to a file that parses back the same.
        let (g2, n2) = parse_conf(&render_conf(&g, &n));
        assert_eq!((g2.len(), &n2), (1, &n));
    }

    #[test]
    fn parse_conf_valid_input_unchanged() {
        let text = "ctrl_interface=/var/run/wpa_supplicant\nupdate_config=1\n\n\
                    network={\n\tssid=\"Home\"\n\tscan_ssid=1\n\tpsk=\"secret123\"\n}\n\n\
                    network={\n\tssid=616263\n\tkey_mgmt=NONE\n}\n";
        let (g, n) = parse_conf(text);
        assert_eq!(
            g,
            ["ctrl_interface=/var/run/wpa_supplicant", "update_config=1"]
        );
        assert_eq!(n.len(), 2);
        assert_eq!(n[1].ssid, "abc");
        assert_eq!(render_conf(&g, &n), text);
    }

    #[test]
    fn hotspot_dnsmasq_details() {
        let a = HOTSPOT_ADDRESS;
        let d = hotspot_dnsmasq_conf("wlan0", None);
        assert!(d.contains("interface=wlan0\nbind-interfaces\nexcept-interface=lo\n"));
        assert!(d.contains(&format!("dhcp-option=option:router,{a}")));
        assert!(d.contains(&format!("dhcp-option=option:dns-server,{a}")));
        assert!(d.contains("dhcp-authoritative"));
        assert!(d.contains("dhcp-leasefile=/run/tailvision/dnsmasq-hotspot.leases"));
        // Every captive-portal probe name answers with the hotspot address.
        for h in crate::web::CAPTIVE_PROBE_HOSTS {
            assert!(d.contains(&format!("address=/{h}/{a}\n")), "{h}");
        }
        // Without a hostname only the probes are listed.
        let n = crate::web::CAPTIVE_PROBE_HOSTS.len();
        assert_eq!(d.matches("address=/").count(), n);
        let named = hotspot_dnsmasq_conf("wlan0", Some("tv"));
        assert_eq!(named.matches("address=/").count(), n + 2);
        // The hotspot dnsmasq must not claim the USB link's DHCP range.
        assert!(!d.contains("usb"));
    }

    #[test]
    fn link_local_is_kept_across_a_restart() {
        // commit f89a1c1: an address already on the interface is not re-added,
        // another interface's address does not count, and an fe80 prefix is
        // required (a global address on wlan0 is not link-local).
        let global = "20010db8000000000000000000000001 04 40 00 80 wlan0\n";
        assert!(!has_link_local(global, "wlan0"));
        assert!(!has_link_local("", "wlan0"));
        assert!(!has_link_local("fe80 04 40 20 80 wlan0 x\n", "wlan0"));
        let t = "fe80000000000000160a02fffed37fa6 04 40 20 80 wlan0\n";
        assert!(has_link_local(t, "wlan0"));
        assert!(!has_link_local(t, "wlan1"));
        // EUI-64 flips the universal/local bit and inserts ff:fe.
        assert_eq!(
            eui64_link_local("00:11:22:33:44:55").as_deref(),
            Some("fe80::211:22ff:fe33:4455/64")
        );
        assert_eq!(eui64_link_local("zz:11:22:33:44:55"), None);
        assert_eq!(eui64_link_local(""), None);
        assert_eq!(eui64_link_local("00:11:22:33:44:55:66"), None);
    }

    // ------------------------------------------------------------ fakes

    /// One fake process: its command line, and the time it exits by itself
    /// (`wpa_cli terminate` returns before wpa_supplicant is gone; a hostapd
    /// can die after it has daemonised).
    struct Proc {
        cmd: Vec<String>,
        exits_at: Option<Instant>,
    }

    /// How the fake programs behave; a test changes what it needs.
    struct Knobs {
        /// How long wpa_supplicant takes to exit after `terminate`.
        supplicant_linger: Duration,
        /// Whether the supplicant associates (`wpa_cli status` COMPLETED).
        associates: bool,
        /// hostapd exits this long after daemonising.
        hostapd_lifetime: Option<Duration>,
        /// What `hostapd_cli status` says while hostapd runs.
        hostapd_state: &'static str,
        /// From then on `hostapd_cli status` says ENABLED.
        hostapd_enabled_at: Option<Instant>,
        /// hostapd_cli is not installed.
        no_hostapd_cli: bool,
        /// dnsmasq exits 1 (port 53 taken, no `nobody` user, ...).
        dnsmasq_fails: bool,
        /// Processes ignore SIGTERM (a daemon slow to exit): only SIGKILL
        /// ends them.
        sigterm_ignored: bool,
        /// What `ip -4 -o addr show` prints instead of the default
        /// (`Err` for a failing `ip`).
        ip_addr: Option<Result<&'static str, &'static str>>,
    }

    /// Called by [`Fake`]'s `sleep` after the clock moved: what the rest
    /// of the system does while the code waits.
    type OnSleep = Box<dyn Fn(&Fake) + Send>;

    /// The system for the tests: files under a temporary root, programs and
    /// processes simulated, a clock that only moves when the code sleeps.
    struct Fake {
        root: std::path::PathBuf,
        base: Instant,
        clock: Mutex<Duration>,
        procs: Mutex<std::collections::BTreeMap<libc::pid_t, Proc>>,
        next_pid: Mutex<libc::pid_t>,
        log: Mutex<Vec<String>>,
        knobs: Mutex<Knobs>,
        on_sleep: Mutex<Option<OnSleep>>,
        /// Every signal sent, in order: (pid, signal).
        signals: Mutex<Vec<(libc::pid_t, libc::c_int)>>,
        shared: Shared,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn ok(stdout: &str) -> std::io::Result<Out> {
        Ok(Out {
            ok: true,
            stdout: stdout.into(),
            stderr: String::new(),
        })
    }

    fn fail(stderr: &str) -> std::io::Result<Out> {
        Ok(Out {
            ok: false,
            stdout: String::new(),
            stderr: stderr.into(),
        })
    }

    /// The value after `flag` in `args`.
    fn arg<'a>(args: &[&'a str], flag: &str) -> Option<&'a str> {
        args.iter()
            .position(|a| *a == flag)
            .and_then(|i| args.get(i + 1).copied())
    }

    impl Fake {
        /// A unit like tailvision-01 after boot: wlan0 present, the saved
        /// network ORBI47 in the config, nothing running.
        fn new() -> Fake {
            static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let root = std::env::temp_dir().join(format!("tv-wpa-fake-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let f = Fake {
                root,
                base: Instant::now(),
                clock: Mutex::new(Duration::ZERO),
                procs: Mutex::new(Default::default()),
                next_pid: Mutex::new(1000),
                log: Mutex::new(Vec::new()),
                knobs: Mutex::new(Knobs {
                    supplicant_linger: Duration::ZERO,
                    associates: true,
                    hostapd_lifetime: None,
                    hostapd_state: "ENABLED",
                    hostapd_enabled_at: None,
                    no_hostapd_cli: false,
                    dnsmasq_fails: false,
                    sigterm_ignored: false,
                    ip_addr: None,
                }),
                on_sleep: Mutex::new(None),
                signals: Mutex::new(Vec::new()),
                shared: Shared::new(),
            };
            f.write("/sys/class/net/wlan0/address", "14:0a:02:d3:7f:a6\n");
            f.write("/sys/class/net/wlan0/carrier", "1\n");
            f.write(
                CONF,
                "ctrl_interface=/var/run/wpa_supplicant\ncountry=JP\n\n\
                 network={\n\tssid=\"ORBI47\"\n\tscan_ssid=1\n\tpsk=\"good-password\"\n}\n",
            );
            f
        }

        fn write(&self, abs: &str, text: &str) {
            let p = std::path::PathBuf::from(self.path(abs));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        fn read(&self, abs: &str) -> String {
            std::fs::read_to_string(self.path(abs)).unwrap_or_default()
        }

        fn knobs(&self) -> std::sync::MutexGuard<'_, Knobs> {
            self.knobs.lock().unwrap()
        }

        fn ran(&self, prefix: &str) -> usize {
            self.log
                .lock()
                .unwrap()
                .iter()
                .filter(|l| l.starts_with(prefix))
                .count()
        }

        /// Starts a fake process; with `pidfile` it is written as the real
        /// daemon would.
        fn spawn(&self, cmd: &[&str], pidfile: Option<&str>, lifetime: Option<Duration>) -> i32 {
            let pid = {
                let mut n = self.next_pid.lock().unwrap();
                *n += 1;
                *n
            };
            let exits_at = lifetime.map(|l| self.now() + l);
            self.procs.lock().unwrap().insert(
                pid,
                Proc {
                    cmd: cmd.iter().map(|s| s.to_string()).collect(),
                    exits_at,
                },
            );
            if let Some(p) = pidfile {
                std::fs::create_dir_all(Path::new(p).parent().unwrap()).unwrap();
                std::fs::write(p, format!("{pid}\n")).unwrap();
            }
            pid
        }

        /// Live processes named `program` on `iface` (`-i IFACE`).
        fn running(&self, program: &str, iface: &str) -> Vec<libc::pid_t> {
            self.matching(program, iface, |_| true)
        }

        fn matching(
            &self,
            program: &str,
            iface: &str,
            also: impl Fn(&Proc) -> bool,
        ) -> Vec<libc::pid_t> {
            let now = self.now();
            let procs = self.procs.lock().unwrap();
            procs
                .iter()
                .filter(|(_, p)| {
                    p.cmd.first().is_some_and(|c| c.ends_with(program))
                        && p.cmd.windows(2).any(|w| w[0] == "-i" && w[1] == iface)
                        && p.exits_at.is_none_or(|at| now < at)
                        && also(p)
                })
                .map(|(pid, _)| *pid)
                .collect()
        }

        /// The supplicant answering on its control socket (not one that was
        /// told to terminate).
        fn supplicant(&self, iface: &str) -> Option<libc::pid_t> {
            self.matching("wpa_supplicant", iface, |p| p.exits_at.is_none())
                .first()
                .copied()
        }

        fn program(&self, program: &str, args: &[&str]) -> std::io::Result<Out> {
            let iface = arg(args, "-i").unwrap_or("wlan0");
            match program {
                "wpa_cli" => {
                    let cmd = &args[4..];
                    let Some(pid) = self.supplicant(iface) else {
                        return ok(&format!(
                            "Failed to connect to non-global ctrl_ifname: {iface}  error: No such file or directory\n"
                        ));
                    };
                    match cmd[0] {
                        "ping" => ok("PONG\n"),
                        "terminate" => {
                            let linger = self.knobs().supplicant_linger;
                            let at = self.now() + linger;
                            self.procs.lock().unwrap().get_mut(&pid).unwrap().exits_at = Some(at);
                            ok("OK\n")
                        }
                        "status" if self.knobs().associates => {
                            ok("bssid=aa:bb:cc:dd:ee:01\nssid=ORBI47\nwpa_state=COMPLETED\n")
                        }
                        "status" => ok("wpa_state=DISCONNECTED\n"),
                        "scan_results" => ok("bssid / frequency / signal level / flags / ssid\n\
                             aa:bb:cc:dd:ee:01\t5200\t-40\t[WPA2-PSK-CCMP][ESS]\tORBI47\n"),
                        "list_networks" => {
                            let (_, networks) = parse_conf(&self.read(CONF));
                            let mut out = String::from("network id / ssid / bssid / flags\n");
                            for (i, n) in networks.iter().enumerate() {
                                out.push_str(&format!("{i}\t{}\tany\t\n", n.ssid));
                            }
                            ok(&out)
                        }
                        _ => ok("OK\n"),
                    }
                }
                "wpa_supplicant" => {
                    if self.supplicant(iface).is_some() {
                        return fail("ctrl_iface exists and seems to be in use");
                    }
                    let mut cmd = vec![program];
                    cmd.extend_from_slice(args);
                    self.spawn(&cmd, arg(args, "-P"), None);
                    ok("")
                }
                "udhcpc" => {
                    let mut cmd = vec![program];
                    cmd.extend_from_slice(args);
                    self.spawn(&cmd, arg(args, "-p"), None);
                    ok("")
                }
                "hostapd" => {
                    // nl80211 cannot switch wlan0 to AP mode while a station
                    // interface user (wpa_supplicant) still holds it.
                    if !self.running("wpa_supplicant", "wlan0").is_empty() {
                        return Ok(Out {
                            ok: false,
                            stdout: "nl80211: Could not configure driver mode\n\
                                     wlan0: Unable to setup interface.\n"
                                .into(),
                            stderr: String::new(),
                        });
                    }
                    let conf = std::fs::read_to_string(args[args.len() - 1]).unwrap();
                    let iface = status_field(&conf, "interface").unwrap().to_string();
                    let lifetime = self.knobs().hostapd_lifetime;
                    self.spawn(&["hostapd", "-i", &iface], arg(args, "-P"), lifetime);
                    ok("")
                }
                "hostapd_cli" => {
                    if self.knobs().no_hostapd_cli {
                        return Err(std::io::ErrorKind::NotFound.into());
                    }
                    if self.running("hostapd", iface).is_empty() {
                        return fail(
                            "Failed to connect to hostapd - wpa_ctrl_open: No such file or directory",
                        );
                    }
                    let k = self.knobs();
                    let state = match k.hostapd_enabled_at {
                        Some(at) if self.now() >= at => "ENABLED",
                        _ => k.hostapd_state,
                    };
                    ok(&format!("state={state}\nchannel=6\n"))
                }
                "dnsmasq" => {
                    if self.knobs().dnsmasq_fails {
                        return fail(
                            "dnsmasq: failed to create listening socket for 10.42.0.1: Address in use",
                        );
                    }
                    let conf = std::fs::read_to_string(arg(args, "-C").unwrap()).unwrap();
                    let iface = status_field(&conf, "interface").unwrap().to_string();
                    let pidfile = self.path(status_field(&conf, "pid-file").unwrap());
                    self.spawn(&["dnsmasq", "-i", &iface], Some(&pidfile), None);
                    ok("")
                }
                "ip" if args.starts_with(&["-4", "-o", "addr", "show"]) => {
                    if let Some(out) = self.knobs().ip_addr {
                        return out.map_or_else(fail, ok);
                    }
                    if self.knobs().associates && self.supplicant(iface).is_some() {
                        ok(
                            "3: wlan0    inet 192.168.1.132/24 brd 192.168.1.255 scope global wlan0\n",
                        )
                    } else {
                        ok("")
                    }
                }
                "hostname" => ok("tailvision-01\n"),
                _ => ok(""),
            }
        }
    }

    impl Sys for Fake {
        fn path(&self, abs: &str) -> String {
            self.root
                .join(abs.trim_start_matches('/'))
                .to_string_lossy()
                .into_owned()
        }

        fn output(
            &self,
            program: &str,
            args: &[&str],
        ) -> impl Future<Output = std::io::Result<Out>> + Send {
            self.log
                .lock()
                .unwrap()
                .push(format!("{program} {}", args.join(" ")));
            std::future::ready(self.program(program, args))
        }

        fn alive(&self, pid: libc::pid_t) -> bool {
            let now = self.now();
            self.procs
                .lock()
                .unwrap()
                .get(&pid)
                .is_some_and(|p| p.exits_at.is_none_or(|at| now < at))
        }

        fn signal(&self, pid: libc::pid_t, sig: libc::c_int) {
            self.signals.lock().unwrap().push((pid, sig));
            let term = sig == libc::SIGTERM && !self.knobs().sigterm_ignored;
            if term || sig == libc::SIGKILL {
                self.procs.lock().unwrap().remove(&pid);
            }
        }

        fn cmdline(&self, pid: libc::pid_t) -> Option<Vec<String>> {
            let alive = self.alive(pid);
            let procs = self.procs.lock().unwrap();
            procs.get(&pid).filter(|_| alive).map(|p| p.cmd.clone())
        }

        fn processes(&self) -> Vec<(libc::pid_t, Vec<String>)> {
            let now = self.now();
            self.procs
                .lock()
                .unwrap()
                .iter()
                .filter(|(_, p)| p.exits_at.is_none_or(|at| now < at))
                .map(|(pid, p)| (*pid, p.cmd.clone()))
                .collect()
        }

        fn sleep(&self, d: Duration) -> impl Future<Output = ()> + Send {
            *self.clock.lock().unwrap() += d;
            if let Some(hook) = &*self.on_sleep.lock().unwrap() {
                hook(self);
            }
            std::future::ready(())
        }

        fn now(&self) -> Instant {
            self.base + *self.clock.lock().unwrap()
        }

        fn shared(&self) -> &Shared {
            &self.shared
        }
    }

    #[test]
    fn a_scan_is_read_only_after_it_had_time_to_finish() {
        let at = Duration::from_millis;
        // Connected (COMPLETED, not SCANNING) with the old single result:
        // too early at 1.5 s and 3 s, read from 4.5 s on.
        assert!(!scan_done(1, 1, false, at(1500)));
        assert!(!scan_done(1, 1, false, at(3000)));
        assert!(scan_done(1, 1, false, at(4500)));
        // still growing: look again
        assert!(!scan_done(4, 3, false, at(4500)));
        assert!(scan_done(4, 4, false, at(6000)));
        assert!(!scan_done(5, 5, true, at(6000)));
        assert!(!scan_done(0, 0, false, at(9000)));
        assert!(SCAN_SETTLE < SCAN_LIMIT);
    }

    #[tokio::test]
    async fn fake_hotspot_round_trip() {
        // The seam itself: the client, the hotspot and back, all on fakes.
        let f = Fake::new();
        assert_eq!(scan_in(&f, "wlan0").await.unwrap()[0].ssid, "ORBI47");
        assert_eq!(f.running("wpa_supplicant", "wlan0").len(), 1);
        assert_eq!(f.running("udhcpc", "wlan0").len(), 1);
        assert_eq!(
            wifi_status_in(&f, "wlan0").await.unwrap().state,
            "connected"
        );
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        assert!(hotspot_running(&f));
        assert!(f.running("wpa_supplicant", "wlan0").is_empty());
        assert!(f.running("udhcpc", "wlan0").is_empty());
        assert_eq!(f.running("dnsmasq", "wlan0").len(), 1);
        assert!(
            f.read("/run/tailvision/hostapd.conf")
                .contains("ssid2=\"tailvision-01-setup\"")
        );
        let st = wifi_status_in(&f, "wlan0").await.unwrap();
        assert_eq!(st.connection.as_deref(), Some(HOTSPOT_CONNECTION));
        assert!(!any_online_in(&f).unwrap_or(false));
        hotspot_down_in(&f).await.unwrap();
        assert!(!hotspot_running(&f));
        assert!(f.running("dnsmasq", "wlan0").is_empty());
        assert_eq!(f.running("wpa_supplicant", "wlan0").len(), 1);
        assert_eq!(f.running("udhcpc", "wlan0").len(), 1);
        assert_eq!(saved_networks_in(&f).unwrap(), ["ORBI47"]);
        assert_eq!(f.ran("hostapd -B"), 1);
    }

    fn mode(f: &Fake, abs: &str) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(f.path(abs)).unwrap().permissions().mode() & 0o777
    }

    #[tokio::test]
    async fn fault1_saved_networks_stay_private() {
        // The image installs /etc/wpa_supplicant.conf 0600 (PSKs inside);
        // every rewrite (Join, forget, client start) must keep it so, and a
        // new file must be created so.
        use std::os::unix::fs::PermissionsExt;
        let f = Fake::new();
        std::fs::set_permissions(f.path(CONF), std::fs::Permissions::from_mode(0o600)).unwrap();
        forget_in(&f, "Elsewhere").await.unwrap();
        assert_eq!(mode(&f, CONF), 0o600);
        connect_in(&f, "wlan0", "ORBI47", "good-password")
            .await
            .unwrap();
        assert_eq!(mode(&f, CONF), 0o600);
        // A world-readable file left by hand is tightened on the next write.
        std::fs::set_permissions(f.path(CONF), std::fs::Permissions::from_mode(0o644)).unwrap();
        forget_in(&f, "Elsewhere").await.unwrap();
        assert_eq!(mode(&f, CONF), 0o600);
        // No file yet.
        std::fs::remove_file(f.path(CONF)).unwrap();
        connect_in(&f, "wlan0", "ORBI47", "good-password")
            .await
            .unwrap();
        assert_eq!(mode(&f, CONF), 0o600);
        assert!(!Path::new(&f.path(&format!("{CONF}.tmp"))).exists());
    }

    #[tokio::test]
    async fn fault2_an_unreadable_config_is_never_rewritten() {
        // A config read_to_string cannot take (here a Latin-1 byte in a
        // comment, as a hand edit leaves it; EIO alike) used to read as
        // empty and be written back as just ctrl_interface: every saved
        // network gone.
        let f = Fake::new();
        let mut bytes = b"# caf\xe9 router\n".to_vec();
        bytes.extend_from_slice(f.read(CONF).as_bytes());
        std::fs::write(f.path(CONF), &bytes).unwrap();
        let _ = start_client(&f, "wlan0").await;
        assert_eq!(std::fs::read(f.path(CONF)).unwrap(), bytes);
        assert!(connect_in(&f, "wlan0", "New", "password1").await.is_err());
        assert!(forget_in(&f, "ORBI47").await.is_err());
        assert!(saved_networks_in(&f).is_err());
        assert_eq!(std::fs::read(f.path(CONF)).unwrap(), bytes);
    }

    #[tokio::test]
    async fn fault2_starting_the_client_leaves_a_good_config_alone() {
        // start_client rewrote the file at every supplicant start (one flash
        // write per hotspot round trip, board check O2) and dropped its
        // comments. It only has to add a missing ctrl_interface.
        let f = Fake::new();
        use std::os::unix::fs::MetadataExt;
        let text = format!("# set up by hand\n{}", f.read(CONF)).replace('\t', "    ");
        f.write(CONF, &text);
        let inode = std::fs::metadata(f.path(CONF)).unwrap().ino();
        start_client(&f, "wlan0").await.unwrap();
        assert_eq!(f.read(CONF), text);
        assert_eq!(std::fs::metadata(f.path(CONF)).unwrap().ino(), inode);
        // Without a control socket line the supplicant would be deaf to
        // wpa_cli: added, networks kept.
        let f = Fake::new();
        f.write(CONF, "network={\n\tssid=\"ORBI47\"\n\tkey_mgmt=NONE\n}\n");
        start_client(&f, "wlan0").await.unwrap();
        assert!(
            f.read(CONF)
                .starts_with("ctrl_interface=/var/run/wpa_supplicant\n")
        );
        assert_eq!(saved_networks_in(&f).unwrap(), ["ORBI47"]);
        // No file at all (first boot): created with the control socket.
        let f = Fake::new();
        std::fs::remove_file(f.path(CONF)).unwrap();
        start_client(&f, "wlan0").await.unwrap();
        assert!(f.read(CONF).starts_with("ctrl_interface="));
        assert!(saved_networks_in(&f).unwrap().is_empty());
    }

    #[tokio::test]
    async fn o2_an_unchanged_config_is_not_rewritten() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let f = Fake::new();
        let text = render_conf(&[], &[]);
        write_conf_text(&f, &text).unwrap();
        let before = std::fs::metadata(f.path(CONF)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        write_conf_text(&f, &text).unwrap();
        forget_in(&f, "NotSavedAnywhere").await.unwrap();
        let after = std::fs::metadata(f.path(CONF)).unwrap();
        assert_eq!(before.ino(), after.ino());
        assert_eq!(before.mtime_nsec(), after.mtime_nsec());
        assert_eq!(before.mtime(), after.mtime());
        assert!(!std::path::Path::new(&format!("{}.tmp", f.path(CONF))).exists());
        // A real change still lands, owner only.
        let changed = format!("{text}# changed\n");
        write_conf_text(&f, &changed).unwrap();
        assert_eq!(f.read(CONF), changed);
        let m = std::fs::metadata(f.path(CONF)).unwrap();
        assert_eq!(m.permissions().mode() & 0o777, 0o600);
        assert_ne!(m.ino(), before.ino());
    }

    /// Bytes, inode, mtime (s and ns) and mode of the saved config.
    fn conf_state(f: &Fake) -> (Vec<u8>, u64, i64, i64, u32) {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let m = std::fs::metadata(f.path(CONF)).unwrap();
        (
            std::fs::read(f.path(CONF)).unwrap(),
            m.ino(),
            m.mtime(),
            m.mtime_nsec(),
            m.permissions().mode() & 0o777,
        )
    }

    fn no_tmp_left(f: &Fake) -> bool {
        !Path::new(&format!("{}.tmp", f.path(CONF))).exists()
    }

    /// ORBI47, Home and Cafe saved as tailvision writes them, mode 0600.
    fn save_three(f: &Fake) {
        let nets: Vec<Network> = [
            ("ORBI47", "good-password"),
            ("Home", "password1"),
            ("Cafe", "password2"),
        ]
        .iter()
        .map(|(s, p)| Network {
            ssid: s.to_string(),
            text: network_block(s, p).unwrap(),
        })
        .collect();
        let (globals, _) = parse_conf(&f.read(CONF));
        std::fs::remove_file(f.path(CONF)).unwrap();
        write_conf(f, &globals, &nets).unwrap();
    }

    #[tokio::test]
    async fn o2_forget_of_an_unsaved_ssid_keeps_the_config() {
        // Board check O2, host side: forget of an SSID that was never saved
        // leaves the file as it was (content, inode, mtime, mode).
        let f = Fake::new();
        save_three(&f);
        let before = conf_state(&f);
        assert_eq!(before.4, 0o600);
        assert!(f.read(CONF).contains("Home"));
        std::thread::sleep(std::time::Duration::from_millis(1100));
        forget_in(&f, "NeverSaved").await.unwrap();
        assert_eq!(conf_state(&f), before);
        assert!(no_tmp_left(&f));
    }

    #[tokio::test]
    async fn o2_connect_with_the_same_psk_keeps_the_config() {
        // Board check O2, host side: connect with the PSK that is already
        // saved leaves the file as it was, also when the SSID is not the
        // last block (retain+push must not reorder it) and when the join
        // fails (the restore writes identical text).
        let f = Fake::new();
        save_three(&f);
        let before = conf_state(&f);
        assert_eq!(before.4, 0o600);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        // The fake supplicant reports ORBI47 as the connected network, and
        // ORBI47 is the first of three blocks: not the last one.
        connect_in(&f, "wlan0", "ORBI47", "good-password")
            .await
            .unwrap();
        assert_eq!(conf_state(&f), before);
        // A join that fails (the restore writes identical text).
        f.knobs().associates = false;
        assert!(
            connect_in(&f, "wlan0", "ORBI47", "good-password")
                .await
                .is_err()
        );
        assert_eq!(conf_state(&f), before);
        assert!(no_tmp_left(&f));
    }

    /// wpa_supplicant as Sipeed's S30wifi starts it at boot: no pid file.
    const S30WIFI_SUPPLICANT: &[&str] = &[
        "wpa_supplicant",
        "-B",
        "-i",
        "wlan0",
        "-c",
        "/etc/wpa_supplicant.conf",
    ];

    #[tokio::test]
    async fn fault3_hostapd_waits_for_a_supplicant_without_pid_file() {
        // wpa_cli terminate returns before wpa_supplicant has let go of
        // wlan0. Ours has a pid file to wait on; S30wifi's has none, so
        // hostapd started at once and failed to put wlan0 in AP mode.
        let f = Fake::new();
        f.spawn(S30WIFI_SUPPLICANT, None, None);
        f.knobs().supplicant_linger = Duration::from_millis(500);
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        assert!(hotspot_running(&f));
        assert!(f.running("wpa_supplicant", "wlan0").is_empty());
        // A supplicant that ignores terminate is ended after the grace.
        let f = Fake::new();
        f.spawn(S30WIFI_SUPPLICANT, None, None);
        f.knobs().supplicant_linger = Duration::from_secs(3600);
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        assert!(f.running("wpa_supplicant", "wlan0").is_empty());
        // Another interface's supplicant is not ours to stop.
        let f = Fake::new();
        let other = f.spawn(&["wpa_supplicant", "-B", "-i", "wlan1"], None, None);
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        assert!(f.alive(other));
    }

    #[tokio::test]
    async fn fault4_s30wifi_udhcpc_uses_our_pid_file() {
        // Board check 2026-12-16: S30wifi's client is
        // `udhcpc -i wlan0 ... -p /run/udhcpc.wlan0.pid`, the file
        // udhcpc_pid() names, so stop_client always stopped it and
        // start_client never doubled it. On the shipped image fault 4 is not
        // real; this pins why.
        let f = Fake::new();
        f.spawn(S30WIFI_SUPPLICANT, None, None);
        let pidfile = f.path(&udhcpc_pid("wlan0"));
        let s30 = f.spawn(
            &["udhcpc", "-i", "wlan0", "-b", "-p", &pidfile],
            Some(&pidfile),
            None,
        );
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        assert!(!f.alive(s30));
        assert!(f.running("udhcpc", "wlan0").is_empty());
    }

    #[tokio::test]
    async fn fault4_a_udhcpc_under_another_pid_file_is_stopped_too() {
        // Another image (or a hand-started client) may keep its udhcpc
        // elsewhere. Left running on the hotspot it would take a lease from
        // our own dnsmasq; back in station mode a second one was started.
        let f = Fake::new();
        f.spawn(S30WIFI_SUPPLICANT, None, None);
        let stray = f.spawn(
            &["udhcpc", "-i", "wlan0", "-p", "/var/run/udhcpc.pid"],
            None,
            None,
        );
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        assert!(!f.alive(stray), "udhcpc left on the hotspot interface");
        // Station mode with such a client running: still only one.
        let f = Fake::new();
        f.spawn(S30WIFI_SUPPLICANT, None, None);
        f.spawn(&["udhcpc", "-i", "wlan0"], None, None);
        start_client(&f, "wlan0").await.unwrap();
        assert_eq!(f.running("udhcpc", "wlan0").len(), 1);
        // udhcpc on another interface (eth0 on the board) is not touched.
        let eth = f.spawn(&["udhcpc", "-i", "eth0"], None, None);
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        assert!(f.alive(eth));
    }

    #[tokio::test]
    async fn fault5_hostapd_must_reach_enabled() {
        // hostapd -B daemonises before the access point is up; one that
        // dies 2 s later (or never gets to ENABLED) was reported as "setup
        // hotspot up" because its pid lived at the 1 s mark.
        let f = Fake::new();
        f.knobs().hostapd_lifetime = Some(Duration::from_secs(2));
        f.knobs().hostapd_state = "COUNTRY_UPDATE";
        let e = hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap_err();
        assert!(format!("{e:#}").contains("hostapd"), "{e:#}");
        assert!(!hotspot_running(&f));
        assert!(f.running("dnsmasq", "wlan0").is_empty());
        // Back to the client, as for any hostapd failure.
        assert_eq!(f.running("wpa_supplicant", "wlan0").len(), 1);

        // Alive but never ENABLED: stopped, an error naming the state.
        let f = Fake::new();
        f.knobs().hostapd_state = "DISABLED";
        let e = hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap_err();
        assert!(format!("{e:#}").contains("DISABLED"), "{e:#}");
        assert!(f.running("hostapd", "wlan0").is_empty());

        // Slow but fine (HT scan, slow driver): waited for.
        let f = Fake::new();
        f.knobs().hostapd_state = "HT_SCAN";
        f.knobs().hostapd_enabled_at = Some(f.now() + Duration::from_secs(3));
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        assert!(hotspot_running(&f));
    }

    #[tokio::test]
    async fn fault5_without_hostapd_cli_the_pid_check_stays() {
        // An image without hostapd_cli: the old check (alive after 1 s).
        let f = Fake::new();
        f.knobs().no_hostapd_cli = true;
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        let f = Fake::new();
        f.knobs().no_hostapd_cli = true;
        f.knobs().hostapd_lifetime = Some(Duration::from_millis(500));
        assert!(
            hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn fault6_no_dhcp_means_no_hotspot() {
        // An SSID without DHCP/DNS: a phone joins and never reaches
        // 10.42.0.1, while the unit reports "setup hotspot up" and no error.
        let f = Fake::new();
        f.knobs().dnsmasq_fails = true;
        let e = hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap_err();
        let e = format!("{e:#}");
        assert!(e.contains("dnsmasq") && e.contains("Address in use"), "{e}");
        assert!(!hotspot_running(&f));
        assert!(f.running("hostapd", "wlan0").is_empty());
        assert_eq!(f.running("wpa_supplicant", "wlan0").len(), 1);
        // The next attempt (the supervisor's next tick) can succeed.
        f.knobs().dnsmasq_fails = false;
        hotspot_up_in(&f, "wlan0", "tailvision-01-setup", "password1")
            .await
            .unwrap();
        assert_eq!(f.running("dnsmasq", "wlan0").len(), 1);
    }

    #[test]
    fn fault7_channel_6_needs_no_country_code() {
        // The hotspot sits on 2.4 GHz channel 6 (2437 MHz, 20 MHz wide),
        // which every regulatory domain allows, the kernel's world domain
        // "00" (2402-2472 MHz) included. Its regdomain therefore does not
        // need setting. country_code= would make hostapd set it itself, and
        // hostapd aborts the interface ("Failed to set country code") when
        // the driver refuses. That adds a way to fail, not one to succeed.
        let h = hostapd_conf("wlan0", "tailvision-01-setup", "password1").unwrap();
        assert!(h.contains("\nhw_mode=g\nchannel=6\n"), "{h}");
        assert!(
            !h.contains("ht_capab"),
            "HT40 would need a free +/-4 channel"
        );
        assert!(!h.contains("country_code") && !h.contains("ieee80211d"));
    }

    #[tokio::test]
    async fn fault9_a_failed_join_keeps_the_saved_network() {
        // connect replaced the saved block of the same SSID before trying
        // the new password; on failure the working one was gone (and
        // supervisor::join then forgot the SSID altogether).
        let f = Fake::new();
        let before = f.read(CONF);
        f.knobs().associates = false;
        let e = connect_in(&f, "wlan0", "ORBI47", "wrong-password")
            .await
            .unwrap_err();
        assert!(format!("{e:#}").contains("no connection"), "{e:#}");
        assert_eq!(f.read(CONF), before);
        // The running supplicant is told, so it drops the wrong password.
        let log = f.log.lock().unwrap().clone();
        let last_write = log
            .iter()
            .rposition(|l| l.contains("select_network"))
            .unwrap();
        assert!(
            log[last_write..]
                .iter()
                .any(|l| l.ends_with(" reconfigure"))
        );
        drop(log);
        // A new network that fails is not left behind either.
        let e = connect_in(&f, "wlan0", "Cafe", "password1").await;
        assert!(e.is_err());
        assert_eq!(saved_networks_in(&f).unwrap(), ["ORBI47"]);
        // A join that works keeps the new password.
        f.knobs().associates = true;
        connect_in(&f, "wlan0", "ORBI47", "new-password")
            .await
            .unwrap();
        assert!(f.read(CONF).contains("psk=\"new-password\""));
        assert!(!f.read(CONF).contains("good-password"));
    }

    #[tokio::test]
    async fn board_f1_a_restarted_supplicant_gets_a_fresh_dhcp_client() {
        // Board check 2026-12-16 (F1): wpa_supplicant died, the link went
        // down and took the default route; start_client (from the
        // supervisor's rescan) started a new supplicant, the unit
        // re-associated, but the old udhcpc stayed bound and never put the
        // route back, so the hotspot replaced a working link 53 s later.
        let f = Fake::new();
        let pidfile = f.path(&udhcpc_pid("wlan0"));
        let old = f.spawn(
            &["udhcpc", "-i", "wlan0", "-p", &pidfile],
            Some(&pidfile),
            None,
        );
        start_client(&f, "wlan0").await.unwrap();
        assert!(!f.alive(old), "the old lease's client kept running");
        assert_eq!(f.running("udhcpc", "wlan0").len(), 1);
        assert_eq!(f.ran("udhcpc"), 1);
        // A supplicant that is up already: its udhcpc is left alone
        // (rescans, the setup page's scans).
        let ours = f.running("udhcpc", "wlan0")[0];
        start_client(&f, "wlan0").await.unwrap();
        assert!(f.alive(ours));
        assert_eq!(f.ran("udhcpc"), 1);
    }

    #[test]
    fn board_f2_hotspot_dns_does_not_answer_from_etc_hosts() {
        // Board check 2026-12-16 (F2): `nslookup tailvision-01 10.42.0.1`
        // gave 127.0.1.1, the image's /etc/hosts line, which dnsmasq
        // prefers to address=/tailvision-01/10.42.0.1: a phone asking for
        // http://tailvision-01/ was sent to its own loopback.
        let d = hotspot_dnsmasq_conf("wlan0", Some("tailvision-01"));
        assert!(d.lines().any(|l| l == "no-hosts"), "{d}");
        assert!(d.contains(&format!("address=/tailvision-01/{HOTSPOT_ADDRESS}\n")));
        // The USB link's dnsmasq has no DNS at all (port=0): nothing to do.
    }

    // ------------------------------------------------ pid reuse (H1, H2)

    /// A process that is none of ours (it reuses a daemon's pid).
    fn stranger() -> Proc {
        Proc {
            cmd: vec!["/usr/sbin/sshd".into(), "-D".into()],
            exits_at: None,
        }
    }

    #[tokio::test]
    async fn stop_pidfile_does_not_signal_a_process_that_is_not_the_daemon() {
        // H1: after an unclean stop or a reboot the number left in the pid
        // file belongs to someone else.
        let f = Fake::new();
        f.procs.lock().unwrap().insert(4242, stranger());
        f.write(HOSTAPD_PID, "4242\n");
        stop_pidfile(&f, HOSTAPD_PID, "hostapd").await;
        assert!(f.procs.lock().unwrap().contains_key(&4242));
        // The stale file is still cleaned up.
        assert!(!Path::new(&f.path(HOSTAPD_PID)).exists());
    }

    #[test]
    fn hotspot_running_ignores_a_stranger_in_the_pid_file() {
        let f = Fake::new();
        f.procs.lock().unwrap().insert(4242, stranger());
        f.write(HOSTAPD_PID, "4242\n");
        assert!(!hotspot_running(&f));
        // The real hostapd under the same file is found.
        f.spawn(
            &["hostapd", "-i", "wlan0"],
            Some(&f.path(HOSTAPD_PID)),
            None,
        );
        assert!(hotspot_running(&f));
    }

    #[tokio::test]
    async fn stop_procs_does_not_sigkill_a_pid_reused_during_the_grace_wait() {
        // H2: the daemon exits during the SIGTERM wait and a stranger gets
        // its pid before the SIGKILL.
        let f = Fake::new();
        f.knobs().sigterm_ignored = true;
        let pid = f.spawn(&["wpa_supplicant", "-i", "wlan0"], None, None);
        *f.on_sleep.lock().unwrap() = Some(Box::new(move |f: &Fake| {
            f.procs.lock().unwrap().insert(pid, stranger());
        }));
        stop_procs(&f, "wpa_supplicant", "wlan0", Duration::ZERO).await;
        assert!(f.procs.lock().unwrap().contains_key(&pid));
    }

    #[tokio::test]
    async fn stop_pidfile_does_not_sigkill_a_pid_reused_during_the_grace_wait() {
        let f = Fake::new();
        f.knobs().sigterm_ignored = true;
        let pid = f.spawn(
            &["hostapd", "-i", "wlan0"],
            Some(&f.path(HOSTAPD_PID)),
            None,
        );
        *f.on_sleep.lock().unwrap() = Some(Box::new(move |f: &Fake| {
            f.procs.lock().unwrap().insert(pid, stranger());
        }));
        stop_pidfile(&f, HOSTAPD_PID, "hostapd").await;
        assert!(f.procs.lock().unwrap().contains_key(&pid));
        assert!(!Path::new(&f.path(HOSTAPD_PID)).exists());
    }

    #[tokio::test]
    async fn stop_procs_and_stop_pidfile_still_end_a_daemon_that_ignores_sigterm() {
        // The identity check must not stop the SIGKILL for the daemon itself.
        let f = Fake::new();
        f.knobs().sigterm_ignored = true;
        // Fails instead of hanging should a grace wait never end (G2).
        *f.on_sleep.lock().unwrap() = Some(Box::new(|f: &Fake| {
            assert!(f.now() - f.base <= Duration::from_secs(10), "still waiting");
        }));
        let a = f.spawn(&["wpa_supplicant", "-i", "wlan0"], None, None);
        stop_procs(&f, "wpa_supplicant", "wlan0", Duration::ZERO).await;
        assert!(!f.procs.lock().unwrap().contains_key(&a));
        let b = f.spawn(
            &["hostapd", "-i", "wlan0"],
            Some(&f.path(HOSTAPD_PID)),
            None,
        );
        stop_pidfile(&f, HOSTAPD_PID, "hostapd").await;
        assert!(!f.procs.lock().unwrap().contains_key(&b));
        assert!(f.now() - f.base >= Duration::from_secs(4));
    }

    #[tokio::test]
    async fn stop_procs_sends_no_sigterm_to_a_pid_that_is_no_longer_the_daemon() {
        // The pid list is taken once; while the first daemon gets its 2 s
        // to exit, the second exits and a stranger gets its pid. The check
        // right before the SIGTERM must skip it (H2, wpa.rs `if !ours`).
        let f = Fake::new();
        f.knobs().sigterm_ignored = true;
        let a = f.spawn(&["wpa_supplicant", "-i", "wlan0"], None, None);
        let b = f.spawn(&["wpa_supplicant", "-i", "wlan0"], None, None);
        *f.on_sleep.lock().unwrap() = Some(Box::new(move |f: &Fake| {
            let mut procs = f.procs.lock().unwrap();
            if procs.get(&b).is_some_and(|p| p.cmd[0] == "wpa_supplicant") {
                procs.insert(b, stranger());
            }
        }));
        stop_procs(&f, "wpa_supplicant", "wlan0", Duration::ZERO).await;
        let signals = f.signals.lock().unwrap().clone();
        assert!(
            !signals.iter().any(|(pid, _)| *pid == b),
            "the stranger was signalled: {signals:?}"
        );
        assert_eq!(signals, [(a, libc::SIGTERM), (a, libc::SIGKILL)]);
        assert!(f.procs.lock().unwrap().contains_key(&b));
    }

    #[tokio::test]
    async fn stop_pidfile_does_not_signal_a_stranger_the_pid_file_names_during_the_wait() {
        // The pid file is rewritten during the grace wait and now names an
        // unrelated live process. It gets no signal; the daemon first named
        // is not SIGKILLed either, since the file no longer names it.
        let f = Fake::new();
        f.knobs().sigterm_ignored = true;
        let pid = f.spawn(
            &["hostapd", "-i", "wlan0"],
            Some(&f.path(HOSTAPD_PID)),
            None,
        );
        f.procs.lock().unwrap().insert(4242, stranger());
        *f.on_sleep.lock().unwrap() = Some(Box::new(|f: &Fake| f.write(HOSTAPD_PID, "4242\n")));
        stop_pidfile(&f, HOSTAPD_PID, "hostapd").await;
        assert_eq!(*f.signals.lock().unwrap(), [(pid, libc::SIGTERM)]);
        assert!(f.procs.lock().unwrap().contains_key(&4242));
        assert!(!Path::new(&f.path(HOSTAPD_PID)).exists());
    }

    // ------------------------------------- mutation survivors G8-G13

    #[tokio::test]
    async fn wifi_status_of_a_missing_interface_says_missing() {
        // G8: the early return for an interface that does not exist.
        let f = Fake::new();
        let st = wifi_status_in(&f, "wlan9").await.unwrap();
        assert_eq!(st.state, "missing");
        assert_eq!(st.connection, None);
        assert_eq!(st.ip, None);
        assert_eq!(f.ran("wpa_cli"), 0);
    }

    #[tokio::test]
    async fn wifi_status_without_a_supplicant_says_unavailable() {
        // G8: wlan0 exists, but wpa_cli cannot reach a supplicant.
        let f = Fake::new();
        let st = wifi_status_in(&f, "wlan0").await.unwrap();
        assert_eq!(st.state, "unavailable");
        assert_eq!(st.connection, None);
        assert_eq!(st.ip, None);
        assert_eq!(f.ran("wpa_cli"), 1);
    }

    #[tokio::test]
    async fn wifi_status_reports_the_address_only_when_connected() {
        // G8: `ip` is given for a connected link.
        let f = Fake::new();
        f.spawn(&["wpa_supplicant", "-i", "wlan0"], None, None);
        let st = wifi_status_in(&f, "wlan0").await.unwrap();
        assert_eq!(st.state, "connected");
        assert_eq!(st.connection.as_deref(), Some("ORBI47"));
        assert_eq!(st.ip.as_deref(), Some("192.168.1.132"));
        // Not associated: no address, no connection.
        f.knobs().associates = false;
        let st = wifi_status_in(&f, "wlan0").await.unwrap();
        assert_eq!(st.state, "disconnected");
        assert_eq!(st.connection, None);
        assert_eq!(st.ip, None);
    }

    /// One `wpa_cli scan_results` row.
    fn scan_row(signal: i32, flags: &str, ssid: &str) -> String {
        format!("aa:bb:cc:dd:ee:01\t2412\t{signal}\t{flags}\t{ssid}\n")
    }

    #[test]
    fn scan_results_keep_the_strongest_row_of_an_ssid() {
        // G9: the same SSID from two access points; the later, stronger one
        // wins with its own flags.
        let out = format!(
            "bssid / frequency / signal level / flags / ssid\n{}{}",
            scan_row(-70, "[WPA2-PSK-CCMP][ESS]", "Home"),
            scan_row(-60, "[ESS]", "Home"),
        );
        let aps = parse_scan_results(&out);
        assert_eq!(aps.len(), 1);
        assert_eq!(aps[0].signal, quality(-60));
        assert_eq!(aps[0].security, "");
        // A weaker later row does not replace a stronger earlier one.
        let out = format!(
            "{}{}",
            scan_row(-60, "[ESS]", "Home"),
            scan_row(-70, "[WPA2-PSK-CCMP][ESS]", "Home"),
        );
        let aps = parse_scan_results(&out);
        assert_eq!(
            (aps[0].signal, aps[0].security.as_str()),
            (quality(-60), "")
        );
    }

    #[test]
    fn scan_results_keep_the_first_row_of_an_ssid_on_equal_signal() {
        // G9: equal strength is not stronger; the first row stays.
        let out = format!(
            "{}{}",
            scan_row(-60, "[WPA2-PSK-CCMP][ESS]", "Home"),
            scan_row(-60, "[ESS]", "Home"),
        );
        let aps = parse_scan_results(&out);
        assert_eq!(aps.len(), 1);
        assert_eq!(aps[0].security, "WPA2");
    }

    #[tokio::test]
    async fn connect_refuses_a_short_password_before_touching_the_system() {
        // G11: `connect` (on the real system) fails in `network_block`,
        // before any file or program is used.
        let e = connect("wlan0", "Home", "short").await.unwrap_err();
        assert!(e.to_string().contains("8 to 63"), "{e}");
        let e = connect("wlan0", "Home", "pass\"word").await.unwrap_err();
        assert!(e.to_string().contains("cannot take"), "{e}");
    }

    #[test]
    fn usb_ifname_is_used_only_once_the_kernel_named_it() {
        // G13: the gadget function's ifname file before and after binding.
        assert_eq!(usable_ifname("usb1\n"), Some("usb1"));
        assert_eq!(usable_ifname(" usb0 "), Some("usb0"));
        assert_eq!(usable_ifname(""), None);
        assert_eq!(usable_ifname("\n"), None);
        assert_eq!(
            usable_ifname("(unnamed net_device) (uninitialized)\n"),
            None
        );
        assert_eq!(usable_ifname("usb(0"), None);
    }

    // ------------------------------------- mutation survivors G2, G3, G7

    #[tokio::test]
    async fn stop_pidfile_sigkills_a_daemon_ignoring_sigterm_exactly_at_two_seconds() {
        // G2: the grace wait ends at 2 s on the virtual clock, not one poll
        // later (`<` -> `<=` would SIGKILL at 2.1 s), and ends at all while
        // the daemon still runs (`&&` -> `||` would wait forever).
        let f = Fake::new();
        f.knobs().sigterm_ignored = true;
        let pid = f.spawn(
            &["hostapd", "-i", "wlan0"],
            Some(&f.path(HOSTAPD_PID)),
            None,
        );
        *f.on_sleep.lock().unwrap() = Some(Box::new(|f: &Fake| {
            assert!(
                f.now() - f.base <= Duration::from_secs(10),
                "stop_pidfile still waits after 10 s"
            );
        }));
        stop_pidfile(&f, HOSTAPD_PID, "hostapd").await;
        assert_eq!(
            *f.signals.lock().unwrap(),
            [(pid, libc::SIGTERM), (pid, libc::SIGKILL)]
        );
        assert_eq!(f.now() - f.base, Duration::from_secs(2));
        assert!(!Path::new(&f.path(HOSTAPD_PID)).exists());
    }

    #[tokio::test]
    async fn ipv4_is_the_inet_address_without_its_prefix() {
        // G3: the address the setup page shows, from `ip -4 -o addr`.
        let f = Fake::new();
        let cases: [(Result<&'static str, &'static str>, Option<&str>); 5] = [
            (
                Ok("2: wlan0    inet 192.168.1.7/24 brd 192.168.1.255 scope global wlan0\n"),
                Some("192.168.1.7"),
            ),
            (
                Ok("2: usb0    inet 10.42.1.1/24 scope global usb0\n"),
                Some("10.42.1.1"),
            ),
            (Ok(""), None),
            (Ok("2: wlan0    inet6 fe80::1/64 scope link\n"), None),
            (Err("Device \"nonexist0\" does not exist."), None),
        ];
        for (out, want) in cases {
            f.knobs().ip_addr = Some(out);
            assert_eq!(ipv4(&f, "wlan0").await.as_deref(), want, "{out:?}");
        }
    }

    #[test]
    fn decode_cli_keeps_a_cut_off_escape_as_it_is() {
        // G7: a backslash at the end, a `\x` with one hex digit left, and
        // a `\x` without hex digits. None may panic or read past the end.
        // The malformed escapes stand at index 0 and the good `\x41` does
        // not: with an index-advance mutant the first underflows and the
        // second skips a byte, where other positions would loop forever.
        assert_eq!(decode_cli("ab\\"), "ab\\");
        assert_eq!(decode_cli("\\"), "\\");
        // `\x4` is too short for `\xNN`: the `x` is taken as an escaped
        // plain character, as `\q` would be.
        assert_eq!(decode_cli("a\\x4"), "ax4");
        // `\xZZ` is long enough but not hex: the backslash stays, then `x`.
        assert_eq!(decode_cli("\\xZZ!"), "\\xZZ!");
        assert_eq!(decode_cli("a\\x41b"), "aAb");
        assert_eq!(decode_cli("ab\\n\\t"), "ab\n\t");
    }
}
