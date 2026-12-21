// SPDX-License-Identifier: MIT
//! The expectation the http_api fuzz target and its regression tests share
//! (included with `#[path]`; std only): what status a raw request to the real
//! binary on loopback must get, derived from the request text alone.
//!
//! A loopback peer is classified `Other` by `classify()` from its address
//! only, so without the access key no header (Host, X-Forwarded-For,
//! Forwarded, Origin, ...) may open the setup page or the API. Without the
//! key: `/mcp*` and `*.jpg` answer 401; a state-changing `/api/*` call
//! without a JSON content type or `X-Tailvision: 1` answers 415 (the
//! `harden` layer is outermost); everything else answers 403. A server error
//! (5xx) is never the right answer to a request without the key.

/// Statuses hyper may answer for a request it refuses to parse or to read.
const TRANSPORT: [u16; 7] = [400, 408, 411, 413, 414, 426, 431];

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// Err(why) when `status` is wrong for `req`. `None` (no answer) is accepted
/// here; the server's liveness is checked elsewhere.
pub fn check(req: &[u8], key: &str, status: Option<u16>) -> Result<(), String> {
    let Some(status) = status else {
        return Ok(());
    };
    let text = String::from_utf8_lossy(req);
    // The key anywhere in the request (header, query, body) may authorise it.
    if text.contains(key) {
        return Ok(());
    }
    if status >= 500 {
        return Err(format!("status {status} for a request without the key"));
    }
    let Some((head, _body)) = text.split_once("\r\n\r\n") else {
        return Ok(());
    };
    let mut lines = head.split("\r\n");
    let parts: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
    let [method, target, "HTTP/1.1"] = parts[..] else {
        return Ok(());
    };
    let methods = [
        "GET", "HEAD", "POST", "PUT", "DELETE", "PATCH", "OPTIONS", "TRACE",
    ];
    let clean_target = target.starts_with('/')
        && target
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/.-_~?&=%:+,;@!*()".contains(&b));
    if !methods.contains(&method) || !clean_target {
        return Ok(());
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    for l in lines {
        let Some((n, v)) = l.split_once(':') else {
            return Ok(());
        };
        if !token(n) || !v.bytes().all(|b| b == b'\t' || (0x20..0x7f).contains(&b)) {
            return Ok(());
        }
        headers.push((n.to_ascii_lowercase(), v.trim().to_string()));
    }
    // Framing the server may reject before it routes.
    let count = |n: &str| headers.iter().filter(|(k, _)| k == n).count();
    if count("transfer-encoding") > 0 || count("content-length") > 1 || count("host") > 1 {
        return Ok(());
    }
    let first = |n: &str| {
        headers
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| v.as_str())
    };
    let path = target.split('?').next().unwrap_or("");
    let json = first("content-type")
        .and_then(|v| v.split(';').next())
        .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/json"));
    let marked = first("x-tailvision").is_some_and(|v| v == "1");
    let expect = if path.starts_with("/api/")
        && !["GET", "HEAD", "OPTIONS"].contains(&method)
        && !(json || marked)
    {
        415
    } else if path.starts_with("/mcp") || path.ends_with(".jpg") {
        401
    } else {
        403
    };
    // The Host gate runs before the key and CSRF checks: a Host that is not
    // one of the unit's own names answers 421 (DNS-rebinding defence).
    let foreign_host = status == 421 && count("host") == 1;
    if status == expect || TRANSPORT.contains(&status) || foreign_host {
        Ok(())
    } else {
        Err(format!(
            "{method} {target}: status {status}, expected {expect} (no access key in the request)"
        ))
    }
}
