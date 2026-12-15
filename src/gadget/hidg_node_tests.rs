// SPDX-License-Identifier: MIT
//! Tests for the `dev` file parsing and dev_t decoding behind `hidg_node`.

use super::{dev_major_minor, parse_dev_file};
use std::os::unix::fs::MetadataExt;

fn makedev(ma: u64, mi: u64) -> u64 {
    ((ma & 0xffff_f000) << 32) | ((ma & 0xfff) << 8) | ((mi & 0xffff_ff00) << 12) | (mi & 0xff)
}

#[test]
fn parse_accepts_valid() {
    assert_eq!(parse_dev_file("236:0\n").unwrap(), (236, 0));
    assert_eq!(parse_dev_file("511:1048575").unwrap(), (511, 1048575));
}

#[test]
fn parse_rejects_invalid() {
    for s in ["", "236", "a:b", "1:2:3", ":", "1:", ":1", "-1:2"] {
        assert!(parse_dev_file(s).is_err(), "{s:?} must be rejected");
    }
}

#[test]
fn decode_round_trips_makedev() {
    for (ma, mi) in [
        (0, 0),
        (236, 0),
        (4095, 255),
        (4096, 256),
        (0xfffff, 0xfffff),
    ] {
        assert_eq!(dev_major_minor(makedev(ma, mi)), (ma, mi), "{ma}:{mi}");
    }
}

#[test]
fn decode_matches_libc() {
    for (ma, mi) in [
        (0, 0),
        (236, 0),
        (4095, 255),
        (4096, 256),
        (0xfffff, 0xfffff),
    ] {
        let rdev = makedev(ma, mi);
        assert_eq!(
            dev_major_minor(rdev),
            (
                libc::major(rdev as libc::dev_t) as u64,
                libc::minor(rdev as libc::dev_t) as u64
            )
        );
    }
}

#[test]
fn decode_dev_null() {
    let rdev = std::fs::metadata("/dev/null").unwrap().rdev();
    assert_eq!(dev_major_minor(rdev), (1, 3));
}
