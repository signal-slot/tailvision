//! Streaming parser for the `TVR1` record stream that `cvi-still` writes in
//! its video mode (format: `lichee/cvi-still/cvi-still.c`, `lichee/README.md`).
//!
//! Each record is a 24-byte header (`"TVR1"`, type, 3 zero bytes, frame
//! number u32, payload length u32, time stamp u64 in microseconds, all little
//! endian) followed by the payload. The parser is synchronous and
//! incremental: [`Parser::feed`] takes bytes in any split (a pipe read, say)
//! and hands back at most one record per call together with the number of
//! bytes it used, so at most one record is ever held in memory. A record that
//! lies whole inside the chunk is returned borrowed, without a copy.
//!
//! ```ignore
//! let mut p = Parser::new();
//! loop {
//!     let n = pipe.read(&mut buf)?;
//!     if n == 0 { break; }
//!     let mut data = &buf[..n];
//!     while !data.is_empty() {
//!         let (used, rec) = p.feed(data)?;
//!         data = &data[used..];
//!         if let Some(rec) = rec { /* handle */ }
//!     }
//! }
//! p.finish()?; // truncated tail or missing end record
//! ```

use std::borrow::Cow;
use std::fmt;

use serde::{Deserialize, Serialize};

pub const MAGIC: &[u8; 4] = b"TVR1";
pub const HEADER_LEN: usize = 24;
/// Largest H.264 access unit or analysis payload accepted.
pub const MAX_BINARY_PAYLOAD: usize = 8 << 20;
/// Largest JSON (info / end) payload accepted.
pub const MAX_JSON_PAYLOAD: usize = 64 << 10;

const T_H264: u8 = 1;
const T_ANALYSIS: u8 = 2;
const T_INFO: u8 = 3;
const T_END: u8 = 4;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    BadMagic([u8; 4]),
    UnknownType(u8),
    NonZeroReserved,
    /// Payload length above the limit for the record type.
    TooLarge {
        kind: &'static str,
        len: u32,
        max: usize,
    },
    BadAnalysis(String),
    BadJson(&'static str, String),
    /// The first record must be the info record.
    MissingInfo(&'static str),
    DuplicateInfo,
    /// Bytes after the end record.
    TrailingData,
    /// EOF in the middle of a record.
    Truncated {
        records: u64,
        detail: String,
    },
    /// EOF between records but the end record never came.
    MissingEnd {
        records: u64,
    },
    /// An earlier call failed; the stream cannot be resynchronised.
    Poisoned,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::BadMagic(m) => write!(f, "tvr1: bad magic {m:02x?} (expected \"TVR1\")"),
            Error::UnknownType(t) => write!(f, "tvr1: unknown record type {t}"),
            Error::NonZeroReserved => write!(f, "tvr1: reserved header bytes are not zero"),
            Error::TooLarge { kind, len, max } => {
                write!(
                    f,
                    "tvr1: {kind} record of {len} bytes exceeds the limit of {max}"
                )
            }
            Error::BadAnalysis(s) => write!(f, "tvr1: bad analysis record: {s}"),
            Error::BadJson(k, s) => write!(f, "tvr1: bad {k} record JSON: {s}"),
            Error::MissingInfo(k) => write!(f, "tvr1: {k} record before the info record"),
            Error::DuplicateInfo => write!(f, "tvr1: second info record"),
            Error::TrailingData => write!(f, "tvr1: data after the end record"),
            Error::Truncated { records, detail } => {
                write!(
                    f,
                    "tvr1: stream truncated after {records} records: {detail}"
                )
            }
            Error::MissingEnd { records } => {
                write!(
                    f,
                    "tvr1: stream ended after {records} records without an end record"
                )
            }
            Error::Poisoned => write!(f, "tvr1: parser stopped after an earlier error"),
        }
    }
}

impl std::error::Error for Error {}

/// The info record: the stream header. The codec is always H.264 in this
/// format version (the record type says so); it is spelled out for callers.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Info {
    /// Encoded size.
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    #[serde(default)]
    pub frame_period_us: u64,
    #[serde(default)]
    pub exposure_us: u64,
    #[serde(default)]
    pub full_exposure: bool,
    /// Crop in pixels of the 2304x1296 frame.
    #[serde(default)]
    pub roi: Option<[u32; 4]>,
    /// `[x, y, w, h, aw, ah]`: region in sensor pixels and analysis frame size.
    #[serde(default)]
    pub analysis: Option<[u32; 6]>,
    #[serde(default)]
    pub max_fps: Option<f64>,
    #[serde(default)]
    pub requested_fps: Option<f64>,
    #[serde(default)]
    pub fps_clamped: bool,
    #[serde(default)]
    pub exposure_margin_us: Option<u64>,
    #[serde(default)]
    pub gain: Option<f64>,
    #[serde(default)]
    pub bitrate: Option<u64>,
    #[serde(default)]
    pub intra: Option<u32>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default = "h264")]
    pub codec: String,
}

fn h264() -> String {
    "h264".into()
}

impl Info {
    /// Size of the analysis frames, if the stream has them.
    pub fn analysis_size(&self) -> Option<(u32, u32)> {
        self.analysis.map(|a| (a[4], a[5]))
    }
}

/// The end record.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct End {
    pub frames: u64,
    #[serde(default)]
    pub dropped: u64,
    #[serde(default)]
    pub encoder_errors: u64,
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default)]
    pub analysis_frames: u64,
    #[serde(default)]
    pub stopped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoUnit<'a> {
    /// The camera's frame counter; a gap means a lost frame.
    pub frame: u32,
    pub pts_us: u64,
    /// The access unit holds an IDR slice (NAL type 5).
    pub keyframe: bool,
    /// Annex B bytes.
    pub data: Cow<'a, [u8]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisFrame<'a> {
    pub frame: u32,
    pub pts_us: u64,
    pub width: u16,
    pub height: u16,
    /// `width * height` luma bytes, rows top to bottom.
    pub luma: Cow<'a, [u8]>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Record<'a> {
    Info(Info),
    Video(VideoUnit<'a>),
    Analysis(AnalysisFrame<'a>),
    End(End),
}

impl Record<'_> {
    pub fn into_owned(self) -> Record<'static> {
        match self {
            Record::Info(i) => Record::Info(i),
            Record::End(e) => Record::End(e),
            Record::Video(v) => Record::Video(VideoUnit {
                data: Cow::Owned(v.data.into_owned()),
                ..v
            }),
            Record::Analysis(a) => Record::Analysis(AnalysisFrame {
                luma: Cow::Owned(a.luma.into_owned()),
                ..a
            }),
        }
    }
}

#[derive(Clone, Copy)]
struct Header {
    kind: u8,
    frame: u32,
    len: usize,
    pts_us: u64,
}

/// Incremental parser; see the module documentation.
pub struct Parser {
    hdr: [u8; HEADER_LEN],
    hlen: usize,
    cur: Option<Header>,
    buf: Vec<u8>,
    records: u64,
    seen_info: bool,
    seen_end: bool,
    failed: bool,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    pub fn new() -> Self {
        Parser {
            hdr: [0; HEADER_LEN],
            hlen: 0,
            cur: None,
            buf: Vec::new(),
            records: 0,
            seen_info: false,
            seen_end: false,
            failed: false,
        }
    }

    /// Records completed so far.
    pub fn records(&self) -> u64 {
        self.records
    }

    /// Consume bytes from `data` until one record is complete or `data` runs
    /// out. Returns the number of bytes used and the record, if one finished.
    /// Call again with the rest of `data` while it is non-empty. After an
    /// error every further call fails with [`Error::Poisoned`].
    pub fn feed<'a>(&mut self, data: &'a [u8]) -> Result<(usize, Option<Record<'a>>), Error> {
        if self.failed {
            return Err(Error::Poisoned);
        }
        self.feed_inner(data).inspect_err(|_| self.failed = true)
    }

    fn feed_inner<'a>(&mut self, data: &'a [u8]) -> Result<(usize, Option<Record<'a>>), Error> {
        if self.seen_end && !data.is_empty() {
            return Err(Error::TrailingData);
        }
        let mut used = 0;
        if self.cur.is_none() {
            let take = (HEADER_LEN - self.hlen).min(data.len());
            self.hdr[self.hlen..self.hlen + take].copy_from_slice(&data[..take]);
            self.hlen += take;
            used = take;
            // Fail on a wrong magic at once rather than after 24 bytes.
            let m = self.hlen.min(4);
            if let Some(i) = (0..m).find(|&i| self.hdr[i] != MAGIC[i]) {
                // Report only up to the first wrong byte (rest zero), so the
                // value does not depend on how the input was chunked.
                let mut bad = [0u8; 4];
                bad[..=i].copy_from_slice(&self.hdr[..=i]);
                return Err(Error::BadMagic(bad));
            }
            if self.hlen < HEADER_LEN {
                return Ok((used, None));
            }
            self.cur = Some(self.parse_header()?);
            self.hlen = 0;
        }
        let h = self.cur.expect("header parsed");
        let rest = &data[used..];
        if self.buf.is_empty() && rest.len() >= h.len {
            // The whole payload is in this chunk: borrow it.
            let rec = self.complete(h, Cow::Borrowed(&rest[..h.len]))?;
            return Ok((used + h.len, Some(rec)));
        }
        let take = (h.len - self.buf.len()).min(rest.len());
        self.buf.extend_from_slice(&rest[..take]);
        used += take;
        if self.buf.len() < h.len {
            return Ok((used, None));
        }
        let payload = std::mem::take(&mut self.buf);
        let rec = self.complete(h, Cow::Owned(payload))?;
        Ok((used, Some(rec)))
    }

    fn parse_header(&self) -> Result<Header, Error> {
        let h = &self.hdr;
        let kind = h[4];
        if h[5..8] != [0, 0, 0] {
            return Err(Error::NonZeroReserved);
        }
        let (name, max) = match kind {
            T_H264 => ("h264", MAX_BINARY_PAYLOAD),
            T_ANALYSIS => ("analysis", MAX_BINARY_PAYLOAD),
            T_INFO => ("info", MAX_JSON_PAYLOAD),
            T_END => ("end", MAX_JSON_PAYLOAD),
            t => return Err(Error::UnknownType(t)),
        };
        let len = u32::from_le_bytes(h[12..16].try_into().unwrap());
        if len as usize > max {
            return Err(Error::TooLarge {
                kind: name,
                len,
                max,
            });
        }
        Ok(Header {
            kind,
            frame: u32::from_le_bytes(h[8..12].try_into().unwrap()),
            len: len as usize,
            pts_us: u64::from_le_bytes(h[16..24].try_into().unwrap()),
        })
    }

    fn complete<'a>(&mut self, h: Header, payload: Cow<'a, [u8]>) -> Result<Record<'a>, Error> {
        self.cur = None;
        let rec = match h.kind {
            T_INFO => {
                if self.seen_info {
                    return Err(Error::DuplicateInfo);
                }
                let info: Info = serde_json::from_slice(&payload)
                    .map_err(|e| Error::BadJson("info", e.to_string()))?;
                self.seen_info = true;
                Record::Info(info)
            }
            T_H264 | T_ANALYSIS if !self.seen_info => {
                return Err(Error::MissingInfo(if h.kind == T_H264 {
                    "h264"
                } else {
                    "analysis"
                }));
            }
            T_END if !self.seen_info => return Err(Error::MissingInfo("end")),
            T_END => {
                let end: End = serde_json::from_slice(&payload)
                    .map_err(|e| Error::BadJson("end", e.to_string()))?;
                self.seen_end = true;
                Record::End(end)
            }
            T_H264 => Record::Video(VideoUnit {
                frame: h.frame,
                pts_us: h.pts_us,
                keyframe: has_idr(&payload),
                data: payload,
            }),
            _ => {
                if payload.len() < 4 {
                    return Err(Error::BadAnalysis(format!(
                        "{} bytes, need 4 for the size",
                        payload.len()
                    )));
                }
                let w = u16::from_le_bytes([payload[0], payload[1]]);
                let ht = u16::from_le_bytes([payload[2], payload[3]]);
                let want = 4 + w as usize * ht as usize;
                if payload.len() != want {
                    return Err(Error::BadAnalysis(format!(
                        "{w}x{ht} needs {want} bytes, record has {}",
                        payload.len()
                    )));
                }
                let luma = match payload {
                    Cow::Borrowed(b) => Cow::Borrowed(&b[4..]),
                    Cow::Owned(mut v) => {
                        v.drain(..4);
                        Cow::Owned(v)
                    }
                };
                Record::Analysis(AnalysisFrame {
                    frame: h.frame,
                    pts_us: h.pts_us,
                    width: w,
                    height: ht,
                    luma,
                })
            }
        };
        self.records += 1;
        Ok(rec)
    }

    /// Call at EOF. Ok only if the stream ended cleanly with its end record;
    /// otherwise says where it was cut off.
    pub fn finish(&self) -> Result<(), Error> {
        if self.failed {
            return Err(Error::Poisoned);
        }
        let records = self.records;
        if let Some(h) = self.cur {
            return Err(Error::Truncated {
                records,
                detail: format!(
                    "payload of record type {} cut at {} of {} bytes",
                    h.kind,
                    self.buf.len(),
                    h.len
                ),
            });
        }
        if self.hlen > 0 {
            return Err(Error::Truncated {
                records,
                detail: format!("header cut at {} of {HEADER_LEN} bytes", self.hlen),
            });
        }
        if !self.seen_end {
            return Err(Error::MissingEnd { records });
        }
        Ok(())
    }
}

/// True when the Annex B access unit contains an IDR slice (NAL type 5).
fn has_idr(au: &[u8]) -> bool {
    let mut i = 0;
    while i + 3 < au.len() {
        if au[i] == 0 && au[i + 1] == 0 && au[i + 2] == 1 {
            if au[i + 3] & 0x1f == 5 {
                return true;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = r#"{"mode":"2304x1296","width":1152,"height":640,"fps":56.023,"frame_period_us":17850,"exposure_us":17209,"full_exposure":true,"roi":[576,324,1152,640],"analysis":[576,324,1152,648,320,180],"max_fps":56.023,"requested_fps":56.000,"fps_clamped":false,"exposure_margin_us":641,"frame_lines":1336,"exposure_lines":1288,"gain":5.251,"bitrate":4000000,"intra":56}"#;
    const END: &str = r#"{"frames":3,"dropped":0,"encoder_errors":0,"elapsed_ms":53,"analysis_frames":2,"stopped":false}"#;

    fn rec(kind: u8, frame: u32, pts: u64, payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(MAGIC);
        v.push(kind);
        v.extend_from_slice(&[0, 0, 0]);
        v.extend_from_slice(&frame.to_le_bytes());
        v.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        v.extend_from_slice(&pts.to_le_bytes());
        v.extend_from_slice(payload);
        v
    }

    fn analysis_payload(w: u16, h: u16, fill: u8) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&w.to_le_bytes());
        p.extend_from_slice(&h.to_le_bytes());
        p.extend((0..w as usize * h as usize).map(|i| fill.wrapping_add(i as u8)));
        p
    }

    fn idr() -> Vec<u8> {
        vec![
            0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 9, 9, 9,
        ]
    }
    fn pframe() -> Vec<u8> {
        vec![0, 0, 0, 1, 0x41, 5, 6, 7]
    }

    fn stream() -> Vec<u8> {
        let mut s = rec(3, 0, 0, INFO.as_bytes());
        s.extend(rec(2, 10, 1000, &analysis_payload(4, 3, 7)));
        s.extend(rec(1, 10, 1000, &idr()));
        s.extend(rec(2, 11, 18850, &analysis_payload(4, 3, 9)));
        s.extend(rec(1, 11, 18850, &pframe()));
        s.extend(rec(4, 0, 0, END.as_bytes()));
        s
    }

    /// Feed `chunks` and collect owned records; the error ends the run.
    fn run(chunks: &[&[u8]]) -> Result<(Vec<Record<'static>>, Parser), Error> {
        let mut p = Parser::new();
        let mut out = Vec::new();
        for c in chunks {
            let mut d = *c;
            while !d.is_empty() {
                let (n, r) = p.feed(d)?;
                assert!(n > 0, "no progress");
                d = &d[n..];
                out.extend(r.map(Record::into_owned));
            }
        }
        Ok((out, p))
    }

    fn expected() -> Vec<Record<'static>> {
        let info: Info = serde_json::from_str(INFO).unwrap();
        let end: End = serde_json::from_str(END).unwrap();
        let a = |f, pts, fill| {
            Record::Analysis(AnalysisFrame {
                frame: f,
                pts_us: pts,
                width: 4,
                height: 3,
                luma: Cow::Owned(analysis_payload(4, 3, fill)[4..].to_vec()),
            })
        };
        let v = |f, pts, kf, d: Vec<u8>| {
            Record::Video(VideoUnit {
                frame: f,
                pts_us: pts,
                keyframe: kf,
                data: Cow::Owned(d),
            })
        };
        vec![
            Record::Info(info),
            a(10, 1000, 7),
            v(10, 1000, true, idr()),
            a(11, 18850, 9),
            v(11, 18850, false, pframe()),
            Record::End(end),
        ]
    }

    #[test]
    fn every_record_type_whole() {
        let s = stream();
        let (out, p) = run(&[&s]).unwrap();
        assert_eq!(out, expected());
        p.finish().unwrap();
        assert_eq!(p.records(), 6);
        let Record::Info(i) = &out[0] else { panic!() };
        assert_eq!((i.width, i.height), (1152, 640));
        assert_eq!(i.analysis_size(), Some((320, 180)));
        assert_eq!(i.codec, "h264");
        assert!((i.fps - 56.023).abs() < 1e-9);
    }

    #[test]
    fn whole_chunk_is_borrowed() {
        let s = stream();
        let mut p = Parser::new();
        let mut d = &s[..];
        let mut borrowed = 0;
        while !d.is_empty() {
            let (n, r) = p.feed(d).unwrap();
            d = &d[n..];
            match r {
                Some(Record::Video(v)) => borrowed += matches!(v.data, Cow::Borrowed(_)) as u32,
                Some(Record::Analysis(a)) => borrowed += matches!(a.luma, Cow::Borrowed(_)) as u32,
                _ => {}
            }
        }
        assert_eq!(borrowed, 4);
    }

    #[test]
    fn split_at_every_offset() {
        let s = stream();
        for cut in 0..=s.len() {
            let (out, p) = run(&[&s[..cut], &s[cut..]]).unwrap();
            assert_eq!(out, expected(), "cut {cut}");
            p.finish().unwrap();
        }
    }

    #[test]
    fn split_at_every_pair_of_offsets_in_a_small_stream() {
        let mut s = rec(3, 0, 0, INFO.as_bytes());
        s.extend(rec(2, 1, 5, &analysis_payload(2, 2, 1)));
        s.extend(rec(1, 1, 5, &pframe()));
        s.extend(rec(4, 0, 0, END.as_bytes()));
        let whole = run(&[&s]).unwrap().0;
        for a in 0..=s.len() {
            for b in a..=s.len() {
                let (out, p) = run(&[&s[..a], &s[a..b], &s[b..]]).unwrap();
                assert_eq!(out, whole, "cuts {a},{b}");
                p.finish().unwrap();
            }
        }
    }

    #[test]
    fn byte_at_a_time() {
        let s = stream();
        let chunks: Vec<&[u8]> = s.chunks(1).collect();
        let (out, p) = run(&chunks).unwrap();
        assert_eq!(out, expected());
        p.finish().unwrap();
    }

    #[test]
    fn buffer_never_exceeds_one_record() {
        let s = stream();
        let mut p = Parser::new();
        let mut max = 0;
        for c in s.chunks(5) {
            let mut d = c;
            while !d.is_empty() {
                let (n, _) = p.feed(d).unwrap();
                d = &d[n..];
                max = max.max(p.buf.len());
            }
        }
        assert!(max <= INFO.len(), "buffered {max}");
    }

    #[test]
    fn bad_magic() {
        for junk in [
            &b"XVR1"[..],
            b"TVR2",
            b"\0\0\0\0",
            b"hello, this is not a stream at all",
        ] {
            let e = run(&[junk]).err().unwrap();
            assert!(matches!(e, Error::BadMagic(_)), "{e}");
        }
        // Rejected after one byte already.
        let mut p = Parser::new();
        assert!(matches!(p.feed(b"X"), Err(Error::BadMagic(_))));
        assert_eq!(p.feed(b"TVR1"), Err(Error::Poisoned));
        assert_eq!(p.finish(), Err(Error::Poisoned));
        // Garbage after a good record.
        let mut s = rec(3, 0, 0, INFO.as_bytes());
        s.extend_from_slice(b"garbage garbage garbage garbage");
        assert!(matches!(run(&[&s]), Err(Error::BadMagic(_))));
    }

    #[test]
    fn bad_header_fields() {
        let mut r = rec(9, 0, 0, b"");
        assert_eq!(run(&[&r]).err(), Some(Error::UnknownType(9)));
        r = rec(3, 0, 0, INFO.as_bytes());
        r[6] = 1;
        assert_eq!(run(&[&r]).err(), Some(Error::NonZeroReserved));
    }

    #[test]
    fn length_limits() {
        let big = |kind: u8, len: u32| {
            let mut r = rec(kind, 0, 0, b"");
            r[12..16].copy_from_slice(&len.to_le_bytes());
            r
        };
        let mut s = rec(3, 0, 0, INFO.as_bytes());
        s.extend(big(1, MAX_BINARY_PAYLOAD as u32 + 1));
        assert!(matches!(
            run(&[&s]),
            Err(Error::TooLarge { kind: "h264", .. })
        ));
        assert!(matches!(
            run(&[&big(3, MAX_JSON_PAYLOAD as u32 + 1)]),
            Err(Error::TooLarge { kind: "info", .. })
        ));
        assert!(matches!(
            run(&[&big(4, u32::MAX)]),
            Err(Error::TooLarge { kind: "end", .. })
        ));
        assert!(matches!(
            run(&[&big(2, u32::MAX)]),
            Err(Error::TooLarge {
                kind: "analysis",
                ..
            })
        ));
        // Exactly at the limit is accepted (the header alone is not truncated
        // until EOF).
        let mut p = Parser::new();
        let hdr = big(1, MAX_BINARY_PAYLOAD as u32);
        let (n, r) = p.feed(&hdr).unwrap();
        assert_eq!((n, r), (HEADER_LEN, None));
        assert!(matches!(p.finish(), Err(Error::Truncated { .. })));
    }

    #[test]
    fn ordering_rules() {
        let a = rec(1, 1, 1, &pframe());
        assert_eq!(run(&[&a]).err(), Some(Error::MissingInfo("h264")));
        let e = rec(4, 0, 0, END.as_bytes());
        assert_eq!(run(&[&e]).err(), Some(Error::MissingInfo("end")));
        let mut s = rec(3, 0, 0, INFO.as_bytes());
        s.extend(rec(3, 0, 0, INFO.as_bytes()));
        assert_eq!(run(&[&s]).err(), Some(Error::DuplicateInfo));
        let mut s = stream();
        s.push(0);
        assert_eq!(run(&[&s]).err(), Some(Error::TrailingData));
    }

    #[test]
    fn bad_payloads() {
        let mut s = rec(3, 0, 0, INFO.as_bytes());
        let base = s.clone();
        s.extend(rec(2, 1, 1, &[1, 0]));
        assert!(matches!(run(&[&s]), Err(Error::BadAnalysis(_))));
        let mut s = base.clone();
        let mut p = analysis_payload(4, 3, 0);
        p.pop();
        s.extend(rec(2, 1, 1, &p));
        assert!(matches!(run(&[&s]), Err(Error::BadAnalysis(_))));
        assert!(matches!(
            run(&[&rec(3, 0, 0, b"{not json")]),
            Err(Error::BadJson("info", _))
        ));
        let mut s = base;
        s.extend(rec(4, 0, 0, b"[]"));
        assert!(matches!(run(&[&s]), Err(Error::BadJson("end", _))));
    }

    #[test]
    fn truncation_at_every_length() {
        let s = stream();
        let ends = {
            // Offsets where a record ends.
            let mut v = vec![0];
            let mut o = 0;
            while o < s.len() {
                o +=
                    HEADER_LEN + u32::from_le_bytes(s[o + 12..o + 16].try_into().unwrap()) as usize;
                v.push(o);
            }
            v
        };
        for cut in 0..s.len() {
            let (_, p) = run(&[&s[..cut]]).unwrap();
            let err = p.finish().unwrap_err();
            if ends.contains(&cut) {
                assert!(matches!(err, Error::MissingEnd { .. }), "cut {cut}: {err}");
            } else {
                assert!(matches!(err, Error::Truncated { .. }), "cut {cut}: {err}");
            }
        }
        let (_, p) = run(&[&s]).unwrap();
        p.finish().unwrap();
        // Messages name the place.
        let (_, p) = run(&[&s[..s.len() - 3]]).unwrap();
        assert!(p.finish().unwrap_err().to_string().contains("truncated"));
        let (_, p) = run(&[&s[..10]]).unwrap();
        assert!(
            p.finish()
                .unwrap_err()
                .to_string()
                .contains("header cut at 10")
        );
    }

    #[test]
    fn empty_stream_and_empty_payload() {
        let p = Parser::new();
        assert_eq!(p.finish(), Err(Error::MissingEnd { records: 0 }));
        // A zero-length H.264 unit is a valid (empty) record.
        let mut s = rec(3, 0, 0, INFO.as_bytes());
        s.extend(rec(1, 2, 3, b""));
        let (out, _) = run(&[&s]).unwrap();
        let Record::Video(v) = &out[1] else { panic!() };
        assert!(v.data.is_empty() && !v.keyframe);
        let mut p = Parser::new();
        assert_eq!(p.feed(b""), Ok((0, None)));
    }

    #[test]
    fn has_idr_needs_the_whole_start_code() {
        // Each of the three start-code bytes must be checked on its own: a
        // NAL type 5 byte after a near-miss is not an IDR.
        assert!(!has_idr(&[0, 9, 9, 0x65]), "first byte only");
        assert!(!has_idr(&[9, 0, 9, 0x65]), "second byte only");
        assert!(!has_idr(&[9, 9, 1, 0x65]), "third byte only");
        assert!(!has_idr(&[0, 0, 9, 0x65]), "no 1");
        assert!(!has_idr(&[0, 9, 1, 0x65]), "no second zero");
        assert!(!has_idr(&[9, 0, 1, 0x65]), "no first zero");
        assert!(has_idr(&[0, 0, 1, 0x65]));
        // The type is the low five bits only: 0x45 is NAL 5, 0x66 is NAL 6.
        assert!(has_idr(&[0, 0, 1, 0x45]));
        assert!(!has_idr(&[0, 0, 1, 0x66]));
        // A start code later in the unit is found, past a non-IDR one.
        assert!(has_idr(&[7, 0, 0, 1, 0x41, 1, 0, 0, 1, 0x65]));
    }

    #[test]
    fn analysis_frame_with_no_pixels_is_valid() {
        // 4 bytes of size and nothing else: 0x0 is the smallest legal record,
        // and a size of 2x0 (or 0x2) also has no luma.
        let mut s = rec(3, 0, 0, INFO.as_bytes());
        s.extend(rec(2, 5, 9, &analysis_payload(0, 0, 0)));
        s.extend(rec(2, 6, 9, &analysis_payload(2, 0, 0)));
        s.extend(rec(2, 7, 9, &analysis_payload(0, 2, 0)));
        let (out, p) = run(&[&s]).unwrap();
        assert_eq!(p.records(), 4);
        for (rec, (f, w, h)) in out[1..].iter().zip([(5, 0, 0), (6, 2, 0), (7, 0, 2)]) {
            let Record::Analysis(a) = rec else { panic!() };
            assert_eq!((a.frame, a.width, a.height), (f, w, h));
            assert!(a.luma.is_empty());
        }
        // The same split byte by byte takes the owned path.
        let chunks: Vec<&[u8]> = s.chunks(1).collect();
        assert_eq!(run(&chunks).unwrap().0, out);
    }

    #[test]
    fn analysis_length_must_match_exactly_in_both_directions() {
        let base = rec(3, 0, 0, INFO.as_bytes());
        // A short payload (one pixel missing) and a long one (one extra).
        for delta in [-1i32, 1] {
            let mut p = analysis_payload(3, 5, 0);
            if delta < 0 {
                p.pop();
            } else {
                p.push(0);
            }
            let mut s = base.clone();
            s.extend(rec(2, 1, 1, &p));
            let e = run(&[&s]).err().unwrap();
            let Error::BadAnalysis(m) = e else { panic!() };
            // The message names the size and the byte count it wanted.
            assert!(m.contains("3x5 needs 19 bytes"), "{m}");
        }
        // The size is width times height, not their sum.
        let mut p = vec![3, 0, 5, 0];
        p.extend([0; 8]);
        let mut s = base;
        s.extend(rec(2, 1, 1, &p));
        assert!(matches!(run(&[&s]), Err(Error::BadAnalysis(_))));
    }

    #[test]
    fn idr_detection() {
        assert!(has_idr(&idr()));
        assert!(!has_idr(&pframe()));
        assert!(!has_idr(&[0, 0, 1]));
        assert!(has_idr(&[0, 0, 1, 0x25]));
    }
}
