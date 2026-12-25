// SPDX-License-Identifier: MIT
//! Streaming H.264 MP4 writer.
//!
//! Takes Annex-B access units (start codes) with per-frame timestamps and
//! writes a plain (non-fragmented) MP4: `ftyp`, one `mdat` that the sample
//! data is appended to as it arrives, and the `moov` at the very end.
//!
//! Memory: only the sample tables stay in RAM, 8 bytes per sample (a `u32`
//! size and a `u32` timestamp in 90 kHz ticks relative to the first frame),
//! plus 4 bytes for each sync sample. All samples sit in one chunk, so the
//! chunk tables are constant size.
//!
//! Choices:
//! - SPS/PPS are taken from the first access unit that carries both and go
//!   into `avcC`; they are *removed* from the samples (as are AUD NALs).
//!   Later SPS/PPS (repeated before each IDR) are dropped too. A mid-stream
//!   change of resolution is not supported.
//! - Access units before the first IDR (with SPS/PPS known) are dropped.
//! - No B-frames are assumed: decode time equals presentation time. Sample
//!   durations come from the real timestamp differences, so dropped frames
//!   leave a gap; the last sample gets the duration of the one before it.
//!   Timestamps that do not increase are bumped by one tick.
//!
//! **If [`Mp4Writer::finish`] is never called the file is invalid** (it has
//! no `moov`, and the `mdat` size is still a placeholder).

use anyhow::{Context, Result, bail, ensure};
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

const TIMESCALE: u64 = 90_000;
/// `ftyp` (32 bytes) + `mdat` header with 64-bit size (16 bytes).
const MDAT_DATA_START: u64 = 32 + 16;

/// What [`Mp4Writer::finish`] reports about the written file.
#[derive(Debug, Clone, PartialEq)]
pub struct Mp4Info {
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub duration_us: u64,
    pub bytes: u64,
    pub avg_fps: f32,
}

struct Params {
    sps: Vec<u8>,
    pps: Vec<u8>,
    info: SpsInfo,
}

pub struct Mp4Writer {
    out: BufWriter<File>,
    /// Bytes of sample data written to the mdat so far.
    data_len: u64,
    params: Option<Params>,
    sizes: Vec<u32>,
    /// Timestamp of each sample in ticks since the first sample.
    ticks: Vec<u32>,
    /// 0-based indices of IDR samples.
    sync: Vec<u32>,
    first_pts_us: Option<u64>,
}

impl Mp4Writer {
    pub fn create(path: &Path) -> Result<Self> {
        let file = File::create(path).with_context(|| format!("create {}", path.display()))?;
        let mut out = BufWriter::with_capacity(64 * 1024, file);
        let mut hdr = Vec::new();
        bx(&mut hdr, b"ftyp", |b| {
            b.extend_from_slice(b"isom");
            b.extend_from_slice(&512u32.to_be_bytes());
            for brand in [b"isom", b"iso2", b"avc1", b"mp41"] {
                b.extend_from_slice(brand);
            }
        });
        // mdat with a 64-bit size, patched in finish().
        hdr.extend_from_slice(&1u32.to_be_bytes());
        hdr.extend_from_slice(b"mdat");
        hdr.extend_from_slice(&16u64.to_be_bytes());
        debug_assert_eq!(hdr.len() as u64, MDAT_DATA_START);
        out.write_all(&hdr)?;
        Ok(Self {
            out,
            data_len: 0,
            params: None,
            sizes: Vec::new(),
            ticks: Vec::new(),
            sync: Vec::new(),
            first_pts_us: None,
        })
    }

    /// Bytes held by the in-memory sample tables (for tests).
    #[cfg(test)]
    pub fn table_bytes(&self) -> usize {
        4 * (self.sizes.len() + self.ticks.len() + self.sync.len())
    }

    /// Append one access unit (Annex-B, start codes) taken at `pts_us`.
    /// Silently drops it while no IDR with SPS/PPS has been seen yet.
    pub fn write_access_unit(&mut self, annexb: &[u8], pts_us: u64) -> Result<()> {
        let nals = split_annexb(annexb);
        ensure!(!nals.is_empty(), "no Annex-B start code in access unit");
        let (mut sps, mut pps, mut idr) = (None, None, false);
        for n in &nals {
            match n[0] & 0x1f {
                7 => sps = sps.or(Some(*n)),
                8 => pps = pps.or(Some(*n)),
                5 => idr = true,
                _ => {}
            }
        }
        if self.params.is_none()
            && let (Some(s), Some(p)) = (sps, pps)
        {
            let info = parse_sps(s).context("parse SPS")?;
            self.params = Some(Params {
                sps: s.to_vec(),
                pps: p.to_vec(),
                info,
            });
        }
        if self.params.is_none() || (self.sync.is_empty() && !idr) {
            return Ok(());
        }
        let first = *self.first_pts_us.get_or_insert(pts_us);
        let mut tick = (pts_us.saturating_sub(first) * TIMESCALE / 1_000_000) as u32;
        if let Some(&prev) = self.ticks.last() {
            tick = tick.max(prev + 1);
        }
        let mut size = 0u64;
        for n in nals {
            if matches!(n[0] & 0x1f, 7..=9) {
                continue;
            }
            self.out.write_all(&(n.len() as u32).to_be_bytes())?;
            self.out.write_all(n)?;
            size += 4 + n.len() as u64;
        }
        ensure!(size <= u32::MAX as u64, "access unit too large");
        if idr {
            self.sync.push(self.sizes.len() as u32);
        }
        self.sizes.push(size as u32);
        self.ticks.push(tick);
        self.data_len += size;
        Ok(())
    }

    /// Write the `moov`, patch the `mdat` size and close the file.
    pub fn finish(mut self) -> Result<Mp4Info> {
        let params = self
            .params
            .take()
            .context("no IDR frame with SPS/PPS was written")?;
        let n = self.sizes.len();
        // Durations: differences of timestamps, the last repeats the one before.
        let mut durs: Vec<u32> = self.ticks.windows(2).map(|w| w[1] - w[0]).collect();
        durs.push(durs.last().copied().unwrap_or((TIMESCALE / 30) as u32));
        let total_ticks: u64 = durs.iter().map(|&d| d as u64).sum();

        let (w, h) = (params.info.width, params.info.height);
        let mut stbl = Vec::new();
        bx(&mut stbl, b"stsd", |b| {
            b.extend_from_slice(&[0, 0, 0, 0]);
            b.extend_from_slice(&1u32.to_be_bytes());
            bx(b, b"avc1", |b| {
                b.extend_from_slice(&[0; 6]);
                b.extend_from_slice(&1u16.to_be_bytes()); // data reference index
                b.extend_from_slice(&[0; 16]);
                b.extend_from_slice(&(w as u16).to_be_bytes());
                b.extend_from_slice(&(h as u16).to_be_bytes());
                b.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // 72 dpi
                b.extend_from_slice(&0x0048_0000u32.to_be_bytes());
                b.extend_from_slice(&0u32.to_be_bytes());
                b.extend_from_slice(&1u16.to_be_bytes()); // frame count
                b.extend_from_slice(&[0; 32]); // compressor name
                b.extend_from_slice(&0x0018u16.to_be_bytes()); // depth
                b.extend_from_slice(&0xffffu16.to_be_bytes()); // pre_defined
                bx(b, b"avcC", |b| avcc(b, &params));
            });
        });
        bx(&mut stbl, b"stts", |b| {
            let mut runs: Vec<(u32, u32)> = Vec::new();
            for &d in &durs {
                match runs.last_mut() {
                    Some((c, rd)) if *rd == d => *c += 1,
                    _ => runs.push((1, d)),
                }
            }
            b.extend_from_slice(&[0; 4]);
            b.extend_from_slice(&(runs.len() as u32).to_be_bytes());
            for (c, d) in runs {
                b.extend_from_slice(&c.to_be_bytes());
                b.extend_from_slice(&d.to_be_bytes());
            }
        });
        bx(&mut stbl, b"stss", |b| {
            b.extend_from_slice(&[0; 4]);
            b.extend_from_slice(&(self.sync.len() as u32).to_be_bytes());
            for &i in &self.sync {
                b.extend_from_slice(&(i + 1).to_be_bytes());
            }
        });
        bx(&mut stbl, b"stsc", |b| {
            // One chunk holding every sample.
            b.extend_from_slice(&[0; 4]);
            b.extend_from_slice(&1u32.to_be_bytes());
            for v in [1u32, n as u32, 1] {
                b.extend_from_slice(&v.to_be_bytes());
            }
        });
        bx(&mut stbl, b"stsz", |b| {
            b.extend_from_slice(&[0; 8]); // version/flags, sample_size 0 = table
            b.extend_from_slice(&(n as u32).to_be_bytes());
            for &s in &self.sizes {
                b.extend_from_slice(&s.to_be_bytes());
            }
        });
        bx(&mut stbl, b"co64", |b| {
            b.extend_from_slice(&[0; 4]);
            b.extend_from_slice(&1u32.to_be_bytes());
            b.extend_from_slice(&MDAT_DATA_START.to_be_bytes());
        });

        let dur = total_ticks as u32; // movie timescale == media timescale
        let mut moov = Vec::new();
        bx(&mut moov, b"moov", |b| {
            bx(b, b"mvhd", |b| {
                b.extend_from_slice(&[0; 12]); // version/flags, creation, modification
                b.extend_from_slice(&(TIMESCALE as u32).to_be_bytes());
                b.extend_from_slice(&dur.to_be_bytes());
                b.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // rate
                b.extend_from_slice(&0x0100u16.to_be_bytes()); // volume
                b.extend_from_slice(&[0; 10]);
                matrix(b);
                b.extend_from_slice(&[0; 24]);
                b.extend_from_slice(&2u32.to_be_bytes()); // next track id
            });
            bx(b, b"trak", |b| {
                bx(b, b"tkhd", |b| {
                    b.extend_from_slice(&0x0000_0003u32.to_be_bytes()); // enabled, in movie
                    b.extend_from_slice(&[0; 8]);
                    b.extend_from_slice(&1u32.to_be_bytes()); // track id
                    b.extend_from_slice(&0u32.to_be_bytes());
                    b.extend_from_slice(&dur.to_be_bytes());
                    b.extend_from_slice(&[0; 16]);
                    matrix(b);
                    b.extend_from_slice(&(w << 16).to_be_bytes());
                    b.extend_from_slice(&(h << 16).to_be_bytes());
                });
                bx(b, b"mdia", |b| {
                    bx(b, b"mdhd", |b| {
                        b.extend_from_slice(&[0; 12]);
                        b.extend_from_slice(&(TIMESCALE as u32).to_be_bytes());
                        b.extend_from_slice(&dur.to_be_bytes());
                        b.extend_from_slice(&0x55c4u16.to_be_bytes()); // "und"
                        b.extend_from_slice(&[0; 2]);
                    });
                    bx(b, b"hdlr", |b| {
                        b.extend_from_slice(&[0; 8]);
                        b.extend_from_slice(b"vide");
                        b.extend_from_slice(&[0; 12]);
                        b.extend_from_slice(b"VideoHandler\0");
                    });
                    bx(b, b"minf", |b| {
                        bx(b, b"vmhd", |b| {
                            b.extend_from_slice(&1u32.to_be_bytes());
                            b.extend_from_slice(&[0; 8]);
                        });
                        bx(b, b"dinf", |b| {
                            bx(b, b"dref", |b| {
                                b.extend_from_slice(&[0; 4]);
                                b.extend_from_slice(&1u32.to_be_bytes());
                                bx(b, b"url ", |b| b.extend_from_slice(&1u32.to_be_bytes()));
                            });
                        });
                        bx(b, b"stbl", |b| b.extend_from_slice(&stbl));
                    });
                });
            });
        });

        self.out.write_all(&moov)?;
        let mdat_size = 16 + self.data_len;
        let mut file = self.out.into_inner().map_err(|e| e.into_error())?;
        file.seek(SeekFrom::Start(32 + 8))?;
        file.write_all(&mdat_size.to_be_bytes())?;
        file.flush()?;
        let bytes = MDAT_DATA_START + self.data_len + moov.len() as u64;
        let duration_us = total_ticks * 1_000_000 / TIMESCALE;
        Ok(Mp4Info {
            width: w,
            height: h,
            frames: n as u32,
            duration_us,
            bytes,
            avg_fps: if total_ticks == 0 {
                0.0
            } else {
                (n as f64 * TIMESCALE as f64 / total_ticks as f64) as f32
            },
        })
    }
}

/// Write a box: size and type header around what `f` appends.
fn bx(out: &mut Vec<u8>, typ: &[u8; 4], f: impl FnOnce(&mut Vec<u8>)) {
    let start = out.len();
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(typ);
    f(out);
    let size = (out.len() - start) as u32;
    out[start..start + 4].copy_from_slice(&size.to_be_bytes());
}

fn matrix(b: &mut Vec<u8>) {
    for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        b.extend_from_slice(&v.to_be_bytes());
    }
}

fn avcc(b: &mut Vec<u8>, p: &Params) {
    b.extend_from_slice(&[1, p.sps[1], p.sps[2], p.sps[3], 0xff, 0xe1]);
    b.extend_from_slice(&(p.sps.len() as u16).to_be_bytes());
    b.extend_from_slice(&p.sps);
    b.push(1);
    b.extend_from_slice(&(p.pps.len() as u16).to_be_bytes());
    b.extend_from_slice(&p.pps);
    if p.info.high_profile {
        b.push(0xfc | p.info.chroma_format_idc as u8);
        b.push(0xf8 | (p.info.bit_depth_luma - 8) as u8);
        b.push(0xf8 | (p.info.bit_depth_chroma - 8) as u8);
        b.push(0);
    }
}

/// Split an Annex-B buffer into NAL units (without start codes). Trailing
/// zero bytes before the next start code are not part of the NAL.
fn split_annexb(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new(); // (start code position, payload start)
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut nals = Vec::new();
    for (k, &(_, s)) in starts.iter().enumerate() {
        let mut e = starts.get(k + 1).map_or(data.len(), |n| n.0);
        while e > s && data[e - 1] == 0 {
            e -= 1;
        }
        if e > s {
            nals.push(&data[s..e]);
        }
    }
    nals
}

struct SpsInfo {
    width: u32,
    height: u32,
    high_profile: bool,
    chroma_format_idc: u32,
    bit_depth_luma: u32,
    bit_depth_chroma: u32,
}

struct Bits {
    d: Vec<u8>,
    pos: usize,
}

impl Bits {
    /// `nal` includes the header byte; emulation prevention bytes are removed.
    fn new(nal: &[u8]) -> Self {
        let mut d = Vec::with_capacity(nal.len());
        let mut zeros = 0;
        for &b in &nal[1..] {
            if zeros >= 2 && b == 3 {
                zeros = 0;
                continue;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            d.push(b);
        }
        Self { d, pos: 0 }
    }
    fn bit(&mut self) -> Result<u32> {
        let byte = *self.d.get(self.pos / 8).context("SPS truncated")?;
        let v = (byte >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Ok(v as u32)
    }
    fn bits(&mut self, n: u32) -> Result<u32> {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | self.bit()?;
        }
        Ok(v)
    }
    fn ue(&mut self) -> Result<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            ensure!(zeros <= 31, "bad exp-Golomb code in SPS");
        }
        Ok(((1u64 << zeros) - 1 + self.bits(zeros)? as u64) as u32)
    }
    fn se(&mut self) -> Result<i32> {
        let k = self.ue()?;
        Ok(if k & 1 == 1 {
            k.div_ceil(2) as i32
        } else {
            -((k / 2) as i32)
        })
    }
}

fn parse_sps(nal: &[u8]) -> Result<SpsInfo> {
    ensure!(nal.len() >= 5 && nal[0] & 0x1f == 7, "not an SPS");
    let profile = nal[1];
    let mut r = Bits::new(nal);
    r.bits(24)?; // profile, constraints, level
    r.ue()?; // sps id
    let (mut chroma, mut bdl, mut bdc) = (1, 8, 8);
    let high = matches!(
        profile,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
    );
    let mut separate = false;
    if high {
        chroma = r.ue()?;
        if chroma == 3 {
            separate = r.bit()? == 1;
        }
        bdl = r.ue()? + 8;
        bdc = r.ue()? + 8;
        ensure!(bdl <= 14 && bdc <= 14, "bad bit depth");
        r.bit()?; // qpprime_y_zero_transform_bypass
        if r.bit()? == 1 {
            for i in 0..(if chroma != 3 { 8 } else { 12 }) {
                if r.bit()? == 1 {
                    let (mut last, mut next) = (8i32, 8i32);
                    for _ in 0..(if i < 6 { 16 } else { 64 }) {
                        if next != 0 {
                            next = (last + r.se()? + 256) % 256;
                        }
                        if next != 0 {
                            last = next;
                        }
                    }
                }
            }
        }
    }
    r.ue()?; // log2_max_frame_num_minus4
    match r.ue()? {
        0 => {
            r.ue()?;
        }
        1 => {
            r.bit()?;
            r.se()?;
            r.se()?;
            let n = r.ue()?;
            ensure!(n <= 255, "bad SPS");
            for _ in 0..n {
                r.se()?;
            }
        }
        _ => {}
    }
    r.ue()?; // max_num_ref_frames
    r.bit()?; // gaps
    let w_mbs = r.ue()? + 1;
    let h_units = r.ue()? + 1;
    let frame_mbs_only = r.bit()?;
    if frame_mbs_only == 0 {
        r.bit()?; // mb_adaptive_frame_field
    }
    r.bit()?; // direct_8x8_inference
    let (mut cl, mut cr, mut ct, mut cb) = (0, 0, 0, 0);
    if r.bit()? == 1 {
        cl = r.ue()?;
        cr = r.ue()?;
        ct = r.ue()?;
        cb = r.ue()?;
    }
    let chroma_arr = if separate { 0 } else { chroma };
    let (sub_w, sub_h) = match chroma_arr {
        1 => (2, 2),
        2 => (2, 1),
        _ => (1, 1),
    };
    let unit_x = sub_w;
    let unit_y = sub_h * (2 - frame_mbs_only);
    let width = (w_mbs * 16).checked_sub((cl + cr) * unit_x);
    let height = (h_units * 16 * (2 - frame_mbs_only)).checked_sub((ct + cb) * unit_y);
    match (width, height) {
        (Some(w), Some(h)) if w > 0 && h > 0 && w <= 65535 && h <= 65535 => Ok(SpsInfo {
            width: w,
            height: h,
            high_profile: high,
            chroma_format_idc: chroma,
            bit_depth_luma: bdl,
            bit_depth_chroma: bdc,
        }),
        _ => bail!("SPS has an invalid frame size"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct W(Vec<u8>, u32);
    impl W {
        fn bit(&mut self, b: u32) {
            if self.1.is_multiple_of(8) {
                self.0.push(0);
            }
            if b != 0 {
                *self.0.last_mut().unwrap() |= 0x80 >> (self.1 % 8);
            }
            self.1 += 1;
        }
        fn bits(&mut self, v: u32, n: u32) {
            for i in (0..n).rev() {
                self.bit((v >> i) & 1);
            }
        }
        fn ue(&mut self, v: u32) {
            let x = v as u64 + 1;
            let len = 64 - x.leading_zeros();
            self.bits(0, len - 1);
            self.bits(x as u32, len);
        }
        fn finish(mut self) -> Vec<u8> {
            self.bit(1);
            self.0
        }
    }

    fn escape(rbsp: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut zeros = 0;
        for &b in rbsp {
            if zeros >= 2 && b <= 3 {
                out.push(3);
                zeros = 0;
            }
            out.push(b);
            zeros = if b == 0 { zeros + 1 } else { 0 };
        }
        out
    }

    /// High-profile SPS, 64x48 coded and cropped to 60x44
    fn sps() -> Vec<u8> {
        let mut w = W(Vec::new(), 0);
        w.bits(100, 8); // High
        w.bits(0, 8);
        w.bits(40, 8);
        w.ue(0); // id
        w.ue(1); // chroma 4:2:0
        w.ue(0);
        w.ue(0);
        w.bit(0);
        w.bit(0); // no scaling matrix
        w.ue(0); // log2_max_frame_num
        w.ue(2); // poc type 2
        w.ue(1); // refs
        w.bit(0);
        w.ue(3); // 64 wide
        w.ue(2); // 48 high
        w.bit(1); // frame_mbs_only
        w.bit(1); // direct 8x8
        w.bit(1); // cropping
        w.ue(0);
        w.ue(2);
        w.ue(0);
        w.ue(2);
        w.bit(0); // no VUI
        let mut nal = vec![0x67];
        nal.extend(escape(&w.finish()));
        nal
    }

    fn pps() -> Vec<u8> {
        vec![0x68, 0xce, 0x3c, 0x80]
    }

    fn au(idr: bool, with_params: bool, len: usize, seed: u8) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&[0, 0, 0, 1, 0x09, 0xf0]); // AUD
        if with_params {
            v.extend_from_slice(&[0, 0, 0, 1]);
            v.extend(sps());
            v.extend_from_slice(&[0, 0, 1]);
            v.extend(pps());
        }
        v.extend_from_slice(&[0, 0, 0, 1, if idr { 0x65 } else { 0x41 }]);
        v.extend((0..len).map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed) | 0x10));
        v
    }

    /// Per-test directory, removed on drop (also when the test panics).
    struct TmpDir(std::path::PathBuf);

    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tmp(name: &str) -> (TmpDir, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("tv-mp4-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join(name);
        (TmpDir(d), path)
    }

    fn u32at(d: &[u8], o: usize) -> u32 {
        u32::from_be_bytes(d[o..o + 4].try_into().unwrap())
    }

    /// Top-level or nested boxes of `d` as (type, payload range).
    fn boxes(d: &[u8], lo: usize, hi: usize) -> Vec<([u8; 4], usize, usize)> {
        let mut out = Vec::new();
        let mut o = lo;
        while o < hi {
            let mut size = u32at(d, o) as u64;
            let typ: [u8; 4] = d[o + 4..o + 8].try_into().unwrap();
            let mut hdr = 8;
            if size == 1 {
                size = u64::from_be_bytes(d[o + 8..o + 16].try_into().unwrap());
                hdr = 16;
            }
            assert!(
                size >= hdr as u64 && o + size as usize <= hi,
                "bad box {typ:?}"
            );
            out.push((typ, o + hdr, o + size as usize));
            o += size as usize;
        }
        out
    }

    fn find(d: &[u8], lo: usize, hi: usize, t: &[u8; 4]) -> (usize, usize) {
        let b = boxes(d, lo, hi)
            .into_iter()
            .find(|b| &b.0 == t)
            .unwrap_or_else(|| panic!("no {t:?}"));
        (b.1, b.2)
    }

    /// 40 frames at 30 fps (33_333 us), IDR every 10, frame 0 and 10.. with
    /// params; a gap of 5 frame times after frame 19; two junk frames first.
    fn write_sample(path: &Path) -> (Mp4Info, Vec<usize>) {
        let mut w = Mp4Writer::create(path).unwrap();
        w.write_access_unit(&au(false, false, 50, 1), 0).unwrap(); // dropped
        w.write_access_unit(&au(false, false, 50, 2), 1000).unwrap(); // dropped
        let mut lens = Vec::new();
        let mut t = 100_000u64;
        for i in 0..40u32 {
            if i == 20 {
                t += 5 * 33_333;
            }
            let idr = i % 10 == 0;
            let len = 100 + i as usize * 3;
            w.write_access_unit(&au(idr, idr, len, i as u8), t).unwrap();
            lens.push(len + 1 + 4); // NAL + length prefix
            t += 33_333;
        }
        (w.finish().unwrap(), lens)
    }

    #[test]
    fn box_tree_gap_and_moov_after_mdat() {
        let (_dir, path) = tmp("a.mp4");
        let (info, lens) = write_sample(&path);
        let d = std::fs::read(&path).unwrap();
        assert_eq!(info.bytes, d.len() as u64);
        assert_eq!((info.width, info.height, info.frames), (60, 44, 40));

        let top = boxes(&d, 0, d.len());
        let names: Vec<_> = top.iter().map(|b| b.0).collect();
        assert_eq!(names, [*b"ftyp", *b"mdat", *b"moov"]);
        let mdat = top[1];
        let moov = top[2];
        assert_eq!(moov.1 - 8, mdat.2, "moov directly after mdat");
        assert_eq!(mdat.2 - mdat.1, lens.iter().sum::<usize>());

        let (lo, hi) = find(&d, moov.1, moov.2, b"trak");
        let (lo, hi) = find(&d, lo, hi, b"mdia");
        let (lo, hi) = find(&d, lo, hi, b"minf");
        let (lo, hi) = find(&d, lo, hi, b"stbl");
        // stsz
        let (a, b) = find(&d, lo, hi, b"stsz");
        assert_eq!(u32at(&d, a + 4), 0);
        assert_eq!(u32at(&d, a + 8), 40);
        let sizes: Vec<usize> = (0..40)
            .map(|i| u32at(&d, a + 12 + 4 * i) as usize)
            .collect();
        assert_eq!(b - a, 12 + 4 * 40);
        assert_eq!(sizes, lens, "AUD/SPS/PPS stripped, length prefixes counted");
        // stss
        let (a, _) = find(&d, lo, hi, b"stss");
        assert_eq!(u32at(&d, a + 4), 4);
        let ss: Vec<u32> = (0..4).map(|i| u32at(&d, a + 8 + 4 * i)).collect();
        assert_eq!(ss, [1, 11, 21, 31]);
        // stts: 39 gaps; one of 6 frame times
        let (a, _) = find(&d, lo, hi, b"stts");
        let n = u32at(&d, a + 4) as usize;
        let mut durs = Vec::new();
        for i in 0..n {
            let c = u32at(&d, a + 8 + 8 * i);
            let dd = u32at(&d, a + 12 + 8 * i);
            durs.extend(std::iter::repeat_n(dd, c as usize));
        }
        assert_eq!(durs.len(), 40);
        let nominal = 33_333 * 90_000 / 1_000_000;
        let big = durs.iter().filter(|&&x| x > 4 * nominal).count();
        assert_eq!(big, 1);
        let gap = 6 * 33_333 * 90_000 / 1_000_000u64;
        assert!(
            durs[19] as u64 >= gap - 2 && durs[19] as u64 <= gap + 2,
            "gap kept"
        );
        assert_eq!(durs[39], durs[38], "last repeats previous");
        let total: u64 = durs.iter().map(|&x| x as u64).sum();
        assert_eq!(info.duration_us, total * 1_000_000 / 90_000);
        // stsc / co64: one chunk, offset at mdat payload
        let (a, _) = find(&d, lo, hi, b"stsc");
        assert_eq!(
            (u32at(&d, a + 4), u32at(&d, a + 8), u32at(&d, a + 12)),
            (1, 1, 40)
        );
        let (a, _) = find(&d, lo, hi, b"co64");
        let off = u64::from_be_bytes(d[a + 8..a + 16].try_into().unwrap());
        assert_eq!(off as usize, mdat.1);
        // first sample starts with its length prefix and slice header
        assert_eq!(u32at(&d, off as usize) as usize, lens[0] - 4);
        assert_eq!(d[off as usize + 4], 0x65);
        // avcC carries SPS and PPS
        let (a, b) = find(&d, lo, hi, b"stsd");
        let blob = &d[a..b];
        assert!(blob.windows(4).any(|w| w == b"avcC"));
        assert!(blob.windows(sps().len()).any(|w| w == sps().as_slice()));
        assert!(blob.windows(4).any(|w| w == pps().as_slice()));
        assert!(
            info.avg_fps > 20.0 && info.avg_fps < 30.0,
            "{}",
            info.avg_fps
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sps_cropping_and_sizes() {
        let i = parse_sps(&sps()).unwrap();
        assert_eq!((i.width, i.height), (60, 44));
        assert!(parse_sps(&[0x67, 100, 0]).is_err());
    }

    #[test]
    fn tables_do_not_grow_with_mdat() {
        let (_dir, path) = tmp("big.mp4");
        let mut w = Mp4Writer::create(&path).unwrap();
        let mut t = 0u64;
        for i in 0..2000u32 {
            w.write_access_unit(&au(i % 30 == 0, i % 30 == 0, 20_000, i as u8), t)
                .unwrap();
            t += 16_667;
        }
        // ~40 MB of sample data, but the tables hold 8 bytes per sample + 4 per IDR.
        let per_sample = w.table_bytes() as f64 / 2000.0;
        assert!(per_sample <= 8.5, "{per_sample} bytes/sample");
        let held = (w.sizes.capacity() + w.ticks.capacity() + w.sync.capacity()) * 4;
        assert!(held < 2000 * 32, "capacity {held}");
        let info = w.finish().unwrap();
        assert_eq!(info.frames, 2000);
        assert!(info.bytes > 40_000_000);
        assert!((info.avg_fps - 60.0).abs() < 0.1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn errors_without_idr() {
        let (_dir, path) = tmp("none.mp4");
        let mut w = Mp4Writer::create(&path).unwrap();
        w.write_access_unit(&au(false, false, 10, 0), 0).unwrap();
        assert!(w.write_access_unit(b"junk", 1).is_err());
        assert!(w.finish().is_err());
        let _ = std::fs::remove_file(&path);
    }

    // ---- mutation-gap tests (docs/mutants/mp4.md) ----

    impl W {
        fn se(&mut self, v: i32) {
            self.ue(if v > 0 {
                2 * v as u32 - 1
            } else {
                (-2 * v) as u32
            });
        }
    }

    /// One scaling list: absent, "use default" (one delta of -8, which
    /// makes `next` 0 and stops the list) or all-zero deltas to the end.
    #[derive(Clone, Copy)]
    enum Sl {
        Off,
        Stop,
        /// 8 -> 9 -> 0: only stops if `last` follows `next`.
        Chain,
        Full,
    }

    struct Cfg {
        profile: u8,
        chroma: u32,
        separate: bool,
        bdl: u32,
        bdc: u32,
        scaling: Vec<Sl>,
        poc: u32,
        frame_mbs_only: bool,
        w_mbs: u32,
        h_units: u32,
        crop: Option<[u32; 4]>,
    }

    impl Cfg {
        /// 64x48 frame, 4:2:0, 8 bit, no cropping.
        fn base() -> Self {
            Cfg {
                profile: 100,
                chroma: 1,
                separate: false,
                bdl: 0,
                bdc: 0,
                scaling: Vec::new(),
                poc: 2,
                frame_mbs_only: true,
                w_mbs: 4,
                h_units: 3,
                crop: None,
            }
        }

        fn nal(&self) -> Vec<u8> {
            let mut w = W(Vec::new(), 0);
            w.bits(self.profile as u32, 8);
            w.bits(0, 8);
            w.bits(40, 8);
            w.ue(0);
            if matches!(
                self.profile,
                100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
            ) {
                w.ue(self.chroma);
                if self.chroma == 3 {
                    w.bit(self.separate as u32);
                }
                w.ue(self.bdl);
                w.ue(self.bdc);
                w.bit(0);
                if self.scaling.is_empty() {
                    w.bit(0);
                } else {
                    w.bit(1);
                    assert_eq!(self.scaling.len(), if self.chroma != 3 { 8 } else { 12 });
                    for (i, l) in self.scaling.iter().enumerate() {
                        match l {
                            Sl::Off => w.bit(0),
                            Sl::Stop => {
                                w.bit(1);
                                w.se(-8);
                            }
                            Sl::Chain => {
                                w.bit(1);
                                w.se(1);
                                w.se(-9);
                            }
                            Sl::Full => {
                                w.bit(1);
                                for _ in 0..(if i < 6 { 16 } else { 64 }) {
                                    w.se(0);
                                }
                            }
                        }
                    }
                }
            }
            w.ue(0); // log2_max_frame_num
            w.ue(self.poc);
            match self.poc {
                0 => w.ue(5),
                1 => {
                    w.bit(1);
                    w.se(-3);
                    w.se(4);
                    w.ue(2);
                    w.se(1);
                    w.se(-2);
                }
                _ => {}
            }
            w.ue(1); // refs
            w.bit(0);
            w.ue(self.w_mbs - 1);
            w.ue(self.h_units - 1);
            w.bit(self.frame_mbs_only as u32);
            if !self.frame_mbs_only {
                w.bit(0);
            }
            w.bit(1);
            match self.crop {
                Some(c) => {
                    w.bit(1);
                    for v in c {
                        w.ue(v);
                    }
                }
                None => w.bit(0),
            }
            w.bit(0);
            let mut nal = vec![0x67];
            nal.extend(escape(&w.finish()));
            nal
        }

        fn size(&self) -> (u32, u32) {
            let i = parse_sps(&self.nal()).unwrap();
            (i.width, i.height)
        }
    }

    fn lists(n: usize, set: &[(usize, Sl)]) -> Vec<Sl> {
        let mut v = vec![Sl::Off; n];
        for &(i, l) in set {
            v[i] = l;
        }
        v
    }

    fn au_with(sps: &[u8], idr: bool, pts_len: usize) -> Vec<u8> {
        let mut v = vec![0, 0, 0, 1];
        v.extend_from_slice(sps);
        v.extend_from_slice(&[0, 0, 1]);
        v.extend(pps());
        v.extend_from_slice(&[0, 0, 0, 1, if idr { 0x65 } else { 0x41 }]);
        v.extend(vec![0x55; pts_len]);
        v
    }

    fn stbl_of(d: &[u8]) -> (usize, usize) {
        let top = boxes(d, 0, d.len());
        let moov = top.iter().find(|b| &b.0 == b"moov").unwrap();
        let (lo, hi) = find(d, moov.1, moov.2, b"trak");
        let (lo, hi) = find(d, lo, hi, b"mdia");
        let (lo, hi) = find(d, lo, hi, b"minf");
        find(d, lo, hi, b"stbl")
    }

    /// stts as (count, delta) runs.
    fn stts_runs(d: &[u8]) -> Vec<(u32, u32)> {
        let (lo, hi) = stbl_of(d);
        let (a, _) = find(d, lo, hi, b"stts");
        (0..u32at(d, a + 4) as usize)
            .map(|i| (u32at(d, a + 8 + 8 * i), u32at(d, a + 12 + 8 * i)))
            .collect()
    }

    fn write_pts(name: &str, frames: &[(bool, u64)]) -> (Mp4Info, Vec<u8>) {
        let (_dir, path) = tmp(name);
        let mut w = Mp4Writer::create(&path).unwrap();
        for (i, &(idr, pts)) in frames.iter().enumerate() {
            w.write_access_unit(&au(idr, idr, 30 + i, i as u8), pts)
                .unwrap();
        }
        let info = w.finish().unwrap();
        (info, std::fs::read(&path).unwrap())
    }

    #[test]
    fn single_frame_gets_the_nominal_duration() {
        let (info, d) = write_pts("one.mp4", &[(true, 5_000_000)]);
        assert_eq!(stts_runs(&d), [(1, 3000)]);
        assert_eq!(info.frames, 1);
        assert_eq!(info.duration_us, 33_333);
        assert!((info.avg_fps - 30.0).abs() < 1e-3, "{}", info.avg_fps);
    }

    #[test]
    fn equal_deltas_merge_and_a_change_starts_a_run() {
        // 100 ms apart: 9000 ticks each, last repeats.
        let f: Vec<_> = (0..5).map(|i| (i == 0, i * 100_000)).collect();
        let (info, d) = write_pts("runs.mp4", &f);
        assert_eq!(stts_runs(&d), [(5, 9000)]);
        assert_eq!(info.duration_us, 500_000);
        assert!((info.avg_fps - 10.0).abs() < 1e-4, "{}", info.avg_fps);
        // 100, 100, 200, 200, 100(last repeats the one before): three runs.
        let pts = [0u64, 100_000, 200_000, 400_000, 600_000, 700_000];
        let f: Vec<_> = pts.iter().map(|&t| (t == 0, t)).collect();
        let (_, d) = write_pts("runs2.mp4", &f);
        assert_eq!(stts_runs(&d), [(2, 9000), (2, 18000), (2, 9000)]);
    }

    #[test]
    fn timestamps_that_do_not_increase_are_bumped_by_one_tick() {
        let f = [(true, 1000u64), (false, 1000), (false, 900), (false, 5000)];
        let (_, d) = write_pts("bump.mp4", &f);
        // ticks 0, 1, 2, 360: deltas 1, 1, 358, last repeats 358.
        assert_eq!(stts_runs(&d), [(2, 1), (2, 358)]);
    }

    #[test]
    fn stss_stsz_and_header_fields_for_a_small_file() {
        let (info, d) = write_pts("hdr.mp4", &[(true, 0), (false, 100_000), (true, 200_000)]);
        let (lo, hi) = stbl_of(&d);
        let (a, _) = find(&d, lo, hi, b"stss");
        assert_eq!(
            (u32at(&d, a + 4), u32at(&d, a + 8), u32at(&d, a + 12)),
            (2, 1, 3)
        );
        let (a, _) = find(&d, lo, hi, b"stsz");
        assert_eq!(u32at(&d, a + 8), 3);
        // sizes: 4 + 1 + (30 + i) payload bytes.
        assert_eq!(
            (u32at(&d, a + 12), u32at(&d, a + 16), u32at(&d, a + 20)),
            (35, 36, 37)
        );
        // mvhd / tkhd / mdhd carry timescale, duration and the 16.16 size.
        let top = boxes(&d, 0, d.len());
        let moov = top.iter().find(|b| &b.0 == b"moov").unwrap();
        let (a, _) = find(&d, moov.1, moov.2, b"mvhd");
        assert_eq!((u32at(&d, a + 12), u32at(&d, a + 16)), (90_000, 27_000));
        let (tl, th) = find(&d, moov.1, moov.2, b"trak");
        let (a, _) = find(&d, tl, th, b"tkhd");
        assert_eq!(u32at(&d, a), 3);
        assert_eq!(u32at(&d, a + 12), 1, "track id");
        assert_eq!(u32at(&d, a + 20), 27_000);
        assert_eq!((u32at(&d, a + 76), u32at(&d, a + 80)), (60 << 16, 44 << 16));
        let (ml, mh) = find(&d, tl, th, b"mdia");
        let (a, _) = find(&d, ml, mh, b"mdhd");
        assert_eq!((u32at(&d, a + 12), u32at(&d, a + 16)), (90_000, 27_000));
        // sample entry size
        let (a, _) = find(&d, lo, hi, b"stsd");
        assert_eq!((d[a + 8 + 8 + 24], d[a + 8 + 8 + 25]), (0, 60));
        assert_eq!((d[a + 8 + 8 + 26], d[a + 8 + 8 + 27]), (0, 44));
        assert_eq!(info.frames, 3);
    }

    #[test]
    fn frames_before_the_first_idr_are_dropped_even_with_params() {
        let (_dir, path) = tmp("pre.mp4");
        let mut w = Mp4Writer::create(&path).unwrap();
        // params present but a non-IDR slice: dropped, params remembered.
        w.write_access_unit(&au_with(&sps(), false, 10), 0).unwrap();
        w.write_access_unit(&au(false, false, 10, 0), 10).unwrap();
        assert!(w.sizes.is_empty() && w.sync.is_empty());
        w.write_access_unit(&au(true, false, 10, 0), 20).unwrap();
        w.write_access_unit(&au(false, false, 10, 0), 40).unwrap();
        assert_eq!((w.sizes.len(), w.sync.len()), (2, 1));
        assert_eq!(w.data_len, 2 * 15);
        // an IDR without SPS/PPS before any params is dropped as well.
        let (_dir2, path2) = tmp("pre2.mp4");
        let mut w = Mp4Writer::create(&path2).unwrap();
        w.write_access_unit(&au(true, false, 10, 0), 0).unwrap();
        assert!(w.sizes.is_empty());
        // SPS without PPS does not count as params.
        let mut only_sps = vec![0, 0, 0, 1];
        only_sps.extend(sps());
        only_sps.extend_from_slice(&[0, 0, 1, 0x65, 1, 2, 3]);
        w.write_access_unit(&only_sps, 5).unwrap();
        assert!(w.params.is_none() && w.sizes.is_empty());
    }

    #[test]
    fn avcc_tail_for_high_profiles_only() {
        let mut hi = Cfg::base();
        hi.chroma = 2;
        hi.bdl = 2;
        hi.bdc = 3;
        let mut out = Vec::new();
        let p = Params {
            sps: hi.nal(),
            pps: pps(),
            info: parse_sps(&hi.nal()).unwrap(),
        };
        avcc(&mut out, &p);
        let n = out.len();
        assert_eq!(&out[..6], &[1, 100, 0, 40, 0xff, 0xe1]);
        assert_eq!(&out[n - 4..], &[0xfc | 2, 0xf8 | 2, 0xf8 | 3, 0]);
        // Baseline profile has no chroma/bit-depth tail.
        let mut lo = Cfg::base();
        lo.profile = 66;
        let p = Params {
            sps: lo.nal(),
            pps: pps(),
            info: parse_sps(&lo.nal()).unwrap(),
        };
        let mut out2 = Vec::new();
        avcc(&mut out2, &p);
        assert_eq!(out2.len(), 6 + 2 + p.sps.len() + 1 + 2 + p.pps.len());
        assert_eq!(&out2[out2.len() - 4..], &pps()[..]);
    }

    #[test]
    fn split_annexb_edges() {
        let d = [
            0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 9, 0, 0,
        ];
        let n = split_annexb(&d);
        assert_eq!(n, [&[0x67u8, 1, 2][..], &[0x68, 3][..], &[0x65, 9][..]]);
        // junk before the first start code is ignored; zeros inside survive.
        let n = split_annexb(&[7, 7, 0, 0, 1, 0x41, 0, 5, 0, 0, 1, 0x42]);
        assert_eq!(n, [&[0x41u8, 0, 5][..], &[0x42][..]]);
        // empty NALs are skipped (start code directly followed by another).
        assert_eq!(split_annexb(&[0, 0, 1, 0, 0, 1, 9]), [&[9u8][..]]);
        assert_eq!(split_annexb(&[0, 0, 1, 0, 0, 0, 1, 9]), [&[9u8][..]]);
        // a start code that ends the buffer exactly, or none at all.
        assert!(split_annexb(&[1, 2, 0, 0, 1]).is_empty());
        assert!(split_annexb(&[0, 0, 1]).is_empty());
        assert!(split_annexb(&[0, 0, 2, 1, 2, 3]).is_empty());
        assert!(split_annexb(&[0, 1, 0, 1]).is_empty());
        // a one-byte NAL at the very end.
        assert_eq!(split_annexb(&[0, 0, 1, 0x65]), [&[0x65u8][..]]);
        // start codes never overlap: 00 00 00 00 01 is one code.
        assert_eq!(split_annexb(&[0, 0, 0, 0, 1, 5]), [&[5u8][..]]);
        assert_eq!(split_annexb(&[0, 0, 1, 5, 0, 0, 1, 6]).len(), 2);
    }

    #[test]
    fn bit_reader_values() {
        let mut w = W(Vec::new(), 0);
        w.bits(0b1011, 4);
        for v in [0u32, 1, 2, 3, 6, 7, 254, 255, 70_000] {
            w.ue(v);
        }
        for v in [0i32, 1, -1, 2, -2, 3, -3, 100, -100] {
            w.se(v);
        }
        w.bits(0xABCD, 16);
        let mut nal = vec![0x67];
        nal.extend(w.finish());
        let mut r = Bits::new(&nal);
        assert_eq!(r.bits(4).unwrap(), 0b1011);
        for v in [0u32, 1, 2, 3, 6, 7, 254, 255, 70_000] {
            assert_eq!(r.ue().unwrap(), v);
        }
        for v in [0i32, 1, -1, 2, -2, 3, -3, 100, -100] {
            assert_eq!(r.se().unwrap(), v);
        }
        assert_eq!(r.bits(16).unwrap(), 0xABCD);
        assert_eq!(r.bit().unwrap(), 1); // stop bit
        assert!(r.bit().is_err() || r.bits(8).is_err());
        // single bits come out MSB first
        let mut r = Bits::new(&[0x67, 0b1000_0001, 0x40]);
        let got: Vec<u32> = (0..10).map(|_| r.bit().unwrap()).collect();
        assert_eq!(got, [1, 0, 0, 0, 0, 0, 0, 1, 0, 1]);
        // 32 leading zeros is not a valid code
        let mut r = Bits::new(&[0x67, 0, 0, 0, 0, 0x80]);
        assert!(r.ue().is_err());
    }

    #[test]
    fn emulation_prevention_bytes_are_removed() {
        let mut r = Bits::new(&[0x67, 0, 0, 3, 1, 0, 3, 0, 0, 3, 3]);
        let got: Vec<u32> = (0..8).map(|_| r.bits(8).unwrap()).collect();
        // 00 00 [03] 01 | 00 [03 stays: only one zero before it] | 00 00 [03] 03
        assert_eq!(got, [0, 0, 1, 0, 3, 0, 0, 3]);
        let mut r = Bits::new(&[0x67, 3, 0, 0, 3, 0, 0, 0]);
        // a 03 not preceded by two zeros is data; after a removed 03 the
        // zero count restarts.
        assert_eq!(r.bits(8).unwrap(), 3);
        assert_eq!(r.bits(16).unwrap(), 0);
        assert_eq!(r.bits(16).unwrap(), 0);
    }

    #[test]
    fn sps_chroma_formats_and_crop_units() {
        // 64x48 coded; chroma 4:2:0 crops in units of 2, 4:2:2 2x1, 4:4:4 1x1.
        let mut c = Cfg::base();
        c.crop = Some([1, 2, 3, 4]);
        assert_eq!(c.size(), (64 - 6, 48 - 14));
        c.chroma = 2;
        assert_eq!(c.size(), (64 - 6, 48 - 7));
        c.chroma = 0;
        assert_eq!(c.size(), (64 - 3, 48 - 7));
        c.chroma = 3;
        assert_eq!(c.size(), (64 - 3, 48 - 7));
        // separate colour planes behave like monochrome (unit 1x1).
        c.chroma = 3;
        c.separate = true;
        assert_eq!(c.size(), (64 - 3, 48 - 7));
        // 4:2:0 with separate_colour_plane flag absent: flag bit not read.
        let mut c = Cfg::base();
        c.crop = Some([1, 0, 0, 0]);
        assert_eq!(c.size(), (62, 48));
    }

    #[test]
    fn sps_interlaced_doubles_height_and_vertical_crop() {
        let mut c = Cfg::base();
        c.frame_mbs_only = false;
        assert_eq!(c.size(), (64, 96));
        c.crop = Some([0, 0, 1, 2]);
        assert_eq!(c.size(), (64, 96 - 3 * 4));
        c.chroma = 3;
        assert_eq!(c.size(), (64, 96 - 3 * 2));
    }

    #[test]
    fn sps_bit_depths_and_profiles() {
        let mut c = Cfg::base();
        c.bdl = 2;
        c.bdc = 3;
        let i = parse_sps(&c.nal()).unwrap();
        assert_eq!((i.bit_depth_luma, i.bit_depth_chroma), (10, 11));
        assert_eq!(i.chroma_format_idc, 1);
        assert!(i.high_profile);
        c.bdl = 7; // 15 bits
        assert!(parse_sps(&c.nal()).is_err());
        c.bdl = 6;
        c.bdc = 7;
        assert!(parse_sps(&c.nal()).is_err());
        c.bdc = 6;
        assert_eq!(parse_sps(&c.nal()).unwrap().bit_depth_luma, 14);
        // Baseline/Main have none of the high-profile fields.
        for p in [66u8, 77, 88] {
            let mut c = Cfg::base();
            c.profile = p;
            let i = parse_sps(&c.nal()).unwrap();
            assert!(!i.high_profile, "profile {p}");
            assert_eq!((i.width, i.height), (64, 48));
            assert_eq!((i.bit_depth_luma, i.chroma_format_idc), (8, 1));
        }
        for p in [
            100u8, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135,
        ] {
            let mut c = Cfg::base();
            c.profile = p;
            assert!(parse_sps(&c.nal()).unwrap().high_profile, "profile {p}");
        }
    }

    #[test]
    fn sps_scaling_lists_are_skipped_exactly() {
        // 8 lists (not 4:4:4): 0..6 hold 16 entries, 6 and 7 hold 64.
        for set in [
            vec![(0, Sl::Full)],
            vec![(5, Sl::Full)],
            vec![(6, Sl::Full)],
            vec![(7, Sl::Full)],
            vec![(1, Sl::Stop), (6, Sl::Full), (7, Sl::Stop)],
            vec![(0, Sl::Stop), (2, Sl::Stop)],
            vec![(3, Sl::Chain), (6, Sl::Chain), (7, Sl::Full)],
        ] {
            let mut c = Cfg::base();
            c.scaling = lists(8, &set);
            assert_eq!(c.size(), (64, 48));
        }
        // 4:4:4 has 12 lists; the last four hold 64 entries.
        let mut c = Cfg::base();
        c.chroma = 3;
        c.scaling = lists(12, &[(8, Sl::Full), (11, Sl::Full), (7, Sl::Stop)]);
        c.crop = Some([1, 1, 0, 0]);
        assert_eq!(c.size(), (62, 48));
    }

    #[test]
    fn sps_poc_types() {
        for poc in [0, 1, 2, 3] {
            let mut c = Cfg::base();
            c.poc = poc;
            c.crop = Some([0, 1, 0, 1]);
            assert_eq!(c.size(), (62, 46), "poc {poc}");
        }
    }

    #[test]
    fn sps_size_limits() {
        // no VUI-crop that eats the whole frame, or more
        for crop in [
            [16, 16, 0, 0],
            [0, 0, 12, 12],
            [20, 20, 0, 0],
            [0, 0, 30, 30],
        ] {
            let mut c = Cfg::base();
            c.crop = Some(crop);
            assert!(parse_sps(&c.nal()).is_err(), "{crop:?}");
        }
        // one pixel left is fine (4:4:4 so a unit is one pixel)
        let mut c = Cfg::base();
        c.chroma = 3;
        c.crop = Some([63, 0, 47, 0]);
        assert_eq!(c.size(), (1, 1));
        // 65535 wide fits, 65536 and wider do not.
        let mut c = Cfg::base();
        c.chroma = 3;
        c.w_mbs = 4096;
        c.crop = Some([1, 0, 0, 0]);
        assert_eq!(c.size().0, 65535);
        c.crop = None;
        assert!(parse_sps(&c.nal()).is_err());
        let mut c = Cfg::base();
        c.chroma = 3;
        c.h_units = 4096;
        c.crop = Some([0, 0, 1, 0]);
        assert_eq!(c.size().1, 65535);
        c.crop = None;
        assert!(parse_sps(&c.nal()).is_err());
        // not an SPS, or too short
        assert!(parse_sps(&[0x68, 1, 2, 3, 4]).is_err());
        assert!(parse_sps(&[0x67, 66, 0, 40]).is_err());
        assert!(parse_sps(&[0x67, 66, 0, 40, 0]).is_err());
    }

    #[test]
    fn ffprobe_reads_it() {
        let Ok(out) = std::process::Command::new("ffprobe")
            .arg("-version")
            .output()
        else {
            eprintln!("ffprobe missing, skipped");
            return;
        };
        if !out.status.success() {
            return;
        }
        let (_dir, path) = tmp("probe.mp4");
        let (info, _) = write_sample(&path);
        let out = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-count_packets",
                "-select_streams",
                "v:0",
                "-show_entries",
            ])
            .arg("stream=codec_name,nb_read_packets,width,height:format=duration")
            .args(["-of", "default=nw=1"])
            .arg(&path)
            .output()
            .unwrap();
        let s = String::from_utf8_lossy(&out.stdout);
        assert!(s.contains("codec_name=h264"), "{s}");
        assert!(s.contains("nb_read_packets=40"), "{s}");
        assert!(s.contains("width=60") && s.contains("height=44"), "{s}");
        let dur: f64 = s
            .lines()
            .find_map(|l| l.strip_prefix("duration="))
            .unwrap()
            .parse()
            .unwrap();
        assert!((dur - info.duration_us as f64 / 1e6).abs() < 0.05, "{s}");
        let _ = std::fs::remove_file(&path);
    }
}
