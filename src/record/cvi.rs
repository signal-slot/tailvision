//! The LicheeRV Nano's recorder: `cvi-still --codec h264` (video mode of
//! `lichee/cvi-still`), whose stdout is a sequence of TVR1 records:
//!
//! ```text
//!   0   4  "TVR1"
//!   4   1  type: 1 H.264 access unit (Annex B), 2 analysis frame
//!            (u16 width, u16 height, width*height luma), 3 info JSON, 4 end JSON
//!   5   3  zero
//!   8   4  frame number (the VI's counter: a lost frame is a gap)
//!   12  4  payload length
//!   16  8  time stamp in microseconds
//! ```
//!
//! all little endian, each followed by its payload.

use std::io::{ErrorKind, Read};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};

use super::{Plan, RecEvent, Recorder, RunEnd};

pub(crate) const MAGIC: &[u8; 4] = b"TVR1";
pub(crate) const HEADER_LEN: usize = 24;
pub(crate) const TYPE_AU: u8 = 1;
pub(crate) const TYPE_ANALYSIS: u8 = 2;
pub(crate) const TYPE_INFO: u8 = 3;
pub(crate) const TYPE_END: u8 = 4;

/// Largest H.264 access unit accepted. At the default 4 Mbit/s an IDR of
/// the full 2304x1296 frame is a few hundred KB; 8 MB is far beyond any.
const MAX_AU: usize = 8 << 20;
/// Largest analysis picture: the whole 2304x1296 frame.
const MAX_ANALYSIS_PIXELS: usize = 2304 * 1296;
/// Largest info/end JSON.
const MAX_JSON: usize = 64 << 10;

/// The frame cvi-still's --roi fractions and --analysis pixels refer to:
/// the IMX708's 2x2 binned mode, the same frame its stills show.
pub(crate) const FRAME: (u32, u32) = (2304, 1296);

/// Turns a TVR1 byte stream into [`RecEvent`]s.
pub(crate) struct Tvr1Reader<R> {
    r: R,
    /// Records read so far (for error messages).
    records: u64,
}

impl<R: Read> Tvr1Reader<R> {
    pub(crate) fn new(r: R) -> Self {
        Self { r, records: 0 }
    }

    /// The next event; `None` at a clean end of the stream (between records).
    pub(crate) fn next_event(&mut self) -> Result<Option<RecEvent>> {
        let mut h = [0u8; HEADER_LEN];
        let got = read_full(&mut self.r, &mut h)?;
        if got == 0 {
            return Ok(None);
        }
        let n = self.records;
        ensure!(
            got == HEADER_LEN,
            "stream cut off inside the header of record {n} ({got} of {HEADER_LEN} bytes)"
        );
        ensure!(
            &h[0..4] == MAGIC,
            "record {n} does not start with TVR1 (got {:02x?}): not a cvi-still video stream",
            &h[0..4]
        );
        ensure!(h[5..8] == [0, 0, 0], "record {n}: reserved bytes not zero");
        let typ = h[4];
        let seq = u32::from_le_bytes(h[8..12].try_into().unwrap());
        let len = u32::from_le_bytes(h[12..16].try_into().unwrap()) as usize;
        let pts_us = u64::from_le_bytes(h[16..24].try_into().unwrap());
        let cap = match typ {
            TYPE_AU => MAX_AU,
            TYPE_ANALYSIS => 4 + MAX_ANALYSIS_PIXELS,
            TYPE_INFO | TYPE_END => MAX_JSON,
            t => bail!("record {n}: unknown type {t}"),
        };
        ensure!(
            len <= cap,
            "record {n} (type {typ}): payload of {len} bytes is over the {cap}-byte limit"
        );
        let mut data = vec![0u8; len];
        let got = read_full(&mut self.r, &mut data)?;
        ensure!(
            got == len,
            "stream cut off inside record {n} (type {typ}): {got} of {len} payload bytes"
        );
        self.records += 1;
        Ok(Some(match typ {
            TYPE_AU => {
                ensure!(!data.is_empty(), "record {n}: empty access unit");
                RecEvent::AccessUnit { seq, pts_us, data }
            }
            TYPE_ANALYSIS => {
                ensure!(len >= 4, "record {n}: analysis frame without its size");
                let width = u16::from_le_bytes([data[0], data[1]]) as u32;
                let height = u16::from_le_bytes([data[2], data[3]]) as u32;
                ensure!(
                    width > 0 && height > 0 && len == 4 + (width * height) as usize,
                    "record {n}: analysis frame {width}x{height} with {} luma bytes",
                    len - 4
                );
                data.drain(..4);
                RecEvent::Analysis {
                    seq,
                    pts_us,
                    width,
                    height,
                    luma: data,
                }
            }
            _ => {
                let v: serde_json::Value = serde_json::from_slice(&data)
                    .with_context(|| format!("record {n} (type {typ}): bad JSON"))?;
                ensure!(
                    v.is_object(),
                    "record {n} (type {typ}): JSON is not an object"
                );
                if typ == TYPE_INFO {
                    RecEvent::Info(v)
                } else {
                    RecEvent::End(v)
                }
            }
        }))
    }
}

/// Reads until `buf` is full or the stream ends; returns the bytes read.
fn read_full(r: &mut impl Read, buf: &mut [u8]) -> Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match r.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(k) => got += k,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e).context("read the recorder's stream"),
        }
    }
    Ok(got)
}

/// `cvi-still` in video mode.
pub(crate) struct Cvi {
    /// The program (normally `libcamera::still()`).
    pub program: String,
}

impl Cvi {
    /// The arguments for `plan`.
    pub(crate) fn args(plan: &Plan) -> Vec<String> {
        let mut a: Vec<String> = ["--codec", "h264", "--output", "-", "--timeout"]
            .into_iter()
            .map(String::from)
            .collect();
        a.push(((plan.seconds * 1000.0).round() as u64).max(1).to_string());
        if let Some(f) = plan.fps {
            a.extend(["--framerate".into(), format!("{f:.2}")]);
        }
        if let Some([x, y, w, h]) = plan.roi {
            a.extend(["--roi".into(), format!("{x:.4},{y:.4},{w:.4},{h:.4}")]);
        }
        if plan.full_exposure {
            a.push("--full-exposure".into());
        }
        if let Some([x, y, w, h]) = plan.analysis {
            a.extend([
                "--analysis".into(),
                format!("{x},{y},{w},{h}"),
                "--analysis-max".into(),
                format!("{},{}", plan.analysis_max.0, plan.analysis_max.1),
            ]);
        }
        a.extend(plan.lock_args.iter().cloned());
        a.extend(plan.extra_args.iter().cloned());
        a
    }
}

impl Recorder for Cvi {
    fn name(&self) -> &str {
        &self.program
    }

    fn frame(&self) -> (u32, u32) {
        FRAME
    }

    fn run(&self, plan: &Plan, sink: &mut dyn FnMut(RecEvent) -> Result<()>) -> Result<RunEnd> {
        let mut cmd = Command::new(&self.program);
        cmd.args(Self::args(plan));
        tracing::info!(program = %self.program, args = ?cmd.get_args().collect::<Vec<_>>(), "recording");
        let (read, end) =
            crate::libcamera::stream_camera(&mut cmd, plan.limit, plan.grace, |out| {
                let mut r = Tvr1Reader::new(std::io::BufReader::with_capacity(64 << 10, out));
                while let Some(ev) = r.next_event()? {
                    sink(ev)?;
                }
                Ok(())
            })?;
        Ok(RunEnd {
            stream: read,
            status: end.status,
            stderr: end.stderr,
            timed_out: end.timed_out,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// One TVR1 record.
    pub(crate) fn record(typ: u8, seq: u32, pts_us: u64, payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::with_capacity(HEADER_LEN + payload.len());
        v.extend_from_slice(MAGIC);
        v.extend_from_slice(&[typ, 0, 0, 0]);
        v.extend_from_slice(&seq.to_le_bytes());
        v.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        v.extend_from_slice(&pts_us.to_le_bytes());
        v.extend_from_slice(payload);
        v
    }

    pub(crate) fn analysis(seq: u32, pts_us: u64, w: u16, h: u16, luma: &[u8]) -> Vec<u8> {
        let mut p = Vec::with_capacity(4 + luma.len());
        p.extend_from_slice(&w.to_le_bytes());
        p.extend_from_slice(&h.to_le_bytes());
        p.extend_from_slice(luma);
        record(TYPE_ANALYSIS, seq, pts_us, &p)
    }

    fn all(bytes: &[u8]) -> Result<Vec<RecEvent>> {
        let mut r = Tvr1Reader::new(bytes);
        let mut v = Vec::new();
        while let Some(e) = r.next_event()? {
            v.push(e);
        }
        Ok(v)
    }

    #[test]
    fn record_tvr1_parses_every_type() {
        let mut s = record(TYPE_INFO, 0, 0, br#"{"fps":30}"#);
        s.extend(record(TYPE_AU, 7, 1000, &[0, 0, 0, 1, 0x65, 1]));
        s.extend(analysis(7, 1000, 2, 3, &[1, 2, 3, 4, 5, 6]));
        s.extend(record(TYPE_END, 0, 0, br#"{"frames":1}"#));
        let ev = all(&s).unwrap();
        assert_eq!(ev.len(), 4);
        assert!(matches!(&ev[0], RecEvent::Info(v) if v["fps"] == 30));
        assert!(
            matches!(&ev[1], RecEvent::AccessUnit { seq: 7, pts_us: 1000, data } if data.len() == 6)
        );
        assert!(matches!(
            &ev[2],
            RecEvent::Analysis { seq: 7, width: 2, height: 3, luma, .. } if luma == &[1, 2, 3, 4, 5, 6]
        ));
        assert!(matches!(&ev[3], RecEvent::End(v) if v["frames"] == 1));
        assert!(all(&[]).unwrap().is_empty());
    }

    #[test]
    fn record_tvr1_rejects_garbage() {
        let good = record(TYPE_AU, 1, 2, &[0, 0, 1, 0x65]);
        let cases: Vec<(Vec<u8>, &str)> = vec![
            (
                b"\xff\xd8\xff\xe0 a JPEG, not a video stream at all".to_vec(),
                "TVR1",
            ),
            (good[..10].to_vec(), "header"),
            (good[..good.len() - 1].to_vec(), "cut off inside record"),
            (
                {
                    let mut g = good.clone();
                    g[4] = 9;
                    g
                },
                "unknown type",
            ),
            (
                {
                    let mut g = good.clone();
                    g[6] = 1;
                    g
                },
                "reserved",
            ),
            (
                {
                    let mut g = good.clone();
                    g[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
                    g
                },
                "limit",
            ),
            (analysis(1, 2, 4, 4, &[0; 15]), "analysis frame 4x4"),
            (analysis(1, 2, 0, 4, &[]), "analysis frame 0x4"),
            (record(TYPE_ANALYSIS, 1, 2, &[1]), "without its size"),
            (record(TYPE_INFO, 0, 0, b"{not json"), "bad JSON"),
            (record(TYPE_END, 0, 0, b"[1]"), "not an object"),
            (record(TYPE_AU, 0, 0, b""), "empty access unit"),
        ];
        for (bytes, want) in cases {
            let e = format!("{:#}", all(&bytes).unwrap_err());
            assert!(e.contains(want), "want {want:?}: {e}");
        }
    }

    #[test]
    fn record_tvr1_reads_byte_by_byte() {
        struct OneByte<'a>(&'a [u8]);
        impl Read for OneByte<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                match self.0.split_first() {
                    Some((b, rest)) if !buf.is_empty() => {
                        buf[0] = *b;
                        self.0 = rest;
                        Ok(1)
                    }
                    _ => Ok(0),
                }
            }
        }
        let mut s = record(TYPE_AU, 3, 4, &[0, 0, 1, 0x41, 9, 9]);
        s.extend(record(TYPE_END, 0, 0, b"{}"));
        let mut r = Tvr1Reader::new(OneByte(&s));
        assert!(matches!(
            r.next_event().unwrap(),
            Some(RecEvent::AccessUnit { seq: 3, .. })
        ));
        assert!(matches!(r.next_event().unwrap(), Some(RecEvent::End(_))));
        assert!(r.next_event().unwrap().is_none());
    }

    #[test]
    fn record_cvi_args() {
        let plan = Plan {
            seconds: 2.5,
            fps: Some(50.0),
            roi: Some([0.25, 0.125, 0.5, 0.5]),
            analysis: Some([576, 162, 1152, 648]),
            analysis_max: (320, 240),
            full_exposure: true,
            lock_args: vec!["--awbgains".into(), "1.5,1.6".into()],
            extra_args: vec!["--hflip".into()],
            limit: None,
            grace: std::time::Duration::from_secs(1),
        };
        let a = Cvi::args(&plan).join(" ");
        assert_eq!(
            a,
            "--codec h264 --output - --timeout 2500 --framerate 50.00 \
             --roi 0.2500,0.1250,0.5000,0.5000 --full-exposure \
             --analysis 576,162,1152,648 --analysis-max 320,240 --awbgains 1.5,1.6 --hflip"
        );
        let plain = Plan {
            fps: None,
            roi: None,
            analysis: None,
            full_exposure: false,
            lock_args: vec![],
            extra_args: vec![],
            ..plan
        };
        assert_eq!(
            Cvi::args(&plain).join(" "),
            "--codec h264 --output - --timeout 2500"
        );
    }
}
