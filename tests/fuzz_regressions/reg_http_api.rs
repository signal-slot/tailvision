// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/http_api.rs: raw requests to the real binary's router,
//! `$KEY` and `$PORT` substituted. Also checks the status of a request
//! without the key (http_api_check.rs, shared with the target).

use std::time::Duration;

use super::support::child::{header_timeout, send_raw, substitute};
use super::support::{Server, seeds, server};

#[path = "http_api_check.rs"]
mod http_api_check;

pub fn run(srv: &mut Server, data: &[u8]) {
    let req = substitute(data, &srv.key, srv.port);
    match srv.request(&req) {
        Err(e) => panic!("{e}"),
        Ok(r) => {
            if let Err(e) = http_api_check::check(&req, &srv.key, r.map(|r| r.status)) {
                panic!("{e}");
            }
        }
    }
}

#[test]
fn seeds_pass() {
    let mut srv = server("reg-http-api");
    for (name, data) in seeds("http_api") {
        eprintln!("seed {name}");
        run(&mut srv, &data);
    }
}

/// Headers a proxy would add (or an attacker would forge) do not change the
/// peer's class: from loopback the setup page and the API stay closed, and
/// `/mcp` and the JPEGs stay behind the key.
#[test]
fn forged_headers_do_not_open_the_gate() {
    let mut srv = server("reg-http-api-forged");
    let forged = "Host: 10.42.0.1\r\nOrigin: http://10.42.0.1\r\nX-Forwarded-For: 10.42.0.2\r\n\
                  Forwarded: for=100.64.0.1;host=10.42.0.1\r\nX-Real-IP: 100.100.100.100\r\n";
    for (method, path, expect) in [
        ("GET", "/", 403),
        ("GET", "/api/state", 403),
        ("POST", "/api/cancel", 415),
        ("GET", "/mcp", 401),
        ("GET", "/shot.jpg", 401),
        ("GET", "/shot.jpg?key=wrong", 401),
    ] {
        let req = format!(
            "{method} {path} HTTP/1.1\r\n{forged}Connection: close\r\nContent-Length: 0\r\n\r\n"
        );
        let r = srv.request(req.as_bytes()).unwrap().expect("an answer");
        assert_eq!(r.status, expect, "{method} {path}");
        run(&mut srv, req.as_bytes());
    }
    // With a JSON content type the 415 gives way to the gate's 403.
    let req = b"POST /api/hostname HTTP/1.1\r\nHost: 10.42.0.1\r\nX-Forwarded-For: 10.42.0.2\r\n\
                Content-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
    assert_eq!(srv.request(req).unwrap().unwrap().status, 403);
}

/// http_api finding (900 s run, crash-3cb8d777…): a Host whose port is not a
/// number is not one of the unit's names, so the Host gate answers 421 before
/// the key gate would answer 403. The check expected 403; it now accepts 421
/// for a single Host header. Not a defect in src/web.rs (the gate is the
/// DNS-rebinding defence, plan #491 area); the test pins the behaviour.
#[test]
fn malformed_host_gets_421_not_403() {
    let mut srv = server("reg-http-api-host421");
    let req: &[u8] = b"GET / HTTP/1.1\r\nHost: 127.0.0.1:content-length:on: close\r\n\r\n";
    // A name that is none of the cheap matches waits for the server's probes
    // (`hostname`, `tailscale status`, `wpa_cli`, ...), which run programs.
    // On a slow board (LicheeRV C906) they take longer than `request`'s 300 ms
    // grace, after which it half-closes the connection and hyper drops it
    // unanswered. So: no grace, and a generous wait for the answer.
    let wait = header_timeout().max(Duration::from_secs(60));
    let resp = send_raw(srv.port, req, wait, None).expect("an answer to the Host gate");
    srv.check().unwrap();
    assert_eq!(resp.status, 421);
    if let Err(e) = http_api_check::check(req, &srv.key, Some(resp.status)) {
        panic!("{e}");
    }
}
