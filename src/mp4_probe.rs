// SPDX-License-Identifier: MIT
//! A minimal MP4 box reader: what is in a recording, without reading its media.
//!
//! [`probe`] walks the top-level box headers (seeking past `mdat`), reads only
//! the `moov` box and reports codec, size, duration, sample count, frame-rate
//! figures and the `avcC` profile/level. Independent of `src/mp4.rs`, so a
//! test can check the writer with it. Every length is bounded by the file size
//! (or by the enclosing box) and bad input gives an `Err`, never a panic.

#![allow(dead_code)]

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// `moov` is read into memory whole; a 60 s clip's tables are far smaller.
const MAX_MOOV: u64 = 256 << 20;
/// Deepest box nesting we follow (moov/trak/mdia/minf/stbl/stsd/avc1 is 6).
const MAX_DEPTH: usize = 12;

#[derive(Debug, Clone, PartialEq)]
pub struct Mp4Info {
    /// Sample entry fourcc of the video track, e.g. `avc1`.
    pub codec: String,
    pub width: u32,
    pub height: u32,
    /// From `tkhd` (16.16 fixed point, integer part).
    pub tkhd_width: u32,
    pub tkhd_height: u32,
    /// Media timescale (`mdhd`), ticks per second.
    pub timescale: u32,
    /// Media duration in seconds (`mdhd`).
    pub duration_s: f64,
    /// Number of samples (`stsz`).
    pub sample_count: u32,
    /// `sample_count / duration_s`, 0 when the duration is 0.
    pub avg_fps: f64,
    /// Smallest / largest sample delta in seconds (`stts`); they differ for
    /// VFR or dropped frames. 0 when there are no samples.
    pub min_frame_delta_s: f64,
    pub max_frame_delta_s: f64,
    /// Number of sync samples (`stss`); all samples if the box is absent.
    pub keyframe_count: u32,
    /// `avcC` profile_idc, constraint flags and level_idc.
    pub avc_profile: u8,
    pub avc_compat: u8,
    pub avc_level: u8,
    /// Number of chunk offsets (`stco` / `co64`).
    pub chunk_count: u32,
    /// True when `co64` was used.
    pub co64: bool,
}

/// Read the summary of the first video track of the MP4 at `path`.
pub fn probe(path: impl AsRef<Path>) -> Result<Mp4Info, String> {
    let path = path.as_ref();
    let mut f = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let len = f.metadata().map_err(|e| format!("stat: {e}"))?.len();
    let mut pos = 0u64;
    let mut moov: Option<Vec<u8>> = None;
    let mut seen = 0;
    while pos < len {
        let mut head = [0u8; 16];
        let avail = (len - pos).min(16) as usize;
        f.seek(SeekFrom::Start(pos))
            .map_err(|e| format!("seek: {e}"))?;
        f.read_exact(&mut head[..avail])
            .map_err(|e| format!("read box header at {pos}: {e}"))?;
        let (typ, hdr, size) = parse_header(&head[..avail], len - pos)
            .map_err(|e| format!("box at offset {pos}: {e}"))?;
        seen += 1;
        if seen == 1 && !is_fourcc(&typ) {
            return Err("not an MP4 file (first box type is not text)".into());
        }
        if &typ == b"moov" && moov.is_none() {
            let body = size - hdr;
            if body > MAX_MOOV {
                return Err(format!("moov box too large ({body} bytes)"));
            }
            f.seek(SeekFrom::Start(pos + hdr))
                .map_err(|e| format!("seek: {e}"))?;
            let mut buf = vec![0u8; body as usize];
            f.read_exact(&mut buf)
                .map_err(|e| format!("read moov: {e}"))?;
            moov = Some(buf);
        }
        pos += size;
    }
    let moov = moov.ok_or("no moov box (not an MP4, or recording not finished)")?;
    parse_moov(&moov)
}

fn is_fourcc(t: &[u8; 4]) -> bool {
    t.iter().all(|&b| (0x20..0x7f).contains(&b))
}

/// Parse a box header at the start of `b`; `remaining` is the number of bytes
/// from here to the end of the enclosing box. Returns (type, header length,
/// total box size) with the size checked against `remaining`.
fn parse_header(b: &[u8], remaining: u64) -> Result<([u8; 4], u64, u64), String> {
    if b.len() < 8 {
        return Err("truncated box header".into());
    }
    let size32 = u32::from_be_bytes(b[0..4].try_into().unwrap()) as u64;
    let typ: [u8; 4] = b[4..8].try_into().unwrap();
    let (hdr, size) = match size32 {
        0 => (8, remaining),
        1 => {
            if b.len() < 16 {
                return Err("truncated 64-bit box header".into());
            }
            (16, u64::from_be_bytes(b[8..16].try_into().unwrap()))
        }
        n => (8, n),
    };
    if size < hdr {
        return Err(format!(
            "box '{}' size {size} smaller than its header",
            show(&typ)
        ));
    }
    if size > remaining {
        return Err(format!(
            "box '{}' size {size} exceeds the {remaining} bytes available (truncated file?)",
            show(&typ)
        ));
    }
    Ok((typ, hdr, size))
}

fn show(t: &[u8; 4]) -> String {
    t.iter()
        .map(|&b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                '?'
            }
        })
        .collect()
}

type Kids<'a> = Vec<([u8; 4], &'a [u8])>;

/// Child boxes of `buf` as (type, payload).
fn children(buf: &[u8]) -> Result<Kids<'_>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < buf.len() {
        let rest = &buf[pos..];
        let (typ, hdr, size) = parse_header(&rest[..rest.len().min(16)], rest.len() as u64)?;
        out.push((typ, &rest[hdr as usize..size as usize]));
        pos += size as usize;
    }
    Ok(out)
}

fn find<'a>(kids: &[([u8; 4], &'a [u8])], t: &[u8; 4]) -> Option<&'a [u8]> {
    kids.iter().find(|(k, _)| k == t).map(|(_, p)| *p)
}

fn need<'a>(kids: &[([u8; 4], &'a [u8])], t: &[u8; 4], within: &str) -> Result<&'a [u8], String> {
    find(kids, t).ok_or_else(|| format!("no '{}' box in {within}", show(t)))
}

fn u32_at(b: &[u8], o: usize, what: &str) -> Result<u32, String> {
    b.get(o..o + 4)
        .map(|s| u32::from_be_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("{what} box truncated"))
}

fn u64_at(b: &[u8], o: usize, what: &str) -> Result<u64, String> {
    b.get(o..o + 8)
        .map(|s| u64::from_be_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("{what} box truncated"))
}

fn parse_moov(moov: &[u8]) -> Result<Mp4Info, String> {
    let kids = children(moov).map_err(|e| format!("moov: {e}"))?;
    let mut last_err = None;
    for (t, trak) in &kids {
        if t != b"trak" {
            continue;
        }
        match parse_trak(trak) {
            Ok(Some(i)) => return Ok(i),
            Ok(None) => {}
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| "no video track in moov".into()))
}

/// `Ok(None)` for a track that is not video.
fn parse_trak(trak: &[u8]) -> Result<Option<Mp4Info>, String> {
    let kids = children(trak).map_err(|e| format!("trak: {e}"))?;
    let tkhd = need(&kids, b"tkhd", "trak")?;
    let mdia = children(need(&kids, b"mdia", "trak")?).map_err(|e| format!("mdia: {e}"))?;
    let hdlr = need(&mdia, b"hdlr", "mdia")?;
    if hdlr.get(8..12) != Some(b"vide") {
        return Ok(None);
    }

    // tkhd: width/height are 16.16 after the matrix.
    let (tw, th) = match tkhd.first() {
        Some(0) => (u32_at(tkhd, 76, "tkhd")?, u32_at(tkhd, 80, "tkhd")?),
        Some(1) => (u32_at(tkhd, 88, "tkhd")?, u32_at(tkhd, 92, "tkhd")?),
        _ => return Err("tkhd: unsupported version".into()),
    };

    let mdhd = need(&mdia, b"mdhd", "mdia")?;
    let (timescale, duration) = match mdhd.first() {
        Some(0) => (u32_at(mdhd, 12, "mdhd")?, u32_at(mdhd, 16, "mdhd")? as u64),
        Some(1) => (u32_at(mdhd, 20, "mdhd")?, u64_at(mdhd, 24, "mdhd")?),
        _ => return Err("mdhd: unsupported version".into()),
    };
    if timescale == 0 {
        return Err("mdhd: timescale is 0".into());
    }
    let ts = timescale as f64;
    let duration_s = duration as f64 / ts;

    let minf = children(need(&mdia, b"minf", "mdia")?).map_err(|e| format!("minf: {e}"))?;
    let stbl = children(need(&minf, b"stbl", "minf")?).map_err(|e| format!("stbl: {e}"))?;

    // stsd: version/flags, entry count, then the sample entry (avc1).
    let stsd = need(&stbl, b"stsd", "stbl")?;
    if u32_at(stsd, 4, "stsd")? == 0 {
        return Err("stsd has no sample entry".into());
    }
    let entry = stsd.get(8..).ok_or("stsd truncated")?;
    let (codec, ehdr, esize) = parse_header(&entry[..entry.len().min(16)], entry.len() as u64)
        .map_err(|e| format!("stsd entry: {e}"))?;
    let entry = &entry[ehdr as usize..esize as usize];
    // VisualSampleEntry: 6 reserved + dref index, 16 pre-defined/reserved,
    // width, height, ... 78 bytes before the child boxes.
    if entry.len() < 78 {
        return Err("sample entry truncated".into());
    }
    let width = u16::from_be_bytes([entry[24], entry[25]]) as u32;
    let height = u16::from_be_bytes([entry[26], entry[27]]) as u32;
    let sub = children(&entry[78..]).map_err(|e| format!("sample entry: {e}"))?;
    let (mut avc_profile, mut avc_compat, mut avc_level) = (0, 0, 0);
    if let Some(c) = find(&sub, b"avcC") {
        if c.len() < 4 {
            return Err("avcC truncated".into());
        }
        (avc_profile, avc_compat, avc_level) = (c[1], c[2], c[3]);
    } else if &codec == b"avc1" {
        return Err("avc1 sample entry without avcC".into());
    }

    // stsz: version/flags, sample_size, sample_count.
    let stsz = need(&stbl, b"stsz", "stbl")?;
    let sample_count = u32_at(stsz, 8, "stsz")?;
    if u32_at(stsz, 4, "stsz")? == 0 && (sample_count as u64) * 4 > (stsz.len() as u64 - 12) {
        return Err("stsz: sample count larger than the box".into());
    }

    // stts: (count, delta) pairs.
    let stts = need(&stbl, b"stts", "stbl")?;
    let n = u32_at(stts, 4, "stts")? as u64;
    if n * 8 > stts.len() as u64 - 8 {
        return Err("stts: entry count larger than the box".into());
    }
    let (mut dmin, mut dmax, mut total) = (u32::MAX, 0u32, 0u64);
    for i in 0..n as usize {
        let cnt = u32_at(stts, 8 + i * 8, "stts")?;
        let delta = u32_at(stts, 12 + i * 8, "stts")?;
        if cnt == 0 {
            continue;
        }
        dmin = dmin.min(delta);
        dmax = dmax.max(delta);
        total += cnt as u64;
    }
    if total != sample_count as u64 {
        return Err(format!(
            "stts covers {total} samples but stsz says {sample_count}"
        ));
    }
    if total == 0 {
        dmin = 0;
    }

    let keyframe_count = match find(&stbl, b"stss") {
        Some(s) => {
            let n = u32_at(s, 4, "stss")?;
            if n as u64 * 4 > s.len() as u64 - 8 {
                return Err("stss: entry count larger than the box".into());
            }
            n
        }
        None => sample_count,
    };

    let (chunk_count, co64) = if let Some(s) = find(&stbl, b"co64") {
        let n = u32_at(s, 4, "co64")?;
        if n as u64 * 8 > s.len() as u64 - 8 {
            return Err("co64: entry count larger than the box".into());
        }
        (n, true)
    } else {
        let s = need(&stbl, b"stco", "stbl")?;
        let n = u32_at(s, 4, "stco")?;
        if n as u64 * 4 > s.len() as u64 - 8 {
            return Err("stco: entry count larger than the box".into());
        }
        (n, false)
    };

    Ok(Some(Mp4Info {
        codec: show(&codec),
        width,
        height,
        tkhd_width: tw >> 16,
        tkhd_height: th >> 16,
        timescale,
        duration_s,
        sample_count,
        avg_fps: if duration_s > 0.0 {
            sample_count as f64 / duration_s
        } else {
            0.0
        },
        min_frame_delta_s: dmin as f64 / ts,
        max_frame_delta_s: dmax as f64 / ts,
        keyframe_count,
        avc_profile,
        avc_compat,
        avc_level,
        chunk_count,
        co64,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn bx(t: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(t);
        v.extend_from_slice(body);
        v
    }
    fn bx64(t: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = 1u32.to_be_bytes().to_vec();
        v.extend_from_slice(t);
        v.extend_from_slice(&((body.len() + 16) as u64).to_be_bytes());
        v.extend_from_slice(body);
        v
    }
    fn u32s(xs: &[u32]) -> Vec<u8> {
        xs.iter().flat_map(|x| x.to_be_bytes()).collect()
    }
    fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
        parts.concat()
    }

    struct Spec {
        /// (count, delta) runs
        stts: Vec<(u32, u32)>,
        co64: bool,
        big_mdat: bool,
    }

    fn moov(s: &Spec) -> Vec<u8> {
        let n: u32 = s.stts.iter().map(|r| r.0).sum();
        let total: u32 = s.stts.iter().map(|r| r.0 * r.1).sum();
        let mvhd = bx(b"mvhd", &[0u8; 100]);
        let mut tkhd = vec![0u8; 84];
        tkhd[76..80].copy_from_slice(&(640u32 << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(480u32 << 16).to_be_bytes());
        let tkhd = bx(b"tkhd", &tkhd);
        let mut mdhd = vec![0u8; 24];
        mdhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mdhd[16..20].copy_from_slice(&total.to_be_bytes());
        let mdhd = bx(b"mdhd", &mdhd);
        let mut h = vec![0u8; 8];
        h.extend_from_slice(b"vide");
        h.extend_from_slice(&[0u8; 13]);
        let hdlr = bx(b"hdlr", &h);
        let avcc = bx(b"avcC", &[1, 66, 0xC0, 31, 0xFF, 0xE0, 0]);
        let mut e = vec![0u8; 78];
        e[24..26].copy_from_slice(&640u16.to_be_bytes());
        e[26..28].copy_from_slice(&480u16.to_be_bytes());
        e.extend_from_slice(&avcc);
        let stsd = bx(b"stsd", &cat(&[u32s(&[0, 1]), bx(b"avc1", &e)]));
        let mut stts = u32s(&[0, s.stts.len() as u32]);
        for r in &s.stts {
            stts.extend(u32s(&[r.0, r.1]));
        }
        let stts = bx(b"stts", &stts);
        let mut stsz = u32s(&[0, 0, n]);
        stsz.extend(u32s(&vec![100; n as usize]));
        let stsz = bx(b"stsz", &stsz);
        let stss = bx(b"stss", &u32s(&[0, 2, 1, 31]));
        let stco = if s.co64 {
            let mut b = u32s(&[0, 1]);
            b.extend_from_slice(&0x1_0000_0000u64.to_be_bytes());
            bx(b"co64", &b)
        } else {
            bx(b"stco", &u32s(&[0, 1, 40]))
        };
        let stbl = bx(b"stbl", &cat(&[stsd, stts, stsz, stss, stco]));
        let minf = bx(b"minf", &stbl);
        let mdia = bx(b"mdia", &cat(&[mdhd, hdlr, minf]));
        let trak = bx(b"trak", &cat(&[tkhd, mdia]));
        bx(b"moov", &cat(&[mvhd, trak]))
    }

    /// A temp file removed on drop, so a panicking test still cleans up.
    struct TmpFile(std::path::PathBuf);

    impl AsRef<std::path::Path> for TmpFile {
        fn as_ref(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TmpFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// A temp directory removed on drop.
    struct TmpDir(std::path::PathBuf);

    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn file(name: &str, bytes: &[u8]) -> TmpFile {
        let p = std::env::temp_dir().join(format!("mp4probe-{}-{name}.mp4", std::process::id()));
        let g = TmpFile(p);
        std::fs::write(&g.0, bytes).unwrap();
        g
    }

    fn spec() -> Spec {
        Spec {
            stts: vec![(30, 33)],
            co64: false,
            big_mdat: false,
        }
    }

    fn build(s: &Spec, moov_first: bool) -> Vec<u8> {
        let ftyp = bx(b"ftyp", b"isom\0\0\0\0isomavc1");
        let mdat = if s.big_mdat {
            bx64(b"mdat", &[7u8; 64])
        } else {
            bx(b"mdat", &[7u8; 64])
        };
        if moov_first {
            cat(&[ftyp, moov(s), mdat])
        } else {
            cat(&[ftyp, mdat, moov(s)])
        }
    }

    #[test]
    fn moov_first_and_last() {
        for first in [true, false] {
            let p = file(&format!("order{first}"), &build(&spec(), first));
            let i = probe(&p).unwrap();
            assert_eq!(i.codec, "avc1");
            assert_eq!((i.width, i.height), (640, 480));
            assert_eq!((i.tkhd_width, i.tkhd_height), (640, 480));
            assert_eq!(i.timescale, 1000);
            assert_eq!(i.sample_count, 30);
            assert!((i.duration_s - 0.99).abs() < 1e-9);
            assert!((i.avg_fps - 30.0 / 0.99).abs() < 1e-6);
            assert_eq!(i.keyframe_count, 2);
            assert_eq!((i.avc_profile, i.avc_compat, i.avc_level), (66, 0xC0, 31));
            assert_eq!(i.min_frame_delta_s, i.max_frame_delta_s);
            assert!(!i.co64);
        }
    }

    #[test]
    fn vfr_deltas() {
        let s = Spec {
            stts: vec![(10, 33), (1, 100), (9, 34)],
            ..spec()
        };
        let p = file("vfr", &build(&s, false));
        let i = probe(&p).unwrap();
        assert_eq!(i.sample_count, 20);
        assert!((i.min_frame_delta_s - 0.033).abs() < 1e-9);
        assert!((i.max_frame_delta_s - 0.1).abs() < 1e-9);
    }

    #[test]
    fn co64_and_largesize_mdat() {
        let s = Spec {
            co64: true,
            big_mdat: true,
            ..spec()
        };
        let p = file("co64", &build(&s, false));
        let i = probe(&p).unwrap();
        assert!(i.co64);
        assert_eq!(i.chunk_count, 1);
        assert_eq!(i.sample_count, 30);
    }

    #[test]
    fn mdat_to_end_of_file() {
        // mdat with size 0 (to EOF), moov before it.
        let mut v = cat(&[bx(b"ftyp", b"isom\0\0\0\0"), moov(&spec())]);
        v.extend_from_slice(&[0, 0, 0, 0]);
        v.extend_from_slice(b"mdat");
        v.extend_from_slice(&[1u8; 20]);
        let p = file("tail", &v);
        assert_eq!(probe(&p).unwrap().sample_count, 30);
    }

    #[test]
    fn truncated_and_garbage_never_panic() {
        let full = build(&spec(), true);
        for cut in [0, 3, 7, 12, 40, full.len() / 2, full.len() - 1] {
            let p = file(&format!("cut{cut}"), &full[..cut]);
            assert!(probe(&p).is_err(), "cut at {cut} accepted");
        }
        // Every truncation of a moov-last file, and byte-flip fuzz, must not panic.
        let last = build(&spec(), false);
        let p = file("fuzz", b"");
        for cut in 0..last.len() {
            std::fs::write(&p, &last[..cut]).unwrap();
            let _ = probe(&p);
        }
        for i in 0..last.len() {
            let mut b = last.clone();
            b[i] ^= 0xFF;
            std::fs::write(&p, &b).unwrap();
            let _ = probe(&p);
        }
        let g = file(
            "garbage",
            &[0xDE, 0xAD, 0xBE, 0xEF, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        );
        assert!(probe(&g).is_err());
        assert!(probe("/nonexistent/x.mp4").is_err());
    }

    #[test]
    fn size_field_larger_than_file() {
        let mut v = build(&spec(), true);
        // ftyp is the first box; blow up the moov size field instead.
        let ftyp_len = u32::from_be_bytes(v[0..4].try_into().unwrap()) as usize;
        v[ftyp_len..ftyp_len + 4].copy_from_slice(&0x7fff_ffffu32.to_be_bytes());
        let p = file("big", &v);
        let e = probe(&p).unwrap_err();
        assert!(e.contains("exceeds"), "{e}");
        // 64-bit size beyond the file.
        let mut w = bx(b"ftyp", b"isom");
        w.extend_from_slice(&1u32.to_be_bytes());
        w.extend_from_slice(b"mdat");
        w.extend_from_slice(&u64::MAX.to_be_bytes());
        let q = file("big64", &w);
        assert!(probe(&q).unwrap_err().contains("exceeds"));
    }

    #[test]
    fn counts_larger_than_boxes_are_errors() {
        let mut v = build(&spec(), true);
        // Find the stts box and claim a huge entry count.
        let at = v.windows(4).position(|w| w == b"stts").unwrap();
        v[at + 8..at + 12].copy_from_slice(&u32::MAX.to_be_bytes());
        let p = file("sttsbig", &v);
        assert!(probe(&p).unwrap_err().contains("stts"));
    }

    #[test]
    fn ffmpeg_clip_matches_ffprobe() {
        let dir = std::env::temp_dir().join(format!("mp4probe-ff-{}", std::process::id()));
        let _guard = TmpDir(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("t.mp4");
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=1:r=30"])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&out)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            eprintln!("note: ffmpeg missing or failed; skipping ffmpeg_clip_matches_ffprobe");
            return;
        }
        let i = probe(&out).unwrap();
        assert_eq!(i.codec, "avc1");
        assert_eq!((i.width, i.height), (320, 240));
        assert_eq!(i.sample_count, 30);
        assert!((i.duration_s - 1.0).abs() < 0.05, "{}", i.duration_s);
        assert!(i.keyframe_count >= 1);
        if let Ok(o) = Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0", "-count_frames"])
            .args([
                "-show_entries",
                "stream=width,height,nb_read_frames,codec_name",
            ])
            .args(["-of", "csv=p=0"])
            .arg(&out)
            .output()
        {
            let t = String::from_utf8_lossy(&o.stdout);
            let f: Vec<&str> = t.trim().split(',').collect();
            assert_eq!(f[0], "h264");
            assert_eq!(f[1], i.width.to_string());
            assert_eq!(f[2], i.height.to_string());
            assert_eq!(f[3], i.sample_count.to_string());
        }
    }
}
