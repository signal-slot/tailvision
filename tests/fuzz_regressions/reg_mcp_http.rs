// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/mcp_http.rs: tools/call on the real binary's /mcp.
//! Input: "<tool>\n<arguments>".

use super::support::child::{arguments_json, split_tool_input};
use super::support::{Server, seeds, server};

pub fn run(srv: &mut Server, data: &[u8]) {
    let (tool, rest) = split_tool_input(data);
    let arguments = arguments_json(&rest);
    if let Err(e) = srv.tools_call(tool, &arguments) {
        panic!("{e}");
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
