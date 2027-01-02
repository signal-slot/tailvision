// SPDX-License-Identifier: MIT
//! Regression tests for what the fuzz targets in fuzz/ found (docs/fuzzing.md).
//!
//! This test crate include!s src/main.rs, so it is a second copy of the
//! tailvision crate with this file as its root: the private parsers
//! (netmgr::wpa::parse_conf, the MCP *Params structs, ...) are reachable
//! from the submodules, one per fuzz target. Each submodule's `run` makes
//! the same calls as its fuzz target, and its first test feeds the target's
//! seed corpus (fuzz/seeds/<target>/) through it. A minimised finding
//! becomes one more `#[test]` calling `run` with the input bytes.
//! The unit tests of src/ compile and run again in this crate.
#![allow(dead_code, unused)]

include!("../src/main.rs");

#[path = "fuzz_regressions/support.rs"]
mod support;

#[path = "fuzz_regressions/reg_config_load.rs"]
mod reg_config_load;
#[path = "fuzz_regressions/reg_http_api.rs"]
mod reg_http_api;
#[path = "fuzz_regressions/reg_mcp_args.rs"]
mod reg_mcp_args;
#[path = "fuzz_regressions/reg_mcp_http.rs"]
mod reg_mcp_http;
#[path = "fuzz_regressions/reg_mjpeg_dht.rs"]
mod reg_mjpeg_dht;
#[path = "fuzz_regressions/reg_mp4_probe.rs"]
mod reg_mp4_probe;
#[path = "fuzz_regressions/reg_screen_detect.rs"]
mod reg_screen_detect;
#[path = "fuzz_regressions/reg_tvr1.rs"]
mod reg_tvr1;
#[path = "fuzz_regressions/reg_wpa_parse.rs"]
mod reg_wpa_parse;
