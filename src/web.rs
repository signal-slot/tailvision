//! The setup page (`/`), its JSON API, and the access checks in front of everything.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use axum::Json;
use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Redirect, Response};

use crate::App;
use crate::config::{self, Config};
use crate::{netmgr, supervisor, tailscale};

// ------------------------------------------------------------------ auth

/// Who is asking, decided by the network path, not by a password.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Client {
    /// On the setup hotspot: whoever holds its WPA2 password is standing next
    /// to the unit.
    Hotspot,
    /// A tailnet peer: Tailscale has already authenticated it, and the
    /// tailnet's ACL decides who gets here at all.
    Tailnet,
    /// Anything else (the LAN the unit joined, a port forward, ...): no
    /// identity to go by.
    Other,
}

/// Gate. The setup page and its API are open to the hotspot and the tailnet
/// and closed to everyone else. `/mcp` and the JPEGs are open to the hotspot
/// and the tailnet too; from anywhere else they need the access key as a
/// bearer token (or `?key=` for `/shot.jpg`), which is what an agent on the
/// same Wi-Fi uses. Nobody ever types the key into a browser.
///
/// The same layer also checks the `Host` header against the unit's own
/// names and addresses (DNS rebinding), asks state-changing `/api/` calls
/// for a header a cross-site form cannot send (CSRF), and adds the
/// anti-framing and referrer headers to every response, rejections too.
/// It lives here because it is the only hook `main()` gives this module.
/// The token of an `Authorization: Bearer <token>` value. The scheme is
/// case-insensitive (RFC 9110 11.1) and must be followed by at least one
/// space or tab; surrounding whitespace around the token is ignored.
fn bearer_token(auth: &str) -> Option<&str> {
    let (scheme, rest) = auth.split_once([' ', '\t'])?;
    scheme.eq_ignore_ascii_case("bearer").then(|| rest.trim())
}

pub async fn require_key(State(app): State<App>, req: Request<Body>, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    let ends_session = req.method() == Method::DELETE && path.starts_with("/mcp");
    let mut resp = gate(&app, req, next).await;
    if ends_session && resp.status() == StatusCode::ACCEPTED {
        // rmcp answers a session DELETE with 202; the Python MCP SDK accepts
        // only 200, 204 or 405 and warns on every close.
        *resp.status_mut() = StatusCode::NO_CONTENT;
        *resp.body_mut() = Body::empty();
        resp.headers_mut().remove(header::CONTENT_LENGTH);
        resp.headers_mut().remove(header::CONTENT_TYPE);
    }
    add_security_headers(&path, resp.headers_mut());
    resp
}

async fn gate(app: &App, req: Request<Body>, next: Next) -> Response {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0);
    let client = match peer {
        Some(peer) => classify(app, peer).await,
        None => Client::Other,
    };
    if let Some(host) = request_host(&req) {
        let allowed = host_allowed(app, &host).await;
        match host_verdict(client, allowed, &host, req.uri().path()) {
            HostVerdict::Pass => {}
            HostVerdict::Portal => {
                return Redirect::temporary(&portal_url(kernel_hostname().as_deref()))
                    .into_response();
            }
            HostVerdict::Reject => {
                return (
                    StatusCode::MISDIRECTED_REQUEST,
                    "unknown Host: use the unit's name, its .local or tailnet name, or one of its addresses\n",
                )
                    .into_response();
            }
        }
    }
    if needs_csrf_header(&req) && !has_csrf_header(&req) {
        return (
            StatusCode::FORBIDDEN,
            "refused: send Content-Type: application/json or X-Tailvision: 1\n",
        )
            .into_response();
    }
    if client != Client::Other {
        return next.run(req).await;
    }
    let path = req.uri().path();
    let api = path.starts_with("/mcp")
        || path.ends_with(".jpg")
        || path == "/record.mp4"
        || path.starts_with("/recordings/");
    if api {
        let key = app.config.read().await.mcp_key.clone().unwrap_or_default();
        let auth = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let ok = !key.is_empty()
            && (bearer_token(auth) == Some(key.as_str())
                || (path == "/shot.jpg"
                    && query_param(req.uri().query(), "key").as_deref() == Some(key.as_str())));
        if ok {
            return next.run(req).await;
        }
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
            "unauthorized: set Authorization: Bearer <access key>\n",
        )
            .into_response();
    }
    (
        StatusCode::FORBIDDEN,
        "The setup page is reachable from the setup hotspot and from the tailnet only.\n",
    )
        .into_response()
}

/// `X-Frame-Options`, CSP `frame-ancestors` and `Referrer-Policy`, unless a
/// handler set its own. The CSP is [`csp_for`] the request path.
fn add_security_headers(path: &str, h: &mut header::HeaderMap) {
    use header::HeaderValue;
    for (name, value) in [
        (header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")),
        (header::CONTENT_SECURITY_POLICY, csp_for(path)),
        (
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ),
    ] {
        if !h.contains_key(&name) {
            h.insert(name, value);
        }
    }
}

/// The CSP every response carries: it must not be framed.
const CSP_DEFAULT: &str = "frame-ancestors 'none'";

/// The `Content-Security-Policy` for a response to `path`. The setup page
/// (`/`) gets [`setup_page_csp`], every other path [`CSP_DEFAULT`].
fn csp_for(path: &str) -> header::HeaderValue {
    if path == "/" {
        setup_page_csp().clone()
    } else {
        header::HeaderValue::from_static(CSP_DEFAULT)
    }
}

/// The setup page's CSP: [`CSP_DEFAULT`] plus `script-src` allowing exactly
/// the inline `<script>` blocks of the embedded `src/setup.html` by their
/// SHA-256 (computed once, from the page as built, so an edited script never
/// goes out with a stale hash), `object-src 'none'` and `base-uri 'none'`.
///
/// No `default-src`: the page styles itself with a `<style>` block and
/// `style=` attributes, which a `default-src` without `'unsafe-inline'`
/// would block. Every response to `/` carries it, the gate's 403/421
/// included, so one policy belongs to the setup URL.
fn setup_page_csp() -> &'static header::HeaderValue {
    static CSP: LazyLock<header::HeaderValue> = LazyLock::new(|| {
        let csp = csp_with_script_hashes(SETUP_PAGE);
        header::HeaderValue::from_str(&csp).expect("CSP is a valid header value")
    });
    &CSP
}

/// The setup page as embedded in the binary.
const SETUP_PAGE: &str = include_str!("setup.html");

/// The text of every inline `<script>` element of `page` (one without a
/// `src` attribute), as a browser hashes it: CRLF and lone CR become LF.
fn inline_scripts(page: &str) -> Vec<String> {
    let lower = page.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(open) = lower[at..].find("<script").map(|i| at + i) {
        let after_name = open + "<script".len();
        // `<scripts>` or similar is not a script tag
        if !lower[after_name..].starts_with(|c: char| c == '>' || c.is_ascii_whitespace()) {
            at = after_name;
            continue;
        }
        let Some(tag_end) = lower[open..].find('>').map(|i| open + i) else {
            break;
        };
        let Some(close) = lower[tag_end..].find("</script").map(|i| tag_end + i) else {
            break;
        };
        let has_src = lower[after_name..tag_end]
            .split_ascii_whitespace()
            .any(|attr| attr == "src" || attr.starts_with("src="));
        if !has_src {
            let text = page[tag_end + 1..close]
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            out.push(text);
        }
        at = close;
    }
    out
}

/// `'sha256-<base64>'` of one script text.
fn script_hash_source(script: &str) -> String {
    use base64::Engine as _;
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(script.as_bytes());
    format!(
        "'sha256-{}'",
        base64::engine::general_purpose::STANDARD.encode(digest.as_slice())
    )
}

/// [`CSP_DEFAULT`]; `script-src` with one hash per inline script of `page`
/// (`'none'` if it has none); `object-src 'none'`; `base-uri 'none'`.
fn csp_with_script_hashes(page: &str) -> String {
    let hashes: Vec<String> = inline_scripts(page)
        .iter()
        .map(|s| script_hash_source(s))
        .collect();
    let script_src = if hashes.is_empty() {
        "'none'".to_string()
    } else {
        hashes.join(" ")
    };
    format!("{CSP_DEFAULT}; script-src {script_src}; object-src 'none'; base-uri 'none'")
}

// ------------------------------------------------------------------ Host allow-list

/// The request's `Host` (or the authority of an absolute-form URI). `None`
/// when there is none (HTTP/1.0); a header that is not text yields an empty
/// string, which no allow-list entry matches.
fn request_host(req: &Request<Body>) -> Option<String> {
    match req.headers().get(header::HOST) {
        Some(v) => Some(v.to_str().unwrap_or("").to_string()),
        None => req.uri().authority().map(|a| a.as_str().to_string()),
    }
}

/// A `Host` value without port and trailing dot, lower case. Bracketed IPv6
/// literals lose their brackets.
fn normalize_host(raw: &str) -> String {
    let h = raw.trim();
    let h = match h.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(""),
        None => match h.rsplit_once(':') {
            Some((name, port))
                if !name.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) =>
            {
                name
            }
            _ => h,
        },
    };
    h.trim_end_matches('.').to_ascii_lowercase()
}

/// `name` is `host` or `host.local` (case-insensitive; `host` may carry a
/// trailing newline or dot).
fn is_name_of(name: &str, host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    !host.is_empty() && (name == host || name.strip_suffix(".local") == Some(host.as_str()))
}

/// A literal address this unit answers on: loopback, the hotspot address,
/// or any address of a local interface (a bind to it succeeds).
fn is_own_ip(ip: IpAddr) -> bool {
    let ip = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        v4 => v4,
    };
    if ip.is_loopback() || ip.to_string() == HOTSPOT_ADDRESS {
        return true;
    }
    let special = match ip {
        IpAddr::V4(v4) => v4.is_unspecified() || v4.is_multicast() || v4.is_broadcast(),
        IpAddr::V6(v6) => v6.is_unspecified() || v6.is_multicast(),
    };
    !special && std::net::UdpSocket::bind(SocketAddr::new(ip, 0)).is_ok()
}

/// Whether `raw` (a `Host` header) names this unit. The cheap checks come
/// first; only a name that is none of them waits for the probe cache (the
/// tailnet DNS name and, for addresses, the Tailscale and Wi-Fi IPs).
async fn host_allowed(app: &App, raw: &str) -> bool {
    let h = normalize_host(raw);
    if h.is_empty() {
        return false;
    }
    if h == "localhost" {
        return true;
    }
    if let Ok(ip) = h.parse::<IpAddr>() {
        if is_own_ip(ip) {
            return true;
        }
        let p = PROBES.get(app).await;
        return p
            .ts
            .ips
            .iter()
            .chain(p.wifi.ip.iter())
            .any(|a| a.split('/').next().and_then(|a| a.parse::<IpAddr>().ok()) == Some(ip));
    }
    if kernel_hostname().is_some_and(|k| is_name_of(&h, &k)) {
        return true;
    }
    let p = PROBES.get(app).await;
    if is_name_of(&h, &p.hostname) {
        return true;
    }
    let Some(dns) = p.ts.dns_name.as_deref() else {
        return false;
    };
    let dns = dns.trim_end_matches('.').to_ascii_lowercase();
    // the full MagicDNS name and its first label (the short name)
    !dns.is_empty() && (h == dns || dns.split('.').next() == Some(h.as_str()))
}

#[derive(Debug, PartialEq)]
enum HostVerdict {
    /// The Host names this unit.
    Pass,
    /// A hotspot client asking for a foreign name: the captive-portal
    /// redirect, as `fallback` would answer.
    Portal,
    /// Misdirected (421).
    Reject,
}

/// Paths a router route answers; everything else goes to `fallback`.
fn routed(path: &str) -> bool {
    matches!(
        path,
        "/" | "/shot.jpg" | "/screen.jpg" | "/debug.jpg" | "/record.mp4" | "/mcp"
    ) || path.starts_with("/api/")
        || path.starts_with("/recordings/")
        || path.starts_with("/mcp/")
}

/// What to do with a request whose Host was looked up. A hotspot client
/// with a connectivity probe name (or any foreign name, for a path only
/// `fallback` serves) gets the captive-portal redirect, so "sign in to
/// network" keeps working; a foreign name never reaches a real route.
fn host_verdict(client: Client, allowed: bool, raw_host: &str, path: &str) -> HostVerdict {
    if allowed {
        return HostVerdict::Pass;
    }
    let probe = CAPTIVE_PROBE_HOSTS.contains(&normalize_host(raw_host).as_str());
    if client == Client::Hotspot && (probe || !routed(path)) {
        HostVerdict::Portal
    } else {
        HostVerdict::Reject
    }
}

// ------------------------------------------------------------------ CSRF

/// State-changing calls to the setup API.
fn needs_csrf_header(req: &Request<Body>) -> bool {
    use axum::http::Method;
    req.uri().path().starts_with("/api/")
        && !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS)
}

/// `Content-Type: application/json` (parameters allowed) or
/// `X-Tailvision: 1`: neither can come from a cross-site form or a
/// no-preflight `fetch`.
fn has_csrf_header(req: &Request<Body>) -> bool {
    let h = req.headers();
    let json = h
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|t| t.trim().eq_ignore_ascii_case("application/json"));
    json || h.get("x-tailvision").is_some_and(|v| v.as_bytes() == b"1")
}

/// Clients on the setup hotspot (10.42.0.0/24). The Pi's own address (.1)
/// is excluded so a request forwarded from elsewhere does not qualify.
fn on_hotspot(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            o[0] == 10 && o[1] == 42 && o[2] == 0 && o[3] != 1
        }
        IpAddr::V6(v6) => v6.to_ipv4_mapped().is_some_and(|v4| on_hotspot(v4.into())),
    }
}

/// A phone on the hotspot that found the unit through mDNS (`name.local`)
/// may connect over IPv6 to the unit's link-local address. Such a peer
/// counts as the hotspot when its address is link-local on the Wi-Fi
/// interface (the scope id says which interface the connection came in on)
/// and the hotspot is up; on someone else's Wi-Fi the same address would be
/// any device on that network.
async fn on_hotspot_link_local(app: &App, peer: SocketAddr) -> bool {
    let SocketAddr::V6(v6) = peer else {
        return false;
    };
    if !is_link_local(v6.ip()) || v6.scope_id() == 0 {
        return false;
    }
    let ifindex = std::fs::read_to_string(format!("/sys/class/net/{}/ifindex", app.cli.wifi_iface))
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok());
    ifindex == Some(v6.scope_id()) && app.net.hotspot_since.lock().await.is_some()
}

fn is_link_local(ip: &std::net::Ipv6Addr) -> bool {
    ip.segments()[0] & 0xffc0 == 0xfe80
}

/// Tailscale's address ranges: 100.64.0.0/10 and fd7a:115c:a1e0::/48.
fn in_tailnet_range(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            o[0] == 100 && (64..128).contains(&o[1])
        }
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => in_tailnet_range(v4.into()),
            None => v6.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
        },
    }
}

async fn classify(app: &App, peer: SocketAddr) -> Client {
    let ip = peer.ip();
    if on_hotspot(ip) || on_hotspot_link_local(app, peer).await {
        return Client::Hotspot;
    }
    if in_tailnet_range(ip) && tailscale::is_peer(ip).await {
        return Client::Tailnet;
    }
    Client::Other
}

fn query_param(query: Option<&str>, name: &str) -> Option<String> {
    let q: HashMap<String, String> = serde_urlencoded::from_str(query?).ok()?;
    q.get(name).cloned()
}

// ------------------------------------------------------------------ hardening

/// Outermost layer, around [`require_key`] and everything behind it.
///
/// - A state-changing request (anything but GET/HEAD/OPTIONS) to `/api/...`
///   must say `Content-Type: application/json` or carry `X-Tailvision: 1`;
///   otherwise it gets 415 and the handler never runs. A page on another
///   site can send neither without a CORS preflight, which this server never
///   grants, so it cannot fire the body-less setup actions (`/api/cancel`,
///   `/api/key/generate`, ...) from a browser on the LAN or the hotspot.
///   The setup page sends JSON on every POST. `/mcp` is not under `/api/`
///   and keeps its own content-type rules.
/// - Every response, the 401/403 answers and redirects included, says it
///   must not be framed (`X-Frame-Options: DENY` and, unless a handler set a
///   CSP of its own, `Content-Security-Policy: frame-ancestors 'none'`,
///   extended on `/` by the setup page's script hashes, see
///   [`setup_page_csp`]) and that no Referer is to be sent from it (`Referrer-Policy: no-referrer`),
///   so the `?key=` of a `/shot.jpg` link never leaks through a Referer.
///
/// rmcp's own Host allow-list stays off (`disable_allowed_hosts` in
/// main.rs); the unit's names and addresses are checked by [`require_key`]
/// instead, for every route.
pub async fn harden(req: Request<Body>, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    let mut res = if needs_json(&req) && !json_or_marked(req.headers()) {
        tracing::warn!(
            "refused {} {}: no JSON content type and no X-Tailvision header",
            req.method(),
            redact_uri(req.uri())
        );
        (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "send Content-Type: application/json (or X-Tailvision: 1)\n",
        )
            .into_response()
    } else {
        next.run(req).await
    };
    add_security_headers(&path, res.headers_mut());
    res
}

/// A state-changing call into the setup API.
fn needs_json(req: &Request<Body>) -> bool {
    use axum::http::Method;
    let safe = [Method::GET, Method::HEAD, Method::OPTIONS];
    req.uri().path().starts_with("/api/") && !safe.contains(req.method())
}

/// `Content-Type: application/json` (parameters such as `charset` allowed),
/// or `X-Tailvision: 1`. Neither is something a cross-site form or a
/// "simple" cross-origin fetch can send.
fn json_or_marked(headers: &axum::http::HeaderMap) -> bool {
    let json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/json"));
    let marked = headers
        .get("x-tailvision")
        .is_some_and(|v| v.as_bytes().trim_ascii() == b"1");
    json || marked
}

/// A request URI fit for a log line: the value of every `key` query
/// parameter (the access key of `/shot.jpg?key=...`) is replaced by
/// `REDACTED`. Anything that logs a request URI or query goes through this.
pub fn redact_uri(uri: &axum::http::Uri) -> String {
    let mut out = String::new();
    if let (Some(scheme), Some(authority)) = (uri.scheme_str(), uri.authority()) {
        out.push_str(scheme);
        out.push_str("://");
        out.push_str(authority.as_str());
    }
    out.push_str(uri.path());
    let Some(query) = uri.query() else {
        return out;
    };
    out.push('?');
    for (i, pair) in query.split('&').enumerate() {
        if i > 0 {
            out.push('&');
        }
        // the name as the server reads it, so `%6Bey=` is caught too
        let raw_name = pair.split('=').next().unwrap_or("");
        let name = serde_urlencoded::from_str::<Vec<(String, String)>>(pair)
            .ok()
            .and_then(|v| v.into_iter().next())
            .map(|(k, _)| k);
        match name.as_deref() {
            Some("key") => {
                out.push_str(raw_name);
                out.push_str("=REDACTED");
            }
            Some(_) => out.push_str(pair),
            None if pair.is_empty() => {}
            // undecodable: keep nothing of it
            None => out.push_str("REDACTED"),
        }
    }
    out
}

// ------------------------------------------------------------------ page

/// The setup page: a static shell. Everything on it comes from `/api/state`,
/// which the page polls, and the `/api/...` actions below, so nothing needs
/// a reload and the page survives the hotspot going away and coming back.
pub async fn index() -> Html<&'static str> {
    Html(SETUP_PAGE)
}

// ------------------------------------------------------------------ state

#[derive(serde::Serialize)]
pub struct StateJson {
    hostname: String,
    /// "hotspot", "tailnet" or "other": which path this request came in on.
    client: &'static str,
    wifi: WifiJson,
    scan: Vec<ApJson>,
    saved: Vec<String>,
    net_error: Option<String>,
    provisioning: Option<ProvisioningJson>,
    tailscale: TailscaleJson,
    camera: CameraJson,
    gadget: bool,
    /// The MCP access key, for tailnet clients only (see [`redact_for`]).
    key: Option<String>,
    /// Whether an access key exists, for every client.
    key_set: bool,
    /// The USB setup console's setup code (src/setup_lock.rs), for tailnet
    /// clients only, exactly like `key` (see [`redact_for`]).
    setup_code: Option<String>,
    urls: UrlsJson,
}

/// Leaves the secrets out of `/api/state` for everyone but tailnet peers.
/// The hotspot's WPA2 password is public by default, so anybody nearby (or an
/// evil twin) can be a hotspot client; only the tailnet is authenticated.
/// `StateJson` carries no PSK or Tailscale auth key: the page posts those and
/// they are never echoed back. `key` and `setup_code` are the secrets in
/// it: the setup code unlocks the USB setup console, so the device under
/// test (or anybody on the hotspot or the LAN) must never read it here.
fn redact_for(client: Client, mut state: StateJson) -> StateJson {
    if client != Client::Tailnet {
        state.key = None;
        state.setup_code = None;
    }
    state
}

#[derive(serde::Serialize)]
struct WifiJson {
    hotspot: bool,
    state: String,
    ssid: Option<String>,
    ip: Option<String>,
}

#[derive(serde::Serialize)]
struct ApJson {
    ssid: String,
    signal: u8,
    open: bool,
}

#[derive(serde::Serialize)]
struct ProvisioningJson {
    ssid: String,
    ip: Option<String>,
    internet: bool,
    tailscale_running: bool,
    auth_url: Option<String>,
    note: Option<String>,
    error: Option<String>,
}

#[derive(serde::Serialize)]
struct TailscaleJson {
    state: String,
    running: bool,
    dns_name: Option<String>,
    ips: Vec<String>,
    auth_url: Option<String>,
    login_running: bool,
    login_error: Option<String>,
    error: Option<String>,
}

#[derive(serde::Serialize)]
struct CameraJson {
    backend: String,
}

#[derive(serde::Serialize)]
struct UrlsJson {
    /// `http://<hostname>.local`, for clients on the same Wi-Fi (mDNS).
    local: String,
    /// `http://<tailnet name>`, or the `.local` one until the unit is on Tailscale.
    tailnet: String,
}

// ------------------------------------------------------------------ probe cache

/// The parts of `/api/state` that run programs (`hostname`, `nmcli`,
/// `tailscale status`) or ask the camera. The page polls every 3 s, and the
/// Host check needs the names too, so they are probed at most once per
/// [`PROBE_TTL`].
#[derive(Default)]
struct Probes {
    hostname: String,
    wifi: netmgr::WifiStatus,
    saved: Vec<String>,
    ts: tailscale::Status,
    camera: String,
}

const PROBE_TTL: Duration = Duration::from_secs(3);

#[derive(Default)]
struct ProbeCache {
    slot: tokio::sync::Mutex<Option<(Instant, Arc<Probes>)>>,
    /// How often the probes ran.
    #[cfg(test)]
    runs: std::sync::atomic::AtomicU32,
}

impl ProbeCache {
    /// The cached probes, or fresh ones when they are older than the TTL.
    /// Callers arriving while a probe runs wait for it instead of starting
    /// their own.
    async fn get(&self, app: &App) -> Arc<Probes> {
        let mut slot = self.slot.lock().await;
        if let Some((at, p)) = slot.as_ref()
            && at.elapsed() < PROBE_TTL
        {
            return p.clone();
        }
        #[cfg(test)]
        self.runs.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (hostname, wifi, saved, ts, camera) = tokio::join!(
            netmgr::hostname(),
            netmgr::wifi_status(&app.cli.wifi_iface),
            netmgr::saved_networks(),
            tailscale::status(),
            camera_backend(app),
        );
        let p = Arc::new(Probes {
            hostname: hostname.unwrap_or_default(),
            wifi: wifi.unwrap_or_default(),
            saved: saved.unwrap_or_default(),
            ts,
            camera,
        });
        *slot = Some((Instant::now(), p.clone()));
        p
    }

    /// Forget the probes: a setup action just changed what they report.
    async fn invalidate(&self) {
        *self.slot.lock().await = None;
    }
}

/// The process's probe cache. `App` belongs to `main.rs`, so it lives here.
static PROBES: LazyLock<ProbeCache> = LazyLock::new(ProbeCache::default);

pub async fn api_state(
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Json<StateJson> {
    let client = classify(&app, peer).await;
    Json(state_json(&app, client, &PROBES).await)
}

async fn state_json(app: &App, client: Client, cache: &ProbeCache) -> StateJson {
    let probes = cache.get(app).await;
    let Probes {
        hostname,
        wifi,
        saved,
        ts,
        camera,
    } = &*probes;
    let hostname = hostname.clone();
    let saved = saved.clone();
    let camera = camera.clone();
    let scan = app.net.scan_cache.lock().await.clone();
    let net_error = app.net.last_error.lock().await.clone();
    let provisioning = app.net.provisioning.lock().await.clone();
    let login = app.login.view().await;
    let mcp_key = app.config.read().await.mcp_key.clone();
    // Read for tailnet peers only; `redact_for` drops it for everyone else too.
    let setup_code = (client == Client::Tailnet)
        .then(|| crate::setup_lock::of(app).code_for_tailnet())
        .flatten()
        .map(|c| c.as_str().to_owned());
    let local = format!("http://{hostname}.local");
    let state = StateJson {
        urls: UrlsJson {
            tailnet: ts
                .dns_name
                .as_deref()
                .map(tailnet_url)
                .unwrap_or_else(|| local.clone()),
            local,
        },
        wifi: WifiJson {
            hotspot: wifi.is_hotspot(),
            state: wifi.state.clone(),
            ssid: if wifi.is_hotspot() {
                None
            } else {
                wifi.connection.clone()
            },
            ip: wifi.ip.clone(),
        },
        scan: scan
            .into_iter()
            .map(|a| ApJson {
                open: a.security.is_empty(),
                ssid: a.ssid,
                signal: a.signal,
            })
            .collect(),
        saved,
        net_error,
        provisioning: provisioning.map(|p| ProvisioningJson {
            ssid: p.ssid,
            ip: p.ip,
            internet: p.internet,
            tailscale_running: p.tailscale_running,
            auth_url: p.auth_url,
            note: p.note,
            error: p.error,
        }),
        tailscale: TailscaleJson {
            running: ts.is_running(),
            state: ts.backend_state.clone(),
            dns_name: ts.dns_name.clone(),
            ips: ts.ips.clone(),
            auth_url: login.auth_url.clone().or(ts.auth_url.clone()),
            login_running: login.running,
            login_error: login.last_error.clone(),
            error: ts.error.clone(),
        },
        camera: CameraJson { backend: camera },
        gadget: app.gadget.is_some(),
        key_set: mcp_key.as_deref().is_some_and(|k| !k.is_empty()),
        key: mcp_key,
        setup_code,
        hostname,
        client: match client {
            Client::Hotspot => "hotspot",
            Client::Tailnet => "tailnet",
            Client::Other => "other",
        },
    };
    redact_for(client, state)
}

/// The camera line of the setup page. The CSI camera list comes from
/// [`crate::libcamera::describe`]'s cache, read on a blocking thread so the
/// runtime never waits on the camera.
async fn camera_backend(app: &App) -> String {
    match &app.backend {
        crate::capture::Backend::Csi { .. } => {
            let text = tokio::task::spawn_blocking(crate::libcamera::describe)
                .await
                .unwrap_or_else(|e| format!("camera list task failed: {e}"));
            format!(
                "CSI module via libcamera ({})",
                text.lines().last().unwrap_or("").trim()
            )
        }
        crate::capture::Backend::V4l2 => format!("UVC webcam {}", app.cli.device),
    }
}

// ------------------------------------------------------------------ actions

#[derive(serde::Serialize)]
pub struct Reply {
    ok: bool,
    message: String,
}

type ActionResult = (StatusCode, Json<Reply>);

fn done(msg: impl Into<String>) -> ActionResult {
    (
        StatusCode::OK,
        Json(Reply {
            ok: true,
            message: msg.into(),
        }),
    )
}

fn fail(msg: impl Into<String>) -> ActionResult {
    (
        StatusCode::BAD_REQUEST,
        Json(Reply {
            ok: false,
            message: msg.into(),
        }),
    )
}

#[derive(serde::Deserialize)]
pub struct WifiForm {
    #[serde(default)]
    ssid: String,
    #[serde(default)]
    psk: String,
}

pub async fn wifi(State(app): State<App>, Json(f): Json<WifiForm>) -> ActionResult {
    let ssid = f.ssid.trim().to_string();
    if ssid.is_empty() {
        return fail("pick a network or type its name");
    }
    tokio::spawn(supervisor::join(app, ssid.clone(), f.psk));
    PROBES.invalidate().await;
    done(format!(
        "joining \"{ssid}\"; the hotspot goes away for about a minute and comes back with the result"
    ))
}

pub async fn go_online(State(app): State<App>) -> ActionResult {
    if app.net.provisioning.lock().await.is_none() {
        return fail("nothing to go online with; join a network first");
    }
    tokio::spawn(supervisor::go_online(app));
    PROBES.invalidate().await;
    done("going online; the hotspot goes away now")
}

pub async fn cancel(State(app): State<App>) -> ActionResult {
    supervisor::cancel_provisioning(&app).await;
    PROBES.invalidate().await;
    done("cancelled")
}

#[derive(serde::Deserialize)]
pub struct SsidForm {
    ssid: String,
}

pub async fn forget(Json(f): Json<SsidForm>) -> ActionResult {
    let r = netmgr::forget(&f.ssid).await;
    PROBES.invalidate().await;
    match r {
        Ok(()) => done(format!("forgot \"{}\"", f.ssid)),
        Err(e) => fail(format!("{e:#}")),
    }
}

pub async fn rescan(State(app): State<App>) -> ActionResult {
    match supervisor::rescan(&app).await {
        Ok(aps) => done(format!("found {} networks", aps.len())),
        Err(e) => fail(format!("scan failed: {e:#}")),
    }
}

#[derive(serde::Deserialize)]
pub struct HostnameForm {
    hostname: String,
}

pub async fn hostname(Json(f): Json<HostnameForm>) -> ActionResult {
    let name = f.hostname.trim();
    let set = netmgr::set_hostname(name).await;
    PROBES.invalidate().await;
    if let Err(e) = set {
        return fail(format!("{e:#}"));
    }
    if tailscale::status().await.is_running()
        && let Err(e) = tailscale::set_hostname(name).await
    {
        PROBES.invalidate().await;
        return fail(format!("hostname set, but Tailscale rename failed: {e:#}"));
    }
    PROBES.invalidate().await;
    done(format!(
        "hostname is now {name}; this page is http://{name}.local/"
    ))
}

#[derive(serde::Deserialize)]
pub struct AuthKeyForm {
    authkey: String,
}

pub async fn tailscale_key(State(app): State<App>, Json(f): Json<AuthKeyForm>) -> ActionResult {
    if f.authkey.trim().is_empty() {
        return fail("auth key is empty");
    }
    if !netmgr::any_online().await.unwrap_or(false) {
        // No way out yet (we are probably on the hotspot): keep the key and
        // let the supervisor use it once Wi-Fi is up.
        *app.net.pending_auth_key.lock().await = Some(f.authkey.trim().to_string());
        return done("auth key stored; it is used as soon as the unit is online");
    }
    let r = tailscale::up_with_key(&f.authkey).await;
    PROBES.invalidate().await;
    match r {
        Ok(()) => done("joined the tailnet"),
        Err(e) => fail(format!("{e:#}")),
    }
}

pub async fn tailscale_logout(State(app): State<App>) -> ActionResult {
    let r = tailscale::logout().await;
    after_logout(&app, r).await
}

/// The result of `tailscale logout`. Only a successful one also clears the
/// setup lock (the set-up flag and the setup code), so the unit can be handed
/// on and set up anew over USB without a code. This is the one place that
/// clears it: a key expiry or `NeedsLogin` never does (src/setup_lock.rs).
async fn after_logout(app: &App, r: anyhow::Result<()>) -> ActionResult {
    PROBES.invalidate().await;
    match r {
        Ok(()) => {
            app.login.reset().await;
            crate::setup_lock::of(app).clear();
            done("logged out of Tailscale; the USB setup code is removed")
        }
        Err(e) => fail(format!("{e:#}")),
    }
}

pub async fn tailscale_login(State(app): State<App>) -> ActionResult {
    let r = app.login.start().await;
    PROBES.invalidate().await;
    match r {
        Ok(Some(_)) => done("login link ready"),
        Ok(None) => done("login started; the link appears here in a moment"),
        Err(e) => fail(format!("{e:#}")),
    }
}

async fn save_key(app: &App, key: Option<String>) -> Result<(), String> {
    let cfg = Config {
        mcp_key: key,
        ..app.config.read().await.clone()
    };
    app.store.save(&cfg).map_err(|e| format!("{e:#}"))?;
    *app.config.write().await = cfg;
    Ok(())
}

/// Toast after a key change. The browser is never asked for the key: the page
/// reloads its state and shows the new key over the tailnet only (the hotspot
/// page leaves it out, see [`redact_for`]).
const KEY_SET_MSG: &str = "new key set; the old one no longer works. It is shown on this page over the tailnet, not on the hotspot";

/// Toast after a new setup code, worded like [`KEY_SET_MSG`]: the page shows
/// the code over the tailnet only.
const CODE_SET_MSG: &str = "new setup code set; the old one no longer works. It is shown on this page over the tailnet, not on the hotspot";

/// `http://<DNSName>`, without the trailing dot Tailscale's DNSName carries.
fn tailnet_url(dns_name: &str) -> String {
    let d = dns_name.strip_suffix('.').unwrap_or(dns_name);
    format!("http://{d}")
}

pub async fn key_generate(State(app): State<App>) -> ActionResult {
    let key = match config::generate_key() {
        Ok(k) => k,
        Err(e) => return fail(format!("{e:#}")),
    };
    match save_key(&app, Some(key)).await {
        Ok(()) => done(KEY_SET_MSG),
        Err(e) => fail(e),
    }
}

/// A new setup code for the USB setup console; the old one stops working.
/// Same access rules as [`key_generate`]; the reply never carries the code.
pub async fn setup_code_generate(State(app): State<App>) -> ActionResult {
    let lock = crate::setup_lock::of(&app);
    if !lock.is_set_up() {
        return fail(
            "this unit is not set up yet: its USB setup console is open and needs no code",
        );
    }
    match lock.new_code() {
        Ok(_) => done(CODE_SET_MSG),
        Err(e) => fail(format!("{e:#}")),
    }
}

// ------------------------------------------------------------------ captive portal

/// Names the operating systems resolve right after joining a network to find
/// out whether it reaches the Internet. dnsmasq on the hotspot answers them
/// with the unit's own address (`netmgr::write_local_dns`), so the probes
/// land in `fallback`. Nothing else is hijacked.
pub const CAPTIVE_PROBE_HOSTS: &[&str] = &[
    "connectivitycheck.gstatic.com",
    "connectivitycheck.android.com",
    "clients3.google.com",
    "captive.apple.com",
    "www.msftconnecttest.com",
    "www.msftncsi.com",
    "detectportal.firefox.com",
    "connectivity-check.ubuntu.com",
    "nmcheck.gnome.org",
    "network-test.debian.org",
    "networkcheck.kde.org",
];

/// The unit's address on the hotspot.
const HOTSPOT_ADDRESS: &str = "10.42.0.1";

/// Where a client on the hotspot is sent for the setup page:
/// `http://<hostname>.local/`, so the address bar shows the unit's name.
/// dnsmasq answers that name on the hotspot (`netmgr::write_local_dns`) and
/// avahi does over mDNS, which is how Apple devices resolve `.local`. The
/// address is the fallback if the hostname cannot be read.
fn portal_url(hostname: Option<&str>) -> String {
    match hostname.map(str::trim).filter(|h| !h.is_empty()) {
        Some(h) => format!("http://{h}.local/"),
        None => format!("http://{HOTSPOT_ADDRESS}/"),
    }
}

/// The kernel's idea of the hostname, current after `hostnamectl` too.
fn kernel_hostname() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/hostname").ok()
}

/// Anything unknown lands on the setup page. For a client on the hotspot the
/// redirect goes to `http://<hostname>.local/`: that is what makes a phone or
/// laptop open its "sign in to network" window there when its connectivity
/// probe (`CAPTIVE_PROBE_HOSTS`) arrives, and it does not send the browser
/// back to the probe's own host name, which only resolves to the unit while
/// the client stays on the hotspot.
pub async fn fallback(ConnectInfo(peer): ConnectInfo<SocketAddr>) -> Redirect {
    if on_hotspot(peer.ip()) {
        Redirect::temporary(&portal_url(kernel_hostname().as_deref()))
    } else {
        Redirect::temporary("/")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tailnet_url_drops_one_trailing_dot() {
        assert_eq!(
            super::tailnet_url("unit.tail1234.ts.net."),
            "http://unit.tail1234.ts.net"
        );
        assert_eq!(
            super::tailnet_url("unit.tail1234.ts.net"),
            "http://unit.tail1234.ts.net"
        );
    }

    #[test]
    fn key_toast_does_not_promise_a_prompt() {
        assert!(!super::KEY_SET_MSG.contains("ask for it"));
        assert!(super::KEY_SET_MSG.contains("tailnet"));
    }

    #[test]
    fn setup_code_toast_says_where_to_find_it() {
        assert!(
            super::CODE_SET_MSG.contains("shown on this page over the tailnet, not on the hotspot")
        );
        assert!(super::CODE_SET_MSG.contains("old one no longer works"));
    }

    use super::*;

    #[test]
    fn link_local() {
        let ll: std::net::Ipv6Addr = "fe80::1431:90c:f9ac:2a25".parse().unwrap();
        let global: std::net::Ipv6Addr = "2001:db8::1".parse().unwrap();
        let ts: std::net::Ipv6Addr = "fd7a:115c:a1e0::1".parse().unwrap();
        assert!(is_link_local(&ll));
        assert!(!is_link_local(&global));
        assert!(!is_link_local(&ts));
    }

    #[test]
    fn key_query_and_ranges() {
        assert_eq!(
            query_param(Some("w=1&key=abc"), "key").as_deref(),
            Some("abc")
        );
        assert_eq!(query_param(None, "key"), None);
        assert!(in_tailnet_range("100.64.0.4".parse().unwrap()));
        assert!(in_tailnet_range("::ffff:100.64.0.1".parse().unwrap()));
        assert!(!in_tailnet_range("100.128.0.1".parse().unwrap()));
        assert!(in_tailnet_range(
            "fd7a:115c:a1e0::8c37:c621".parse().unwrap()
        ));
        assert!(!in_tailnet_range("192.168.1.56".parse().unwrap()));
    }

    #[test]
    fn hotspot_subnet() {
        assert!(on_hotspot("10.42.0.23".parse().unwrap()));
        assert!(on_hotspot("::ffff:10.42.0.23".parse().unwrap()));
        assert!(!on_hotspot("10.42.0.1".parse().unwrap()));
        assert!(!on_hotspot("10.42.1.7".parse().unwrap()));
        assert!(!on_hotspot("100.64.0.9".parse().unwrap()));
        assert!(!on_hotspot("192.168.1.5".parse().unwrap()));
    }

    #[test]
    fn portal_target() {
        assert_eq!(
            portal_url(Some("tailvision-d84d\n")),
            "http://tailvision-d84d.local/"
        );
        assert_eq!(portal_url(None), "http://10.42.0.1/");
        assert_eq!(portal_url(Some("")), "http://10.42.0.1/");
        assert!(CAPTIVE_PROBE_HOSTS.contains(&"captive.apple.com"));
    }

    // ---- the router as main() wires it, on a loopback socket -------------
    //
    // The peer is 127.0.0.1, so `classify` says `Other` and every request
    // needs the access key, as an agent on the same Wi-Fi would. The routes
    // are the ones main() registers for the camera and the MCP endpoint.

    use std::sync::Arc;
    use std::time::Duration;

    use axum::routing::get;
    use clap::Parser;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    const KEY: &str = "test-access-key";

    fn test_app(dir: &std::path::Path, backend: crate::capture::Backend) -> App {
        let cli = Arc::new(crate::Cli::parse_from([
            "tailvision",
            "--device",
            "/nonexistent/video-for-test",
            "--state-dir",
            dir.to_str().unwrap(),
            "--frame-timeout",
            "1",
        ]));
        let config = Arc::new(tokio::sync::RwLock::new(Config {
            mcp_key: Some(KEY.into()),
            ..Config::default()
        }));
        let store = Arc::new(config::Store::new(dir));
        let corners = Arc::new(crate::pipeline::CornerCache::default());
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
            net: Arc::new(supervisor::NetState::default()),
            login: Arc::new(tailscale::Login::default()),
            corners,
            gadget: None,
            backend,
        }
    }

    /// Serves the camera routes, `/mcp` and the key gate on a free port.
    async fn serve(app: &App) -> SocketAddr {
        use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
        use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
        let mcp = StreamableHttpService::new(
            {
                let camera = app.camera.clone();
                move || Ok(crate::TailvisionServer::new(camera.clone(), None))
            },
            Arc::new(LocalSessionManager::default()),
            StreamableHttpServerConfig::default().disable_allowed_hosts(),
        );
        let router = axum::Router::new()
            .route("/", get(index))
            .route("/shot.jpg", get(crate::shot_jpg))
            .route("/debug.jpg", get(crate::debug_jpg))
            .nest_service("/mcp", mcp)
            .fallback(fallback)
            .layer(axum::middleware::from_fn_with_state(
                app.clone(),
                require_key,
            ))
            .with_state(app.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });
        addr
    }

    struct Reply {
        status: u16,
        head: String,
        body: String,
    }

    impl Reply {
        fn header(&self, name: &str) -> Option<&str> {
            self.head.lines().skip(1).find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
            })
        }
    }

    /// One HTTP/1.1 request, `Connection: close`, read to EOF (5 s at most).
    /// Chunked bodies stay chunk-framed; tests only look for substrings.
    async fn http(addr: SocketAddr, method: &str, path: &str, extra: &[&str], body: &str) -> Reply {
        http_within(addr, method, path, extra, body, Duration::from_secs(5)).await
    }

    /// [`http`], read to EOF within `limit`.
    async fn http_within(
        addr: SocketAddr,
        method: &str,
        path: &str,
        extra: &[&str],
        body: &str,
        limit: Duration,
    ) -> Reply {
        let mut req = format!("{method} {path} HTTP/1.1\r\n");
        // the listener's own address, unless the test sends a Host itself
        if !extra
            .iter()
            .any(|h| h.to_ascii_lowercase().starts_with("host:"))
        {
            req.push_str(&format!("Host: {addr}\r\n"));
        }
        req.push_str(&format!(
            "Connection: close\r\nContent-Length: {}\r\n",
            body.len()
        ));
        for h in extra {
            req.push_str(h);
            req.push_str("\r\n");
        }
        req.push_str("\r\n");
        req.push_str(body);
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(req.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        tokio::time::timeout(limit, s.read_to_end(&mut raw))
            .await
            .unwrap_or_else(|_| panic!("the server answered within {limit:?}"))
            .unwrap();
        let raw = String::from_utf8_lossy(&raw).into_owned();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
        let status = head
            .split_whitespace()
            .nth(1)
            .and_then(|c| c.parse().ok())
            .expect("status line");
        Reply {
            status,
            head: head.to_string(),
            body: body.to_string(),
        }
    }

    const AUTH: &str = "Authorization: Bearer test-access-key";
    const MCP_HEADERS: [&str; 3] = [
        AUTH,
        "Content-Type: application/json",
        "Accept: application/json, text/event-stream",
    ];

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("tailvision-web-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[tokio::test]
    async fn api_paths_need_the_key_from_outside() {
        let dir = scratch("auth");
        let addr = serve(&test_app(&dir, Default::default())).await;
        for path in ["/shot.jpg", "/debug.jpg", "/mcp"] {
            let r = http(addr, "GET", path, &[], "").await;
            assert_eq!(r.status, 401, "{path}");
            assert_eq!(r.header("www-authenticate"), Some("Bearer"));
            assert!(r.body.contains("unauthorized"), "{path}: {}", r.body);
        }
        let r = http(
            addr,
            "GET",
            "/shot.jpg",
            &["Authorization: Bearer nope"],
            "",
        )
        .await;
        assert_eq!(r.status, 401);
        // ?key= is for /shot.jpg only
        let r = http(addr, "GET", "/debug.jpg?key=test-access-key", &[], "").await;
        assert_eq!(r.status, 401);
        // the setup page is closed to everyone else, key or not
        let r = http(addr, "GET", "/", &[AUTH], "").await;
        assert_eq!(r.status, 403);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn lower_case_bearer_scheme_is_accepted() {
        let dir = scratch("bearer-case");
        let addr = serve(&test_app(&dir, Default::default())).await;
        for (auth, ok) in [
            ("bearer test-access-key", true),
            ("BEARER test-access-key", true),
            ("Bearer   test-access-key  ", true),
            ("bearer nope", false),
            ("Bearertest-access-key", false),
            ("Basic test-access-key", false),
        ] {
            let h = format!("Authorization: {auth}");
            let r = http(addr, "GET", "/shot.jpg", &[h.as_str()], "").await;
            if ok {
                assert_ne!(r.status, 401, "{auth:?}");
            } else {
                assert_eq!(r.status, 401, "{auth:?}");
                assert_eq!(r.header("www-authenticate"), Some("Bearer"));
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn shot_jpg_failure_is_a_500_with_the_reason() {
        let dir = scratch("shotfail");
        let addr = serve(&test_app(&dir, Default::default())).await;
        // no camera: the V4L2 device does not exist
        let r = http(addr, "GET", "/shot.jpg", &[AUTH], "").await;
        assert_eq!(r.status, 500);
        assert!(r.header("content-type").unwrap().starts_with("text/plain"));
        assert!(r.body.contains("/nonexistent/video-for-test"), "{}", r.body);
        // the key as a query parameter works for /shot.jpg
        let r = http(addr, "GET", "/shot.jpg?key=test-access-key", &[], "").await;
        assert_eq!(r.status, 500);
        // a bad query parameter is reported, not a panic
        let r = http(addr, "GET", "/shot.jpg?w=wide&h=1", &[AUTH], "").await;
        assert_eq!(r.status, 500);
        assert!(r.body.contains("query parameter w"), "{}", r.body);
        // and the server still answers: a failed capture left the camera lock free
        let r = http(addr, "GET", "/shot.jpg", &[AUTH], "").await;
        assert_eq!(r.status, 500);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn jpeg_response_headers() {
        let r = crate::jpeg_response(vec![0xff, 0xd8, 0xff, 0xd9]);
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(r.headers()[header::CACHE_CONTROL], "no-store");
    }

    // ---- web::harden ----------------------------------------------------

    /// The routes main() wires, with `harden` outermost as main() layers it.
    /// With `gate` the key gate sits inside it as in main(); without, the
    /// `/api` handlers are reachable from loopback so a test can see whether
    /// they ran.
    async fn serve_hardened(app: &App, gate: bool) -> SocketAddr {
        use axum::routing::post;
        use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
        use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
        let mcp = StreamableHttpService::new(
            {
                let camera = app.camera.clone();
                move || Ok(crate::TailvisionServer::new(camera.clone(), None))
            },
            Arc::new(LocalSessionManager::default()),
            StreamableHttpServerConfig::default().disable_allowed_hosts(),
        );
        let mut router = axum::Router::new()
            .route("/", get(index))
            .route("/shot.jpg", get(crate::shot_jpg))
            .route("/api/cancel", post(cancel))
            .route("/api/key/generate", post(key_generate))
            .route("/api/setup-code/generate", post(setup_code_generate))
            .nest_service("/mcp", mcp)
            .fallback(fallback);
        if gate {
            router = router.layer(axum::middleware::from_fn_with_state(
                app.clone(),
                require_key,
            ));
        }
        listen(
            router
                .layer(axum::middleware::from_fn(harden))
                .with_state(app.clone()),
        )
        .await
    }

    async fn listen(router: axum::Router) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });
        addr
    }

    fn assert_hardened(r: &Reply, what: &str) {
        assert_eq!(r.header("x-frame-options"), Some("DENY"), "{what}");
        assert_eq!(r.header("referrer-policy"), Some("no-referrer"), "{what}");
        assert_eq!(
            r.header("content-security-policy"),
            Some("frame-ancestors 'none'"),
            "{what}"
        );
    }

    /// [`assert_hardened`] for a response to `/`: the setup page's CSP,
    /// which keeps `frame-ancestors 'none'` and adds the script hashes.
    fn assert_page_hardened(r: &Reply, what: &str) {
        assert_eq!(r.header("x-frame-options"), Some("DENY"), "{what}");
        assert_eq!(r.header("referrer-policy"), Some("no-referrer"), "{what}");
        let csp = r.header("content-security-policy").unwrap_or_default();
        assert_eq!(csp, setup_page_csp().to_str().unwrap(), "{what}");
        assert!(csp.starts_with("frame-ancestors 'none'; "), "{what}: {csp}");
    }

    #[test]
    fn setup_page_csp_hashes_each_inline_script() {
        let scripts = inline_scripts(SETUP_PAGE);
        assert!(!scripts.is_empty(), "setup.html has no inline script");
        let csp = setup_page_csp().to_str().unwrap();
        for s in &scripts {
            assert!(csp.contains(&script_hash_source(s)), "{csp}");
        }
        assert_eq!(csp.matches("'sha256-").count(), scripts.len(), "{csp}");
        for d in [
            "frame-ancestors 'none'",
            "object-src 'none'",
            "base-uri 'none'",
        ] {
            assert!(csp.split("; ").any(|x| x == d), "{d} missing: {csp}");
        }
        assert!(!csp.contains("default-src"), "{csp}");
        assert!(!csp.contains("unsafe"), "{csp}");
        // only `/` gets it
        assert_eq!(csp_for("/"), *setup_page_csp());
        assert_eq!(csp_for("/api/state"), CSP_DEFAULT);
        assert_eq!(csp_for("/mcp"), CSP_DEFAULT);
    }

    #[test]
    fn inline_script_extraction() {
        // known vector: SHA-256 of "alert('Hello, world.');" as in CSP Level 3
        assert_eq!(
            script_hash_source("alert('Hello, world.');"),
            "'sha256-qznLcsROx4GACP2dm0UCKCzCG+HiZ1guq6ZZDob/Tng='"
        );
        let page = "<SCRIPT>a()</SCRIPT><script src=\"x.js\"></script>\
                    <scripts>no</scripts><script type=\"module\">b()\r\nc()</script>";
        assert_eq!(inline_scripts(page), ["a()", "b()\nc()"]);
        assert_eq!(
            csp_with_script_hashes("<p>no script</p>"),
            "frame-ancestors 'none'; script-src 'none'; object-src 'none'; base-uri 'none'"
        );
    }

    #[tokio::test]
    async fn harden_rejects_bodyless_posts_without_json_or_marker() {
        let dir = scratch("harden-post");
        let app = test_app(&dir, Default::default());
        let addr = serve_hardened(&app, false).await;
        for (path, extra) in [
            ("/api/cancel", &[][..]),
            ("/api/key/generate", &[][..]),
            ("/api/cancel", &["Content-Type: text/plain"][..]),
            ("/api/key/generate", &["Content-Type: text/plain"][..]),
            (
                "/api/key/generate",
                &["Content-Type: application/x-www-form-urlencoded"][..],
            ),
            ("/api/key/generate", &["X-Tailvision: 0"][..]),
        ] {
            let r = http(addr, "POST", path, extra, "").await;
            assert_eq!(r.status, 415, "{path} {extra:?}: {}", r.body);
            assert!(r.body.contains("application/json"), "{}", r.body);
            assert_hardened(&r, path);
        }
        // the handler never ran: the key is the one the test started with
        assert_eq!(app.config.read().await.mcp_key.as_deref(), Some(KEY));
        // the same through the key gate: refused before the gate is asked
        let gated = serve_hardened(&app, true).await;
        let r = http(gated, "POST", "/api/cancel", &[], "").await;
        assert_eq!(r.status, 415, "{}", r.body);
        assert_hardened(&r, "gated /api/cancel");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn harden_lets_json_or_marked_posts_through() {
        let dir = scratch("harden-ok");
        let app = test_app(&dir, Default::default());
        let addr = serve_hardened(&app, false).await;
        for extra in [
            "Content-Type: application/json",
            "Content-Type: Application/JSON; charset=utf-8",
            "X-Tailvision: 1",
        ] {
            let r = http(addr, "POST", "/api/cancel", &[extra], "").await;
            assert_eq!(r.status, 200, "{extra}: {}", r.body);
            assert!(r.body.contains("cancelled"), "{}", r.body);
            assert_hardened(&r, extra);
        }
        // and the handler really runs: a new key replaces the old one
        let r = http(addr, "POST", "/api/key/generate", &["X-Tailvision: 1"], "").await;
        assert_eq!(r.status, 200, "{}", r.body);
        let key = app.config.read().await.mcp_key.clone().unwrap();
        assert_ne!(key, KEY);
        let r = http(
            addr,
            "POST",
            "/api/key/generate",
            &["Content-Type: application/json"],
            "",
        )
        .await;
        assert_eq!(r.status, 200, "{}", r.body);
        assert_ne!(app.config.read().await.mcp_key.as_deref(), Some(&*key));
        // GETs are not guarded
        let r = http(addr, "GET", "/", &[], "").await;
        assert_eq!(r.status, 200);
        assert_page_hardened(&r, "GET / ungated");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn harden_headers_on_every_response() {
        let dir = scratch("harden-hdr");
        let app = test_app(&dir, Default::default());
        let addr = serve_hardened(&app, true).await;
        // 403 from the gate (loopback is neither hotspot nor tailnet)
        let r = http(addr, "GET", "/", &[], "").await;
        assert_eq!(r.status, 403);
        assert_page_hardened(&r, "GET /");
        // 401 from the gate
        let r = http(addr, "GET", "/shot.jpg", &[], "").await;
        assert_eq!(r.status, 401);
        assert_hardened(&r, "401 /shot.jpg");
        // 500 from the handler (no camera), past the gate
        let r = http(addr, "GET", "/shot.jpg", &[AUTH], "").await;
        assert_eq!(r.status, 500);
        assert_hardened(&r, "500 /shot.jpg");
        // /mcp: the gate's 401, and an answer from the MCP service itself;
        // its POSTs are not the setup API's, so harden leaves them to rmcp
        let r = http(addr, "GET", "/mcp", &[], "").await;
        assert_eq!(r.status, 401);
        assert_hardened(&r, "401 /mcp");
        let r = http(addr, "POST", "/mcp", &MCP_HEADERS, INIT).await;
        assert_eq!(r.status, 200, "{}", r.body);
        assert_hardened(&r, "POST /mcp");
        let r = http(
            addr,
            "POST",
            "/mcp",
            &[AUTH, "Content-Type: text/plain", MCP_HEADERS[2]],
            INIT,
        )
        .await;
        assert!((400..500).contains(&r.status), "{}", r.status);
        assert!(!r.body.contains("X-Tailvision"), "{}", r.body);
        assert_hardened(&r, "rmcp's own refusal");
        // the fallback's redirect (the gate would answer 403 to loopback)
        let open = serve_hardened(&app, false).await;
        let r = http(open, "GET", "/nowhere", &[], "").await;
        assert_eq!(r.status, 307);
        assert_hardened(&r, "fallback");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn harden_keeps_a_handlers_own_headers() {
        // a CSP or frame option a handler set is left alone
        let addr = listen(
            axum::Router::new()
                .route(
                    "/",
                    get(|| async {
                        (
                            [
                                (header::CONTENT_SECURITY_POLICY, "default-src 'self'"),
                                (header::X_FRAME_OPTIONS, "SAMEORIGIN"),
                            ],
                            "x",
                        )
                    }),
                )
                .layer(axum::middleware::from_fn(harden)),
        )
        .await;
        let r = http(addr, "GET", "/", &[], "").await;
        assert_eq!(
            r.header("content-security-policy"),
            Some("default-src 'self'")
        );
        assert_eq!(r.header("x-frame-options"), Some("SAMEORIGIN"));
        assert_eq!(r.header("referrer-policy"), Some("no-referrer"));
    }

    /// main() wires `harden` and keeps rmcp's Host allow-list off on
    /// purpose: the unit is reached by its tailnet name, `name.local`, the
    /// hotspot address and plain IPs, and `require_key` checks those itself.
    /// Both are decisions; changing either should be deliberate and make
    /// this test fail first.
    #[test]
    fn harden_wired_and_no_host_allow_list() {
        let main = include_str!("main.rs");
        assert!(main.contains(".disable_allowed_hosts()"));
        assert!(main.contains(".layer(axum::middleware::from_fn(web::harden))"));
    }

    #[test]
    fn redact_uri_hides_the_key() {
        let r = |s: &str| redact_uri(&s.parse().unwrap());
        assert_eq!(r("/shot.jpg?key=SECRET"), "/shot.jpg?key=REDACTED");
        assert_eq!(
            r("/shot.jpg?w=640&key=SECRET&h=480"),
            "/shot.jpg?w=640&key=REDACTED&h=480"
        );
        assert_eq!(r("/shot.jpg?%6Bey=SECRET"), "/shot.jpg?%6Bey=REDACTED");
        assert_eq!(r("/shot.jpg?key"), "/shot.jpg?key=REDACTED");
        assert_eq!(
            r("/shot.jpg?key=a&key=b"),
            "/shot.jpg?key=REDACTED&key=REDACTED"
        );
        assert_eq!(r("/shot.jpg?w=1"), "/shot.jpg?w=1");
        assert_eq!(r("/shot.jpg"), "/shot.jpg");
        assert_eq!(r("/a?keys=1&monkey=2"), "/a?keys=1&monkey=2");
        assert_eq!(
            r("http://unit.local/shot.jpg?key=SECRET"),
            "http://unit.local/shot.jpg?key=REDACTED"
        );
        assert!(!r("/shot.jpg?key=%FF%FE").contains("FF"));
    }

    /// Captures everything logged on this thread while it is alive.
    #[derive(Clone, Default)]
    struct LogBuf(Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for LogBuf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Nothing logs the `?key=` of `/shot.jpg`. The test runtime is
    /// single-threaded, so the server's tasks log on this thread and the
    /// thread-local subscriber sees them, at every level.
    #[tokio::test]
    async fn shot_key_not_logged() {
        let buf = LogBuf::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer({
                let buf = buf.clone();
                move || buf.clone()
            })
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let dir = scratch("keylog");
        let app = test_app(&dir, Default::default());
        let addr = serve_hardened(&app, true).await;
        // wrong key, then a failing capture past the gate with the key in the query
        let r = http(addr, "GET", "/shot.jpg?key=SECRETKEY", &[], "").await;
        assert_eq!(r.status, 401);
        app.config.write().await.mcp_key = Some("SECRETKEY".into());
        let r = http(addr, "GET", "/shot.jpg?key=SECRETKEY&w=wide", &[], "").await;
        assert_eq!(r.status, 500, "{}", r.body);
        // A refused POST is logged, with the URI redacted. Other tests hit
        // that log line at the same time from threads with no subscriber;
        // until their registration of the call site settles it may be cached
        // as uninteresting, so rebuild and ask again for a moment.
        let mut out = String::new();
        for _ in 0..100 {
            tracing::callsite::rebuild_interest_cache();
            let r = http(addr, "POST", "/api/cancel?key=SECRETKEY", &[], "").await;
            assert_eq!(r.status, 415);
            out = String::from_utf8_lossy(&buf.0.lock().unwrap()).into_owned();
            if out.contains("/api/cancel?") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(
            out.contains("/api/cancel?key=REDACTED"),
            "the refusal was logged: {out}"
        );
        assert!(!out.contains("SECRETKEY"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// First JSON-RPC message in a plain or SSE (`data: {...}`) body.
    fn rpc_json(body: &str) -> serde_json::Value {
        let start = body.find('{').expect("a JSON object in the body");
        let end = body.rfind('}').unwrap();
        serde_json::from_str(&body[start..=end]).expect("valid JSON-RPC message")
    }

    const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#;

    #[tokio::test]
    async fn mcp_initialize_and_tools_list() {
        let dir = scratch("mcp");
        let addr = serve(&test_app(&dir, Default::default())).await;
        let r = http(addr, "POST", "/mcp", &MCP_HEADERS, INIT).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v = rpc_json(&r.body);
        assert_eq!(v["id"], 1);
        assert_eq!(v["result"]["serverInfo"]["name"], "tailvision");
        assert!(v["result"]["capabilities"]["tools"].is_object());
        let session = r
            .header("mcp-session-id")
            .expect("a session id")
            .to_string();
        let sess = format!("Mcp-Session-Id: {session}");
        let h = [MCP_HEADERS[0], MCP_HEADERS[1], MCP_HEADERS[2], &sess];

        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let r = http(addr, "POST", "/mcp", &h, note).await;
        assert_eq!(r.status, 202, "{}", r.body);

        let list = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;
        let r = http(addr, "POST", "/mcp", &h, list).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v = rpc_json(&r.body);
        let names: Vec<&str> = v["result"]["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"take_screenshot"), "{names:?}");

        // take_screenshot with no camera is a tool-level failure, not a hang
        let call = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"take_screenshot","arguments":{}}}"#;
        let r = http(addr, "POST", "/mcp", &h, call).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v = rpc_json(&r.body);
        assert!(
            v["error"].is_object() || v["result"]["isError"] == true,
            "{v}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Ending a session answers 204 No Content (the Python SDK accepts only
    /// 200, 204 and 405); notifications still answer 202.
    #[tokio::test]
    async fn mcp_session_delete_answers_204() {
        let dir = scratch("mcpdel");
        let addr = serve(&test_app(&dir, Default::default())).await;
        let r = http(addr, "POST", "/mcp", &MCP_HEADERS, INIT).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let session = r
            .header("mcp-session-id")
            .expect("a session id")
            .to_string();
        let sess = format!("Mcp-Session-Id: {session}");
        let h = [MCP_HEADERS[0], MCP_HEADERS[1], MCP_HEADERS[2], &sess];

        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let r = http(addr, "POST", "/mcp", &h, note).await;
        assert_eq!(r.status, 202, "{}", r.body);

        let r = http(addr, "DELETE", "/mcp", &h, "").await;
        assert_eq!(r.status, 204, "{}", r.body);
        assert!(r.body.is_empty(), "{}", r.body);
        assert_eq!(r.header("content-length"), None, "{}", r.head);

        // rmcp treats closing an unknown session as success (202), so a
        // repeated DELETE is 204 too; the session itself is gone.
        let r = http(addr, "DELETE", "/mcp", &h, "").await;
        assert_eq!(r.status, 204, "{}", r.body);
        let r = http(addr, "POST", "/mcp", &h, note).await;
        assert_eq!(r.status, 404, "{}", r.body);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn mcp_malformed_requests_get_errors_not_panics() {
        let dir = scratch("mcpbad");
        let addr = serve(&test_app(&dir, Default::default())).await;
        for body in [
            "",
            "not json",
            "{",
            "[]",
            r#"{"jsonrpc":"2.0"}"#,
            "\u{0}\u{1}",
        ] {
            let r = http(addr, "POST", "/mcp", &MCP_HEADERS, body).await;
            assert!(
                (400..500).contains(&r.status) || (r.status == 200 && r.body.contains("error")),
                "{body:?} -> {} {}",
                r.status,
                r.body
            );
        }
        // an unknown method gets a JSON-RPC error object
        let r = http(
            addr,
            "POST",
            "/mcp",
            &MCP_HEADERS,
            r#"{"jsonrpc":"2.0","id":9,"method":"no/such"}"#,
        )
        .await;
        assert!(r.status < 500, "{} {}", r.status, r.body);
        // wrong content type, and a request without a session
        let r = http(
            addr,
            "POST",
            "/mcp",
            &[AUTH, "Content-Type: text/plain", MCP_HEADERS[2]],
            INIT,
        )
        .await;
        assert!((400..500).contains(&r.status), "{}", r.status);
        let r = http(
            addr,
            "POST",
            "/mcp",
            &MCP_HEADERS,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        )
        .await;
        assert!((400..500).contains(&r.status), "{} {}", r.status, r.body);
        // the server is still alive after all of it
        let r = http(addr, "POST", "/mcp", &MCP_HEADERS, INIT).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// /api/state's camera line while a capture holds the camera: answered at
    /// once from describe()'s cache (or "busy"), never by queueing behind the
    /// capture, and without stalling the runtime (a single-threaded one here).
    #[tokio::test]
    async fn camera_line_does_not_wait_for_a_capture() {
        let dir = scratch("camline");
        let app = test_app(&dir, csi());
        use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
        let ticks = Arc::new(AtomicU32::new(0));
        // Longest time between two ticks, in ms: a runtime thread blocked by
        // camera_backend shows up here whatever the scheduling order is.
        let max_gap = Arc::new(AtomicU64::new(0));
        let ticker = tokio::spawn({
            let (ticks, max_gap) = (ticks.clone(), max_gap.clone());
            async move {
                let mut last = std::time::Instant::now();
                loop {
                    let now = std::time::Instant::now();
                    max_gap.fetch_max((now - last).as_millis() as u64, Relaxed);
                    last = now;
                    ticks.fetch_add(1, Relaxed);
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        });
        // On one hart the ticker may not have run yet (a fast spawn_blocking
        // can finish before its first poll): let it start before measuring.
        while ticks.load(Relaxed) < 1 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // Take the camera on a helper thread: other tests capture under the
        // same process-wide lock, and waiting for it on the runtime thread
        // would stall the ticker (the cause of this test's flakiness).
        let (held_tx, held_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let holder = std::thread::spawn(move || {
            let _camera = crate::libcamera::hold_camera();
            let _ = held_tx.send(());
            let _ = release_rx.recv();
        });
        held_rx.await.expect("camera holder died");
        // Only the call under test is measured, not the wait for the lock.
        max_gap.store(0, Relaxed);
        let t = std::time::Instant::now();
        let line = camera_backend(&app).await;
        let took = t.elapsed();
        drop(release_tx);
        holder.join().unwrap();
        // The runtime kept running: still ticking after the call.
        let after = ticks.load(Relaxed);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(ticks.load(Relaxed) > after, "ticker stopped");
        ticker.abort();
        assert!(line.starts_with("CSI module via libcamera ("), "{line}");
        assert!(
            took < Duration::from_secs(1),
            "waited for the camera: {took:?}"
        );
        let gap = max_gap.load(Relaxed);
        assert!(gap < 400, "runtime thread was blocked for {gap} ms");
        let v4l2 = camera_backend(&test_app(&dir, Default::default())).await;
        assert_eq!(v4l2, "UVC webcam /nonexistent/video-for-test");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A fake still program (`--csi-still` takes a path) that logs when it
    /// starts and ends, sleeps, and prints a minimal JPEG.
    fn fake_still(dir: &std::path::Path, sleep: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("fake-still");
        let log = dir.join("log");
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\n[ \"$1\" = __probe ] && exit 0\necho start >> {log}\nsleep {sleep}\nprintf '\\377\\330\\377\\331'\necho end >> {log}\n",
                log = log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Wait out ETXTBSY from another thread's fork holding the write fd.
        for _ in 0..500 {
            match std::process::Command::new(&path).arg("__probe").status() {
                Ok(_) => break,
                Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(e) => panic!("probe fake still: {e}"),
            }
        }
        path
    }

    fn csi() -> crate::capture::Backend {
        crate::capture::Backend::Csi {
            settle: Duration::from_millis(1),
            autofocus: false,
            lock: None,
            extra_args: vec![],
        }
    }

    /// A client that hangs up in the middle of a capture: the capture
    /// finishes on its own (nothing is left running), the camera is released
    /// and the next request works. Needs the process-wide still program, which
    /// can be set once; if another test got there first the test does nothing.
    #[tokio::test]
    async fn disconnect_mid_capture_leaves_nothing_holding_the_camera() {
        let dir = scratch("disc");
        let still = fake_still(&dir, "1");
        crate::libcamera::set_still(still.to_str().unwrap());
        if crate::libcamera::still() != still.to_str().unwrap() {
            eprintln!("skipped: the still program was already set");
            return;
        }
        let addr = serve(&test_app(&dir, csi())).await;
        let log = dir.join("log");
        let lines = || std::fs::read_to_string(&log).unwrap_or_default();
        // Other tests (recordings, stills) take the process-wide camera too,
        // back to back with default test threads: a capture here may queue
        // behind them for seconds. Generous deadlines, not wall-clock bets.
        let patience = Duration::from_secs(60);

        // the plain capture works: 200, image/jpeg
        let r = http_within(addr, "GET", "/shot.jpg", &[AUTH], "", patience).await;
        assert_eq!(r.status, 200, "{}", r.body);
        assert_eq!(r.header("content-type"), Some("image/jpeg"));
        assert_eq!(r.header("cache-control"), Some("no-store"));
        assert_eq!(lines(), "start\nend\n");

        // hang up while the still program sleeps
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(format!("GET /shot.jpg HTTP/1.1\r\nHost: {addr}\r\n{AUTH}\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let deadline = std::time::Instant::now() + patience;
        while lines().matches("start").count() < 2 && std::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(lines().matches("start").count(), 2, "capture started");
        drop(s);

        // it runs to its end, then a new request gets the camera
        let r = http_within(addr, "GET", "/shot.jpg", &[AUTH], "", patience).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let l = lines();
        assert_eq!(l.matches("end").count(), 3, "{l}");
        // never two at once: start/end strictly alternate
        assert_eq!(l, "start\nend\n".repeat(3), "{l}");
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---- F2: /api/state keeps the access key off the hotspot ---------------

    /// A state as `api_state` builds it, with every optional field filled in
    /// and the test key set.
    fn full_state(client: &'static str) -> StateJson {
        StateJson {
            hostname: "tailvision-test".into(),
            client,
            wifi: WifiJson {
                hotspot: true,
                state: "connected".into(),
                ssid: Some("home".into()),
                ip: Some("10.42.0.1".into()),
            },
            scan: vec![ApJson {
                ssid: "home".into(),
                signal: 70,
                open: false,
            }],
            saved: vec!["home".into()],
            net_error: Some("e".into()),
            provisioning: Some(ProvisioningJson {
                ssid: "home".into(),
                ip: Some("192.168.1.5".into()),
                internet: true,
                tailscale_running: false,
                auth_url: Some("https://login.tailscale.com/a/x".into()),
                note: Some("n".into()),
                error: Some("e".into()),
            }),
            tailscale: TailscaleJson {
                state: "NeedsLogin".into(),
                running: false,
                dns_name: Some("tv.example.ts.net".into()),
                ips: vec!["100.64.0.2".into()],
                auth_url: Some("https://login.tailscale.com/a/x".into()),
                login_running: true,
                login_error: Some("e".into()),
                error: Some("e".into()),
            },
            camera: CameraJson {
                backend: "UVC webcam".into(),
            },
            gadget: false,
            key: Some(KEY.into()),
            key_set: true,
            setup_code: Some(TEST_CODE.into()),
            urls: UrlsJson {
                local: "http://tailvision-test.local".into(),
                tailnet: "http://tv.example.ts.net".into(),
            },
        }
    }

    /// Every object key anywhere in `v`, with its value.
    fn all_fields(v: &serde_json::Value, out: &mut Vec<(String, serde_json::Value)>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    out.push((k.to_ascii_lowercase(), x.clone()));
                    all_fields(x, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| all_fields(x, out)),
            _ => {}
        }
    }

    /// A setup code for the tests, in the display form (not a real unit's).
    const TEST_CODE: &str = "TEST-CODE";

    /// No access key, setup code, PSK or Tailscale auth key, by name or by
    /// value.
    fn assert_no_secrets(v: &serde_json::Value) {
        let text = v.to_string();
        assert!(!text.contains(KEY), "the access key leaks: {text}");
        assert!(!text.contains(TEST_CODE), "the setup code leaks: {text}");
        let mut fields = Vec::new();
        all_fields(v, &mut fields);
        for (name, value) in fields {
            let secret = ["key", "mcp_key", "psk", "password", "authkey", "auth_key"]
                .contains(&name.as_str())
                || name.contains("psk")
                || name.contains("authkey")
                || name.contains("auth_key")
                || name.contains("code");
            assert!(
                !secret || value.is_null(),
                "secret field {name} = {value} in {text}"
            );
        }
    }

    #[test]
    fn api_state_hotspot_has_no_key_psk_or_auth_key() {
        let v = serde_json::to_value(redact_for(Client::Hotspot, full_state("hotspot"))).unwrap();
        assert_no_secrets(&v);
        assert_eq!(v["key"], serde_json::Value::Null);
        // the page still learns that a key exists
        assert_eq!(v["key_set"], true);
    }

    #[test]
    fn api_state_hotspot_other_clients_get_no_key_either() {
        let v = serde_json::to_value(redact_for(Client::Other, full_state("other"))).unwrap();
        assert_no_secrets(&v);
        assert_eq!(v["setup_code"], serde_json::Value::Null);
    }

    #[test]
    fn api_state_hotspot_tailnet_peer_keeps_the_key() {
        let v = serde_json::to_value(redact_for(Client::Tailnet, full_state("tailnet"))).unwrap();
        assert_eq!(v["key"], KEY);
        assert_eq!(v["key_set"], true);
        assert_eq!(v["setup_code"], TEST_CODE);
    }

    /// The lock of `app` as a unit has it once Tailscale was Running: set up,
    /// with a code.
    fn set_up(app: &App) -> String {
        let lock = crate::setup_lock::of(app);
        lock.observe(&tailscale::Status {
            backend_state: "Running".into(),
            ..Default::default()
        });
        assert!(lock.is_set_up());
        lock.code_for_tailnet()
            .expect("a set-up unit has a code")
            .as_str()
            .to_owned()
    }

    /// Through `api_state` and `state_json` with a set-up lock: hotspot and
    /// "other" peers never get the code, by value or by name; a tailnet peer
    /// does. The probes see no Tailscale here (no CLI on the test host), so
    /// this is also the case of a unit that is not on Tailscale right now.
    #[tokio::test]
    async fn api_state_shows_the_setup_code_to_tailnet_peers_only() {
        let dir = scratch("state-code");
        let app = test_app(&dir, Default::default());
        let code = set_up(&app);
        for (peer, client) in [
            ("10.42.0.23:52000", "hotspot"),
            ("127.0.0.1:52000", "other"),
        ] {
            let Json(s) = api_state(State(app.clone()), ConnectInfo(peer.parse().unwrap())).await;
            assert_eq!(s.client, client);
            assert_eq!(s.setup_code, None, "{client}");
            let v = serde_json::to_value(&s).unwrap();
            assert!(!v.to_string().contains(&code), "{client}: {v}");
            assert_no_secrets(&v);
        }
        let cache = ProbeCache::default();
        for c in [Client::Hotspot, Client::Other] {
            assert_eq!(state_json(&app, c, &cache).await.setup_code, None, "{c:?}");
        }
        let s = state_json(&app, Client::Tailnet, &cache).await;
        assert_eq!(s.setup_code.as_deref(), Some(code.as_str()));
        // A Tailscale key expiry (NeedsLogin) leaves the code and the flag.
        crate::setup_lock::of(&app).observe(&tailscale::Status {
            backend_state: "NeedsLogin".into(),
            ..Default::default()
        });
        assert!(crate::setup_lock::of(&app).is_set_up());
        let s = state_json(&app, Client::Tailnet, &cache).await;
        assert_eq!(s.setup_code.as_deref(), Some(code.as_str()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn setup_code_generate_replaces_the_code_and_never_returns_it() {
        let dir = scratch("code-gen");
        let app = test_app(&dir, Default::default());
        // An unconfigured unit has an open console and gets no code.
        let (st, Json(r)) = setup_code_generate(State(app.clone())).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        assert!(!r.ok);
        assert!(crate::setup_lock::of(&app).code_for_tailnet().is_none());
        let old = set_up(&app);
        let (st, Json(r)) = setup_code_generate(State(app.clone())).await;
        assert_eq!(st, StatusCode::OK);
        assert!(r.ok);
        assert_eq!(r.message, CODE_SET_MSG);
        let new = crate::setup_lock::of(&app)
            .code_for_tailnet()
            .unwrap()
            .as_str()
            .to_owned();
        assert_ne!(new, old);
        assert!(!r.message.contains(&new) && !r.message.contains(&old));
        // The old code no longer unlocks; the new one does.
        let lock = crate::setup_lock::of(&app);
        assert!(lock.try_unlock(&old).await.is_err());
        assert!(lock.is_locked());
        assert!(lock.try_unlock(&new).await.is_ok());
        assert!(!lock.is_locked());
        // And it is on disk: a restart of the service reads the new code.
        let reopened = crate::setup_lock::SetupLock::open(&dir);
        assert_eq!(reopened.code_for_tailnet().unwrap().as_str(), new);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A LAN ("other") client cannot replace the code: the gate answers 403
    /// before the handler runs, exactly as for `/api/key/generate`.
    #[tokio::test]
    async fn setup_code_generate_is_closed_to_other_clients() {
        let dir = scratch("code-gen-other");
        let app = test_app(&dir, Default::default());
        let code = set_up(&app);
        let addr = serve_hardened(&app, true).await;
        let r = http(
            addr,
            "POST",
            "/api/setup-code/generate",
            &["X-Tailvision: 1"],
            "",
        )
        .await;
        assert_eq!(r.status, 403, "{}", r.body);
        assert!(!r.body.contains(&code));
        let now = crate::setup_lock::of(&app).code_for_tailnet().unwrap();
        assert_eq!(now.as_str(), code);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn logout_success_clears_the_setup_lock() {
        let dir = scratch("logout-ok");
        let app = test_app(&dir, Default::default());
        set_up(&app);
        let (st, Json(r)) = after_logout(&app, Ok(())).await;
        assert_eq!(st, StatusCode::OK);
        assert!(r.ok);
        let lock = crate::setup_lock::of(&app);
        assert!(!lock.is_set_up());
        assert!(!lock.is_locked());
        assert!(lock.code_for_tailnet().is_none());
        let s = state_json(&app, Client::Tailnet, &ProbeCache::default()).await;
        assert_eq!(s.setup_code, None);
        // On disk too: the next start is an unconfigured unit, not a locked one.
        let reopened = crate::setup_lock::SetupLock::open(&dir);
        assert!(!reopened.is_set_up());
        assert!(!reopened.is_locked());
        assert!(reopened.code_for_tailnet().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn logout_failure_clears_nothing() {
        let dir = scratch("logout-fail");
        let app = test_app(&dir, Default::default());
        let code = set_up(&app);
        // The handler itself: the test build's `tailscale` does not exist, so
        // the logout fails.
        let (st, Json(r)) = tailscale_logout(State(app.clone())).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        assert!(!r.ok);
        let (st, _) = after_logout(&app, Err(anyhow::anyhow!("tailscale logout failed"))).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        let lock = crate::setup_lock::of(&app);
        assert!(lock.is_set_up());
        assert!(lock.is_locked());
        assert_eq!(lock.code_for_tailnet().unwrap().as_str(), code);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Through the handler: a 10.42.0.x peer is classified as the hotspot
    /// (no probe needed for that) and gets no key. The status reads it makes
    /// (`hostname`, nmcli or wpa_supplicant, `tailscale status`) are
    /// read-only and fall back to defaults on a host without them.
    #[tokio::test]
    async fn api_state_hotspot_handler_omits_the_key() {
        let dir = scratch("state-hotspot");
        let app = test_app(&dir, Default::default());
        let peer: SocketAddr = "10.42.0.23:50000".parse().unwrap();
        let Json(state) = api_state(State(app), ConnectInfo(peer)).await;
        let v = serde_json::to_value(state).unwrap();
        assert_eq!(v["client"], "hotspot");
        assert_no_secrets(&v);
        assert_eq!(v["key_set"], true);
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---- F2, F3, F7 (docs/host-audit.md section 4) -----------------------

    #[test]
    fn host_normalization() {
        assert_eq!(
            normalize_host("Tailvision-01.local:8080"),
            "tailvision-01.local"
        );
        assert_eq!(
            normalize_host("unit.tail1234.ts.net."),
            "unit.tail1234.ts.net"
        );
        assert_eq!(normalize_host("[::1]:80"), "::1");
        assert_eq!(normalize_host("[fd7a:115c:a1e0::1]"), "fd7a:115c:a1e0::1");
        assert_eq!(normalize_host("::1"), "::1");
        assert_eq!(normalize_host("10.42.0.1:80"), "10.42.0.1");
        assert!(is_name_of("tailvision-01", "Tailvision-01\n"));
        assert!(is_name_of("tailvision-01.local", "tailvision-01"));
        assert!(!is_name_of("tailvision-01.evil", "tailvision-01"));
        assert!(!is_name_of(".local", ""));
        assert!(is_own_ip("127.0.0.1".parse().unwrap()));
        assert!(is_own_ip("::1".parse().unwrap()));
        assert!(is_own_ip("::ffff:127.0.0.1".parse().unwrap()));
        assert!(is_own_ip(HOTSPOT_ADDRESS.parse().unwrap()));
        assert!(!is_own_ip("0.0.0.0".parse().unwrap()));
        assert!(!is_own_ip("224.0.0.251".parse().unwrap()));
        assert!(!is_own_ip("192.0.2.77".parse().unwrap()));
    }

    #[test]
    fn captive_probes_still_get_the_portal() {
        use HostVerdict::*;
        let hs = Client::Hotspot;
        // probe names: the redirect, whatever the path
        for host in [
            "captive.apple.com",
            "connectivitycheck.gstatic.com:80",
            "www.msftconnecttest.com.",
        ] {
            assert_eq!(
                host_verdict(hs, false, host, "/hotspot-detect.html"),
                Portal,
                "{host}"
            );
            assert_eq!(host_verdict(hs, false, host, "/"), Portal, "{host}");
        }
        // other foreign names: the redirect where fallback answers anyway
        assert_eq!(
            host_verdict(hs, false, "example.com", "/generate_204"),
            Portal
        );
        // but never a real route
        for path in ["/", "/api/state", "/mcp", "/shot.jpg", "/api/key/generate"] {
            assert_eq!(
                host_verdict(hs, false, "evil.example", path),
                Reject,
                "{path}"
            );
        }
        // off the hotspot a foreign name is always rejected, probe or not
        for c in [Client::Tailnet, Client::Other] {
            assert_eq!(host_verdict(c, false, "captive.apple.com", "/x"), Reject);
            assert_eq!(host_verdict(c, false, "evil.example", "/"), Reject);
            assert_eq!(host_verdict(c, true, "evil.example", "/"), Pass);
        }
    }

    #[tokio::test]
    async fn hotspot_state_has_no_key() {
        let dir = scratch("statekey");
        let app = test_app(&dir, Default::default());
        let code = set_up(&app);
        let peer: SocketAddr = "10.42.0.23:51000".parse().unwrap();
        let Json(s) = api_state(State(app.clone()), ConnectInfo(peer)).await;
        assert_eq!(s.client, "hotspot");
        assert_eq!(s.key, None);
        assert!(s.key_set);
        assert_eq!(s.setup_code, None);
        let v = serde_json::to_value(&s).unwrap();
        assert!(!v.to_string().contains(KEY), "{v}");
        assert!(!v.to_string().contains(&code), "{v}");
        // only a tailnet peer gets the key (redact_for): not "other" either
        let peer: SocketAddr = "127.0.0.1:51000".parse().unwrap();
        let Json(s) = api_state(State(app), ConnectInfo(peer)).await;
        assert_eq!(s.client, "other");
        assert_eq!(s.key, None);
        assert_eq!(s.setup_code, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn api_state_probes_are_cached() {
        let dir = scratch("probes");
        let app = test_app(&dir, Default::default());
        let cache = ProbeCache::default();
        let runs = || cache.runs.load(std::sync::atomic::Ordering::Relaxed);
        let a = state_json(&app, Client::Tailnet, &cache).await;
        let b = state_json(&app, Client::Tailnet, &cache).await;
        assert_eq!(runs(), 1, "two quick calls ran the probes twice");
        assert_eq!(a.camera.backend, b.camera.backend);
        cache.invalidate().await;
        state_json(&app, Client::Tailnet, &cache).await;
        assert_eq!(runs(), 2, "invalidate did not force a new probe");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `what` is the request path or a label; for `/` the CSP expected is
    /// the setup page's (frame-ancestors 'none' plus the script hashes).
    fn assert_security_headers(r: &Reply, what: &str) {
        assert_eq!(
            r.header("x-frame-options"),
            Some("DENY"),
            "{what}\n{}",
            r.head
        );
        assert_eq!(
            r.header("content-security-policy"),
            csp_for(what).to_str().ok(),
            "{what}"
        );
        assert!(
            r.header("content-security-policy")
                .is_some_and(|c| c.starts_with("frame-ancestors 'none'")),
            "{what}"
        );
        assert_eq!(r.header("referrer-policy"), Some("no-referrer"), "{what}");
    }

    #[tokio::test]
    async fn foreign_host_is_rejected_everywhere() {
        let dir = scratch("host");
        let addr = serve(&test_app(&dir, Default::default())).await;
        for path in ["/", "/shot.jpg", "/debug.jpg", "/mcp", "/nowhere"] {
            for host in [
                "Host: evil.example",
                "Host: evil.example:80",
                "Host: 192.0.2.77",
            ] {
                let r = http(addr, "GET", path, &[AUTH, host], "").await;
                assert_eq!(r.status, 421, "{path} {host}: {}", r.body);
                assert_security_headers(&r, path);
            }
        }
        // /mcp with a valid key and a real MCP request: still rejected
        let foreign = [
            MCP_HEADERS[0],
            MCP_HEADERS[1],
            MCP_HEADERS[2],
            "Host: evil.example",
        ];
        let r = http(addr, "POST", "/mcp", &foreign, INIT).await;
        assert_eq!(r.status, 421, "{}", r.body);
        // the unit's own names pass: loopback by address and by name, any case
        let port = addr.port();
        for host in [
            format!("Host: 127.0.0.1:{port}"),
            format!("Host: LOCALHOST:{port}"),
            "Host: [::1]".to_string(),
            "Host: 10.42.0.1".to_string(),
        ] {
            let h = [
                MCP_HEADERS[0],
                MCP_HEADERS[1],
                MCP_HEADERS[2],
                host.as_str(),
            ];
            let r = http(addr, "POST", "/mcp", &h, INIT).await;
            assert_eq!(r.status, 200, "{host}: {}", r.body);
            assert_security_headers(&r, &host);
        }
        // the kernel's hostname, plain and .local, with a trailing dot
        if let Some(k) = kernel_hostname()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
        {
            for host in [
                format!("Host: {k}"),
                format!("Host: {k}.local."),
                format!("Host: {}.local:{port}", k.to_uppercase()),
            ] {
                let r = http(addr, "GET", "/shot.jpg", &[AUTH, host.as_str()], "").await;
                assert_eq!(r.status, 500, "{host}: {}", r.body);
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn responses_carry_the_security_headers() {
        let dir = scratch("headers");
        let addr = serve(&test_app(&dir, Default::default())).await;
        // a 401, the 403s and a handler's own 500 all carry them
        for (path, extra, status) in [
            ("/shot.jpg", &[][..], 401),
            ("/", &[AUTH][..], 403),
            ("/nowhere", &[AUTH][..], 403),
            ("/shot.jpg", &[AUTH][..], 500),
        ] {
            let r = http(addr, "GET", path, extra, "").await;
            assert_eq!(r.status, status, "{path}: {}", r.body);
            assert_security_headers(&r, path);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn setup_posts_need_json_or_the_custom_header() {
        let dir = scratch("csrf");
        let addr = serve(&test_app(&dir, Default::default())).await;
        for path in [
            "/api/go-online",
            "/api/cancel",
            "/api/wifi/rescan",
            "/api/tailscale/login",
            "/api/tailscale/logout",
            "/api/key/generate",
            "/api/setup-code/generate",
            "/api/wifi/join",
        ] {
            // what a cross-site form or a no-preflight fetch can send
            for extra in [
                &[][..],
                &["Content-Type: text/plain"][..],
                &["Content-Type: text/plain; x=application/json"][..],
                &["Content-Type: application/x-www-form-urlencoded"][..],
                &["X-Tailvision: 0"][..],
            ] {
                let r = http(addr, "POST", path, extra, "").await;
                assert_eq!(r.status, 403, "{path} {extra:?}");
                assert!(
                    r.body.contains("X-Tailvision: 1"),
                    "{path} {extra:?}: {}",
                    r.body
                );
                assert_security_headers(&r, path);
            }
            // with either header the CSRF check passes and the client gate
            // (loopback is "other") answers
            for extra in [
                &["Content-Type: application/json"][..],
                &["Content-Type: Application/JSON; charset=utf-8"][..],
                &["X-Tailvision: 1"][..],
            ] {
                let r = http(addr, "POST", path, extra, "").await;
                assert_eq!(r.status, 403, "{path} {extra:?}");
                assert!(
                    r.body.contains("setup hotspot"),
                    "{path} {extra:?}: {}",
                    r.body
                );
            }
        }
        // GETs are not affected
        let r = http(addr, "GET", "/api/state", &[], "").await;
        assert!(r.body.contains("setup hotspot"), "{}", r.body);
        let _ = std::fs::remove_dir_all(dir);
    }
    // ---- plan #600: gaps found by cargo-mutants (docs/mutants/web.md) -----

    /// An `App` whose Wi-Fi interface is the loopback `lo`: its ifindex is
    /// readable in /sys on every Linux host, so the link-local check has a
    /// real interface to compare the scope id with.
    fn app_on_lo(dir: &std::path::Path) -> (App, u32) {
        let mut app = test_app(dir, Default::default());
        app.cli = Arc::new(crate::Cli::parse_from([
            "tailvision",
            "--state-dir",
            dir.to_str().unwrap(),
            "--wifi-iface",
            "lo",
        ]));
        let idx = std::fs::read_to_string("/sys/class/net/lo/ifindex")
            .expect("/sys/class/net/lo/ifindex")
            .trim()
            .parse()
            .unwrap();
        (app, idx)
    }

    fn v6(ip: &str, scope: u32) -> SocketAddr {
        SocketAddr::V6(std::net::SocketAddrV6::new(
            ip.parse().unwrap(),
            1234,
            0,
            scope,
        ))
    }

    #[tokio::test]
    async fn link_local_peer_is_the_hotspot_only_on_the_wifi_interface() {
        let dir = scratch("ll");
        let (app, idx) = app_on_lo(&dir);
        // hotspot down: nobody is on it
        assert_eq!(classify(&app, v6("fe80::1", idx)).await, Client::Other);
        *app.net.hotspot_since.lock().await = Some(Instant::now());
        // link-local, right interface, hotspot up
        assert!(on_hotspot_link_local(&app, v6("fe80::1", idx)).await);
        assert_eq!(classify(&app, v6("fe80::1", idx)).await, Client::Hotspot);
        // no scope id
        assert!(!on_hotspot_link_local(&app, v6("fe80::1", 0)).await);
        // not link-local, scope matches
        assert!(!on_hotspot_link_local(&app, v6("2001:db8::1", idx)).await);
        // another interface
        assert!(!on_hotspot_link_local(&app, v6("fe80::1", idx + 1000)).await);
        // IPv4 peer
        assert!(!on_hotspot_link_local(&app, "10.42.0.5:1".parse().unwrap()).await);
        // interface without an ifindex file
        let mut other = app.clone();
        other.cli = Arc::new(crate::Cli::parse_from([
            "tailvision",
            "--wifi-iface",
            "no-such-iface0",
        ]));
        assert!(!on_hotspot_link_local(&other, v6("fe80::1", idx)).await);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn classify_covers_hotspot_tailnet_and_other() {
        let dir = scratch("classify");
        let app = test_app(&dir, Default::default());
        let c = |a: &str| classify(&app, a.parse().unwrap());
        assert_eq!(c("10.42.0.5:1").await, Client::Hotspot);
        assert_eq!(c("10.42.0.1:1").await, Client::Other);
        assert_eq!(c("203.0.113.5:1").await, Client::Other);
        // In the tailnet range but not a peer `tailscale` knows (the CLI of a
        // test is a path that does not exist): Other. With `||` any such
        // address would be Tailnet.
        let in_range = SocketAddr::from((std::net::Ipv4Addr::new(100, 64, 1, 2), 1));
        assert!(in_tailnet_range(in_range.ip()));
        assert_eq!(classify(&app, in_range).await, Client::Other);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn index_serves_the_setup_page() {
        let Html(page) = index().await;
        assert_eq!(page, include_str!("setup.html"));
        assert!(page.contains("<html"));
    }

    #[tokio::test]
    async fn key_generate_stores_a_new_key_and_says_where_to_find_it() {
        let dir = scratch("keygen");
        let app = test_app(&dir, Default::default());
        let (st, Json(r)) = key_generate(State(app.clone())).await;
        assert_eq!(st, StatusCode::OK);
        assert!(r.ok);
        assert_eq!(r.message, KEY_SET_MSG);
        // the page never asks for the key; the reply must not say it does
        assert!(!r.message.contains("will ask"), "{}", r.message);
        let k = app.config.read().await.mcp_key.clone();
        assert!(
            k.as_deref().is_some_and(|k| k.len() == 48 && k != KEY),
            "{k:?}"
        );
        let on_disk = config::Store::new(&dir).load().unwrap();
        assert_eq!(on_disk.mcp_key, k);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn save_key_keeps_the_rest_of_the_config_and_reports_a_failed_save() {
        let dir = scratch("savekey");
        let app = test_app(&dir, Default::default());
        save_key(&app, Some("k1".into())).await.unwrap();
        assert_eq!(app.config.read().await.mcp_key.as_deref(), Some("k1"));
        assert_eq!(
            config::Store::new(&dir).load().unwrap().mcp_key.as_deref(),
            Some("k1")
        );
        // a store that cannot write: the key in memory stays as it was
        let mut bad = app.clone();
        std::fs::write(dir.join("file"), b"x").unwrap();
        bad.store = Arc::new(config::Store::new(&dir.join("file/sub")));
        assert!(save_key(&bad, Some("k2".into())).await.is_err());
        assert_eq!(bad.config.read().await.mcp_key.as_deref(), Some("k1"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn tailscale_key_is_kept_while_offline_and_tried_at_once_while_online() {
        // Which branch runs depends on the host's default route. Both are
        // checked: under `cfg(test)` the `tailscale` CLI is a path that does
        // not exist (`tailscale::cli`), so the online branch fails at once
        // and never touches a real tailscaled.
        let online = netmgr::any_online().await.unwrap_or(false);
        let dir = scratch("tskey");
        let app = test_app(&dir, Default::default());
        let (st, Json(r)) = tailscale_key(
            State(app.clone()),
            Json(AuthKeyForm {
                authkey: " tskey-x \n".into(),
            }),
        )
        .await;
        let pending = app.net.pending_auth_key.lock().await.clone();
        if online {
            assert_eq!(st, StatusCode::BAD_REQUEST, "{}", r.message);
            assert!(!r.ok, "{}", r.message);
            assert!(!r.message.contains("tskey-x"), "{}", r.message);
            assert_eq!(pending, None);
        } else {
            assert_eq!(st, StatusCode::OK);
            assert!(r.ok && r.message.contains("stored"), "{}", r.message);
            assert_eq!(pending.as_deref(), Some("tskey-x"));
        }
        let (st, Json(r)) = tailscale_key(
            State(app.clone()),
            Json(AuthKeyForm {
                authkey: "   ".into(),
            }),
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        assert!(!r.ok);
        assert_eq!(r.message, "auth key is empty");
        assert_eq!(*app.net.pending_auth_key.lock().await, pending);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn kernel_hostname_is_the_proc_file() {
        let want = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap();
        assert!(!want.trim().is_empty());
        assert_eq!(kernel_hostname(), Some(want));
    }

    #[tokio::test]
    async fn fallback_sends_a_hotspot_peer_to_its_local_name_and_others_home() {
        let loc = |r: Redirect| {
            let r = r.into_response();
            assert_eq!(r.status(), StatusCode::TEMPORARY_REDIRECT);
            r.headers()[header::LOCATION].to_str().unwrap().to_string()
        };
        let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap();
        let hotspot = loc(fallback(ConnectInfo("10.42.0.5:4000".parse().unwrap())).await);
        assert_eq!(hotspot, portal_url(Some(&host)));
        assert!(hotspot.starts_with("http://") && hotspot.ends_with(".local/"));
        assert_ne!(hotspot, "http://10.42.0.1/");
        let other = loc(fallback(ConnectInfo("203.0.113.5:4000".parse().unwrap())).await);
        assert_eq!(other, "/");
    }

    #[tokio::test]
    async fn recording_paths_need_the_key_from_outside() {
        let dir = scratch("rec");
        let addr = serve(&test_app(&dir, Default::default())).await;
        for path in ["/record.mp4", "/recordings/1/a.mp4"] {
            let r = http(addr, "GET", path, &[], "").await;
            assert_eq!(r.status, 401, "{path}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    // The survivors the re-measure found outside the 16 listed ones.

    #[test]
    fn unspecified_and_multicast_ipv6_are_not_own_addresses() {
        // a bind to `::` succeeds, so only the "special" check refuses it
        assert!(!is_own_ip("::".parse().unwrap()));
        assert!(!is_own_ip("ff02::1".parse().unwrap()));
    }

    #[test]
    fn routed_names_the_router_paths() {
        for p in [
            "/",
            "/shot.jpg",
            "/screen.jpg",
            "/debug.jpg",
            "/record.mp4",
            "/mcp",
            "/mcp/x",
            "/api/state",
            "/recordings/1/a.mp4",
        ] {
            assert!(routed(p), "{p}");
        }
        for p in ["/generate_204", "/hotspot-detect.html", "/apix", "/mcpx"] {
            assert!(!routed(p), "{p}");
        }
    }

    #[test]
    fn redact_uri_adds_nothing_for_an_empty_pair() {
        let r = |s: &str| redact_uri(&s.parse().unwrap());
        assert_eq!(r("/a?w=1&&h=2"), "/a?w=1&&h=2");
        assert_eq!(r("/a?"), "/a?");
        assert_eq!(r("/a?&key=SECRET&"), "/a?&key=REDACTED&");
    }

    /// `host_allowed` for each of `hosts` while the process's probe cache
    /// holds `probes`. The cache is shared by every test of this binary, so
    /// another test may replace or drop it meanwhile: the answers count only
    /// if the cache still holds these very probes afterwards (nothing else
    /// ever puts them back), and the cache is emptied again before returning.
    async fn host_allowed_with(app: &App, probes: Probes, hosts: &[&str]) -> Vec<bool> {
        let mine = Arc::new(probes);
        for _ in 0..100 {
            *PROBES.slot.lock().await = Some((Instant::now(), mine.clone()));
            let mut got = Vec::new();
            for h in hosts {
                got.push(host_allowed(app, h).await);
            }
            let mut slot = PROBES.slot.lock().await;
            if slot.as_ref().is_some_and(|(_, p)| Arc::ptr_eq(p, &mine)) {
                *slot = None;
                return got;
            }
        }
        panic!("the probe cache never kept the test's probes");
    }

    #[tokio::test]
    async fn host_check_knows_the_probed_addresses_and_tailnet_names() {
        let dir = scratch("hostprobe");
        let app = test_app(&dir, Default::default());
        // What the unit really reports, plus addresses and a tailnet name
        // from the documentation ranges that nothing else here uses.
        let real = PROBES.get(&app).await;
        let probes = |dns: Option<&str>| Probes {
            hostname: real.hostname.clone(),
            wifi: netmgr::WifiStatus {
                ip: Some("198.51.100.8/24".into()),
                ..real.wifi.clone()
            },
            saved: real.saved.clone(),
            ts: tailscale::Status {
                ips: vec!["198.51.100.7".into(), "2001:db8:7::7".into()],
                dns_name: dns.map(String::from),
                ..real.ts.clone()
            },
            camera: real.camera.clone(),
        };
        let hosts = [
            "198.51.100.7",                 // Tailscale address
            "[2001:db8:7::7]:80",           // and its IPv6 one
            "198.51.100.8:8080",            // Wi-Fi address, given with a prefix length
            "198.51.100.9",                 // nobody's
            "Probe-Unit.tail-test.example", // the full tailnet name
            "probe-unit:80",                // its first label
            "tail-test",                    // a later label
            "evil.example",                 // foreign
        ];
        let got = host_allowed_with(&app, probes(Some("probe-unit.tail-test.example.")), &hosts);
        assert_eq!(
            got.await,
            [true, true, true, false, true, true, false, false],
            "{hosts:?}"
        );
        // a tailnet name that is only a dot names nothing
        let got = host_allowed_with(&app, probes(Some(".")), &["evil.example", ""]).await;
        assert_eq!(got, [false, false]);
        let got = host_allowed_with(&app, probes(None), &["probe-unit"]).await;
        assert_eq!(got, [false]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
