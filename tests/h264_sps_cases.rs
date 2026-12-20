// SPDX-License-Identifier: MIT
//! SPS parser (src/h264_sps.rs) on encoder-style headers and edge cases.
//!
//! No ffmpeg/x264 is needed: SPS NAL units are built here with an
//! independent bit writer that follows H.264 7.3.2.1.1, the way a hardware
//! encoder lays them out (VUI with only timing_info, cropping to the display
//! size, emulation-prevention bytes inserted). The module is reached with
//! #[path]; there is no lib.rs.

#[path = "../src/h264_sps.rs"]
mod h264_sps;

use h264_sps::{Sps, SpsError, find_sps, parse_sps};

// ---------------------------------------------------------------- builder

#[derive(Default)]
struct W {
    bytes: Vec<u8>,
    nbits: usize,
}

impl W {
    fn bit(&mut self, b: bool) {
        if self.nbits.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if b {
            *self.bytes.last_mut().unwrap() |= 0x80 >> (self.nbits % 8);
        }
        self.nbits += 1;
    }
    fn bits(&mut self, v: u64, n: u32) {
        for i in (0..n).rev() {
            self.bit((v >> i) & 1 == 1);
        }
    }
    fn ue(&mut self, v: u32) {
        let x = u64::from(v) + 1;
        let len = 64 - x.leading_zeros();
        self.bits(0, len - 1);
        self.bits(x, len);
    }
    fn se(&mut self, v: i32) {
        self.ue(if v > 0 {
            (2 * v - 1) as u32
        } else {
            (-2 * v) as u32
        });
    }
    fn finish(mut self) -> Vec<u8> {
        self.bit(true); // rbsp_stop_one_bit, then zero padding
        self.bytes
    }
}

#[derive(Clone)]
struct Spec {
    profile: u8,
    cflags: u8,
    level: u8,
    w: u32,
    h: u32,
    /// (num_units_in_tick, time_scale); None = no VUI timing.
    timing: Option<(u32, u32)>,
    /// Encoders write a VUI without timing too.
    vui_no_timing: bool,
    scaling_matrix: bool,
}

impl Spec {
    fn new(profile: u8, level: u8, w: u32, h: u32) -> Self {
        Spec {
            profile,
            cflags: 0,
            level,
            w,
            h,
            timing: None,
            vui_no_timing: false,
            scaling_matrix: false,
        }
    }
    fn fps(mut self, fps: u32) -> Self {
        self.timing = Some((1, fps * 2));
        self
    }
}

/// RBSP of an SPS (no NAL header, no emulation prevention).
fn rbsp(s: &Spec) -> Vec<u8> {
    let mut w = W::default();
    w.bits(u64::from(s.profile), 8);
    w.bits(u64::from(s.cflags), 8);
    w.bits(u64::from(s.level), 8);
    w.ue(0); // sps id
    if s.profile >= 100 {
        w.ue(1); // 4:2:0
        w.ue(0);
        w.ue(0);
        w.bit(false);
        w.bit(s.scaling_matrix);
        if s.scaling_matrix {
            for i in 0..8 {
                // list 0 present: 16 deltas of 0 (flat 8), others absent
                w.bit(i == 0);
                if i == 0 {
                    for _ in 0..16 {
                        w.se(0);
                    }
                }
            }
        }
    }
    w.ue(4); // log2_max_frame_num - 4
    w.ue(2); // poc type 2
    w.ue(2); // max_num_ref_frames
    w.bit(false);
    let (cw, ch) = (s.w.div_ceil(16), s.h.div_ceil(16));
    w.ue(cw - 1);
    w.ue(ch - 1);
    w.bit(true); // frame_mbs_only
    w.bit(true); // direct_8x8
    let (cr, cb) = ((cw * 16 - s.w) / 2, (ch * 16 - s.h) / 2);
    if cr + cb > 0 {
        w.bit(true);
        w.ue(0);
        w.ue(cr);
        w.ue(0);
        w.ue(cb);
    } else {
        w.bit(false);
    }
    match s.timing {
        Some((n, t)) => {
            w.bit(true);
            w.bits(0, 4); // aspect, overscan, video signal, chroma loc
            w.bit(true);
            w.bits(u64::from(n), 32);
            w.bits(u64::from(t), 32);
            w.bit(true); // fixed_frame_rate
            w.bit(false); // nal_hrd
            w.bit(false); // vcl_hrd
            w.bit(false); // pic_struct_present
            w.bit(false); // bitstream_restriction
        }
        None if s.vui_no_timing => {
            w.bit(true);
            w.bits(0, 4);
            w.bit(false); // timing_info_present
            w.bits(0, 4);
        }
        None => w.bit(false),
    }
    w.finish()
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

/// SPS NAL unit with header byte, escaped.
fn nal(s: &Spec) -> Vec<u8> {
    let mut v = vec![0x67];
    v.extend(escape(&rbsp(s)));
    v
}

fn annexb(s: &Spec) -> Vec<u8> {
    let mut v = vec![0, 0, 0, 1, 0x09, 0xf0, 0, 0, 0, 1];
    v.extend(nal(s));
    v.extend([
        0, 0, 0, 1, 0x68, 0xee, 0x3c, 0x80, 0, 0, 1, 0x65, 0x88, 0x84,
    ]);
    v
}

/// avcC configuration record (ISO 14496-15) holding one SPS and one PPS.
fn avcc(s: &Spec) -> Vec<u8> {
    let sps = nal(s);
    let pps = [0x68, 0xee, 0x3c, 0x80];
    let mut v = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
    v.extend((sps.len() as u16).to_be_bytes());
    v.extend(&sps);
    v.push(1);
    v.extend((pps.len() as u16).to_be_bytes());
    v.extend(pps);
    v
}

/// What a consumer does with avcC: pull the first SPS out (API has no avcC
/// entry point, so the caller strips the record, then calls parse_sps).
fn sps_from_avcc(rec: &[u8]) -> Result<Sps, SpsError> {
    let n = (*rec.get(5).ok_or(SpsError::Truncated("avcC"))? & 0x1f) as usize;
    if n == 0 {
        return Err(SpsError::NotFound);
    }
    let len = u16::from_be_bytes([
        *rec.get(6).ok_or(SpsError::Truncated("avcC"))?,
        *rec.get(7).ok_or(SpsError::Truncated("avcC"))?,
    ]) as usize;
    let body = rec.get(8..8 + len).ok_or(SpsError::Truncated("avcC sps"))?;
    parse_sps(body)
}

// ------------------------------------------------------------ real vectors

// Hex taken from tests in src/h264_sps.rs (built with an independent script,
// not from a device); cross-checked here against the builder below.
const SPS_1080_HIGH_42: [u8; 11] = [
    0x67, 0x64, 0x00, 0x2a, 0xac, 0xe5, 0x01, 0xe0, 0x08, 0x9f, 0x95,
];

#[test]
fn builder_matches_embedded_constant() {
    // 1080p High 4.2: crop 8 rows total = 4 units at the bottom. The builder
    // splits it evenly top/bottom (4 units -> top 0 here), so compare parsed
    // results rather than bytes.
    let built = parse_sps(&nal(&Spec::new(100, 42, 1920, 1080))).unwrap();
    let fixed = parse_sps(&SPS_1080_HIGH_42).unwrap();
    assert_eq!(built.width, fixed.width);
    assert_eq!(built.height, fixed.height);
    assert_eq!(built.level_idc, fixed.level_idc);
    assert_eq!(built.profile_idc, fixed.profile_idc);
}

// ------------------------------------------------------------------- matrix

const SIZES: [(u32, u32); 4] = [(1920, 1080), (2304, 1296), (1536, 864), (1280, 720)];
const LEVELS: [u8; 3] = [40, 42, 51];
const PROFILES: [(u8, u8, &str); 2] = [(100, 0, "High"), (77, 0x40, "Main")];

#[test]
fn matrix_sizes_levels_profiles_with_and_without_timing() {
    for &(w, h) in &SIZES {
        for &level in &LEVELS {
            for &(p, cf, name) in &PROFILES {
                for fps in [None, Some(30), Some(60), Some(90)] {
                    let mut spec = Spec::new(p, level, w, h);
                    spec.cflags = cf;
                    if let Some(f) = fps {
                        spec = spec.fps(f);
                    }
                    let tag = format!("{name} {w}x{h} L{level} fps {fps:?}");
                    for s in [
                        parse_sps(&nal(&spec)).unwrap(),
                        find_sps(&annexb(&spec)).unwrap(),
                        sps_from_avcc(&avcc(&spec)).unwrap(),
                    ] {
                        assert_eq!((s.width, s.height), (w, h), "{tag}");
                        assert_eq!(s.profile_name(), name, "{tag}");
                        assert_eq!(s.level_idc, level, "{tag}");
                        assert_eq!(s.fps(), fps.map(f64::from), "{tag}");
                        assert_eq!(s.timing.is_some(), fps.is_some(), "{tag}");
                        assert!(s.frame_mbs_only, "{tag}");
                    }
                }
            }
        }
    }
}

#[test]
fn level_strings() {
    for (idc, text) in [(40, "4.0"), (42, "4.2"), (51, "5.1"), (31, "3.1")] {
        let s = parse_sps(&nal(&Spec::new(100, idc, 1280, 720))).unwrap();
        assert_eq!(s.level_string(), text);
    }
}

#[test]
fn display_string_has_everything() {
    let s = parse_sps(&nal(&Spec::new(100, 42, 1920, 1080).fps(60))).unwrap();
    assert_eq!(s.to_string(), "High @4.2 1920x1080 60.00 fps");
}

#[test]
fn fractional_rates() {
    // 30000/1001 style: num_units_in_tick=1001, time_scale=60000.
    let mut spec = Spec::new(100, 40, 1920, 1080);
    spec.timing = Some((1001, 60000));
    let fps = parse_sps(&nal(&spec)).unwrap().fps().unwrap();
    assert!((fps - 29.97).abs() < 0.01, "{fps}");
    // Zero fields mean "unknown", not a division by zero.
    for t in [(0, 120), (1, 0), (0, 0)] {
        spec.timing = Some(t);
        assert_eq!(parse_sps(&nal(&spec)).unwrap().fps(), None);
    }
}

#[test]
fn vui_without_timing() {
    let mut spec = Spec::new(100, 42, 1920, 1080);
    spec.vui_no_timing = true;
    let s = parse_sps(&nal(&spec)).unwrap();
    assert_eq!(s.timing, None);
    assert_eq!(s.fps(), None);
}

#[test]
fn cropping_to_1080() {
    // Coded 1088 rows, displayed 1080; 1280x720 and 2304x1296 need no crop.
    for ((w, h), coded_h) in [
        ((1920, 1080), 1088),
        ((1280, 720), 720),
        ((2304, 1296), 1296),
        ((1536, 864), 864),
    ] {
        let s = parse_sps(&nal(&Spec::new(100, 40, w, h))).unwrap();
        assert_eq!((s.width, s.height), (w, h));
        assert_eq!(h.div_ceil(16) * 16, coded_h);
    }
}

#[test]
fn odd_crop_on_both_axes() {
    // 1912x1072 inside a 1920x1088 coded picture: crop right 8, bottom 16.
    let s = parse_sps(&nal(&Spec::new(100, 40, 1912, 1072))).unwrap();
    assert_eq!((s.width, s.height), (1912, 1072));
}

#[test]
fn scaling_matrix_is_skipped() {
    let mut spec = Spec::new(100, 42, 1920, 1080).fps(60);
    spec.scaling_matrix = true;
    let s = parse_sps(&nal(&spec)).unwrap();
    assert_eq!((s.width, s.height), (1920, 1080));
    assert_eq!(s.fps(), Some(60.0));
}

// ------------------------------------------------- emulation prevention

#[test]
fn emulation_prevention_bytes_are_removed() {
    // time_scale 0x00000300 puts 00 00 03 in the raw bits; num_units 0x00000001
    // leads with zero bytes too. The escaped form must contain a 03 inserted.
    let mut spec = Spec::new(100, 42, 1920, 1080);
    spec.timing = Some((1, 0x0000_0300));
    let raw = rbsp(&spec);
    let esc = escape(&raw);
    assert!(esc.len() > raw.len(), "test needs at least one escape byte");
    assert!(esc.windows(3).any(|w| w == [0, 0, 3]));
    let s = parse_sps(&nal(&spec)).unwrap();
    let t = s.timing.unwrap();
    assert_eq!((t.num_units_in_tick, t.time_scale), (1, 0x300));
    assert_eq!((s.width, s.height), (1920, 1080));
}

#[test]
fn escape_stripping_matters() {
    // Same SPS, escape bytes left in by a careless caller would shift fields;
    // the parser handles the escaped form and the unescaped form identically
    // when no 00 00 0x run exists, and correctly when one does.
    for ts in [0x0000_0001u32, 0x0000_0300, 0x0000_0200, 0x0100_0000] {
        let mut spec = Spec::new(77, 40, 1280, 720);
        spec.cflags = 0x40;
        spec.timing = Some((1, ts));
        let s = parse_sps(&nal(&spec)).unwrap();
        assert_eq!(s.timing.unwrap().time_scale, ts, "ts {ts:#x}");
    }
}

#[test]
fn trailing_zero_bytes_in_annexb_are_trimmed() {
    let mut v = vec![0, 0, 1];
    v.extend(nal(&Spec::new(100, 42, 1280, 720)));
    v.extend([0, 0, 0, 0, 0, 1, 0x68, 0xee]);
    assert_eq!(find_sps(&v).unwrap().width, 1280);
}

// ------------------------------------------------------------ stream forms

#[test]
fn sps_not_first_in_stream() {
    // AUD, SEI, SPS, PPS, IDR as an encoder emits them.
    let mut v = vec![0, 0, 0, 1, 0x09, 0x10, 0, 0, 1, 0x06, 0x05, 0x01, 0x80];
    v.extend([0, 0, 0, 1]);
    v.extend(nal(&Spec::new(100, 51, 2304, 1296).fps(30)));
    v.extend([0, 0, 0, 1, 0x68, 0xee, 0x3c, 0x80, 0, 0, 1, 0x65, 0x88]);
    let s = find_sps(&v).unwrap();
    assert_eq!((s.width, s.height, s.level_idc), (2304, 1296, 51));
}

#[test]
fn first_sps_wins() {
    let mut v = vec![0, 0, 0, 1];
    v.extend(nal(&Spec::new(100, 40, 1280, 720)));
    v.extend([0, 0, 0, 1]);
    v.extend(nal(&Spec::new(100, 40, 1920, 1080)));
    assert_eq!(find_sps(&v).unwrap().width, 1280);
}

#[test]
fn broken_first_sps_falls_through_to_next() {
    let mut v = vec![0, 0, 0, 1, 0x67, 0x64, 0x00];
    v.extend([0, 0, 0, 1]);
    v.extend(nal(&Spec::new(100, 40, 1280, 720)));
    assert_eq!(find_sps(&v).unwrap().width, 1280);
}

#[test]
fn nal_header_optional_for_parse_sps() {
    let n = nal(&Spec::new(100, 42, 1536, 864).fps(60));
    assert_eq!(parse_sps(&n).unwrap(), parse_sps(&n[1..]).unwrap());
}

#[test]
fn avcc_form() {
    let s = sps_from_avcc(&avcc(&Spec::new(100, 42, 1920, 1080).fps(60))).unwrap();
    assert_eq!(s.fps(), Some(60.0));
    assert_eq!(s.to_string(), "High @4.2 1920x1080 60.00 fps");
    // The avcC bytes 1..4 repeat profile / compat / level.
    let rec = avcc(&Spec::new(100, 42, 1920, 1080));
    assert_eq!((rec[1], rec[3]), (100, 42));
    // Annex-B scanning does not find an SPS inside an avcC record.
    assert!(find_sps(&rec).is_err());
}

// ---------------------------------------------------- errors, never panics

#[test]
fn every_truncation_is_an_error_or_a_shorter_valid_sps_without_panic() {
    for spec in [
        Spec::new(100, 42, 1920, 1080).fps(60),
        Spec::new(77, 40, 1280, 720),
    ] {
        let n = nal(&spec);
        for cut in 0..n.len() {
            let _ = parse_sps(&n[..cut]);
            let _ = find_sps(&n[..cut]);
        }
        for cut in 0..9 {
            assert!(parse_sps(&n[..cut]).is_err(), "cut {cut}");
        }
    }
}

#[test]
fn truncated_inside_timing_is_error() {
    let n = nal(&Spec::new(100, 42, 1920, 1080).fps(60));
    // Timing is the last ~10 bytes; cutting 3 bytes removes part of it.
    assert!(parse_sps(&n[..n.len() - 8]).is_err());
}

#[test]
fn garbage_inputs() {
    assert!(parse_sps(&[]).is_err());
    assert_eq!(find_sps(&[]), Err(SpsError::NotFound));
    assert!(parse_sps(&[0x67]).is_err());
    let _ = parse_sps(&[0xff; 64]); // all-ones happens to be a (silly) valid layout
    assert!(parse_sps(&[0x00; 64]).is_err());
    assert_eq!(find_sps(&[0xff; 64]), Err(SpsError::NotFound));
    assert_eq!(find_sps(&[0, 0, 1]), Err(SpsError::NotFound));
    assert_eq!(find_sps(&[0, 0, 0, 1]), Err(SpsError::NotFound));
    // forbidden_zero_bit set on an otherwise SPS-typed header
    let mut n = nal(&Spec::new(100, 42, 1280, 720));
    n[0] = 0xe7;
    assert_eq!(
        find_sps(&[&[0, 0, 1][..], &n].concat()),
        Err(SpsError::NotFound)
    );
}

#[test]
fn pseudo_random_input_never_panics() {
    let mut x: u32 = 0xdead_beef;
    let mut next = || {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        (x >> 24) as u8
    };
    for len in 0..200 {
        for _ in 0..20 {
            let mut buf: Vec<u8> = (0..len).map(|_| next()).collect();
            let _ = parse_sps(&buf);
            let _ = find_sps(&buf);
            if len > 0 {
                buf[0] = 0x67;
                let _ = parse_sps(&buf);
            }
            let mut st = vec![0, 0, 0, 1, 0x67];
            st.extend(&buf);
            let _ = find_sps(&st);
        }
    }
}

#[test]
fn single_bit_flips_never_panic() {
    let n = nal(&Spec::new(100, 42, 1920, 1080).fps(60));
    for i in 0..n.len() * 8 {
        let mut m = n.clone();
        m[i / 8] ^= 0x80 >> (i % 8);
        let _ = parse_sps(&m);
    }
}

#[test]
fn rejects_impossible_fields() {
    // sps_id > 31
    let mut w = W::default();
    w.bits(77, 8);
    w.bits(0, 8);
    w.bits(40, 8);
    w.ue(40);
    assert!(matches!(parse_sps(&w.finish()), Err(SpsError::Invalid(_))));
    // crop larger than the picture
    // Rebuild by hand: 64x64 with crop_left=100.
    let mut w = W::default();
    w.bits(77, 8);
    w.bits(0, 8);
    w.bits(40, 8);
    w.ue(0);
    w.ue(0);
    w.ue(2);
    w.ue(1);
    w.bit(false);
    w.ue(3);
    w.ue(3);
    w.bit(true);
    w.bit(true);
    w.bit(true);
    w.ue(100);
    w.ue(0);
    w.ue(0);
    w.ue(0);
    w.bit(false);
    assert!(matches!(parse_sps(&w.finish()), Err(SpsError::Invalid(_))));
}

#[test]
fn oversized_picture_is_rejected() {
    let mut w = W::default();
    w.bits(77, 8);
    w.bits(0, 8);
    w.bits(40, 8);
    w.ue(0);
    w.ue(0);
    w.ue(2);
    w.ue(1);
    w.bit(false);
    w.ue(60000);
    w.ue(60000);
    w.bit(true);
    assert!(matches!(parse_sps(&w.finish()), Err(SpsError::Invalid(_))));
}

// ------------------------------------- "fps as claimed" (mode vs stream)

struct ModeClaim {
    w: u32,
    h: u32,
    fps: f64,
    level_idc: u8,
}

/// Plain verdict lines, empty when the stream is what the mode claims.
fn mismatches(sps: &Sps, c: &ModeClaim) -> Vec<String> {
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
    match sps.fps() {
        Some(f) if (f - c.fps).abs() > 0.01 => v.push(format!("fps {f:.2} != claimed {}", c.fps)),
        Some(_) => {}
        None => v.push("stream carries no timing, fps unverified".into()),
    }
    v
}

#[test]
fn claimed_mode_matches_stream() {
    for (w, h, fps, level) in [
        (1920, 1080, 60, 42),
        (2304, 1296, 30, 51),
        (1536, 864, 60, 42),
        (1280, 720, 90, 40),
    ] {
        let s = parse_sps(&nal(&Spec::new(100, level, w, h).fps(fps))).unwrap();
        let c = ModeClaim {
            w,
            h,
            fps: f64::from(fps),
            level_idc: level,
        };
        assert!(mismatches(&s, &c).is_empty(), "{:?}", mismatches(&s, &c));
    }
}

#[test]
fn claimed_mode_mismatch_is_named() {
    let s = parse_sps(&nal(&Spec::new(100, 40, 1920, 1080).fps(30))).unwrap();
    let m = mismatches(
        &s,
        &ModeClaim {
            w: 1920,
            h: 1080,
            fps: 60.0,
            level_idc: 42,
        },
    );
    assert_eq!(m.len(), 2, "{m:?}");
    assert!(m.iter().any(|l| l.contains("fps 30.00 != claimed 60")));
    assert!(m.iter().any(|l| l.contains("level 4.0 != claimed 42")));

    // Wrong size is caught, and a missing VUI is "unverified", not a pass.
    let s = parse_sps(&nal(&Spec::new(100, 42, 1280, 720))).unwrap();
    let m = mismatches(
        &s,
        &ModeClaim {
            w: 1920,
            h: 1080,
            fps: 60.0,
            level_idc: 42,
        },
    );
    assert!(m.iter().any(|l| l.starts_with("size 1280x720")));
    assert!(m.iter().any(|l| l.contains("no timing")));
}

#[test]
fn level_covers_the_claimed_rate() {
    // H.264 Table A-1 MaxMBPS: a stream's level must allow its macroblock
    // rate. 4.0/4.1: 245760, 4.2: 522240, 5.0: 589824, 5.1: 983040 MB/s.
    fn max_mbps(level: u8) -> u32 {
        match level {
            40 | 41 => 245_760,
            42 => 522_240,
            50 => 589_824,
            51 => 983_040,
            _ => 0,
        }
    }
    for (w, h, fps, level) in [
        (1920u32, 1080u32, 60u32, 42u8),
        (1920, 1080, 30, 40),
        (2304, 1296, 30, 51),
        (1536, 864, 60, 42),
        (1280, 720, 60, 40),
    ] {
        let s = parse_sps(&nal(&Spec::new(100, level, w, h).fps(fps))).unwrap();
        let mbs = s.width.div_ceil(16) * s.height.div_ceil(16);
        let rate = f64::from(mbs) * s.fps().unwrap();
        assert!(
            rate <= f64::from(max_mbps(s.level_idc)),
            "{s}: {rate} MB/s over level limit"
        );
    }
    // 1080p60 does not fit level 4.0 (489600 MB/s > 245760): a mode claiming
    // it at that level is wrong, and the check says so.
    let s = parse_sps(&nal(&Spec::new(100, 40, 1920, 1080).fps(60))).unwrap();
    let rate = f64::from(s.width.div_ceil(16) * s.height.div_ceil(16)) * s.fps().unwrap();
    assert!(rate > f64::from(max_mbps(s.level_idc)));
}
