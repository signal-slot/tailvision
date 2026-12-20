// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/mcp_http.rs: POST /mcp on the real binary. The input's
//! first byte picks the mode: `{` or `[` send the bytes as a whole JSON-RPC
//! message or batch, `0xff` sends what follows verbatim (invalid UTF-8 and
//! all), anything else is "<tool>\n<arguments>" as one tools/call. A request
//! with no response head within the timeout is a hang: the fuzz target
//! reports it and carries on so the 900 s run completes, while `run` here
//! panics on it, so a regression test fails on the hang it replays.
//!
//! Verdict on the transient head timeouts: not reproducible, no finding.
//! The 900 s run (commit c7fb9be: 901 s, 660,577 execs at 733 execs/s) logged
//! 77 "hangs" (one per ~8,600 execs), each a 5 s head timeout on one request
//! while the child neither exited nor panicked and answered the next probe.
//! No crash count was recorded beyond that, and the timing inputs were not
//! saved (no fuzz/artifacts), so the replay used the 20 seeds of
//! fuzz/seeds/mcp_http plus 8-tool tools/call loops. Counts, host only:
//! - 20 replays of the seeds, each against a fresh server: 0 timeouts;
//! - 5 more under load (16 busy loops on 8 cores): 0 timeouts;
//! - 24,112 tools/call (all 8 tools, 4 argument shapes) over 120 s under the
//!   same load: 0 timeouts, 0 slow heads past 5 s;
//! - earlier loops (49,104 + 64,416 requests): 0 timeouts.
//!
//! Load while the fuzzer runs is the likely cause; nothing points at an
//! input. No test is kept for it. Re-open it only if a fuzz run records a
//! timeout with its input.

use super::support::child;
use super::support::child::{arguments_json, split_tool_input};
use super::support::{Server, seeds, server};

/// Mirrors `post` in the target: on the session, retried once with a fresh
/// one on 404; no response head within the timeout is a hang.
fn post(srv: &mut Server, body: &[u8]) {
    if let Err(e) = srv.ensure_session() {
        panic!("{e}");
    }
    let r = match srv.mcp_post(body) {
        Err(e) => panic!("{e}"),
        Ok(None) => panic!(
            "hang: no response head within {:?} to a {}-byte POST /mcp: {:?}",
            child::header_timeout(),
            body.len(),
            String::from_utf8_lossy(body)
        ),
        Ok(Some(r)) => r,
    };
    if r.status == 404 {
        if let Err(e) = srv.mcp_init() {
            panic!("{e}");
        }
        match srv.mcp_post(body) {
            Err(e) => panic!("{e}"),
            Ok(None) => panic!(
                "hang: no response head within {:?} to a {}-byte POST /mcp after re-initialising",
                child::header_timeout(),
                body.len()
            ),
            Ok(Some(_)) => {}
        }
    }
}

pub fn run(srv: &mut Server, data: &[u8]) {
    match data.first() {
        Some(0xff) => post(srv, &data[1..]),
        Some(b'{') | Some(b'[') => post(srv, data),
        _ => {
            let (tool, rest) = split_tool_input(data);
            let arguments = arguments_json(&rest);
            match srv.tools_call(tool, &arguments) {
                Err(e) => panic!("{e}"),
                Ok(None) => panic!(
                    "hang: no response head within {:?} to tools/call {tool}",
                    child::header_timeout()
                ),
                Ok(Some(_)) => {}
            }
        }
    }
}

#[test]
fn seeds_pass() {
    let mut srv = server("reg-mcp-http");
    for (name, data) in seeds("mcp_http") {
        eprintln!("seed {name}");
        run(&mut srv, &data);
    }
}
