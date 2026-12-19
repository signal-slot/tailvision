// SPDX-License-Identifier: MIT
//! HTTP requests to the real binary's router on loopback (see src/child.rs).
//!
//! Two input shapes. An input that starts with an ASCII capital is a raw
//! request as sent, with `$KEY` and `$PORT` replaced (the seeds are of this
//! shape). Any other input is decoded with `arbitrary` into a structured
//! request: method, a route from the router's list or an arbitrary path, a
//! query (including `?key=`), headers (Host, Origin, Content-Type,
//! Authorization, forwarding headers, huge or many headers), a
//! Content-Length that may disagree with the body, and a JSON body with the
//! fields the web.rs handlers read, or raw bytes.
//!
//! Fails when the server exits, prints `panicked`, stops answering, takes
//! more than 5 s to answer, grows past 512 MiB RSS, or answers a request
//! without the key with anything but the status the gate gives
//! (tests/fuzz_regressions/http_api_check.rs). On a failure the panic text
//! holds the exact request. Statistics go to $HTTP_API_STATS (default
//! $TMPDIR/http_api_stats.txt) every 100 inputs: executions, peak RSS and
//! the status histogram per route.
#![no_main]

use arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Instant;
use tailvision_fuzz::child::substitute;
use tailvision_fuzz::with_server;

#[path = "../../tests/fuzz_regressions/http_api_check.rs"]
mod http_api_check;

const ROUTES: [&str; 17] = [
    "/",
    "/shot.jpg",
    "/screen.jpg",
    "/debug.jpg",
    "/api/state",
    "/api/wifi/join",
    "/api/wifi/forget",
    "/api/wifi/rescan",
    "/api/go-online",
    "/api/cancel",
    "/api/hostname",
    "/api/tailscale/key",
    "/api/tailscale/login",
    "/api/tailscale/logout",
    "/api/key/generate",
    "/mcp",
    "/generate_204",
];
const METHODS: [&str; 9] = [
    "GET", "POST", "PUT", "DELETE", "HEAD", "OPTIONS", "PATCH", "TRACE", "BREW",
];
const RSS_LIMIT: u64 = 512 << 20;
const SLOW: std::time::Duration = std::time::Duration::from_secs(5);

fn text(u: &mut Unstructured, max: usize) -> arbitrary::Result<String> {
    const GOOD: [&str; 14] = [
        "",
        "tv-test",
        "a",
        "ünï",
        "10.42.0.2",
        "100.64.0.1",
        "evil.example",
        "127.0.0.1",
        "tskey-auth-abc",
        "a b",
        "\"quoted\"",
        "x'; reboot #",
        "../../etc/passwd",
        "%00%ff",
    ];
    Ok(match u.int_in_range(0..=3)? {
        0 | 1 => u.choose(&GOOD)?.to_string(),
        2 => {
            let n = u.int_in_range(0..=max)?;
            let c = *u.choose(&['a', 'Z', '0', '-', '.', '/', '%', ' ', 'é', '\u{0}'])?;
            std::iter::repeat_n(c, n).collect()
        }
        _ => {
            let n = u.int_in_range(0..=max.min(64))?;
            (0..n)
                .map(|_| {
                    char::from_u32(u.int_in_range(0x20..=0x2fff).unwrap_or(0x41)).unwrap_or('?')
                })
                .collect()
        }
    })
}

fn json_body(u: &mut Unstructured) -> arbitrary::Result<Vec<u8>> {
    // Fields read by src/web.rs: ssid, psk/password, hostname, key/authkey,
    // plus junk of every type.
    let fields = [
        "ssid", "psk", "password", "hostname", "key", "authkey", "auth_key", "name", "country",
        "network", "id", "x",
    ];
    let mut map = serde_json::Map::new();
    for _ in 0..u.int_in_range(0..=5)? {
        let k = u.choose(&fields)?.to_string();
        let v = match u.int_in_range(0..=6)? {
            0..=3 => serde_json::Value::String(text(u, 4000)?),
            4 => serde_json::Value::Null,
            5 => serde_json::json!(u.arbitrary::<i64>()?),
            _ => serde_json::json!([text(u, 10)?, {"a": 1}]),
        };
        map.insert(k, v);
    }
    let s = serde_json::Value::Object(map).to_string();
    Ok(match u.int_in_range(0..=9)? {
        0 => s.as_bytes()[..s.len() / 2].to_vec(),
        1 => b"[1,2,".to_vec(),
        _ => s.into_bytes(),
    })
}

fn build(u: &mut Unstructured) -> arbitrary::Result<Vec<u8>> {
    let method = if u.ratio(1, 10)? {
        text(u, 12)?
    } else {
        u.choose(&METHODS)?.to_string()
    };
    let mut path = if u.ratio(8, 10)? {
        u.choose(&ROUTES)?.to_string()
    } else {
        let mut p = text(u, 300)?;
        if u.ratio(3, 4)? {
            p.insert(0, '/');
        }
        p
    };
    if u.ratio(1, 6)? {
        path.push_str(*u.choose(&["/", "//", "/.", "/..", "%2e", ".jpg", "/x", "/../mcp"])?);
    }
    match u.int_in_range(0..=5)? {
        0 => path.push_str("?key=$KEY"),
        1 => path.push_str(&format!("?key={}", text(u, 40)?)),
        2 => path.push_str(&format!("?{}={}", text(u, 8)?, text(u, 200)?)),
        3 => path.push_str("?key=$KEY&key=x"),
        _ => {}
    }
    let mut head = format!("{method} {path} HTTP/1.1\r\n");
    let mut seen_cl = false;
    let mut host = true;
    let mut body = Vec::new();
    let mut ctype = u.int_in_range(0..=3)?;
    for _ in 0..u.int_in_range(0..=8)? {
        let (n, v): (&str, String) = match u.int_in_range(0..=14)? {
            0 => ("Host", text(u, 60)?),
            1 => ("Host", "127.0.0.1:$PORT".into()),
            2 => ("Origin", text(u, 60)?),
            3 => ("Origin", "http://10.42.0.2".into()),
            4 => ("Referer", text(u, 60)?),
            5 => ("Authorization", format!("Bearer {}", text(u, 40)?)),
            6 => ("Authorization", "Bearer $KEY".into()),
            7 => ("Authorization", text(u, 40)?),
            8 => (
                "X-Forwarded-For",
                (*u.choose(&["10.42.0.2", "100.64.0.1", "::1", "fe80::1%wlan0"])?).into(),
            ),
            9 => ("Forwarded", "for=10.42.0.2;host=10.42.0.1".into()),
            10 => ("X-Tailvision", text(u, 4)?),
            11 => ("X-Real-IP", "100.100.100.100".into()),
            12 => ("Cookie", text(u, 3000)?),
            13 => (
                "Connection",
                (*u.choose(&["keep-alive", "upgrade", "close"])?).into(),
            ),
            _ => (
                *u.choose(&[
                    "Upgrade",
                    "Expect",
                    "Range",
                    "Accept",
                    "User-Agent",
                    "Mcp-Session-Id",
                    "Accept-Encoding",
                    "Transfer-Encoding",
                ])?,
                text(u, 80)?,
            ),
        };
        if n == "Host" {
            host = false;
        }
        let v = v.replace(['\r', '\n'], "");
        head.push_str(&format!("{n}: {v}\r\n"));
    }
    if u.ratio(1, 12)? {
        // A huge header: name or value of tens of kilobytes.
        let n = u.int_in_range(1000..=70_000)?;
        head.push_str(&format!("X-Big: {}\r\n", "A".repeat(n)));
    }
    if u.ratio(1, 30)? {
        for i in 0..u.int_in_range(50..=400)? {
            head.push_str(&format!("X-H{i}: v\r\n"));
        }
    }
    if host {
        head.push_str("Host: 127.0.0.1:$PORT\r\n");
    }
    if u.ratio(1, 2)? {
        head.push_str("Connection: close\r\n");
    }
    if u.ratio(3, 4)? {
        body = if u.ratio(3, 4)? {
            json_body(u)?
        } else {
            let n = u.int_in_range(0..=2000)?;
            u.bytes(n.min(u.len()))?.to_vec()
        };
        ctype = if ctype == 0 { 1 } else { ctype };
    }
    match ctype {
        1 => head.push_str("Content-Type: application/json\r\n"),
        2 => head.push_str(&format!(
            "Content-Type: {}\r\n",
            text(u, 30)?.replace(['\r', '\n'], "")
        )),
        3 => head.push_str("Content-Type: application/json; charset=utf-8\r\n"),
        _ => {}
    }
    match u.int_in_range(0..=6)? {
        0 => {}
        1 => head.push_str(&format!("Content-Length: {}\r\n", body.len() + 100)),
        2 => head.push_str(&format!("Content-Length: {}\r\n", body.len() / 2)),
        3 => head.push_str(&format!(
            "Content-Length: {}\r\n",
            *u.choose(&[
                "-1",
                "abc",
                "99999999999999999999",
                "1, 2",
                "+5",
                "0x10",
                " 3"
            ])?
        )),
        4 => head.push_str(&format!(
            "Content-Length: {}\r\nContent-Length: 0\r\n",
            body.len()
        )),
        5 => {
            head.push_str("Transfer-Encoding: chunked\r\n");
            let mut c = format!("{:x}\r\n", body.len()).into_bytes();
            c.extend_from_slice(&body);
            c.extend_from_slice(b"\r\n0\r\n\r\n");
            body = c;
            seen_cl = true;
        }
        _ => head.push_str(&format!("Content-Length: {}\r\n", body.len())),
    }
    let _ = seen_cl;
    head.push_str("\r\n");
    let mut out = head.into_bytes();
    out.extend_from_slice(&body);
    Ok(out)
}

#[derive(Default)]
struct Stats {
    execs: u64,
    peak_rss: u64,
    started: Option<Instant>,
    hist: BTreeMap<String, BTreeMap<String, u64>>,
}
static STATS: Mutex<Stats> = Mutex::new(Stats {
    execs: 0,
    peak_rss: 0,
    started: None,
    hist: BTreeMap::new(),
});

fn route_of(req: &[u8]) -> String {
    let t = String::from_utf8_lossy(&req[..req.len().min(2000)]).into_owned();
    let target = t.split(' ').nth(1).unwrap_or("");
    let path = target.split('?').next().unwrap_or("");
    if ROUTES.contains(&path) {
        path.to_string()
    } else if path.starts_with("/mcp") {
        "/mcp/*".into()
    } else {
        "(other)".into()
    }
}

/// Resident set of the server child, from /proc (the child is a child of
/// the thread that started it).
fn child_rss() -> Option<u64> {
    let mut pids = Vec::new();
    for t in std::fs::read_dir("/proc/self/task").ok()? {
        let p = t.ok()?.path().join("children");
        if let Ok(s) = std::fs::read_to_string(p) {
            pids.extend(s.split_whitespace().filter_map(|x| x.parse::<u32>().ok()));
        }
    }
    pids.into_iter()
        .filter_map(|p| {
            let s = std::fs::read_to_string(format!("/proc/{p}/statm")).ok()?;
            Some(s.split_whitespace().nth(1)?.parse::<u64>().ok()? * 4096)
        })
        .max()
}

fn dump(s: &Stats) {
    let path = std::env::var("HTTP_API_STATS")
        .unwrap_or_else(|_| format!("{}/http_api_stats.txt", std::env::temp_dir().display()));
    let secs = s.started.map_or(0.0, |t| t.elapsed().as_secs_f64());
    let mut o = format!(
        "execs {}\nseconds {secs:.0}\nexecs_per_s {:.1}\npeak_rss_mib {}\n",
        s.execs,
        s.execs as f64 / secs.max(1.0),
        s.peak_rss >> 20
    );
    for (route, h) in &s.hist {
        let h: Vec<String> = h.iter().map(|(k, v)| format!("{k}={v}")).collect();
        o.push_str(&format!("{route}\t{}\n", h.join(" ")));
    }
    let _ = std::fs::write(path, o);
}

fn show(req: &[u8]) -> String {
    let mut s = String::new();
    for &b in req.iter().take(3000) {
        match b {
            b'\r' => s.push_str("\\r"),
            b'\n' => s.push_str("\\n"),
            0x20..=0x7e => s.push(b as char),
            _ => s.push_str(&format!("\\x{b:02x}")),
        }
    }
    if req.len() > 3000 {
        s.push_str(&format!("... ({} bytes)", req.len()));
    }
    s
}

fuzz_target!(|data: &[u8]| {
    let raw = data.first().is_some_and(u8::is_ascii_uppercase);
    let input: Vec<u8> = if raw {
        data.to_vec()
    } else {
        match build(&mut Unstructured::new(data)) {
            Ok(r) => r,
            Err(_) => return,
        }
    };
    with_server(|srv| {
        let req = substitute(&input, &srv.key, srv.port);
        let t0 = Instant::now();
        let r = srv.request(&req);
        let took = t0.elapsed();
        let resp = match r {
            Ok(r) => r,
            Err(e) => panic!("{e}\nREQUEST: {}", show(&req)),
        };
        let status = resp.as_ref().map(|r| r.status);
        {
            let mut s = STATS.lock().unwrap_or_else(|e| e.into_inner());
            s.started.get_or_insert_with(Instant::now);
            s.execs += 1;
            let code = status.map_or("none".to_string(), |c| c.to_string());
            *s.hist
                .entry(route_of(&req))
                .or_default()
                .entry(code)
                .or_default() += 1;
            if s.execs % 25 == 0 {
                if let Some(rss) = child_rss() {
                    s.peak_rss = s.peak_rss.max(rss);
                }
            }
            if s.execs % 100 == 0 {
                dump(&s);
            }
        }
        if let Some(rss) = child_rss() {
            if rss > RSS_LIMIT {
                panic!("server RSS {} MiB\nREQUEST: {}", rss >> 20, show(&req));
            }
        }
        if took > SLOW {
            panic!("slow: {took:?}\nREQUEST: {}", show(&req));
        }
        if let Err(e) = http_api_check::check(&req, &srv.key, status) {
            panic!("{e}\nREQUEST: {}", show(&req));
        }
    });
});
