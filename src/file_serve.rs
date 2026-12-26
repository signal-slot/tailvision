//! Stream a file over axum with `Range` / `HEAD` support, never holding the
//! file in RAM: the body is produced in `CHUNK`-sized reads.

use std::io::SeekFrom;
use std::path::Path;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use futures_core::Stream;
use tokio::fs::File;
use tokio::io::{AsyncRead, AsyncSeekExt, ReadBuf};

/// Largest single read (and so the largest buffer alive per response).
pub const CHUNK: usize = 64 * 1024;

struct FileStream {
    file: File,
    remaining: u64,
}

impl Stream for FileStream {
    type Item = std::io::Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.remaining == 0 {
            return Poll::Ready(None);
        }
        let want = self.remaining.min(CHUNK as u64) as usize;
        let mut buf = vec![0u8; want];
        let mut rb = ReadBuf::new(&mut buf);
        match Pin::new(&mut self.file).poll_read(cx, &mut rb) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(e)) => {
                self.remaining = 0;
                Poll::Ready(Some(Err(e)))
            }
            Poll::Ready(Ok(())) => {
                let n = rb.filled().len();
                if n == 0 {
                    // File shrank under us: end the body early.
                    self.remaining = 0;
                    return Poll::Ready(None);
                }
                buf.truncate(n);
                self.remaining -= n as u64;
                Poll::Ready(Some(Ok(Bytes::from(buf))))
            }
        }
    }
}

enum Range {
    Full,
    Part(u64, u64), // inclusive
    Unsatisfiable,
}

/// Parse a single `bytes=` range against `len`. Malformed headers and
/// multi-range requests are ignored (full body), as RFC 9110 permits.
fn parse_range(h: &str, len: u64) -> Range {
    let Some(spec) = h.trim().strip_prefix("bytes=") else {
        return Range::Full;
    };
    if spec.contains(',') {
        return Range::Full;
    }
    let Some((a, b)) = spec.trim().split_once('-') else {
        return Range::Full;
    };
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() {
        let Ok(n) = b.parse::<u64>() else {
            return Range::Full;
        };
        if n == 0 || len == 0 {
            return Range::Unsatisfiable;
        }
        return Range::Part(len.saturating_sub(n), len - 1);
    }
    let Ok(start) = a.parse::<u64>() else {
        return Range::Full;
    };
    let end = if b.is_empty() {
        u64::MAX
    } else {
        match b.parse::<u64>() {
            Ok(e) => e,
            Err(_) => return Range::Full,
        }
    };
    if end < start {
        return Range::Full; // invalid syntax: ignore
    }
    if start >= len {
        return Range::Unsatisfiable;
    }
    Range::Part(start, end.min(len - 1))
}

/// IMF-fixdate, e.g. `Sun, 06 Nov 1994 08:49:37 GMT`.
fn http_date(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
    // civil-from-days (Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let mon = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][(m - 1) as usize];
    format!(
        "{wd}, {d:02} {mon} {y:04} {:02}:{:02}:{:02} GMT",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn status(code: StatusCode) -> Response {
    let mut r = Response::new(Body::empty());
    *r.status_mut() = code;
    r
}

/// Serve `path` with `content_type`. `download_name`, when given, adds
/// `Content-Disposition: attachment`. `method` should be GET or HEAD (HEAD
/// gets headers only); `headers` are the request headers (only `Range` is read).
///
/// This function does NOT validate `path`: it opens whatever it is given,
/// including `..` components and symlinks. Every caller must restrict the
/// path itself before calling (a fixed allow-list of names, an id check, a
/// canonicalised prefix check). `recording_file` in `main.rs` is the example
/// to follow: it maps the request to a fixed file-name list in
/// `recording_file_type` and checks the id with `record::is_recording_id`.
pub async fn serve_file(
    path: &Path,
    content_type: &str,
    download_name: Option<&str>,
    method: &Method,
    headers: &HeaderMap,
) -> Response {
    let mut file = match File::open(path).await {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return status(StatusCode::NOT_FOUND),
        Err(_) => return status(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let meta = match file.metadata().await {
        Ok(m) if m.is_file() => m,
        Ok(_) => return status(StatusCode::NOT_FOUND),
        Err(_) => return status(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let len = meta.len();
    let range = match headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        Some(h) => parse_range(h, len),
        None => Range::Full,
    };

    let (code, start, count) = match range {
        Range::Full => (StatusCode::OK, 0, len),
        Range::Part(a, b) => (StatusCode::PARTIAL_CONTENT, a, b - a + 1),
        Range::Unsatisfiable => {
            let mut r = status(StatusCode::RANGE_NOT_SATISFIABLE);
            let h = r.headers_mut();
            h.insert(
                header::CONTENT_RANGE,
                HeaderValue::from_str(&format!("bytes */{len}")).unwrap(),
            );
            h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            return r;
        }
    };

    let body = if method == Method::HEAD || count == 0 {
        Body::empty()
    } else {
        if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
            return status(StatusCode::INTERNAL_SERVER_ERROR);
        }
        Body::from_stream(FileStream {
            file,
            remaining: count,
        })
    };

    let mut r = Response::new(body);
    *r.status_mut() = code;
    let h = r.headers_mut();
    if let Ok(v) = HeaderValue::from_str(content_type) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(count));
    if code == StatusCode::PARTIAL_CONTENT {
        let v = format!("bytes {start}-{}/{len}", start + count - 1);
        h.insert(header::CONTENT_RANGE, HeaderValue::from_str(&v).unwrap());
    }
    if let Ok(m) = meta.modified() {
        h.insert(
            header::LAST_MODIFIED,
            HeaderValue::from_str(&http_date(m)).unwrap(),
        );
    }
    if let Some(name) = download_name {
        // Keep the quoted-string safe: replace anything odd.
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{safe}\"")) {
            h.insert(header::CONTENT_DISPOSITION, v);
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use std::io::Write;

    fn data(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i % 251) as u8).collect()
    }

    /// Temp file removed on drop, so an early panic leaves nothing behind.
    struct TmpFile(std::path::PathBuf);

    impl std::ops::Deref for TmpFile {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl AsRef<Path> for TmpFile {
        fn as_ref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TmpFile {
        fn drop(&mut self) {
            std::fs::remove_file(&self.0).ok();
        }
    }

    fn tmp(name: &str, d: &[u8]) -> TmpFile {
        let p = TmpFile(std::env::temp_dir().join(format!("tv-fs-{}-{name}", std::process::id())));
        std::fs::File::create(&p).unwrap().write_all(d).unwrap();
        p
    }

    fn hdr(range: Option<&str>) -> HeaderMap {
        let mut h = HeaderMap::new();
        if let Some(r) = range {
            h.insert(header::RANGE, r.parse().unwrap());
        }
        h
    }

    async fn get(p: &Path, range: Option<&str>) -> (StatusCode, HeaderMap, Vec<u8>) {
        let r = serve_file(p, "video/mp4", Some("a.mp4"), &Method::GET, &hdr(range)).await;
        let (parts, body) = r.into_parts();
        let b = to_bytes(body, usize::MAX).await.unwrap().to_vec();
        (parts.status, parts.headers, b)
    }

    #[tokio::test]
    async fn full_body() {
        let d = data(200_000); // > several chunks
        let p = tmp("full", &d);
        let (s, h, b) = get(&p, None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(b, d);
        assert_eq!(h[header::CONTENT_LENGTH], "200000");
        assert_eq!(h[header::ACCEPT_RANGES], "bytes");
        assert_eq!(h[header::CONTENT_TYPE], "video/mp4");
        assert_eq!(
            h[header::CONTENT_DISPOSITION],
            "attachment; filename=\"a.mp4\""
        );
        assert!(h[header::LAST_MODIFIED].to_str().unwrap().ends_with(" GMT"));
    }

    #[tokio::test]
    async fn ranges() {
        let d = data(1000);
        let p = tmp("rng", &d);
        for (r, a, b) in [
            ("bytes=10-19", 10, 19),
            ("bytes=990-", 990, 999),
            ("bytes=-5", 995, 999),
            ("bytes=0-0", 0, 0),
            ("bytes=900-5000", 900, 999),
            ("bytes=-5000", 0, 999),
        ] {
            let (s, h, body) = get(&p, Some(r)).await;
            assert_eq!(s, StatusCode::PARTIAL_CONTENT, "{r}");
            assert_eq!(body, &d[a..=b], "{r}");
            assert_eq!(
                h[header::CONTENT_RANGE],
                format!("bytes {a}-{b}/1000"),
                "{r}"
            );
            assert_eq!(h[header::CONTENT_LENGTH], (b - a + 1).to_string(), "{r}");
        }
        // ignored (malformed / multi-range) -> full 200
        for r in ["bytes=abc", "items=0-1", "bytes=5-2", "bytes=0-1,5-6"] {
            let (s, _, body) = get(&p, Some(r)).await;
            assert_eq!(s, StatusCode::OK, "{r}");
            assert_eq!(body.len(), 1000);
        }
    }

    #[tokio::test]
    async fn unsatisfiable() {
        let p = tmp("416", &data(1000));
        for r in ["bytes=1000-", "bytes=2000-3000", "bytes=-0"] {
            let (s, h, body) = get(&p, Some(r)).await;
            assert_eq!(s, StatusCode::RANGE_NOT_SATISFIABLE, "{r}");
            assert_eq!(h[header::CONTENT_RANGE], "bytes */1000");
            assert!(body.is_empty());
        }
    }

    #[tokio::test]
    async fn head_and_missing() {
        let p = tmp("head", &data(5000));
        let r = serve_file(&p, "video/mp4", None, &Method::HEAD, &hdr(None)).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()[header::CONTENT_LENGTH], "5000");
        assert!(
            to_bytes(r.into_body(), usize::MAX)
                .await
                .unwrap()
                .is_empty()
        );
        let r = serve_file(
            &p,
            "video/mp4",
            None,
            &Method::HEAD,
            &hdr(Some("bytes=10-19")),
        )
        .await;
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.headers()[header::CONTENT_LENGTH], "10");
        assert!(
            to_bytes(r.into_body(), usize::MAX)
                .await
                .unwrap()
                .is_empty()
        );
        std::fs::remove_file(&p).ok();
        let r = serve_file(&p, "video/mp4", None, &Method::GET, &hdr(None)).await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn chunks_are_bounded() {
        use futures_core::Stream;
        let n = 10 * CHUNK + 123;
        let p = tmp("chunks", &data(n));
        let file = File::open(&p).await.unwrap();
        let mut s = Box::pin(FileStream {
            file,
            remaining: n as u64,
        });
        let (mut total, mut max, mut count) = (0, 0, 0);
        while let Some(c) = std::future::poll_fn(|cx| s.as_mut().poll_next(cx)).await {
            let c = c.unwrap();
            total += c.len();
            max = max.max(c.len());
            count += 1;
        }
        assert_eq!(total, n);
        assert!(max <= CHUNK);
        assert_eq!(count, 11);
    }

    #[test]
    fn date_format() {
        assert_eq!(
            http_date(UNIX_EPOCH + std::time::Duration::from_secs(784111777)),
            "Sun, 06 Nov 1994 08:49:37 GMT"
        );
        assert_eq!(http_date(UNIX_EPOCH), "Thu, 01 Jan 1970 00:00:00 GMT");
    }

    #[test]
    fn chunk_is_64_kib() {
        // The per-response buffer bound documented on `CHUNK`.
        assert_eq!(CHUNK, 65536);
    }

    #[test]
    fn date_format_across_calendar_edges() {
        // Leap days, century (non-)leap years, the last second of a day and
        // a four-digit year at the far end; all checked against `date -u`.
        for (secs, want) in [
            (951_782_400, "Tue, 29 Feb 2000 00:00:00 GMT"),
            (951_868_800, "Wed, 01 Mar 2000 00:00:00 GMT"),
            (1_078_012_800, "Sun, 29 Feb 2004 00:00:00 GMT"),
            (1_709_251_200, "Fri, 01 Mar 2024 00:00:00 GMT"),
            (4_107_542_400, "Mon, 01 Mar 2100 00:00:00 GMT"),
            (86_399, "Thu, 01 Jan 1970 23:59:59 GMT"),
            (1_234_567_890, "Fri, 13 Feb 2009 23:31:30 GMT"),
            (253_402_300_799, "Fri, 31 Dec 9999 23:59:59 GMT"),
        ] {
            assert_eq!(
                http_date(UNIX_EPOCH + std::time::Duration::from_secs(secs)),
                want,
                "{secs}"
            );
        }
    }

    #[tokio::test]
    async fn directory_is_not_served() {
        let d = std::env::temp_dir().join(format!("tv-fs-{}-dir", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let r = serve_file(&d, "video/mp4", None, &Method::GET, &hdr(None)).await;
        std::fs::remove_dir(&d).ok();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn open_error_other_than_missing_is_500() {
        // "<file>/child" fails with ENOTDIR, not NotFound: an internal error,
        // not a 404.
        let p = tmp("notdir", b"x");
        let bad = p.join("child");
        let r = serve_file(&bad, "video/mp4", None, &Method::GET, &hdr(None)).await;
        assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn download_name_is_made_header_safe() {
        let p = tmp("name", b"x");
        for (name, want) in [
            ("a b.mp4", "attachment; filename=\"a b.mp4\""),
            ("a\"b", "attachment; filename=\"a_b\""),
            ("a\\b", "attachment; filename=\"a_b\""),
            ("a\nb\tc", "attachment; filename=\"a_b_c\""),
            ("é.mp4", "attachment; filename=\"_.mp4\""),
            ("~!#.mp4", "attachment; filename=\"~!#.mp4\""),
        ] {
            let r = serve_file(&p, "video/mp4", Some(name), &Method::HEAD, &hdr(None)).await;
            assert_eq!(r.headers()[header::CONTENT_DISPOSITION], want, "{name:?}");
        }
        // without a name there is no Content-Disposition at all
        let r = serve_file(&p, "video/mp4", None, &Method::HEAD, &hdr(None)).await;
        assert!(r.headers().get(header::CONTENT_DISPOSITION).is_none());
        // a full response carries no Content-Range
        assert!(r.headers().get(header::CONTENT_RANGE).is_none());
    }

    #[test]
    fn parse_range_edges() {
        let part = |r: Range| match r {
            Range::Part(a, b) => Some((a, b)),
            _ => None,
        };
        assert_eq!(part(parse_range("bytes=0-0", 1)), Some((0, 0)));
        assert_eq!(part(parse_range(" bytes= 2 - 3 ", 10)), Some((2, 3)));
        assert_eq!(part(parse_range("bytes=-1", 10)), Some((9, 9)));
        assert!(matches!(parse_range("bytes=0-", 0), Range::Unsatisfiable));
        assert!(matches!(parse_range("bytes=-1", 0), Range::Unsatisfiable));
        assert!(matches!(parse_range("bytes=10-", 10), Range::Unsatisfiable));
        assert!(matches!(parse_range("bytes=9-", 10), Range::Part(9, 9)));
        assert!(matches!(parse_range("bytes=-x", 10), Range::Full));
        assert!(matches!(parse_range("bytes=1-x", 10), Range::Full));
        assert!(matches!(parse_range("bytes=1", 10), Range::Full));
    }
}
