//! Response headers for `GET /record.mp4`.
//!
//! Pure: builds a `HeaderMap` from measured recording facts. Every value is
//! sanitised so no CR/LF (or other control byte) can reach a header.

use axum::http::{HeaderMap, HeaderName, HeaderValue, header};

/// Facts about a finished recording.
#[derive(Debug, Clone)]
pub struct RecordInfo {
    pub width: u32,
    pub height: u32,
    pub frames: u64,
    pub dropped: u64,
    /// Measured frame rate (frames / duration), not the requested one.
    pub fps: f64,
    pub duration_s: f64,
    pub glitch_events: u32,
    /// File size in bytes.
    pub size: u64,
    /// URL of the JSON glitch report (may be hostile; sanitised).
    pub report_url: String,
    /// Recording id (may be hostile; sanitised).
    pub id: String,
}

/// Keep only `[A-Za-z0-9_-]`; empty result becomes "x".
pub fn safe_id(id: &str) -> String {
    let s: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect();
    if s.is_empty() { "x".into() } else { s }
}

/// Number formatting that never yields NaN/inf.
fn num(v: f64, decimals: usize) -> String {
    if v.is_finite() && v >= 0.0 {
        format!("{v:.decimals$}")
    } else {
        format!("{:.decimals$}", 0.0)
    }
}

/// Make a URL safe for use inside `<...>` in a Link header: drop controls,
/// spaces, `<`, `>`, `"`, and non-ASCII.
fn safe_url(u: &str) -> String {
    u.chars()
        .filter(|c| c.is_ascii_graphic() && !matches!(c, '<' | '>' | '"' | '\\'))
        .collect()
}

fn hv(s: &str) -> HeaderValue {
    // All inputs are pre-sanitised to printable ASCII; fall back defensively.
    HeaderValue::from_str(s).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// Build the header map for a recording response.
pub fn record_headers(info: &RecordInfo) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("video/mp4"));
    h.insert(
        header::CONTENT_DISPOSITION,
        hv(&format!(
            "attachment; filename=\"record-{}.mp4\"",
            safe_id(&info.id)
        )),
    );
    let mut put = |name: &'static str, v: String| {
        h.insert(HeaderName::from_static(name), hv(&v));
    };
    put("x-tailvision-fps", num(info.fps, 3));
    put("x-tailvision-frames", info.frames.to_string());
    put("x-tailvision-dropped", info.dropped.to_string());
    put("x-tailvision-duration", num(info.duration_s, 3));
    put("x-tailvision-glitch-events", info.glitch_events.to_string());
    put("x-tailvision-size", info.size.to_string());
    put(
        "x-tailvision-resolution",
        format!("{}x{}", info.width, info.height),
    );
    let url = safe_url(&info.report_url);
    if !url.is_empty() {
        h.insert(header::LINK, hv(&format!("<{url}>; rel=\"describedby\"")));
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> RecordInfo {
        RecordInfo {
            width: 1280,
            height: 720,
            frames: 600,
            dropped: 2,
            fps: 29.97012,
            duration_s: 20.0,
            glitch_events: 3,
            size: 123456,
            report_url: "/recordings/abc/report.json".into(),
            id: "abc_1-2".into(),
        }
    }

    fn get<'a>(h: &'a HeaderMap, k: &str) -> &'a str {
        h.get(k).unwrap().to_str().unwrap()
    }

    #[test]
    fn normal() {
        let h = record_headers(&info());
        assert_eq!(get(&h, "content-type"), "video/mp4");
        assert_eq!(
            get(&h, "content-disposition"),
            "attachment; filename=\"record-abc_1-2.mp4\""
        );
        assert_eq!(get(&h, "x-tailvision-fps"), "29.970");
        assert_eq!(get(&h, "x-tailvision-frames"), "600");
        assert_eq!(get(&h, "x-tailvision-dropped"), "2");
        assert_eq!(get(&h, "x-tailvision-duration"), "20.000");
        assert_eq!(get(&h, "x-tailvision-glitch-events"), "3");
        assert_eq!(get(&h, "x-tailvision-size"), "123456");
        assert_eq!(
            get(&h, "link"),
            "</recordings/abc/report.json>; rel=\"describedby\""
        );
    }

    #[test]
    fn hostile_id_and_url() {
        let mut i = info();
        i.id = "a\r\nSet-Cookie: x=1\";/../b".into();
        i.report_url = "/r\r\nX-Evil: 1>; rel=\"x\", <http://e".into();
        let h = record_headers(&i);
        assert_eq!(
            get(&h, "content-disposition"),
            "attachment; filename=\"record-aSet-Cookiex1b.mp4\""
        );
        assert!(h.get("set-cookie").is_none());
        assert!(h.get("x-evil").is_none());
        for (_, v) in h.iter() {
            let b = v.as_bytes();
            assert!(!b.contains(&b'\r') && !b.contains(&b'\n'));
        }
        let link = get(&h, "link");
        assert_eq!(link.matches('<').count(), 1);
        assert_eq!(link.matches('>').count(), 1);
    }

    #[test]
    fn empty_id_and_bad_numbers() {
        let mut i = info();
        i.id = "\r\n/..".into();
        i.fps = f64::NAN;
        i.duration_s = f64::INFINITY;
        i.report_url.clear();
        let h = record_headers(&i);
        assert_eq!(
            get(&h, "content-disposition"),
            "attachment; filename=\"record-x.mp4\""
        );
        assert_eq!(get(&h, "x-tailvision-fps"), "0.000");
        assert_eq!(get(&h, "x-tailvision-duration"), "0.000");
        assert!(h.get("link").is_none());
    }

    #[test]
    fn safe_id_keeps_allowed_chars_and_caps_at_64() {
        assert_eq!(safe_id("aZ09_-"), "aZ09_-");
        assert_eq!(safe_id("a b.c/d"), "abcd");
        let long = "a".repeat(100);
        assert_eq!(safe_id(&long), "a".repeat(64));
        assert_eq!(safe_id(&"b".repeat(64)), "b".repeat(64));
        assert_eq!(safe_id(&"c".repeat(65)), "c".repeat(64));
    }

    #[test]
    fn num_rejects_negative_and_non_finite() {
        assert_eq!(num(1.5, 3), "1.500");
        assert_eq!(num(0.0, 3), "0.000");
        assert_eq!(num(-1.5, 3), "0.000");
        assert_eq!(num(f64::NEG_INFINITY, 3), "0.000");
        assert_eq!(num(f64::INFINITY, 1), "0.0");
        assert_eq!(num(f64::NAN, 2), "0.00");
        assert_eq!(num(2.0, 0), "2");
    }

    #[test]
    fn safe_url_drops_unsafe_chars() {
        assert_eq!(safe_url("/a b<c>d\"e\\f\u{e9}\x01g"), "/abcdefg");
        assert_eq!(safe_url("/r/x~y?z=1&w=2#f"), "/r/x~y?z=1&w=2#f");
    }

    #[test]
    fn resolution_and_negative_headers() {
        let mut i = info();
        i.fps = -3.0;
        i.duration_s = -1.0;
        let h = record_headers(&i);
        assert_eq!(get(&h, "x-tailvision-resolution"), "1280x720");
        assert_eq!(get(&h, "x-tailvision-fps"), "0.000");
        assert_eq!(get(&h, "x-tailvision-duration"), "0.000");
        // A URL that sanitises to nothing yields no Link header.
        i.report_url = " <>\"".into();
        assert!(record_headers(&i).get("link").is_none());
    }
}
