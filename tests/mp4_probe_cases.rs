// SPDX-License-Identifier: MIT
//! Host tests for the minimal MP4 box reader in `src/mp4_probe.rs`.
//!
//! Every file here is built byte by byte in this file — `ftyp`/`mdat`/`moov`
//! with an `avc1`/`avcC` sample entry, `stts` runs (constant and variable),
//! `stsz`, `stss`, `stco`/`co64`, 32- and 64-bit box sizes — so the reader is
//! checked against independent, hand-computed expectations and not against
//! `src/mp4.rs`. There is no `lib.rs` yet, so the module is reached with
//! `#[path]`; switch to the crate path once `src/lib.rs` exists.
//!
//! Coverage:
//! * reported values: codec, sizes, timescale, duration, sample count, fps,
//!   min/max frame delta, keyframe count, `avcC` profile/compat/level and the
//!   chunk table, with `moov` before and after `mdat` and 64-bit box headers;
//! * hostile input: truncation at every box boundary (and every byte inside
//!   `moov`), boxes with size 0 or 1, sizes larger than the file, table entry
//!   counts larger than their box, deep nesting and many tiny boxes, and
//!   non-H.264 sample entries. The probe must never panic, must only allocate
//!   within the file bounds (the 256 MB `moov` guard is exercised with a
//!   sparse file), and every error must name what broke;
//! * with ffmpeg on PATH one real clip is probed and compared with ffprobe,
//!   otherwise the case prints a note and skips.

#[path = "../src/mp4_probe.rs"]
mod mp4_probe;

use mp4_probe::probe;
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// ---------- building blocks ----------

/// Box with a normal 32-bit size field.
fn bx(t: &[u8; 4], body: &[u8]) -> Vec<u8> {
    raw(t, (body.len() + 8) as u32, body)
}

/// Box with the 64-bit (size32 == 1) header form.
fn bx64(t: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = 1u32.to_be_bytes().to_vec();
    v.extend_from_slice(t);
    v.extend_from_slice(&((body.len() + 16) as u64).to_be_bytes());
    v.extend_from_slice(body);
    v
}

/// Box with a hand-set 32-bit size field (may disagree with `body`).
fn raw(t: &[u8; 4], size32: u32, body: &[u8]) -> Vec<u8> {
    let mut v = size32.to_be_bytes().to_vec();
    v.extend_from_slice(t);
    v.extend_from_slice(body);
    v
}

fn u32b(xs: &[u32]) -> Vec<u8> {
    xs.iter().flat_map(|x| x.to_be_bytes()).collect()
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    let mut v = Vec::new();
    for p in parts {
        v.extend_from_slice(p);
    }
    v
}

/// One track's full `trak` box. The defaults describe a 30 fps video track:
/// 30 samples of 1000 ticks at timescale 30000, one `stco` chunk, `avcC`
/// profile 100 compat 0 level 42, no `stss` (so every sample is keyframe).
#[derive(Clone)]
struct Track {
    handler: [u8; 4],
    tkhd_ver: u8,
    mdhd_ver: u8,
    timescale: u32,
    duration_ticks: u64,
    /// (sample count, delta) runs of `stts`.
    stts: Vec<(u32, u32)>,
    sample_count: u32,
    /// `Some(size)` writes a uniform `stsz` (no per-sample table).
    uniform_sample_size: Option<u32>,
    codec: [u8; 4],
    avcc: bool,
    stss: Option<Vec<u32>>,
    stco: Option<u32>,
    co64: Option<u32>,
    width: u16,
    height: u16,
    /// Box types to leave out (missing-box error cases).
    skip: Vec<[u8; 4]>,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            handler: *b"vide",
            tkhd_ver: 0,
            mdhd_ver: 0,
            timescale: 30_000,
            duration_ticks: 30_000,
            stts: vec![(30, 1000)],
            sample_count: 30,
            uniform_sample_size: None,
            codec: *b"avc1",
            avcc: true,
            stss: None,
            stco: Some(1),
            co64: None,
            width: 1280,
            height: 720,
            skip: Vec::new(),
        }
    }
}

fn children_into(out: &mut Vec<u8>, kids: &[(&[u8; 4], Vec<u8>)], skip: &[[u8; 4]]) {
    for (t, body) in kids {
        if !skip.contains(t) {
            out.extend_from_slice(&bx(t, body));
        }
    }
}

fn trak(t: &Track) -> Vec<u8> {
    // tkhd: 16.16 width/height after the matrix; offset depends on version.
    let v1 = t.tkhd_ver >= 1;
    let mut tk = vec![0u8; if v1 { 96 } else { 84 }];
    tk[0] = t.tkhd_ver;
    let (wo, ho) = if v1 { (88, 92) } else { (76, 80) };
    tk[wo..wo + 4].copy_from_slice(&((t.width as u32) << 16).to_be_bytes());
    tk[ho..ho + 4].copy_from_slice(&((t.height as u32) << 16).to_be_bytes());

    let mut md = vec![0u8; if t.mdhd_ver >= 1 { 32 } else { 20 }];
    md[0] = t.mdhd_ver;
    if t.mdhd_ver >= 1 {
        md[20..24].copy_from_slice(&t.timescale.to_be_bytes());
        md[24..32].copy_from_slice(&t.duration_ticks.to_be_bytes());
    } else {
        md[12..16].copy_from_slice(&t.timescale.to_be_bytes());
        md[16..20].copy_from_slice(&(t.duration_ticks as u32).to_be_bytes());
    }

    let mut hdlr = vec![0u8; 8];
    hdlr.extend_from_slice(&t.handler);
    hdlr.extend_from_slice(b"handler\0");

    // avcC: only bytes 1..4 (profile, compat, level) are read by the probe.
    let entry_body = {
        let mut e = vec![0u8; 78]; // VisualSampleEntry before child boxes
        e[24..26].copy_from_slice(&t.width.to_be_bytes());
        e[26..28].copy_from_slice(&t.height.to_be_bytes());
        if t.avcc {
            e.extend_from_slice(&bx(b"avcC", &[1, 100, 0x00, 42, 0xFF, 0xE1, 0x00, 0x00]));
        }
        e
    };
    let stsd = cat(&[&u32b(&[0, 1]), &bx(&t.codec, &entry_body)]);

    let mut stts = u32b(&[0, t.stts.len() as u32]);
    for (count, delta) in &t.stts {
        stts.extend_from_slice(&u32b(&[*count, *delta]));
    }

    let stsz = match t.uniform_sample_size {
        Some(size) => u32b(&[0, size, t.sample_count]),
        None => {
            let mut s = u32b(&[0, 0, t.sample_count]);
            s.extend(u32b(&vec![1024; t.sample_count as usize]));
            s
        }
    };

    let mut stbl_kids: Vec<(&[u8; 4], Vec<u8>)> =
        vec![(b"stsd", stsd), (b"stts", stts), (b"stsz", stsz)];
    if let Some(sync) = &t.stss {
        let mut s = u32b(&[0, sync.len() as u32]);
        s.extend(u32b(sync));
        stbl_kids.push((b"stss", s));
    }
    if let Some(k) = t.stco {
        stbl_kids.push((b"stco", u32b(&[0, k, 40])));
    }
    if let Some(k) = t.co64 {
        let mut c = u32b(&[0, k]);
        for _ in 0..k {
            c.extend_from_slice(&0x1_0000_0000u64.to_be_bytes());
        }
        stbl_kids.push((b"co64", c));
    }
    let mut stbl = Vec::new();
    children_into(&mut stbl, &stbl_kids, &t.skip);

    let mut minf_body = Vec::new();
    children_into(&mut minf_body, &[(b"stbl", stbl)], &t.skip);
    let mut mdia_body = Vec::new();
    children_into(
        &mut mdia_body,
        &[(b"mdhd", md), (b"hdlr", hdlr), (b"minf", minf_body)],
        &t.skip,
    );
    let mut trak_body = Vec::new();
    children_into(
        &mut trak_body,
        &[(b"tkhd", tk), (b"mdia", mdia_body)],
        &t.skip,
    );
    bx(b"trak", &trak_body)
}

fn moov_box(tracks: &[Track]) -> Vec<u8> {
    let mut body = bx(b"mvhd", &[0u8; 100]);
    for t in tracks {
        body.extend_from_slice(&trak(t));
    }
    bx(b"moov", &body)
}

#[derive(Clone, Copy)]
enum MdatKind {
    Normal,
    /// 64-bit (size32 == 1) header form.
    Big64,
    /// size32 == 0: the box runs to the end of the file.
    ToEof,
}

fn mdat_box(kind: MdatKind) -> Vec<u8> {
    let body = [7u8; 40];
    match kind {
        MdatKind::Normal => bx(b"mdat", &body),
        MdatKind::Big64 => bx64(b"mdat", &body),
        MdatKind::ToEof => raw(b"mdat", 0, &body),
    }
}

fn build_file(tracks: &[Track], moov_first: bool, mdat: MdatKind) -> Vec<u8> {
    let ftyp = bx(b"ftyp", b"isom");
    let moov = moov_box(tracks);
    let mdat = mdat_box(mdat);
    if moov_first {
        cat(&[&ftyp, &moov, &mdat])
    } else {
        cat(&[&ftyp, &mdat, &moov])
    }
}

/// The single-default-track file with `moov` after `mdat`.
fn default_file() -> Vec<u8> {
    build_file(
        std::slice::from_ref(&Track::default()),
        false,
        MdatKind::Normal,
    )
}

// ---------- temp files ----------

/// Number of live `Tmp` guards. The shared directory is created when the
/// first one appears and removed when the last one drops, under this lock, so
/// parallel tests neither race on it nor leave it behind (also on a panic).
static LIVE: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

fn tmp_dir() -> PathBuf {
    std::env::temp_dir().join(format!("mp4_probe_cases-{}", std::process::id()))
}

/// A path under the shared temp dir that is deleted (file or directory) when
/// the guard drops, even while unwinding from a failed assertion.
struct Tmp(PathBuf);

impl Tmp {
    fn new(rel: &str) -> Tmp {
        let mut n = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(tmp_dir()).unwrap();
        *n += 1;
        Tmp(tmp_dir().join(rel))
    }
}

impl std::ops::Deref for Tmp {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Tmp {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let mut n = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        if self.0.is_dir() {
            std::fs::remove_dir_all(&self.0).ok();
        } else {
            std::fs::remove_file(&self.0).ok();
        }
        *n -= 1;
        if *n == 0 {
            std::fs::remove_dir_all(tmp_dir()).ok();
        }
    }
}

fn write_tmp(name: &str, bytes: &[u8]) -> Tmp {
    let p = Tmp::new(name);
    std::fs::write(&p.0, bytes).unwrap();
    p
}

fn rm(_p: &Path) {
    // The guard removes the file when it drops; kept so call sites read the same.
}

/// A file whose real size is `hole_to + suffix.len()` but whose declared box
/// sizes imply bytes in the hole: tests that the probe never reads them.
fn sparse_tmp(name: &str, prefix: &[u8], hole_to: u64, suffix: &[u8]) -> std::io::Result<Tmp> {
    let p = Tmp::new(name);
    let mut f = File::create(&p.0)?;
    f.write_all(prefix)?;
    // set_len makes the hole real (as sparse bytes) even when suffix is
    // empty; a seek alone does not extend the file.
    f.set_len(hole_to + suffix.len() as u64)?;
    f.seek(SeekFrom::Start(hole_to))?;
    f.write_all(suffix)?;
    Ok(p)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Offset of the first box of this type (its size field; payload starts at
/// `find_box(...) + 8`).
fn find_box(v: &[u8], cc: &[u8; 4]) -> usize {
    v.windows(4).position(|w| w == cc).unwrap() - 4
}

// ---------- reported values ----------

#[test]
fn reports_every_field_of_a_cfr_avc1_file() {
    let p = write_tmp("cfr.mp4", &default_file());
    let i = probe(&p).unwrap();
    assert_eq!(i.codec, "avc1");
    assert_eq!((i.width, i.height), (1280, 720));
    assert_eq!((i.tkhd_width, i.tkhd_height), (1280, 720));
    assert_eq!(i.timescale, 30_000);
    assert!(near(i.duration_s, 1.0), "duration {}", i.duration_s);
    assert_eq!(i.sample_count, 30);
    assert!(near(i.avg_fps, 30.0), "fps {}", i.avg_fps);
    assert!(near(i.min_frame_delta_s, 1000.0 / 30_000.0));
    assert!(near(i.max_frame_delta_s, 1000.0 / 30_000.0));
    // No stss: every sample counts as a keyframe.
    assert_eq!(i.keyframe_count, 30);
    assert_eq!((i.avc_profile, i.avc_compat, i.avc_level), (100, 0, 42));
    assert_eq!(i.chunk_count, 1);
    assert!(!i.co64);
    rm(&p);
}

#[test]
fn order_and_64bit_sizes_do_not_change_the_answer() {
    let p = write_tmp("want.mp4", &default_file());
    let want = probe(&p).unwrap();
    rm(&p);
    // A size-0 mdat swallows whatever follows it, so it is only combined
    // with a moov placed before it.
    for (moov_first, mdat, moov64) in [
        (false, MdatKind::Normal, false),
        (false, MdatKind::Big64, false),
        (false, MdatKind::Normal, true),
        (false, MdatKind::Big64, true),
        (true, MdatKind::Normal, false),
        (true, MdatKind::Big64, false),
        (true, MdatKind::Normal, true),
        (true, MdatKind::Big64, true),
        (true, MdatKind::ToEof, false),
        (true, MdatKind::ToEof, true),
    ] {
        let ftyp = bx(b"ftyp", b"isom");
        let mut moov = moov_box(&[Track::default()]);
        if moov64 {
            moov = bx64(b"moov", &moov[8..]);
        }
        let mdat = mdat_box(mdat);
        let file = if moov_first {
            cat(&[&ftyp, &moov, &mdat])
        } else {
            cat(&[&ftyp, &mdat, &moov])
        };
        let p = write_tmp(&format!("ord{moov_first}{moov64}.mp4"), &file);
        assert_eq!(
            probe(&p).unwrap(),
            want,
            "moov_first {moov_first} moov64 {moov64}"
        );
        rm(&p);
    }
}

#[test]
fn variable_frame_deltas_are_min_and_max() {
    // 10 frames at 30 fps, one 1 s gap, then 19 frames at ~29.97 fps.
    let t = Track {
        stts: vec![(10, 1000), (1, 30_000), (19, 1001)],
        duration_ticks: 10 * 1000 + 30_000 + 19 * 1001,
        ..Track::default()
    };
    let p = write_tmp("vfr.mp4", &build_file(&[t], false, MdatKind::Normal));
    let i = probe(&p).unwrap();
    assert_eq!(i.sample_count, 30);
    assert!(near(i.duration_s, 59_019.0 / 30_000.0), "{}", i.duration_s);
    assert!(near(i.min_frame_delta_s, 1000.0 / 30_000.0));
    assert!(
        near(i.max_frame_delta_s, 1.0),
        "max {}",
        i.max_frame_delta_s
    );
    assert!(near(i.avg_fps, 30.0 / (59_019.0 / 30_000.0)));
    rm(&p);
}

#[test]
fn zero_count_stts_runs_are_skipped() {
    let t = Track {
        stts: vec![(0, 1000), (30, 1000)],
        ..Track::default()
    };
    let p = write_tmp("zerorun.mp4", &build_file(&[t], false, MdatKind::Normal));
    let i = probe(&p).unwrap();
    assert_eq!(i.sample_count, 30);
    assert!(near(i.min_frame_delta_s, 1000.0 / 30_000.0));
    rm(&p);
}

#[test]
fn uniform_stsz_and_explicit_stss() {
    let t = Track {
        uniform_sample_size: Some(4096),
        stss: Some(vec![1, 16]),
        ..Track::default()
    };
    let p = write_tmp("uniform.mp4", &build_file(&[t], false, MdatKind::Normal));
    let i = probe(&p).unwrap();
    assert_eq!(i.sample_count, 30);
    assert_eq!(i.keyframe_count, 2);
    rm(&p);
}

#[test]
fn co64_is_preferred_and_counted() {
    let t = Track {
        co64: Some(3),
        ..Track::default()
    };
    let p = write_tmp("co64.mp4", &build_file(&[t], false, MdatKind::Normal));
    let i = probe(&p).unwrap();
    assert!(i.co64);
    assert_eq!(i.chunk_count, 3);
    rm(&p);

    let t2 = Track {
        co64: Some(2),
        stco: Some(5), // both present: co64 must win
        ..Track::default()
    };
    let p = write_tmp("both.mp4", &build_file(&[t2], false, MdatKind::Normal));
    let i = probe(&p).unwrap();
    assert!(i.co64);
    assert_eq!(i.chunk_count, 2);
    rm(&p);
}

#[test]
fn v1_tkhd_and_64bit_mdhd_duration() {
    // 2^33 ticks at 30 kHz: ~3.3 days, only representable with the 64-bit
    // mdhd; the v1 tkhd carries the picture size at shifted offsets.
    let t = Track {
        tkhd_ver: 1,
        mdhd_ver: 1,
        duration_ticks: 1 << 33,
        ..Track::default()
    };
    let p = write_tmp("v1.mp4", &build_file(&[t], false, MdatKind::Normal));
    let i = probe(&p).unwrap();
    assert!(
        near(i.duration_s, (1u64 << 33) as f64 / 30_000.0),
        "{}",
        i.duration_s
    );
    assert_eq!((i.tkhd_width, i.tkhd_height), (1280, 720));
    assert_eq!((i.width, i.height), (1280, 720));
    assert!(near(i.avg_fps, 30.0 / ((1u64 << 33) as f64 / 30_000.0)));
    rm(&p);
}

#[test]
fn first_video_track_wins_audio_tracks_are_skipped() {
    let audio = Track {
        handler: *b"soun",
        codec: *b"mp4a",
        ..Track::default()
    };
    let video = Track {
        width: 1920,
        height: 1080,
        ..Track::default()
    };
    for order in [0u8, 1] {
        let tracks: Vec<Track> = if order == 0 {
            vec![audio.clone(), video.clone()]
        } else {
            vec![video.clone(), audio.clone()]
        };
        let p = write_tmp(
            &format!("mix{order}.mp4"),
            &build_file(&tracks, false, MdatKind::Normal),
        );
        let i = probe(&p).unwrap();
        assert_eq!(i.codec, "avc1");
        assert_eq!((i.width, i.height), (1920, 1080));
        rm(&p);
    }

    // Audio only: a clear error naming the reason.
    let p = write_tmp("aud.mp4", &build_file(&[audio], false, MdatKind::Normal));
    let e = probe(&p).unwrap_err();
    assert!(e.contains("no video track"), "{e}");
    rm(&p);
}

#[test]
fn non_h264_codecs_are_reported_without_needing_avcc() {
    for cc in [*b"hvc1", *b"mp4v", *b"av01"] {
        let t = Track {
            codec: cc,
            avcc: false,
            ..Track::default()
        };
        let p = write_tmp(
            &format!("codec{}.mp4", String::from_utf8_lossy(&cc)),
            &build_file(&[t], false, MdatKind::Normal),
        );
        let i = probe(&p).unwrap();
        assert_eq!(i.codec, String::from_utf8_lossy(&cc));
        assert_eq!((i.avc_profile, i.avc_compat, i.avc_level), (0, 0, 0));
        assert_eq!((i.width, i.height), (1280, 720));
        rm(&p);
    }
    // The counterpart: avc1 without its mandatory avcC must fail, not lie.
    let t = Track {
        codec: *b"avc1",
        avcc: false,
        ..Track::default()
    };
    let p = write_tmp("avcnocc.mp4", &build_file(&[t], false, MdatKind::Normal));
    let e = probe(&p).unwrap_err();
    assert!(e.contains("avcC"), "{e}");
    rm(&p);
}

#[test]
fn zero_sample_track_is_not_a_division_by_zero() {
    let t = Track {
        stts: vec![],
        sample_count: 0,
        uniform_sample_size: Some(0),
        duration_ticks: 0,
        ..Track::default()
    };
    let p = write_tmp("empty.mp4", &build_file(&[t], false, MdatKind::Normal));
    let i = probe(&p).unwrap();
    assert_eq!(i.sample_count, 0);
    assert!(near(i.duration_s, 0.0));
    assert!(near(i.avg_fps, 0.0));
    assert!(near(i.min_frame_delta_s, 0.0));
    assert!(near(i.max_frame_delta_s, 0.0));
    assert_eq!(i.keyframe_count, 0);
    rm(&p);
}

// ---------- robustness ----------

/// Sample-table entry counts larger than the box: the probe must refuse them
/// before trusting any table.
#[test]
fn table_counts_larger_than_their_box_are_errors() {
    for (cc, off, needle) in [
        (b"stts", 4usize, "stts"),
        (b"stsz", 8, "stsz"),
        (b"stss", 4, "stss"),
        (b"stco", 4, "stco"),
    ] {
        let mut v = {
            let t = Track {
                stss: Some(vec![1, 16]),
                ..Track::default()
            };
            build_file(&[t], false, MdatKind::Normal)
        };
        let p0 = find_box(&v, cc) + 8;
        v[p0 + off..p0 + off + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        let p = write_tmp(&format!("big{}.mp4", String::from_utf8_lossy(cc)), &v);
        let e = probe(&p).unwrap_err();
        assert!(e.contains(needle), "{needle}: {e}");
        rm(&p);
    }

    // co64 needs the co64 flavour of the file.
    let t = Track {
        co64: Some(3),
        stco: None,
        ..Track::default()
    };
    let mut v = build_file(&[t], false, MdatKind::Normal);
    let p0 = find_box(&v, b"co64") + 8;
    v[p0 + 4..p0 + 8].copy_from_slice(&u32::MAX.to_be_bytes());
    let p = write_tmp("bigco64.mp4", &v);
    let e = probe(&p).unwrap_err();
    assert!(e.contains("co64"), "{e}");
    rm(&p);
}

#[test]
fn stts_and_stsz_must_agree() {
    let t = Track {
        stts: vec![(29, 1000)], // stsz still says 30
        ..Track::default()
    };
    let p = write_tmp("mismatch.mp4", &build_file(&[t], false, MdatKind::Normal));
    let e = probe(&p).unwrap_err();
    assert!(e.contains("stts covers 29"), "{e}");
    assert!(e.contains("stsz says 30"), "{e}");
    rm(&p);
}

#[test]
fn oversized_inner_boxes_error_without_allocating() {
    // A `free` child of moov claiming 4 GiB: rejected from the header, no
    // read of the claimed bytes.
    let mut moov_body = raw(b"free", u32::MAX, &[]);
    moov_body.extend_from_slice(&moov_box(&[Track::default()])[8..]);
    let p = write_tmp(
        "bigfree.mp4",
        &cat(&[&bx(b"ftyp", b"isom"), &bx(b"moov", &moov_body)]),
    );
    let e = probe(&p).unwrap_err();
    assert!(e.contains("'free'"), "{e}");
    assert!(e.contains("exceeds"), "{e}");
    rm(&p);

    // The avc1 sample entry claiming 4 GiB inside stsd.
    let mut v = default_file();
    let at = find_box(&v, b"avc1"); // the entry box's own size field
    v[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
    let p = write_tmp("bigentry.mp4", &v);
    let e = probe(&p).unwrap_err();
    assert!(e.contains("'avc1'") && e.contains("exceeds"), "{e}");
    rm(&p);

    // Top level: moov declaring 2 GiB in a tiny file.
    let mut v = default_file();
    let at = find_box(&v, b"moov");
    v[at..at + 4].copy_from_slice(&0x7fff_ffffu32.to_be_bytes());
    let p = write_tmp("bigmoov.mp4", &v);
    let e = probe(&p).unwrap_err();
    assert!(e.contains("exceeds"), "{e}");
    rm(&p);
}

#[test]
fn size_zero_and_size_one_boxes() {
    let one = Track::default();

    // mdat size32 == 0 runs to EOF and swallows a moov placed after it.
    let ftyp = bx(b"ftyp", b"isom");
    let mdat = raw(b"mdat", 0, &[7u8; 32]);
    let moov = moov_box(std::slice::from_ref(&one));
    let p = write_tmp("eofswallow.mp4", &cat(&[&ftyp, &mdat, &moov, b"more"]));
    let e = probe(&p).unwrap_err();
    assert!(e.contains("no moov"), "{e}");
    rm(&p);

    // A free box with size 0 before the moov likewise runs to EOF.
    let p = write_tmp(
        "freesize0.mp4",
        &cat(&[&ftyp, &raw(b"free", 0, &[]), &moov]),
    );
    let e = probe(&p).unwrap_err();
    assert!(e.contains("no moov"), "{e}");
    rm(&p);

    // moov itself with size 0 (to EOF) still parses.
    let mut v = ftyp.clone();
    v.extend_from_slice(&raw(b"moov", 0, &moov[8..]));
    let p = write_tmp("moovsize0.mp4", &v);
    assert_eq!(probe(&p).unwrap().sample_count, 30);
    rm(&p);

    // A trak with size 0 inside moov: its body reaches the end of the moov,
    // which it happens to occupy entirely after the mvhd.
    let tk = trak(&Track::default());
    let mut v = ftyp.clone();
    v.extend_from_slice(&bx(
        b"moov",
        &cat(&[&bx(b"mvhd", &[0u8; 100]), &raw(b"trak", 0, &tk[8..])]),
    ));
    let p = write_tmp("traksize0.mp4", &v);
    assert_eq!(probe(&p).unwrap().sample_count, 30);
    rm(&p);

    // 64-bit header cut short (only the 8-byte header present).
    let p = write_tmp("cut64.mp4", &cat(&[&ftyp, &raw(b"mdat", 1, &[])]));
    let e = probe(&p).unwrap_err();
    assert!(e.contains("truncated 64-bit box header"), "{e}");
    rm(&p);

    // 64-bit size smaller than the 16-byte header.
    let mut tiny64 = raw(b"free", 1, &12u64.to_be_bytes());
    tiny64.extend_from_slice(&[0u8; 4]);
    let p = write_tmp("tiny64.mp4", &cat(&[&bx(b"ftyp", b"isom"), &tiny64]));
    let e = probe(&p).unwrap_err();
    assert!(e.contains("smaller than its header"), "{e}");
    rm(&p);

    // 32-bit size 7: smaller than any header.
    let p = write_tmp(
        "size7.mp4",
        &cat(&[
            &bx(b"ftyp", b"isom"),
            &raw(b"free", 7, &[]),
            &bx(b"free", &[]),
        ]),
    );
    let e = probe(&p).unwrap_err();
    assert!(e.contains("smaller than its header"), "{e}");
    rm(&p);

    // A valid 64-bit free box and a 64-bit mdat are skipped fine.
    let p = write_tmp(
        "ok64.mp4",
        &cat(&[
            &bx(b"ftyp", b"isom"),
            &bx64(b"free", &[]),
            &bx64(b"mdat", &[7u8; 8]),
            &moov,
        ]),
    );
    assert_eq!(probe(&p).unwrap().sample_count, 30);
    rm(&p);
}

#[test]
fn truncation_at_every_box_boundary_never_panics() {
    // moov last: no prefix short of the full file can contain a complete
    // moov, so every cut must be a non-empty error.
    let a = default_file();
    let mut cuts = vec![0usize];
    box_starts(&a, 0, 4, &mut cuts);
    cuts.push(a.len() - 1);
    cuts.sort_unstable();
    cuts.dedup();
    let mut saw_no_moov = false;
    let mut saw_truncated_moov = false;
    for c in cuts {
        let p = write_tmp("cut.mp4", &a[..c]);
        match probe(&p) {
            Ok(_) => panic!("cut at {c} accepted a file without a complete moov"),
            Err(e) => {
                assert!(!e.is_empty(), "cut at {c}: empty error");
                if e.contains("no moov") {
                    saw_no_moov = true;
                }
                if e.contains("truncated file") {
                    saw_truncated_moov = true;
                }
            }
        }
        rm(&p);
    }
    assert!(saw_no_moov, "no cut reported the missing moov");
    assert!(
        saw_truncated_moov,
        "no cut reported the truncated moov size"
    );

    // moov first, mdat running to EOF: once the moov is whole the probe must
    // succeed even though the mdat is cut anywhere.
    let b = build_file(&[Track::default()], true, MdatKind::ToEof);
    let moov_end = {
        let ftyp = bx(b"ftyp", b"isom").len();
        ftyp + moov_box(&[Track::default()]).len()
    };
    let mut cuts = vec![0usize];
    box_starts(&b, 0, 4, &mut cuts);
    cuts.push(moov_end - 1);
    cuts.push(moov_end + 1);
    cuts.push(b.len());
    cuts.sort_unstable();
    cuts.dedup();
    for c in cuts {
        let p = write_tmp("cutb.mp4", &b[..c]);
        // Cuts strictly inside the mdat's 8-byte header leave that header
        // incomplete and must error; once the header exists, a size-0 mdat
        // covers any truncation, so the probe must succeed.
        let mdat_header_whole = c == moov_end || c >= moov_end + 8;
        if c >= moov_end && mdat_header_whole {
            let i = probe(&p).unwrap_or_else(|e| panic!("cut at {c}: {e}"));
            assert_eq!(i.sample_count, 30);
        } else {
            assert!(probe(&p).is_err(), "cut at {c} accepted a broken file");
        }
        rm(&p);
    }
}

/// Offsets of every box header at or below `depth`, containers descended into.
fn box_starts(b: &[u8], off: u64, depth: usize, out: &mut Vec<usize>) {
    let mut pos = 0usize;
    while pos + 8 <= b.len() {
        let s32 = u32::from_be_bytes(b[pos..pos + 4].try_into().unwrap()) as u64;
        let (hdr, size) = match s32 {
            0 => (8u64, (b.len() - pos) as u64),
            1 if pos + 16 <= b.len() => (
                16,
                u64::from_be_bytes(b[pos + 8..pos + 16].try_into().unwrap()),
            ),
            n => (8, n),
        };
        if size < 8 || (pos as u64) + size > b.len() as u64 {
            break;
        }
        out.push(off as usize + pos);
        let typ: [u8; 4] = b[pos + 4..pos + 8].try_into().unwrap();
        if depth > 0 && [b"moov", b"trak", b"mdia", b"minf", b"stbl"].contains(&&typ) {
            box_starts(
                &b[pos + hdr as usize..pos + size as usize],
                off + pos as u64 + hdr,
                depth - 1,
                out,
            );
        }
        pos += size as usize;
    }
}

#[test]
fn every_truncation_inside_moov_is_a_clean_error() {
    // Byte-exhaustive, stronger than "every box boundary": a cut anywhere
    // inside the moov (moov last) must be Err with a message, never a panic.
    let a = default_file();
    let moov_at = a.windows(4).position(|w| w == b"moov").unwrap() - 4;
    for c in moov_at..a.len() {
        let p = write_tmp("cutmoov.mp4", &a[..c]);
        let e = probe(&p)
            .err()
            .unwrap_or_else(|| panic!("cut at {c} inside the moov was accepted"));
        assert!(!e.is_empty(), "cut at {c}: empty error");
        rm(&p);
    }
}

#[test]
fn deep_nesting_and_many_boxes_never_panic() {
    // A 100-deep chain of wrapper boxes, then the real video track. The
    // probe walks one level at a time, so the chain is simply opaque data.
    let mut nested = bx(b"trak", b"opaque");
    for _ in 0..100 {
        nested = bx(b"nest", &nested);
    }
    let mut moov_body = bx(b"mvhd", &[0u8; 100]);
    moov_body.extend_from_slice(&nested);
    moov_body.extend_from_slice(&trak(&Track::default()));
    let p = write_tmp(
        "nest.mp4",
        &cat(&[&bx(b"ftyp", b"isom"), &bx(b"moov", &moov_body)]),
    );
    assert_eq!(probe(&p).unwrap().sample_count, 30);
    rm(&p);

    // A video track buried in nesting is NOT found (only direct traks count),
    // and saying so must be a clean error.
    let buried = bx(b"udta", &trak(&Track::default()));
    let p = write_tmp(
        "buried.mp4",
        &cat(&[
            &bx(b"ftyp", b"isom"),
            &bx(b"moov", &cat(&[&bx(b"mvhd", &[0u8; 100]), &buried])),
        ]),
    );
    let e = probe(&p).unwrap_err();
    assert!(e.contains("no video track"), "{e}");
    rm(&p);

    // 4000 empty boxes inside the moov: bounded work, clear error.
    let mut moov_body = Vec::new();
    for _ in 0..4000 {
        moov_body.extend_from_slice(&bx(b"free", &[]));
    }
    let p = write_tmp(
        "many.mp4",
        &cat(&[&bx(b"ftyp", b"isom"), &bx(b"moov", &moov_body)]),
    );
    let e = probe(&p).unwrap_err();
    assert!(e.contains("no video track"), "{e}");
    rm(&p);
}

#[test]
fn first_box_is_an_mp4_gate() {
    // Parseable header, non-text type: the "not an MP4" message.
    let p = write_tmp(
        "junk.mp4",
        &[0, 0, 0, 8, 0xFF, 0xD8, 0xFF, 0xD9, 1, 2, 3, 4],
    );
    let e = probe(&p).unwrap_err();
    assert!(e.contains("not an MP4 file"), "{e}");
    rm(&p);

    // Unparseable first header: still an error, not a panic.
    let p = write_tmp("tiny.mp4", b"ab");
    let e = probe(&p).unwrap_err();
    assert!(e.contains("truncated box header"), "{e}");
    rm(&p);

    // Empty file: says what is missing.
    let p = write_tmp("zero.mp4", b"");
    let e = probe(&p).unwrap_err();
    assert!(e.contains("no moov"), "{e}");
    rm(&p);

    // ftyp + free + moov: the free box between them is fine.
    let p = write_tmp(
        "freein.mp4",
        &cat(&[
            &bx(b"ftyp", b"isom"),
            &bx(b"free", b"padding"),
            &moov_box(&[Track::default()]),
        ]),
    );
    assert_eq!(probe(&p).unwrap().sample_count, 30);
    rm(&p);
}

#[test]
fn missing_boxes_are_named() {
    for (skip, needle) in [
        (*b"tkhd", "tkhd"),
        (*b"mdia", "mdia"),
        (*b"mdhd", "mdhd"),
        (*b"hdlr", "hdlr"),
        (*b"stsd", "stsd"),
        (*b"stts", "stts"),
        (*b"stsz", "stsz"),
        (*b"stco", "stco"),
    ] {
        let t = Track {
            skip: vec![skip],
            ..Track::default()
        };
        let p = write_tmp(
            &format!("miss{}.mp4", String::from_utf8_lossy(&skip)),
            &build_file(&[t], false, MdatKind::Normal),
        );
        let e = probe(&p).unwrap_err();
        assert!(e.contains(&format!("no '{needle}'")), "{e}");
        rm(&p);
    }

    // stsd entry count 0.
    let mut v = default_file();
    let at = find_box(&v, b"stsd") + 8;
    v[at + 4..at + 8].copy_from_slice(&0u32.to_be_bytes());
    let p = write_tmp("nocount.mp4", &v);
    let e = probe(&p).unwrap_err();
    assert!(e.contains("no sample entry"), "{e}");
    rm(&p);

    // timescale 0.
    let t = Track {
        timescale: 0,
        ..Track::default()
    };
    let p = write_tmp("ts0.mp4", &build_file(&[t], false, MdatKind::Normal));
    let e = probe(&p).unwrap_err();
    assert!(e.contains("timescale is 0"), "{e}");
    rm(&p);

    // Unsupported header versions.
    let t = Track {
        tkhd_ver: 2,
        ..Track::default()
    };
    let p = write_tmp("tkv2.mp4", &build_file(&[t], false, MdatKind::Normal));
    let e = probe(&p).unwrap_err();
    assert!(e.contains("tkhd"), "{e}");
    rm(&p);
    let t = Track {
        mdhd_ver: 3,
        ..Track::default()
    };
    let p = write_tmp("mdv3.mp4", &build_file(&[t], false, MdatKind::Normal));
    let e = probe(&p).unwrap_err();
    assert!(e.contains("mdhd"), "{e}");
    rm(&p);

    // hdlr too short to carry a handler type: not taken for a video track.
    let v = cat(&[
        &bx(b"ftyp", b"isom"),
        &bx(
            b"moov",
            &cat(&[&bx(b"mvhd", &[0u8; 100]), &short_hdlr_trak()]),
        ),
    ]);
    let p = write_tmp("shorthdlr.mp4", &v);
    let e = probe(&p).unwrap_err();
    assert!(e.contains("no video track"), "{e}");
    rm(&p);
}

/// A video trak whose hdlr body is too short to contain the handler type.
fn short_hdlr_trak() -> Vec<u8> {
    let full = trak(&Track::default());
    let kids = &full[8..];
    let tkhd_size = u32::from_be_bytes(kids[0..4].try_into().unwrap()) as usize;
    let tkhd = &kids[..tkhd_size];
    let mdia = &kids[tkhd_size..];
    let mut mdia_new = Vec::new();
    let mut pos = 8; // skip the mdia header
    while pos + 8 <= mdia.len() {
        let s = u32::from_be_bytes(mdia[pos..pos + 4].try_into().unwrap()) as usize;
        if s < 8 || pos + s > mdia.len() {
            break;
        }
        if &mdia[pos + 4..pos + 8] == b"hdlr" {
            mdia_new.extend_from_slice(&bx(b"hdlr", &[0u8; 4]));
        } else {
            mdia_new.extend_from_slice(&mdia[pos..pos + s]);
        }
        pos += s;
    }
    bx(b"trak", &cat(&[tkhd, &bx(b"mdia", &mdia_new)]))
}

#[test]
fn allocation_stays_within_the_file() {
    // A 300 MB sparse mdat ahead of the moov: the probe must skip it by
    // seeking, so this stays fast and reads only the moov.
    let ftyp = bx(b"ftyp", b"isom");
    let moov = moov_box(&[Track::default()]);
    let d = 300_000_000u64;
    let head = cat(&[&ftyp, &raw(b"mdat", d as u32, &[])]);
    let p = match sparse_tmp("bigmdat.mp4", &head, ftyp.len() as u64 + d, &moov) {
        Ok(p) => p,
        Err(e) => {
            eprintln!(
                "note: cannot create a sparse 300 MB file ({e}); skipping allocation_stays_within_the_file"
            );
            return;
        }
    };
    let t0 = std::time::Instant::now();
    let i = probe(&p).unwrap_or_else(|e| panic!("300 MB sparse mdat: {e}"));
    rm(&p);
    assert!(
        t0.elapsed().as_secs() < 10,
        "probing across a sparse mdat took {:?}",
        t0.elapsed()
    );
    assert_eq!(i.sample_count, 30);

    // A moov whose declared body exceeds the 256 MB cap must be refused from
    // the header before any allocation; the file itself is sparse.
    let d = 300_000_008u64; // body = size - 8 > 256 MiB
    let head = cat(&[&ftyp, &raw(b"moov", d as u32, &[])]);
    let p = match sparse_tmp("bigmoovcap.mp4", &head, ftyp.len() as u64 + d, &[]) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("note: cannot create a sparse 300 MB file ({e}); skipping the moov-cap half");
            return;
        }
    };
    let e = probe(&p).unwrap_err();
    assert!(e.contains("moov box too large"), "{e}");
    rm(&p);
}

// ---------- real-world cross-check ----------

#[test]
fn ffmpeg_clip_matches_ffprobe() {
    let have = |prog: &str| {
        matches!(
            Command::new(prog)
                .arg("-version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
            Ok(s) if s.success()
        )
    };
    if !have("ffmpeg") {
        println!("note: ffmpeg not on PATH; skipping the ffmpeg/ffprobe cross-check");
        return;
    }
    let dir = Tmp::new("ffcase");
    std::fs::create_dir_all(&dir.0).unwrap();
    let out = dir.join("t.mp4");
    let ok = matches!(
        Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=2:r=30"])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&out)
            .status(),
        Ok(s) if s.success()
    );
    if !ok {
        println!("note: ffmpeg could not produce a clip (no libx264?); skipping the cross-check");
        return;
    }

    let i = probe(&out).unwrap_or_else(|e| panic!("probe of an ffmpeg clip failed: {e}"));
    assert_eq!(i.codec, "avc1");
    assert_eq!((i.width, i.height), (320, 240));
    assert_eq!(i.sample_count, 60);
    assert!((i.duration_s - 2.0).abs() < 0.05, "{}", i.duration_s);
    assert!((i.avg_fps - 30.0).abs() < 0.5, "{}", i.avg_fps);
    assert!(i.keyframe_count >= 1);
    assert!(i.chunk_count >= 1);
    assert!(
        i.avc_profile != 0,
        "avcC profile missing from an H.264 clip"
    );

    if have("ffprobe") {
        let o = Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0", "-count_frames"])
            .args([
                "-show_entries",
                "stream=codec_name,width,height,nb_read_frames",
            ])
            .args(["-of", "csv=p=0"])
            .arg(&out)
            .output()
            .expect("ffprobe");
        let t = String::from_utf8_lossy(&o.stdout);
        let f: Vec<&str> = t.trim().split(',').collect();
        assert_eq!(f[0], "h264");
        assert_eq!(f[1], i.width.to_string(), "ffprobe width");
        assert_eq!(f[2], i.height.to_string(), "ffprobe height");
        assert_eq!(f[3], i.sample_count.to_string(), "ffprobe frame count");
    } else {
        println!("note: ffprobe not on PATH; compared only against the ffmpeg-made clip itself");
    }
}
