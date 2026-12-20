// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/mjpeg_dht.rs: ensure_dht returns the input unchanged, or
//! the input with one DHT segment inserted right before an SOS marker.

use super::support::seeds;

pub fn run(data: &[u8]) {
    let out = crate::mjpeg::ensure_dht(data);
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
    let k = data
        .iter()
        .zip(out.iter())
        .position(|(a, b)| a != b)
        .unwrap_or(data.len());
    let ok = (0..=k.min(data.len())).rev().any(|at| {
        data[..at] == out[..at]
            && data[at..] == out[at + n..]
            && out[at..].starts_with(&[0xFF, 0xC4])
            && data[at..].starts_with(&[0xFF, 0xDA])
            && n >= 4
            && u16::from_be_bytes([out[at + 2], out[at + 3]]) as usize == n - 2
    });
    assert!(ok, "output is not the input plus one DHT before an SOS");
    assert_eq!(
        crate::mjpeg::ensure_dht(&out),
        out,
        "ensure_dht is not idempotent"
    );
}

#[test]
fn seeds_pass() {
    for (name, data) in seeds("mjpeg_dht") {
        eprintln!("seed {name}");
        run(&data);
    }
}

#[test]
fn inserted_before_sos() {
    run(b"\xff\xd8\xff\xe0\x00\x04ab\xff\xdb\x00\x03\x00\xff\xc0\x00\x02\xff\xda\x00\x02\x12\x34\xff\xd9");
    run(b"\xff\xd8\xff\xe0\x00\x04ab\xff\xc4\x00\x02\xff\xda\x00\x02\x12\x34\xff\xd9");
}
