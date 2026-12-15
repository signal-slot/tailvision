// SPDX-License-Identifier: MIT
//! mjpeg::ensure_dht on arbitrary bytes: no panic, and the output is never
//! shorter than the input (it is the input, or the input with tables added).
#![no_main]

use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::ensure_dht;

fuzz_target!(|data: &[u8]| {
    let out = ensure_dht(data);
    assert!(
        out.len() >= data.len(),
        "ensure_dht shrank {} bytes to {}",
        data.len(),
        out.len()
    );
});
