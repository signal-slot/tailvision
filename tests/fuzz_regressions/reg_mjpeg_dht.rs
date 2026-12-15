// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/mjpeg_dht.rs: ensure_dht never shrinks a frame.

use super::support::seeds;

pub fn run(data: &[u8]) {
    let out = crate::mjpeg::ensure_dht(data);
    assert!(
        out.len() >= data.len(),
        "ensure_dht shrank {} bytes to {}",
        data.len(),
        out.len()
    );
}

#[test]
fn seeds_pass() {
    for (name, data) in seeds("mjpeg_dht") {
        eprintln!("seed {name}");
        run(&data);
    }
}
