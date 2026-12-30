//! Tailscale control through the `tailscale` CLI.

use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Default)]
pub struct Status {
    /// `Running`, `NeedsLogin`, `Stopped`, `NoState`, or `unavailable` when the CLI fails.
    pub backend_state: String,
    pub dns_name: Option<String>,
    pub ips: Vec<String>,
    pub auth_url: Option<String>,
    pub error: Option<String>,
}

impl Status {
    pub fn is_running(&self) -> bool {
        self.backend_state == "Running"
    }
}

/// The `tailscale` CLI, found on `PATH`. Under `cfg(test)` it is the stub of
/// the running test (`tests::Stub`), or a path that does not exist, so no
/// test ever runs a real CLI.
fn cli() -> Command {
    #[cfg(not(test))]
    let program = std::ffi::OsString::from("tailscale");
    #[cfg(test)]
    let program = tests::stub_program();
    Command::new(program)
}

pub async fn status() -> Status {
    status_from_output(cli().args(["status", "--json"]).output().await)
}

/// Maps the result of running `tailscale status --json` to a `Status`: a CLI
/// that cannot be run or exits non-zero is `unavailable`, with the reason.
fn status_from_output(res: std::io::Result<std::process::Output>) -> Status {
    let out = match res {
        Ok(o) => o,
        Err(e) => {
            return Status {
                backend_state: "unavailable".into(),
                error: Some(e.to_string()),
                ..Default::default()
            };
        }
    };
    if !out.status.success() {
        return Status {
            backend_state: "unavailable".into(),
            error: Some(String::from_utf8_lossy(&out.stderr).trim().to_string()),
            ..Default::default()
        };
    }
    parse_status(&out.stdout)
}

/// Turns the output of `tailscale status --json` into a `Status`.
fn parse_status(json: &[u8]) -> Status {
    let v: serde_json::Value = match serde_json::from_slice(json) {
        Ok(v) => v,
        Err(e) => {
            return Status {
                backend_state: "unavailable".into(),
                error: Some(e.to_string()),
                ..Default::default()
            };
        }
    };
    let s = |p: &serde_json::Value| p.as_str().map(|s| s.trim_end_matches('.').to_string());
    Status {
        backend_state: v["BackendState"].as_str().unwrap_or("unknown").to_string(),
        dns_name: s(&v["Self"]["DNSName"]).filter(|d| !d.is_empty()),
        ips: v["Self"]["TailscaleIPs"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        auth_url: s(&v["AuthURL"]).and_then(|u| https_url(&u)),
        error: None,
    }
}

/// The login URL in one line of `tailscale up --json` output, if any.
/// Longest `tailscale up` stdout line we keep; the rest of a longer line is
/// discarded.
const MAX_LINE: usize = 64 * 1024;

/// Read one line, keeping at most `cap` bytes of it (the remainder up to the
/// newline is dropped without being buffered). Invalid UTF-8 is replaced
/// lossily. `Ok(None)` at EOF; a final line without a newline is returned.
async fn read_line_capped<R: tokio::io::AsyncBufRead + Unpin>(
    r: &mut R,
    cap: usize,
) -> std::io::Result<Option<String>> {
    let mut buf: Vec<u8> = Vec::new();
    let mut any = false;
    loop {
        let chunk = r.fill_buf().await?;
        if chunk.is_empty() {
            break;
        }
        any = true;
        let (take, done) = match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => (i + 1, true),
            None => (chunk.len(), false),
        };
        let room = cap.saturating_sub(buf.len());
        let keep = take.min(room);
        buf.extend_from_slice(&chunk[..keep]);
        r.consume(take);
        if done {
            break;
        }
    }
    if !any {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn auth_url_from_line(line: &str) -> Option<String> {
    let v = serde_json::from_str::<serde_json::Value>(line).ok()?;
    https_url(v["AuthURL"].as_str()?)
}

/// `u` if it is a well-formed `https://` URL (scheme compared case-insensitively,
/// non-empty host, no whitespace or control characters), else `None`. The setup
/// page shows the login URL as a link, so no other scheme may get through.
fn https_url(u: &str) -> Option<String> {
    if u.is_empty() {
        return None;
    }
    let rest = u
        .get(..8)
        .filter(|p| p.eq_ignore_ascii_case("https://"))
        .map(|_| &u[8..]);
    let host = rest.map(|r| r.split(['/', '?', '#']).next().unwrap_or(""));
    if host.is_some_and(|h| !h.is_empty())
        && !u.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        Some(u.to_string())
    } else {
        tracing::warn!("ignoring AuthURL that is not a well-formed https URL");
        None
    }
}

/// Whether `ip` is a tailnet peer according to tailscaled (`tailscale whois`),
/// so a request from it was authenticated by Tailscale. Answers are cached
/// for a minute: the setup page polls every few seconds.
pub async fn is_peer(ip: std::net::IpAddr) -> bool {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    static CACHE: OnceLock<Mutex<HashMap<std::net::IpAddr, (Instant, bool)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some((t, ok)) = cache.lock().unwrap().get(&ip).copied()
        && t.elapsed() < Duration::from_secs(60)
    {
        return ok;
    }
    let ok = match cli()
        .args(["whois", "--json", &ip.to_string()])
        .output()
        .await
    {
        Ok(o) if o.status.success() => whois_is_peer(&o.stdout),
        _ => false,
    };
    cache.lock().unwrap().insert(ip, (Instant::now(), ok));
    ok
}

/// Whether the output of a successful `tailscale whois --json` names a node.
/// Only a `Node` object counts: `"Node": null` (or any other type) is not a
/// peer, since this answer decides whether a request is let in.
fn whois_is_peer(stdout: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(stdout)
        .map(|v| v.get("Node").is_some_and(|n| n.is_object()))
        .unwrap_or(false)
}

/// The auth key as it may be handed to `tailscale up --auth-key`, or why not.
/// The errors never contain the key. `file:` is refused because the CLI would
/// read the key from that path: the setup page takes the key from anyone on
/// the open hotspot, and the CLI's answer ("no such file", "permission
/// denied") would tell them what exists on the unit.
fn checked_auth_key(key: &str) -> Result<&str> {
    let key = key.trim();
    if key.is_empty() {
        return Err(anyhow!("auth key is empty"));
    }
    if key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(anyhow!(
            "auth key contains whitespace or control characters"
        ));
    }
    if key
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("file:"))
    {
        return Err(anyhow!("auth key must be the key itself, not a file: path"));
    }
    Ok(key)
}

/// Arguments of the non-interactive `tailscale up`. Each element is one argv
/// entry (no shell), and the key directly follows `--auth-key`, so the CLI
/// takes it as that flag's value whatever it looks like.
fn up_key_args(key: &str) -> Result<[&str; 7]> {
    Ok([
        "up",
        "--reset",
        "--ssh",
        "--timeout",
        "90s",
        "--auth-key",
        checked_auth_key(key)?,
    ])
}

/// Arguments of `tailscale set --hostname`: the name is one argv entry and
/// directly follows the flag, so it is always its value, never an option.
fn set_hostname_args(name: &str) -> [&str; 3] {
    ["set", "--hostname", name]
}

/// Arguments of the browser login, see `Login::start` (no `--timeout`).
const LOGIN_ARGS: [&str; 4] = ["up", "--reset", "--ssh", "--json"];

/// [`LOGIN_ARGS`] plus `--hostname=<name>` when the unit's host name is a
/// valid one: the node is registered under the name the unit has when the
/// login starts, stated rather than left to tailscaled's own lookup. One
/// argv entry with `=`, so the name can never be read as an option.
fn login_args(hostname: Option<&str>) -> Vec<String> {
    let mut v: Vec<String> = LOGIN_ARGS.iter().map(|s| s.to_string()).collect();
    if let Some(h) = hostname
        .map(str::trim)
        .filter(|h| crate::netmgr::valid_hostname(h))
    {
        v.push(format!("--hostname={h}"));
    }
    v
}

/// The error for a `tailscale <what>` that exited non-zero: its trimmed
/// stderr, with every occurrence of `secret` (the auth key) blanked, because
/// callers log this text and show it on the setup page.
fn cli_error(what: &str, stderr: &[u8], secret: Option<&str>) -> anyhow::Error {
    let text = String::from_utf8_lossy(stderr);
    let text = match secret.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => text.replace(s, "[redacted]"),
        None => text.into_owned(),
    };
    anyhow!("tailscale {what} failed: {}", text.trim())
}

/// Joins the tailnet non-interactively with an auth key.
pub async fn up_with_key(key: &str) -> Result<()> {
    let out = cli()
        .args(up_key_args(key)?)
        .output()
        .await
        .context("run tailscale")?;
    if !out.status.success() {
        return Err(cli_error("up", &out.stderr, Some(key)));
    }
    Ok(())
}

/// Renames the node; only meaningful once logged in.
pub async fn set_hostname(name: &str) -> Result<()> {
    let out = cli()
        .args(set_hostname_args(name))
        .output()
        .await
        .context("run tailscale")?;
    if !out.status.success() {
        return Err(cli_error("set", &out.stderr, None));
    }
    Ok(())
}

/// A browser login in progress: `tailscale up` keeps running until the user
/// finishes authenticating on the URL it printed.
#[derive(Default)]
pub struct Login {
    inner: Mutex<LoginState>,
}

/// Leaves the tailnet: the node key is dropped and the machine disappears
/// from the admin console, so the unit can be re-provisioned or handed on.
pub async fn logout() -> Result<()> {
    let out = cli()
        .args(["logout"])
        .output()
        .await
        .context("run tailscale")?;
    if !out.status.success() {
        return Err(cli_error("logout", &out.stderr, None));
    }
    Ok(())
}

#[derive(Default)]
struct LoginState {
    auth_url: Option<String>,
    running: bool,
    last_error: Option<String>,
    /// Stops the running `tailscale up` (see [`Login::cancel`]).
    cancel: Option<tokio::sync::oneshot::Sender<()>>,
}

#[derive(Debug, Clone, Default)]
pub struct LoginView {
    pub auth_url: Option<String>,
    pub running: bool,
    pub last_error: Option<String>,
}

impl Login {
    pub async fn view(&self) -> LoginView {
        let s = self.inner.lock().await;
        LoginView {
            auth_url: s.auth_url.clone(),
            running: s.running,
            last_error: s.last_error.clone(),
        }
    }

    /// Forgets a login link from before a logout.
    pub async fn reset(&self) {
        *self.inner.lock().await = LoginState::default();
    }

    /// Stops a login in progress (its link stops working) and waits, up to
    /// five seconds, for its `tailscale up` to exit, so a `start` right after
    /// gets a new process. Used when the unit is renamed while the login
    /// waits: the next login registers the node under the new name.
    pub async fn cancel(&self) {
        let tx = self.inner.lock().await.cancel.take();
        let Some(tx) = tx else { return };
        let _ = tx.send(());
        for _ in 0..50 {
            if !self.inner.lock().await.running {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }

    /// Starts `tailscale up --json` in the background; the login URL it prints
    /// shows up in `view`. The process runs until the login completes: the
    /// unit is back on the hotspot (no Internet) while the user approves the
    /// link elsewhere, and only "Go online" lets tailscaled pick up the
    /// approval, so no timeout here, or the link dies before it can be used.
    pub async fn start(self: &Arc<Self>) -> Result<Option<String>> {
        self.start_with(cli()).await
    }

    /// `start` with the command to run, so tests can name one that is absent.
    async fn start_with(self: &Arc<Self>, mut cmd: Command) -> Result<Option<String>> {
        {
            let mut s = self.inner.lock().await;
            if s.running {
                return Ok(s.auth_url.clone());
            }
            s.running = true;
            s.auth_url = None;
            s.last_error = None;
        }
        let hostname = crate::netmgr::hostname().await.ok();
        let mut child = match cmd
            .args(login_args(hostname.as_deref()))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                // Nothing is running: without this the login stays "running"
                // for good and every later start returns no link.
                let mut s = self.inner.lock().await;
                s.running = false;
                s.last_error = Some(format!("spawn tailscale: {e}"));
                return Err(anyhow::Error::new(e).context("spawn tailscale"));
            }
        };
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let (cancel_tx, mut cancel_rx) = tokio::sync::oneshot::channel::<()>();
        self.inner.lock().await.cancel = Some(cancel_tx);
        let me = Arc::clone(self);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut cancelled = false;
            loop {
                tokio::select! {
                    line = read_line_capped(&mut reader, MAX_LINE) => match line {
                        Ok(Some(line)) => {
                            if let Some(url) = auth_url_from_line(&line) {
                                me.inner.lock().await.auth_url = Some(url);
                            }
                        }
                        _ => break,
                    },
                    r = &mut cancel_rx, if !cancelled => {
                        // Err: the sender was dropped by a reset, not a cancel.
                        if r.is_ok() {
                            cancelled = true;
                            let _ = child.start_kill();
                        }
                    }
                }
            }
            let mut err = String::new();
            let _ = tokio::io::AsyncReadExt::read_to_string(&mut BufReader::new(stderr), &mut err)
                .await;
            let status = child.wait().await;
            let mut s = me.inner.lock().await;
            s.running = false;
            s.auth_url = None;
            s.cancel = None;
            match status {
                _ if cancelled => {}
                Ok(st) if st.success() => {}
                Ok(_) => s.last_error = Some(err.trim().to_string()),
                Err(e) => s.last_error = Some(e.to_string()),
            }
        });
        for _ in 0..40 {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            let s = self.inner.lock().await;
            if s.auth_url.is_some() || !s.running {
                return Ok(s.auth_url.clone());
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(j: &str) -> Status {
        parse_status(j.as_bytes())
    }

    #[test]
    fn running() {
        let st = parse(
            r#"{"Version":"1.104.0","BackendState":"Running","AuthURL":"",
            "TailscaleIPs":["100.101.102.103","fd7a:115c:a1e0::1234"],
            "Self":{"ID":"n1","HostName":"tailvision-01","DNSName":"tailvision-01.tail1234.ts.net.",
            "TailscaleIPs":["100.101.102.103","fd7a:115c:a1e0::1234"],"Online":true},
            "Peer":{}}"#,
        );
        assert!(st.is_running());
        assert_eq!(st.backend_state, "Running");
        assert_eq!(
            st.dns_name.as_deref(),
            Some("tailvision-01.tail1234.ts.net")
        );
        assert_eq!(st.ips, ["100.101.102.103", "fd7a:115c:a1e0::1234"]);
        assert_eq!(st.auth_url, None);
        assert_eq!(st.error, None);
    }

    #[test]
    fn needs_login_with_auth_url() {
        let st = parse(
            r#"{"BackendState":"NeedsLogin","AuthURL":"https://login.tailscale.com/a/0123456789ab",
            "Self":{"DNSName":"","TailscaleIPs":null}}"#,
        );
        assert!(!st.is_running());
        assert_eq!(st.backend_state, "NeedsLogin");
        assert_eq!(
            st.auth_url.as_deref(),
            Some("https://login.tailscale.com/a/0123456789ab")
        );
        assert_eq!(st.dns_name, None);
        assert!(st.ips.is_empty());
    }

    #[test]
    fn stopped_and_no_state() {
        for state in ["Stopped", "NoState", "Starting", "NeedsMachineAuth"] {
            let st = parse(&format!(r#"{{"BackendState":"{state}","Self":{{}}}}"#));
            assert_eq!(st.backend_state, state);
            assert!(!st.is_running());
            assert_eq!(st.error, None);
        }
    }

    #[test]
    fn dns_name_trailing_dot_only_trimmed() {
        let st = parse(r#"{"BackendState":"Running","Self":{"DNSName":"a.b.ts.net."}}"#);
        assert_eq!(st.dns_name.as_deref(), Some("a.b.ts.net"));
        let st = parse(r#"{"BackendState":"Running","Self":{"DNSName":"a.b.ts.net"}}"#);
        assert_eq!(st.dns_name.as_deref(), Some("a.b.ts.net"));
        let st = parse(r#"{"BackendState":"Running","Self":{"DNSName":"."}}"#);
        assert_eq!(st.dns_name, None);
    }

    #[test]
    fn missing_fields() {
        let st = parse("{}");
        assert_eq!(st.backend_state, "unknown");
        assert_eq!(st.dns_name, None);
        assert!(st.ips.is_empty());
        assert_eq!(st.auth_url, None);
        assert_eq!(st.error, None);
    }

    #[test]
    fn odd_types_are_ignored() {
        let st = parse(
            r#"{"BackendState":5,"Self":{"DNSName":7,"TailscaleIPs":["100.1.1.1",3,null]},"AuthURL":[]}"#,
        );
        assert_eq!(st.backend_state, "unknown");
        assert_eq!(st.dns_name, None);
        assert_eq!(st.ips, ["100.1.1.1"]);
        assert_eq!(st.auth_url, None);
    }

    #[test]
    fn malformed_json_is_unavailable() {
        for bad in ["", "not json", "{\"BackendState\":\"Run", "{"] {
            let st = parse(bad);
            assert_eq!(st.backend_state, "unavailable", "{bad:?}");
            assert!(st.error.is_some(), "{bad:?}");
            assert!(!st.is_running());
        }
        assert_eq!(parse_status(&[0xff, 0xfe]).backend_state, "unavailable");
    }

    #[test]
    fn auth_url_from_up_json_lines() {
        assert_eq!(
            auth_url_from_line(
                r#"{"AuthURL":"https://login.tailscale.com/a/abc123def456","BackendState":"NeedsLogin"}"#
            )
            .as_deref(),
            Some("https://login.tailscale.com/a/abc123def456")
        );
        assert_eq!(
            auth_url_from_line(r#"{"BackendState":"Running","AuthURL":""}"#),
            None
        );
        assert_eq!(auth_url_from_line(r#"{"BackendState":"Running"}"#), None);
        assert_eq!(auth_url_from_line(r#"{"AuthURL":42}"#), None);
    }

    #[test]
    fn auth_url_ignores_plain_text_lines() {
        for line in [
            "",
            "To authenticate, visit:",
            "\thttps://login.tailscale.com/a/abc123def456",
            "Success.",
            "{broken",
        ] {
            assert_eq!(auth_url_from_line(line), None, "{line:?}");
        }
    }

    // --- `tailscale status --json` fixtures -------------------------------

    /// A logged-in node with two peers, shaped like tailscale 1.9x output.
    const STATUS_WITH_PEERS: &str = r#"{
        "Version": "1.104.0-t1a2b3c4d5",
        "TUN": true,
        "BackendState": "Running",
        "HaveNodeKey": true,
        "AuthURL": "",
        "TailscaleIPs": ["100.64.0.7", "fd7a:115c:a1e0::7"],
        "Self": {
            "ID": "nSELF", "PublicKey": "nodekey:aa", "HostName": "tailvision-01",
            "DNSName": "tailvision-01.tail1234.ts.net.", "OS": "linux",
            "TailscaleIPs": ["100.64.0.7", "fd7a:115c:a1e0::7"],
            "Online": true, "ExitNode": false, "Capabilities": ["cap/ssh"],
            "CapMap": {"cap/ssh": null}
        },
        "Health": ["Tailscale SSH enabled, but access controls don't allow anyone to access this device."],
        "MagicDNSSuffix": "tail1234.ts.net",
        "CurrentTailnet": {"Name": "example.org", "MagicDNSSuffix": "tail1234.ts.net", "MagicDNSEnabled": true},
        "CertDomains": null,
        "Peer": {
            "nodekey:bb": {"ID": "nPEER1", "HostName": "laptop", "DNSName": "laptop.tail1234.ts.net.",
                "TailscaleIPs": ["100.64.0.9", "fd7a:115c:a1e0::9"], "Online": true,
                "AuthURL": "https://login.tailscale.com/a/peer"},
            "nodekey:cc": {"ID": "nPEER2", "HostName": "phone", "DNSName": "phone.tail1234.ts.net.",
                "TailscaleIPs": ["100.64.0.11"], "Online": false}
        },
        "User": {"1234": {"ID": 1234, "LoginName": "someone@example.org", "Roles": []}},
        "ClientVersion": {"RunningLatest": true},
        "SomeFieldFromTheFuture": {"nested": [1, 2.5, null, {"x": true}]}
    }"#;

    #[test]
    fn peers_and_unknown_fields_do_not_reach_the_status() {
        let st = parse(STATUS_WITH_PEERS);
        assert!(st.is_running());
        assert_eq!(
            st.dns_name.as_deref(),
            Some("tailvision-01.tail1234.ts.net")
        );
        // Only Self: no peer address, name or AuthURL.
        assert_eq!(st.ips, ["100.64.0.7", "fd7a:115c:a1e0::7"]);
        assert_eq!(st.auth_url, None);
        assert_eq!(st.error, None);
    }

    #[test]
    fn no_peers_in_every_spelling() {
        for peer in [
            r#""Peer":{}"#,
            r#""Peer":null"#,
            r#""Peer":[]"#,
            r#""Unrelated":0"#,
        ] {
            let st = parse(&format!(
                r#"{{"BackendState":"Running",{peer},
                "Self":{{"DNSName":"solo.tail1234.ts.net.","TailscaleIPs":["100.64.0.1"]}}}}"#
            ));
            assert!(st.is_running(), "{peer}");
            assert_eq!(
                st.dns_name.as_deref(),
                Some("solo.tail1234.ts.net"),
                "{peer}"
            );
            assert_eq!(st.ips, ["100.64.0.1"], "{peer}");
        }
    }

    #[test]
    fn ipv6_only_node() {
        let st = parse(
            r#"{"BackendState":"Running",
            "Self":{"DNSName":"v6.tail1234.ts.net.","TailscaleIPs":["fd7a:115c:a1e0::53"]}}"#,
        );
        assert!(st.is_running());
        assert_eq!(st.ips, ["fd7a:115c:a1e0::53"]);
        assert!(
            st.ips
                .iter()
                .all(|ip| { ip.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_ipv6()) })
        );
    }

    #[test]
    fn ips_come_from_self_only() {
        // Logged out: the top-level list may linger, Self has none.
        let st = parse(
            r#"{"BackendState":"NeedsLogin","TailscaleIPs":["100.64.0.7"],
            "Self":{"DNSName":"","TailscaleIPs":null}}"#,
        );
        assert!(st.ips.is_empty());
        assert_eq!(st.dns_name, None);
        // Self of the wrong type altogether.
        for own in ["null", "[]", "\"x\"", "7", "true"] {
            let st = parse(&format!(r#"{{"BackendState":"Stopped","Self":{own}}}"#));
            assert_eq!(st.backend_state, "Stopped", "{own}");
            assert!(st.ips.is_empty() && st.dns_name.is_none(), "{own}");
        }
    }

    #[test]
    fn truncated_status_never_panics_and_is_never_running() {
        // A real document cut at every byte: only the whole of it parses.
        let full = STATUS_WITH_PEERS;
        for n in 0..full.len() {
            let Some(cut) = full.get(..n) else { continue };
            let st = parse(cut);
            assert_eq!(st.backend_state, "unavailable", "cut at {n}");
            assert!(st.error.is_some() && !st.is_running(), "cut at {n}");
        }
        assert!(parse(full).is_running());
    }

    #[test]
    fn each_self_field_missing_on_its_own() {
        let st = parse(r#"{"BackendState":"Running","Self":{"TailscaleIPs":["100.64.0.1"]}}"#);
        assert!(st.is_running());
        assert_eq!(st.dns_name, None);
        assert_eq!(st.ips, ["100.64.0.1"]);
        let st = parse(r#"{"BackendState":"Running","Self":{"DNSName":"a.ts.net."}}"#);
        assert_eq!(st.dns_name.as_deref(), Some("a.ts.net"));
        assert!(st.ips.is_empty());
        let st =
            parse(r#"{"BackendState":"Running","Self":{"DNSName":"a.ts.net.","TailscaleIPs":[]}}"#);
        assert!(st.ips.is_empty());
        let st = parse(r#"{"Self":{"DNSName":"a.ts.net.","TailscaleIPs":["100.64.0.1"]}}"#);
        assert_eq!(st.backend_state, "unknown");
        assert!(!st.is_running());
    }

    #[test]
    fn dns_name_dots_and_empty_forms() {
        for (raw, want) in [
            ("a.ts.net.", Some("a.ts.net")),
            ("a.ts.net", Some("a.ts.net")),
            ("a.ts.net..", Some("a.ts.net")),
            ("", None),
            (".", None),
            ("..", None),
        ] {
            let j = serde_json::json!({"BackendState":"Running","Self":{"DNSName":raw}});
            assert_eq!(parse(&j.to_string()).dns_name.as_deref(), want, "{raw:?}");
        }
    }

    #[test]
    fn logged_out_states_report_no_name_or_address() {
        for state in ["NeedsLogin", "Stopped"] {
            let st = parse(&format!(
                r#"{{"BackendState":"{state}","Self":{{"DNSName":"","TailscaleIPs":null}},"Peer":null}}"#
            ));
            assert_eq!(st.backend_state, state);
            assert!(!st.is_running());
            assert_eq!(st.dns_name, None);
            assert!(st.ips.is_empty());
            assert_eq!(st.auth_url, None);
            assert_eq!(st.error, None);
        }
    }

    #[test]
    fn auth_url_with_ipv6_literal_host_keeps_its_brackets() {
        let st = parse(
            r#"{"BackendState":"NeedsLogin","AuthURL":"https://[fd7a:115c:a1e0::1]:8443/a/xyz"}"#,
        );
        assert_eq!(
            st.auth_url.as_deref(),
            Some("https://[fd7a:115c:a1e0::1]:8443/a/xyz")
        );
        // A scheme with no host is refused, bracketed or not.
        assert_eq!(parse(r#"{"AuthURL":"https:///a/xyz"}"#).auth_url, None);
        assert_eq!(parse(r#"{"AuthURL":"https://"}"#).auth_url, None);
    }

    #[test]
    fn only_the_exact_running_state_is_running() {
        for state in ["running", "RUNNING", " Running", "Running ", "", "unknown"] {
            let j = serde_json::json!({ "BackendState": state, "Self": {} });
            let st = parse(&j.to_string());
            assert_eq!(st.backend_state, state);
            assert!(!st.is_running(), "{state:?}");
        }
        assert!(!Status::default().is_running());
        assert!(parse(r#"{"BackendState":"Running"}"#).is_running());
    }

    #[test]
    fn json_that_is_not_an_object_does_not_panic() {
        for j in ["null", "[]", "[1,2]", "\"Running\"", "42", "true"] {
            let st = parse(j);
            assert_eq!(st.backend_state, "unknown", "{j}");
            assert!(!st.is_running());
            assert!(st.ips.is_empty() && st.dns_name.is_none() && st.auth_url.is_none());
            assert_eq!(st.error, None, "{j}");
        }
    }

    #[test]
    fn hostile_json_is_unavailable_not_a_panic() {
        // Deeper than serde_json's recursion limit, trailing data, a BOM, NULs.
        let deep = "[".repeat(100_000);
        let long = format!(r#"{{"BackendState":"{}"#, "A".repeat(1 << 20));
        for bad in [
            deep.as_str(),
            long.as_str(),
            r#"{"BackendState":"Running"} trailing"#,
            "\u{feff}{\"BackendState\":\"Running\"}",
            "\0\0\0\0",
            "   \n\t ",
        ] {
            let st = parse(bad);
            assert_eq!(st.backend_state, "unavailable");
            assert!(st.error.is_some());
            assert!(!st.is_running());
        }
    }

    // --- the CLI's exit status and stderr ---------------------------------

    fn output(code: i32, stdout: &str, stderr: &str) -> std::process::Output {
        use std::os::unix::process::ExitStatusExt;
        std::process::Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: stdout.as_bytes().to_vec(),
            stderr: stderr.as_bytes().to_vec(),
        }
    }

    #[test]
    fn status_of_a_cli_that_cannot_be_run() {
        let st = status_from_output(Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "No such file or directory (os error 2)",
        )));
        assert_eq!(st.backend_state, "unavailable");
        assert!(!st.is_running());
        assert!(st.error.as_deref().unwrap().contains("No such file"));
        assert!(st.ips.is_empty() && st.dns_name.is_none() && st.auth_url.is_none());
    }

    #[test]
    fn status_of_a_failing_cli_ignores_its_stdout() {
        // tailscaled down: exit 1, the reason on stderr. A stdout that looks
        // like a running node must not be believed.
        let st = status_from_output(Ok(output(
            1,
            r#"{"BackendState":"Running","Self":{"TailscaleIPs":["100.64.0.7"]}}"#,
            "failed to connect to local tailscaled; it doesn't appear to be running\n",
        )));
        assert_eq!(st.backend_state, "unavailable");
        assert!(!st.is_running());
        assert!(st.ips.is_empty());
        assert_eq!(
            st.error.as_deref(),
            Some("failed to connect to local tailscaled; it doesn't appear to be running")
        );
    }

    #[test]
    fn status_of_a_successful_cli() {
        let st = status_from_output(Ok(output(0, STATUS_WITH_PEERS, "some warning\n")));
        assert!(st.is_running());
        assert_eq!(st.error, None);
        // Exit 0 with nothing, or with text, on stdout.
        for stdout in ["", "\n", "Logged out.\n"] {
            let st = status_from_output(Ok(output(0, stdout, "")));
            assert_eq!(st.backend_state, "unavailable", "{stdout:?}");
            assert!(st.error.is_some(), "{stdout:?}");
        }
    }

    #[test]
    fn cli_error_names_the_command_and_trims_stderr() {
        let e = cli_error("logout", b"  no nodekey to log out\n\n", None);
        assert_eq!(
            e.to_string(),
            "tailscale logout failed: no nodekey to log out"
        );
        assert_eq!(
            cli_error("set", b"", None).to_string(),
            "tailscale set failed: "
        );
        // Not UTF-8: replaced, not a panic.
        let e = cli_error("set", &[0xff, b'x', 0xfe], None);
        assert_eq!(e.to_string(), "tailscale set failed: \u{fffd}x\u{fffd}");
    }

    // --- auth key ---------------------------------------------------------

    const KEY: &str = "tskey-auth-kFAKEFAKE11CNTRL-0123456789abcdefFAKEFAKEFAKEFAKE";

    #[test]
    fn up_arguments_carry_the_key_as_one_trimmed_value() {
        let typed = format!("  {KEY}\r\n");
        let args = up_key_args(&typed).unwrap();
        assert_eq!(
            args,
            [
                "up",
                "--reset",
                "--ssh",
                "--timeout",
                "90s",
                "--auth-key",
                KEY
            ]
        );
        // A key that looks like an option or like shell syntax stays the value
        // of --auth-key: one argv entry, right after the flag.
        for odd in [
            "--advertise-exit-node",
            "-h",
            "$(reboot)",
            "`id`",
            "a;b|c&d",
            "'\"",
        ] {
            let args = up_key_args(odd).unwrap();
            assert_eq!(args.len(), 7);
            assert_eq!(args[5], "--auth-key");
            assert_eq!(args[6], odd);
        }
    }

    #[test]
    fn up_has_a_timeout_and_the_browser_login_has_none() {
        let args = up_key_args(KEY).unwrap();
        let t = args.iter().position(|a| *a == "--timeout").unwrap();
        assert_eq!(args[t + 1], "90s");
        // See `Login::start`: the link must outlive the hotspot round trip.
        assert_eq!(LOGIN_ARGS, ["up", "--reset", "--ssh", "--json"]);
        assert!(!LOGIN_ARGS.iter().any(|a| a.contains("timeout")));
        assert!(!LOGIN_ARGS.iter().any(|a| a.contains("auth-key")));
    }

    #[test]
    fn login_names_the_node_after_a_valid_hostname_only() {
        assert_eq!(
            login_args(Some("bench-tailvision")),
            [
                "up",
                "--reset",
                "--ssh",
                "--json",
                "--hostname=bench-tailvision"
            ]
        );
        assert_eq!(
            login_args(Some(" unit \n")),
            ["up", "--reset", "--ssh", "--json", "--hostname=unit"]
        );
        for bad in [None, Some(""), Some("-x"), Some("a b"), Some("--ssh=false")] {
            assert_eq!(login_args(bad), LOGIN_ARGS, "{bad:?}");
        }
    }

    #[test]
    fn bad_auth_keys_are_refused_without_echoing_them() {
        for bad in [
            "",
            "   ",
            "\n",
            "file:/etc/shadow",
            "FILE:/etc/shadow",
            "  file:/data/secret-SENTINEL ",
            "tskey-auth SENTINEL",
            "tskey-auth\nSENTINEL",
            "tskey-auth\tSENTINEL",
            "tskey-\0SENTINEL",
            "tskey-\u{1b}[31mSENTINEL",
        ] {
            let e = up_key_args(bad).unwrap_err();
            let shown = format!("{e} / {e:#} / {e:?}");
            assert!(!shown.contains("SENTINEL"), "{bad:?}: {shown}");
            assert!(!shown.contains("shadow"), "{bad:?}: {shown}");
            assert!(shown.contains("auth key"), "{bad:?}: {shown}");
        }
        // Not everything with "file" in it is a path; multi-byte keys do not
        // trip the prefix check.
        assert_eq!(checked_auth_key("filekey-123").unwrap(), "filekey-123");
        assert_eq!(checked_auth_key("fil").unwrap(), "fil");
        assert_eq!(checked_auth_key("ｆｉｌｅ:x").unwrap(), "ｆｉｌｅ:x");
        assert_eq!(
            checked_auth_key("hskey-auth-abc_DEF").unwrap(),
            "hskey-auth-abc_DEF"
        );
    }

    #[test]
    fn auth_key_is_blanked_in_the_error_text() {
        let stderr =
            format!("backend error: invalid key: API key {KEY} not valid\nkey was \"{KEY}\"\n");
        // The caller passes the key as typed, untrimmed.
        let e = cli_error("up", stderr.as_bytes(), Some(&format!(" {KEY}\n")));
        for shown in [e.to_string(), format!("{e:#}"), format!("{e:?}")] {
            assert!(!shown.contains(KEY), "{shown}");
            assert!(!shown.contains("kFAKEFAKE11CNTRL"), "{shown}");
            assert!(shown.contains("tailscale up failed: backend error: invalid key"));
            assert_eq!(shown.matches("[redacted]").count(), 2, "{shown}");
        }
        // An empty secret must not shred the text.
        let e = cli_error("up", b"timeout\n", Some("  "));
        assert_eq!(e.to_string(), "tailscale up failed: timeout");
    }

    // --- hostname ---------------------------------------------------------

    #[test]
    fn hostname_is_one_argument_whatever_it_contains() {
        assert_eq!(
            set_hostname_args("tailvision-01"),
            ["set", "--hostname", "tailvision-01"]
        );
        for odd in [
            "--accept-routes",
            "-h",
            "a b",
            "x; reboot",
            "$(id)",
            "`id`",
            "a\nb",
            "",
        ] {
            let args = set_hostname_args(odd);
            assert_eq!(args.len(), 3);
            assert_eq!(args[1], "--hostname");
            assert_eq!(args[2], odd);
        }
    }

    // --- `tailscale whois --json` -----------------------------------------

    #[test]
    fn whois_needs_a_node_object() {
        assert!(whois_is_peer(
            br#"{"Node":{"ID":1,"Name":"laptop.tail1234.ts.net.","Addresses":["100.64.0.9/32"]},
            "UserProfile":{"LoginName":"someone@example.org"},"CapMap":{}}"#
        ));
        assert!(whois_is_peer(br#"{"Node":{}}"#));
        for no in [
            &br#"{"Node":null}"#[..],
            br#"{"Node":false}"#,
            br#"{"Node":"laptop"}"#,
            br#"{"Node":[]}"#,
            br#"{"node":{"ID":1}}"#,
            br#"{"UserProfile":{"LoginName":"someone@example.org"}}"#,
            br#"[{"Node":{}}]"#,
            b"{}",
            b"null",
            b"",
            b"peer not found",
            br#"{"Node":{"ID":1}"#,
            &[0xff, 0xfe],
        ] {
            assert!(!whois_is_peer(no), "{:?}", String::from_utf8_lossy(no));
        }
    }

    // --- browser login ----------------------------------------------------

    #[test]
    fn auth_url_from_up_json_tolerates_surroundings() {
        let url = "https://login.tailscale.com/a/1a2b3c4d5e6f";
        for line in [
            format!(r#"{{"AuthURL":"{url}"}}"#),
            format!("  {{\"AuthURL\":\"{url}\"}}\r"),
            format!(r#"{{"QR":"data:image/png;base64,AAAA","AuthURL":"{url}","Future":[1,{{}}]}}"#),
        ] {
            assert_eq!(auth_url_from_line(&line).as_deref(), Some(url), "{line}");
        }
        for line in [
            r#"{"AuthURL":null}"#.to_string(),
            r#"{"authurl":"https://login.tailscale.com/a/x"}"#.to_string(),
            r#"{"Nested":{"AuthURL":"https://login.tailscale.com/a/x"}}"#.to_string(),
            r#"["https://login.tailscale.com/a/x"]"#.to_string(),
            format!(r#"{{"AuthURL":"{url}"}} {{"AuthURL":"{url}"}}"#),
            format!(r#"{{"AuthURL":"{url}""#),
        ] {
            assert_eq!(auth_url_from_line(&line), None, "{line}");
        }
    }

    #[tokio::test]
    async fn login_that_cannot_spawn_is_not_left_running() {
        let l = Arc::new(Login::default());
        let absent = "/nonexistent/tailvision-test/no-such-tailscale";
        for _ in 0..2 {
            // The second round is the point: a login stuck in `running` would
            // answer Ok(None) here and never try again.
            let e = l.start_with(Command::new(absent)).await.unwrap_err();
            assert!(format!("{e:#}").starts_with("spawn tailscale"), "{e:#}");
            let v = l.view().await;
            assert!(!v.running);
            assert_eq!(v.auth_url, None);
            assert!(v.last_error.unwrap().starts_with("spawn tailscale: "));
        }
        l.reset().await;
        assert!(l.view().await.last_error.is_none());
    }

    #[tokio::test]
    async fn login_view_starts_idle_and_resets() {
        let l = Login::default();
        let v = l.view().await;
        assert!(!v.running && v.auth_url.is_none() && v.last_error.is_none());
        {
            let mut s = l.inner.lock().await;
            s.running = true;
            s.auth_url = Some("https://login.tailscale.com/a/x".into());
            s.last_error = Some("boom".into());
        }
        let v = l.view().await;
        assert!(v.running);
        assert_eq!(
            v.auth_url.as_deref(),
            Some("https://login.tailscale.com/a/x")
        );
        l.reset().await;
        let v = l.view().await;
        assert!(!v.running && v.auth_url.is_none() && v.last_error.is_none());
    }

    #[test]
    fn auth_url_https_filter() {
        let ok = "https://login.tailscale.com/a/0123456789ab";
        // Case-insensitive scheme: accepted.
        let upper = "HTTPS://login.tailscale.com/a/x";
        let bad = [
            "http://login.tailscale.com/a/x",
            "javascript:alert(1)",
            "https://",
            "https:///a/x",
            "https://login.tailscale.com/a b",
            "https://login.tailscale.com/a\nb",
            "",
        ];
        for (u, want) in [(ok, true), (upper, true)] {
            let st = parse(&format!(
                r#"{{"BackendState":"NeedsLogin","AuthURL":"{u}"}}"#
            ));
            assert_eq!(st.auth_url.as_deref(), want.then_some(u), "status {u}");
            let line = serde_json::json!({ "AuthURL": u }).to_string();
            assert_eq!(auth_url_from_line(&line).as_deref(), Some(u), "up {u}");
        }
        for u in bad {
            let j = serde_json::json!({ "BackendState": "NeedsLogin", "AuthURL": u });
            assert_eq!(parse(&j.to_string()).auth_url, None, "status {u:?}");
            let line = serde_json::json!({ "AuthURL": u }).to_string();
            assert_eq!(auth_url_from_line(&line), None, "up {u:?}");
        }
    }

    async fn all_lines(input: &[u8], cap: usize) -> Vec<String> {
        let mut r = tokio::io::BufReader::with_capacity(4096, input);
        let mut out = Vec::new();
        while let Some(l) = read_line_capped(&mut r, cap).await.unwrap() {
            out.push(l);
        }
        out
    }

    #[tokio::test]
    async fn capped_reader_normal_lines() {
        assert_eq!(
            all_lines(b"a\nbb\n\nc\n", 64).await,
            ["a\n", "bb\n", "\n", "c\n"]
        );
    }

    #[tokio::test]
    async fn capped_reader_eof_without_newline() {
        assert_eq!(all_lines(b"a\nlast", 64).await, ["a\n", "last"]);
        assert!(all_lines(b"", 64).await.is_empty());
    }

    #[tokio::test]
    async fn capped_reader_long_line_then_url() {
        let mut input = vec![b'x'; 1024 * 1024];
        input.push(b'\n');
        input.extend_from_slice(br#"{"AuthURL":"https://login.example/a/1"}"#);
        input.push(b'\n');
        let lines = all_lines(&input, MAX_LINE).await;
        assert_eq!(lines.len(), 2);
        assert!(lines[0].len() <= MAX_LINE);
        assert_eq!(auth_url_from_line(&lines[0]), None);
        assert_eq!(
            auth_url_from_line(&lines[1]).as_deref(),
            Some("https://login.example/a/1")
        );
    }

    #[tokio::test]
    async fn a_long_up_line_up_to_the_cap_keeps_its_url() {
        // `up --json` may put a large field (a QR code) before the link: a
        // line of tens of KiB is still read whole.
        let line = format!(
            "{{\"QR\":\"{}\",\"AuthURL\":\"https://login.example/a/2\"}}\n",
            "Q".repeat(60_000)
        );
        assert!(line.len() <= MAX_LINE);
        let lines = all_lines(line.as_bytes(), MAX_LINE).await;
        assert_eq!(lines, std::slice::from_ref(&line));
        assert_eq!(
            auth_url_from_line(&lines[0]).as_deref(),
            Some("https://login.example/a/2")
        );
    }

    #[tokio::test]
    async fn capped_reader_invalid_utf8() {
        let lines = all_lines(b"\xff\xfe bad\nok\n", 64).await;
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains('\u{fffd}'));
        assert_eq!(lines[1], "ok\n");
    }

    // --- the CLI itself, through a stub ------------------------------------
    //
    // `cli()` runs the stub of the current thread. `#[tokio::test]` polls on
    // its own test thread (current-thread runtime), and every `cli()` call
    // happens in that poll, so tests running in parallel never see each
    // other's stub and `PATH` is never touched. `is_peer`'s cache is
    // process-global: each test asks about its own addresses, taken from the
    // documentation ranges (RFC 5737) and used nowhere else in the crate.

    thread_local! {
        static STUB: std::cell::RefCell<Option<std::path::PathBuf>> =
            const { std::cell::RefCell::new(None) };
    }

    pub(super) fn stub_program() -> std::ffi::OsString {
        STUB.with(|s| s.borrow().clone())
            .map(Into::into)
            .unwrap_or_else(|| "/nonexistent/tailvision-test/tailscale".into())
    }

    /// An executable `tailscale` shell script that records each call (one
    /// line in `calls`) and the argv of the last one (one line per argument
    /// in `args`), then runs `body`. It is this thread's CLI until dropped.
    struct Stub {
        dir: std::path::PathBuf,
    }

    impl Stub {
        fn new(body: &str) -> Stub {
            use std::os::unix::fs::PermissionsExt;
            use std::sync::atomic::{AtomicUsize, Ordering};
            static N: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "tailvision-ts-stub-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("tailscale");
            let d = dir.display().to_string();
            assert!(!d.contains('\''), "{d}");
            std::fs::write(
                &path,
                format!(
                    "#!/bin/sh\n[ \"$1\" = __probe ] && exit 0\nd='{d}'\n\
                     echo x >> \"$d/calls\"\n: > \"$d/args\"\n\
                     for a in \"$@\"; do printf '%s\\n' \"$a\" >> \"$d/args\"; done\n{body}\n"
                ),
            )
            .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            // Another test thread may fork while the script is still open for
            // writing here, and its child keeps the descriptor until it execs:
            // executing the script meanwhile fails with ETXTBSY. Wait it out
            // once, so the code under test never sees it.
            for _ in 0..200 {
                match std::process::Command::new(&path).arg("__probe").status() {
                    Ok(_) => break,
                    Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => {
                        std::thread::sleep(std::time::Duration::from_millis(10))
                    }
                    Err(e) => panic!("probe stub: {e}"),
                }
            }
            STUB.with(|s| *s.borrow_mut() = Some(path));
            Stub { dir }
        }

        /// The argv of the last call, without the program name.
        fn args(&self) -> Vec<String> {
            std::fs::read_to_string(self.dir.join("args"))
                .unwrap_or_default()
                .lines()
                .map(String::from)
                .collect()
        }

        fn calls(&self) -> usize {
            std::fs::read_to_string(self.dir.join("calls"))
                .unwrap_or_default()
                .lines()
                .count()
        }
    }

    impl Drop for Stub {
        fn drop(&mut self) {
            STUB.with(|s| *s.borrow_mut() = None);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn ip(s: &str) -> std::net::IpAddr {
        s.parse().unwrap()
    }

    #[tokio::test]
    async fn no_stub_means_no_cli() {
        // Without a stub no test reaches a real `tailscale`.
        let st = status().await;
        assert_eq!(st.backend_state, "unavailable");
        assert!(
            st.error.as_deref().unwrap().contains("No such file"),
            "{st:?}"
        );
        let e = up_with_key(KEY).await.unwrap_err();
        assert!(format!("{e:#}").starts_with("run tailscale"), "{e:#}");
    }

    #[tokio::test]
    async fn status_reports_spawn_failure() {
        let st = status().await;
        assert_eq!(st.backend_state, "unavailable");
        assert!(!st.is_running());
        assert!(st.error.is_some());
        assert!(st.ips.is_empty() && st.dns_name.is_none() && st.auth_url.is_none());
    }

    #[tokio::test]
    async fn status_reports_failing_cli_stderr() {
        let stub = Stub::new(
            "echo '{\"BackendState\":\"Running\"}'; echo 'daemon not running' >&2; exit 1",
        );
        let st = status().await;
        assert_eq!(st.backend_state, "unavailable");
        assert!(!st.is_running());
        assert_eq!(st.error.as_deref(), Some("daemon not running"));
        assert_eq!(stub.args(), ["status", "--json"]);
    }

    #[tokio::test]
    async fn status_parses_running_json() {
        let stub = Stub::new(
            r#"echo '{"BackendState":"Running","Self":{"DNSName":"node.example.net.","TailscaleIPs":["203.0.113.7"]}}'"#,
        );
        let st = status().await;
        assert!(st.is_running(), "{st:?}");
        assert_eq!(st.dns_name.as_deref(), Some("node.example.net"));
        assert_eq!(st.ips, ["203.0.113.7"]);
        assert_eq!(st.error, None);
        assert_eq!(stub.args(), ["status", "--json"]);
        assert_eq!(stub.calls(), 1);
    }

    #[tokio::test]
    async fn is_peer_reads_whois_exit_and_node() {
        for (n, (body, want)) in [
            (r#"echo '{"Node":{"ID":1}}'"#, true),
            (r#"echo '{}'"#, false),
            (r#"echo '{"Node":null}'"#, false),
            // A failing whois is never believed, whatever it prints.
            (r#"echo '{"Node":{"ID":1}}'; exit 1"#, false),
            (r#"echo 'peer not found' >&2; exit 1"#, false),
        ]
        .into_iter()
        .enumerate()
        {
            let stub = Stub::new(body);
            let addr = format!("192.0.2.{}", n + 1);
            assert_eq!(is_peer(ip(&addr)).await, want, "{body}");
            assert_eq!(stub.args(), ["whois", "--json", addr.as_str()], "{body}");
        }
        // No CLI at all: not a peer.
        assert!(!is_peer(ip("192.0.2.99")).await);
    }

    #[tokio::test]
    async fn is_peer_caches_for_a_minute() {
        let stub = Stub::new(r#"echo '{"Node":{}}'"#);
        assert!(is_peer(ip("198.51.100.1")).await);
        assert!(is_peer(ip("198.51.100.1")).await);
        assert_eq!(stub.calls(), 1, "the second answer comes from the cache");
        assert!(is_peer(ip("198.51.100.2")).await);
        assert_eq!(stub.calls(), 2, "another address asks again");
        // A negative answer is cached too, even once the CLI would say yes.
        drop(stub);
        let stub = Stub::new(r#"echo '{}'"#);
        assert!(!is_peer(ip("198.51.100.3")).await);
        drop(stub);
        let stub = Stub::new(r#"echo '{"Node":{}}'"#);
        assert!(!is_peer(ip("198.51.100.3")).await);
        assert!(is_peer(ip("198.51.100.1")).await);
        assert_eq!(stub.calls(), 0);
    }

    #[tokio::test]
    async fn up_with_key_maps_exit_status() {
        let stub = Stub::new("exit 0");
        up_with_key(&format!(" {KEY}\n")).await.unwrap();
        assert_eq!(stub.args(), up_key_args(KEY).unwrap());
        assert_eq!(stub.calls(), 1);
        drop(stub);
        // The CLI echoes the key back in its complaint: it is blanked.
        let stub = Stub::new("echo \"denied $7\" >&2; exit 1");
        let e = up_with_key(KEY).await.unwrap_err();
        assert_eq!(e.to_string(), "tailscale up failed: denied [redacted]");
        assert_eq!(stub.calls(), 1);
        drop(stub);
        // A refused key never reaches the CLI.
        let stub = Stub::new("exit 0");
        assert!(up_with_key("file:/etc/shadow").await.is_err());
        assert_eq!(stub.calls(), 0);
    }

    #[tokio::test]
    async fn set_hostname_maps_exit_status() {
        let stub = Stub::new("exit 0");
        set_hostname("unit-under-test").await.unwrap();
        assert_eq!(stub.args(), ["set", "--hostname", "unit-under-test"]);
        drop(stub);
        let stub = Stub::new("echo nope >&2; exit 1");
        let e = set_hostname("unit-under-test").await.unwrap_err();
        assert_eq!(e.to_string(), "tailscale set failed: nope");
        assert_eq!(stub.calls(), 1);
    }

    #[tokio::test]
    async fn logout_maps_exit_status() {
        let stub = Stub::new("exit 0");
        logout().await.unwrap();
        assert_eq!(stub.args(), ["logout"]);
        drop(stub);
        let stub = Stub::new("echo nope >&2; exit 1");
        let e = logout().await.unwrap_err();
        assert_eq!(e.to_string(), "tailscale logout failed: nope");
        assert_eq!(stub.calls(), 1);
    }

    const LOGIN_URL: &str = "https://login.tailscale.com/a/abc123";

    #[tokio::test]
    async fn login_start_returns_the_auth_url() {
        // `up` prints the link well after start's first 250 ms look, then
        // keeps running until the user approves it.
        let stub = Stub::new(&format!(
            "echo '{{\"BackendState\":\"NeedsLogin\"}}'; sleep 1.5; \
             echo '{{\"AuthURL\":\"{LOGIN_URL}\"}}'; sleep 6"
        ));
        let l = Arc::new(Login::default());
        let t = std::time::Instant::now();
        let url = l.start().await.unwrap();
        assert_eq!(url.as_deref(), Some(LOGIN_URL));
        // About 1.75 s; start gives up after 10 s.
        assert!(
            t.elapsed() < std::time::Duration::from_secs(8),
            "{:?}",
            t.elapsed()
        );
        // The login names the node after this machine's host name.
        let host = crate::netmgr::hostname().await.ok();
        assert_eq!(stub.args(), login_args(host.as_deref()));
        let v = l.view().await;
        assert!(v.running);
        assert_eq!(v.auth_url.as_deref(), Some(LOGIN_URL));
        assert_eq!(v.last_error, None);
        // While `up` runs, start hands out the same link and spawns nothing.
        assert_eq!(l.start().await.unwrap().as_deref(), Some(LOGIN_URL));
        assert_eq!(stub.calls(), 1);
    }

    /// Waits (up to 10 s) for the login's `up` to have exited.
    async fn login_done(l: &Login) -> LoginView {
        for _ in 0..200 {
            let v = l.view().await;
            if !v.running {
                return v;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("tailscale up still running");
    }

    #[tokio::test]
    async fn login_start_exit_sets_last_error() {
        let _stub = Stub::new("echo boom >&2; exit 1");
        let l = Arc::new(Login::default());
        assert_eq!(l.start().await.unwrap(), None);
        let v = login_done(&l).await;
        assert_eq!(v.last_error.as_deref(), Some("boom"));
        assert_eq!(v.auth_url, None);
    }

    #[tokio::test]
    async fn login_start_clean_exit_has_no_error() {
        // Already logged in: `up` prints a link-less status and exits 0.
        let _stub = Stub::new("echo '{\"BackendState\":\"Running\"}'; echo warn >&2; exit 0");
        let l = Arc::new(Login::default());
        assert_eq!(l.start().await.unwrap(), None);
        let v = login_done(&l).await;
        assert_eq!(v.last_error, None);
        assert_eq!(v.auth_url, None);
    }

    #[tokio::test]
    async fn login_cancel_waits_for_up_to_exit() {
        // Nothing running: cancel is a no-op and leaves the login idle.
        let idle = Login::default();
        idle.cancel().await;
        assert!(!idle.view().await.running);
        // `up` prints its link and then waits for approval; `exec` makes the
        // killed process the one holding stdout, so the kill ends the read.
        let stub = Stub::new(&format!(
            "echo '{{\"AuthURL\":\"{LOGIN_URL}\"}}'; exec sleep 60"
        ));
        let l = Arc::new(Login::default());
        assert_eq!(l.start().await.unwrap().as_deref(), Some(LOGIN_URL));
        assert!(l.view().await.running);
        // cancel returns only once `up` has been killed and reaped: no
        // sleep here, the state must already be idle.
        l.cancel().await;
        let v = l.view().await;
        assert!(!v.running);
        assert_eq!(v.auth_url, None);
        // A cancelled login is not a failure.
        assert_eq!(v.last_error, None);
        // So a start right after spawns a new `up` instead of handing out
        // the dead link.
        assert_eq!(l.start().await.unwrap().as_deref(), Some(LOGIN_URL));
        assert_eq!(stub.calls(), 2);
        l.cancel().await;
        assert!(!l.view().await.running);
    }

    #[tokio::test]
    async fn login_start_cancelled_up_leaves_no_error() {
        // A cancelled `up` dies of SIGKILL with something on stderr: that is
        // the cancel working, not a failed login (start_with's `cancelled`
        // match guard). `exec` makes the kill reach the process that holds
        // the pipes, so the reader sees EOF as soon as it dies.
        let _stub = Stub::new(&format!(
            "echo '{{\"AuthURL\":\"{LOGIN_URL}\"}}'; echo pending >&2; exec sleep 30"
        ));
        let l = Arc::new(Login::default());
        assert_eq!(l.start().await.unwrap().as_deref(), Some(LOGIN_URL));
        l.cancel().await;
        let v = l.view().await;
        assert!(!v.running, "cancel returned before `up` exited");
        assert_eq!(v.last_error, None);
        assert_eq!(v.auth_url, None);
    }
}
