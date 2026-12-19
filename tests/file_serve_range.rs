// SPDX-License-Identifier: MIT
//! Range / HEAD / error edge cases of `file_serve::serve_file`, over a real
//! TCP socket: an axum router on 127.0.0.1:0 and a hand-written HTTP client.

#![allow(dead_code)]

#[path = "../src/file_serve.rs"]
mod file_serve;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;

use axum::Router;
use axum::http::{HeaderMap, Method};
use axum::routing::any;

/// Bigger than several `CHUNK`s so streaming spans many reads.
const LEN: usize = 3 * file_serve::CHUNK + 4321;

fn data() -> Vec<u8> {
    (0..LEN).map(|i| (i % 251) as u8).collect()
}

struct Server {
    addr: SocketAddr,
    file: PathBuf,
    missing: PathBuf,
    dir: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn start(name: &str, content: &[u8]) -> Server {
    let dir = std::env::temp_dir().join(format!("tv-fsr-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("rec.mp4");
    std::fs::write(&file, content).unwrap();
    let missing = dir.join("nope.mp4");
    let (f, m) = (file.clone(), missing.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .unwrap();
        rt.block_on(async move {
            let app =
                Router::new()
                    .route(
                        "/rec",
                        any(move |method: Method, h: HeaderMap| {
                            let f = f.clone();
                            async move {
                                file_serve::serve_file(
                                    &f,
                                    "video/mp4",
                                    Some("rec.mp4"),
                                    &method,
                                    &h,
                                )
                                .await
                            }
                        }),
                    )
                    .route(
                        "/missing",
                        any(move |method: Method, h: HeaderMap| {
                            let m = m.clone();
                            async move {
                                file_serve::serve_file(&m, "video/mp4", None, &method, &h).await
                            }
                        }),
                    );
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(l.local_addr().unwrap()).unwrap();
            axum::serve(l, app).await.unwrap();
        });
    });
    Server {
        addr: rx.recv().unwrap(),
        file,
        missing,
        dir,
    }
}

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Resp {
    fn h(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn request(s: &Server, method: &str, path: &str, range: Option<&str>) -> Resp {
    let mut c = TcpStream::connect(s.addr).unwrap();
    c.set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    if let Some(r) = range {
        req += &format!("Range: {r}\r\n");
    }
    req += "\r\n";
    c.write_all(req.as_bytes()).unwrap();
    let mut raw = Vec::new();
    c.read_to_end(&mut raw).unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("header end");
    let head = String::from_utf8(raw[..split].to_vec()).unwrap();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .map(|l| {
            let (k, v) = l.split_once(':').unwrap();
            (k.trim().to_string(), v.trim().to_string())
        })
        .collect();
    Resp {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    }
}

fn get(s: &Server, range: Option<&str>) -> Resp {
    request(s, "GET", "/rec", range)
}

#[test]
fn full_get() {
    let d = data();
    let s = start("full", &d);
    let r = get(&s, None);
    assert_eq!(r.status, 200);
    assert_eq!(r.body, d);
    assert_eq!(r.h("content-length"), Some(LEN.to_string().as_str()));
    assert_eq!(r.h("accept-ranges"), Some("bytes"));
    assert_eq!(r.h("content-type"), Some("video/mp4"));
    assert_eq!(
        r.h("content-disposition"),
        Some("attachment; filename=\"rec.mp4\"")
    );
    assert!(r.h("content-range").is_none());
}

#[test]
fn head_has_headers_but_no_body() {
    let s = start("head", &data());
    let r = request(&s, "HEAD", "/rec", None);
    assert_eq!(r.status, 200);
    assert!(r.body.is_empty());
    assert_eq!(r.h("content-length"), Some(LEN.to_string().as_str()));
    assert_eq!(r.h("accept-ranges"), Some("bytes"));
    assert_eq!(r.h("content-type"), Some("video/mp4"));
    // HEAD with a range: 206 headers, still no body.
    let r = request(&s, "HEAD", "/rec", Some("bytes=10-19"));
    assert_eq!(r.status, 206);
    assert!(r.body.is_empty());
    assert_eq!(r.h("content-length"), Some("10"));
    assert_eq!(
        r.h("content-range"),
        Some(format!("bytes 10-19/{LEN}").as_str())
    );
}

#[test]
fn head_missing_and_unsatisfiable() {
    let s = start("head-err", &data());
    assert_eq!(request(&s, "HEAD", "/missing", None).status, 404);
    let r = request(&s, "HEAD", "/rec", Some("bytes=99999999-"));
    assert_eq!(r.status, 416);
    assert!(r.body.is_empty());
}

#[test]
fn range_cases() {
    let d = data();
    let s = start("ranges", &d);
    let last = LEN - 1;
    let cases: Vec<(String, usize, usize)> = vec![
        ("bytes=0-0".into(), 0, 0),
        ("bytes=1-1".into(), 1, 1),
        ("bytes=10-19".into(), 10, 19),
        // spans chunk boundaries
        ("bytes=65530-65545".into(), 65530, 65545),
        (
            format!("bytes={}-", file_serve::CHUNK),
            file_serve::CHUNK,
            last,
        ),
        (format!("bytes={last}-"), last, last),
        ("bytes=0-".into(), 0, last),
        ("bytes=-1".into(), last, last),
        ("bytes=-5".into(), LEN - 5, last),
        (format!("bytes=-{LEN}"), 0, last),
        // suffix longer than the file: whole file
        (format!("bytes=-{}", LEN + 1000), 0, last),
        // end past EOF is clamped
        (format!("bytes=100-{}", LEN + 1000), 100, last),
        (format!("bytes={last}-{}", LEN * 10), last, last),
        (format!("bytes=0-{last}"), 0, last),
    ];
    for (r, a, b) in cases {
        let resp = get(&s, Some(&r));
        assert_eq!(resp.status, 206, "{r}");
        assert_eq!(resp.body, &d[a..=b], "{r}");
        assert_eq!(
            resp.h("content-range"),
            Some(format!("bytes {a}-{b}/{LEN}").as_str()),
            "{r}"
        );
        assert_eq!(
            resp.h("content-length"),
            Some((b - a + 1).to_string().as_str()),
            "{r}"
        );
        assert_eq!(resp.h("accept-ranges"), Some("bytes"), "{r}");
    }
}

#[test]
fn unsatisfiable_is_416_with_star_range() {
    let s = start("416", &data());
    for r in [
        format!("bytes={LEN}-"),
        format!("bytes={}-{}", LEN + 5, LEN + 10),
        "bytes=-0".to_string(),
    ] {
        let resp = get(&s, Some(&r));
        assert_eq!(resp.status, 416, "{r}");
        assert_eq!(
            resp.h("content-range"),
            Some(format!("bytes */{LEN}").as_str()),
            "{r}"
        );
        assert!(resp.body.is_empty(), "{r}");
    }
}

#[test]
fn empty_file_ranges() {
    let s = start("empty", b"");
    let r = get(&s, None);
    assert_eq!(r.status, 200);
    assert!(r.body.is_empty());
    assert_eq!(r.h("content-length"), Some("0"));
    for range in ["bytes=0-", "bytes=0-0", "bytes=-5"] {
        let r = get(&s, Some(range));
        assert_eq!(r.status, 416, "{range}");
        assert_eq!(r.h("content-range"), Some("bytes */0"), "{range}");
    }
}

/// Documented behaviour: multi-range and malformed `Range` headers are ignored
/// and the full file is sent with 200 (RFC 9110 permits this).
#[test]
fn multi_range_and_malformed_are_ignored() {
    let d = data();
    let s = start("multi", &d);
    for r in [
        "bytes=0-1,5-6",
        "bytes=0-0, 2-2",
        "bytes=abc",
        "bytes=5-2",
        "items=0-1",
        "bytes=",
        "bytes=-",
        "0-10",
    ] {
        let resp = get(&s, Some(r));
        assert_eq!(resp.status, 200, "{r}");
        assert_eq!(resp.body, d, "{r}");
        assert!(resp.h("content-range").is_none(), "{r}");
        assert!(
            !resp
                .h("content-type")
                .unwrap_or("")
                .starts_with("multipart/"),
            "{r}"
        );
    }
}

#[test]
fn missing_file_is_404() {
    let s = start("missing", &data());
    assert!(!s.missing.exists());
    let r = request(&s, "GET", "/missing", None);
    assert_eq!(r.status, 404);
    assert!(r.body.is_empty());
    // a range does not change that
    assert_eq!(
        request(&s, "GET", "/missing", Some("bytes=0-1")).status,
        404
    );
}

#[test]
fn directory_is_404() {
    let s = start("dir", &data());
    std::fs::remove_file(&s.file).unwrap();
    std::fs::create_dir(&s.file).unwrap();
    assert_eq!(get(&s, None).status, 404);
}

#[test]
fn file_replaced_between_requests_is_reflected() {
    let s = start("replace", b"0123456789");
    let r = get(&s, Some("bytes=-3"));
    assert_eq!(r.body, b"789");
    std::fs::write(&s.file, b"abcdefghijklmnopqrstuvwxyz").unwrap();
    let r = get(&s, Some("bytes=-3"));
    assert_eq!(r.body, b"xyz");
    assert_eq!(r.h("content-range"), Some("bytes 23-25/26"));
}
