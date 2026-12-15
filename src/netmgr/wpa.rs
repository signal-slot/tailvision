//! Wi-Fi without NetworkManager (Sipeed's LicheeRV Nano image): the client
//! is wpa_supplicant with udhcpc, configured through `wpa_cli` and its
//! config file; the setup hotspot is hostapd plus dnsmasq for DHCP and the
//! local names. Saved networks live in [`CONF`], the file the image's own
//! init script (S30wifi) starts wpa_supplicant with.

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

/// The Wi-Fi interface the hotspot was raised on, for `hotspot_down`.
static HOTSPOT_IFACE: Mutex<Option<String>> = Mutex::new(None);
/// The unit's hostname, which the hotspot's DNS answers with its own address.
static LOCAL_NAME: Mutex<Option<String>> = Mutex::new(None);

fn udhcpc_pid(iface: &str) -> String {
    format!("/run/udhcpc.{iface}.pid")
}

async fn run(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .await
        .with_context(|| format!("run {program}"))?;
    if !out.status.success() {
        bail!(
            "{program} {} failed: {}",
            args.first().copied().unwrap_or(""),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

async fn wpa_cli(iface: &str, args: &[&str]) -> Result<String> {
    let mut all = vec!["-p", CTRL_DIR, "-i", iface];
    all.extend_from_slice(args);
    let out = run("wpa_cli", &all).await?;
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

fn pid_of(pidfile: &str) -> Option<libc::pid_t> {
    let pid: libc::pid_t = std::fs::read_to_string(pidfile).ok()?.trim().parse().ok()?;
    // SAFETY: signal 0 only checks that the process exists.
    (pid > 0 && unsafe { libc::kill(pid, 0) } == 0).then_some(pid)
}

/// Stops the process named in `pidfile` (SIGTERM, then SIGKILL after 2 s).
async fn stop_pidfile(pidfile: &str) {
    if let Some(pid) = pid_of(pidfile) {
        // SAFETY: kill(2) on a pid read from our own pid file.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let asked = Instant::now();
        while pid_of(pidfile).is_some() && asked.elapsed() < Duration::from_secs(2) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if pid_of(pidfile).is_some() {
            // SAFETY: as above.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
    let _ = std::fs::remove_file(pidfile);
}

fn hotspot_running() -> bool {
    pid_of(HOSTAPD_PID).is_some()
}

/// The interface's IPv4 address, from `ip -4 -o addr show dev IFACE`.
async fn ipv4(iface: &str) -> Option<String> {
    let out = run("ip", &["-4", "-o", "addr", "show", "dev", iface])
        .await
        .ok()?;
    out.split_whitespace()
        .skip_while(|w| *w != "inet")
        .nth(1)
        .and_then(|a| a.split('/').next())
        .map(str::to_string)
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
pub fn parse_conf(conf: &str) -> (Vec<String>, Vec<Network>) {
    let mut globals = Vec::new();
    let mut networks = Vec::new();
    let mut block: Option<Vec<&str>> = None;
    for line in conf.lines() {
        let t = line.trim();
        match &mut block {
            None if t.starts_with("network={") => block = Some(Vec::new()),
            None => {
                if !t.is_empty() {
                    globals.push(t.to_string());
                }
            }
            Some(lines) if t == "}" => {
                let ssid = lines
                    .iter()
                    .find_map(|l| l.strip_prefix("ssid="))
                    .and_then(decode_conf_ssid);
                if let Some(ssid) = ssid {
                    let mut text = String::from("network={\n");
                    for l in lines.iter() {
                        text.push('\t');
                        text.push_str(l);
                        text.push('\n');
                    }
                    text.push_str("}\n");
                    networks.push(Network { ssid, text });
                }
                block = None;
            }
            Some(lines) => {
                if !t.is_empty() {
                    lines.push(t);
                }
            }
        }
    }
    (globals, networks)
}

/// `"name"` or the hex form wpa_supplicant uses for unusual SSIDs.
pub fn decode_conf_ssid(v: &str) -> Option<String> {
    let v = v.trim();
    if let Some(q) = v.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        return Some(q.to_string());
    }
    if !v.len().is_multiple_of(2) || v.is_empty() {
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

pub fn network_block(ssid: &str, psk: &str) -> Result<String> {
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

fn read_conf() -> (Vec<String>, Vec<Network>) {
    parse_conf(&std::fs::read_to_string(CONF).unwrap_or_default())
}

fn write_conf(globals: &[String], networks: &[Network]) -> Result<()> {
    let text = render_conf(globals, networks);
    let tmp = format!("{CONF}.tmp");
    std::fs::write(&tmp, &text).with_context(|| format!("write {tmp}"))?;
    std::fs::rename(&tmp, CONF).with_context(|| format!("replace {CONF}"))
}

// -------------------------------------------------------------- client

async fn supplicant_running(iface: &str) -> bool {
    wpa_cli(iface, &["ping"])
        .await
        .is_ok_and(|o| o.trim() == "PONG")
}

/// Starts wpa_supplicant (if not running) and udhcpc on `iface`.
async fn start_client(iface: &str) -> Result<()> {
    let _ = std::fs::create_dir_all(RUN_DIR);
    if !supplicant_running(iface).await {
        let (globals, networks) = read_conf();
        write_conf(&globals, &networks)?;
        let _ = run("ip", &["link", "set", iface, "up"]).await;
        run(
            "wpa_supplicant",
            &["-B", "-i", iface, "-c", CONF, "-P", SUPPLICANT_PID],
        )
        .await?;
        let started = Instant::now();
        while !supplicant_running(iface).await {
            if started.elapsed() > Duration::from_secs(5) {
                bail!("wpa_supplicant did not answer on {CTRL_DIR}");
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    if pid_of(&udhcpc_pid(iface)).is_none() {
        let pidfile = udhcpc_pid(iface);
        // The hostname goes to the router, which lists the unit by name (as
        // NetworkManager does on the Pi).
        let host = format!("hostname:{}", super::hostname().await.unwrap_or_default());
        run(
            "udhcpc",
            &[
                "-i", iface, "-b", "-t", "10", "-T", "1", "-A", "5", "-p", &pidfile, "-x", &host,
            ],
        )
        .await?;
    }
    Ok(())
}

async fn stop_client(iface: &str) {
    let _ = wpa_cli(iface, &["terminate"]).await;
    stop_pidfile(SUPPLICANT_PID).await;
    stop_pidfile(&udhcpc_pid(iface)).await;
    let _ = run("ip", &["-4", "addr", "flush", "dev", iface]).await;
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
    if !Path::new("/sys/class/net").join(iface).exists() {
        return Ok(WifiStatus {
            state: "missing".into(),
            ..Default::default()
        });
    }
    if hotspot_running() {
        return Ok(WifiStatus {
            state: "connected".into(),
            connection: Some(HOTSPOT_CONNECTION.into()),
            ip: Some(HOTSPOT_ADDRESS.into()),
        });
    }
    let Ok(status) = wpa_cli(iface, &["status"]).await else {
        return Ok(WifiStatus {
            state: "unavailable".into(),
            ..Default::default()
        });
    };
    let ip = ipv4(iface).await;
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

fn carrier(iface: &str) -> bool {
    std::fs::read_to_string(format!("/sys/class/net/{iface}/carrier"))
        .is_ok_and(|s| s.trim() == "1")
}

pub async fn any_online() -> Result<bool> {
    let table = std::fs::read_to_string("/proc/net/route").context("read /proc/net/route")?;
    Ok(!hotspot_running() && default_route_out(&table, carrier))
}

/// Signal strength as NetworkManager reports it (0-100) from dBm.
fn quality(dbm: i32) -> u8 {
    (2 * (dbm + 100)).clamp(0, 100) as u8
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

pub async fn scan(iface: &str) -> Result<Vec<AccessPoint>> {
    if hotspot_running() {
        bail!("cannot scan while the setup hotspot is up");
    }
    start_client(iface).await?;
    // FAIL-BUSY just means a scan is already running.
    let _ = wpa_cli(iface, &["scan"]).await;
    let started = Instant::now();
    let mut aps = Vec::new();
    while started.elapsed() < Duration::from_secs(8) {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        aps = parse_scan_results(&wpa_cli(iface, &["scan_results"]).await?);
        let scanning = wpa_cli(iface, &["status"])
            .await
            .map(|s| status_field(&s, "wpa_state") == Some("SCANNING"))
            .unwrap_or(false);
        if !aps.is_empty() && !scanning {
            break;
        }
    }
    Ok(aps)
}

pub async fn saved_networks() -> Result<Vec<String>> {
    Ok(read_conf().1.into_iter().map(|n| n.ssid).collect())
}

async fn reconfigure() {
    let iface = HOTSPOT_IFACE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| "wlan0".into());
    if supplicant_running(&iface).await {
        let _ = wpa_cli(&iface, &["reconfigure"]).await;
    }
}

pub async fn forget(name: &str) -> Result<()> {
    let (globals, mut networks) = read_conf();
    networks.retain(|n| n.ssid != name);
    write_conf(&globals, &networks)?;
    reconfigure().await;
    Ok(())
}

/// The running supplicant's id for `ssid` (`list_networks`).
async fn network_id(iface: &str, ssid: &str) -> Result<String> {
    let out = wpa_cli(iface, &["list_networks"]).await?;
    out.lines()
        .skip(1)
        .find_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 2 && decode_cli(f[1]) == ssid).then(|| f[0].to_string())
        })
        .ok_or_else(|| anyhow!("\"{ssid}\" is not a saved network"))
}

/// Connects to the saved network `ssid` and waits for an address.
async fn bring_up(iface: &str, ssid: &str, wait: Duration) -> Result<()> {
    if hotspot_running() {
        hotspot_down().await?;
    }
    start_client(iface).await?;
    wpa_cli(iface, &["reconfigure"]).await?;
    let id = network_id(iface, ssid).await?;
    wpa_cli(iface, &["select_network", &id]).await?;
    let started = Instant::now();
    let result = loop {
        let st = wifi_status(iface).await?;
        if st.state == "connected" && st.connection.as_deref() == Some(ssid) {
            break Ok(());
        }
        if started.elapsed() > wait {
            let state = wpa_cli(iface, &["status"])
                .await
                .ok()
                .and_then(|s| status_field(&s, "wpa_state").map(str::to_string))
                .unwrap_or_default();
            break Err(anyhow!(
                "no connection after {}s (wpa_state {state}; wrong password or out of range?)",
                wait.as_secs()
            ));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    // select_network disabled every other network; let them autoconnect again.
    let _ = wpa_cli(iface, &["enable_network", "all"]).await;
    result
}

pub async fn connect(iface: &str, ssid: &str, psk: &str) -> Result<()> {
    let block = network_block(ssid, psk)?;
    let (globals, mut networks) = read_conf();
    networks.retain(|n| n.ssid != ssid);
    networks.push(Network {
        ssid: ssid.to_string(),
        text: block,
    });
    write_conf(&globals, &networks)?;
    bring_up(iface, ssid, Duration::from_secs(45)).await
}

pub async fn activate(iface: &str, ssid: &str) -> Result<()> {
    bring_up(iface, ssid, Duration::from_secs(45)).await
}

// ------------------------------------------------------------- hotspot

fn hostapd_conf(iface: &str, ssid: &str, psk: &str) -> String {
    let mut c = format!(
        "interface={iface}\ndriver=nl80211\nctrl_interface=/var/run/hostapd\n\
         ssid2={}\nhw_mode=g\nchannel=6\nieee80211n=1\nwmm_enabled=1\n\
         auth_algs=1\nignore_broadcast_ssid=0\n",
        conf_string(ssid)
    );
    if !psk.is_empty() {
        c.push_str(&format!(
            "wpa=2\nwpa_key_mgmt=WPA-PSK\nrsn_pairwise=CCMP\nwpa_passphrase={psk}\n"
        ));
    }
    c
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
         pid-file={HOTSPOT_DNSMASQ_PID}\n"
    );
    let own = hostname
        .into_iter()
        .flat_map(|h| [h.to_string(), format!("{h}.local")]);
    let probes = crate::web::CAPTIVE_PROBE_HOSTS
        .iter()
        .map(|h| h.to_string());
    for name in own.chain(probes) {
        c.push_str(&format!("address=/{name}/{HOTSPOT_ADDRESS}\n"));
    }
    c
}

async fn start_hotspot_dnsmasq(iface: &str) -> Result<()> {
    stop_pidfile(HOTSPOT_DNSMASQ_PID).await;
    let name = LOCAL_NAME.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let path = format!("{RUN_DIR}/dnsmasq-hotspot.conf");
    std::fs::write(&path, hotspot_dnsmasq_conf(iface, name.as_deref()))
        .with_context(|| format!("write {path}"))?;
    run("dnsmasq", &["-C", &path]).await.map(|_| ())
}

pub async fn hotspot_up(iface: &str, ssid: &str, psk: &str) -> Result<()> {
    let _ = std::fs::create_dir_all(RUN_DIR);
    *HOTSPOT_IFACE.lock().unwrap_or_else(|e| e.into_inner()) = Some(iface.to_string());
    stop_pidfile(HOSTAPD_PID).await;
    stop_client(iface).await;
    let addr = format!("{HOTSPOT_ADDRESS}/24");
    // IPv4 only: a phone may talk to the hotspot over IPv6 link-local.
    run("ip", &["-4", "addr", "flush", "dev", iface]).await?;
    run("ip", &["addr", "add", &addr, "dev", iface]).await?;
    run("ip", &["link", "set", iface, "up"]).await?;
    let conf = format!("{RUN_DIR}/hostapd.conf");
    std::fs::write(&conf, hostapd_conf(iface, ssid, psk))
        .with_context(|| format!("write {conf}"))?;
    let out = Command::new("hostapd")
        .args(["-B", "-P", HOSTAPD_PID, &conf])
        .output()
        .await
        .context("run hostapd")?;
    tokio::time::sleep(Duration::from_secs(1)).await;
    if !out.status.success() || !hotspot_running() {
        let log = String::from_utf8_lossy(&out.stdout);
        let tail: Vec<&str> = log.lines().rev().take(3).collect();
        let _ = start_client(iface).await;
        bail!(
            "hostapd did not start: {}",
            tail.into_iter().rev().collect::<Vec<_>>().join(" / ")
        );
    }
    if let Err(e) = start_hotspot_dnsmasq(iface).await {
        tracing::warn!(error = %e, "hotspot DHCP/DNS");
    }
    ensure_link_local(iface).await;
    Ok(())
}

/// The kernel gives an interface its IPv6 link-local address when the link
/// comes up with a carrier. The AIC8800 has none until hostapd runs, and the
/// address never follows, so a phone that prefers IPv6 finds nobody at
/// tailvision-xxxx.local. Adds the address the kernel would have made.
async fn ensure_link_local(iface: &str) {
    let table = std::fs::read_to_string("/proc/net/if_inet6").unwrap_or_default();
    if has_link_local(&table, iface) {
        return;
    }
    let mac =
        std::fs::read_to_string(format!("/sys/class/net/{iface}/address")).unwrap_or_default();
    let Some(addr) = eui64_link_local(mac.trim()) else {
        return;
    };
    if let Err(e) = run("ip", &["-6", "addr", "add", &addr, "dev", iface]).await {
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
    let iface = HOTSPOT_IFACE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| "wlan0".into());
    if hotspot_running() || pid_of(HOTSPOT_DNSMASQ_PID).is_some() {
        stop_pidfile(HOTSPOT_DNSMASQ_PID).await;
        stop_pidfile(HOSTAPD_PID).await;
        let _ = run("ip", &["-4", "addr", "flush", "dev", &iface]).await;
    }
    start_client(&iface).await
}

pub fn write_local_dns(hostname: &str) {
    *LOCAL_NAME.lock().unwrap_or_else(|e| e.into_inner()) = Some(hostname.to_string());
    if pid_of(HOTSPOT_DNSMASQ_PID).is_some() {
        let iface = HOTSPOT_IFACE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_else(|| "wlan0".into());
        tokio::spawn(async move {
            if let Err(e) = start_hotspot_dnsmasq(&iface).await {
                tracing::warn!(error = %e, "hotspot DNS restart");
            }
        });
    }
}

// --------------------------------------------------------------- other

/// The debugging USB Ethernet link: a fixed address, DHCP for the device
/// under test, and NAT out through whatever uplink there is.
pub async fn ensure_usb_ethernet() {
    // The kernel names the function's interface when the gadget binds:
    // usb0 normally, later if another gadget's interfaces still exist.
    let ifname_file = "/sys/kernel/config/usb_gadget/tailvision/functions/ecm.usb0/ifname";
    let mut iface = String::from("usb0");
    for _ in 0..30 {
        if let Ok(name) = std::fs::read_to_string(ifname_file) {
            let name = name.trim();
            if !name.is_empty() && !name.contains('(') {
                iface = name.to_string();
            }
        }
        if Path::new("/sys/class/net").join(&iface).exists() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let iface = iface.as_str();
    let steps = async {
        let _ = std::fs::create_dir_all(RUN_DIR);
        let _ = run("ip", &["-4", "addr", "flush", "dev", iface]).await;
        run("ip", &["addr", "add", "10.42.1.1/24", "dev", iface]).await?;
        run("ip", &["link", "set", iface, "up"]).await?;
        stop_pidfile(USB_DNSMASQ_PID).await;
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
        run("dnsmasq", &["-C", &conf]).await?;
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
        if run("iptables", &check).await.is_err() {
            let mut add = vec!["-t", "nat", "-A"];
            add.extend_from_slice(&rule);
            run("iptables", &add).await?;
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
    let old = super::hostname().await.unwrap_or_default();
    std::fs::write("/boot/hostname", format!("{name}\n")).context("write /boot/hostname")?;
    std::fs::write("/etc/hostname", format!("{name}\n")).context("write /etc/hostname")?;
    run("hostname", &[name]).await?;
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
    if run("avahi-set-host-name", &[name]).await.is_err() {
        let _ = run("/etc/init.d/S50avahi-daemon", &["stop"]).await;
        let _ = run("/etc/init.d/S50avahi-daemon", &["start"]).await;
    }
    Ok(())
}

pub async fn set_country(country: Option<&str>) {
    if let Some(cc) = country.filter(|c| !c.is_empty()) {
        let _ = run("iw", &["reg", "set", cc]).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let h = hostapd_conf("wlan0", "tailvision-1a2b-setup", "password1");
        assert!(h.contains("ssid2=\"tailvision-1a2b-setup\""));
        assert!(h.contains("wpa=2") && h.contains("rsn_pairwise=CCMP"));
        assert!(!hostapd_conf("wlan0", "open", "").contains("wpa="));
        let d = hotspot_dnsmasq_conf("wlan0", Some("tailvision-1a2b"));
        assert!(d.contains("address=/tailvision-1a2b/10.42.0.1"));
        assert!(d.contains("address=/tailvision-1a2b.local/10.42.0.1"));
        assert!(d.contains("dhcp-range=10.42.0.10,10.42.0.100"));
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

    fn pidfile(name: &str, content: &str) -> String {
        let dir = std::env::temp_dir().join(format!("tv-wpa-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, content).unwrap();
        p.to_string_lossy().into_owned()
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
        let me = std::process::id().to_string();
        // A live process (this one) named in the file: running, as after a
        // tailvision restart that left hostapd up.
        assert_eq!(
            pid_of(&pidfile("live.pid", &format!("{me}\n"))),
            Some(std::process::id() as libc::pid_t)
        );
        // Stale (dead pid), empty, garbage, zero and negative: not running.
        assert_eq!(pid_of(&pidfile("dead.pid", "2147483646\n")), None);
        assert_eq!(pid_of(&pidfile("empty.pid", "")), None);
        assert_eq!(pid_of(&pidfile("junk.pid", "hostapd\n")), None);
        assert_eq!(pid_of(&pidfile("zero.pid", "0\n")), None);
        assert_eq!(pid_of(&pidfile("neg.pid", "-1\n")), None);
        assert_eq!(pid_of("/nonexistent/tailvision/hostapd.pid"), None);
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
        let stale = pidfile("stale-stop.pid", "2147483646\n");
        stop_pidfile(&stale).await;
        assert!(!Path::new(&stale).exists());
        stop_pidfile(&stale).await; // already gone: no panic
    }

    #[test]
    fn hostapd_conf_details() {
        let h = hostapd_conf("wlan0", "a \"q\" b", "password1");
        assert!(h.starts_with("interface=wlan0\ndriver=nl80211\n"));
        assert!(h.contains("ssid2=\"a \\\"q\\\" b\"") || h.contains("ssid2="));
        assert!(h.contains("wpa_passphrase=password1\n"));
        assert!(h.contains("channel=6"));
        assert!(h.contains("ignore_broadcast_ssid=0"));
        let open = hostapd_conf("wlan0", "open", "");
        assert!(!open.contains("wpa_passphrase") && !open.contains("wpa_key_mgmt"));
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
}
