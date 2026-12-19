// SPDX-License-Identifier: MIT
//! Edge-case tests for the minimal MP4 box reader (`src/mp4_probe.rs`).
//!
//! Everything is built in memory: no fixtures, no ffmpeg, no fuzz loops.
//! Each test writes one small file to the temp dir and probes it; a `Tmp`
//! guard removes the file again.

#[path = "../src/mp4_probe.rs"]
mod mp4_probe;

use mp4_probe::probe;
use std::path::PathBuf;

// ---------- builders ----------

fn bx(t: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(t);
    v.extend_from_slice(body);
    v
}

fn u32s(xs: &[u32]) -> Vec<u8> {
    xs.iter().flat_map(|u| u.to_be_bytes()).collect()
}

fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
    parts.concat()
}

/// A valid file `ftyp + mdat + moov` with one 640x480 video track whose
/// `stts` is the given (count, delta) runs at timescale 1000. `codec` is the
/// sample-entry fourcc; `with_avcc` adds an `avcC` child (required for avc1).
fn build(stts_runs: &[(u32, u32)], codec: &[u8; 4], with_avcc: bool) -> Vec<u8> {
    let total: u32 = stts_runs.iter().map(|r| r.0 * r.1).sum();
    let count: u32 = stts_runs.iter().map(|r| r.0).sum();

    let mut tkhd = vec![0u8; 84];
    tkhd[76..80].copy_from_slice(&(640u32 << 16).to_be_bytes());
    tkhd[80..84].copy_from_slice(&(480u32 << 16).to_be_bytes());
    let mut mdhd = vec![0u8; 20];
    mdhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mdhd[16..20].copy_from_slice(&total.to_be_bytes());
    let mut hdlr = vec![0u8; 8];
    hdlr.extend_from_slice(b"vide");
    let mut entry = vec![0u8; 78];
    entry[24..26].copy_from_slice(&640u16.to_be_bytes());
    entry[26..28].copy_from_slice(&480u16.to_be_bytes());
    if with_avcc {
        entry.extend(bx(b"avcC", &[1, 66, 0xC0, 31, 0xFF, 0xE0, 0]));
    }

    let stsd = bx(b"stsd", &cat(&[u32s(&[0, 1]), bx(codec, &entry)]));
    let mut stts = u32s(&[0, stts_runs.len() as u32]);
    for r in stts_runs {
        stts.extend(u32s(&[r.0, r.1]));
    }
    let stbl = bx(
        b"stbl",
        &cat(&[
            stsd,
            bx(b"stts", &stts),
            bx(b"stsz", &u32s(&[0, 100, count])),
            bx(b"stco", &u32s(&[0, 0])),
        ]),
    );
    let mdia = bx(
        b"mdia",
        &cat(&[bx(b"mdhd", &mdhd), bx(b"hdlr", &hdlr), bx(b"minf", &stbl)]),
    );
    let trak = bx(b"trak", &cat(&[bx(b"tkhd", &tkhd), mdia]));
    let moov = bx(b"moov", &trak);
    cat(&[bx(b"ftyp", b"isom"), bx(b"mdat", &[7u8; 32]), moov])
}

/// The default valid file: 60 samples of 50 ms = 3 s at 20 fps, avc1.
fn avc() -> Vec<u8> {
    build(&[(60, 50)], b"avc1", true)
}

/// Offset of the fourcc `t` in `b`, or panic (only used on our own files).
fn at(b: &[u8], t: &[u8; 4]) -> usize {
    b.windows(4).position(|w| w == t).expect("fourcc present")
}

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

fn tmp(name: &str, bytes: &[u8]) -> Tmp {
    let p = std::env::temp_dir().join(format!("mp4edge-{}-{name}.mp4", std::process::id()));
    std::fs::write(&p, bytes).unwrap();
    Tmp(p)
}

// ---------- tests ----------

#[test]
fn cfr_file_is_reported_correctly() {
    let f = tmp("cfr", &avc());
    let i = probe(&f.0).unwrap();
    assert_eq!(i.codec, "avc1");
    assert_eq!((i.width, i.height), (640, 480));
    assert_eq!((i.tkhd_width, i.tkhd_height), (640, 480));
    assert_eq!(i.timescale, 1000);
    assert_eq!(i.sample_count, 60);
    assert!((i.duration_s - 3.0).abs() < 1e-9, "{}", i.duration_s);
    assert!((i.avg_fps - 20.0).abs() < 1e-9, "{}", i.avg_fps);
    assert!((i.min_frame_delta_s - 0.05).abs() < 1e-9);
    assert!((i.max_frame_delta_s - 0.05).abs() < 1e-9);
    assert_eq!(i.keyframe_count, 60); // no stss: every sample is a keyframe
    assert_eq!((i.avc_profile, i.avc_compat, i.avc_level), (66, 0xC0, 31));
    assert_eq!(i.chunk_count, 0);
    assert!(!i.co64);
}

#[test]
fn vfr_stts_gives_right_count_and_average_fps() {
    // 10x50ms + 1x100ms + 9x50ms = 20 samples over 1.05 s.
    let f = tmp("vfr", &build(&[(10, 50), (1, 100), (9, 50)], b"avc1", true));
    let i = probe(&f.0).unwrap();
    assert_eq!(i.sample_count, 20);
    assert!((i.duration_s - 1.05).abs() < 1e-9);
    assert!((i.avg_fps - 20.0 / 1.05).abs() < 1e-9, "{}", i.avg_fps);
    assert!((i.min_frame_delta_s - 0.05).abs() < 1e-9);
    assert!((i.max_frame_delta_s - 0.1).abs() < 1e-9);
}

#[test]
fn zero_sample_track_is_bounded_not_a_panic() {
    let f = tmp("zero", &build(&[(0, 0)], b"avc1", true));
    let i = probe(&f.0).unwrap();
    assert_eq!(i.sample_count, 0);
    assert_eq!(i.avg_fps, 0.0);
    assert_eq!(i.keyframe_count, 0);
    assert_eq!(i.min_frame_delta_s, 0.0);
}

#[test]
fn truncated_files_error_without_panicking() {
    let full = avc();
    let len = full.len();
    for cut in [0, 4, 8, 12, len / 3, len / 2, len - 8, len - 1] {
        let f = tmp(&format!("cut{cut}"), &full[..cut]);
        assert!(probe(&f.0).is_err(), "truncation at {cut} accepted");
    }
    // Every truncation of the file must error or succeed, never panic.
    for cut in 0..len {
        let f = tmp("sweep", &full[..cut]);
        let _ = probe(&f.0);
    }
}

#[test]
fn size_zero_box_extends_to_end_of_file() {
    // ftyp + moov + an mdat whose size field is 0 ("to end of file").
    let m = avc();
    let moov = m[at(&m, b"moov") - 4..].to_vec();
    let mut v = cat(&[bx(b"ftyp", b"isom"), moov]);
    v.extend_from_slice(&[0, 0, 0, 0]);
    v.extend_from_slice(b"mdat");
    v.extend_from_slice(&[1u8; 16]);
    let f = tmp("eof", &v);
    assert_eq!(probe(&f.0).unwrap().sample_count, 60);
    // A size-0 mdat in the middle swallows the moov: plainly "no moov".
    let m2 = avc();
    let mid = at(&m2, b"mdat");
    let mut v2 = m2.clone();
    v2[mid - 4..mid].copy_from_slice(&0u32.to_be_bytes());
    let f2 = tmp("eof-mid", &v2);
    assert!(probe(&f2.0).unwrap_err().contains("no moov"));
}

#[test]
fn largesize_box_is_read_or_cleanly_rejected() {
    // ftyp + moov + a 64-bit largesize mdat of exactly the right size.
    let m = avc();
    let moov = m[at(&m, b"moov") - 4..].to_vec();
    let mut v = cat(&[bx(b"ftyp", b"isom"), moov]);
    v.extend_from_slice(&1u32.to_be_bytes());
    v.extend_from_slice(b"mdat");
    v.extend_from_slice(&32u64.to_be_bytes()); // 16 header + 16 payload
    v.extend_from_slice(&[1u8; 16]);
    let f = tmp("largesize", &v);
    assert_eq!(probe(&f.0).unwrap().sample_count, 60);
    // A largesize beyond the file is an error, not an allocation.
    let mut v2 = cat(&[bx(b"ftyp", b"isom")]);
    v2.extend_from_slice(&1u32.to_be_bytes());
    v2.extend_from_slice(b"mdat");
    v2.extend_from_slice(&u64::MAX.to_be_bytes());
    let f2 = tmp("largemax", &v2);
    assert!(probe(&f2.0).unwrap_err().contains("exceeds"));
}

#[test]
fn box_size_smaller_than_header_is_rejected() {
    let mut v = avc();
    let moov = at(&v, b"moov");
    v[moov - 4..moov].copy_from_slice(&4u32.to_be_bytes());
    let f = tmp("small", &v);
    assert!(probe(&f.0).unwrap_err().contains("smaller"));
    // Size 7 (< 8, even before the fourcc check) behaves the same.
    let mut v2 = avc();
    let mdat = at(&v2, b"mdat");
    v2[mdat - 4..mdat].copy_from_slice(&7u32.to_be_bytes());
    let f2 = tmp("small2", &v2);
    assert!(probe(&f2.0).unwrap_err().contains("smaller"));
}

#[test]
fn box_larger_than_file_or_parent_is_rejected_without_allocating() {
    // moov claiming 2 GB in a tiny file: rejected by the size check.
    let mut v = avc();
    let moov = at(&v, b"moov");
    v[moov - 4..moov].copy_from_slice(&0x7fff_ffffu32.to_be_bytes());
    let f = tmp("bigmoov", &v);
    assert!(probe(&f.0).unwrap_err().contains("exceeds"));
    // A trak claiming 1 MB inside a moov that is far smaller: also rejected,
    // and the reader never tries to allocate the claimed size.
    let mut v2 = avc();
    let trak = at(&v2, b"trak");
    v2[trak - 4..trak].copy_from_slice(&0x0010_0000u32.to_be_bytes());
    let f2 = tmp("bigtrak", &v2);
    let e = probe(&f2.0).unwrap_err();
    assert!(e.contains("exceeds"), "{e}");
}

#[test]
fn huge_entry_counts_are_bounded() {
    // stts with an entry count of u32::MAX in a tiny box (the count field is
    // the second u32 of the box body, i.e. fourcc offset + 8).
    let mut v = avc();
    let stts = at(&v, b"stts");
    v[stts + 8..stts + 12].copy_from_slice(&u32::MAX.to_be_bytes());
    let f = tmp("sttsmax", &v);
    assert!(probe(&f.0).unwrap_err().contains("stts"));
    // stsz with a huge sample_count: with sample_size 0 it must be caught by
    // the box-length check; with a non-zero sample_size the stts total
    // mismatch catches it. Both are errors, never a 4 GB allocation.
    let mut v2 = avc();
    let stsz = at(&v2, b"stsz");
    v2[stsz + 8..stsz + 12].copy_from_slice(&0u32.to_be_bytes()); // sample_size
    v2[stsz + 12..stsz + 16].copy_from_slice(&u32::MAX.to_be_bytes());
    let f2 = tmp("stszmax", &v2);
    assert!(probe(&f2.0).unwrap_err().contains("sample count"));
    let mut v3 = avc();
    let stsz3 = at(&v3, b"stsz");
    v3[stsz3 + 12..stsz3 + 16].copy_from_slice(&u32::MAX.to_be_bytes());
    let f3 = tmp("stszmax2", &v3);
    assert!(probe(&f3.0).unwrap_err().contains("stts covers"));
}

#[test]
fn deep_nesting_is_not_followed_and_stays_fast() {
    // 30 nested container boxes around the moov: the reader does not recurse,
    // so it plainly reports no video track instead of walking the chain.
    let m = avc();
    let moov = m[at(&m, b"moov") - 4..].to_vec();
    let mut inner = moov;
    for _ in 0..30 {
        inner = bx(b"nest", &inner);
    }
    let v = cat(&[bx(b"ftyp", b"isom"), bx(b"moov", &inner)]);
    let f = tmp("deep", &v);
    let start = std::time::Instant::now();
    let e = probe(&f.0).unwrap_err();
    assert!(start.elapsed().as_secs() < 1, "took too long");
    assert!(e.contains("no video track"), "{e}");
}

#[test]
fn non_avc1_codec_is_reported_plainly() {
    let f = tmp("mp4v", &build(&[(60, 50)], b"mp4v", false));
    let i = probe(&f.0).unwrap();
    assert_eq!(i.codec, "mp4v");
    assert_eq!((i.avc_profile, i.avc_compat, i.avc_level), (0, 0, 0));
    // avc1 without its required avcC child is a plain error.
    let g = tmp("noavcc", &build(&[(60, 50)], b"avc1", false));
    assert!(probe(&g.0).unwrap_err().contains("avcC"));
}

#[test]
fn missing_moov_garbage_and_absent_file_are_plain_errors() {
    let f = tmp(
        "nomov",
        &cat(&[bx(b"ftyp", b"isom"), bx(b"mdat", &[0u8; 16])]),
    );
    assert!(probe(&f.0).unwrap_err().contains("no moov"));
    let g = tmp("garbage", &bx(b"\xff\xff\xff\xff", &[]));
    assert!(probe(&g.0).unwrap_err().contains("not an MP4"));
    assert!(probe("/nonexistent/x.mp4").unwrap_err().contains("open"));
}
