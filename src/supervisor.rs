//! Keeps the device reachable: when no network is up for a while, raises the
//! setup hotspot; while the hotspot is up, periodically tries the saved
//! networks again.
//!
//! The Zero W has one radio and cannot run the hotspot and a Wi-Fi client at
//! the same time (its chip cannot do WPA2 on a second virtual interface), so
//! provisioning is a round trip: "Join" drops the hotspot, joins the network,
//! fetches a Tailscale login link while it has Internet, and comes back as
//! the hotspot to report. "Go online" then switches over for good.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::{Mutex, MutexGuard};

use crate::led::{Led, Pattern};
use crate::netmgr::{self, AccessPoint};
use crate::{App, tailscale};

/// Outcome of a "Join" round trip, shown on the setup page once the hotspot
/// is back, until "Go online" succeeds or the user cancels.
#[derive(Clone, Debug, Default)]
pub struct Provisioning {
    pub ssid: String,
    pub wifi_ok: bool,
    pub ip: Option<String>,
    pub internet: bool,
    pub tailscale_running: bool,
    pub auth_url: Option<String>,
    pub error: Option<String>,
    /// Why the last "Go online" came back to the hotspot.
    pub note: Option<String>,
}

#[derive(Default)]
pub struct NetState {
    /// Result of the last Join, awaiting "Go online".
    pub provisioning: Mutex<Option<Provisioning>>,
    /// Tailscale auth key entered while offline (e.g. on the hotspot); applied
    /// by the loop as soon as the unit is online, then dropped.
    pub pending_auth_key: Mutex<Option<String>>,
    /// Last scan result, taken before the hotspot goes up (scanning in AP mode is unreliable).
    pub scan_cache: Mutex<Vec<AccessPoint>>,
    pub hotspot_since: Mutex<Option<Instant>>,
    pub last_error: Mutex<Option<String>>,
    /// Held for the length of every connect/hotspot transition (Join, Go
    /// online, and the loop's own ticks), so they run one at a time and the
    /// loop keeps its hands off while one is in flight. A guard rather than
    /// a flag: a flag was cleared by whichever of two overlapping transitions
    /// ended first, and stayed set for good when one panicked.
    transition: Mutex<()>,
    /// Bumped by every Cancel, under the `provisioning` lock. A "Go online"
    /// notes it when it reads the Join result and writes its outcome back
    /// only if no Cancel came in meanwhile, so a Cancel during the round
    /// trip is not undone. Cancel does not wait for the transition guard:
    /// a Go online can hold it for two minutes.
    cancels: AtomicU64,
    /// The USB setup console's lock, opened on first use from
    /// `--state-dir` (reach it with `setup_lock::of`). Kept here, not in
    /// `App`, so the App builders need no new field: they all create
    /// NetState with `Default`.
    pub setup_lock: std::sync::OnceLock<crate::setup_lock::SetupLock>,
}

impl NetState {
    /// Waits for the transition or tick in flight, then holds off every
    /// other until the guard drops (also on an early return or a panic).
    async fn begin_transition(&self) -> MutexGuard<'_, ()> {
        self.transition.lock().await
    }

    /// For the loop's tick: `None` while a transition is in flight.
    fn try_begin_tick(&self) -> Option<MutexGuard<'_, ()>> {
        self.transition.try_lock().ok()
    }

    /// Abandons a Join result; the saved network stays saved.
    async fn cancel_provisioning(&self) {
        let mut slot = self.provisioning.lock().await;
        self.cancels.fetch_add(1, Ordering::SeqCst);
        *slot = None;
    }

    /// The Join result and the Cancel count it was read at.
    async fn provisioning_now(&self) -> (Option<Provisioning>, u64) {
        let slot = self.provisioning.lock().await;
        (slot.clone(), self.cancels.load(Ordering::SeqCst))
    }

    /// Writes a Go online outcome back unless a Cancel came in since
    /// `seen` (from `provisioning_now`). Checked and written under the same
    /// lock Cancel takes, so the two cannot interleave.
    async fn write_back(&self, seen: u64, p: Option<Provisioning>) {
        let mut slot = self.provisioning.lock().await;
        if self.cancels.load(Ordering::SeqCst) == seen {
            *slot = p;
        } else {
            tracing::info!("go online: cancelled meanwhile; its result is dropped");
        }
    }

    pub async fn set_error(&self, e: impl ToString) {
        *self.last_error.lock().await = Some(e.to_string());
    }
}

pub async fn rescan(app: &App) -> anyhow::Result<Vec<AccessPoint>> {
    let aps = netmgr::scan(&app.cli.wifi_iface).await?;
    *app.net.scan_cache.lock().await = aps.clone();
    Ok(aps)
}

/// How long a rescan's freshly started udhcpc gets to bring the link back
/// before the hotspot replaces it (F1b).
const LINK_BACK_WAIT: Duration = Duration::from_secs(15);

/// Whether the link is up, or comes up within `limit`.
async fn link_back<F, Fut>(limit: Duration, check: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    wait_for(limit, check).await
}

/// Whether the setup hotspot may come up at all: opt-in with `--hotspot`,
/// and `--no-hotspot` always wins. `--hotspot-after` alone changes nothing.
fn hotspot_wanted(cli: &crate::Cli) -> bool {
    cli.hotspot && !cli.no_hotspot
}

/// `recheck`: the caller decided to raise the hotspot because the unit was
/// offline. The rescan below restarts a dead supplicant with a fresh udhcpc,
/// which can bring the default route back within seconds; replacing that link
/// at once cost a reachable unit its network for `--hotspot-retry`. So, with
/// `recheck`, wait a bounded time for the link and skip the hotspot if it
/// returns. Callers that raise the hotspot on purpose (reporting a Join
/// result, a leftover hotspot restart) pass false: the unit is online or the
/// hotspot is wanted regardless.
async fn raise_hotspot(app: &App, recheck: bool) {
    // Every caller (a join result, go online, the offline loop) ends up here
    // or at `hotspot_if_wanted` directly, so no path raises the hotspot
    // unless it is wanted.
    hotspot_if_wanted(&app.cli, hotspot_up_unchecked(app, recheck)).await;
}

/// The body of `raise_hotspot`, behind its `hotspot_wanted` gate.
async fn hotspot_up_unchecked(app: &App, recheck: bool) {
    hotspot_up_with(&app.net, &app.cli.wifi_iface, &AppHotspot(app), recheck).await;
}

/// `hotspot_up_unchecked` over `h`, so the recheck and the bookkeeping can
/// be tested with a fake instead of the real radio.
async fn hotspot_up_with(net: &NetState, wifi_iface: &str, h: &impl HotspotNet, recheck: bool) {
    h.radio_on().await;
    h.rescan().await;
    if recheck && h.link_back().await {
        tracing::info!("link came back after the rescan; not raising the setup hotspot");
        return;
    }
    let host = h.hostname().await;
    let ssid = hotspot_ssid(&host, wifi_iface);
    match h.hotspot_up(&ssid).await {
        Ok(()) => {
            tracing::info!(ssid, "setup hotspot up");
            *net.hotspot_since.lock().await = Some(Instant::now());
        }
        Err(e) => {
            tracing::warn!(error = %e, "hotspot failed");
            net.set_error(format!("hotspot: {e:#}")).await;
        }
    }
}

/// The network calls of raising the hotspot.
trait HotspotNet {
    /// Unblocks the radio.
    async fn radio_on(&self);
    /// Refreshes the scan cache (errors ignored).
    async fn rescan(&self);
    /// Whether the link is up, or comes back within `LINK_BACK_WAIT`.
    async fn link_back(&self) -> bool;
    /// The hostname, or the product name when it cannot be read.
    async fn hostname(&self) -> String;
    /// Brings the hotspot up as `ssid`.
    async fn hotspot_up(&self, ssid: &str) -> anyhow::Result<()>;
}

/// The real radio behind `hotspot_up_unchecked`.
struct AppHotspot<'a>(&'a App);

impl HotspotNet for AppHotspot<'_> {
    async fn radio_on(&self) {
        netmgr::radio_on().await;
    }
    async fn rescan(&self) {
        let _ = rescan(self.0).await;
    }
    async fn link_back(&self) -> bool {
        link_back(LINK_BACK_WAIT, || async {
            netmgr::any_online().await.unwrap_or(false)
        })
        .await
    }
    async fn hostname(&self) -> String {
        netmgr::hostname()
            .await
            .unwrap_or_else(|_| crate::PRODUCT_NAME.into())
    }
    async fn hotspot_up(&self, ssid: &str) -> anyhow::Result<()> {
        netmgr::hotspot_up(&self.0.cli.wifi_iface, ssid, &self.0.hotspot_password).await
    }
}

/// Last four hex digits of the Wi-Fi MAC: the per-unit suffix printed on the label.
pub fn unit_suffix(wifi_iface: &str) -> Option<String> {
    let mac =
        std::fs::read_to_string(format!("/sys/class/net/{wifi_iface}/address")).unwrap_or_default();
    let digits: String = mac
        .trim()
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    (digits.len() == 12).then(|| digits[8..].to_string())
}

/// Whether `host` is a name the unit gave itself: the image's `tailvision`
/// or `tailvision-xxxx` with four hex digits. Anything else was chosen.
fn is_automatic_name(host: &str) -> bool {
    match host.strip_prefix(crate::PRODUCT_NAME) {
        Some("") => true,
        Some(rest) => rest.strip_prefix('-').is_some_and(|sfx| {
            sfx.len() == 4
                && sfx
                    .chars()
                    .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        }),
        None => false,
    }
}

/// Gives the unit its per-unit name `tailvision-xxxx` from the Wi-Fi MAC of
/// the board it runs on, so its mDNS name, its Tailscale node name and its
/// hotspot (`<hostname>-setup`) are all unique among several units. Runs at
/// every start: a card moved to another board takes that board's name. A
/// hostname the user chose is left alone. Runs before the USB gadget is set
/// up, whose serial number is the hostname.
pub async fn ensure_unique_hostname(wifi_iface: &str) {
    ensure_unique_hostname_with(&AppNaming, wifi_iface).await;
}

/// The naming calls of `ensure_unique_hostname`.
trait Naming {
    /// The current hostname.
    async fn hostname(&self) -> anyhow::Result<String>;
    /// The per-unit suffix from the Wi-Fi MAC.
    fn unit_suffix(&self, wifi_iface: &str) -> Option<String>;
    /// Sets the system hostname.
    async fn set_hostname(&self, name: &str) -> anyhow::Result<()>;
    /// Renames the Tailscale node.
    async fn set_node_name(&self, name: &str) -> anyhow::Result<()>;
}

/// The real hostname and Tailscale behind `ensure_unique_hostname`.
struct AppNaming;

impl Naming for AppNaming {
    async fn hostname(&self) -> anyhow::Result<String> {
        netmgr::hostname().await
    }
    fn unit_suffix(&self, wifi_iface: &str) -> Option<String> {
        unit_suffix(wifi_iface)
    }
    async fn set_hostname(&self, name: &str) -> anyhow::Result<()> {
        netmgr::set_hostname(name).await
    }
    async fn set_node_name(&self, name: &str) -> anyhow::Result<()> {
        tailscale::set_hostname(name).await
    }
}

async fn ensure_unique_hostname_with(naming: &impl Naming, wifi_iface: &str) {
    let Ok(host) = naming.hostname().await else {
        return;
    };
    if !is_automatic_name(&host) {
        return;
    }
    let Some(suffix) = naming.unit_suffix(wifi_iface) else {
        return;
    };
    let name = format!("{}-{suffix}", crate::PRODUCT_NAME);
    if name == host {
        return;
    }
    if let Err(e) = naming.set_hostname(&name).await {
        tracing::warn!(error = %e, "could not set the per-unit hostname");
        return;
    }
    tracing::info!(from = host, to = name, "hostname follows the board");
    // A node that is already logged in keeps its old name otherwise.
    if host != crate::PRODUCT_NAME
        && let Err(e) = naming.set_node_name(&name).await
    {
        tracing::warn!(error = %e, "could not rename the Tailscale node");
    }
}

/// `<hostname>-setup`; the hostname itself already carries the unit suffix
/// (see `ensure_unique_hostname`), with a fallback for a unit that could not
/// be renamed.
pub fn hotspot_ssid(host: &str, wifi_iface: &str) -> String {
    if host == crate::PRODUCT_NAME
        && let Some(sfx) = unit_suffix(wifi_iface)
    {
        return format!("{host}-{sfx}-setup");
    }
    format!("{host}-setup")
}

/// "Join" from the web form: a round trip. Drops the hotspot, joins the
/// network, checks Internet access, asks Tailscale for a login link (unless
/// it is already logged in, in which case the unit simply stays online), and
/// raises the hotspot again with the outcome for the page to show.
pub async fn join(app: App, ssid: String, psk: String) {
    join_with(&app.net, &app.cli, &AppJoin(&app), &ssid, &psk).await;
}

async fn join_with(net: &NetState, cli: &crate::Cli, j: &impl JoinPath, ssid: &str, psk: &str) {
    let _transition = net.begin_transition().await;
    j.hotspot_down().await;
    let mut p = Provisioning {
        ssid: ssid.to_string(),
        ..Default::default()
    };
    match attempt_join(j, &cli.wifi_iface, ssid, psk).await {
        Ok(()) => {
            tracing::info!(ssid, "joined network");
            *net.last_error.lock().await = None;
            p.wifi_ok = true;
            p.ip = j.wifi_ip().await;
            p.internet = j.internet_reachable().await;
            if j.tailscale_running().await {
                return stay_online(net, p).await;
            }
            if p.internet {
                match j.login_link().await {
                    Some(None) => return stay_online(net, p).await,
                    Some(Some(url)) => p.auth_url = Some(url),
                    None => {
                        p.note = Some(
                            "Tailscale did not produce a login link in time; press Go online, or try Join again".into(),
                        )
                    }
                }
            } else {
                p.note = Some(
                    "the network has no Internet access (or blocks it); Tailscale cannot be set up from it".into(),
                );
            }
            tracing::info!(
                internet = p.internet,
                link = p.auth_url.is_some(),
                "join done; back to the hotspot to report"
            );
        }
        Err(e) => {
            tracing::warn!(ssid, error = %e, "join failed");
            p.error = Some(format!("joining \"{ssid}\" failed: {e:#}"));
        }
    }
    *net.provisioning.lock().await = Some(p);
    hotspot_if_wanted(cli, j.raise_hotspot()).await;
}

/// The one gate in front of every hotspot raise: `up` (not yet started) runs
/// only when `hotspot_wanted`.
async fn hotspot_if_wanted(cli: &crate::Cli, up: impl std::future::Future<Output = ()>) {
    if !hotspot_wanted(cli) {
        tracing::info!("setup hotspot not wanted (needs --hotspot, off with --no-hotspot)");
        return;
    }
    up.await;
}

/// Join found the unit already on the tailnet: nothing left to set up, so it
/// stays on the network instead of returning to the hotspot.
async fn stay_online(net: &NetState, mut p: Provisioning) {
    p.tailscale_running = true;
    tracing::info!("already on the tailnet; staying online");
    *net.hotspot_since.lock().await = None;
    *net.provisioning.lock().await = Some(p);
}

/// "Go online" from the web form: leaves the hotspot for the network joined
/// before and waits for Tailscale to come up (the user approved the link in
/// the meantime; tailscaled completes the login once it has Internet again).
/// If the login attempt is no longer running it is started again, which
/// yields a fresh link. If Tailscale does not come up the hotspot comes back
/// with a note and the current link.
pub async fn go_online(app: App) {
    go_online_with(&app.net, &AppNet(&app)).await;
}

async fn go_online_with(net: &NetState, on: &impl OnlineNet) {
    // Taken before reading the Join result, so a Join still in flight
    // finishes and its result is the one used.
    let _transition = net.begin_transition().await;
    let (p, seen) = net.provisioning_now().await;
    let Some(mut p) = p else {
        return;
    };
    on.hotspot_down().await;
    let ssid = p.ssid.clone();
    if let Err(e) = on.activate(&ssid).await {
        tracing::warn!(ssid, error = %e, "go online: network did not come up");
        p.note = Some(format!("\"{ssid}\" did not come up: {e:#}"));
        net.write_back(seen, Some(p)).await;
        on.raise_hotspot().await;
        return;
    }
    on.ensure_login().await;
    if on.wait_running().await {
        tracing::info!("online and on the tailnet; provisioning complete");
        net.write_back(seen, None).await;
        *net.hotspot_since.lock().await = None;
    } else {
        p.auth_url = on.auth_url().await.or(p.auth_url);
        p.note = Some(
            "Wi-Fi is up but Tailscale is not logged in yet. Approve the link below from a device that is on the Internet, then press Go online again."
                .into(),
        );
        tracing::info!("go online: Tailscale not running yet; back to the hotspot");
        net.write_back(seen, Some(p)).await;
        on.raise_hotspot().await;
    }
}

/// The network and Tailscale calls of "Go online", so its bookkeeping can be
/// tested with a fake (and a slow one) instead of the real network.
trait OnlineNet {
    /// Drops the hotspot.
    async fn hotspot_down(&self);
    /// Brings up the saved network `ssid`.
    async fn activate(&self, ssid: &str) -> anyhow::Result<()>;
    /// Starts a Tailscale login unless Tailscale runs or one is in progress.
    async fn ensure_login(&self);
    /// Whether Tailscale is running, or comes up within a bounded wait.
    async fn wait_running(&self) -> bool;
    /// The freshest login link, if any.
    async fn auth_url(&self) -> Option<String>;
    /// Brings the hotspot back to report.
    async fn raise_hotspot(&self);
}

/// The real network behind "Go online".
struct AppNet<'a>(&'a App);

impl OnlineNet for AppNet<'_> {
    async fn hotspot_down(&self) {
        // Let the HTTP response reach the browser before the hotspot disappears.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let _ = netmgr::hotspot_down().await;
    }
    async fn activate(&self, ssid: &str) -> anyhow::Result<()> {
        netmgr::activate(&self.0.cli.wifi_iface, ssid).await
    }
    async fn ensure_login(&self) {
        if !tailscale::status().await.is_running() && !self.0.login.view().await.running {
            tracing::info!("go online: no login in progress; starting one");
            let _ = self.0.login.start().await;
        }
    }
    async fn wait_running(&self) -> bool {
        wait_for(Duration::from_secs(120), || async {
            tailscale::status().await.is_running()
        })
        .await
    }
    async fn auth_url(&self) -> Option<String> {
        let ts = tailscale::status().await;
        self.0.login.view().await.auth_url.or(ts.auth_url)
    }
    async fn raise_hotspot(&self) {
        raise_hotspot(self.0, false).await;
    }
}

/// Abandons a Join result; the saved network stays saved.
pub async fn cancel_provisioning(app: &App) {
    app.net.cancel_provisioning().await;
}

async fn wait_for<F, Fut>(limit: Duration, mut check: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let deadline = Instant::now() + limit;
    loop {
        if check().await {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

async fn wait_for_some<T, F, Fut>(limit: Duration, mut check: F) -> Option<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let deadline = Instant::now() + limit;
    loop {
        if let Some(v) = check().await {
            return Some(v);
        }
        if Instant::now() >= deadline {
            return None;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

/// The network calls of a Join attempt, so its bookkeeping can be tested
/// with a fake instead of NetworkManager or wpa_supplicant.
///
/// On both paths a failed `connect` leaves a network that was saved before
/// as it was: wpa_supplicant (Lichee) puts the old block back, and
/// NetworkManager (Pi Zero) brings the new profile up under its own UUID and
/// deletes only that one when it fails, keeping the old (security review F3).
trait JoinNet {
    async fn saved_networks(&self) -> anyhow::Result<Vec<String>>;
    async fn connect(&self, iface: &str, ssid: &str, psk: &str) -> anyhow::Result<()>;
    async fn forget(&self, ssid: &str) -> anyhow::Result<()>;
}

/// The rest of the network and Tailscale calls of a Join (from the setup
/// page or the USB setup console), so the join path can be tested with a
/// fake. `raise_hotspot` is ungated: callers go through `hotspot_if_wanted`.
trait JoinPath: JoinNet {
    /// Web Join: lets the HTTP response out, then drops the hotspot.
    async fn hotspot_down(&self);
    /// Console join: drops the hotspot only if it is up.
    async fn hotspot_down_if_up(&self);
    /// The Wi-Fi address once joined.
    async fn wifi_ip(&self) -> Option<String>;
    /// Whether the Internet is reachable, or becomes so within 20 s.
    async fn internet_reachable(&self) -> bool;
    async fn tailscale_running(&self) -> bool;
    /// Starts a Tailscale login and waits up to 40 s: `Some(None)` when
    /// Tailscale reaches Running, `Some(Some(url))` for a login link, `None`
    /// when neither came.
    async fn login_link(&self) -> Option<Option<String>>;
    /// Brings the hotspot up to report a web Join's outcome.
    async fn raise_hotspot(&self);
}

/// The real network manager and Tailscale behind a Join.
struct AppJoin<'a>(&'a App);

impl JoinNet for AppJoin<'_> {
    async fn saved_networks(&self) -> anyhow::Result<Vec<String>> {
        netmgr::saved_networks().await
    }
    async fn connect(&self, iface: &str, ssid: &str, psk: &str) -> anyhow::Result<()> {
        netmgr::connect(iface, ssid, psk).await
    }
    async fn forget(&self, ssid: &str) -> anyhow::Result<()> {
        netmgr::forget(ssid).await
    }
}

impl JoinPath for AppJoin<'_> {
    async fn hotspot_down(&self) {
        // Let the HTTP response reach the browser before the hotspot disappears.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let _ = netmgr::hotspot_down().await;
    }
    async fn hotspot_down_if_up(&self) {
        if netmgr::wifi_status(&self.0.cli.wifi_iface)
            .await
            .is_ok_and(|w| w.is_hotspot())
        {
            let _ = netmgr::hotspot_down().await;
        }
    }
    async fn wifi_ip(&self) -> Option<String> {
        netmgr::wifi_status(&self.0.cli.wifi_iface)
            .await
            .ok()
            .and_then(|w| w.ip)
    }
    async fn internet_reachable(&self) -> bool {
        wait_for(Duration::from_secs(20), netmgr::internet_reachable).await
    }
    async fn tailscale_running(&self) -> bool {
        tailscale::status().await.is_running()
    }
    async fn login_link(&self) -> Option<Option<String>> {
        let app = self.0;
        let _ = app.login.start().await;
        // A unit logged in before has no link to show: tailscaled
        // reaches Running on its own a few seconds after the network
        // comes up, so wait for that as well as for a link.
        wait_for_some(Duration::from_secs(40), || async {
            let ts = tailscale::status().await;
            if ts.is_running() {
                return Some(None);
            }
            app.login.view().await.auth_url.or(ts.auth_url).map(Some)
        })
        .await
    }
    async fn raise_hotspot(&self) {
        hotspot_up_unchecked(self.0, false).await;
    }
}

/// Saves and joins `ssid`. A failure does not leave the rejected password
/// saved, and does not cost a network that was saved and working before
/// (review fault 9: retyping a saved network's password wrong deleted it).
async fn attempt_join(
    net: &impl JoinNet,
    iface: &str,
    ssid: &str,
    psk: &str,
) -> anyhow::Result<()> {
    // A failed connect keeps the entry that was saved before, so it must
    // not be forgotten after; forget only removes what this attempt left of
    // a network that was not saved before. When the list cannot be read,
    // keep rather than delete.
    let saved_before = net
        .saved_networks()
        .await
        .map_or(true, |saved| saved.iter().any(|s| s == ssid));
    let r = net.connect(iface, ssid, psk).await;
    if r.is_err() && !saved_before {
        let _ = net.forget(ssid).await;
    }
    r
}

/// Joins `ssid` for the USB setup console: one transition like a Join from
/// the setup page, but the unit stays on the network (the person is on the
/// USB cable, not on the hotspot, so there is nothing to come back to). Takes
/// the hotspot down first if it is up. Returns whether the network reaches
/// the Internet (Tailscale's login server) within 20 seconds.
pub async fn join_from_console(app: &App, ssid: &str, psk: &str) -> anyhow::Result<bool> {
    console_join_with(&app.net, &app.cli, &AppJoin(app), ssid, psk).await
}

async fn console_join_with(
    net: &NetState,
    cli: &crate::Cli,
    j: &impl JoinPath,
    ssid: &str,
    psk: &str,
) -> anyhow::Result<bool> {
    let _transition = net.begin_transition().await;
    j.hotspot_down_if_up().await;
    *net.hotspot_since.lock().await = None;
    *net.provisioning.lock().await = None;
    attempt_join(j, &cli.wifi_iface, ssid, psk).await?;
    tracing::info!(ssid, "joined network from the USB setup console");
    *net.last_error.lock().await = None;
    Ok(j.internet_reachable().await)
}

/// Human-readable state dropped on the boot (FAT) partition, so a unit that
/// never showed up on the network can be diagnosed by putting its card in any
/// PC. Rewritten only when the text changes.
async fn write_status(
    app: &App,
    last: &mut String,
    wifi: &netmgr::WifiStatus,
    online: bool,
    ts: &tailscale::Status,
) {
    let path = &app.cli.status_file;
    if path.is_empty() {
        return;
    }
    let err = app.net.last_error.lock().await.clone();
    let host = netmgr::hostname().await.unwrap_or_default();
    let text = status_text(&host, wifi, online, ts, err.as_deref());
    if text != *last {
        match tokio::fs::write(path, format!("{text}updated: {}\n", chrono_like_now())).await {
            Ok(()) => *last = text,
            Err(e) => tracing::debug!(error = %e, "status file"),
        }
    }
}

/// The status file's text, without its timestamp. Built only from these
/// arguments: the setup code (src/setup_lock.rs) never reaches it.
pub(crate) fn status_text(
    host: &str,
    wifi: &netmgr::WifiStatus,
    online: bool,
    ts: &tailscale::Status,
    err: Option<&str>,
) -> String {
    format!(
        "tailvision status\nhostname: {}\nwifi: {} {}{}\nonline: {}\ntailscale: {} {}\nlast error: {}\n",
        host,
        wifi.state,
        wifi.connection.as_deref().unwrap_or("-"),
        wifi.ip
            .as_deref()
            .map(|ip| format!(" {ip}"))
            .unwrap_or_default(),
        online,
        ts.backend_state,
        ts.dns_name.as_deref().unwrap_or("-"),
        err.unwrap_or("-"),
    )
}

/// Seconds since boot; good enough for ordering without pulling in a date crate.
fn chrono_like_now() -> String {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .next()
                .map(|u| format!("{u}s after boot"))
        })
        .unwrap_or_default()
}

/// Shows `pattern` on the LED without blocking the runtime: `Led::set` does
/// sysfs writes that can stall (a busy LED driver), so it runs on the blocking
/// pool. The Led moves into the closure and comes back with the result, so
/// writes stay ordered (the tick awaits each one). If the closure panics the
/// Led is gone (its Drop already ran during unwinding and handed the LED back
/// to the kernel trigger): log it and carry on without a status LED.
async fn led_set(led: &mut Option<Led>, pattern: Pattern) {
    let Some(mut l) = led.take() else { return };
    match tokio::task::spawn_blocking(move || {
        l.set(pattern);
        l
    })
    .await
    {
        Ok(l) => *led = Some(l),
        Err(e) => tracing::error!(error = %e, "status LED update panicked; LED disabled"),
    }
}

pub async fn run(app: App) {
    let tick = Duration::from_secs(10);
    let mut last_status = String::new();
    netmgr::set_country(app.wifi_country.as_deref()).await;
    let offline_grace = Duration::from_secs(app.cli.hotspot_after);
    let retry_every = Duration::from_secs(app.cli.hotspot_retry);
    // Start of the offline grace: the last tick that saw the unit online, or
    // that could not look (see `grace_start`).
    let mut last_online = Instant::now();
    let mut led = if app.cli.no_led {
        None
    } else {
        Led::find(app.cli.led.as_deref())
    };
    match &led {
        Some(_) => tracing::info!("status LED enabled"),
        None if !app.cli.no_led => tracing::info!("no status LED found"),
        None => {}
    }
    led_set(&mut led, Pattern::SEARCHING).await;
    loop {
        tokio::time::sleep(tick).await;
        // Held for the whole tick: a Join or "Go online" started meanwhile
        // waits for it instead of racing its decision (e.g. a hotspot raised
        // while the Join is connecting).
        let Some(_tick) = app.net.try_begin_tick() else {
            last_online = grace_start(last_online, Seen::Unobserved, Instant::now());
            continue;
        };
        let wifi = match netmgr::wifi_status(&app.cli.wifi_iface).await {
            Ok(w) => w,
            Err(e) => {
                tracing::debug!(error = %e, "nmcli unavailable");
                last_online = grace_start(last_online, Seen::Unobserved, Instant::now());
                continue;
            }
        };
        let hotspot_up = wifi.is_hotspot();
        // A hotspot still up from before a restart has no start time, so its
        // clients would not count as on it, and no scan list for the setup
        // page (scanning needs the radio back). Raise it again properly.
        if hotspot_up && app.net.hotspot_since.lock().await.is_none() {
            tracing::info!("setup hotspot left from an earlier run; restarting it");
            let _ = netmgr::hotspot_down().await;
            if hotspot_wanted(&app.cli) {
                raise_hotspot(&app, false).await;
            }
            last_online = grace_start(last_online, Seen::Unobserved, Instant::now());
            continue;
        }
        let online = netmgr::any_online().await.unwrap_or(false);
        let ts = tailscale::status().await;
        // The first Running marks the unit set up (never cleared here).
        crate::setup_lock::of(&app).observe(&ts);
        write_status(&app, &mut last_status, &wifi, online, &ts).await;
        led_set(
            &mut led,
            if online {
                if ts.is_running() {
                    Pattern::READY
                } else {
                    Pattern::NO_TAILSCALE
                }
            } else if hotspot_up {
                Pattern::HOTSPOT
            } else {
                Pattern::SEARCHING
            },
        )
        .await;
        // Keep the scan list warm so the setup page has networks to offer the
        // moment the hotspot appears.
        let cache_empty = app.net.scan_cache.lock().await.is_empty();
        match client_action(online, hotspot_up, &wifi.state, cache_empty) {
            ClientAction::Rescan => {
                let _ = rescan(&app).await;
            }
            ClientAction::Ensure => {
                if let Err(e) = netmgr::ensure_client(&app.cli.wifi_iface).await {
                    tracing::warn!(error = %e, "restarting the Wi-Fi client failed");
                }
            }
            ClientAction::None => {}
        }
        last_online = grace_start(
            last_online,
            if online { Seen::Online } else { Seen::Offline },
            Instant::now(),
        );
        if online {
            if !ts.is_running() {
                let key = app.net.pending_auth_key.lock().await.take();
                if let Some(key) = key {
                    match tailscale::up_with_key(&key).await {
                        Ok(()) => tracing::info!("joined the tailnet with the stored auth key"),
                        Err(e) => {
                            tracing::warn!(error = %e, "stored auth key rejected");
                            app.net.set_error(format!("tailscale: {e:#}")).await;
                        }
                    }
                }
            }
            continue;
        }
        let decision = offline_decision(&OfflineInput {
            no_hotspot: !hotspot_wanted(&app.cli),
            hotspot_up: wifi.is_hotspot(),
            wifi_state: &wifi.state,
            provisioning: app.net.provisioning.lock().await.is_some(),
            hotspot_age: (*app.net.hotspot_since.lock().await).map(|t| t.elapsed()),
            offline_for: last_online.elapsed(),
            offline_grace,
            retry_every,
        });
        match decision {
            Offline::Wait => {}
            Offline::RetryIfSaved => {
                if netmgr::saved_networks()
                    .await
                    .map(|v| v.is_empty())
                    .unwrap_or(true)
                {
                    continue;
                }
                tracing::info!("hotspot: retrying saved networks");
                let _ = netmgr::hotspot_down().await;
                let deadline = Instant::now() + Duration::from_secs(60);
                let mut joined = false;
                while Instant::now() < deadline {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    if netmgr::any_online().await.unwrap_or(false) {
                        joined = true;
                        break;
                    }
                }
                if joined {
                    tracing::info!("saved network is back");
                    last_online = Instant::now();
                    *app.net.hotspot_since.lock().await = None;
                } else {
                    raise_hotspot(&app, true).await;
                }
            }
            Offline::RaiseHotspot => {
                tracing::info!(
                    "no network for {:?}; raising setup hotspot",
                    last_online.elapsed()
                );
                raise_hotspot(&app, true).await;
            }
        }
    }
}

/// What an offline tick does for the Wi-Fi client.
#[derive(Debug, PartialEq, Eq)]
enum ClientAction {
    None,
    /// Warm the scan list (a scan also starts the client).
    Rescan,
    /// Start the client if it is gone, without scanning (a scan blocks and
    /// disturbs the association).
    Ensure,
}

/// The scan cache is filled once and never cleared, so a dead supplicant
/// ("unavailable": wpa_cli status fails) must not wait for an empty cache.
fn client_action(
    online: bool,
    hotspot_up: bool,
    wifi_state: &str,
    cache_empty: bool,
) -> ClientAction {
    if online || hotspot_up {
        ClientAction::None
    } else if cache_empty {
        ClientAction::Rescan
    } else if wifi_state == "unavailable" {
        ClientAction::Ensure
    } else {
        ClientAction::None
    }
}

/// What one supervisor tick learned about the way out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    Online,
    Offline,
    /// The tick did not look: a connect/hotspot transition was in flight
    /// (the transition guard was held), the status could not be read, or
    /// the tick restarted a leftover hotspot.
    Unobserved,
}

/// Start of the offline grace after a tick that saw `seen` at `now`; `since`
/// is the start before it. Only offline time the supervisor watched counts:
/// a stretch it did not look at (a Join or "Go online" round trip of up to
/// two minutes, a NetworkManager restart) is not known to be offline, so the
/// grace starts again after it. Otherwise the first offline sample after
/// such a stretch (DHCP not yet renewed, NetworkManager still reconnecting)
/// was measured from the last online tick before it and raised the hotspot
/// at once, with no grace, dropping a unit reachable only over Wi-Fi.
/// Consecutive offline ticks (a lost access point) keep the start, so a real
/// loss still raises the hotspot once the grace has run out.
fn grace_start(since: Instant, seen: Seen, now: Instant) -> Instant {
    match seen {
        Seen::Offline => since,
        Seen::Online | Seen::Unobserved => now,
    }
}

/// What the supervisor knows on a tick where the unit is not online.
struct OfflineInput<'a> {
    no_hotspot: bool,
    hotspot_up: bool,
    wifi_state: &'a str,
    /// A Join result is waiting for the user.
    provisioning: bool,
    /// How long the hotspot has been up; `None` if it has no start time.
    hotspot_age: Option<Duration>,
    /// Time since the unit was last seen online (or since the supervisor started).
    offline_for: Duration,
    offline_grace: Duration,
    retry_every: Duration,
}

#[derive(Debug, PartialEq, Eq)]
enum Offline {
    Wait,
    /// The hotspot is due to retry the saved networks (if there are any).
    RetryIfSaved,
    RaiseHotspot,
}

fn offline_decision(i: &OfflineInput) -> Offline {
    if i.no_hotspot {
        return Offline::Wait;
    }
    if i.hotspot_up {
        // While a Join result waits for the user, the hotspot must not
        // wander off to retry networks on its own.
        if i.provisioning {
            return Offline::Wait;
        }
        let due = i.hotspot_age.is_none_or(|t| t >= i.retry_every);
        return if due {
            Offline::RetryIfSaved
        } else {
            Offline::Wait
        };
    }
    if i.offline_for >= i.offline_grace && i.wifi_state != "missing" {
        Offline::RaiseHotspot
    } else {
        Offline::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A blocking sysfs write (a FIFO as `trigger` waits for a reader) must
    /// not stall the runtime: a ticker on the same current_thread runtime
    /// keeps running while `led_set` waits.
    #[tokio::test(flavor = "current_thread")]
    async fn led_write_does_not_block_the_runtime() {
        use std::ffi::CString;
        let dir = std::env::temp_dir().join(format!("tailvision-sup-led-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // No `timer` trigger: the soft path, whose first write is `trigger`.
        std::fs::write(dir.join("trigger"), "[none] heartbeat\n").unwrap();
        std::fs::write(dir.join("brightness"), "").unwrap();
        let mut led = Led::find_in(Some(&dir), &dir.join("run"));
        assert!(led.is_some());
        let fifo = dir.join("trigger");
        std::fs::remove_file(&fifo).unwrap();
        let c = CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        // Unblocks the write after 400 ms.
        let f2 = fifo.clone();
        let reader = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            let _ = std::fs::read(&f2);
        });
        let ticks = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let t2 = ticks.clone();
        let ticker = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(10)).await;
                t2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        // Let the ticker start before the write.
        tokio::task::yield_now().await;
        led_set(&mut led, Pattern::HOTSPOT).await;
        let n = ticks.load(std::sync::atomic::Ordering::SeqCst);
        ticker.abort();
        // A reader still blocked opening the FIFO (no write came) is let go
        // by a writer's open, so a broken `led_set` fails here, not hangs.
        let give_up = Instant::now() + Duration::from_secs(5);
        while !reader.is_finished() && Instant::now() < give_up {
            use std::os::unix::fs::OpenOptionsExt;
            let _ = std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&fifo);
            std::thread::sleep(Duration::from_millis(20));
        }
        reader.join().unwrap();
        let came_back = led.is_some();
        // Plain file again so the Led's Drop does not block on the FIFO, even
        // when an assert below fails.
        std::fs::remove_file(&fifo).unwrap();
        std::fs::write(&fifo, "").unwrap();
        drop(led);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(n >= 10, "runtime stalled during the LED write: {n} ticks");
        assert!(came_back, "the Led comes back after the write");
    }

    #[test]
    fn automatic_names() {
        assert!(is_automatic_name("tailvision"));
        assert!(is_automatic_name("tailvision-910f"));
        assert!(is_automatic_name("tailvision-0a3c"));
        assert!(!is_automatic_name("tailvision-1"));
        assert!(!is_automatic_name("tailvision-910F"));
        assert!(!is_automatic_name("tailvision-desk"));
        assert!(!is_automatic_name("tailvision-910f2"));
        assert!(!is_automatic_name("bench-cam"));
    }

    #[test]
    fn f1b_offline_tick_with_a_warm_scan_cache_restarts_a_dead_supplicant() {
        assert_eq!(
            client_action(false, false, "unavailable", false),
            ClientAction::Ensure
        );
        // Not for a live supplicant, an online unit, or a hotspot.
        assert_eq!(
            client_action(false, false, "disconnected", false),
            ClientAction::None
        );
        assert_eq!(
            client_action(true, false, "unavailable", false),
            ClientAction::None
        );
        assert_eq!(
            client_action(false, true, "unavailable", false),
            ClientAction::None
        );
        assert_eq!(
            client_action(false, false, "unavailable", true),
            ClientAction::Rescan
        );
    }

    #[tokio::test]
    async fn f1b_raise_hotspot_stays_down_when_the_rescan_brought_the_link_back() {
        // Online on the first look: no wait, no hotspot.
        assert!(link_back(Duration::from_secs(15), || async { true }).await);
        // Never back: the bounded wait gives up (zero limit: one look).
        let gave_up = tokio::time::timeout(
            Duration::from_secs(10),
            link_back(Duration::ZERO, || async { false }),
        )
        .await
        .expect("the bounded wait never gave up");
        assert!(!gave_up);
    }

    /// The radio in memory for `hotspot_up_with`: whether the link comes
    /// back, whether the hotspot comes up, and every call in order.
    struct FakeHotspot {
        link_back: bool,
        up_fails: bool,
        calls: std::sync::Mutex<Vec<String>>,
    }

    impl FakeHotspot {
        fn new(link_back: bool, up_fails: bool) -> Self {
            FakeHotspot {
                link_back,
                up_fails,
                calls: Default::default(),
            }
        }
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
        fn note(&self, c: &str) {
            self.calls.lock().unwrap().push(c.into());
        }
    }

    impl HotspotNet for FakeHotspot {
        async fn radio_on(&self) {
            self.note("radio_on");
        }
        async fn rescan(&self) {
            self.note("rescan");
        }
        async fn link_back(&self) -> bool {
            self.note("link_back");
            self.link_back
        }
        async fn hostname(&self) -> String {
            self.note("hostname");
            "bench-cam".into()
        }
        async fn hotspot_up(&self, ssid: &str) -> anyhow::Result<()> {
            self.note(&format!("hotspot_up {ssid}"));
            if self.up_fails {
                anyhow::bail!("no AP mode");
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn f1b_a_recheck_that_finds_the_link_back_raises_no_hotspot() {
        let st = NetState::default();
        let h = FakeHotspot::new(true, false);
        hotspot_up_with(&st, "tvtest-nonexistent0", &h, true).await;
        assert_eq!(h.calls(), ["radio_on", "rescan", "link_back"]);
        assert!(st.hotspot_since.lock().await.is_none());
        assert!(st.last_error.lock().await.is_none());
    }

    #[tokio::test]
    async fn a_hotspot_raised_on_purpose_does_not_wait_for_the_link() {
        // recheck false (reporting a Join, a leftover hotspot): no look at
        // the link, even when it is up; the hotspot comes up and its start
        // time is kept.
        for link in [false, true] {
            let st = NetState::default();
            let h = FakeHotspot::new(link, false);
            hotspot_up_with(&st, "tvtest-nonexistent0", &h, false).await;
            assert_eq!(
                h.calls(),
                [
                    "radio_on",
                    "rescan",
                    "hostname",
                    "hotspot_up bench-cam-setup"
                ],
                "{link}"
            );
            assert!(st.hotspot_since.lock().await.is_some(), "{link}");
            assert!(st.last_error.lock().await.is_none(), "{link}");
        }
    }

    #[tokio::test]
    async fn a_recheck_without_the_link_raises_the_hotspot() {
        let st = NetState::default();
        let h = FakeHotspot::new(false, false);
        hotspot_up_with(&st, "tvtest-nonexistent0", &h, true).await;
        assert_eq!(
            h.calls(),
            [
                "radio_on",
                "rescan",
                "link_back",
                "hostname",
                "hotspot_up bench-cam-setup"
            ]
        );
        assert!(st.hotspot_since.lock().await.is_some());
    }

    #[tokio::test]
    async fn a_failed_hotspot_is_reported_and_has_no_start_time() {
        let st = NetState::default();
        let h = FakeHotspot::new(false, true);
        hotspot_up_with(&st, "tvtest-nonexistent0", &h, false).await;
        assert!(st.hotspot_since.lock().await.is_none());
        assert_eq!(
            st.last_error.lock().await.as_deref(),
            Some("hotspot: no AP mode")
        );
    }

    /// The shipped `--hotspot-after` default (src/main.rs): 60 s.
    const GRACE: Duration = Duration::from_secs(60);
    const RETRY: Duration = Duration::from_secs(300);

    fn input(offline_for: u64) -> OfflineInput<'static> {
        OfflineInput {
            no_hotspot: false,
            hotspot_up: false,
            wifi_state: "disconnected",
            provisioning: false,
            hotspot_age: None,
            offline_for: Duration::from_secs(offline_for),
            offline_grace: GRACE,
            retry_every: RETRY,
        }
    }

    #[test]
    fn grace_period_holds_the_hotspot_back() {
        // First tick is 10 s after start; a slow or failing first poll
        // (reported as offline) must not raise the hotspot until the grace ends.
        for t in [0, 10, 30, 50, 59] {
            assert_eq!(offline_decision(&input(t)), Offline::Wait, "t={t}");
        }
        // The tick at 60 s is the first one that raises it: with 10 s ticks
        // that is 60-70 s after the link drops, not two minutes.
        assert_eq!(offline_decision(&input(60)), Offline::RaiseHotspot);
        assert_eq!(offline_decision(&input(500)), Offline::RaiseHotspot);
    }

    #[test]
    fn missing_radio_never_raises_hotspot() {
        let mut i = input(1000);
        i.wifi_state = "missing";
        assert_eq!(offline_decision(&i), Offline::Wait);
    }

    #[test]
    fn lost_access_point_counts_as_offline() {
        // Associated state gone ("disconnected", no connection): offline for
        // longer than the grace raises the hotspot.
        let mut i = input(130);
        i.wifi_state = "disconnected";
        assert_eq!(offline_decision(&i), Offline::RaiseHotspot);
        i.wifi_state = "connecting";
        assert_eq!(offline_decision(&i), Offline::RaiseHotspot);
    }

    fn cli(args: &[&str]) -> crate::Cli {
        use clap::Parser;
        crate::Cli::parse_from(std::iter::once("tailvision").chain(args.iter().copied()))
    }

    #[test]
    fn hotspot_wanted_without_flags_is_false() {
        assert!(!hotspot_wanted(&cli(&[])));
    }

    #[test]
    fn hotspot_wanted_with_hotspot_is_true() {
        assert!(hotspot_wanted(&cli(&["--hotspot"])));
    }

    #[test]
    fn hotspot_wanted_no_hotspot_wins() {
        assert!(!hotspot_wanted(&cli(&["--hotspot", "--no-hotspot"])));
    }

    #[test]
    fn hotspot_wanted_hotspot_after_alone_is_false() {
        assert!(!hotspot_wanted(&cli(&["--hotspot-after", "5"])));
    }

    #[test]
    fn no_hotspot_flag_disables_everything() {
        let mut i = input(1000);
        i.no_hotspot = true;
        assert_eq!(offline_decision(&i), Offline::Wait);
        i.hotspot_up = true;
        assert_eq!(offline_decision(&i), Offline::Wait);
    }

    #[test]
    fn hotspot_retries_saved_networks_when_due() {
        // Connectivity returning is detected by the retry (hotspot torn down,
        // saved networks tried); it is only started when due.
        let mut i = input(1000);
        i.hotspot_up = true;
        i.hotspot_age = Some(Duration::from_secs(10));
        assert_eq!(offline_decision(&i), Offline::Wait);
        i.hotspot_age = Some(RETRY);
        assert_eq!(offline_decision(&i), Offline::RetryIfSaved);
        // A hotspot with no start time is retried at once.
        i.hotspot_age = None;
        assert_eq!(offline_decision(&i), Offline::RetryIfSaved);
    }

    /// Drives `grace_start` and `offline_decision` like `run` does over
    /// ticks at `(seconds after start, what the tick saw)`, with the default
    /// `--hotspot-after` of 60 s and no hotspot up. Returns the decision of
    /// every offline tick.
    fn ticks(seen: &[(u64, Seen)]) -> Vec<(u64, Offline)> {
        let start = Instant::now();
        let mut since = start;
        let mut out = Vec::new();
        for &(t, s) in seen {
            let now = start + Duration::from_secs(t);
            since = grace_start(since, s, now);
            if s == Seen::Offline {
                let mut i = input(0);
                i.offline_for = now - since;
                out.push((t, offline_decision(&i)));
            }
        }
        out
    }

    fn every(from: u64, to: u64, s: Seen) -> impl Iterator<Item = (u64, Seen)> {
        (from..=to).step_by(10).map(move |t| (t, s))
    }

    #[test]
    fn offline_sample_after_an_unwatched_stretch_gets_the_full_grace() {
        // Online, then a two-minute "Go online" round trip (transition held, or
        // nmcli failing while NetworkManager restarts) the loop skips, then
        // the link is momentarily not up yet. The old start (last online
        // tick, 130 s back) raised the hotspot on that first sample.
        let seen: Vec<_> = every(10, 30, Seen::Online)
            .chain(every(40, 150, Seen::Unobserved))
            .chain([(160, Seen::Offline), (170, Seen::Online)])
            .collect();
        assert_eq!(ticks(&seen), vec![(160, Offline::Wait)]);
    }

    #[test]
    fn unwatched_stretch_then_real_loss_still_raises_after_the_grace() {
        let seen: Vec<_> = every(10, 30, Seen::Online)
            .chain(every(40, 150, Seen::Unobserved))
            .chain(every(160, 220, Seen::Offline))
            .collect();
        // Grace counted from the last unwatched tick (150 s): raised at 210 s.
        for (t, o) in ticks(&seen) {
            let want = if t >= 210 {
                Offline::RaiseHotspot
            } else {
                Offline::Wait
            };
            assert_eq!(o, want, "t={t}");
        }
    }

    #[test]
    fn restart_while_associated_never_raises_the_hotspot() {
        // S96tailvision restart with Wi-Fi still up: the first tick may not
        // read a status (Unobserved) or be slow (one offline sample), then
        // the default route is there again.
        let seen: Vec<_> = [(10, Seen::Unobserved), (20, Seen::Offline)]
            .into_iter()
            .chain(every(30, 600, Seen::Online))
            .collect();
        assert_eq!(ticks(&seen), vec![(20, Offline::Wait)]);
    }

    #[test]
    fn lost_access_point_after_long_uptime_raises_after_the_grace() {
        // Behaviour kept from before: losing the AP is offline, and the grace
        // runs from the last online tick.
        let seen: Vec<_> = every(10, 300, Seen::Online)
            .chain(every(310, 400, Seen::Offline))
            .collect();
        let d = ticks(&seen);
        for &(t, ref o) in &d {
            let want = if t >= 360 {
                Offline::RaiseHotspot
            } else {
                Offline::Wait
            };
            assert_eq!(*o, want, "t={t}");
        }
    }

    #[test]
    fn boot_without_network_raises_after_the_grace_from_start() {
        let d = ticks(&every(10, 70, Seen::Offline).collect::<Vec<_>>());
        assert_eq!(d.last(), Some(&(70, Offline::RaiseHotspot)));
        assert_eq!(d[d.len() - 2], (60, Offline::RaiseHotspot));
        assert_eq!(d[d.len() - 3], (50, Offline::Wait));
    }

    /// Whether `f` completes within a short wait (it must not, while the
    /// transition is held; it is not reached at all on the happy path).
    async fn completes<F: std::future::Future>(f: F) -> bool {
        tokio::time::timeout(Duration::from_millis(100), f)
            .await
            .is_ok()
    }

    #[tokio::test]
    async fn overlapping_transitions_keep_the_loop_out_until_the_last_ends() {
        // A double-clicked Join: the second waits for the first, and the
        // loop stays out until the second has ended too. With a flag the
        // first one's end cleared it while the second was still connecting.
        let st = std::sync::Arc::new(NetState::default());
        let first = st.begin_transition().await;
        assert!(st.try_begin_tick().is_none());
        let (started_tx, mut started_rx) = tokio::sync::oneshot::channel();
        let (finish_tx, finish_rx) = tokio::sync::oneshot::channel::<()>();
        let second = tokio::spawn({
            let st = st.clone();
            async move {
                let _t = st.begin_transition().await;
                started_tx.send(()).unwrap();
                finish_rx.await.unwrap();
            }
        });
        assert!(!completes(&mut started_rx).await, "ran concurrently");
        drop(first);
        started_rx.await.unwrap();
        assert!(st.try_begin_tick().is_none(), "loop let in mid-transition");
        finish_tx.send(()).unwrap();
        second.await.unwrap();
        assert!(st.try_begin_tick().is_some());
    }

    #[tokio::test]
    async fn join_waits_for_the_loops_tick() {
        // A Join arriving while the loop is mid-decision (or retrying saved
        // networks for a minute) waits for it rather than connecting while
        // the loop raises the hotspot.
        let st = NetState::default();
        let tick = st.try_begin_tick().expect("free");
        assert!(!completes(st.begin_transition()).await);
        drop(tick);
        assert!(completes(st.begin_transition()).await);
    }

    #[tokio::test]
    async fn panicking_transition_releases_the_loop() {
        // A Join that panics (spawned task) must not keep the loop out for
        // good: with a flag it was never cleared and the hotspot never came.
        let st = std::sync::Arc::new(NetState::default());
        let r = tokio::spawn({
            let st = st.clone();
            async move {
                let _t = st.begin_transition().await;
                panic!("transition failed");
            }
        })
        .await;
        assert!(r.is_err());
        assert!(st.try_begin_tick().is_some());
    }

    #[test]
    fn pending_provisioning_pins_the_hotspot() {
        let mut i = input(1000);
        i.hotspot_up = true;
        i.hotspot_age = Some(Duration::from_secs(9999));
        i.provisioning = true;
        assert_eq!(offline_decision(&i), Offline::Wait);
    }

    /// A network manager in memory: saved SSID -> password, and the one
    /// password each access point accepts. A failed connect puts back what
    /// was saved before, as both netmgr paths do.
    struct FakeNet {
        /// A failed connect of a network that was not saved before leaves
        /// the new entry behind (its cleanup failed), for forget to remove.
        leaves_new: bool,
        /// `saved_networks` fails.
        list_fails: bool,
        saved: std::sync::Mutex<Vec<(String, String)>>,
        accepts: Vec<(&'static str, &'static str)>,
        forgets: std::sync::Mutex<Vec<String>>,
    }

    impl FakeNet {
        fn new(leaves_new: bool, saved: &[(&str, &str)]) -> Self {
            FakeNet {
                leaves_new,
                list_fails: false,
                saved: std::sync::Mutex::new(
                    saved
                        .iter()
                        .map(|(s, p)| (s.to_string(), p.to_string()))
                        .collect(),
                ),
                accepts: vec![("Home", "good-password"), ("Cafe", "cafe-password")],
                forgets: Default::default(),
            }
        }
        fn saved(&self) -> Vec<(String, String)> {
            self.saved.lock().unwrap().clone()
        }
        fn forgets(&self) -> Vec<String> {
            self.forgets.lock().unwrap().clone()
        }
    }

    impl JoinNet for FakeNet {
        async fn saved_networks(&self) -> anyhow::Result<Vec<String>> {
            if self.list_fails {
                anyhow::bail!("listing failed");
            }
            Ok(self.saved().into_iter().map(|(s, _)| s).collect())
        }
        async fn connect(&self, _iface: &str, ssid: &str, psk: &str) -> anyhow::Result<()> {
            let mut saved = self.saved.lock().unwrap();
            let was_saved = saved.iter().any(|(s, _)| s == ssid);
            if self.accepts.contains(&(ssid, psk)) {
                saved.retain(|(s, _)| s != ssid);
                saved.push((ssid.into(), psk.into()));
                return Ok(());
            }
            if self.leaves_new && !was_saved {
                saved.push((ssid.into(), psk.into()));
            }
            anyhow::bail!("\"{ssid}\" did not associate")
        }
        async fn forget(&self, ssid: &str) -> anyhow::Result<()> {
            self.forgets.lock().unwrap().push(ssid.into());
            self.saved.lock().unwrap().retain(|(s, _)| s != ssid);
            Ok(())
        }
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(s, p)| (s.to_string(), p.to_string()))
            .collect()
    }

    #[tokio::test]
    async fn fault9_a_failed_join_keeps_the_saved_network() {
        // Review fault 9 and security review F3: "Home" works; someone
        // retypes its password wrong on the setup page or the USB console.
        // Both netmgr paths keep the old entry on a failed connect, and the
        // Join must not then forget it (on NetworkManager that deleted the
        // working profile and left the unit off Wi-Fi).
        for leaves_new in [false, true] {
            let net = FakeNet::new(leaves_new, &[("Home", "good-password")]);
            assert!(
                attempt_join(&net, "wlan0", "Home", "wrong-password")
                    .await
                    .is_err()
            );
            assert_eq!(
                net.saved(),
                pairs(&[("Home", "good-password")]),
                "{leaves_new}"
            );
            assert!(net.forgets().is_empty(), "{:?}", net.forgets());
        }
    }

    #[tokio::test]
    async fn a_failed_join_of_a_new_network_leaves_nothing_saved() {
        // A network that was not saved before is not saved after a failed
        // Join: forget removes what this attempt left (a no-op when connect
        // already cleaned up), and nothing else.
        for leaves_new in [false, true] {
            let net = FakeNet::new(leaves_new, &[("Home", "good-password")]);
            assert!(attempt_join(&net, "wlan0", "Cafe", "wrong").await.is_err());
            assert_eq!(
                net.saved(),
                pairs(&[("Home", "good-password")]),
                "{leaves_new}"
            );
            assert_eq!(net.forgets(), ["Cafe"], "{leaves_new}");
        }
    }

    #[tokio::test]
    async fn an_unreadable_saved_list_forgets_nothing() {
        let mut net = FakeNet::new(true, &[("Home", "good-password")]);
        net.list_fails = true;
        assert!(
            attempt_join(&net, "wlan0", "Home", "wrong-password")
                .await
                .is_err()
        );
        assert!(net.forgets().is_empty(), "{:?}", net.forgets());
        assert_eq!(net.saved(), pairs(&[("Home", "good-password")]));
    }

    #[tokio::test]
    async fn a_successful_join_saves_the_new_password() {
        for leaves_new in [false, true] {
            let net = FakeNet::new(leaves_new, &[("Home", "old-password")]);
            attempt_join(&net, "wlan0", "Home", "good-password")
                .await
                .unwrap();
            assert_eq!(net.saved(), pairs(&[("Home", "good-password")]));
            assert!(net.forgets().is_empty());
        }
    }

    /// The whole join path in memory: `FakeNet` for saving and connecting,
    /// plus what the rest of the Join sees, and a record of the hotspot.
    struct FakeJoin {
        net: FakeNet,
        internet: bool,
        tailscale_running: bool,
        /// What `login_link` answers.
        link: Option<Option<String>>,
        /// The hotspot is up when the console join starts.
        hotspot_up: std::sync::atomic::AtomicBool,
        hotspot_downs: AtomicU64,
        hotspot_raises: AtomicU64,
    }

    impl FakeJoin {
        fn new(saved: &[(&str, &str)]) -> Self {
            FakeJoin {
                net: FakeNet::new(true, saved),
                internet: true,
                tailscale_running: false,
                link: Some(Some("https://login.tailscale.com/a/abc".into())),
                hotspot_up: Default::default(),
                hotspot_downs: AtomicU64::new(0),
                hotspot_raises: AtomicU64::new(0),
            }
        }
        fn raises(&self) -> u64 {
            self.hotspot_raises.load(Ordering::SeqCst)
        }
    }

    impl JoinNet for FakeJoin {
        async fn saved_networks(&self) -> anyhow::Result<Vec<String>> {
            self.net.saved_networks().await
        }
        async fn connect(&self, iface: &str, ssid: &str, psk: &str) -> anyhow::Result<()> {
            self.net.connect(iface, ssid, psk).await
        }
        async fn forget(&self, ssid: &str) -> anyhow::Result<()> {
            self.net.forget(ssid).await
        }
    }

    impl JoinPath for FakeJoin {
        async fn hotspot_down(&self) {
            self.hotspot_downs.fetch_add(1, Ordering::SeqCst);
            self.hotspot_up.store(false, Ordering::SeqCst);
        }
        async fn hotspot_down_if_up(&self) {
            if self.hotspot_up.load(Ordering::SeqCst) {
                self.hotspot_down().await;
            }
        }
        async fn wifi_ip(&self) -> Option<String> {
            Some("192.0.2.7".into())
        }
        async fn internet_reachable(&self) -> bool {
            self.internet
        }
        async fn tailscale_running(&self) -> bool {
            self.tailscale_running
        }
        async fn login_link(&self) -> Option<Option<String>> {
            self.link.clone()
        }
        async fn raise_hotspot(&self) {
            self.hotspot_raises.fetch_add(1, Ordering::SeqCst);
            self.hotspot_up.store(true, Ordering::SeqCst);
        }
    }

    /// The flag sets that matter to the hotspot gate.
    const HOTSPOT_FLAGS: [&[&str]; 4] = [
        &[],
        &["--hotspot"],
        &["--hotspot", "--no-hotspot"],
        &["--hotspot-after", "5"],
    ];

    #[tokio::test]
    async fn a_failed_console_join_raises_no_hotspot() {
        // The USB console reports a failed join on the cable; the hotspot
        // stays down whatever the flags (with --hotspot the offline loop,
        // not the join, decides on it).
        for flags in HOTSPOT_FLAGS {
            let st = NetState::default();
            let j = FakeJoin::new(&[("Home", "good-password")]);
            let r = console_join_with(&st, &cli(flags), &j, "Home", "wrong-password").await;
            assert!(r.is_err(), "{flags:?}");
            assert_eq!(j.raises(), 0, "{flags:?}");
            assert!(st.hotspot_since.lock().await.is_none(), "{flags:?}");
            assert!(st.provisioning.lock().await.is_none(), "{flags:?}");
        }
    }

    #[tokio::test]
    async fn a_failed_web_join_raises_the_hotspot_only_when_wanted() {
        // The setup page's Join comes back to the hotspot to report a
        // failure only with --hotspot; without it no hotspot comes up.
        for flags in HOTSPOT_FLAGS {
            let c = cli(flags);
            let st = NetState::default();
            let j = FakeJoin::new(&[]);
            join_with(&st, &c, &j, "Cafe", "wrong").await;
            assert_eq!(j.raises(), u64::from(hotspot_wanted(&c)), "{flags:?}");
            let p = st.provisioning.lock().await.clone().expect("result kept");
            assert!(!p.wifi_ok, "{flags:?}");
            // The page shows which network the result is for.
            assert_eq!(p.ssid, "Cafe", "{flags:?}");
            assert!(p.error.unwrap().contains("Cafe"), "{flags:?}");
        }
        assert_eq!(
            [false, true, false, false],
            HOTSPOT_FLAGS.map(|f| hotspot_wanted(&cli(f)))
        );
    }

    #[tokio::test]
    async fn a_successful_console_join_goes_online_without_the_hotspot() {
        for flags in HOTSPOT_FLAGS {
            let st = NetState::default();
            *st.hotspot_since.lock().await = Some(Instant::now());
            *st.provisioning.lock().await = Some(joined("Old"));
            st.set_error("old failure").await;
            let j = FakeJoin::new(&[("Home", "good-password")]);
            j.hotspot_up.store(true, Ordering::SeqCst);
            let online = console_join_with(&st, &cli(flags), &j, "Cafe", "cafe-password")
                .await
                .unwrap();
            assert!(online, "{flags:?}");
            assert_eq!(j.hotspot_downs.load(Ordering::SeqCst), 1, "{flags:?}");
            assert_eq!(j.raises(), 0, "{flags:?}");
            assert!(!j.hotspot_up.load(Ordering::SeqCst), "{flags:?}");
            assert!(st.hotspot_since.lock().await.is_none(), "{flags:?}");
            assert!(st.provisioning.lock().await.is_none(), "{flags:?}");
            assert!(st.last_error.lock().await.is_none(), "{flags:?}");
            assert_eq!(
                j.net.saved(),
                pairs(&[("Home", "good-password"), ("Cafe", "cafe-password")])
            );
        }
    }

    #[tokio::test]
    async fn a_console_join_without_internet_reports_it() {
        let st = NetState::default();
        let mut j = FakeJoin::new(&[]);
        j.internet = false;
        let online = console_join_with(&st, &cli(&[]), &j, "Home", "good-password")
            .await
            .unwrap();
        assert!(!online);
        assert_eq!(j.hotspot_downs.load(Ordering::SeqCst), 0, "was not up");
        assert_eq!(j.raises(), 0);
    }

    #[tokio::test]
    async fn a_successful_web_join_on_the_tailnet_stays_online() {
        // Already logged in (seen at once, or reached during the login
        // wait): the unit stays on the network, even with --hotspot.
        for (running, link) in [(true, None), (false, Some(None))] {
            for flags in HOTSPOT_FLAGS {
                let st = NetState::default();
                *st.hotspot_since.lock().await = Some(Instant::now());
                let mut j = FakeJoin::new(&[]);
                j.tailscale_running = running;
                j.link = link.clone();
                join_with(&st, &cli(flags), &j, "Home", "good-password").await;
                assert_eq!(j.raises(), 0, "{flags:?}");
                assert!(st.hotspot_since.lock().await.is_none(), "{flags:?}");
                let p = st.provisioning.lock().await.clone().unwrap();
                assert!(p.wifi_ok && p.tailscale_running && p.internet, "{p:?}");
                assert_eq!(p.ip.as_deref(), Some("192.0.2.7"));
            }
        }
    }

    #[tokio::test]
    async fn a_web_join_needing_a_login_reports_back_only_when_wanted() {
        // Joined, but Tailscale needs its link approved (or the network has
        // no Internet): the outcome is kept for the page, and the hotspot
        // comes back to show it only with --hotspot.
        for (internet, link) in [
            (
                true,
                Some(Some("https://login.tailscale.com/a/abc".to_string())),
            ),
            (true, None),
            (false, None),
        ] {
            for flags in HOTSPOT_FLAGS {
                let c = cli(flags);
                let st = NetState::default();
                let mut j = FakeJoin::new(&[]);
                j.internet = internet;
                j.link = link.clone();
                join_with(&st, &c, &j, "Home", "good-password").await;
                assert_eq!(j.raises(), u64::from(hotspot_wanted(&c)), "{flags:?}");
                let p = st.provisioning.lock().await.clone().unwrap();
                assert!(p.wifi_ok && !p.tailscale_running, "{p:?}");
                assert_eq!(p.auth_url, link.clone().flatten());
                assert_eq!(p.note.is_some(), p.auth_url.is_none(), "{p:?}");
            }
        }
    }

    #[tokio::test]
    async fn a_failed_join_forgets_only_the_network_it_created() {
        // Through both join paths: a wrong password for a saved network
        // keeps it and forgets nothing; for a new network only that one is
        // forgotten, never another saved profile.
        let paths: [&str; 2] = ["console", "web"];
        for path in paths {
            for (ssid, forgets) in [("Home", &[][..]), ("Cafe", &["Cafe"][..])] {
                let st = NetState::default();
                let j = FakeJoin::new(&[("Home", "good-password"), ("Work", "work-pw")]);
                if path == "console" {
                    assert!(
                        console_join_with(&st, &cli(&[]), &j, ssid, "wrong")
                            .await
                            .is_err()
                    );
                } else {
                    join_with(&st, &cli(&["--hotspot"]), &j, ssid, "wrong").await;
                }
                assert_eq!(j.net.forgets(), forgets, "{path} {ssid}");
                assert_eq!(
                    j.net.saved(),
                    pairs(&[("Home", "good-password"), ("Work", "work-pw")]),
                    "{path} {ssid}"
                );
            }
        }
    }

    /// A slow network for "Go online": `activate` signals `entered`, then
    /// waits for `release` before answering `activate_ok`; Tailscale comes
    /// up (`running`) or not.
    struct SlowOnline {
        activate_ok: bool,
        running: bool,
        entered: tokio::sync::Notify,
        release: tokio::sync::Notify,
        hotspot_raised: std::sync::atomic::AtomicBool,
    }

    impl SlowOnline {
        fn new(activate_ok: bool, running: bool) -> Self {
            SlowOnline {
                activate_ok,
                running,
                entered: Default::default(),
                release: Default::default(),
                hotspot_raised: Default::default(),
            }
        }
    }

    impl OnlineNet for SlowOnline {
        async fn hotspot_down(&self) {}
        async fn activate(&self, ssid: &str) -> anyhow::Result<()> {
            self.entered.notify_one();
            self.release.notified().await;
            if self.activate_ok {
                Ok(())
            } else {
                anyhow::bail!("\"{ssid}\" is out of range")
            }
        }
        async fn ensure_login(&self) {}
        async fn wait_running(&self) -> bool {
            self.running
        }
        async fn auth_url(&self) -> Option<String> {
            Some("https://login.example/fresh".into())
        }
        async fn raise_hotspot(&self) {
            self.hotspot_raised
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    fn joined(ssid: &str) -> Provisioning {
        Provisioning {
            ssid: ssid.into(),
            wifi_ok: true,
            auth_url: Some("https://login.example/old".into()),
            ..Default::default()
        }
    }

    /// Runs "Go online" with `on`, cancels while `activate` is in flight
    /// (or not, with `cancel` false), lets it finish and returns the Join
    /// result left behind.
    async fn go_online_cancelled_midway(on: SlowOnline, cancel: bool) -> Option<Provisioning> {
        let st = std::sync::Arc::new(NetState::default());
        *st.provisioning.lock().await = Some(joined("Home"));
        let on = std::sync::Arc::new(on);
        let task = tokio::spawn({
            let (st, on) = (st.clone(), on.clone());
            async move { go_online_with(&st, &*on).await }
        });
        // Bounded, so a Go online that never reaches `activate` fails the
        // test instead of hanging it.
        tokio::time::timeout(Duration::from_secs(5), on.entered.notified())
            .await
            .expect("go online never brought the network up");
        if cancel {
            // POST /api/cancel: answered at once, the transition still runs.
            assert!(
                completes(st.cancel_provisioning()).await,
                "cancel waited for the transition"
            );
            assert!(st.provisioning.lock().await.is_none());
        }
        on.release.notify_one();
        tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .expect("go online hung")
            .unwrap();
        // The unit is offline either way, so the hotspot comes back.
        assert!(
            on.hotspot_raised.load(std::sync::atomic::Ordering::SeqCst)
                || on.running && on.activate_ok
        );
        st.provisioning.lock().await.clone()
    }

    #[tokio::test]
    async fn cancel_during_go_online_is_not_undone_when_tailscale_stays_down() {
        // The audit handoff: Go online came back to the hotspot and wrote
        // its note back over the Cancel, so the abandoned Join reappeared.
        let left = go_online_cancelled_midway(SlowOnline::new(true, false), true).await;
        assert!(left.is_none(), "Cancel overwritten: {left:?}");
    }

    #[tokio::test]
    async fn cancel_during_go_online_is_not_undone_when_the_network_fails() {
        let left = go_online_cancelled_midway(SlowOnline::new(false, false), true).await;
        assert!(left.is_none(), "Cancel overwritten: {left:?}");
    }

    #[tokio::test]
    async fn go_online_without_cancel_still_reports_back() {
        // Unchanged: with no Cancel the note and the fresh link come back,
        // and a Go online that reaches the tailnet clears the Join result.
        let p = go_online_cancelled_midway(SlowOnline::new(true, false), false)
            .await
            .expect("result kept");
        assert!(p.note.unwrap().contains("not logged in"));
        assert_eq!(p.auth_url.as_deref(), Some("https://login.example/fresh"));
        let p = go_online_cancelled_midway(SlowOnline::new(false, false), false)
            .await
            .expect("result kept");
        assert!(p.note.unwrap().contains("out of range"));
        assert!(
            go_online_cancelled_midway(SlowOnline::new(true, true), false)
                .await
                .is_none()
        );
        assert!(
            go_online_cancelled_midway(SlowOnline::new(true, true), true)
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_new_join_after_a_cancel_is_reported_by_the_next_go_online() {
        // The Cancel only voids the Go online that was in flight: the next
        // one, started after a fresh Join, reports back as usual.
        let st = NetState::default();
        *st.provisioning.lock().await = Some(joined("Home"));
        st.cancel_provisioning().await;
        *st.provisioning.lock().await = Some(joined("Cafe"));
        let on = SlowOnline::new(true, false);
        on.release.notify_one();
        go_online_with(&st, &on).await;
        let p = st.provisioning.lock().await.clone().expect("result kept");
        assert_eq!(p.ssid, "Cafe");
        assert!(p.note.is_some());
    }

    #[tokio::test]
    async fn set_error_stores_the_text() {
        let n = NetState::default();
        assert_eq!(n.last_error.lock().await.as_deref(), None);
        n.set_error("boom").await;
        assert_eq!(n.last_error.lock().await.as_deref(), Some("boom"));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn unit_suffix_is_the_last_four_mac_digits() {
        // The loopback interface has an all-zero 12-digit MAC.
        assert_eq!(unit_suffix("lo").as_deref(), Some("0000"));
        assert_eq!(unit_suffix("tvtest-nonexistent0"), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn hotspot_ssid_follows_the_hostname() {
        assert_eq!(hotspot_ssid("tailvision", "lo"), "tailvision-0000-setup");
        assert_eq!(
            hotspot_ssid("tailvision", "tvtest-nonexistent0"),
            "tailvision-setup"
        );
        assert_eq!(hotspot_ssid("bench-cam", "lo"), "bench-cam-setup");
    }

    /// A hit on the second poll is the only way to tell a correct deadline
    /// from one in the past; the limit is long so load cannot expire it.
    #[tokio::test]
    async fn wait_for_polls_until_true_and_gives_up_at_the_deadline() {
        use std::sync::atomic::AtomicUsize;
        let n = AtomicUsize::new(0);
        assert!(
            wait_for(Duration::from_secs(600), || async {
                n.fetch_add(1, Ordering::SeqCst) >= 1
            })
            .await
        );
        assert_eq!(n.load(Ordering::SeqCst), 2);
        // Never true with a zero limit: one poll, then false.
        let m = AtomicUsize::new(0);
        assert!(
            !wait_for(Duration::ZERO, || async {
                m.fetch_add(1, Ordering::SeqCst);
                false
            })
            .await
        );
        assert_eq!(m.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn wait_for_some_returns_the_first_hit() {
        use std::sync::atomic::AtomicUsize;
        let n = AtomicUsize::new(0);
        let got = wait_for_some(Duration::from_secs(600), || async {
            (n.fetch_add(1, Ordering::SeqCst) >= 1).then_some(7)
        })
        .await;
        assert_eq!(got, Some(7));
        assert_eq!(n.load(Ordering::SeqCst), 2);
        let m = AtomicUsize::new(0);
        let none = wait_for_some::<u8, _, _>(Duration::ZERO, || async {
            m.fetch_add(1, Ordering::SeqCst);
            None
        })
        .await;
        assert_eq!(none, None);
        assert_eq!(m.load(Ordering::SeqCst), 1);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn uptime_stamp_has_the_documented_shape() {
        let s = chrono_like_now();
        let secs = s.strip_suffix("s after boot").expect(&s);
        assert!(secs.parse::<f64>().is_ok(), "{s}");
    }

    /// An `App` whose status file is `status` (empty: none); only `cli` and
    /// `net` matter to the functions under test.
    fn state_app(dir: &std::path::Path, status: &str) -> App {
        use clap::Parser;
        use std::sync::Arc;
        let cli = Arc::new(crate::Cli::parse_from([
            "tailvision",
            "--state-dir",
            dir.to_str().unwrap(),
            "--status-file",
            status,
        ]));
        let config = Arc::new(tokio::sync::RwLock::new(Default::default()));
        let store = Arc::new(crate::config::Store::new(dir));
        let corners = Arc::new(crate::pipeline::CornerCache::default());
        let backend = crate::capture::Backend::default();
        App {
            hotspot_password: Arc::new("password".into()),
            wifi_country: None,
            camera: crate::Camera {
                cli: cli.clone(),
                backend: backend.clone(),
                config: config.clone(),
                store: store.clone(),
                queue: Default::default(),
                corners: corners.clone(),
                lens: None,
                lens_fixed: false,
            },
            cli,
            config,
            store,
            net: Arc::new(NetState::default()),
            login: Arc::new(tailscale::Login::default()),
            corners,
            gadget: None,
            backend,
        }
    }

    /// A fresh scratch directory, removed again when the guard drops.
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let d =
                std::env::temp_dir().join(format!("tailvision-sup-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Scratch(d)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn g4_cancel_provisioning_drops_the_join_result() {
        let dir = Scratch::new("cancel");
        let app = state_app(&dir.0, "");
        *app.net.provisioning.lock().await = Some(Provisioning::default());
        cancel_provisioning(&app).await;
        let (p, cancels) = app.net.provisioning_now().await;
        assert!(p.is_none(), "{p:?}");
        // Counted, so a Go online in flight does not write its result back.
        assert_eq!(cancels, 1);
    }

    #[tokio::test]
    async fn g4_stay_online_keeps_the_result_and_ends_the_hotspot_period() {
        let dir = Scratch::new("stay");
        let app = state_app(&dir.0, "");
        *app.net.hotspot_since.lock().await = Some(Instant::now());
        let p = Provisioning {
            ssid: "net-a".into(),
            wifi_ok: true,
            ..Default::default()
        };
        stay_online(&app.net, p).await;
        assert!(app.net.hotspot_since.lock().await.is_none());
        let got = app.net.provisioning.lock().await.clone().unwrap();
        assert!(got.tailscale_running, "{got:?}");
        assert!(got.wifi_ok, "{got:?}");
        assert_eq!(got.ssid, "net-a");
    }

    #[tokio::test]
    async fn g4_write_status_writes_the_state_and_rewrites_only_on_change() {
        let dir = Scratch::new("status");
        let path = dir.0.join("status.txt");
        let app = state_app(&dir.0, path.to_str().unwrap());
        app.net.set_error("boom").await;
        let wifi = netmgr::WifiStatus {
            state: "connected".into(),
            connection: Some("net-a".into()),
            ip: Some("addr-a".into()),
        };
        let ts = tailscale::Status {
            backend_state: "Running".into(),
            dns_name: Some("unit-a".into()),
            ..Default::default()
        };
        let mut last = String::new();
        write_status(&app, &mut last, &wifi, true, &ts).await;
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("tailvision status\nhostname: "), "{text}");
        assert!(text.contains("\nwifi: connected net-a addr-a\n"), "{text}");
        assert!(text.contains("\nonline: true\n"), "{text}");
        assert!(text.contains("\ntailscale: Running unit-a\n"), "{text}");
        assert!(text.contains("\nlast error: boom\n"), "{text}");
        assert!(text.contains("\nupdated: "), "{text}");
        // `last` is the text without its timestamp, which changes every time.
        assert!(text.starts_with(&last) && !last.is_empty(), "{last}");
        assert!(!last.contains("updated:"), "{last}");

        // Same state: the file is left alone.
        std::fs::remove_file(&path).unwrap();
        write_status(&app, &mut last, &wifi, true, &ts).await;
        assert!(!path.exists(), "an unchanged state must not be rewritten");

        // Changed state, and the fields that may be absent: rewritten.
        *app.net.last_error.lock().await = None;
        let wifi = netmgr::WifiStatus {
            state: "disconnected".into(),
            ..Default::default()
        };
        let ts = tailscale::Status {
            backend_state: "Stopped".into(),
            ..Default::default()
        };
        write_status(&app, &mut last, &wifi, false, &ts).await;
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\nwifi: disconnected -\n"), "{text}");
        assert!(text.contains("\nonline: false\n"), "{text}");
        assert!(text.contains("\ntailscale: Stopped -\n"), "{text}");
        assert!(text.contains("\nlast error: -\n"), "{text}");
    }

    /// The hostname and Tailscale in memory for `ensure_unique_hostname_with`.
    struct FakeNaming {
        host: Option<&'static str>,
        suffix: Option<&'static str>,
        set_fails: bool,
        node_fails: bool,
        calls: std::sync::Mutex<Vec<String>>,
    }

    impl FakeNaming {
        fn new(host: Option<&'static str>, suffix: Option<&'static str>) -> Self {
            FakeNaming {
                host,
                suffix,
                set_fails: false,
                node_fails: false,
                calls: Default::default(),
            }
        }
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
        fn note(&self, c: String) {
            self.calls.lock().unwrap().push(c);
        }
    }

    impl Naming for FakeNaming {
        async fn hostname(&self) -> anyhow::Result<String> {
            self.host
                .map(String::from)
                .ok_or_else(|| anyhow::anyhow!("no hostname"))
        }
        fn unit_suffix(&self, _wifi_iface: &str) -> Option<String> {
            self.suffix.map(String::from)
        }
        async fn set_hostname(&self, name: &str) -> anyhow::Result<()> {
            self.note(format!("set_hostname {name}"));
            if self.set_fails {
                anyhow::bail!("denied");
            }
            Ok(())
        }
        async fn set_node_name(&self, name: &str) -> anyhow::Result<()> {
            self.note(format!("set_node_name {name}"));
            if self.node_fails {
                anyhow::bail!("not logged in");
            }
            Ok(())
        }
    }

    async fn naming_calls(n: &FakeNaming) -> Vec<String> {
        ensure_unique_hostname_with(n, "wlan0").await;
        n.calls()
    }

    #[tokio::test]
    async fn the_image_name_becomes_the_unit_name_without_a_node_rename() {
        let n = FakeNaming::new(Some("tailvision"), Some("ab12"));
        assert_eq!(naming_calls(&n).await, ["set_hostname tailvision-ab12"]);
    }

    #[tokio::test]
    async fn a_card_moved_to_another_board_renames_host_and_node() {
        let n = FakeNaming::new(Some("tailvision-0001"), Some("ab12"));
        assert_eq!(
            naming_calls(&n).await,
            [
                "set_hostname tailvision-ab12",
                "set_node_name tailvision-ab12"
            ]
        );
    }

    #[tokio::test]
    async fn a_name_that_already_matches_is_left_alone() {
        let n = FakeNaming::new(Some("tailvision-ab12"), Some("ab12"));
        assert!(naming_calls(&n).await.is_empty());
    }

    #[tokio::test]
    async fn a_chosen_name_is_left_alone() {
        let n = FakeNaming::new(Some("bench-cam"), Some("ab12"));
        assert!(naming_calls(&n).await.is_empty());
    }

    #[tokio::test]
    async fn an_unreadable_hostname_or_missing_suffix_changes_nothing() {
        let n = FakeNaming::new(None, Some("ab12"));
        assert!(naming_calls(&n).await.is_empty());
        let n = FakeNaming::new(Some("tailvision"), None);
        assert!(naming_calls(&n).await.is_empty());
    }

    #[tokio::test]
    async fn a_failed_hostname_change_does_not_rename_the_node() {
        let mut n = FakeNaming::new(Some("tailvision-0001"), Some("ab12"));
        n.set_fails = true;
        assert_eq!(naming_calls(&n).await, ["set_hostname tailvision-ab12"]);
    }

    #[tokio::test]
    async fn a_failed_node_rename_is_only_logged() {
        let mut n = FakeNaming::new(Some("tailvision-0001"), Some("ab12"));
        n.node_fails = true;
        assert_eq!(naming_calls(&n).await.len(), 2);
    }
}
