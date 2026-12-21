// SPDX-License-Identifier: MIT
//! H.264 sequence parameter set (SPS) parser.
//!
//! Used to check what a hardware encoder actually emitted (profile, level,
//! picture size, frame rate) so a recording never claims a mode its stream
//! does not have. Only the SPS is parsed; slices are never decoded.
//!
//! [`find_sps`] scans an Annex-B byte stream (start codes `00 00 01` and
//! `00 00 00 01`); [`parse_sps`] takes one SPS NAL unit, with or without its
//! one-byte NAL header. All input problems are errors, never panics.

#![allow(dead_code)]

use std::fmt;

/// What an SPS says about the stream.
#[derive(Debug, Clone, PartialEq)]
pub struct Sps {
    pub profile_idc: u8,
    /// constraint_set0..5 flags and the two reserved bits, as in the byte.
    pub constraint_flags: u8,
    pub level_idc: u8,
    pub sps_id: u32,
    /// 1 (4:2:0) unless a high profile says otherwise.
    pub chroma_format_idc: u32,
    /// Displayed width in pixels, after frame cropping.
    pub width: u32,
    /// Displayed height in pixels, after frame cropping.
    pub height: u32,
    pub frame_mbs_only: bool,
    /// `num_units_in_tick` / `time_scale` from the VUI, when present.
    pub timing: Option<Timing>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    pub num_units_in_tick: u32,
    pub time_scale: u32,
    pub fixed_frame_rate: bool,
}

impl Sps {
    /// Frames per second from the VUI timing (`time_scale / (2 * num_units_in_tick)`).
    pub fn fps(&self) -> Option<f64> {
        let t = self.timing?;
        if t.num_units_in_tick == 0 || t.time_scale == 0 {
            return None;
        }
        Some(f64::from(t.time_scale) / (2.0 * f64::from(t.num_units_in_tick)))
    }

    /// Profile name such as "High" or "Constrained Baseline".
    pub fn profile_name(&self) -> &'static str {
        let cs = |n: u8| self.constraint_flags & (0x80 >> n) != 0;
        match self.profile_idc {
            66 if cs(1) => "Constrained Baseline",
            66 => "Baseline",
            77 => "Main",
            88 => "Extended",
            100 if cs(4) && cs(5) => "Constrained High",
            100 => "High",
            110 => "High 10",
            122 => "High 4:2:2",
            244 => "High 4:4:4 Predictive",
            44 => "CAVLC 4:4:4 Intra",
            83 => "Scalable Baseline",
            86 => "Scalable High",
            118 => "Multiview High",
            128 => "Stereo High",
            _ => "Unknown",
        }
    }

    /// Level as written in specs: 42 -> "4.2", level 1b recognised.
    pub fn level_string(&self) -> String {
        let is_1b = self.level_idc == 11
            && matches!(self.profile_idc, 66 | 77 | 88)
            && self.constraint_flags & 0x10 != 0;
        if is_1b || self.level_idc == 9 {
            return "1b".to_string();
        }
        format!("{}.{}", self.level_idc / 10, self.level_idc % 10)
    }
}

impl fmt::Display for Sps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} @{} {}x{}",
            self.profile_name(),
            self.level_string(),
            self.width,
            self.height
        )?;
        if let Some(fps) = self.fps() {
            write!(f, " {fps:.2} fps")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpsError {
    /// Ran out of bits at this stage of parsing.
    Truncated(&'static str),
    /// A field has a value no valid SPS has.
    Invalid(&'static str),
    /// No SPS NAL unit in the stream.
    NotFound,
}

impl fmt::Display for SpsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpsError::Truncated(w) => write!(f, "SPS truncated in {w}"),
            SpsError::Invalid(w) => write!(f, "invalid SPS: {w}"),
            SpsError::NotFound => write!(f, "no SPS NAL unit found"),
        }
    }
}

impl std::error::Error for SpsError {}

/// Scan an Annex-B stream and parse the first SPS (NAL type 7).
pub fn find_sps(stream: &[u8]) -> Result<Sps, SpsError> {
    let mut last_err = SpsError::NotFound;
    for nal in annexb_nals(stream) {
        if nal.first().is_some_and(|b| b & 0x80 == 0 && b & 0x1f == 7) {
            match parse_sps(nal) {
                Ok(s) => return Ok(s),
                Err(e) => last_err = e,
            }
        }
    }
    Err(last_err)
}

/// Split an Annex-B stream into NAL units (start codes removed, trailing
/// zero bytes before the next start code trimmed).
fn annexb_nals(data: &[u8]) -> Vec<&[u8]> {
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
    let mut out = Vec::with_capacity(starts.len());
    for (n, &(_, s)) in starts.iter().enumerate() {
        let mut e = starts.get(n + 1).map_or(data.len(), |&(p, _)| p);
        while e > s && data[e - 1] == 0 {
            e -= 1;
        }
        if e > s {
            out.push(&data[s..e]);
        }
    }
    out
}

/// Parse one SPS. `raw` may start with the NAL header byte (`0x67` etc.);
/// it is recognised by its NAL type being 7, which no profile_idc looks like.
pub fn parse_sps(raw: &[u8]) -> Result<Sps, SpsError> {
    let body = match raw.first() {
        Some(&b) if b & 0x80 == 0 && b & 0x1f == 7 => &raw[1..],
        Some(_) => raw,
        None => return Err(SpsError::Truncated("empty input")),
    };
    let rbsp = unescape(body);
    parse_rbsp(&rbsp)
}

/// Remove emulation-prevention bytes (`00 00 03` -> `00 00`).
fn unescape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut zeros = 0;
    for &b in data {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if b == 0 { zeros + 1 } else { 0 };
        out.push(b);
    }
    out
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize, // bit position
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bits { data, pos: 0 }
    }

    fn bit(&mut self, what: &'static str) -> Result<u32, SpsError> {
        let byte = *self
            .data
            .get(self.pos / 8)
            .ok_or(SpsError::Truncated(what))?;
        let b = (byte >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Ok(u32::from(b))
    }

    fn flag(&mut self, what: &'static str) -> Result<bool, SpsError> {
        Ok(self.bit(what)? == 1)
    }

    fn bits(&mut self, n: u32, what: &'static str) -> Result<u32, SpsError> {
        debug_assert!(n <= 32);
        let mut v: u64 = 0;
        for _ in 0..n {
            v = (v << 1) | u64::from(self.bit(what)?);
        }
        Ok(v as u32)
    }

    fn skip(&mut self, n: usize, what: &'static str) -> Result<(), SpsError> {
        if self.pos + n > self.data.len() * 8 {
            return Err(SpsError::Truncated(what));
        }
        self.pos += n;
        Ok(())
    }

    /// Unsigned Exp-Golomb; values up to 2^32 - 2.
    fn ue(&mut self, what: &'static str) -> Result<u32, SpsError> {
        let mut zeros = 0u32;
        while self.bit(what)? == 0 {
            zeros += 1;
            if zeros > 32 {
                return Err(SpsError::Invalid(what));
            }
        }
        if zeros == 0 {
            return Ok(0);
        }
        let rest = u64::from(self.bits_u64(zeros, what)?);
        let v = (1u64 << zeros) - 1 + rest;
        u32::try_from(v).map_err(|_| SpsError::Invalid(what))
    }

    fn bits_u64(&mut self, n: u32, what: &'static str) -> Result<u32, SpsError> {
        // n <= 32 here
        self.bits(n, what)
    }

    /// Signed Exp-Golomb (value only matters for skipping).
    fn se(&mut self, what: &'static str) -> Result<i64, SpsError> {
        let k = i64::from(self.ue(what)?);
        Ok(if k & 1 == 1 { (k + 1) / 2 } else { -(k / 2) })
    }
}

fn skip_scaling_list(r: &mut Bits, size: usize) -> Result<(), SpsError> {
    let (mut last, mut next) = (8i64, 8i64);
    for _ in 0..size {
        if next != 0 {
            let delta = r.se("scaling list")?;
            next = (last + delta + 256).rem_euclid(256);
        }
        if next != 0 {
            last = next;
        }
    }
    Ok(())
}

fn parse_rbsp(d: &[u8]) -> Result<Sps, SpsError> {
    let mut r = Bits::new(d);
    let profile_idc = r.bits(8, "profile_idc")? as u8;
    let constraint_flags = r.bits(8, "constraint flags")? as u8;
    let level_idc = r.bits(8, "level_idc")? as u8;
    let sps_id = r.ue("sps_id")?;
    if sps_id > 31 {
        return Err(SpsError::Invalid("seq_parameter_set_id"));
    }

    let mut chroma_format_idc = 1;
    let mut separate_planes = false;
    if matches!(
        profile_idc,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
    ) {
        chroma_format_idc = r.ue("chroma_format_idc")?;
        if chroma_format_idc > 3 {
            return Err(SpsError::Invalid("chroma_format_idc"));
        }
        if chroma_format_idc == 3 {
            separate_planes = r.flag("separate_colour_plane_flag")?;
        }
        let bd_luma = r.ue("bit_depth_luma")?;
        let bd_chroma = r.ue("bit_depth_chroma")?;
        if bd_luma > 6 || bd_chroma > 6 {
            return Err(SpsError::Invalid("bit depth"));
        }
        r.skip(1, "qpprime_y_zero_transform_bypass")?;
        if r.flag("seq_scaling_matrix_present")? {
            let n = if chroma_format_idc != 3 { 8 } else { 12 };
            for i in 0..n {
                if r.flag("scaling_list_present")? {
                    skip_scaling_list(&mut r, if i < 6 { 16 } else { 64 })?;
                }
            }
        }
    }

    r.ue("log2_max_frame_num")?;
    let poc_type = r.ue("pic_order_cnt_type")?;
    match poc_type {
        0 => {
            r.ue("log2_max_poc_lsb")?;
        }
        1 => {
            r.skip(1, "delta_pic_order_always_zero")?;
            r.se("offset_for_non_ref_pic")?;
            r.se("offset_for_top_to_bottom_field")?;
            let n = r.ue("num_ref_frames_in_poc_cycle")?;
            if n > 255 {
                return Err(SpsError::Invalid("num_ref_frames_in_pic_order_cnt_cycle"));
            }
            for _ in 0..n {
                r.se("offset_for_ref_frame")?;
            }
        }
        2 => {}
        _ => return Err(SpsError::Invalid("pic_order_cnt_type")),
    }
    r.ue("max_num_ref_frames")?;
    r.skip(1, "gaps_in_frame_num_allowed")?;

    let width_mbs = r.ue("pic_width_in_mbs")?.checked_add(1);
    let height_map_units = r.ue("pic_height_in_map_units")?.checked_add(1);
    let (width_mbs, height_map_units) = match (width_mbs, height_map_units) {
        (Some(w), Some(h)) if w <= 4096 && h <= 4096 => (w, h),
        _ => return Err(SpsError::Invalid("picture size")),
    };
    let frame_mbs_only = r.flag("frame_mbs_only_flag")?;
    if !frame_mbs_only {
        r.skip(1, "mb_adaptive_frame_field_flag")?;
    }
    r.skip(1, "direct_8x8_inference_flag")?;

    let (mut cl, mut cr, mut ct, mut cb) = (0u32, 0u32, 0u32, 0u32);
    if r.flag("frame_cropping_flag")? {
        cl = r.ue("frame_crop_left")?;
        cr = r.ue("frame_crop_right")?;
        ct = r.ue("frame_crop_top")?;
        cb = r.ue("frame_crop_bottom")?;
    }

    let full_w = width_mbs * 16;
    let full_h = height_map_units * 16 * if frame_mbs_only { 1 } else { 2 };
    let chroma_array = if separate_planes {
        0
    } else {
        chroma_format_idc
    };
    let (sub_w, sub_h) = match chroma_array {
        1 => (2u64, 2u64),
        2 => (2, 1),
        _ => (1, 1),
    };
    let unit_x = sub_w;
    let unit_y = sub_h * if frame_mbs_only { 1 } else { 2 };
    let crop_x = (u64::from(cl) + u64::from(cr)) * unit_x;
    let crop_y = (u64::from(ct) + u64::from(cb)) * unit_y;
    if crop_x >= u64::from(full_w) || crop_y >= u64::from(full_h) {
        return Err(SpsError::Invalid("frame cropping larger than picture"));
    }
    let width = full_w - crop_x as u32;
    let height = full_h - crop_y as u32;

    let timing = if r.flag("vui_parameters_present_flag")? {
        parse_vui(&mut r)?
    } else {
        None
    };

    Ok(Sps {
        profile_idc,
        constraint_flags,
        level_idc,
        sps_id,
        chroma_format_idc,
        width,
        height,
        frame_mbs_only,
        timing,
    })
}

fn parse_vui(r: &mut Bits) -> Result<Option<Timing>, SpsError> {
    if r.flag("aspect_ratio_info_present")? && r.bits(8, "aspect_ratio_idc")? == 255 {
        r.skip(32, "sar")?;
    }
    if r.flag("overscan_info_present")? {
        r.skip(1, "overscan_appropriate")?;
    }
    if r.flag("video_signal_type_present")? {
        r.skip(4, "video_format")?;
        if r.flag("colour_description_present")? {
            r.skip(24, "colour_description")?;
        }
    }
    if r.flag("chroma_loc_info_present")? {
        r.ue("chroma_sample_loc_top")?;
        r.ue("chroma_sample_loc_bottom")?;
    }
    if !r.flag("timing_info_present_flag")? {
        return Ok(None);
    }
    let num_units_in_tick = r.bits(32, "num_units_in_tick")?;
    let time_scale = r.bits(32, "time_scale")?;
    let fixed_frame_rate = r.flag("fixed_frame_rate_flag")?;
    Ok(Some(Timing {
        num_units_in_tick,
        time_scale,
        fixed_frame_rate,
    }))
}

/// What a recording mode says it produces, to compare with the real SPS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModeClaim {
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub level_idc: u8,
    /// `None` = profile not claimed.
    pub profile_idc: Option<u8>,
}

/// Relative fps tolerance (0.5 %): 29.97 vs 30 is fine, 30 vs 60 is not.
const FPS_TOLERANCE: f64 = 0.005;

/// Plain-English lines for every way the stream differs from the claim;
/// empty when it is what the mode claims. A stream without VUI timing is not
/// a mismatch (see [`notes`]).
pub fn mismatches(sps: &Sps, c: &ModeClaim) -> Vec<String> {
    let mut v = Vec::new();
    if (sps.width, sps.height) != (c.w, c.h) {
        v.push(format!(
            "size {}x{} != claimed {}x{}",
            sps.width, sps.height, c.w, c.h
        ));
    }
    if sps.level_idc != c.level_idc {
        v.push(format!(
            "level {} != claimed {}",
            sps.level_string(),
            c.level_idc
        ));
    }
    if let Some(p) = c.profile_idc
        && sps.profile_idc != p
    {
        v.push(format!(
            "profile {} (idc {}) != claimed idc {p}",
            sps.profile_name(),
            sps.profile_idc
        ));
    }
    if let Some(f) = sps.fps()
        && (f - c.fps).abs() > c.fps.abs() * FPS_TOLERANCE
    {
        v.push(format!("fps {f:.2} != claimed {}", c.fps));
    }
    v
}

/// Non-failing remarks, e.g. that the fps could not be verified.
pub fn notes(sps: &Sps, _c: &ModeClaim) -> Vec<String> {
    if sps.fps().is_none() {
        vec!["stream carries no timing, fps unverified".into()]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Vectors built with an independent bit writer (script, not ffmpeg); each
    // starts with the NAL header 0x67. Emulation-prevention bytes are in place.
    // 1920x1080 High@4.2: 1088 coded rows, 4 crop units (8 px) at the bottom.
    const SPS_1080_HIGH: &[u8] = &[
        0x67, 0x64, 0x00, 0x2a, 0xac, 0xe5, 0x01, 0xe0, 0x08, 0x9f, 0x95,
    ];
    // 1280x720 Main@3.1, constraint_set1, no VUI.
    const SPS_720_MAIN: &[u8] = &[0x67, 0x4d, 0x40, 0x1f, 0xf2, 0x80, 0xa0, 0x0b, 0x72];
    // As the first, with VUI timing: num_units_in_tick=1, time_scale=120.
    const SPS_VUI_60: &[u8] = &[
        0x67, 0x64, 0x00, 0x2a, 0xac, 0xe5, 0x01, 0xe0, 0x08, 0x9f, 0x96, 0x10, 0x00, 0x00, 0x03,
        0x00, 0x10, 0x00, 0x00, 0x07, 0x88, 0x80,
    ];
    // 1920x1080 Main@4.0, field coding (frame_mbs_only=0), cropped in field units.
    const SPS_INTERLACED: &[u8] = &[0x67, 0x4d, 0x00, 0x28, 0xf2, 0x80, 0xf0, 0x08, 0x8f, 0xb4];

    #[test]
    fn high_1080_cropped() {
        let s = parse_sps(SPS_1080_HIGH).unwrap();
        assert_eq!((s.width, s.height), (1920, 1080));
        assert_eq!(s.profile_idc, 100);
        assert_eq!(s.profile_name(), "High");
        assert_eq!(s.level_string(), "4.2");
        assert_eq!(s.chroma_format_idc, 1);
        assert!(s.frame_mbs_only);
        assert_eq!(s.fps(), None);
    }

    #[test]
    fn main_720() {
        let s = parse_sps(SPS_720_MAIN).unwrap();
        assert_eq!((s.width, s.height), (1280, 720));
        assert_eq!(s.profile_name(), "Main");
        assert_eq!(s.level_string(), "3.1");
        assert_eq!(s.to_string(), "Main @3.1 1280x720");
    }

    #[test]
    fn vui_timing_60fps() {
        let s = parse_sps(SPS_VUI_60).unwrap();
        assert_eq!((s.width, s.height), (1920, 1080));
        assert_eq!(s.fps(), Some(60.0));
        let t = s.timing.unwrap();
        assert!(t.fixed_frame_rate);
        assert_eq!((t.num_units_in_tick, t.time_scale), (1, 120));
    }

    #[test]
    fn interlaced_crop_units() {
        let s = parse_sps(SPS_INTERLACED).unwrap();
        assert!(!s.frame_mbs_only);
        assert_eq!((s.width, s.height), (1920, 1080));
    }

    #[test]
    fn without_nal_header() {
        let s = parse_sps(&SPS_VUI_60[1..]).unwrap();
        assert_eq!(s.fps(), Some(60.0));
    }

    #[test]
    fn annexb_both_start_codes() {
        let mut stream = vec![0, 0, 0, 1, 0x09, 0xf0];
        stream.extend_from_slice(&[0, 0, 1]);
        stream.extend_from_slice(SPS_720_MAIN);
        stream.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xee, 0x3c, 0x80]);
        assert_eq!(find_sps(&stream).unwrap().width, 1280);
        let mut s4 = vec![0, 0, 0, 1];
        s4.extend_from_slice(SPS_VUI_60);
        s4.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88]);
        assert_eq!(find_sps(&s4).unwrap().fps(), Some(60.0));
    }

    #[test]
    fn no_sps_in_stream() {
        assert_eq!(find_sps(&[0, 0, 1, 0x68, 0xee]), Err(SpsError::NotFound));
        assert_eq!(find_sps(&[]), Err(SpsError::NotFound));
    }

    #[test]
    fn truncated_is_error() {
        for v in [SPS_1080_HIGH, SPS_VUI_60, SPS_720_MAIN] {
            for n in 0..6 {
                assert!(parse_sps(&v[..n]).is_err(), "len {n}");
            }
        }
        // Cut inside the VUI timing fields.
        assert!(parse_sps(&SPS_VUI_60[..14]).is_err());
    }

    #[test]
    fn garbage_never_panics() {
        assert!(parse_sps(&[]).is_err());
        assert!(parse_sps(&[0x00; 40]).is_err());
        assert!(parse_sps(&[0x67, 0x64, 0, 0x2a, 0, 0, 0, 0, 0]).is_err());
        let mut x: u32 = 12345;
        for len in 0..64 {
            let buf: Vec<u8> = (0..len)
                .map(|_| {
                    x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                    (x >> 24) as u8
                })
                .collect();
            let _ = parse_sps(&buf);
            let _ = find_sps(&buf);
        }
    }
}
