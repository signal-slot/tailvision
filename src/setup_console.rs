//! Setup over the USB cable: the gadget's serial port (CDC ACM,
//! `/dev/ttyGS0`) carries a small setup console. Plugged into a PC, the
//! unit is set up from the setup web page (Chrome or Edge, WebSerial) or
//! from any terminal program:
//!
//! - the unit's name;
//! - Wi-Fi: scan, pick a network, enter its password;
//! - Tailscale: the login link, opened on the PC, which is on the Internet
//!   the whole time;
//! - at the end, the `claude mcp add` command for the unit.
//!
//! Whoever is on the cable is next to the unit, as on the setup hotspot, so
//! the console asks for no password. It offers these settings only, never a
//! shell. Nothing is printed until something is typed, so a device under
//! test that opens the port sees a quiet line.
//!
//! Two ways to talk to it, on the same port:
//! - a person: Enter starts the guided setup; `status`, `wifi`, `name`,
//!   `login` and `help` run one step;
//! - a program (the setup page): one JSON object per line, starting with
//!   `{`, answered by one JSON object per line (see [`handle_json`]).

use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::{App, PRODUCT_NAME, netmgr, supervisor, tailscale};

/// The gadget's serial port on the unit.
pub const TTY: &str = "/dev/ttyGS0";

/// Longest line accepted; longer input is cut there.
const MAX_LINE: usize = 1024;

/// Serves the setup console on [`TTY`] for good: waits for the port, serves
/// it, and opens it again after an error.
pub async fn run(app: App) {
    serve_path(app, TTY).await
}

/// Serves the setup console on the tty at `path` for good, as [`run`] does
/// with [`TTY`]: waits for the path, opens it raw, serves it, and opens it
/// again after an error.
///
/// This is the seam that lets a host without a USB gadget talk to the
/// console: over a pty in the unit tests, or over a pty bridged to a
/// browser. Make a pty pair (for example
/// `socat -d -d pty,raw,echo=0 pty,raw,echo=0`, or Python's `pty.openpty()`
/// kept open), then serve one end with
///
/// ```text
/// PATH=<fakes>:$PATH TV_SETUP_TTY=/dev/pts/N cargo test \
///     setup_console::tests::serve_on_external_pty -- --ignored --nocapture
/// ```
///
/// and talk to the other end. `<fakes>` is a directory with fake `wpa_cli`
/// and `wpa_supplicant` (the test module's `write_fakes` makes one). A fake
/// `tailscale` there is not run: under `cfg(test)` the crate never runs a
/// `tailscale` from `PATH` (see `tailscale::cli`), so Tailscale reads as
/// `unavailable`. The test serves until it is killed.
pub async fn serve_path(app: App, path: &str) {
    let mut announced = false;
    loop {
        if !std::path::Path::new(path).exists() {
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        }
        match Port::open(path) {
            Ok(port) => {
                if !announced {
                    tracing::info!(tty = path, "USB setup console ready");
                    announced = true;
                }
                serve(&app, port).await;
            }
            Err(e) => tracing::debug!(error = %format!("{e:#}"), "USB setup console: open"),
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

// ---------------------------------------------------------------- the port

/// The serial port, raw (no echo, no line editing by the kernel): the
/// console echoes what a person types itself, and a program's JSON lines
/// are not echoed. A thread reads and another writes, so a host that stops
/// reading can never block the runtime.
struct Port {
    rx: mpsc::Receiver<u8>,
    tx: mpsc::UnboundedSender<Vec<u8>>,
    /// The byte after a CR: an LF there ends no second line.
    after_cr: bool,
}

/// What [`Port::read_line`] got.
#[derive(Debug, PartialEq, Eq)]
enum Input {
    /// A line from a program: it started with `{`. Not echoed.
    Json(String),
    /// A line a person typed (echoed as typed).
    Text(String),
    /// Ctrl-C.
    Interrupt,
}

fn set_raw(fd: i32) -> std::io::Result<()> {
    // SAFETY: plain termios calls on an open descriptor, with a zeroed
    // struct that tcgetattr fills in before it is used.
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut t) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        libc::cfmakeraw(&mut t);
        if libc::tcsetattr(fd, libc::TCSANOW, &t) != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

impl Port {
    fn open(path: &str) -> anyhow::Result<Port> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(path)?;
        set_raw(file.as_raw_fd())?;
        let mut reader = file.try_clone()?;
        let mut writer = file;
        let (in_tx, rx) = mpsc::channel::<u8>(4096);
        let (tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name("setup-console-rd".into())
            .spawn(move || {
                let mut buf = [0u8; 256];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => {
                            for &b in &buf[..n] {
                                if in_tx.blocking_send(b).is_err() {
                                    return;
                                }
                            }
                        }
                    }
                }
            })?;
        std::thread::Builder::new()
            .name("setup-console-wr".into())
            .spawn(move || {
                while let Some(bytes) = out_rx.blocking_recv() {
                    if writer.write_all(&bytes).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Port {
            rx,
            tx,
            after_cr: false,
        })
    }

    fn write(&self, s: &str) {
        // A person's terminal wants CR LF; a program reads lines either way.
        let _ = self.tx.send(s.replace('\n', "\r\n").into_bytes());
    }

    /// Reads one line. A line that starts with `{` is a program's and is not
    /// echoed; anything else is echoed (as `*` when `mask`), with Backspace
    /// handled. `None` when the port closed.
    async fn read_line(&mut self, mask: bool) -> Option<Input> {
        let mut line: Vec<u8> = Vec::new();
        let mut json = false;
        loop {
            let b = self.rx.recv().await?;
            let after_cr = std::mem::replace(&mut self.after_cr, b == b'\r');
            match b {
                b'\n' if after_cr && line.is_empty() => {}
                b'\r' | b'\n' => {
                    if !json {
                        self.write("\n");
                    }
                    let s = String::from_utf8_lossy(&line).into_owned();
                    return Some(if json { Input::Json(s) } else { Input::Text(s) });
                }
                0x03 if !json => {
                    self.write("^C\n");
                    return Some(Input::Interrupt);
                }
                0x7f | 0x08 if !json => {
                    if line.pop().is_some() {
                        // Drop the rest of a UTF-8 character too.
                        while line.last().is_some_and(|c| c & 0xC0 == 0x80) {
                            line.pop();
                        }
                        self.write("\x08 \x08");
                    }
                }
                b'{' if line.is_empty() => {
                    json = true;
                    line.push(b);
                }
                _ if b < 0x20 && b != b'\t' => {}
                _ if line.len() >= MAX_LINE => {}
                _ => {
                    line.push(b);
                    if !json {
                        if !mask {
                            let _ = self.tx.send(vec![b]);
                        } else if (b & 0xC0) != 0x80 {
                            // one star per character, not per UTF-8 byte
                            self.write("*");
                        }
                    }
                }
            }
        }
    }

    /// Asks for one line of a person's input. JSON lines that arrive
    /// meanwhile (the setup page) are answered and the prompt repeated.
    /// `None` on Ctrl-C or when the port closed.
    async fn ask(&mut self, app: &App, prompt: &str, mask: bool) -> Option<String> {
        loop {
            self.write(prompt);
            match self.read_line(mask).await? {
                Input::Text(t) => return Some(t),
                Input::Json(j) => {
                    let r = handle_json(app, &j).await;
                    self.write(&format!("{r}\n"));
                }
                Input::Interrupt => return None,
            }
        }
    }
}

async fn serve(app: &App, mut port: Port) {
    while let Some(input) = port.read_line(false).await {
        match input {
            Input::Json(j) => {
                let r = handle_json(app, &j).await;
                port.write(&format!("{r}\n"));
            }
            Input::Interrupt => {}
            Input::Text(t) => match t.trim() {
                "" | "setup" => guided(app, &mut port).await,
                "status" => {
                    let st = state(app).await;
                    port.write(&status_text(&st));
                }
                "wifi" => {
                    step_wifi(app, &mut port).await;
                }
                "name" => {
                    step_name(app, &mut port).await;
                }
                "login" => {
                    step_login(app, &mut port).await;
                }
                "help" | "?" => port.write(HELP),
                other => port.write(&format!(
                    "unknown command {:?}; type help, or press Enter to set up\n",
                    other.chars().take(40).collect::<String>()
                )),
            },
        }
    }
}

const HELP: &str = "\
Commands:
  (Enter)  guided setup: name, Wi-Fi, Tailscale
  status   what the unit is connected to
  wifi     join a Wi-Fi network
  name     rename the unit
  login    add the unit to your tailnet
  help     this list
Ctrl-C stops a step.
";

// ------------------------------------------------------------ the state

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
struct State {
    product: &'static str,
    version: &'static str,
    hostname: String,
    wifi: WifiState,
    tailscale: TailscaleState,
    login: LoginState,
    /// `claude mcp add ...` for the unit, once it is on the tailnet.
    mcp_add: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
struct WifiState {
    /// `connected`, `disconnected`, `connecting`, ...
    state: String,
    ssid: Option<String>,
    ip: Option<String>,
    /// The setup hotspot is up instead of a network.
    hotspot: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
struct TailscaleState {
    /// `Running`, `NeedsLogin`, `Stopped`, `NoState`, `unavailable`.
    state: String,
    running: bool,
    dns_name: Option<String>,
    ip: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
struct LoginState {
    /// The link to approve the unit, while a login waits for it.
    url: Option<String>,
    waiting: bool,
    error: Option<String>,
}

async fn state(app: &App) -> State {
    let (hostname, wifi, ts, login) = tokio::join!(
        netmgr::hostname(),
        netmgr::wifi_status(&app.cli.wifi_iface),
        tailscale::status(),
        app.login.view(),
    );
    let hostname = hostname.unwrap_or_default();
    let wifi = wifi.unwrap_or_default();
    let hotspot = wifi.is_hotspot();
    let dns_name = ts
        .dns_name
        .as_deref()
        .map(|d| d.strip_suffix('.').unwrap_or(d).to_string())
        .filter(|d| !d.is_empty());
    let running = ts.is_running();
    State {
        product: PRODUCT_NAME,
        version: env!("CARGO_PKG_VERSION"),
        mcp_add: dns_name
            .as_deref()
            .filter(|_| running)
            .map(|d| mcp_add_command(&hostname, d)),
        hostname,
        wifi: WifiState {
            state: wifi.state,
            ssid: wifi.connection.filter(|_| !hotspot),
            ip: wifi.ip.filter(|_| !hotspot),
            hotspot,
        },
        tailscale: TailscaleState {
            state: ts.backend_state.clone(),
            running,
            dns_name,
            ip: ts.ips.iter().find(|i| !i.contains(':')).cloned(),
        },
        login: LoginState {
            url: if running {
                None
            } else {
                login.auth_url.or(ts.auth_url)
            },
            waiting: login.running && !running,
            error: login.last_error.filter(|e| !e.is_empty()),
        },
    }
}

/// The command that adds the unit to Claude Code. The server's name is the
/// unit's host name (MCP server names take letters, digits, `-` and `_`).
fn mcp_add_command(hostname: &str, dns_name: &str) -> String {
    let name: String = hostname
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let name = if name.is_empty() {
        PRODUCT_NAME.to_string()
    } else {
        name
    };
    format!("claude mcp add --transport http {name} http://{dns_name}/mcp")
}

fn status_text(st: &State) -> String {
    let mut s = format!("{} {} ({})\n", st.product, st.hostname, st.version);
    s += &match (&st.wifi.ssid, st.wifi.state.as_str()) {
        _ if st.wifi.hotspot => "Wi-Fi:     not connected (setup hotspot up)\n".to_string(),
        (Some(ssid), "connected") => format!(
            "Wi-Fi:     {ssid}{}\n",
            st.wifi
                .ip
                .as_deref()
                .map(|ip| format!(" ({ip})"))
                .unwrap_or_default()
        ),
        _ => "Wi-Fi:     not connected\n".to_string(),
    };
    s += &if st.tailscale.running {
        format!(
            "Tailscale: on your tailnet as {}\n",
            st.tailscale.dns_name.as_deref().unwrap_or("?")
        )
    } else if let Some(url) = &st.login.url {
        format!("Tailscale: waiting for approval: {url}\n")
    } else {
        "Tailscale: not on a tailnet yet\n".to_string()
    };
    if let Some(cmd) = &st.mcp_add {
        s += &format!("Claude:    {cmd}\n");
    }
    s
}

// ---------------------------------------------------------- the commands

/// A program's request, one JSON object per line. `id` (any JSON value) is
/// copied into the answer.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    /// `{"cmd":"status"}`: the unit's [`State`].
    Status {
        #[serde(default)]
        id: Value,
    },
    /// `{"cmd":"scan"}`: Wi-Fi networks in range, strongest first.
    Scan {
        #[serde(default)]
        id: Value,
    },
    /// `{"cmd":"wifi","ssid":"...","psk":"..."}`: join a network (the unit
    /// stays on it). Answers with `internet` and the new state.
    Wifi {
        #[serde(default)]
        id: Value,
        ssid: String,
        #[serde(default)]
        psk: String,
    },
    /// `{"cmd":"hostname","name":"..."}`: rename the unit.
    Hostname {
        #[serde(default)]
        id: Value,
        name: String,
    },
    /// `{"cmd":"login"}`: start the Tailscale login; answers with its link.
    Login {
        #[serde(default)]
        id: Value,
    },
}

impl Command {
    fn id(&self) -> &Value {
        match self {
            Command::Status { id }
            | Command::Scan { id }
            | Command::Wifi { id, .. }
            | Command::Hostname { id, .. }
            | Command::Login { id } => id,
        }
    }
}

fn parse_command(line: &str) -> Result<Command, (Value, String)> {
    let v: Value =
        serde_json::from_str(line).map_err(|e| (Value::Null, format!("bad JSON: {e}")))?;
    let id = v.get("id").cloned().unwrap_or(Value::Null);
    serde_json::from_value(v).map_err(|e| (id, format!("bad command: {e}")))
}

fn answer(id: &Value, r: Result<Value, String>) -> String {
    let mut out = match r {
        Ok(Value::Object(m)) => Value::Object(m),
        Ok(other) => json!({ "result": other }),
        Err(e) => json!({ "ok": false, "error": e }),
    };
    if let Value::Object(m) = &mut out {
        m.entry("ok").or_insert(Value::Bool(true));
        if !id.is_null() {
            m.insert("id".into(), id.clone());
        }
    }
    out.to_string()
}

/// Answers one JSON request line with one JSON line (no newline).
async fn handle_json(app: &App, line: &str) -> String {
    let cmd = match parse_command(line) {
        Ok(c) => c,
        Err((id, e)) => return answer(&id, Err(e)),
    };
    let id = cmd.id().clone();
    let r = match cmd {
        Command::Status { .. } => Ok(json!({ "state": state(app).await })),
        Command::Scan { .. } => scan(app)
            .await
            .map(|n| json!({ "networks": n }))
            .map_err(|e| format!("{e:#}")),
        Command::Wifi { ssid, psk, .. } => match join(app, &ssid, &psk).await {
            Ok(internet) => Ok(json!({ "internet": internet, "state": state(app).await })),
            Err(e) => Err(e),
        },
        Command::Hostname { name, .. } => match rename(app, &name).await {
            Ok(()) => Ok(json!({ "state": state(app).await })),
            Err(e) => Err(e),
        },
        Command::Login { .. } => match login(app).await {
            Ok(url) => Ok(json!({ "url": url, "state": state(app).await })),
            Err(e) => Err(e),
        },
    };
    answer(&id, r)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
struct Network {
    ssid: String,
    signal: u8,
    secure: bool,
}

/// Networks in range: one entry per SSID (its strongest), hidden ones left
/// out, strongest first.
fn networks(aps: Vec<netmgr::AccessPoint>) -> Vec<Network> {
    let mut out: Vec<Network> = Vec::new();
    for ap in aps {
        if ap.ssid.is_empty() {
            continue;
        }
        let secure = !(ap.security.is_empty() || ap.security == "--");
        match out.iter_mut().find(|n| n.ssid == ap.ssid) {
            Some(n) if n.signal >= ap.signal => {}
            Some(n) => {
                n.signal = ap.signal;
                n.secure = secure;
            }
            None => out.push(Network {
                ssid: ap.ssid,
                signal: ap.signal,
                secure,
            }),
        }
    }
    out.sort_by(|a, b| b.signal.cmp(&a.signal).then_with(|| a.ssid.cmp(&b.ssid)));
    out
}

async fn scan(app: &App) -> anyhow::Result<Vec<Network>> {
    let aps = supervisor::rescan(app).await?;
    Ok(networks(aps))
}

/// Checks a Wi-Fi name and password before they reach the network manager.
fn check_wifi(ssid: &str, psk: &str) -> Result<(), String> {
    if ssid.is_empty() || ssid.len() > 32 {
        return Err("the network name must be 1 to 32 bytes".into());
    }
    if ssid.chars().any(char::is_control) || psk.chars().any(char::is_control) {
        return Err("the network name and password cannot contain control characters".into());
    }
    let hex64 = psk.len() == 64 && psk.chars().all(|c| c.is_ascii_hexdigit());
    if !psk.is_empty() && !hex64 && !(8..=63).contains(&psk.len()) {
        return Err("a Wi-Fi password is 8 to 63 characters".into());
    }
    Ok(())
}

async fn join(app: &App, ssid: &str, psk: &str) -> Result<bool, String> {
    check_wifi(ssid, psk)?;
    supervisor::join_from_console(app, ssid, psk)
        .await
        .map_err(|e| format!("could not join \"{ssid}\": {e:#}"))
}

/// Renames the unit (and its Tailscale node). A login waiting for approval
/// is stopped: it would register the node under the old name.
async fn rename(app: &App, name: &str) -> Result<(), String> {
    let name = name.trim();
    if !netmgr::valid_hostname(name) {
        return Err(
            "a name is 1 to 63 letters, digits and hyphens, not starting or ending with a hyphen"
                .into(),
        );
    }
    netmgr::set_hostname(name)
        .await
        .map_err(|e| format!("{e:#}"))?;
    if tailscale::status().await.is_running() {
        tailscale::set_hostname(name)
            .await
            .map_err(|e| format!("renamed, but Tailscale kept the old name: {e:#}"))?;
    } else if app.login.view().await.running {
        app.login.cancel().await;
    }
    Ok(())
}

/// Longest wait for the login link after [`tailscale::Login::start`] gave
/// up on it.
const LINK_WAIT: Duration = Duration::from_secs(60);

/// Whether to keep waiting for the login link: the login still runs and
/// [`LINK_WAIT`] has not passed.
fn link_may_come(running: bool, waited: Duration) -> bool {
    running && waited < LINK_WAIT
}

/// Starts the Tailscale login (or returns the link of the one waiting).
/// `None` when the unit is already on the tailnet.
async fn login(app: &App) -> Result<Option<String>, String> {
    if tailscale::status().await.is_running() {
        return Ok(None);
    }
    match app.login.start().await {
        Ok(Some(url)) => Ok(Some(url)),
        Ok(None) => {
            // `start` waits ten seconds. A unit that joined its network a
            // moment ago needs longer for its first contact with Tailscale
            // (30 to 45 s on a LicheeRV Nano on 2026-12-27): while the login
            // still runs, the link is on its way.
            let started = tokio::time::Instant::now();
            loop {
                let v = app.login.view().await;
                if let Some(url) = v.auth_url {
                    return Ok(Some(url));
                }
                if !link_may_come(v.running, started.elapsed()) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            if tailscale::status().await.is_running() {
                return Ok(None);
            }
            let v = app.login.view().await;
            Err(v.last_error.filter(|e| !e.is_empty()).unwrap_or_else(|| {
                "Tailscale gave no login link; is the unit on the Internet?".into()
            }))
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

// ------------------------------------------------------- the guided setup

async fn guided(app: &App, port: &mut Port) {
    let st = state(app).await;
    port.write(&format!("\n=== {} setup ===\n", st.product));
    port.write(&status_text(&st));
    // The name comes first: the unit joins the tailnet under it.
    if !st.tailscale.running && !step_name(app, port).await {
        return;
    }
    let online = st.wifi.ssid.is_some() && st.wifi.state == "connected";
    if online {
        let a = port
            .ask(app, "\nKeep this Wi-Fi network? [Y/n] ", false)
            .await;
        match a.as_deref().map(str::trim) {
            None => return,
            Some(a) if a.eq_ignore_ascii_case("n") || a.eq_ignore_ascii_case("no") => {
                if !step_wifi(app, port).await {
                    return;
                }
            }
            Some(_) => {}
        }
    } else if !step_wifi(app, port).await {
        return;
    }
    step_login(app, port).await;
}

/// Picks and joins a network. `false` when stopped or failed.
async fn step_wifi(app: &App, port: &mut Port) -> bool {
    loop {
        port.write("\nScanning for Wi-Fi networks...\n");
        let nets = match scan(app).await {
            Ok(n) => n,
            Err(e) => {
                port.write(&format!("scan failed: {e:#}\n"));
                Vec::new()
            }
        };
        for (i, n) in nets.iter().enumerate().take(20) {
            port.write(&format!(
                "  {:>2}) {}{}\n",
                i + 1,
                n.ssid,
                if n.secure { "" } else { "  (open)" }
            ));
        }
        let Some(pick) = port
            .ask(
                app,
                "Network number, or type a name (Enter to scan again): ",
                false,
            )
            .await
        else {
            return false;
        };
        let pick = pick.trim();
        if pick.is_empty() {
            continue;
        }
        let (ssid, secure) = match pick.parse::<usize>() {
            Ok(i) if i >= 1 && i <= nets.len().min(20) => {
                (nets[i - 1].ssid.clone(), nets[i - 1].secure)
            }
            _ => (pick.to_string(), true),
        };
        let psk = if secure {
            let Some(p) = port.ask(app, &format!("Password for {ssid}: "), true).await else {
                return false;
            };
            p
        } else {
            String::new()
        };
        port.write(&format!("Joining {ssid}...\n"));
        match join(app, &ssid, &psk).await {
            Ok(true) => {
                let st = state(app).await;
                port.write(&format!(
                    "Connected{}.\n",
                    st.wifi.ip.map(|ip| format!(" ({ip})")).unwrap_or_default()
                ));
                return true;
            }
            Ok(false) => {
                port.write(
                    "Connected, but this network does not reach the Internet, which Tailscale needs.\n",
                );
                return false;
            }
            Err(e) => port.write(&format!("{e}\nTry again.\n")),
        }
    }
}

/// Asks for the unit's name. `false` when stopped.
async fn step_name(app: &App, port: &mut Port) -> bool {
    loop {
        let cur = netmgr::hostname().await.unwrap_or_default();
        let Some(name) = port
            .ask(app, &format!("\nName of this unit [{cur}]: "), false)
            .await
        else {
            return false;
        };
        let name = name.trim();
        if name.is_empty() || name == cur {
            return true;
        }
        match rename(app, name).await {
            Ok(()) => {
                port.write(&format!("Renamed to {name}.\n"));
                return true;
            }
            Err(e) => port.write(&format!("{e}\n")),
        }
    }
}

/// Adds the unit to the tailnet: shows the link and waits for approval
/// (Ctrl-C stops waiting; the link keeps working).
async fn step_login(app: &App, port: &mut Port) {
    let url = match login(app).await {
        Ok(Some(url)) => url,
        Ok(None) => {
            let st = state(app).await;
            port.write(&format!("\n{}", status_text(&st)));
            return;
        }
        Err(e) => {
            port.write(&format!("\nTailscale: {e}\n"));
            return;
        }
    };
    port.write(&format!(
        "\nOpen this link on this computer to add the unit to your tailnet:\n  {url}\nWaiting for approval (Ctrl-C to stop waiting)...\n"
    ));
    loop {
        tokio::select! {
            b = port.rx.recv() => match b {
                None | Some(0x03) => {
                    port.write("Stopped waiting. Type status to check later.\n");
                    return;
                }
                Some(_) => {}
            },
            _ = tokio::time::sleep(Duration::from_secs(2)) => {
                if tailscale::status().await.is_running() {
                    let st = state(app).await;
                    port.write(&format!("\nDone.\n{}", status_text(&st)));
                    port.write("Unplug the unit from this computer and plug it into the device it should control.\n");
                    return;
                }
                if !app.login.view().await.running {
                    port.write("The login ended without approval. Type login to try again.\n");
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ap(ssid: &str, signal: u8, security: &str) -> netmgr::AccessPoint {
        netmgr::AccessPoint {
            ssid: ssid.into(),
            signal,
            security: security.into(),
        }
    }

    #[test]
    fn the_link_is_waited_for_while_the_login_runs_and_no_longer_than_a_minute() {
        let s = Duration::from_secs;
        assert!(link_may_come(true, s(0)));
        assert!(link_may_come(true, s(59)));
        assert!(!link_may_come(true, s(60)));
        // `tailscale up` ended: no link will come
        assert!(!link_may_come(false, s(0)));
    }

    #[test]
    fn networks_dedupe_keep_the_strongest_and_sort() {
        let n = networks(vec![
            ap("home", 40, "WPA2"),
            ap("", 90, "WPA2"),
            ap("cafe", 70, "--"),
            ap("home", 80, "WPA2"),
            ap("attic", 80, ""),
        ]);
        assert_eq!(
            n,
            [
                Network {
                    ssid: "attic".into(),
                    signal: 80,
                    secure: false
                },
                Network {
                    ssid: "home".into(),
                    signal: 80,
                    secure: true
                },
                Network {
                    ssid: "cafe".into(),
                    signal: 70,
                    secure: false
                },
            ]
        );
    }

    #[test]
    fn wifi_input_is_checked() {
        assert!(check_wifi("home", "password").is_ok());
        assert!(check_wifi("home", "").is_ok());
        assert!(check_wifi("home", &"a".repeat(63)).is_ok());
        assert!(check_wifi("home", &"0f".repeat(32)).is_ok());
        assert!(check_wifi("", "password").is_err());
        assert!(check_wifi(&"x".repeat(33), "password").is_err());
        assert!(check_wifi("home", "short").is_err());
        assert!(check_wifi("home", &"g".repeat(64)).is_err());
        assert!(check_wifi("ho\nme", "password").is_err());
        assert!(check_wifi("home", "pass\u{7}word").is_err());
    }

    #[test]
    fn commands_parse_and_keep_their_id() {
        assert_eq!(
            parse_command(r#"{"cmd":"wifi","id":7,"ssid":"home","psk":"secret12"}"#).unwrap(),
            Command::Wifi {
                id: json!(7),
                ssid: "home".into(),
                psk: "secret12".into()
            }
        );
        assert_eq!(
            parse_command(r#"{"cmd":"status"}"#).unwrap(),
            Command::Status { id: Value::Null }
        );
        let (id, e) = parse_command(r#"{"cmd":"reboot","id":"a"}"#).unwrap_err();
        assert_eq!(id, json!("a"));
        assert!(e.starts_with("bad command"), "{e}");
        let (id, e) = parse_command("{nope").unwrap_err();
        assert!(id.is_null());
        assert!(e.starts_with("bad JSON"), "{e}");
        // no shell, no extra fields smuggled in
        assert!(parse_command(r#"{"cmd":"hostname","name":"a","exec":"sh"}"#).is_err());
    }

    #[test]
    fn answers_are_one_line_with_ok_and_id() {
        let a: Value = serde_json::from_str(&answer(&json!(3), Ok(json!({"x": 1})))).unwrap();
        assert_eq!(a, json!({"ok": true, "id": 3, "x": 1}));
        let a: Value = serde_json::from_str(&answer(&Value::Null, Err("no".into()))).unwrap();
        assert_eq!(a, json!({"ok": false, "error": "no"}));
        assert!(!answer(&json!(1), Err("a\nb".into())).contains('\n'));
    }

    #[test]
    fn mcp_add_uses_a_clean_server_name() {
        assert_eq!(
            mcp_add_command("bench-tailvision", "bench-tailvision.example.ts.net"),
            "claude mcp add --transport http bench-tailvision http://bench-tailvision.example.ts.net/mcp"
        );
        assert_eq!(
            mcp_add_command("", "u.example.ts.net"),
            "claude mcp add --transport http tailvision http://u.example.ts.net/mcp"
        );
    }

    #[test]
    fn status_text_reads_well() {
        let mut st = State {
            product: "tailvision",
            version: "0.1.0",
            hostname: "tv".into(),
            ..Default::default()
        };
        st.wifi.state = "disconnected".into();
        let t = status_text(&st);
        assert!(t.contains("Wi-Fi:     not connected"), "{t}");
        assert!(t.contains("Tailscale: not on a tailnet yet"), "{t}");
        st.wifi = WifiState {
            state: "connected".into(),
            ssid: Some("home".into()),
            ip: Some("192.168.1.5".into()),
            hotspot: false,
        };
        st.login.url = Some("https://login.tailscale.com/a/x".into());
        let t = status_text(&st);
        assert!(t.contains("Wi-Fi:     home (192.168.1.5)"), "{t}");
        assert!(
            t.contains("waiting for approval: https://login.tailscale.com/a/x"),
            "{t}"
        );
        st.tailscale = TailscaleState {
            state: "Running".into(),
            running: true,
            dns_name: Some("tv.example.ts.net".into()),
            ip: None,
        };
        st.mcp_add = Some(mcp_add_command("tv", "tv.example.ts.net"));
        let t = status_text(&st);
        assert!(t.contains("on your tailnet as tv.example.ts.net"), "{t}");
        assert!(t.contains("Claude:    claude mcp add"), "{t}");
    }

    // ------------------------------------------------------------ test seams
    //
    // A test `App`, a pty pair and fake network tools, for tests that talk
    // to the console over a tty as the setup page or a terminal would. See
    // `serve_path` for driving it from outside the test binary.

    use clap::Parser;
    use std::ffi::{CStr, OsString};
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, MutexGuard};
    use tokio::sync::RwLock;

    use crate::{Camera, Cli, capture, config, pipeline};

    /// An `App` with `dir` as its state dir, built as `app` in `main.rs`'s
    /// tests: no camera, no gadget, an empty config.
    pub(super) fn test_app(dir: &Path) -> App {
        let cli = Arc::new(Cli::parse_from([
            "tailvision",
            "--device",
            "/nonexistent/video-for-test",
            "--state-dir",
            dir.to_str().unwrap(),
        ]));
        let camera = Camera {
            cli: cli.clone(),
            backend: capture::Backend::V4l2,
            config: Arc::new(RwLock::new(config::Config::default())),
            store: Arc::new(config::Store::new(dir)),
            queue: Default::default(),
            corners: Arc::new(pipeline::CornerCache::default()),
            lens: None,
            lens_fixed: false,
        };
        App {
            cli,
            hotspot_password: Arc::new("password".into()),
            wifi_country: None,
            config: camera.config.clone(),
            store: camera.store.clone(),
            net: Arc::new(supervisor::NetState::default()),
            login: Arc::new(tailscale::Login::default()),
            corners: camera.corners.clone(),
            gadget: None,
            backend: camera.backend.clone(),
            camera,
        }
    }

    /// A fresh, empty directory for one test, under the system temp dir.
    pub(super) fn tempdir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!(
            "tv-setup-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A pty pair: the master end (read and write it as the PC on the USB
    /// cable would) and the path of the slave end (what the console
    /// serves). The slave stays open here too, so the master never sees a
    /// hangup while the console reopens it.
    pub(super) struct Pty {
        pub master: std::fs::File,
        pub slave_path: String,
        _slave: std::fs::File,
    }

    /// Opens a pty pair with libc's `posix_openpt` (libc is already a
    /// dependency).
    pub(super) fn open_pty() -> Pty {
        use std::os::unix::io::FromRawFd;
        // SAFETY: plain libc calls; each descriptor is checked and owned by
        // a File right after it is made, and `name` is NUL-terminated by
        // ptsname_r on success.
        unsafe {
            let m = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
            assert!(m >= 0, "posix_openpt: {}", std::io::Error::last_os_error());
            let master = std::fs::File::from_raw_fd(m);
            assert_eq!(libc::grantpt(m), 0, "grantpt");
            assert_eq!(libc::unlockpt(m), 0, "unlockpt");
            let mut name = [0 as libc::c_char; 128];
            assert_eq!(
                libc::ptsname_r(m, name.as_mut_ptr(), name.len()),
                0,
                "ptsname_r"
            );
            let slave_path = CStr::from_ptr(name.as_ptr()).to_str().unwrap().to_string();
            let slave = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NOCTTY)
                .open(&slave_path)
                .unwrap();
            Pty {
                master,
                slave_path,
                _slave: slave,
            }
        }
    }

    /// Whether the pty is raw (no echo, no line editing), as [`Port::open`]
    /// leaves it: the sign that the console has opened it.
    fn is_raw(fd: i32) -> bool {
        // SAFETY: tcgetattr into a zeroed struct on an open descriptor.
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        let ok = unsafe { libc::tcgetattr(fd, &mut t) } == 0;
        ok && t.c_lflag & (libc::ECHO | libc::ICANON) == 0
    }

    /// Reads from `f` up to and including the first `\n`, giving up after
    /// `limit`. `None` on timeout or end of file.
    fn read_line_within(f: &mut std::fs::File, limit: Duration) -> Option<String> {
        let deadline = std::time::Instant::now() + limit;
        let mut got = Vec::new();
        let mut b = [0u8; 1];
        while !got.ends_with(b"\n") {
            let left = deadline.checked_duration_since(std::time::Instant::now())?;
            let mut p = libc::pollfd {
                fd: f.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: poll on one valid pollfd.
            let n = unsafe { libc::poll(&mut p, 1, left.as_millis().max(1) as i32) };
            if n <= 0 {
                continue;
            }
            match f.read(&mut b) {
                Ok(1) => got.push(b[0]),
                _ => return None,
            }
        }
        Some(String::from_utf8_lossy(&got).into_owned())
    }

    /// Fake `wpa_cli`, `wpa_supplicant` and `tailscale` in `dir`, answering
    /// from state files in the same directory: `wpa_status`,
    /// `wpa_scan_results` and `ts_status` (a missing file is an empty
    /// answer; a missing `ts_status` makes `tailscale` fail). Every call is
    /// appended to `argv.log`. The `tailscale` fake is for programs run
    /// outside `cfg(test)`; the crate's own tests never run it.
    pub(super) fn write_fakes(dir: &Path) {
        let script = |name: &str, body: &str| {
            let p = dir.join(name);
            std::fs::write(
                &p,
                format!(
                    "#!/bin/sh\nd='{}'\necho \"{name} $*\" >> \"$d/argv.log\"\n{body}\n",
                    dir.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        script(
            "wpa_cli",
            "case \"$*\" in\n\
             *scan_results*) cat \"$d/wpa_scan_results\" 2>/dev/null;;\n\
             *status*) cat \"$d/wpa_status\" 2>/dev/null;;\n\
             *ping*) echo PONG;;\n\
             *) echo OK;;\n\
             esac",
        );
        script("wpa_supplicant", "exit 0");
        script("tailscale", "cat \"$d/ts_status\" 2>/dev/null || exit 1");
    }

    /// `PATH` is process-global: the tests that put fakes on it take this
    /// lock first, so they never see each other's.
    static PATH_LOCK: Mutex<()> = Mutex::new(());

    /// `fakes` first on `PATH` while this lives; the old `PATH` comes back
    /// when it is dropped.
    pub(super) struct FakePath {
        old: Option<OsString>,
        _lock: MutexGuard<'static, ()>,
    }

    impl FakePath {
        pub(super) fn set(fakes: &Path) -> FakePath {
            let lock = PATH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let old = std::env::var_os("PATH");
            let mut dirs = vec![fakes.to_path_buf()];
            dirs.extend(std::env::split_paths(old.as_deref().unwrap_or_default()));
            // SAFETY: only holders of PATH_LOCK change PATH.
            unsafe { std::env::set_var("PATH", std::env::join_paths(dirs).unwrap()) };
            FakePath { old, _lock: lock }
        }
    }

    impl Drop for FakePath {
        fn drop(&mut self) {
            // SAFETY: as in `set`, with the lock still held.
            unsafe {
                match &self.old {
                    Some(p) => std::env::set_var("PATH", p),
                    None => std::env::remove_var("PATH"),
                }
            }
        }
    }

    #[test]
    fn a_json_status_line_over_a_pty_is_answered() {
        let dir = tempdir("pty-smoke");
        write_fakes(&dir);
        let pty = open_pty();
        let app = test_app(&dir);
        let path = pty.slave_path.clone();

        let line = {
            let _path = FakePath::set(&dir);
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap();
            let console = rt.spawn(async move { serve_path(app, &path).await });
            let mut master = pty.master.try_clone().unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while !is_raw(master.as_raw_fd()) {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the console never opened the pty"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
            master
                .write_all(b"{\"id\":1,\"cmd\":\"status\"}\n")
                .unwrap();
            let line = read_line_within(&mut master, Duration::from_secs(20));
            console.abort();
            rt.shutdown_timeout(Duration::from_secs(1));
            line
        };
        let line = line.expect("no answer line within 20 s");
        assert!(line.ends_with("\r\n"), "{line:?}");
        let v: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["ok"], true, "{line}");
        assert_eq!(v["id"], 1, "{line}");
        assert_eq!(v["state"]["product"], PRODUCT_NAME, "{line}");
        assert_eq!(v["state"]["version"], env!("CARGO_PKG_VERSION"), "{line}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Serves the console on the tty named by `TV_SETUP_TTY` until killed,
    /// for a browser bridge or a person; see [`serve_path`] for the command.
    #[test]
    #[ignore = "serves until killed; run with TV_SETUP_TTY=<pty path>, see serve_path"]
    fn serve_on_external_pty() {
        let tty = std::env::var("TV_SETUP_TTY").expect("set TV_SETUP_TTY=<pty path>");
        let dir = tempdir("external-pty");
        let app = test_app(&dir);
        eprintln!(
            "serving the setup console on {tty} (state dir {})",
            dir.display()
        );
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(serve_path(app, &tty));
    }
}
