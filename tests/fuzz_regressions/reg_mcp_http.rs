// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/mcp_http.rs: POST /mcp on the real binary. The input's
//! first byte picks the mode: `{` or `[` send the bytes as a whole JSON-RPC
//! message or batch, `0xff` sends what follows verbatim (invalid UTF-8 and
//! all), anything else is "<tool>\n<arguments>" as one tools/call. A request
//! with no response head within the timeout is a hang: the fuzz target
//! reports it and carries on so the 900 s run completes, while `run` here
//! panics on it, so a regression test fails on the hang it replays.

use super::support::child;
use super::support::child::{arguments_json, split_tool_input};
use super::support::{Server, seeds, server};
use std::time::{Duration, Instant};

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

/// The head-timeout hang class of fuzz mcp_http: a `tools/call` whose
/// response head does not arrive within 5 s while the server is otherwise
/// healthy. A documented repeat loop over tools/call to all 8 tools: every
/// request must get its head within `child::header_timeout()` (5 s, see
/// fuzz/src/child.rs:80) or the test fails with the request and the child's
/// output. It is intermittent, so a run may end without a hang; then it
/// passes and says so.
#[test]
#[ignore = "fuzz mcp_http: intermittent 5 s head-timeout hang on tools/call (all 8 tools; server stays healthy); fix pending"]
fn tools_call_head_timeout_hang() {
    // Found by fuzz mcp_http (run of 901 s, 660,577 execs at 733 execs/s):
    // 77 hangs, about one per 8,600 execs (~ every 12 s), spread over
    // tools/call to all 8 tools of child::TOOLS — press_key, swipe, tap,
    // list_formats, take_screenshot, calibrate_camera, capture_debug and
    // type_text — with no tool or argument shape standing out.
    //
    // Observed behaviour (target report fuzz/fuzz_targets/mcp_http.rs:69):
    // "[mcp_http] HANG #n: no response head within 5 s to tools/call
    // <tool>". send_raw (fuzz/src/child.rs:188) times out waiting for
    // \r\n\r\n, yet the child neither exits nor prints "panicked" (check())
    // and answers the following GET /fuzz-probe (alive(),
    // fuzz/src/child.rs:413): one request stalls past the head timeout while
    // the server is otherwise fine, and the next exec succeeds. No crash,
    // no stack, nothing on the child's stderr — so the target reports and
    // continues (fuzz/fuzz_targets/mcp_http.rs:16).
    //
    // Not reproducible from any single request: the hangs were a timing
    // effect of the fuzz load, not of an input. This loop over the same
    // requests the target sends fails on the first request that waits
    // longer than the head timeout without one, but the hang is
    // intermittent and did not recur in:
    //   - 49,104 clean tools/call over 300 s (this loop), and
    //   - 64,416 mixed requests (the same tools/call plus raw POST bodies:
    //     invalid JSON, batches, deep nesting, invalid UTF-8, huge numbers)
    //     over 240 s
    // — against 77/660,577 execs (about 1 in 8,600) in the fuzz run, whose
    // corpus-driven payloads are weirder and ~4x faster. If it does not
    // reproduce, raise TAILVISION_FUZZ_STRESS_SECS and repeat
    // (`cargo test --test fuzz_regressions tools_call_head_timeout --
    // --ignored --nocapture`), or fuzz the target again.
    let mut srv = server("reg-mcp-http-hang");
    let secs: u64 = std::env::var("TAILVISION_FUZZ_STRESS_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    // Argument shapes seen to hang: any, from all 8 tools; rotate a few
    // plausible ones per call.
    const ARGUMENTS: [&str; 4] = [
        "{}",
        r#"{"x":400,"y":240}"#,
        r#"{"key":"a","modifiers":["ctrl"]}"#,
        r#""a""#,
    ];
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut calls: u64 = 0;
    while Instant::now() < deadline {
        for (i, tool) in child::TOOLS.iter().enumerate() {
            let arguments = ARGUMENTS[(calls as usize + i) % ARGUMENTS.len()];
            calls += 1;
            let start = Instant::now();
            match srv.tools_call(tool, arguments) {
                Ok(Some(_)) => {}
                Ok(None) => panic!(
                    "hang: tools/call {tool} arguments {arguments} (call {calls}) got no \
                     response head within {:?} (waited {:?}); the child neither exited nor \
                     panicked and answers the probe (else tools_call had returned Err) — \n--- child output ---\n{}",
                    child::header_timeout(),
                    start.elapsed(),
                    srv.output()
                ),
                Err(e) => panic!("call {calls}: tools/call {tool}: {e}"),
            }
        }
        if calls.is_multiple_of(4000) {
            let left = deadline.saturating_duration_since(Instant::now());
            eprintln!("{calls} tools/call sent, no hang yet ({left:?} left)");
        }
    }
    eprintln!(
        "no hang in {calls} tools/call over {secs} s: intermittent, repeat the run or \
         raise TAILVISION_FUZZ_STRESS_SECS"
    );
}

#[test]
fn seeds_pass() {
    let mut srv = server("reg-mcp-http");
    for (name, data) in seeds("mcp_http") {
        eprintln!("seed {name}");
        run(&mut srv, &data);
    }
}
