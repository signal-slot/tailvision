//! Network control: Wi-Fi status, scanning, joining a network, and the setup
//! hotspot used when no network is reachable. Through NetworkManager's
//! `nmcli` where it is installed (Raspberry Pi OS), otherwise through
//! wpa_supplicant, hostapd and dnsmasq directly ([`wpa`], the LicheeRV
//! Nano's buildroot image).

pub(crate) mod wpa;

use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow};
use tokio::process::Command;

/// Whether NetworkManager runs the network here.
fn nm() -> bool {
    static NM: OnceLock<bool> = OnceLock::new();
    *NM.get_or_init(|| crate::libcamera::on_path("nmcli"))
}

pub const HOTSPOT_CONNECTION: &str = "tailvision-hotspot";
/// NetworkManager connection for the USB Ethernet gadget toward the device under test.
pub const HOTSPOT_ADDRESS: &str = "10.42.0.1";

#[derive(Debug, Clone, Default)]
pub struct WifiStatus {
    /// `connected`, `disconnected`, `connecting`, `unavailable`, ...
    pub state: String,
    /// Active connection profile name (the SSID for networks we add).
    pub connection: Option<String>,
    pub ip: Option<String>,
}

impl WifiStatus {
    pub fn is_hotspot(&self) -> bool {
        self.connection.as_deref() == Some(HOTSPOT_CONNECTION)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessPoint {
    pub ssid: String,
    pub signal: u8,
    pub security: String,
}

async fn nmcli(args: &[&str]) -> Result<String> {
    let out = Command::new("nmcli")
        .args(args)
        .output()
        .await
        .context("run nmcli")?;
    if !out.status.success() {
        return Err(anyhow!(
            "nmcli {} failed: {}",
            args.first().copied().unwrap_or(""),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Splits one line of `nmcli -t` output, honouring its `\:` escaping.
fn split_terse(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    fields.last_mut().unwrap().push(n);
                }
            }
            ':' => fields.push(String::new()),
            _ => fields.last_mut().unwrap().push(c),
        }
    }
    fields
}

/// `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION dev status` -> status of `iface`.
fn parse_wifi_status(out: &str, iface: &str) -> WifiStatus {
    let mut status = WifiStatus {
        state: "missing".into(),
        ..Default::default()
    };
    for line in out.lines() {
        let f = split_terse(line);
        if f.len() >= 4 && f[0] == iface {
            status.state = f[2].clone();
            status.connection = (!f[3].is_empty()).then(|| f[3].clone());
        }
    }
    status
}

/// `nmcli -t -f IP4.ADDRESS dev show <if>` -> first address without prefix length.
fn parse_ip4(out: &str) -> Option<String> {
    out.lines().find_map(|l| {
        let f = split_terse(l);
        let ip = f.get(1)?.split('/').next().unwrap_or("");
        (!ip.is_empty()).then(|| ip.to_string())
    })
}

/// Whether one `DEVICE,TYPE,STATE,CONNECTION` status listing has a real uplink.
fn parse_any_online(out: &str) -> bool {
    out.lines().map(split_terse).any(|f| {
        f.len() >= 4
            && f[2] == "connected"
            && f[1] != "loopback"
            && f[1] != "tun"
            && f[3] != HOTSPOT_CONNECTION
            // The debugging USB link toward the device under test is a shared
            // (downstream) network, not a way out.
            && f[3] != USB_CONNECTION
    })
}

/// `SSID,SIGNAL,SECURITY` scan lines -> one entry per SSID (strongest
/// signal), hidden networks dropped, strongest first.
fn parse_scan(out: &str) -> Vec<AccessPoint> {
    let mut aps: Vec<AccessPoint> = Vec::new();
    for line in out.lines() {
        let f = split_terse(line);
        if f.len() < 3 || f[0].is_empty() {
            continue;
        }
        let ap = AccessPoint {
            ssid: f[0].clone(),
            signal: f[1].parse().unwrap_or(0),
            security: f[2].clone(),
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

/// `NAME,TYPE` connection listing -> Wi-Fi profile names except the hotspot,
/// each name once (while [`connect`] brings a new profile up, the old one
/// of the same name is still there).
fn parse_saved(out: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for f in out.lines().map(split_terse) {
        if f.len() >= 2 && f[1] == WIFI_TYPE && f[0] != HOTSPOT_CONNECTION && !names.contains(&f[0])
        {
            names.push(f[0].clone());
        }
    }
    names
}

/// NetworkManager's type name of a Wi-Fi connection profile.
const WIFI_TYPE: &str = "802-11-wireless";

/// One line of `nmcli -t -f NAME,UUID,TYPE con show`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Profile {
    name: String,
    uuid: String,
    kind: String,
}

/// `NAME,UUID,TYPE` connection listing -> profiles; lines without a UUID are dropped.
fn parse_profiles(out: &str) -> Vec<Profile> {
    out.lines()
        .map(split_terse)
        .filter(|f| f.len() >= 3 && !f[1].is_empty())
        .map(|f| Profile {
            name: f[0].clone(),
            uuid: f[1].clone(),
            kind: f[2].clone(),
        })
        .collect()
}

/// Whether `name` is one of tailvision's own connection profiles, which a
/// network name from the setup page or the USB console must never replace
/// or delete (security review F3). Compared without regard to ASCII case:
/// NetworkManager's names are case-sensitive, so a case variant could not
/// reach these profiles anyway, but a Wi-Fi network called `Tailvision-USB`
/// next to the `tailvision-usb` link would only confuse; refusing it costs
/// nothing real.
fn reserved_connection(name: &str) -> bool {
    [HOTSPOT_CONNECTION, USB_CONNECTION]
        .iter()
        .any(|r| r.eq_ignore_ascii_case(name))
}

/// The UUIDs of the Wi-Fi profiles named exactly `name` (NetworkManager's
/// own exact match), or an error when `name` is reserved or also names a
/// profile that is not Wi-Fi (`Wired connection 1`, a VPN, ...).
fn wifi_uuids_in(profiles: &[Profile], name: &str) -> Result<Vec<String>> {
    if reserved_connection(name) {
        return Err(anyhow!(
            "\"{name}\" is reserved for tailvision's own connection, not a Wi-Fi network"
        ));
    }
    let named: Vec<&Profile> = profiles.iter().filter(|p| p.name == name).collect();
    if let Some(p) = named.iter().find(|p| p.kind != WIFI_TYPE) {
        return Err(anyhow!(
            "\"{name}\" is a saved {} connection, not a Wi-Fi network",
            p.kind
        ));
    }
    Ok(named.into_iter().map(|p| p.uuid.clone()).collect())
}

/// A random (version 4) UUID for a new connection profile, so that it can be
/// brought up and deleted without naming it.
fn new_uuid() -> Result<String> {
    let mut b = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b))
        .context("read /dev/urandom")?;
    Ok(format_uuid(b))
}

fn format_uuid(mut b: [u8; 16]) -> String {
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

fn connect_args(iface: &str, ssid: &str, psk: &str) -> Vec<String> {
    let mut args: Vec<String> = [
        "con",
        "add",
        "type",
        "wifi",
        "ifname",
        iface,
        "con-name",
        ssid,
        "ssid",
        ssid,
        "connection.autoconnect",
        "yes",
        "wifi.powersave",
        "2",
    ]
    .map(String::from)
    .into();
    if !psk.is_empty() {
        args.extend(["wifi-sec.key-mgmt", "wpa-psk", "wifi-sec.psk", psk].map(String::from));
    }
    args
}

/// Only a protected hotspot is pinned to WPA-PSK; an open one has no key.
fn needs_psk_pin(psk: &str) -> bool {
    !psk.is_empty()
}

fn hotspot_args(iface: &str, ssid: &str, psk: &str) -> Vec<String> {
    let addr = format!("{HOTSPOT_ADDRESS}/24");
    let mut args: Vec<String> = [
        "con",
        "add",
        "type",
        "wifi",
        "ifname",
        iface,
        "con-name",
        HOTSPOT_CONNECTION,
        "autoconnect",
        "no",
        "ssid",
        ssid,
        "mode",
        "ap",
        "wifi.band",
        "bg",
        "wifi.channel",
        "6",
        "wifi.powersave",
        "2",
        "ipv4.method",
        "shared",
        "ipv4.addresses",
        &addr,
        "ipv6.method",
        "disabled",
    ]
    .map(String::from)
    .into();
    if !psk.is_empty() {
        // PMF must be off: wpa_supplicant defaults to "optional", which makes
        // its AP code install a management-frame key (IGTK) that the Zero W's
        // BCM43430 cannot do. The kernel then answers "key setting validation
        // failed" and the AP never starts.
        args.extend(
            [
                "wifi-sec.key-mgmt",
                "wpa-psk",
                "wifi-sec.proto",
                "rsn",
                "wifi-sec.pairwise",
                "ccmp",
                "wifi-sec.group",
                "ccmp",
                "wifi-sec.pmf",
                "disable",
                "wifi-sec.psk",
                psk,
            ]
            .map(String::from),
        );
    }
    args
}

/// Hostnames we accept: letters, digits and inner hyphens, at most 63 bytes.
pub fn valid_hostname(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-')
}

/// A regulatory domain is an ISO 3166 alpha-2 code; anything else (notably a
/// leading '-') must not reach raspi-config or iw as an argument.
fn valid_country(cc: &str) -> bool {
    cc.len() == 2 && cc.chars().all(|c| c.is_ascii_alphabetic())
}

/// dnsmasq options for [`LOCAL_DNS_CONF`].
fn local_dns_text(hostname: &str, iface: &str, probes: &[&str]) -> String {
    let mut text =
        String::from("# Written by tailvision on start and when the hostname changes.\n");
    let own = [hostname.to_string(), format!("{hostname}.local")];
    for name in own.into_iter().chain(probes.iter().map(|h| h.to_string())) {
        text.push_str(&format!("interface-name={name},{iface}\n"));
    }
    text
}

async fn nmcli_owned(args: &[String]) -> Result<String> {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    nmcli(&refs).await
}

pub async fn wifi_status(iface: &str) -> Result<WifiStatus> {
    if !nm() {
        return wpa::wifi_status(iface).await;
    }
    let out = nmcli(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "dev", "status"]).await?;
    let mut status = parse_wifi_status(&out, iface);
    if status.state == "connected" {
        let out = nmcli(&["-t", "-f", "IP4.ADDRESS", "dev", "show", iface])
            .await
            .unwrap_or_default();
        status.ip = parse_ip4(&out);
    }
    Ok(status)
}

/// Whether any interface (Wi-Fi client, Ethernet adapter, ...) other than the hotspot is up.
pub async fn any_online() -> Result<bool> {
    if !nm() {
        return wpa::any_online().await;
    }
    let out = nmcli(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "dev", "status"]).await?;
    Ok(parse_any_online(&out))
}

/// Makes sure the Wi-Fi client (supplicant + DHCP) is running, without
/// scanning. NetworkManager manages its own supplicant: nothing to do.
pub async fn ensure_client(iface: &str) -> Result<()> {
    if !nm() {
        return wpa::ensure_client(iface).await;
    }
    Ok(())
}

pub async fn scan(iface: &str) -> Result<Vec<AccessPoint>> {
    if !nm() {
        return wpa::scan(iface).await;
    }
    let out = nmcli(&[
        "-t",
        "-f",
        "SSID,SIGNAL,SECURITY",
        "dev",
        "wifi",
        "list",
        "ifname",
        iface,
        "--rescan",
        "yes",
    ])
    .await?;
    Ok(parse_scan(&out))
}

/// Saved Wi-Fi profiles, excluding the setup hotspot.
pub async fn saved_networks() -> Result<Vec<String>> {
    if !nm() {
        return wpa::saved_networks().await;
    }
    let out = nmcli(&["-t", "-f", "NAME,TYPE", "con", "show"]).await?;
    Ok(parse_saved(&out))
}

/// The UUIDs of the saved Wi-Fi profiles named `name`; see [`wifi_uuids_in`].
async fn wifi_uuids(name: &str) -> Result<Vec<String>> {
    // Refused before NetworkManager is even asked.
    wifi_uuids_in(&[], name)?;
    let out = nmcli(&["-t", "-f", "NAME,UUID,TYPE", "con", "show"]).await?;
    wifi_uuids_in(&parse_profiles(&out), name)
}

async fn delete_uuid(uuid: &str) -> Result<()> {
    nmcli(&["con", "delete", "uuid", uuid]).await.map(|_| ())
}

/// Deletes the saved Wi-Fi network `name`. On NetworkManager only Wi-Fi
/// profiles of exactly that name go, each by UUID; tailvision's own
/// connections and any other kind of profile are refused.
pub async fn forget(name: &str) -> Result<()> {
    if !nm() {
        return wpa::forget(name).await;
    }
    let uuids = wifi_uuids(name).await?;
    if uuids.is_empty() {
        return Err(anyhow!("no saved Wi-Fi network named \"{name}\""));
    }
    let mut first_err = None;
    for u in &uuids {
        if let Err(e) = delete_uuid(u).await {
            first_err.get_or_insert(e);
        }
    }
    first_err.map_or(Ok(()), Err)
}

/// Adds and activates a Wi-Fi network, replacing a saved profile of the
/// same name only once the new one is up.
///
/// On NetworkManager the new profile gets its own UUID and is brought up by
/// it while the old one is still saved. When that works, the old Wi-Fi
/// profiles of that name are deleted by UUID; when it does not (a wrong
/// password), only the new profile is deleted and the old one is left as it
/// was. A name that is reserved or belongs to a profile other than Wi-Fi is
/// refused before anything changes.
pub async fn connect(iface: &str, ssid: &str, psk: &str) -> Result<()> {
    if !nm() {
        return wpa::connect(iface, ssid, psk).await;
    }
    let old = wifi_uuids(ssid).await?;
    let uuid = new_uuid()?;
    let mut args = connect_args(iface, ssid, psk);
    args.extend(["connection.uuid".to_string(), uuid.clone()]);
    nmcli_owned(&args).await?;
    if let Err(e) = nmcli(&["con", "up", "uuid", &uuid]).await {
        if let Err(d) = delete_uuid(&uuid).await {
            tracing::warn!(ssid, "wifi: removing the profile that failed: {d:#}");
        }
        return Err(e);
    }
    for u in &old {
        if let Err(e) = delete_uuid(u).await {
            tracing::warn!(ssid, "wifi: removing the replaced profile: {e:#}");
        }
    }
    Ok(())
}

/// Brings up the setup access point (WPA2 when `psk` is non-empty, open
/// otherwise) with a fixed address and shared DHCP/DNS.
///
/// WPA2/CCMP only and an explicit channel: Broadcom's brcmfmac (Pi Zero W)
/// refuses AP mode with NetworkManager's default WPA+WPA2/TKIP+CCMP mix and
/// fails with "Failed to initialize AP interface".
pub async fn hotspot_up(iface: &str, ssid: &str, psk: &str) -> Result<()> {
    if !nm() {
        return wpa::hotspot_up(iface, ssid, psk).await;
    }
    let changed = lock(&HOTSPOT_IFACE).replace(iface.to_string()).as_deref() != Some(iface);
    if changed {
        let host = lock(&LOCAL_DNS_HOST).clone();
        if let Some(h) = host {
            write_local_dns(&h);
        }
    }
    let _ = nmcli(&["con", "delete", "id", HOTSPOT_CONNECTION]).await;
    let args = hotspot_args(iface, ssid, psk);
    nmcli_owned(&args).await?;
    nmcli(&["con", "up", "id", HOTSPOT_CONNECTION]).await?;
    if needs_psk_pin(psk) {
        pin_psk_only(iface).await;
    }
    Ok(())
}

/// Works around a mismatch that makes every client fail the WPA2 handshake
/// on the Zero W ("wrong password" on phones, reason 17 in wpa_supplicant):
/// NetworkManager 1.52 hands the AP `key_mgmt=WPA-PSK WPA-PSK-SHA256`, so
/// the handshake's RSN element lists both AKMs, but the BCM43430 firmware
/// builds the beacon's RSN element itself (the driver's attempt to install
/// hostapd's element fails with -52) and lists plain PSK only. Clients
/// compare the two and refuse. Restricting the running AP network to
/// WPA-PSK and restarting it makes both sides agree; NetworkManager keeps
/// the connection active across the restart. Done through wpa_supplicant's
/// D-Bus API (the control socket is not reliably there for NM's interface).
async fn pin_psk_only(iface: &str) {
    const BUS: &str = "fi.w1.wpa_supplicant1";
    let busctl = |args: Vec<String>| async move {
        Command::new("busctl")
            .args(&args)
            .output()
            .await
            .map(|o| {
                (
                    o.status.success(),
                    String::from_utf8_lossy(&o.stdout).trim().to_string(),
                    String::from_utf8_lossy(&o.stderr).trim().to_string(),
                )
            })
            .unwrap_or((false, String::new(), "busctl missing".into()))
    };
    // `o "/fi/w1/..."` -> /fi/w1/...
    let path = |out: &str| out.split('"').nth(1).map(str::to_string);
    let s = |x: &str| x.to_string();
    let (_, out, err) = busctl(vec![
        s("call"),
        s(BUS),
        s("/fi/w1/wpa_supplicant1"),
        s(BUS),
        s("GetInterface"),
        s("s"),
        s(iface),
    ])
    .await;
    let Some(ifpath) = path(&out) else {
        tracing::warn!(
            err,
            "hotspot: wpa_supplicant interface not found; cannot pin key_mgmt"
        );
        return;
    };
    // The AP network appears a moment after activation.
    let mut net = None;
    for _ in 0..20 {
        let (_, out, _) = busctl(vec![
            s("get-property"),
            s(BUS),
            ifpath.clone(),
            format!("{BUS}.Interface"),
            s("CurrentNetwork"),
        ])
        .await;
        match path(&out) {
            Some(p) if p != "/" => {
                net = Some(p);
                break;
            }
            _ => tokio::time::sleep(std::time::Duration::from_millis(500)).await,
        }
    }
    let Some(net) = net else {
        tracing::warn!("hotspot: no current supplicant network; cannot pin key_mgmt");
        return;
    };
    let netif = format!("{BUS}.Network");
    let (ok1, _, e1) = busctl(vec![
        s("set-property"),
        s(BUS),
        net.clone(),
        netif.clone(),
        s("Properties"),
        s("a{sv}"),
        s("1"),
        s("key_mgmt"),
        s("s"),
        s("WPA-PSK"),
    ])
    .await;
    let (ok2, _, e2) = busctl(vec![
        s("set-property"),
        s(BUS),
        net.clone(),
        netif.clone(),
        s("Enabled"),
        s("b"),
        s("false"),
    ])
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    let (ok3, _, e3) = busctl(vec![
        s("set-property"),
        s(BUS),
        net,
        netif,
        s("Enabled"),
        s("b"),
        s("true"),
    ])
    .await;
    if ok1 && ok2 && ok3 {
        tracing::info!("hotspot: key_mgmt pinned to WPA-PSK (brcmfmac beacon workaround)");
    } else {
        tracing::warn!(e1, e2, e3, "hotspot: pinning key_mgmt failed");
    }
}

/// Activates a saved network profile (named after its SSID) on the client interface.
pub async fn activate(iface: &str, ssid: &str) -> Result<()> {
    if !nm() {
        return wpa::activate(iface, ssid).await;
    }
    nmcli(&["--wait", "45", "con", "up", "id", ssid])
        .await
        .map(|_| ())
}

/// The server [`internet_reachable`] connects to: Tailscale's login server.
const INTERNET_TARGET: (&str, u16) = ("login.tailscale.com", 443);

// Test seam: a test points `internet_reachable` at a local socket on its own
// thread (tokio tests run on a current-thread runtime), so the wrapper can be
// checked without DNS or an uplink. Not compiled outside tests.
#[cfg(test)]
thread_local! {
    static TEST_INTERNET_TARGET: std::cell::Cell<Option<std::net::SocketAddr>> =
        const { std::cell::Cell::new(None) };
}

/// Can we reach the Internet (DNS and a TCP connection to Tailscale's login server)?
pub async fn internet_reachable() -> bool {
    let timeout = std::time::Duration::from_secs(6);
    #[cfg(test)]
    if let Some(a) = TEST_INTERNET_TARGET.with(|t| t.get()) {
        return internet_reachable_at(a, timeout).await;
    }
    internet_reachable_at(INTERNET_TARGET, timeout).await
}

/// True when a TCP connection to `addr` succeeds within `timeout`.
async fn internet_reachable_at<A: tokio::net::ToSocketAddrs>(
    addr: A,
    timeout: std::time::Duration,
) -> bool {
    tokio::time::timeout(timeout, tokio::net::TcpStream::connect(addr))
        .await
        .is_ok_and(|r| r.is_ok())
}

pub async fn hotspot_down() -> Result<()> {
    if !nm() {
        return wpa::hotspot_down().await;
    }
    let _ = nmcli(&["con", "down", "id", HOTSPOT_CONNECTION]).await;
    Ok(())
}

/// Pi OS keeps Wi-Fi rfkill-blocked until a regulatory domain is set. We may be
/// the only thing that ever sets one, so do it ourselves, once. Best effort.
pub async fn set_country(country: Option<&str>) {
    if !nm() {
        wpa::set_country(country).await;
        radio_on().await;
        return;
    }
    if let Some(cc) = country.filter(|c| valid_country(c)) {
        // raspi-config knows the Pi-specific places to record the country.
        let rc = Command::new("raspi-config")
            .args(["nonint", "do_wifi_country", cc])
            .output()
            .await;
        // Its exit 0 is not proof: under ProtectSystem=strict it can return 0
        // after a partial write. Always set the live regulatory domain too.
        let recorded = rc.as_ref().map(|o| o.status.success()).unwrap_or(false);
        let _ = Command::new("iw").args(["reg", "set", cc]).output().await;
        if recorded {
            tracing::info!(
                country = cc,
                "wifi country recorded via raspi-config, regulatory domain set via iw"
            );
        } else {
            tracing::info!(country = cc, "wifi regulatory domain set via iw only");
        }
    }
    radio_on().await;
}

/// Lifts the soft rfkill block and NetworkManager's own wireless switch.
pub async fn radio_on() {
    let _ = Command::new("rfkill")
        .args(["unblock", "wifi"])
        .output()
        .await;
    if nm() {
        let _ = nmcli(&["radio", "wifi", "on"]).await;
    }
}

/// Whether `-t -f NAME con show` lists a connection called `name`.
fn has_connection(out: &str, name: &str) -> bool {
    out.lines()
        .any(|l| split_terse(l).first().map(String::as_str) == Some(name))
}

/// NetworkManager connection for the debugging USB Ethernet link.
pub const USB_CONNECTION: &str = "tailvision-usb";

/// Hands the device under test an address on the USB Ethernet gadget link
/// (and NAT to the Internet through Wi-Fi). Debugging only: lets the unit
/// reach the target (SSH, ADB) over the cable. Idempotent.
pub async fn ensure_usb_ethernet() {
    if !nm() {
        return wpa::ensure_usb_ethernet().await;
    }
    let existing = nmcli(&["-t", "-f", "NAME", "con", "show"])
        .await
        .unwrap_or_default();
    if !has_connection(&existing, USB_CONNECTION) {
        match nmcli(&[
            "con",
            "add",
            "type",
            "ethernet",
            "ifname",
            "usb0",
            "con-name",
            USB_CONNECTION,
            "connection.autoconnect",
            "yes",
            "ipv4.method",
            "shared",
            "ipv4.addresses",
            "10.42.1.1/24",
            "ipv6.method",
            "disabled",
        ])
        .await
        {
            Ok(_) => tracing::info!("USB Ethernet gadget link configured (10.42.1.1/24)"),
            Err(e) => {
                tracing::warn!(error = %e, "USB Ethernet gadget link");
                return;
            }
        }
    }
    // NetworkManager does not always autoconnect a connection added after the
    // gadget interface appeared, so bring it up explicitly; a failure here
    // (no host on the other end yet) is retried by autoconnect later.
    match nmcli(&["--wait", "20", "con", "up", "id", USB_CONNECTION]).await {
        Ok(_) => tracing::info!("USB Ethernet gadget link up"),
        Err(e) => tracing::info!(error = %e, "USB Ethernet gadget link not up yet"),
    }
}

pub async fn hostname() -> Result<String> {
    let out = Command::new("hostname")
        .output()
        .await
        .context("run hostname")?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// dnsmasq options for the setup hotspot: `<hostname>`, `<hostname>.local`
/// and the OS connectivity-probe names (`web::CAPTIVE_PROBE_HOSTS`) resolve
/// to the unit's hotspot address, so `http://<hostname>/` works there as it
/// does on the tailnet, and the probes reach the setup page: a phone that
/// joins the hotspot opens its "sign in to network" window there. Every
/// other name goes to the real upstream DNS.
pub const LOCAL_DNS_CONF: &str = "/etc/NetworkManager/dnsmasq-shared.d/tailvision.conf";

/// [`LOCAL_DNS_CONF`]; the unit tests' command shim points it into its own
/// temporary directory so a test never writes the host's /etc.
fn local_dns_conf() -> std::path::PathBuf {
    #[cfg(test)]
    if let Some(p) = std::env::var_os(tests::LOCAL_DNS_ENV) {
        return p.into();
    }
    LOCAL_DNS_CONF.into()
}

/// The interface the NM hotspot runs on (`--wifi-iface`), recorded by
/// [`hotspot_up`] so [`write_local_dns`] needs no interface argument.
/// `wlan0` until then, the default `--wifi-iface`.
static HOTSPOT_IFACE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// The hostname of the last [`write_local_dns`], to rewrite the file when
/// the hotspot interface changes.
static LOCAL_DNS_HOST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn hotspot_iface() -> String {
    lock(&HOTSPOT_IFACE)
        .clone()
        .unwrap_or_else(|| "wlan0".to_string())
}

pub fn write_local_dns(hostname: &str) {
    if !nm() {
        return wpa::write_local_dns(hostname);
    }
    if !valid_hostname(hostname) {
        tracing::warn!(hostname, "local DNS config: invalid hostname, not written");
        return;
    }
    *lock(&LOCAL_DNS_HOST) = Some(hostname.to_string());
    let iface = hotspot_iface();
    let text = local_dns_text(hostname, &iface, crate::web::CAPTIVE_PROBE_HOSTS);
    let path = local_dns_conf();
    match std::fs::read_to_string(&path) {
        Ok(cur) if cur == text => return,
        _ => {}
    }
    if let Err(e) = std::fs::write(&path, text) {
        tracing::warn!(error = %e, path = %path.display(), "local DNS config");
    }
}

pub async fn set_hostname(name: &str) -> Result<()> {
    if !valid_hostname(name) {
        return Err(anyhow!("hostname must be letters, digits and hyphens"));
    }
    if !nm() {
        wpa::set_hostname(name).await?;
        write_local_dns(name);
        return Ok(());
    }
    let out = Command::new("hostnamectl")
        .args(["set-hostname", name])
        .output()
        .await
        .context("run hostnamectl")?;
    if !out.status.success() {
        return Err(anyhow!(
            "hostnamectl failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    write_local_dns(name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn internet_reachable_at_true_for_a_listening_socket() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let a = l.local_addr().unwrap();
        assert!(internet_reachable_at(a, std::time::Duration::from_secs(5)).await);
    }

    #[tokio::test]
    async fn internet_reachable_at_false_for_a_closed_port() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let a = l.local_addr().unwrap();
        drop(l);
        assert!(!internet_reachable_at(a, std::time::Duration::from_secs(5)).await);
    }

    #[test]
    fn internet_target_is_the_tailscale_login_server() {
        assert_eq!(INTERNET_TARGET, ("login.tailscale.com", 443));
    }

    #[tokio::test]
    async fn internet_reachable_follows_the_target_socket() {
        // Through the test seam: a listening socket is "online", the same
        // port once closed is not. Pins both constant-result mutants of the
        // wrapper without touching the real network.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let a = l.local_addr().unwrap();
        TEST_INTERNET_TARGET.with(|t| t.set(Some(a)));
        assert!(internet_reachable().await);
        drop(l);
        assert!(!internet_reachable().await);
        TEST_INTERNET_TARGET.with(|t| t.set(None));
    }

    #[tokio::test]
    async fn internet_reachable_at_false_when_the_timeout_expires() {
        // TEST-NET-1 (RFC 5737) never answers; with no route it fails at once.
        // Either way a tiny timeout must report false without hanging.
        let t = std::time::Instant::now();
        assert!(
            !internet_reachable_at(("192.0.2.1", 9), std::time::Duration::from_millis(50)).await
        );
        assert!(t.elapsed() < std::time::Duration::from_secs(3));
    }

    // Test-only checkout lookup: $TAILVISION_TEST_ROOT, else CARGO_MANIFEST_DIR.
    fn fx_read(name: &str) -> String {
        let root = match std::env::var_os("TAILVISION_TEST_ROOT") {
            Some(v) if !v.is_empty() => std::path::PathBuf::from(v),
            _ => std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        };
        let p = root.join("tests/fixtures/nmcli").join(name);
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    macro_rules! fx {
        ($f:literal) => {
            fx_read($f).as_str()
        };
    }

    fn dev_status_for(iface: &str, out: &str) -> WifiStatus {
        parse_wifi_status(out, iface)
    }

    #[test]
    fn dev_status_fixture() {
        let s = dev_status_for("wlan0", fx!("dev_status.txt"));
        assert_eq!(s.state, "connected");
        assert_eq!(s.connection.as_deref(), Some("SSID-A"));
        assert!(!s.is_hotspot());
        let s = dev_status_for("p2p-dev-wlan0", fx!("dev_status.txt"));
        assert_eq!((s.state.as_str(), s.connection), ("disconnected", None));
        let s = dev_status_for("vethXXXXXXX", fx!("dev_status.txt"));
        assert_eq!(s.state, "unmanaged");
        let s = dev_status_for("wlan1", fx!("dev_status.txt"));
        assert_eq!(s.state, "missing");
    }

    #[test]
    fn dev_status_edge_cases() {
        let out = "eth0:ethernet:connected:Wired\nwlan1:wifi:connected:x\n";
        assert_eq!(dev_status_for("wlan0", out).state, "missing");
        let out = "eth0:ethernet:connected:Wired\nwlan0:wifi:unavailable:\n";
        let s = dev_status_for("wlan0", out);
        assert_eq!((s.state.as_str(), s.connection), ("unavailable", None));
        let s = dev_status_for("wlan0", "wlan0:wifi:unmanaged:\n");
        assert_eq!(s.state, "unmanaged");
        let s = dev_status_for("wlan0", "wlan0:wifi:connected:Home\\:Net\\\\\n");
        assert_eq!(s.connection.as_deref(), Some("Home:Net\\"));
        let s = dev_status_for("wlan0", "wlan0:wifi:connected:tailvision-hotspot\n");
        assert!(s.is_hotspot());
        assert_eq!(dev_status_for("wlan0", "").state, "missing");
    }

    #[test]
    fn ip4_address_cases() {
        assert_eq!(
            parse_ip4(fx!("dev_show_ip4.txt")).as_deref(),
            Some("192.0.2.42")
        );
        let multi = "IP4.ADDRESS[1]:192.0.2.42/24\nIP4.ADDRESS[2]:198.51.100.7/16\n";
        assert_eq!(parse_ip4(multi).as_deref(), Some("192.0.2.42"));
        assert_eq!(parse_ip4(""), None);
        assert_eq!(
            parse_ip4("IP4.ADDRESS[1]:10.0.0.9\n").as_deref(),
            Some("10.0.0.9")
        );
    }

    #[test]
    fn any_online_cases() {
        assert!(parse_any_online(fx!("dev_status.txt")));
        // Only loopback, tun, bridges-externally... wifi and ethernet down.
        assert!(!parse_any_online(
            "wlan0:wifi:unavailable:\nlo:loopback:connected (externally):lo\n\
             tailscale0:tun:connected:tailscale0\neth0:ethernet:unmanaged:\n"
        ));
        assert!(!parse_any_online(
            "wlan0:wifi:connected:tailvision-hotspot\n"
        ));
        assert!(!parse_any_online(
            "usb0:ethernet:connected:tailvision-usb\n"
        ));
        assert!(parse_any_online(
            "usb0:ethernet:connected:tailvision-usb\nwlan0:wifi:connected:Home\\:Net\n"
        ));
        assert!(!parse_any_online(""));
    }

    #[test]
    fn wifi_list_fixture() {
        let aps = parse_scan(fx!("wifi_list.txt"));
        assert_eq!(
            aps,
            vec![AccessPoint {
                ssid: "SSID-A".into(),
                signal: 100,
                security: "WPA2".into()
            }]
        );
    }

    #[test]
    fn wifi_list_edge_cases() {
        let out = "Home\\:Net:50:WPA2\nBack\\\\slash:60:WPA2 WPA3\n:90:WPA2\n\
                   Dup:30:WPA2\nDup:70:WPA2\nDup:40:WPA2\nOpen:20:\n";
        let aps = parse_scan(out);
        let names: Vec<_> = aps.iter().map(|a| a.ssid.as_str()).collect();
        assert_eq!(names, ["Dup", "Back\\slash", "Home:Net", "Open"]);
        assert_eq!(aps[0].signal, 70);
        assert_eq!(aps[1].security, "WPA2 WPA3");
        assert_eq!(aps[3].security, "");
        assert!(parse_scan("").is_empty());
        assert!(parse_scan(":80:WPA2\n").is_empty());
    }

    #[test]
    fn saved_networks_cases() {
        assert_eq!(
            parse_saved(fx!("con_show_name_type.txt")),
            ["SSID-A", "preconfigured"]
        );
        let out = "Cafe\\: 5G:802-11-wireless\ntailvision-hotspot:802-11-wireless\n\
                   Back\\\\:802-11-wireless\nWired:802-3-ethernet\n";
        assert_eq!(parse_saved(out), ["Cafe: 5G", "Back\\"]);
        assert!(parse_saved("").is_empty());
    }

    #[test]
    fn has_connection_cases() {
        assert!(has_connection(fx!("con_show_name.txt"), "SSID-A"));
        assert!(!has_connection(fx!("con_show_name.txt"), USB_CONNECTION));
        let out = "Wired\ntailvision-usb\n";
        assert!(has_connection(out, USB_CONNECTION));
        assert!(!has_connection("tailvision-usb2\n", USB_CONNECTION));
        assert!(!has_connection("", USB_CONNECTION));
        // Names with ':' or '\\' are escaped in terse output.
        assert!(has_connection("a\\:b\nc\\\\d\n", "a:b"));
        assert!(has_connection("a\\:b\nc\\\\d\n", "c\\d"));
        assert!(!has_connection("a\\:b\n", "a\\:b"));
    }

    #[test]
    fn terse_split_handles_escaped_colons() {
        assert_eq!(
            split_terse("wlan0:wifi:connected:Home\\:Net"),
            vec!["wlan0", "wifi", "connected", "Home:Net"]
        );
        assert_eq!(
            split_terse("IP4.ADDRESS[1]:10.0.0.5/24"),
            vec!["IP4.ADDRESS[1]", "10.0.0.5/24"]
        );
        assert_eq!(split_terse(""), vec![""]);
    }

    #[test]
    fn terse_split_edge_cases() {
        // Escaped backslash and a literal colon next to a separator.
        assert_eq!(split_terse("a\\\\b:c"), vec!["a\\b", "c"]);
        assert_eq!(split_terse("a\\::b"), vec!["a:", "b"]);
        // Empty fields are kept (hidden SSID, no connection).
        assert_eq!(split_terse(":::"), vec!["", "", "", ""]);
        assert_eq!(
            split_terse("wlan0:wifi:disconnected:"),
            vec!["wlan0", "wifi", "disconnected", ""]
        );
        // A trailing lone backslash is dropped, not a panic.
        assert_eq!(split_terse("ab\\"), vec!["ab"]);
        // Several escaped colons in one SSID (BSSID-like names), non-ASCII.
        assert_eq!(
            split_terse("aa\\:bb\\:cc:77:WPA2"),
            vec!["aa:bb:cc", "77", "WPA2"]
        );
        assert_eq!(split_terse("caf\u{e9}:5"), vec!["caf\u{e9}", "5"]);
    }

    #[test]
    fn terse_scan_line_fields() {
        // The shape `scan` parses: SSID,SIGNAL,SECURITY.
        let f = split_terse("My\\:AP:81:WPA2 WPA3");
        assert_eq!(f, vec!["My:AP", "81", "WPA2 WPA3"]);
        assert_eq!(f[1].parse::<u8>().unwrap_or(0), 81);
        // Non-numeric, empty and out-of-range signals fall back to 0 in `scan`.
        for bad in ["", "x", "-5", "300", "4.5"] {
            assert_eq!(bad.parse::<u8>().unwrap_or(0), 0, "{bad:?}");
        }
        // A hidden network has an empty SSID: `scan` skips such lines.
        assert!(split_terse(":55:WPA2")[0].is_empty());
    }

    #[test]
    fn hotspot_detection() {
        let mut st = WifiStatus::default();
        assert_eq!(st.state, "");
        assert!(!st.is_hotspot());
        st.connection = Some("Home".into());
        assert!(!st.is_hotspot());
        st.connection = Some(HOTSPOT_CONNECTION.into());
        assert!(st.is_hotspot());
        st.connection = Some("tailvision-hotspot2".into());
        assert!(!st.is_hotspot());
    }

    #[test]
    fn connection_names_are_distinct() {
        // `any_online` must be able to tell these apart from a real uplink.
        assert_ne!(HOTSPOT_CONNECTION, USB_CONNECTION);
    }

    #[tokio::test]
    async fn set_hostname_rejects_invalid_names() {
        let long = "a".repeat(64);
        for bad in [
            "",
            "-a",
            "a-",
            "a b",
            "a_b",
            "a.b",
            "h\u{e9}",
            long.as_str(),
        ] {
            assert!(set_hostname(bad).await.is_err(), "{bad:?}");
        }
    }

    const DEV_STATUS: &str = "lo:loopback:connected (externally):lo\n\
wlan0:wifi:connected:Home\\:Net\n\
usb0:ethernet:connected:tailvision-usb\n\
p2p-dev-wlan0:wifi-p2p:disconnected:\n";

    #[test]
    fn status_parses_escaped_connection_name() {
        let st = parse_wifi_status(DEV_STATUS, "wlan0");
        assert_eq!(st.state, "connected");
        assert_eq!(st.connection.as_deref(), Some("Home:Net"));
        assert!(!st.is_hotspot());
    }

    #[test]
    fn status_missing_disconnected_and_short_lines() {
        assert_eq!(parse_wifi_status("", "wlan0").state, "missing");
        // Short or garbage lines must not panic or match.
        assert_eq!(
            parse_wifi_status("wlan0\nwlan0:wifi\n\n::", "wlan0").state,
            "missing"
        );
        let st = parse_wifi_status("wlan0:wifi:disconnected:\n", "wlan0");
        assert_eq!(st.state, "disconnected");
        assert_eq!(st.connection, None);
        let st = parse_wifi_status("wlan0:wifi:connected:tailvision-hotspot\n", "wlan0");
        assert!(st.is_hotspot());
        // A prefix of the interface name is not a match.
        assert_eq!(
            parse_wifi_status("wlan01:wifi:connected:X\n", "wlan0").state,
            "missing"
        );
    }

    #[test]
    fn ip4_first_address_without_prefix() {
        assert_eq!(
            parse_ip4("IP4.ADDRESS[1]:192.168.1.7/24\nIP4.ADDRESS[2]:10.0.0.2/8\n"),
            Some("192.168.1.7".into())
        );
        assert_eq!(parse_ip4(""), None);
        assert_eq!(parse_ip4("IP4.ADDRESS[1]\n"), None);
    }

    #[test]
    fn ip4_empty_value_is_not_an_address() {
        // Fault: `IP4.ADDRESS[1]:` used to give Some("") and show a blank IP.
        assert_eq!(parse_ip4("IP4.ADDRESS[1]:\n"), None);
        assert_eq!(
            parse_ip4("IP4.ADDRESS[1]:\nIP4.ADDRESS[2]:10.1.1.1/24\n"),
            Some("10.1.1.1".into())
        );
    }

    #[test]
    fn online_ignores_loopback_hotspot_usb_and_unconnected() {
        // Home Wi-Fi is up in DEV_STATUS.
        assert!(parse_any_online(DEV_STATUS));
        let only_non_uplinks = "lo:loopback:connected:lo\n\
wlan0:wifi:connected:tailvision-hotspot\n\
usb0:ethernet:connected:tailvision-usb\n\
tun0:tun:connected:vpn\n\
eth0:ethernet:disconnected:\n\
eth1:ethernet:connecting (getting IP configuration):Wired\n\
short:line\n";
        assert!(!parse_any_online(only_non_uplinks));
        assert!(!parse_any_online(""));
        assert!(parse_any_online(
            "eth0:ethernet:connected:Wired connection 1\n"
        ));
    }

    #[test]
    fn scan_dedups_keeps_strongest_and_sorts() {
        let out = "Cafe:40:WPA2\nHome:70:WPA2\nCafe:65:WPA2\nHome:20:WPA2\nOpen:30:\n";
        let aps = parse_scan(out);
        let got: Vec<_> = aps.iter().map(|a| (a.ssid.as_str(), a.signal)).collect();
        assert_eq!(got, vec![("Home", 70), ("Cafe", 65), ("Open", 30)]);
    }

    #[test]
    fn scan_hidden_and_short_lines_are_dropped() {
        let out = ":88:WPA2\n:::\nonly\nname:50\n\nGood:51:WPA2\n";
        let aps = parse_scan(out);
        assert_eq!(aps.len(), 1);
        assert_eq!(aps[0].ssid, "Good");
    }

    #[test]
    fn scan_escapes_and_security_strings() {
        let out = "a\\:b\\\\c:77:WPA1 WPA2\nEnt:60:WPA2 802.1X\nNew:55:WPA3 SAE\nOld:45:--\nNaN:xx:WPA2\n";
        let aps = parse_scan(out);
        let by = |n: &str| aps.iter().find(|a| a.ssid == n).unwrap().clone();
        assert_eq!(by("a:b\\c").security, "WPA1 WPA2");
        assert_eq!(by("a:b\\c").signal, 77);
        assert_eq!(by("Ent").security, "WPA2 802.1X");
        assert_eq!(by("New").security, "WPA3 SAE");
        assert_eq!(by("Old").security, "--");
        // Non-numeric signal becomes 0, the entry stays, last in the order.
        assert_eq!(by("NaN").signal, 0);
        assert_eq!(aps.last().unwrap().ssid, "NaN");
    }

    #[test]
    fn saved_lists_only_wifi_without_hotspot() {
        let out = "Home:802-11-wireless\n\
tailvision-hotspot:802-11-wireless\n\
Wired connection 1:802-3-ethernet\n\
tailvision-usb:802-3-ethernet\n\
Cafe\\:Guest:802-11-wireless\n\
lo:loopback\n\
broken\n";
        assert_eq!(parse_saved(out), vec!["Home", "Cafe:Guest"]);
        assert!(parse_saved("").is_empty());
    }

    #[test]
    fn saved_lists_each_name_once() {
        let out = "Home:802-11-wireless\nCafe:802-11-wireless\nHome:802-11-wireless\n";
        assert_eq!(parse_saved(out), ["Home", "Cafe"]);
    }

    #[test]
    fn profiles_parse_escaped_names_and_drop_short_lines() {
        let out = "Cafe\\:Guest:aaaa-1:802-11-wireless\n\
Wired connection 1:bbbb-2:802-3-ethernet\n\
no-uuid::802-11-wireless\n\
broken:cccc-3\n\n";
        let p = parse_profiles(out);
        assert_eq!(
            p,
            [
                Profile {
                    name: "Cafe:Guest".into(),
                    uuid: "aaaa-1".into(),
                    kind: WIFI_TYPE.into()
                },
                Profile {
                    name: "Wired connection 1".into(),
                    uuid: "bbbb-2".into(),
                    kind: "802-3-ethernet".into()
                },
            ]
        );
        assert!(parse_profiles("").is_empty());
    }

    #[test]
    fn wifi_uuids_refuse_reserved_and_non_wifi_names() {
        let p = parse_profiles(
            "Home:u1:802-11-wireless\nHome:u2:802-11-wireless\n\
Wired connection 1:u3:802-3-ethernet\nOffice:u4:vpn\nOffice:u5:802-11-wireless\n\
tailvision-hotspot:u6:802-11-wireless\n",
        );
        assert_eq!(wifi_uuids_in(&p, "Home").unwrap(), ["u1", "u2"]);
        assert!(wifi_uuids_in(&p, "Nowhere").unwrap().is_empty());
        // Exact, as NetworkManager matches names.
        assert!(wifi_uuids_in(&p, "home").unwrap().is_empty());
        for bad in ["Wired connection 1", "Office"] {
            let e = wifi_uuids_in(&p, bad).unwrap_err().to_string();
            assert!(e.contains("not a Wi-Fi network"), "{e}");
        }
        for bad in [
            HOTSPOT_CONNECTION,
            USB_CONNECTION,
            "TAILVISION-HOTSPOT",
            "Tailvision-Usb",
        ] {
            assert!(reserved_connection(bad), "{bad}");
            let e = wifi_uuids_in(&[], bad).unwrap_err().to_string();
            assert!(e.contains("reserved"), "{e}");
        }
        assert!(!reserved_connection("tailvision-usb2"));
        assert!(!reserved_connection(""));
    }

    #[test]
    fn uuids_are_version_4_and_distinct() {
        assert_eq!(
            format_uuid([0xff; 16]),
            "ffffffff-ffff-4fff-bfff-ffffffffffff"
        );
        assert_eq!(format_uuid([0; 16]), "00000000-0000-4000-8000-000000000000");
        let a = new_uuid().unwrap();
        assert_eq!(a.len(), 36);
        assert_ne!(a, new_uuid().unwrap());
    }

    #[test]
    fn connect_args_keep_ssid_whole_and_psk_only_with_secret() {
        let ssid = "My Net: \"x\" --foo";
        let a = connect_args("wlan0", ssid, "hunter2pw");
        assert_eq!(a.iter().filter(|x| *x == ssid).count(), 2); // con-name, ssid
        assert_eq!(a.iter().filter(|x| x.contains("hunter2pw")).count(), 1);
        let i = a.iter().position(|x| x == "wifi-sec.psk").unwrap();
        assert_eq!(a[i + 1], "hunter2pw");
        assert_eq!(a.last().unwrap(), "hunter2pw");
        let open = connect_args("wlan0", ssid, "");
        assert!(!open.iter().any(|x| x.starts_with("wifi-sec")));
        assert_eq!(open[..2], ["con", "add"]);
    }

    #[test]
    fn hotspot_args_wpa2_only_and_open() {
        let a = hotspot_args("wlan0", "tv setup", "secretpass");
        assert_eq!(a.iter().filter(|x| x.contains("secretpass")).count(), 1);
        let pos = |k: &str| a.iter().position(|x| x == k).unwrap();
        assert_eq!(a[pos("ssid") + 1], "tv setup");
        assert_eq!(a[pos("wifi-sec.pmf") + 1], "disable");
        assert_eq!(a[pos("wifi-sec.pairwise") + 1], "ccmp");
        assert_eq!(a[pos("ipv4.addresses") + 1], "10.42.0.1/24");
        assert_eq!(a[pos("con-name") + 1], HOTSPOT_CONNECTION);
        let open = hotspot_args("wlan0", "tv setup", "");
        assert!(!open.iter().any(|x| x.starts_with("wifi-sec")));
    }

    #[test]
    fn country_and_hostname_validation() {
        for ok in ["JP", "us", "GB"] {
            assert!(valid_country(ok), "{ok}");
        }
        // Fault: any string used to reach raspi-config / iw (e.g. an option).
        for bad in ["", "J", "JPN", "-h", "--x", "J1", "\u{e9}\u{e9}"] {
            assert!(!valid_country(bad), "{bad:?}");
        }
        assert!(valid_hostname("tailvision-01"));
        assert!(valid_hostname(&"a".repeat(63)));
        assert!(!valid_hostname("a\nb"));
        assert!(!valid_hostname("a.local"));
    }

    #[test]
    fn local_dns_text_lists_hostname_and_probes() {
        let t = local_dns_text(
            "tv1",
            "wlan0",
            &["captive.apple.com", "connectivitycheck.gstatic.com"],
        );
        let lines: Vec<&str> = t.lines().collect();
        assert!(lines[0].starts_with('#'));
        assert_eq!(
            &lines[1..],
            [
                "interface-name=tv1,wlan0",
                "interface-name=tv1.local,wlan0",
                "interface-name=captive.apple.com,wlan0",
                "interface-name=connectivitycheck.gstatic.com,wlan0",
            ]
        );
        assert!(t.ends_with('\n'));
    }

    #[test]
    fn connect_args_psk_tail_is_exact() {
        let open = connect_args("wlan0", "S", "");
        assert_eq!(open.len(), 14);
        assert_eq!(open.last().unwrap(), "2");
        let sec = connect_args("wlan0", "S", "pw");
        assert_eq!(sec[..14], open[..]);
        assert_eq!(
            sec[14..],
            ["wifi-sec.key-mgmt", "wpa-psk", "wifi-sec.psk", "pw"]
        );
    }

    #[test]
    fn hotspot_args_secured_tail_and_open_length() {
        let open = hotspot_args("wlan0", "S", "");
        assert_eq!(open.last().unwrap(), "disabled");
        let sec = hotspot_args("wlan0", "S", "password1");
        assert_eq!(sec[..open.len()], open[..]);
        assert_eq!(
            sec[open.len()..],
            [
                "wifi-sec.key-mgmt",
                "wpa-psk",
                "wifi-sec.proto",
                "rsn",
                "wifi-sec.pairwise",
                "ccmp",
                "wifi-sec.group",
                "ccmp",
                "wifi-sec.pmf",
                "disable",
                "wifi-sec.psk",
                "password1",
            ]
        );
    }

    #[test]
    fn only_a_password_pins_the_hotspot() {
        assert!(!needs_psk_pin(""));
        assert!(needs_psk_pin("x"));
        assert!(needs_psk_pin("password1"));
    }

    #[test]
    fn hostname_length_and_hyphen_boundaries() {
        assert!(valid_hostname("a"));
        assert!(valid_hostname("a-b"));
        assert!(valid_hostname(&"a".repeat(63)));
        assert!(!valid_hostname(&"a".repeat(64)));
        assert!(!valid_hostname(""));
        assert!(!valid_hostname("-a"));
        assert!(!valid_hostname("a-"));
        assert!(valid_hostname("A9"));
        assert!(!valid_hostname("a b"));
    }

    #[test]
    fn scan_equal_signal_keeps_the_first_entry() {
        let aps = parse_scan("Home:40:WPA2\nHome:80:WPA2 WPA3\n:55:WPA2\nCafe:20:\nHome:80:WPA3\n");
        let ssids: Vec<&str> = aps.iter().map(|a| a.ssid.as_str()).collect();
        assert_eq!(ssids, ["Home", "Cafe"]);
        assert_eq!(aps[0].signal, 80);
        assert_eq!(aps[0].security, "WPA2 WPA3");
    }

    #[test]
    fn local_dns_text_uses_the_hotspot_interface() {
        let t = local_dns_text("tv1", "wlan1", &["captive.apple.com"]);
        let names: Vec<&str> = t.lines().skip(1).collect();
        assert_eq!(names.len(), 3);
        assert!(names.iter().all(|l| l.ends_with(",wlan1")), "{t}");
        assert!(!t.contains("wlan0"), "{t}");
    }

    // ------------------------------------------------------- command shim
    //
    // The async wrappers run nmcli, busctl, hostname, hostnamectl,
    // raspi-config, iw and rfkill from PATH, and `nm()` caches what it found
    // there once per process. So each shimmed test re-runs this test binary
    // as a child limited to that one test, with PATH set to a fresh temporary
    // directory of fake commands only (shell scripts using builtins that log
    // their argv and print canned output). No real command can run in the
    // child, and the parent's PATH is never changed. The parent removes the
    // directory when the child is done.

    /// Set in the child: the shim directory.
    const SHIM_ENV: &str = "TAILVISION_NETMGR_SHIM";
    /// Read by [`local_dns_conf`]: where the child's write_local_dns writes.
    pub(super) const LOCAL_DNS_ENV: &str = "TAILVISION_NETMGR_SHIM_DNS_CONF";

    /// Removes the shim directory when the parent test ends, pass or fail.
    struct ShimDir(std::path::PathBuf);

    impl Drop for ShimDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// One fake command: it appends `name|arg1|arg2...` to the log, sets
    /// `$MODE` from the `mode` file (see [`set_mode`]) and `$D` to the shim
    /// directory, then runs `body` (shell; prints the canned output).
    fn shim_script(dir: &std::path::Path, name: &str, body: &str) -> String {
        let d = dir.display();
        format!(
            "#!/bin/sh\nD='{d}'\n\
             {{ printf '%s' '{name}'; [ $# -gt 0 ] && printf '|%s' \"$@\"; printf '\\n'; }} >> \"$D/log\"\n\
             MODE=; [ -f \"$D/mode\" ] && read -r MODE < \"$D/mode\"\n\
             {body}\n"
        )
    }

    /// Runs `body` in a child process whose PATH holds only the fake
    /// `commands` (name, shell body). `name` is the calling test's own name.
    fn shimmed<F, Fut>(name: &str, commands: &[(&str, &str)], body: F)
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        if std::env::var_os(SHIM_ENV).is_some() {
            // Every child also checks the NetworkManager probe itself.
            let has_nmcli = commands.iter().any(|(c, _)| *c == "nmcli");
            assert_eq!(nm(), has_nmcli, "nm() follows nmcli on PATH");
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(body());
            return;
        }
        use std::os::unix::fs::PermissionsExt;
        sweep_dead_shim_dirs();
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = ShimDir(
            std::env::temp_dir().join(format!("tv-netmgr-shim-{}-{n}", std::process::id())),
        );
        let bin = dir.0.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for (cmd, script) in commands {
            let p = bin.join(cmd);
            std::fs::write(&p, shim_script(&dir.0, cmd, script)).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // `module_path!()` is `tailvision::netmgr::tests`; libtest names the
        // test without the crate.
        let module = module_path!().split_once("::").unwrap().1;
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("{module}::{name}"), "--test-threads=1"])
            .env("PATH", &bin)
            .env(SHIM_ENV, &dir.0)
            .env(LOCAL_DNS_ENV, dir.0.join("dns.conf"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains(" 1 passed;"),
            "shimmed child {name} failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Removes shim directories of test processes that were killed before
    /// they could clean up (cargo-mutants ends a timed-out run that way).
    fn sweep_dead_shim_dirs() {
        let Ok(dir) = std::fs::read_dir(std::env::temp_dir()) else {
            return;
        };
        for e in dir.flatten() {
            let name = e.file_name();
            let Some(pid) = name
                .to_str()
                .and_then(|n| n.strip_prefix("tv-netmgr-shim-"))
                .and_then(|rest| rest.split('-').next())
                .and_then(|pid| pid.parse::<u32>().ok())
            else {
                continue;
            };
            if !std::path::Path::new(&format!("/proc/{pid}")).exists() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }

    fn shim_dir() -> std::path::PathBuf {
        std::env::var_os(SHIM_ENV).unwrap().into()
    }

    /// The commands run since the last call, one `name|arg|...` per run.
    fn take_calls() -> Vec<String> {
        let log = shim_dir().join("log");
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&log);
        text.lines().map(str::to_string).collect()
    }

    /// Sets `$MODE` for the fake commands' next runs.
    fn set_mode(mode: &str) {
        std::fs::write(shim_dir().join("mode"), format!("{mode}\n")).unwrap();
    }

    /// `prog|a|b|...` as [`take_calls`] lists it.
    fn call(prog: &str, args: &[&str]) -> String {
        std::iter::once(prog)
            .chain(args.iter().copied())
            .collect::<Vec<_>>()
            .join("|")
    }

    /// Captures the `tracing` output of the current thread until dropped.
    struct Logs {
        buf: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
        _guard: tracing::subscriber::DefaultGuard,
    }

    struct LogWriter(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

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
            let buf = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let w = buf.clone();
            let sub = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::INFO)
                .with_writer(move || LogWriter(w.clone()))
                .finish();
            Logs {
                buf,
                _guard: tracing::subscriber::set_default(sub),
            }
        }

        /// Everything logged since the last call.
        fn take(&self) -> String {
            String::from_utf8(std::mem::take(&mut *self.buf.lock().unwrap())).unwrap()
        }
    }

    const DEV_STATUS_ARGS: [&str; 5] =
        ["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "dev", "status"];

    #[test]
    fn shim_nm_is_true_with_nmcli_on_path() {
        shimmed(
            "shim_nm_is_true_with_nmcli_on_path",
            &[("nmcli", "")],
            || async {
                assert!(nm());
                assert!(take_calls().is_empty(), "nm() only looks, it runs nothing");
            },
        );
    }

    #[test]
    fn shim_nm_is_false_without_nmcli_and_set_country_goes_to_wpa() {
        shimmed(
            "shim_nm_is_false_without_nmcli_and_set_country_goes_to_wpa",
            &[
                ("iw", ""),
                ("rfkill", ""),
                ("raspi-config", ""),
                ("wpa_cli", "printf 'PONG\\n'"),
                ("udhcpc", ""),
                ("hostname", "printf 'unit-7\\n'"),
            ],
            || async {
                assert!(!nm());
                // The wpa backend starts its client through its own commands
                // (which ones is wpa.rs's business; `tvshim0` matches no real
                // process). NetworkManager's path would run none.
                let _ = ensure_client("tvshim0").await;
                let calls = take_calls();
                assert!(
                    !calls.is_empty(),
                    "ensure_client must reach the wpa backend"
                );
                // The buildroot path: iw (via wpa) and rfkill, never raspi-config.
                set_country(Some("JP")).await;
                assert_eq!(
                    take_calls(),
                    [
                        call("iw", &["reg", "set", "JP"]),
                        call("rfkill", &["unblock", "wifi"])
                    ]
                );
            },
        );
    }

    #[test]
    fn shim_wifi_status_reads_state_then_address() {
        let nmcli = r#"case "$MODE:$*" in
fail:*) printf 'Error: NetworkManager is not running.\n' >&2; exit 8 ;;
*:"-t -f DEVICE,TYPE,STATE,CONNECTION dev status")
  [ "$MODE" = down ] && { printf 'wlan0:wifi:disconnected:\n'; exit 0; }
  printf 'lo:loopback:connected (externally):lo\nwlan0:wifi:connected:Home\\:Net\n' ;;
noip:*) exit 10 ;;
*:"-t -f IP4.ADDRESS dev show wlan0") printf 'IP4.ADDRESS[1]:192.168.1.23/24\n' ;;
*) exit 2 ;;
esac"#;
        shimmed(
            "shim_wifi_status_reads_state_then_address",
            &[("nmcli", nmcli)],
            || async {
                let show = call(
                    "nmcli",
                    &["-t", "-f", "IP4.ADDRESS", "dev", "show", "wlan0"],
                );
                let st = wifi_status("wlan0").await.unwrap();
                assert_eq!(st.state, "connected");
                assert_eq!(st.connection.as_deref(), Some("Home:Net"));
                assert_eq!(st.ip.as_deref(), Some("192.168.1.23"));
                assert_eq!(
                    take_calls(),
                    [call("nmcli", &DEV_STATUS_ARGS), show.clone()]
                );

                set_mode("down");
                let st = wifi_status("wlan0").await.unwrap();
                assert_eq!(st.state, "disconnected");
                assert_eq!((st.connection, st.ip), (None, None));
                assert_eq!(take_calls(), [call("nmcli", &DEV_STATUS_ARGS)]);

                // A failing address lookup leaves the address empty, not the call.
                set_mode("noip");
                let st = wifi_status("wlan0").await.unwrap();
                assert_eq!(st.state, "connected");
                assert_eq!(st.ip, None);
                assert_eq!(take_calls(), [call("nmcli", &DEV_STATUS_ARGS), show]);

                set_mode("fail");
                let e = wifi_status("wlan0").await.unwrap_err().to_string();
                assert_eq!(e, "nmcli -t failed: Error: NetworkManager is not running.");
            },
        );
    }

    #[test]
    fn shim_any_online_parses_dev_status() {
        let nmcli = r#"case "$MODE" in
up) printf 'wlan0:wifi:connected:Home\n' ;;
hotspot) printf 'wlan0:wifi:connected:tailvision-hotspot\n' ;;
*) printf 'boom\n' >&2; exit 1 ;;
esac"#;
        shimmed(
            "shim_any_online_parses_dev_status",
            &[("nmcli", nmcli)],
            || async {
                set_mode("up");
                assert!(any_online().await.unwrap());
                assert_eq!(take_calls(), [call("nmcli", &DEV_STATUS_ARGS)]);
                set_mode("hotspot");
                assert!(!any_online().await.unwrap());
                set_mode("fail");
                assert!(any_online().await.is_err());
            },
        );
    }

    #[test]
    fn shim_scan_saved_and_activate() {
        let nmcli = r#"[ "$MODE" = fail ] && { printf 'boom\n' >&2; exit 4; }
case "$1" in
-t) case "$3" in
    SSID,SIGNAL,SECURITY) printf 'Cafe:20:\nHome:80:WPA2\n:90:WPA2\n' ;;
    NAME,TYPE) printf 'Home:802-11-wireless\ntailvision-hotspot:802-11-wireless\nWired:802-3-ethernet\n' ;;
    esac ;;
esac"#;
        shimmed(
            "shim_scan_saved_and_activate",
            &[("nmcli", nmcli)],
            || async {
                ensure_client("wlan0").await.unwrap();
                assert!(
                    take_calls().is_empty(),
                    "NetworkManager runs its own client"
                );

                let aps = scan("wlan0").await.unwrap();
                let ssids: Vec<&str> = aps.iter().map(|a| a.ssid.as_str()).collect();
                assert_eq!(ssids, ["Home", "Cafe"]);
                let scan_args = [
                    "-t",
                    "-f",
                    "SSID,SIGNAL,SECURITY",
                    "dev",
                    "wifi",
                    "list",
                    "ifname",
                    "wlan0",
                    "--rescan",
                    "yes",
                ];
                assert_eq!(take_calls(), [call("nmcli", &scan_args)]);

                assert_eq!(saved_networks().await.unwrap(), ["Home"]);
                assert_eq!(
                    take_calls(),
                    [call("nmcli", &["-t", "-f", "NAME,TYPE", "con", "show"])]
                );

                activate("wlan0", "Home Net").await.unwrap();
                assert_eq!(
                    take_calls(),
                    [call(
                        "nmcli",
                        &["--wait", "45", "con", "up", "id", "Home Net"]
                    )]
                );

                set_mode("fail");
                assert!(scan("wlan0").await.is_err());
                assert!(saved_networks().await.is_err());
                let e = activate("wlan0", "Home").await.unwrap_err().to_string();
                assert_eq!(e, "nmcli --wait failed: boom");
            },
        );
    }

    /// A stateful fake nmcli over `$D/profiles` (`NAME:UUID:TYPE` lines, as
    /// `nmcli -t -f NAME,UUID,TYPE con show` prints them): `con add` appends
    /// a Wi-Fi profile with the given con-name and connection.uuid, `con
    /// delete uuid <u>` removes it, `con delete id ...` fails loudly. `$MODE`
    /// `addfail`, `upfail` and `listfail` fail those steps.
    const PROFILES_NMCLI: &str = r#"P="$D/profiles"
case "$MODE:$*" in
listfail:"-t -f NAME,UUID,TYPE con show") printf 'nm down\n' >&2; exit 8 ;;
*:"-t -f NAME,UUID,TYPE con show") while IFS= read -r l; do printf '%s\n' "$l"; done < "$P" ;;
addfail:"con add "*) printf 'bad psk\n' >&2; exit 2 ;;
*:"con add "*) name=; uuid=; prev=
  for a; do case "$prev" in con-name) name=$a ;; connection.uuid) uuid=$a ;; esac; prev=$a; done
  printf '%s:%s:802-11-wireless\n' "$name" "$uuid" >> "$P" ;;
upfail:"con up "*) printf 'no secrets\n' >&2; exit 4 ;;
*:"con up "*) ;;
*:"con delete uuid "*) : > "$P.new"
  while IFS= read -r l; do case "$l" in *":$4:"*) ;; *) printf '%s\n' "$l" >> "$P.new" ;; esac; done < "$P"
  while IFS= read -r l; do printf '%s\n' "$l"; done < "$P.new" > "$P" ;;
*:"con delete "*) printf 'delete by %s refused by the fake\n' "$3" >&2; exit 9 ;;
*) exit 2 ;;
esac"#;

    const PROFILES_SHOW: [&str; 5] = ["-t", "-f", "NAME,UUID,TYPE", "con", "show"];

    /// The profiles a unit starts with in the connect/forget shim tests.
    const START_PROFILES: &str = "Home:11111111-1111-4111-8111-111111111111:802-11-wireless\n\
Wired connection 1:22222222-2222-4222-8222-222222222222:802-3-ethernet\n\
tailvision-usb:33333333-3333-4333-8333-333333333333:802-3-ethernet\n\
tailvision-hotspot:44444444-4444-4444-8444-444444444444:802-11-wireless\n\
Cafe:55555555-5555-4555-8555-555555555555:802-11-wireless\n";

    const HOME_OLD: &str = "11111111-1111-4111-8111-111111111111";

    fn write_profiles(text: &str) {
        std::fs::write(shim_dir().join("profiles"), text).unwrap();
    }

    /// `(name, uuid, type)` of the fake's profiles now.
    fn fake_profiles() -> Vec<(String, String, String)> {
        std::fs::read_to_string(shim_dir().join("profiles"))
            .unwrap()
            .lines()
            .map(split_terse)
            .map(|f| (f[0].clone(), f[1].clone(), f[2].clone()))
            .collect()
    }

    fn uuids_named(name: &str) -> Vec<String> {
        fake_profiles()
            .into_iter()
            .filter(|p| p.0 == name)
            .map(|p| p.1)
            .collect()
    }

    /// The connection.uuid a logged `con add` set.
    fn added_uuid(add: &str) -> String {
        let f: Vec<&str> = add.split('|').collect();
        let i = f.iter().position(|a| *a == "connection.uuid").expect(add);
        f[i + 1].to_string()
    }

    /// No call deleted a profile by its name.
    fn assert_no_delete_by_id(calls: &[String]) {
        assert!(
            !calls.iter().any(|c| c.starts_with("nmcli|con|delete|id|")),
            "{calls:?}"
        );
    }

    #[test]
    fn shim_connect_and_forget_refuse_reserved_and_non_wifi_names() {
        shimmed(
            "shim_connect_and_forget_refuse_reserved_and_non_wifi_names",
            &[("nmcli", PROFILES_NMCLI)],
            || async {
                write_profiles(START_PROFILES);
                for name in [
                    USB_CONNECTION,
                    HOTSPOT_CONNECTION,
                    "TailVision-USB",
                    "Tailvision-Hotspot",
                    "Wired connection 1",
                ] {
                    let e = connect("wlan0", name, "pw123456").await.unwrap_err();
                    assert!(e.to_string().contains(name), "{e}");
                    let calls = take_calls();
                    assert!(
                        calls.iter().all(|c| *c == call("nmcli", &PROFILES_SHOW)),
                        "connect {name}: {calls:?}"
                    );

                    let e = forget(name).await.unwrap_err();
                    assert!(e.to_string().contains(name), "{e}");
                    let calls = take_calls();
                    assert!(
                        calls.iter().all(|c| *c == call("nmcli", &PROFILES_SHOW)),
                        "forget {name}: {calls:?}"
                    );
                }
                // Reserved names are refused before NetworkManager is asked.
                assert!(forget(USB_CONNECTION).await.is_err());
                assert!(take_calls().is_empty());
                assert_eq!(
                    std::fs::read_to_string(shim_dir().join("profiles")).unwrap(),
                    START_PROFILES
                );
            },
        );
    }

    #[test]
    fn shim_connect_keeps_the_old_profile_until_the_new_one_is_up() {
        shimmed(
            "shim_connect_keeps_the_old_profile_until_the_new_one_is_up",
            &[("nmcli", PROFILES_NMCLI)],
            || async {
                let show = call("nmcli", &PROFILES_SHOW);
                let mut all = Vec::new();

                // A wrong password: the new profile goes, the old one stays.
                write_profiles(START_PROFILES);
                set_mode("upfail");
                let e = connect("wlan0", "Home", "wrong-pw").await.unwrap_err();
                assert_eq!(e.to_string(), "nmcli con failed: no secrets");
                let calls = take_calls();
                assert_eq!(calls.len(), 4, "{calls:?}");
                assert_eq!(calls[0], show);
                let new = added_uuid(&calls[1]);
                assert_ne!(new, HOME_OLD);
                let mut add_args = connect_args("wlan0", "Home", "wrong-pw");
                add_args.extend(["connection.uuid".to_string(), new.clone()]);
                let add_refs: Vec<&str> = add_args.iter().map(String::as_str).collect();
                assert_eq!(calls[1], call("nmcli", &add_refs));
                assert_eq!(calls[2], call("nmcli", &["con", "up", "uuid", &new]));
                assert_eq!(calls[3], call("nmcli", &["con", "delete", "uuid", &new]));
                assert_eq!(
                    std::fs::read_to_string(shim_dir().join("profiles")).unwrap(),
                    START_PROFILES
                );
                all.extend(calls);

                // A failed add deletes nothing.
                set_mode("addfail");
                let e = connect("wlan0", "Home", "pw123456").await.unwrap_err();
                assert_eq!(e.to_string(), "nmcli con failed: bad psk");
                let calls = take_calls();
                assert_eq!(calls.len(), 2, "{calls:?}");
                assert!(!calls.iter().any(|c| c.contains("|delete|")), "{calls:?}");
                all.extend(calls);

                // The listing fails: nothing is added or deleted.
                set_mode("listfail");
                assert!(connect("wlan0", "Home", "pw123456").await.is_err());
                assert_eq!(take_calls(), std::slice::from_ref(&show));
                assert!(forget("Home").await.is_err());
                assert_eq!(take_calls(), std::slice::from_ref(&show));

                // Success: exactly one Home profile, the new one; the old one
                // (and a stale duplicate) deleted by UUID after the new is up.
                let dup = "66666666-6666-4666-8666-666666666666";
                write_profiles(&format!("{START_PROFILES}Home:{dup}:802-11-wireless\n"));
                set_mode("ok");
                connect("wlan0", "Home", "pw123456").await.unwrap();
                let calls = take_calls();
                let new = added_uuid(&calls[1]);
                assert_eq!(
                    calls,
                    [
                        show.clone(),
                        calls[1].clone(),
                        call("nmcli", &["con", "up", "uuid", &new]),
                        call("nmcli", &["con", "delete", "uuid", HOME_OLD]),
                        call("nmcli", &["con", "delete", "uuid", dup]),
                    ]
                );
                assert_eq!(uuids_named("Home"), std::slice::from_ref(&new));
                assert_eq!(fake_profiles().len(), 5);
                all.extend(calls);

                // A network not saved before: added, nothing deleted.
                connect("wlan0", "Library", "").await.unwrap();
                let calls = take_calls();
                assert_eq!(calls.len(), 3, "{calls:?}");
                assert_eq!(uuids_named("Library").len(), 1);
                all.extend(calls);

                // Two connects never share a UUID.
                connect("wlan0", "Home", "pw123456").await.unwrap();
                let calls = take_calls();
                let newer = added_uuid(&calls[1]);
                assert_ne!(newer, new);
                assert_eq!(calls[3], call("nmcli", &["con", "delete", "uuid", &new]));
                assert_eq!(uuids_named("Home"), [newer]);
                all.extend(calls);

                assert_no_delete_by_id(&all);
            },
        );
    }

    #[test]
    fn shim_forget_deletes_only_wifi_profiles_by_uuid() {
        shimmed(
            "shim_forget_deletes_only_wifi_profiles_by_uuid",
            &[("nmcli", PROFILES_NMCLI)],
            || async {
                let show = call("nmcli", &PROFILES_SHOW);
                let dup = "66666666-6666-4666-8666-666666666666";
                write_profiles(&format!("{START_PROFILES}Home:{dup}:802-11-wireless\n"));
                forget("Home").await.unwrap();
                let calls = take_calls();
                assert_eq!(
                    calls,
                    [
                        show.clone(),
                        call("nmcli", &["con", "delete", "uuid", HOME_OLD]),
                        call("nmcli", &["con", "delete", "uuid", dup]),
                    ]
                );
                assert!(uuids_named("Home").is_empty());
                assert_eq!(fake_profiles().len(), 4);
                assert_no_delete_by_id(&calls);

                // Nothing of that name: an error, no delete.
                let e = forget("Nowhere").await.unwrap_err();
                assert!(e.to_string().contains("Nowhere"), "{e}");
                assert_eq!(take_calls(), [show]);
            },
        );
    }

    /// busctl for [`pin_psk_only`]: the interface is found, the first
    /// CurrentNetwork read is still "/", the second the AP network.
    /// `$MODE` `noif` fails GetInterface, `fail1`/`fail3` fail the first or
    /// the last set-property.
    const BUSCTL: &str = r#"case "$1" in
call) [ "$MODE" = noif ] && { printf 'Call failed: Unknown interface\n' >&2; exit 1; }
  printf 'o "/fi/w1/wpa_supplicant1/Interfaces/3"\n' ;;
get-property)
  if [ -e "$D/net" ]; then printf 'o "/fi/w1/wpa_supplicant1/Interfaces/3/Networks/0"\n'
  else : > "$D/net"; printf 'o "/"\n'; fi ;;
set-property) case "$MODE:$5:$7" in
  fail1:Properties:*) printf 'e1\n' >&2; exit 1 ;;
  fail3:Enabled:true) printf 'e3\n' >&2; exit 1 ;;
  esac ;;
esac"#;

    /// The busctl runs of one complete [`pin_psk_only`] on `wlan0`.
    fn pin_calls() -> Vec<String> {
        const BUS: &str = "fi.w1.wpa_supplicant1";
        let ifp = "/fi/w1/wpa_supplicant1/Interfaces/3";
        let net = "/fi/w1/wpa_supplicant1/Interfaces/3/Networks/0";
        let netif = "fi.w1.wpa_supplicant1.Network";
        let get = call(
            "busctl",
            &[
                "get-property",
                BUS,
                ifp,
                "fi.w1.wpa_supplicant1.Interface",
                "CurrentNetwork",
            ],
        );
        vec![
            call(
                "busctl",
                &[
                    "call",
                    BUS,
                    "/fi/w1/wpa_supplicant1",
                    BUS,
                    "GetInterface",
                    "s",
                    "wlan0",
                ],
            ),
            get.clone(),
            get,
            call(
                "busctl",
                &[
                    "set-property",
                    BUS,
                    net,
                    netif,
                    "Properties",
                    "a{sv}",
                    "1",
                    "key_mgmt",
                    "s",
                    "WPA-PSK",
                ],
            ),
            call(
                "busctl",
                &["set-property", BUS, net, netif, "Enabled", "b", "false"],
            ),
            call(
                "busctl",
                &["set-property", BUS, net, netif, "Enabled", "b", "true"],
            ),
        ]
    }

    #[test]
    fn shim_pin_psk_only_restarts_the_ap_network_as_wpa_psk() {
        shimmed(
            "shim_pin_psk_only_restarts_the_ap_network_as_wpa_psk",
            &[("busctl", BUSCTL)],
            || async {
                let logs = Logs::capture();
                let net_seen = shim_dir().join("net");

                pin_psk_only("wlan0").await;
                assert_eq!(take_calls(), pin_calls());
                let l = logs.take();
                assert!(l.contains("key_mgmt pinned to WPA-PSK"), "{l}");

                for mode in ["fail1", "fail3"] {
                    set_mode(mode);
                    std::fs::remove_file(&net_seen).unwrap();
                    pin_psk_only("wlan0").await;
                    assert_eq!(take_calls(), pin_calls(), "{mode}");
                    let l = logs.take();
                    assert!(l.contains("pinning key_mgmt failed"), "{mode}: {l}");
                    assert!(!l.contains("pinned to WPA-PSK"), "{mode}: {l}");
                }

                set_mode("noif");
                pin_psk_only("wlan0").await;
                assert_eq!(take_calls(), pin_calls()[..1]);
                let l = logs.take();
                assert!(l.contains("wpa_supplicant interface not found"), "{l}");
                assert!(l.contains("Unknown interface"), "{l}");
            },
        );
    }

    #[test]
    fn shim_hotspot_up_and_down() {
        let nmcli = r#"case "$MODE:$1 $2" in
*:"con delete") exit 10 ;;
*:"con down") exit 10 ;;
addfail:"con add") printf 'bad\n' >&2; exit 2 ;;
upfail:"con up") printf 'no ap\n' >&2; exit 4 ;;
esac"#;
        shimmed(
            "shim_hotspot_up_and_down",
            &[("nmcli", nmcli), ("busctl", BUSCTL)],
            || async {
                let delete = call("nmcli", &["con", "delete", "id", HOTSPOT_CONNECTION]);
                let add = |psk: &str| {
                    let a = hotspot_args("wlan0", "tv-setup", psk);
                    call("nmcli", &a.iter().map(String::as_str).collect::<Vec<_>>())
                };
                let up = call("nmcli", &["con", "up", "id", HOTSPOT_CONNECTION]);

                // Open: no key, so nothing to pin.
                hotspot_up("wlan0", "tv-setup", "").await.unwrap();
                assert_eq!(take_calls(), [delete.clone(), add(""), up.clone()]);

                // Protected: pinned to WPA-PSK after activation.
                hotspot_up("wlan0", "tv-setup", "password1").await.unwrap();
                let mut want = vec![delete.clone(), add("password1"), up.clone()];
                want.extend(pin_calls());
                assert_eq!(take_calls(), want);

                set_mode("addfail");
                let e = hotspot_up("wlan0", "tv-setup", "password1")
                    .await
                    .unwrap_err();
                assert_eq!(e.to_string(), "nmcli con failed: bad");
                assert_eq!(take_calls(), [delete.clone(), add("password1")]);

                set_mode("upfail");
                let e = hotspot_up("wlan0", "tv-setup", "password1")
                    .await
                    .unwrap_err();
                assert_eq!(e.to_string(), "nmcli con failed: no ap");
                assert_eq!(take_calls(), [delete, add("password1"), up]);

                // Down is best effort: a failing nmcli is still Ok.
                hotspot_down().await.unwrap();
                assert_eq!(
                    take_calls(),
                    [call("nmcli", &["con", "down", "id", HOTSPOT_CONNECTION])]
                );
            },
        );
    }

    #[test]
    fn shim_set_country_and_radio_on() {
        let raspi = r#"[ "$MODE" = noraspi ] && exit 1
exit 0"#;
        shimmed(
            "shim_set_country_and_radio_on",
            &[
                ("nmcli", ""),
                ("raspi-config", raspi),
                ("iw", ""),
                ("rfkill", ""),
            ],
            || async {
                let logs = Logs::capture();
                let radio = [
                    call("rfkill", &["unblock", "wifi"]),
                    call("nmcli", &["radio", "wifi", "on"]),
                ];
                radio_on().await;
                assert_eq!(take_calls(), radio);

                // raspi-config exiting 0 is not trusted: iw sets the domain too.
                set_country(Some("JP")).await;
                let mut want = vec![
                    call("raspi-config", &["nonint", "do_wifi_country", "JP"]),
                    call("iw", &["reg", "set", "JP"]),
                ];
                want.extend(radio.clone());
                assert_eq!(take_calls(), want);
                let l = logs.take();
                assert!(l.contains("recorded via raspi-config"), "{l}");

                // raspi-config failing falls back to iw.
                set_mode("noraspi");
                set_country(Some("JP")).await;
                let mut want = vec![
                    call("raspi-config", &["nonint", "do_wifi_country", "JP"]),
                    call("iw", &["reg", "set", "JP"]),
                ];
                want.extend(radio.clone());
                assert_eq!(take_calls(), want);
                assert!(!logs.take().contains("via raspi-config"));

                // No country, or not a country code: only the radio.
                set_country(None).await;
                assert_eq!(take_calls(), radio);
                set_country(Some("-x")).await;
                assert_eq!(take_calls(), radio);
            },
        );
    }

    #[test]
    fn shim_ensure_usb_ethernet_adds_once_then_brings_up() {
        let nmcli = r#"case "$MODE:$*" in
have:"-t -f NAME con show") printf 'Home\ntailvision-usb\n' ;;
*:"-t -f NAME con show") printf 'Home\ntailvision-usbx\n' ;;
addfail:"con add"*) printf 'no usb0\n' >&2; exit 2 ;;
esac"#;
        shimmed(
            "shim_ensure_usb_ethernet_adds_once_then_brings_up",
            &[("nmcli", nmcli)],
            || async {
                let show = call("nmcli", &["-t", "-f", "NAME", "con", "show"]);
                let add = call(
                    "nmcli",
                    &[
                        "con",
                        "add",
                        "type",
                        "ethernet",
                        "ifname",
                        "usb0",
                        "con-name",
                        USB_CONNECTION,
                        "connection.autoconnect",
                        "yes",
                        "ipv4.method",
                        "shared",
                        "ipv4.addresses",
                        "10.42.1.1/24",
                        "ipv6.method",
                        "disabled",
                    ],
                );
                let up = call(
                    "nmcli",
                    &["--wait", "20", "con", "up", "id", USB_CONNECTION],
                );

                // Bounded: the wpa backend waits up to 30 s for a usb0 that
                // is not there, which must fail here, not hang.
                let bounded = || {
                    tokio::time::timeout(std::time::Duration::from_secs(5), ensure_usb_ethernet())
                };
                bounded().await.unwrap();
                assert_eq!(take_calls(), [show.clone(), add.clone(), up.clone()]);

                set_mode("have");
                bounded().await.unwrap();
                assert_eq!(take_calls(), [show.clone(), up]);

                set_mode("addfail");
                bounded().await.unwrap();
                assert_eq!(take_calls(), [show, add]);
            },
        );
    }

    #[test]
    fn shim_local_dns_follows_the_hotspot_interface() {
        shimmed(
            "shim_local_dns_follows_the_hotspot_interface",
            &[("nmcli", "exit 0")],
            || async {
                let conf = std::path::PathBuf::from(std::env::var_os(LOCAL_DNS_ENV).unwrap());
                // No hotspot yet: the default interface.
                write_local_dns("unit-8");
                let t = std::fs::read_to_string(&conf).unwrap();
                assert!(t.contains("interface-name=unit-8,wlan0\n"), "{t}");
                assert!(!t.contains("wlan1"), "{t}");
                // The hotspot on another interface rewrites the file.
                hotspot_up("wlan1", "tv-setup", "").await.unwrap();
                let t = std::fs::read_to_string(&conf).unwrap();
                assert!(t.contains("interface-name=unit-8,wlan1\n"), "{t}");
                assert!(!t.contains("wlan0"), "{t}");
                // And later writes keep using it.
                write_local_dns("unit-9");
                let t = std::fs::read_to_string(&conf).unwrap();
                assert!(t.contains("interface-name=unit-9,wlan1\n"), "{t}");
            },
        );
    }

    #[test]
    fn shim_hostname_and_set_hostname() {
        let hostname_sh = r#"printf '  unit-7 \n'"#;
        let hostnamectl = r#"[ "$MODE" = deny ] && { printf 'Access denied\n' >&2; exit 1; }
exit 0"#;
        shimmed(
            "shim_hostname_and_set_hostname",
            &[
                ("nmcli", ""),
                ("hostname", hostname_sh),
                ("hostnamectl", hostnamectl),
            ],
            || async {
                let logs = Logs::capture();
                let conf = std::path::PathBuf::from(std::env::var_os(LOCAL_DNS_ENV).unwrap());
                assert_eq!(hostname().await.unwrap(), "unit-7");
                assert_eq!(take_calls(), ["hostname"]);

                set_hostname("unit-8").await.unwrap();
                assert_eq!(
                    take_calls(),
                    [call("hostnamectl", &["set-hostname", "unit-8"])]
                );
                let want = local_dns_text("unit-8", "wlan0", crate::web::CAPTIVE_PROBE_HOSTS);
                assert_eq!(std::fs::read_to_string(&conf).unwrap(), want);

                // A stale file is rewritten; an invalid name leaves it alone.
                std::fs::write(&conf, "stale\n").unwrap();
                write_local_dns("unit-8");
                assert_eq!(std::fs::read_to_string(&conf).unwrap(), want);
                write_local_dns("-bad");
                assert_eq!(std::fs::read_to_string(&conf).unwrap(), want);
                // An up-to-date file is not written again: read-only, it
                // gives no write error (as root the write would just succeed).
                use std::os::unix::fs::PermissionsExt;
                let ro = std::fs::Permissions::from_mode(0o444);
                std::fs::set_permissions(&conf, ro).unwrap();
                let _ = logs.take();
                write_local_dns("unit-8");
                let l = logs.take();
                assert!(!l.contains("local DNS config"), "{l}");

                set_mode("deny");
                std::fs::remove_file(&conf).unwrap();
                let e = set_hostname("unit-9").await.unwrap_err().to_string();
                assert_eq!(e, "hostnamectl failed: Access denied");
                assert!(!conf.exists(), "no DNS config for a name that was refused");
                assert!(take_calls().len() == 1);

                // Without the program: an error, not an empty name.
                std::fs::remove_file(shim_dir().join("bin/hostname")).unwrap();
                assert!(hostname().await.is_err());
                std::fs::remove_file(shim_dir().join("bin/hostnamectl")).unwrap();
                assert!(set_hostname("unit-9").await.is_err());
                assert!(take_calls().is_empty());
            },
        );
    }
}
