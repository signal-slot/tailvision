// SPDX-License-Identifier: MIT
//! mjpeg::ensure_dht on arbitrary bytes: no panic, and the output is either
//! the input unchanged, or the input with one DHT segment inserted right
//! before an SOS marker (every other byte unchanged, in order).
#![no_main]

use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::ensure_dht;

fuzz_target!(|data: &[u8]| {
    let out = ensure_dht(data);
    if out == data {
        return;
    }
    assert!(
        out.len() > data.len(),
        "ensure_dht changed {} bytes without growing ({} bytes out)",
        data.len(),
        out.len()
    );
    let n = out.len() - data.len();
    // The insertion point is the first byte where the two differ or the end.
    let k = data
        .iter()
        .zip(out.iter())
        .position(|(a, b)| a != b)
        .unwrap_or(data.len());
    // Equal bytes may continue into the segment, so look for the real point:
    // the SOS marker the tables were put in front of.
    let ok = (0..=k.min(data.len())).rev().any(|at| {
        data[..at] == out[..at]
            && data[at..] == out[at + n..]
            && out[at..].starts_with(&[0xFF, 0xC4])
            && data[at..].starts_with(&[0xFF, 0xDA])
            && n >= 4
            && u16::from_be_bytes([out[at + 2], out[at + 3]]) as usize == n - 2
    });
    assert!(ok, "output is not the input plus one DHT before an SOS");
    // Once tables are present, a second pass must leave the frame alone.
    assert_eq!(ensure_dht(&out), out, "ensure_dht is not idempotent");
});
