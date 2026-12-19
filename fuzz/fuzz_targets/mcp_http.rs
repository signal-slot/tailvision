// SPDX-License-Identifier: MIT
//! The /mcp endpoint of the real binary on loopback (see src/child.rs).
//! The input's first byte picks the mode:
//! - `{` or `[`: a whole JSON-RPC message or batch, sent as the POST body
//!   verbatim (any method, any id type, deep nesting, huge numbers);
//! - `0xff`: the bytes after it, sent as the POST body verbatim, so invalid
//!   UTF-8 and truncated JSON get in too;
//! - anything else: "<tool>\n<arguments>" as one tools/call, an unknown tool
//!   name picking one of the 8 by the first byte.
//! One MCP session is kept and initialised once; it is re-initialised when
//! the server has dropped it (404).
//!
//! Failures that end the run (and their libFuzzer artifact): the child
//! exited, its stderr holds "panicked" (src/child.rs), the server stopped
//! answering, or the child's RSS passed 512 MiB (unbounded growth, e.g. a
//! per-session or per-request cache). A request with no response head
//! within 5 s is a hang: it is reported in full — the input, the request
//! before it, the child's recent output — and the run continues, because a
//! hang that does not repeat must not cut the 900 s short (the probe of
//! src/child.rs still ends the run when the server is gone for good).
//! Tool calls fail by design (no camera or gadget); only panics, hangs,
//! crashes and memory growth count.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::child::{arguments_json, split_tool_input, Server};
use tailvision_fuzz::with_server;

/// The child's RSS past this many KiB is unbounded growth.
const RSS_LIMIT_KIB: u64 = 512 * 1024;

/// Hangs printed in full; the rest are only counted.
const HANG_REPORT_LIMIT: u64 = 20;

/// VmRSS of /proc/<pid>/status in KiB; None when the child is gone.
fn rss_kib(pid: u32) -> Option<u64> {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))?
        .split_whitespace()
        .next()
        .and_then(|v| v.parse().ok())
}

/// What the previous exec sent: a hang report names it, so a delay caused
/// by the request before can be told from one caused by this input.
static PREV: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn set_prev(what: String) {
    *PREV.lock().unwrap_or_else(|e| e.into_inner()) = Some(what);
}

/// The hangs of this run, counted.
static HANGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A request that got no response head within the 5 s timeout: report it in
/// full and carry on (see the module comment).
fn note_hang(srv: &Server, input: &[u8], what: &str) {
    let n = HANGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if n > HANG_REPORT_LIMIT {
        return;
    }
    let prev = PREV
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| "(none, the run had just started)".to_string());
    eprintln!(
        "[mcp_http] HANG #{n}: no response head within 5 s {what}\n\
         input: {input:?}\nprevious exec sent: {prev}\n\
         --- child output ---\n{}",
        srv.output()
    );
}

/// A POST /mcp body: on the current session, retried once with a fresh one
/// when the server has dropped it. No response head within the 5 s timeout
/// is a hang: reported, and the run continues.
fn post(srv: &mut Server, input: &[u8], body: &[u8]) {
    set_prev(format!(
        "POST /mcp ({} bytes): {:?}",
        body.len(),
        String::from_utf8_lossy(body)
    ));
    if let Err(e) = srv.ensure_session() {
        panic!("{e}");
    }
    let r = match srv.mcp_post(body) {
        Err(e) => panic!("{e}"),
        Ok(None) => {
            note_hang(srv, input, "to a POST /mcp");
            return;
        }
        Ok(Some(r)) => r,
    };
    if r.status == 404 {
        // The server dropped the session: re-initialise and send once more.
        if let Err(e) = srv.mcp_init() {
            panic!("{e}");
        }
        match srv.mcp_post(body) {
            Err(e) => panic!("{e}"),
            Ok(None) => note_hang(srv, input, "to a POST /mcp after re-initialising"),
            Ok(Some(_)) => {}
        }
    }
}

fuzz_target!(|data: &[u8]| {
    with_server(|srv| {
        // The child's RSS: checked every 16 execs, printed every 64 (the
        // first and last lines give the start and end of a run).
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n % 16 == 0 {
            if let Some(kib) = rss_kib(srv.pid()) {
                if kib > RSS_LIMIT_KIB {
                    panic!("child RSS {kib} KiB past the 512 MiB limit");
                }
                if n % 64 == 0 {
                    let hangs = HANGS.load(std::sync::atomic::Ordering::Relaxed);
                    eprintln!(
                        "[mcp_http] exec {n}: child RSS {kib} KiB, hangs {hangs}"
                    );
                }
            }
        }
        match data.first() {
            Some(0xff) => post(srv, data, &data[1..]),
            Some(b'{') | Some(b'[') => post(srv, data, data),
            _ => {
                let (tool, rest) = split_tool_input(data);
                let arguments = arguments_json(&rest);
                set_prev(format!("tools/call {tool} arguments: {arguments}"));
                match srv.tools_call(tool, &arguments) {
                    Err(e) => panic!("{e}"),
                    Ok(None) => note_hang(srv, data, &format!("to tools/call {tool}")),
                    Ok(Some(_)) => {}
                }
            }
        }
    });
});