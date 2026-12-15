// SPDX-License-Identifier: MIT
//! The /mcp endpoint of the real binary on loopback (see src/child.rs).
//! Input: "<tool>\n<arguments>"; an unknown tool name picks one by its
//! first byte. Arguments that are JSON go into the tools/call body verbatim,
//! anything else as a JSON string. Fails when the server exits, panics or
//! stops answering.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::child::{arguments_json, split_tool_input};
use tailvision_fuzz::with_server;

fuzz_target!(|data: &[u8]| {
    let (tool, rest) = split_tool_input(data);
    let arguments = arguments_json(&rest);
    with_server(|srv| {
        if let Err(e) = srv.tools_call(tool, &arguments) {
            panic!("{e}");
        }
    });
});
