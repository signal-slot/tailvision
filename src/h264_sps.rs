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

    // ---- crafted-vector builder -------------------------------------------

    #[derive(Default)]
    struct W {
        bits: Vec<bool>,
    }

    impl W {
        fn u(&mut self, n: u32, v: u64) -> &mut Self {
            for i in (0..n).rev() {
                self.bits.push((v >> i) & 1 == 1);
            }
            self
        }
        fn flag(&mut self, b: bool) -> &mut Self {
            self.bits.push(b);
            self
        }
        fn ue(&mut self, v: u64) -> &mut Self {
            let x = v + 1;
            let len = 64 - x.leading_zeros();
            self.u(len - 1, 0).u(len, x)
        }
        fn se(&mut self, v: i64) -> &mut Self {
            self.ue(if v > 0 {
                2 * v as u64 - 1
            } else {
                (-2 * v) as u64
            })
        }
        /// Bytes: payload bits, stop bit, zero padding, emulation prevention.
        fn rbsp(&self) -> Vec<u8> {
            let mut bits = self.bits.clone();
            bits.push(true);
            while !bits.len().is_multiple_of(8) {
                bits.push(false);
            }
            let raw: Vec<u8> = bits
                .chunks(8)
                .map(|c| c.iter().fold(0u8, |a, &b| (a << 1) | u8::from(b)))
                .collect();
            let mut out = Vec::new();
            let mut zeros = 0;
            for b in raw {
                if zeros >= 2 && b <= 3 {
                    out.push(3);
                    zeros = 0;
                }
                zeros = if b == 0 { zeros + 1 } else { 0 };
                out.push(b);
            }
            out
        }
    }

    #[derive(Clone, Default)]
    struct Vui {
        aspect: Option<u8>,
        overscan: Option<bool>,
        /// (video_format 4 bits, colour description present)
        signal: Option<(u8, bool)>,
        chroma_loc: bool,
        timing: Option<(u32, u32, bool)>,
    }

    #[derive(Clone)]
    struct P {
        profile: u8,
        cflags: u8,
        level: u8,
        sps_id: u64,
        chroma: u64,
        sep: bool,
        bd: (u64, u64),
        /// One entry per scaling list; `None` = absent, `Some(deltas)` =
        /// present with exactly those `delta_scale` values.
        scaling: Option<Vec<Option<Vec<i64>>>>,
        poc: u64,
        poc_cycle: u64,
        w_mbs: u64,
        h_units: u64,
        frame_mbs_only: bool,
        crop: Option<(u64, u64, u64, u64)>,
        vui: Option<Vui>,
    }

    impl Default for P {
        fn default() -> Self {
            P {
                profile: 77,
                cflags: 0,
                level: 31,
                sps_id: 0,
                chroma: 1,
                sep: false,
                bd: (0, 0),
                scaling: None,
                poc: 2,
                poc_cycle: 0,
                w_mbs: 80,
                h_units: 45,
                frame_mbs_only: true,
                crop: None,
                vui: None,
            }
        }
    }

    const HIGH_PROFILES: [u8; 13] = [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135];

    impl P {
        fn high() -> P {
            P {
                profile: 100,
                ..P::default()
            }
        }
        fn rbsp(&self) -> Vec<u8> {
            let mut w = W::default();
            w.u(8, self.profile.into())
                .u(8, self.cflags.into())
                .u(8, self.level.into())
                .ue(self.sps_id);
            if HIGH_PROFILES.contains(&self.profile) {
                w.ue(self.chroma);
                if self.chroma == 3 {
                    w.flag(self.sep);
                }
                w.ue(self.bd.0).ue(self.bd.1).flag(false);
                w.flag(self.scaling.is_some());
                for list in self.scaling.iter().flatten() {
                    w.flag(list.is_some());
                    for d in list.iter().flatten() {
                        w.se(*d);
                    }
                }
            }
            w.ue(3); // log2_max_frame_num_minus4
            w.ue(self.poc);
            match self.poc {
                0 => {
                    w.ue(5);
                }
                1 => {
                    w.flag(true).se(-3).se(5).ue(self.poc_cycle);
                    for i in 0..self.poc_cycle {
                        w.se(i as i64 - 2);
                    }
                }
                _ => {}
            }
            w.ue(4).flag(false); // max_num_ref_frames, gaps
            w.ue(self.w_mbs - 1).ue(self.h_units - 1);
            w.flag(self.frame_mbs_only);
            if !self.frame_mbs_only {
                w.flag(true);
            }
            w.flag(true); // direct_8x8_inference
            w.flag(self.crop.is_some());
            if let Some((l, r, t, b)) = self.crop {
                w.ue(l).ue(r).ue(t).ue(b);
            }
            w.flag(self.vui.is_some());
            if let Some(v) = &self.vui {
                w.flag(v.aspect.is_some());
                if let Some(idc) = v.aspect {
                    w.u(8, idc.into());
                    if idc == 255 {
                        w.u(32, 0xA5A5_A5A5);
                    }
                }
                w.flag(v.overscan.is_some());
                if let Some(o) = v.overscan {
                    w.flag(o);
                }
                w.flag(v.signal.is_some());
                if let Some((fmt, colour)) = v.signal {
                    w.u(4, fmt.into()).flag(colour);
                    if colour {
                        w.u(24, 0x00_FF_00);
                    }
                }
                w.flag(v.chroma_loc);
                if v.chroma_loc {
                    w.ue(1).ue(2);
                }
                w.flag(v.timing.is_some());
                if let Some((n, t, fixed)) = v.timing {
                    w.u(32, n.into()).u(32, t.into()).flag(fixed);
                }
            }
            w.rbsp()
        }
        fn nal(&self) -> Vec<u8> {
            let mut v = vec![0x67];
            v.extend(self.rbsp());
            v
        }
        fn parse(&self) -> Result<Sps, SpsError> {
            parse_sps(&self.nal())
        }
    }

    fn timing_vui(n: u32, t: u32) -> Option<Vui> {
        Some(Vui {
            timing: Some((n, t, true)),
            ..Vui::default()
        })
    }

    // ---- Sps accessors -------------------------------------------------------

    fn sps_with(profile_idc: u8, constraint_flags: u8, level_idc: u8) -> Sps {
        Sps {
            profile_idc,
            constraint_flags,
            level_idc,
            sps_id: 0,
            chroma_format_idc: 1,
            width: 1920,
            height: 1080,
            frame_mbs_only: true,
            timing: None,
        }
    }

    fn timed(n: u32, t: u32) -> Sps {
        Sps {
            timing: Some(Timing {
                num_units_in_tick: n,
                time_scale: t,
                fixed_frame_rate: true,
            }),
            ..sps_with(100, 0, 42)
        }
    }

    #[test]
    fn profile_names() {
        for (idc, name) in [
            (77, "Main"),
            (88, "Extended"),
            (110, "High 10"),
            (122, "High 4:2:2"),
            (244, "High 4:4:4 Predictive"),
            (44, "CAVLC 4:4:4 Intra"),
            (83, "Scalable Baseline"),
            (86, "Scalable High"),
            (118, "Multiview High"),
            (128, "Stereo High"),
            (1, "Unknown"),
        ] {
            assert_eq!(sps_with(idc, 0, 40).profile_name(), name, "idc {idc}");
        }
    }

    #[test]
    fn profile_constraint_flags() {
        let n = |idc, cf| sps_with(idc, cf, 40).profile_name();
        assert_eq!(n(66, 0x00), "Baseline");
        assert_eq!(n(66, 0x80), "Baseline"); // set0 only
        assert_eq!(n(66, 0x40), "Constrained Baseline"); // set1
        assert_eq!(n(66, 0xC0), "Constrained Baseline");
        assert_eq!(n(100, 0x00), "High");
        assert_eq!(n(100, 0x08), "High"); // set4 only
        assert_eq!(n(100, 0x04), "High"); // set5 only
        assert_eq!(n(100, 0x0C), "Constrained High");
        assert_eq!(n(77, 0x40), "Main"); // set1 means nothing for Main
    }

    #[test]
    fn level_strings() {
        let l = |idc, cf, lv| sps_with(idc, cf, lv).level_string();
        assert_eq!(l(100, 0, 42), "4.2");
        assert_eq!(l(100, 0, 10), "1.0");
        assert_eq!(l(100, 0, 51), "5.1");
        assert_eq!(l(100, 0, 9), "1b");
        assert_eq!(l(66, 0, 9), "1b");
        // level_idc 11 + constraint_set3 (0x10) on Baseline/Main/Extended is 1b.
        for idc in [66, 77, 88] {
            assert_eq!(l(idc, 0x10, 11), "1b", "idc {idc}");
            assert_eq!(l(idc, 0x00, 11), "1.1", "idc {idc} no set3");
            assert_eq!(l(idc, 0xEF, 11), "1.1", "idc {idc} other flags");
            assert_eq!(l(idc, 0x10, 12), "1.2", "idc {idc} level 12");
        }
        assert_eq!(l(100, 0x10, 11), "1.1");
        assert_eq!(l(66, 0x10, 10), "1.0");
    }

    #[test]
    fn fps_from_timing() {
        assert_eq!(timed(1, 120).fps(), Some(60.0));
        assert_eq!(
            timed(1001, 60000).fps().map(|f| (f * 100.0).round()),
            Some(2997.0)
        );
        assert_eq!(timed(2, 100).fps(), Some(25.0));
        assert_eq!(timed(0, 120).fps(), None);
        assert_eq!(timed(1, 0).fps(), None);
        assert_eq!(sps_with(100, 0, 42).fps(), None);
    }

    #[test]
    fn display_strings() {
        assert_eq!(timed(1, 120).to_string(), "High @4.2 1920x1080 60.00 fps");
        assert_eq!(
            sps_with(66, 0x40, 9).to_string(),
            "Constrained Baseline @1b 1920x1080"
        );
        assert_eq!(
            SpsError::Truncated("level_idc").to_string(),
            "SPS truncated in level_idc"
        );
        assert_eq!(
            SpsError::Invalid("bit depth").to_string(),
            "invalid SPS: bit depth"
        );
        assert_eq!(SpsError::NotFound.to_string(), "no SPS NAL unit found");
    }

    // ---- bit reader -------------------------------------------------------------

    #[test]
    fn exp_golomb_values() {
        let mut w = W::default();
        for v in [0u64, 1, 2, 3, 6, 7, 254, 65535] {
            w.ue(v);
        }
        let bytes = w.rbsp();
        let mut r = Bits::new(&bytes);
        for v in [0u32, 1, 2, 3, 6, 7, 254, 65535] {
            assert_eq!(r.ue("t"), Ok(v));
        }
        let mut w = W::default();
        for v in [0i64, 1, -1, 2, -2, 100, -100] {
            w.se(v);
        }
        let bytes = w.rbsp();
        let mut r = Bits::new(&bytes);
        for v in [0i64, 1, -1, 2, -2, 100, -100] {
            assert_eq!(r.se("t"), Ok(v));
        }
    }

    #[test]
    fn exp_golomb_limits() {
        // 32 zeros, 1, 32 zero bits: 2^32 - 1.
        let mut w = W::default();
        w.u(32, 0).u(1, 1).u(32, 0);
        assert_eq!(Bits::new(&unescape(&w.rbsp())).ue("t"), Ok(u32::MAX));
        // 32 zeros, 1, 32 one bits: 2^33 - 2, too big.
        let mut w = W::default();
        w.u(32, 0).u(1, 1).u(32, 0xFFFF_FFFF);
        assert_eq!(
            Bits::new(&unescape(&w.rbsp())).ue("t"),
            Err(SpsError::Invalid("t"))
        );
        // 33 zeros: too long.
        let mut w = W::default();
        w.u(33, 0).u(1, 1).u(33, 0);
        assert_eq!(
            Bits::new(&unescape(&w.rbsp())).ue("t"),
            Err(SpsError::Invalid("t"))
        );
        // Ran out inside the prefix and inside the suffix.
        assert_eq!(Bits::new(&[0]).ue("t"), Err(SpsError::Truncated("t")));
        assert_eq!(Bits::new(&[0b0001_1000]).ue("t"), Ok(11));
        assert_eq!(
            Bits::new(&[0b0000_1000]).ue("t"),
            Err(SpsError::Truncated("t"))
        );
    }

    #[test]
    fn bit_reader_fixed_width_and_skip() {
        let data = [0xA5, 0x5A, 0xFF, 0x00, 0x12];
        let mut r = Bits::new(&data);
        assert_eq!(r.bits(4, "t"), Ok(0xA));
        assert_eq!(r.bits(8, "t"), Ok(0x55));
        assert!(r.flag("t").unwrap());
        assert!(!r.flag("t").unwrap());
        assert_eq!(r.bits(32, "t"), Err(SpsError::Truncated("t")));
        let mut r = Bits::new(&data);
        assert_eq!(r.bits(32, "t"), Ok(0xA55A_FF00));
        assert_eq!(r.bits(8, "t"), Ok(0x12));
        assert_eq!(r.bit("end"), Err(SpsError::Truncated("end")));
        // skip: exactly to the end is fine, one more is not, and a failed
        // skip does not move.
        let mut r = Bits::new(&data);
        assert_eq!(r.skip(40, "t"), Ok(()));
        assert_eq!(r.pos, 40);
        let mut r = Bits::new(&data);
        assert_eq!(r.skip(41, "t"), Err(SpsError::Truncated("t")));
        assert_eq!(r.pos, 0);
        assert_eq!(r.skip(3, "t"), Ok(()));
        assert_eq!(r.bits(5, "t"), Ok(5));
    }

    #[test]
    fn unescape_emulation_prevention() {
        assert_eq!(unescape(&[0, 0, 3, 1]), [0, 0, 1]);
        assert_eq!(unescape(&[0, 0, 3, 0, 0, 3, 1]), [0, 0, 0, 0, 1]);
        assert_eq!(unescape(&[0, 0, 0, 3]), [0, 0, 0]);
        assert_eq!(unescape(&[0, 3, 1]), [0, 3, 1]);
        assert_eq!(unescape(&[0, 0, 4]), [0, 0, 4]);
        assert_eq!(unescape(&[3, 0, 0, 3]), [3, 0, 0]);
        assert_eq!(unescape(&[1, 0, 3, 0, 3]), [1, 0, 3, 0, 3]);
        assert_eq!(unescape(&[]), [] as [u8; 0]);
    }

    #[test]
    fn annexb_splitting() {
        let nals = |d: &[u8]| {
            annexb_nals(d)
                .iter()
                .map(|n| n.to_vec())
                .collect::<Vec<_>>()
        };
        assert_eq!(nals(&[0, 0, 1, 5, 6, 0, 0, 1, 7]), [vec![5, 6], vec![7]]);
        // Trailing zeros before the next start code are trimmed, interior ones kept.
        assert_eq!(
            nals(&[0, 0, 0, 1, 5, 0, 6, 0, 0, 0, 0, 1, 7, 0]),
            [vec![5, 0, 6], vec![7]]
        );
        // Start code in the last three bytes: nothing after it.
        assert_eq!(nals(&[0, 0, 1, 9, 0, 0, 1]), [vec![9]]);
        assert_eq!(nals(&[9, 0, 0, 1]), Vec::<Vec<u8>>::new());
        // Empty payloads between start codes are dropped.
        assert_eq!(nals(&[0, 0, 1, 0, 0, 1, 4]), [vec![4]]);
        // Only 00 00 01 is a start code: a zero, anything, then 01 is not.
        assert_eq!(nals(&[0, 0, 1, 7, 0, 5, 1, 8]), [vec![7, 0, 5, 1, 8]]);
        assert_eq!(nals(&[0, 0, 1]), Vec::<Vec<u8>>::new());
        assert_eq!(nals(&[0, 1, 5]), Vec::<Vec<u8>>::new());
        assert_eq!(nals(&[0, 0, 2, 1]), Vec::<Vec<u8>>::new());
        assert_eq!(nals(&[]), Vec::<Vec<u8>>::new());
    }

    // ---- find_sps / parse_sps -----------------------------------------------------

    #[test]
    fn find_sps_selection_and_errors() {
        let good = P::default().nal();
        let bad = P {
            sps_id: 40,
            ..P::default()
        }
        .nal();
        let with = |parts: &[&[u8]]| {
            let mut s = Vec::new();
            for p in parts {
                s.extend_from_slice(&[0, 0, 0, 1]);
                s.extend_from_slice(p);
            }
            find_sps(&s)
        };
        assert_eq!(with(&[&good]).unwrap().width, 1280);
        // A bad SPS reports its own error, not NotFound.
        assert_eq!(
            with(&[&bad]),
            Err(SpsError::Invalid("seq_parameter_set_id"))
        );
        // A good one after a bad one wins; the first good one wins.
        assert_eq!(with(&[&bad, &good]).unwrap().width, 1280);
        let other = P {
            w_mbs: 40,
            ..P::default()
        }
        .nal();
        assert_eq!(with(&[&good, &other]).unwrap().width, 1280);
        assert_eq!(with(&[&other, &good]).unwrap().width, 640);
        // The error of the last failing SPS is the one reported.
        let bad2 = P {
            poc: 3,
            ..P::default()
        }
        .nal();
        assert_eq!(
            with(&[&bad, &bad2]),
            Err(SpsError::Invalid("pic_order_cnt_type"))
        );
        // ref_idc is irrelevant; type 7 only; forbidden_zero_bit set is skipped.
        let mut g = good.clone();
        g[0] = 0x27;
        assert_eq!(with(&[&g]).unwrap().width, 1280);
        g[0] = 0xE7;
        assert_eq!(with(&[&g]), Err(SpsError::NotFound));
        g[0] = 0x68;
        assert_eq!(with(&[&g]), Err(SpsError::NotFound));
        g[0] = 0x66;
        assert_eq!(with(&[&g]), Err(SpsError::NotFound));
    }

    #[test]
    fn header_detection() {
        let p = P::default();
        let with_header = p.nal();
        assert_eq!(parse_sps(&with_header[1..]), parse_sps(&with_header));
        // 0xE7 has the forbidden bit set, so it is not a header: it is read
        // as profile_idc 0xE7 and the result differs from the stripped one.
        let mut forbidden = with_header.clone();
        forbidden[0] = 0xE7;
        assert_ne!(parse_sps(&forbidden), parse_sps(&with_header));
        if let Ok(s) = parse_sps(&forbidden) {
            assert_eq!(s.profile_idc, 0xE7);
        }
        // Type 8 first byte is not a header either.
        let mut pps = with_header.clone();
        pps[0] = 0x68;
        assert_ne!(parse_sps(&pps), parse_sps(&with_header));
        assert_eq!(parse_sps(&[]), Err(SpsError::Truncated("empty input")));
    }

    #[test]
    fn truncation_names_the_stage() {
        assert_eq!(
            parse_sps(&[0x64]),
            Err(SpsError::Truncated("constraint flags"))
        );
        assert_eq!(parse_sps(&[0x64, 0]), Err(SpsError::Truncated("level_idc")));
        assert_eq!(
            parse_sps(&[0x64, 0, 0x2a]),
            Err(SpsError::Truncated("sps_id"))
        );
        // Every proper prefix of every kind of vector is an error, never a panic.
        let full = P {
            vui: timing_vui(1, 120),
            crop: Some((0, 0, 0, 4)),
            ..P::high()
        }
        .nal();
        assert!(parse_sps(&full).is_ok());
        for n in 0..full.len() - 1 {
            // The stop-bit byte and padding may be cut without harm only
            // after the last field; before the timing flag it must fail.
            if n < full.len() - 2 {
                assert!(parse_sps(&full[..n]).is_err(), "prefix {n}");
            }
        }
    }

    #[test]
    fn plain_profiles_have_no_chroma_fields() {
        for profile in [66u8, 77, 88, 101] {
            let s = P {
                profile,
                ..P::default()
            }
            .parse()
            .unwrap();
            assert_eq!((s.width, s.height), (1280, 720), "profile {profile}");
            assert_eq!(s.chroma_format_idc, 1);
        }
    }

    #[test]
    fn every_high_profile_reads_chroma_fields() {
        for profile in HIGH_PROFILES {
            let s = P {
                profile,
                chroma: 2,
                ..P::default()
            }
            .parse()
            .unwrap();
            assert_eq!(s.chroma_format_idc, 2, "profile {profile}");
            assert_eq!((s.width, s.height), (1280, 720), "profile {profile}");
        }
    }

    #[test]
    fn sps_id_range() {
        assert_eq!(
            P {
                sps_id: 31,
                ..P::default()
            }
            .parse()
            .unwrap()
            .sps_id,
            31
        );
        assert_eq!(
            P {
                sps_id: 0,
                ..P::default()
            }
            .parse()
            .unwrap()
            .sps_id,
            0
        );
        assert_eq!(
            P {
                sps_id: 32,
                ..P::default()
            }
            .parse(),
            Err(SpsError::Invalid("seq_parameter_set_id"))
        );
    }

    #[test]
    fn chroma_and_bit_depth_limits() {
        for c in 0..=3 {
            assert_eq!(
                P {
                    chroma: c,
                    ..P::high()
                }
                .parse()
                .unwrap()
                .chroma_format_idc,
                u32::try_from(c).unwrap()
            );
        }
        assert_eq!(
            P {
                chroma: 4,
                ..P::high()
            }
            .parse(),
            Err(SpsError::Invalid("chroma_format_idc"))
        );
        assert!(
            P {
                bd: (6, 6),
                ..P::high()
            }
            .parse()
            .is_ok()
        );
        assert_eq!(
            P {
                bd: (7, 0),
                ..P::high()
            }
            .parse(),
            Err(SpsError::Invalid("bit depth"))
        );
        assert_eq!(
            P {
                bd: (0, 7),
                ..P::high()
            }
            .parse(),
            Err(SpsError::Invalid("bit depth"))
        );
        // 4:4:4 with and without separate colour planes both keep parsing in step.
        for sep in [false, true] {
            let s = P {
                chroma: 3,
                sep,
                crop: Some((3, 0, 0, 0)),
                ..P::high()
            }
            .parse()
            .unwrap();
            assert_eq!((s.width, s.height), (1277, 720), "sep {sep}");
        }
    }

    #[test]
    fn scaling_matrix_list_counts_and_sizes() {
        let ones = |n: usize| Some(vec![0i64; n]);
        let lists = |n: usize| -> Vec<Option<Vec<i64>>> {
            (0..n).map(|i| ones(if i < 6 { 16 } else { 64 })).collect()
        };
        // 8 lists for 4:2:0 / 4:2:2, 12 for 4:4:4; all present, followed by a
        // crop and VUI timing that only parse right if every bit was consumed.
        for (chroma, n) in [(1u64, 8usize), (2, 8), (0, 8), (3, 12)] {
            let s = P {
                chroma,
                scaling: Some(lists(n)),
                crop: Some((0, 0, 0, 4)),
                vui: timing_vui(1, 100),
                ..P::high()
            }
            .parse()
            .unwrap();
            assert_eq!(s.fps(), Some(50.0), "chroma {chroma}");
            assert_eq!(
                s.height,
                if chroma == 1 { 712 } else { 716 },
                "chroma {chroma}"
            );
        }
        // Absent lists cost one bit each.
        let s = P {
            scaling: Some(vec![None; 8]),
            vui: timing_vui(1, 100),
            ..P::high()
        }
        .parse()
        .unwrap();
        assert_eq!(s.fps(), Some(50.0));
        // A list can end early: delta that brings next_scale to 0 stops reading.
        let early = vec![
            Some(vec![-8]),
            None,
            Some(vec![2, -10]),
            None,
            None,
            None,
            Some(vec![-8]),
            None,
        ];
        let s = P {
            scaling: Some(early),
            vui: timing_vui(1, 100),
            ..P::high()
        }
        .parse()
        .unwrap();
        assert_eq!(s.fps(), Some(50.0));
        // 4:2:0 must not read a 9th list's presence flag.
        let s = P {
            scaling: Some(lists(8)),
            vui: timing_vui(1, 60),
            ..P::high()
        }
        .parse()
        .unwrap();
        assert_eq!(s.fps(), Some(30.0));
    }

    #[test]
    fn pic_order_count_types() {
        for poc in 0..=2 {
            let s = P {
                poc,
                vui: timing_vui(1, 100),
                ..P::default()
            }
            .parse()
            .unwrap();
            assert_eq!(s.fps(), Some(50.0), "poc {poc}");
        }
        for cycle in [0, 1, 3, 255] {
            let s = P {
                poc: 1,
                poc_cycle: cycle,
                vui: timing_vui(1, 100),
                ..P::default()
            }
            .parse()
            .unwrap();
            assert_eq!(s.fps(), Some(50.0), "cycle {cycle}");
        }
        assert_eq!(
            P {
                poc: 1,
                poc_cycle: 256,
                ..P::default()
            }
            .parse(),
            Err(SpsError::Invalid("num_ref_frames_in_pic_order_cnt_cycle"))
        );
        assert_eq!(
            P {
                poc: 3,
                ..P::default()
            }
            .parse(),
            Err(SpsError::Invalid("pic_order_cnt_type"))
        );
    }

    #[test]
    fn picture_size_limits() {
        let s = P {
            w_mbs: 4096,
            h_units: 4096,
            ..P::default()
        }
        .parse()
        .unwrap();
        assert_eq!((s.width, s.height), (65536, 65536));
        let s = P {
            w_mbs: 1,
            h_units: 1,
            ..P::default()
        }
        .parse()
        .unwrap();
        assert_eq!((s.width, s.height), (16, 16));
        for (w_mbs, h_units) in [(4097, 1), (1, 4097)] {
            assert_eq!(
                P {
                    w_mbs,
                    h_units,
                    ..P::default()
                }
                .parse(),
                Err(SpsError::Invalid("picture size"))
            );
        }
    }

    #[test]
    fn crop_units_per_chroma_format_and_scan() {
        // (chroma, frame_mbs_only) -> (x unit, y unit) per crop step.
        for (chroma, fmo, ux, uy) in [
            (1u64, true, 2u32, 2u32),
            (1, false, 2, 4),
            (2, true, 2, 1),
            (2, false, 2, 2),
            (3, true, 1, 1),
            (3, false, 1, 2),
            (0, true, 1, 1),
            (0, false, 1, 2),
        ] {
            let base = P {
                chroma,
                frame_mbs_only: fmo,
                ..P::high()
            }
            .parse()
            .unwrap();
            let c = P {
                chroma,
                frame_mbs_only: fmo,
                crop: Some((1, 2, 3, 4)),
                ..P::high()
            }
            .parse()
            .unwrap();
            assert_eq!(base.frame_mbs_only, fmo);
            assert_eq!(base.width - c.width, 3 * ux, "w chroma {chroma} fmo {fmo}");
            assert_eq!(
                base.height - c.height,
                7 * uy,
                "h chroma {chroma} fmo {fmo}"
            );
        }
        // Each crop side counts on its own axis.
        let c = |l, r, t, b| {
            P {
                crop: Some((l, r, t, b)),
                ..P::default()
            }
            .parse()
            .unwrap()
        };
        assert_eq!(c(1, 0, 0, 0).width, 1278);
        assert_eq!(c(0, 1, 0, 0).width, 1278);
        assert_eq!(c(0, 0, 1, 0).height, 718);
        assert_eq!(c(0, 0, 0, 1).height, 718);
        assert_eq!((c(1, 0, 0, 0).height, c(0, 0, 0, 1).width), (720, 1280));
    }

    #[test]
    fn crop_larger_than_picture_is_invalid() {
        let tiny = |crop| {
            P {
                w_mbs: 1,
                h_units: 1,
                crop: Some(crop),
                ..P::default()
            }
            .parse()
        };
        assert_eq!(tiny((7, 0, 0, 0)).unwrap().width, 2);
        assert_eq!(tiny((3, 4, 0, 0)).unwrap().width, 2);
        assert_eq!(tiny((0, 0, 7, 0)).unwrap().height, 2);
        assert_eq!(tiny((0, 0, 3, 4)).unwrap().height, 2);
        let bad = Err(SpsError::Invalid("frame cropping larger than picture"));
        assert_eq!(tiny((8, 0, 0, 0)), bad);
        assert_eq!(tiny((0, 8, 0, 0)), bad);
        assert_eq!(tiny((4, 4, 0, 0)), bad);
        assert_eq!(tiny((0, 0, 8, 0)), bad);
        assert_eq!(tiny((0, 0, 0, 8)), bad);
        assert_eq!(tiny((0, 0, 4, 4)), bad);
    }

    #[test]
    fn vui_field_combinations() {
        let t = Some((1001, 60000, false));
        for aspect in [None, Some(0), Some(1), Some(254), Some(255)] {
            for overscan in [None, Some(false), Some(true)] {
                for signal in [None, Some((5, false)), Some((5, true))] {
                    for chroma_loc in [false, true] {
                        let v = Vui {
                            aspect,
                            overscan,
                            signal,
                            chroma_loc,
                            timing: t,
                        };
                        let s = P {
                            vui: Some(v),
                            ..P::default()
                        }
                        .parse()
                        .unwrap();
                        let tm = s.timing.unwrap();
                        assert_eq!(
                            (tm.num_units_in_tick, tm.time_scale, tm.fixed_frame_rate),
                            (1001, 60000, false),
                            "{aspect:?} {overscan:?} {signal:?} {chroma_loc}"
                        );
                    }
                }
            }
        }
        let none = Vui {
            aspect: Some(255),
            signal: Some((1, true)),
            ..Vui::default()
        };
        assert_eq!(
            P {
                vui: Some(none),
                ..P::default()
            }
            .parse()
            .unwrap()
            .timing,
            None
        );
        assert_eq!(P::default().parse().unwrap().timing, None);
        // Timing cut short is an error.
        let mut full = P {
            vui: timing_vui(1, 120),
            ..P::default()
        }
        .nal();
        full.truncate(full.len() - 6);
        assert!(parse_sps(&full).is_err());
    }

    // ---- claims -----------------------------------------------------------------------

    fn claim() -> ModeClaim {
        ModeClaim {
            w: 1920,
            h: 1080,
            fps: 30.0,
            level_idc: 42,
            profile_idc: Some(100),
        }
    }

    #[test]
    fn mismatches_none_when_it_matches() {
        assert!(mismatches(&timed(1, 60), &claim()).is_empty());
        // No timing is not a mismatch, a claimed-nothing profile is not checked.
        let mut s = sps_with(77, 0, 42);
        assert!(
            mismatches(
                &s,
                &ModeClaim {
                    profile_idc: None,
                    ..claim()
                }
            )
            .is_empty()
        );
        s.profile_idc = 100;
        assert!(mismatches(&s, &claim()).is_empty());
    }

    #[test]
    fn mismatches_each_field() {
        let m = |s: &Sps, c: &ModeClaim| mismatches(s, c);
        let mut s = sps_with(100, 0, 42);
        s.width = 1280;
        assert_eq!(m(&s, &claim()), ["size 1280x1080 != claimed 1920x1080"]);
        s.width = 1920;
        s.height = 720;
        assert_eq!(m(&s, &claim()), ["size 1920x720 != claimed 1920x1080"]);
        s.height = 1080;
        s.level_idc = 40;
        assert_eq!(m(&s, &claim()), ["level 4.0 != claimed 42"]);
        s.level_idc = 42;
        s.profile_idc = 77;
        assert_eq!(
            m(&s, &claim()),
            ["profile Main (idc 77) != claimed idc 100"]
        );
        let f = timed(1, 120);
        assert_eq!(m(&f, &claim()), ["fps 60.00 != claimed 30"]);
        // Everything wrong at once: four lines in field order.
        let all = Sps {
            width: 640,
            height: 480,
            level_idc: 30,
            profile_idc: 66,
            ..f
        };
        let out = m(&all, &claim());
        assert_eq!(out.len(), 4);
        assert!(out[0].starts_with("size ") && out[1].starts_with("level "));
        assert!(out[2].starts_with("profile ") && out[3].starts_with("fps "));
    }

    #[test]
    fn fps_tolerance_is_half_a_percent() {
        let c = claim();
        // 29.97 (NTSC) against 30 is fine; a 0.4 % and 0.6 % deviation either side.
        assert!(mismatches(&timed(1001, 60000), &c).is_empty());
        let near = |ts: u32| mismatches(&timed(1000, ts), &c);
        assert!(near(60_240).is_empty()); // 30.12 (+0.4 %)
        assert!(near(59_760).is_empty()); // 29.88 (-0.4 %)
        assert_eq!(near(60_360).len(), 1); // 30.18 (+0.6 %)
        assert_eq!(near(59_640).len(), 1); // 29.82 (-0.6 %)
        // Exactly on the limit (|201 - 200| == 200 * 0.005) is still accepted.
        let edge = ModeClaim { fps: 200.0, ..c };
        assert!(mismatches(&timed(1, 402), &edge).is_empty());
        assert!(mismatches(&timed(1, 398), &edge).is_empty());
        assert_eq!(mismatches(&timed(1, 403), &edge).len(), 1);
        // The tolerance scales with the claim.
        let big = ModeClaim { fps: 120.0, ..c };
        assert!(mismatches(&timed(1000, 240_400), &big).is_empty()); // 120.2
        assert_eq!(mismatches(&timed(1000, 241_400), &big).len(), 1); // 120.7
        let slow = ModeClaim { fps: 1.0, ..c };
        assert_eq!(mismatches(&timed(1000, 2_200), &slow).len(), 1); // 1.1
    }

    #[test]
    fn notes_flag_missing_timing() {
        assert_eq!(
            notes(&sps_with(100, 0, 42), &claim()),
            ["stream carries no timing, fps unverified"]
        );
        assert!(notes(&timed(1, 120), &claim()).is_empty());
    }
}
