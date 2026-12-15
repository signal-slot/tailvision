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

pub async fn status() -> Status {
    let out = match Command::new("tailscale")
        .args(["status", "--json"])
        .output()
        .await
    {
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
    let ok = match Command::new("tailscale")
        .args(["whois", "--json", &ip.to_string()])
        .output()
        .await
    {
        Ok(o) if o.status.success() => serde_json::from_slice::<serde_json::Value>(&o.stdout)
            .map(|v| v.get("Node").is_some())
            .unwrap_or(false),
        _ => false,
    };
    cache.lock().unwrap().insert(ip, (Instant::now(), ok));
    ok
}

/// Joins the tailnet non-interactively with an auth key.
pub async fn up_with_key(key: &str) -> Result<()> {
    let out = Command::new("tailscale")
        .args([
            "up",
            "--reset",
            "--ssh",
            "--timeout",
            "90s",
            "--auth-key",
            key.trim(),
        ])
        .output()
        .await
        .context("run tailscale")?;
    if !out.status.success() {
        return Err(anyhow!(
            "tailscale up failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// Renames the node; only meaningful once logged in.
pub async fn set_hostname(name: &str) -> Result<()> {
    let out = Command::new("tailscale")
        .args(["set", "--hostname", name])
        .output()
        .await
        .context("run tailscale")?;
    if !out.status.success() {
        return Err(anyhow!(
            "tailscale set failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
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
    let out = Command::new("tailscale")
        .args(["logout"])
        .output()
        .await
        .context("run tailscale")?;
    if !out.status.success() {
        return Err(anyhow!(
            "tailscale logout failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

#[derive(Default)]
struct LoginState {
    auth_url: Option<String>,
    running: bool,
    last_error: Option<String>,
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

    /// Starts `tailscale up --json` in the background; the login URL it prints
    /// shows up in `view`. The process runs until the login completes: the
    /// unit is back on the hotspot (no Internet) while the user approves the
    /// link elsewhere, and only "Go online" lets tailscaled pick up the
    /// approval, so no timeout here, or the link dies before it can be used.
    pub async fn start(self: &Arc<Self>) -> Result<Option<String>> {
        {
            let mut s = self.inner.lock().await;
            if s.running {
                return Ok(s.auth_url.clone());
            }
            s.running = true;
            s.auth_url = None;
            s.last_error = None;
        }
        let mut child = Command::new("tailscale")
            .args(["up", "--reset", "--ssh", "--json"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .context("spawn tailscale")?;
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let me = Arc::clone(self);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            while let Ok(Some(line)) = read_line_capped(&mut reader, MAX_LINE).await {
                if let Some(url) = auth_url_from_line(&line) {
                    me.inner.lock().await.auth_url = Some(url);
                }
            }
            let mut err = String::new();
            let _ = tokio::io::AsyncReadExt::read_to_string(&mut BufReader::new(stderr), &mut err)
                .await;
            let status = child.wait().await;
            let mut s = me.inner.lock().await;
            s.running = false;
            s.auth_url = None;
            match status {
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
    async fn capped_reader_invalid_utf8() {
        let lines = all_lines(b"\xff\xfe bad\nok\n", 64).await;
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains('\u{fffd}'));
        assert_eq!(lines[1], "ok\n");
    }
}
