// SPDX-License-Identifier: MIT
//! mp4_probe::probe on arbitrary files, and a round trip through the real
//! writer (mp4::Mp4Writer). Byte 0: bit 0 clear = probe `data[1..]` as a
//! file; set = round trip, the rest of the input are parameters of a
//! baseline-profile stream (see `round_trip`).
//! Checks: no panic, no hang, no memory beyond the moov limit; an Ok
//! `Mp4Info` is sane (finite, bounded by the file length); the round trip
//! reads back what the writer reported.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::mp4::{Mp4Writer, probe};

/// The one file of this process, reused for every input.
fn scratch(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "tv-fuzz-mp4-{}-{tag}-{:?}.mp4",
        std::process::id(),
        std::thread::current().id()
    ))
}

fn sane(info: &tailvision_fuzz::api::mp4::ProbeInfo, len: u64) {
    assert!(info.duration_s.is_finite() && info.duration_s >= 0.0);
    assert!(info.avg_fps.is_finite() && info.avg_fps >= 0.0);
    assert!(info.min_frame_delta_s.is_finite() && info.min_frame_delta_s >= 0.0);
    assert!(info.max_frame_delta_s.is_finite() && info.max_frame_delta_s >= 0.0);
    assert!(info.timescale > 0);
    assert!(info.width <= 65535 && info.height <= 65535);
    assert!(info.tkhd_width <= 65535 && info.tkhd_height <= 65535);
    if info.sample_count > 0 {
        assert!(info.min_frame_delta_s <= info.max_frame_delta_s);
    } else {
        assert_eq!((info.min_frame_delta_s, info.max_frame_delta_s), (0.0, 0.0));
    }
    // Entry tables cannot be longer than the file.
    assert!(u64::from(info.chunk_count) * 4 <= len, "chunk_count");
    assert!(
        u64::from(info.keyframe_count) <= u64::from(info.sample_count)
            || u64::from(info.keyframe_count) * 4 <= len,
        "keyframe_count"
    );
    assert!(info.codec.chars().count() == 4);
}

/// `w_mbs-1, h_mbs-1, n-1`, then per frame: flags (bit 0 = IDR), pts step
/// (u16 BE, microseconds * 16), payload length (byte).
fn round_trip(p: &[u8]) {
    if p.len() < 3 {
        return;
    }
    let (w_mbs, h_mbs) = (u32::from(p[0] % 64) + 1, u32::from(p[1] % 64) + 1);
    let n = usize::from(p[2] % 32) + 1;
    let mut rest = &p[3..];
    let path = scratch("rt");
    let Ok(mut w) = Mp4Writer::create(&path) else {
        return;
    };
    let (mut pts, mut accepted, mut idrs) = (0u64, 0u32, 0u32);
    for i in 0..n {
        let Some((f, r)) = rest.split_first_chunk::<4>() else {
            break;
        };
        rest = r;
        let idr = f[0] & 1 == 1 || i == 0;
        pts += u64::from(u16::from_be_bytes([f[1], f[2]])) * 16;
        let mut au = vec![0, 0, 0, 1, 0x67];
        au.extend(baseline_sps(w_mbs, h_mbs));
        au.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80]);
        au.extend_from_slice(&[0, 0, 0, 1, if idr { 0x65 } else { 0x41 }]);
        au.extend((0..usize::from(f[3])).map(|k| (k as u8) | 0x10));
        // Sample 0 is an IDR with parameter sets, so it is always kept.
        if w.write_access_unit(&au, pts).is_err() {
            return;
        }
        accepted += 1;
        idrs += u32::from(idr);
    }
    let Ok(info) = w.finish() else {
        return;
    };
    let got = probe(&path).expect("probe of a file the writer finished");
    let len = std::fs::metadata(&path).unwrap().len();
    sane(&got, len);
    assert_eq!(len, info.bytes);
    assert_eq!((got.width, got.height), (info.width, info.height));
    assert_eq!((got.width, got.height), (w_mbs * 16, h_mbs * 16));
    assert_eq!(got.sample_count, info.frames);
    assert_eq!(got.sample_count, accepted);
    assert_eq!(got.keyframe_count, idrs);
    assert_eq!(got.codec, "avc1");
    assert_eq!(got.timescale, 90_000);
    assert!(got.co64 && got.chunk_count == 1);
    let us = got.duration_s * 1e6;
    assert!(
        (us - info.duration_us as f64).abs() <= 1.0,
        "duration {us} vs {}",
        info.duration_us
    );
}

/// Baseline SPS payload (after the NAL header byte) for a frame of
/// `w` x `h` macroblocks, no cropping, no VUI.
fn baseline_sps(w: u32, h: u32) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    fn put(v: u32, n: u32, bits: &mut Vec<bool>) {
        for i in (0..n).rev() {
            bits.push((v >> i) & 1 == 1);
        }
    }
    fn ue(v: u32, bits: &mut Vec<bool>) {
        let x = u64::from(v) + 1;
        let len = 64 - x.leading_zeros();
        for _ in 0..len - 1 {
            bits.push(false);
        }
        for i in (0..len).rev() {
            bits.push((x >> i) & 1 == 1);
        }
    }
    put(66, 8, &mut bits);
    put(0xc0, 8, &mut bits);
    put(31, 8, &mut bits);
    ue(0, &mut bits); // id
    ue(0, &mut bits); // log2_max_frame_num
    ue(2, &mut bits); // poc type 2
    ue(1, &mut bits); // refs
    bits.push(false);
    ue(w - 1, &mut bits);
    ue(h - 1, &mut bits);
    bits.push(true); // frame_mbs_only
    bits.push(true); // direct 8x8
    bits.push(false); // no cropping
    bits.push(false); // no VUI
    bits.push(true); // stop bit
    let mut out = Vec::new();
    for c in bits.chunks(8) {
        let mut b = 0u8;
        for (i, &x) in c.iter().enumerate() {
            b |= u8::from(x) << (7 - i);
        }
        out.push(b);
    }
    // Emulation prevention.
    let mut esc = Vec::new();
    let mut zeros = 0;
    for b in out {
        if zeros >= 2 && b <= 3 {
            esc.push(3);
            zeros = 0;
        }
        esc.push(b);
        zeros = if b == 0 { zeros + 1 } else { 0 };
    }
    esc
}

fn run(data: &[u8]) {
    let Some((&mode, rest)) = data.split_first() else {
        return;
    };
    if mode & 1 == 1 {
        return round_trip(rest);
    }
    let path = scratch("raw");
    std::fs::write(&path, rest).expect("write scratch file");
    if let Ok(info) = probe(&path) {
        sane(&info, rest.len() as u64);
    }
}

fuzz_target!(|data: &[u8]| run(data));
