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

/// `NAME,TYPE` connection listing -> Wi-Fi profile names except the hotspot.
fn parse_saved(out: &str) -> Vec<String> {
    out.lines()
        .map(split_terse)
        .filter(|f| f.len() >= 2 && f[1] == "802-11-wireless" && f[0] != HOTSPOT_CONNECTION)
        .map(|f| f[0].clone())
        .collect()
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
fn valid_hostname(name: &str) -> bool {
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
fn local_dns_text(hostname: &str, probes: &[&str]) -> String {
    let mut text =
        String::from("# Written by tailvision on start and when the hostname changes.\n");
    let own = [hostname.to_string(), format!("{hostname}.local")];
    for name in own.into_iter().chain(probes.iter().map(|h| h.to_string())) {
        text.push_str(&format!("interface-name={name},wlan0\n"));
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

pub async fn forget(name: &str) -> Result<()> {
    if !nm() {
        return wpa::forget(name).await;
    }
    nmcli(&["con", "delete", "id", name]).await.map(|_| ())
}

/// Adds (replacing any profile of the same name) and activates a Wi-Fi network.
pub async fn connect(iface: &str, ssid: &str, psk: &str) -> Result<()> {
    if !nm() {
        return wpa::connect(iface, ssid, psk).await;
    }
    let _ = nmcli(&["con", "delete", "id", ssid]).await;
    let args = connect_args(iface, ssid, psk);
    nmcli_owned(&args).await?;
    nmcli(&["con", "up", "id", ssid]).await.map(|_| ())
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

/// Can we reach the Internet (DNS and a TCP connection to Tailscale's login server)?
pub async fn internet_reachable() -> bool {
    tokio::time::timeout(
        std::time::Duration::from_secs(6),
        tokio::net::TcpStream::connect(("login.tailscale.com", 443)),
    )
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
        if rc.as_ref().map(|o| o.status.success()).unwrap_or(false) {
            tracing::info!(country = cc, "wifi country set via raspi-config");
        } else {
            let _ = Command::new("iw").args(["reg", "set", cc]).output().await;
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

pub fn write_local_dns(hostname: &str) {
    if !nm() {
        return wpa::write_local_dns(hostname);
    }
    if !valid_hostname(hostname) {
        tracing::warn!(hostname, "local DNS config: invalid hostname, not written");
        return;
    }
    let text = local_dns_text(hostname, crate::web::CAPTIVE_PROBE_HOSTS);
    match std::fs::read_to_string(LOCAL_DNS_CONF) {
        Ok(cur) if cur == text => return,
        _ => {}
    }
    if let Err(e) = std::fs::write(LOCAL_DNS_CONF, text) {
        tracing::warn!(error = %e, path = LOCAL_DNS_CONF, "local DNS config");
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

    macro_rules! fx {
        ($f:literal) => {
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/nmcli/",
                $f
            ))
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
}
