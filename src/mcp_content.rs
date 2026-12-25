//! rmcp content helpers for the `record` tool reply: a few small JPEG stills
//! under a byte budget, a link to the MP4, and an absolute URL built from a
//! (possibly hostile) Host header or a configured base.

use base64::Engine as _;
use rmcp::model::{ContentBlock, Resource};

/// Default total size of the raw JPEG bytes put into one reply.
pub const DEFAULT_STILL_BUDGET: usize = 600 * 1024;

/// Turn `stills` (label, JPEG bytes) into image content blocks, in order,
/// each preceded by nothing but its own block; stills are kept while the sum
/// of their raw sizes stays within `budget`. A still that does not fit is
/// skipped (later, smaller ones may still fit). Returns the blocks plus a
/// text line naming how many were left out (None when all fit).
pub fn stills_content(
    stills: &[(String, Vec<u8>)],
    budget: usize,
) -> (Vec<ContentBlock>, Option<String>) {
    let mut out = Vec::new();
    let mut used = 0usize;
    let mut left_out = 0usize;
    for (label, jpeg) in stills {
        let fits = !jpeg.is_empty() && used.checked_add(jpeg.len()).is_some_and(|t| t <= budget);
        if !fits {
            left_out += 1;
            continue;
        }
        used += jpeg.len();
        out.push(ContentBlock::text(label.clone()));
        let b64 = base64::engine::general_purpose::STANDARD.encode(jpeg);
        out.push(ContentBlock::image(b64, "image/jpeg"));
    }
    let note = (left_out > 0).then(|| {
        format!(
            "{left_out} of {} still(s) left out to keep the reply under {} KB",
            stills.len(),
            budget / 1024
        )
    });
    (out, note)
}

/// Content for the MP4 download: a `resource_link` block (uri, name, mime
/// video/mp4, size) followed by a plain text line with the URL, for clients
/// that ignore resource links.
pub fn recording_link(url: &str, name: &str, size: Option<u64>) -> Vec<ContentBlock> {
    let mut r = Resource::new(url, name).with_mime_type("video/mp4");
    if let Some(s) = size {
        r = r.with_size(s);
    }
    vec![
        ContentBlock::resource_link(r),
        ContentBlock::text(format!("MP4: {url}")),
    ]
}

/// True for a plain `host`, `host:port`, `a.b.c.d[:port]` or `[v6][:port]`
/// value: no spaces, slashes, control characters, `@`, `?`, `#`, backslash.
pub fn host_is_safe(host: &str) -> bool {
    if host.is_empty() || host.len() > 255 {
        return false;
    }
    let (name, port) = if let Some(rest) = host.strip_prefix('[') {
        let Some((v6, tail)) = rest.split_once(']') else {
            return false;
        };
        if v6.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        match tail {
            "" => return true,
            t => match t.strip_prefix(':') {
                Some(p) => (None, Some(p)),
                None => return false,
            },
        }
    } else {
        match host.split_once(':') {
            Some((n, p)) => (Some(n), Some(p)),
            None => (Some(host), None),
        }
    };
    if let Some(n) = name
        && (n.is_empty()
            || !n
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_'))
    {
        return false;
    }
    match port {
        None => true,
        Some(p) => p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n != 0),
    }
}

/// Absolute base URL (`http://host[:port]`, no trailing slash). A configured
/// base (`http://...` or `https://...`, validated the same way) wins; else
/// the request's Host header with `http`. Returns None when neither is usable.
pub fn base_url(configured: Option<&str>, host_header: Option<&str>) -> Option<String> {
    if let Some(c) = configured {
        let c = c.trim().trim_end_matches('/');
        for scheme in ["http://", "https://"] {
            if let Some(h) = c.strip_prefix(scheme)
                && host_is_safe(h)
            {
                return Some(c.to_string());
            }
        }
    }
    let h = host_header?;
    host_is_safe(h).then(|| format!("http://{h}"))
}

/// `base_url` + `path` (which must start with `/` and be free of control
/// characters or spaces).
pub fn absolute_url(
    configured: Option<&str>,
    host_header: Option<&str>,
    path: &str,
) -> Option<String> {
    if !path.starts_with('/') || path.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    Some(format!("{}{path}", base_url(configured, host_header)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(label: &str, n: usize) -> (String, Vec<u8>) {
        (label.to_string(), vec![0xff; n])
    }

    #[test]
    fn all_fit() {
        let (c, note) = stills_content(&[s("a", 100), s("b", 100)], 1000);
        assert_eq!(c.len(), 4);
        assert!(note.is_none());
    }

    #[test]
    fn budget_trims_and_reports() {
        let (c, note) = stills_content(&[s("a", 400), s("b", 400), s("c", 100)], 600);
        // a fits, b does not, small c still fits
        assert_eq!(c.len(), 4);
        assert!(note.unwrap().starts_with("1 of 3"));
        let (c, note) = stills_content(&[s("a", 700), s("b", 700)], 600);
        assert!(c.is_empty());
        assert!(note.unwrap().starts_with("2 of 2"));
    }

    #[test]
    fn link_has_mime_size_and_url_text() {
        let v = recording_link("http://h:80/r.mp4", "r.mp4", Some(42));
        let j = serde_json::to_value(&v).unwrap();
        assert_eq!(j[0]["type"], "resource_link");
        assert_eq!(j[0]["mimeType"], "video/mp4");
        assert_eq!(j[0]["size"], 42);
        assert_eq!(j[1]["text"], "MP4: http://h:80/r.mp4");
    }

    #[test]
    fn hosts() {
        for ok in [
            "tv.local",
            "192.168.1.5:8080",
            "[fd7a::1]:80",
            "[::1]",
            "a-b_c",
        ] {
            assert!(host_is_safe(ok), "{ok}");
        }
        for bad in [
            "",
            "a b",
            "a/b",
            "a\r\nX: y",
            "a\n",
            "evil.com/x",
            "a@b",
            "h:",
            "h:99999x",
            "a?b",
            "a#b",
            "a\\b",
            "[::1",
            "[]",
            ":80",
            "h:1:2",
            "[::1]/x",
            "[::1]@evil.com",
            "[::1]\r\nX: y",
            "[::1] x",
            "[::1]:80x",
        ] {
            assert!(!host_is_safe(bad), "{bad:?}");
        }
    }

    #[test]
    fn base_and_absolute() {
        assert_eq!(base_url(None, Some("tv:8080")).unwrap(), "http://tv:8080");
        assert_eq!(
            base_url(Some("https://x.ts.net/"), Some("tv")).unwrap(),
            "https://x.ts.net"
        );
        // bad configured base falls back to Host; bad both -> None
        assert_eq!(base_url(Some("ftp://x"), Some("tv")).unwrap(), "http://tv");
        assert!(base_url(None, Some("a b")).is_none());
        assert!(base_url(Some("http://a/b"), Some("x\r\ny")).is_none());
        assert!(base_url(None, None).is_none());
        assert_eq!(
            absolute_url(None, Some("tv"), "/recordings/a.mp4").unwrap(),
            "http://tv/recordings/a.mp4"
        );
        assert!(absolute_url(None, Some("tv"), "/a b").is_none());
        assert!(absolute_url(None, Some("tv"), "x").is_none());
    }

    #[test]
    fn host_length_limit_is_255() {
        assert!(host_is_safe(&"a".repeat(255)));
        assert!(!host_is_safe(&"a".repeat(256)));
        assert!(host_is_safe(&"a".repeat(254)));
    }

    #[test]
    fn default_still_budget_is_600_kib() {
        assert_eq!(DEFAULT_STILL_BUDGET, 614_400);
    }
}
