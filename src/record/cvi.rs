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
use crate::tvr1::{self, Parser, Record};

#[cfg(test)]
pub(crate) const TYPE_AU: u8 = 1;
#[cfg(test)]
pub(crate) const TYPE_ANALYSIS: u8 = 2;
#[cfg(test)]
pub(crate) const TYPE_INFO: u8 = 3;
#[cfg(test)]
pub(crate) const TYPE_END: u8 = 4;

/// The frame cvi-still's --roi fractions and --analysis pixels refer to:
/// the IMX708's 2x2 binned mode, the same frame its stills show.
pub(crate) const FRAME: (u32, u32) = (2304, 1296);

/// `--mode fast`: 1536x864, the central two thirds of the sensor at the same
/// scale (lichee/README.md, Sensor modes); origin 384,216 in the wide frame.
pub(crate) const FAST: super::FastMode = super::FastMode {
    frame: (1536, 864),
    origin: (384, 216),
    full_max_fps: 56.02,
    max_fps: 120.12,
};

/// Turns a TVR1 byte stream into [`RecEvent`]s, on top of [`tvr1::Parser`]
/// (which checks the magic, the header and the payload limits). A stream
/// that stops between records without the end record is a clean end here
/// (a recorder killed after the hang limit sends none; the caller warns);
/// one cut off inside a record is an error.
pub(crate) struct Tvr1Reader<R> {
    r: R,
    parser: Parser,
    buf: Box<[u8]>,
    /// Unparsed bytes are `buf[pos..len]`.
    pos: usize,
    len: usize,
}

impl<R: Read> Tvr1Reader<R> {
    pub(crate) fn new(r: R) -> Self {
        Self {
            r,
            parser: Parser::new(),
            buf: vec![0u8; 64 << 10].into_boxed_slice(),
            pos: 0,
            len: 0,
        }
    }

    /// The next event; `None` at the end of the stream (between records).
    pub(crate) fn next_event(&mut self) -> Result<Option<RecEvent>> {
        loop {
            if self.pos == self.len {
                let n = loop {
                    match self.r.read(&mut self.buf) {
                        Ok(n) => break n,
                        Err(e) if e.kind() == ErrorKind::Interrupted => {}
                        Err(e) => return Err(e).context("read the recorder's stream"),
                    }
                };
                if n == 0 {
                    return match self.parser.finish() {
                        Ok(()) | Err(tvr1::Error::MissingEnd { .. }) => Ok(None),
                        Err(e) => Err(anyhow::Error::new(e).context("cvi-still video stream")),
                    };
                }
                self.pos = 0;
                self.len = n;
            }
            let n = self.parser.records();
            let (used, rec) = self
                .parser
                .feed(&self.buf[self.pos..self.len])
                .map_err(|e| {
                    anyhow::Error::new(e)
                        .context(format!("record {n} of the cvi-still video stream"))
                })?;
            self.pos += used;
            if let Some(rec) = rec {
                return event(n, rec).map(Some);
            }
        }
    }
}

/// The event of record number `n`, with the checks [`tvr1::Parser`] leaves
/// to its callers (no empty access unit or analysis picture).
fn event(n: u64, rec: Record<'_>) -> Result<RecEvent> {
    Ok(match rec {
        Record::Info(i) => RecEvent::Info(serde_json::to_value(i).context("info record")?),
        Record::End(e) => RecEvent::End(serde_json::to_value(e).context("end record")?),
        Record::Video(v) => {
            ensure!(!v.data.is_empty(), "record {n}: empty access unit");
            RecEvent::AccessUnit {
                seq: v.frame,
                pts_us: v.pts_us,
                data: v.data.into_owned(),
            }
        }
        Record::Analysis(a) => {
            if a.width == 0 || a.height == 0 {
                bail!("record {n}: analysis frame {}x{}", a.width, a.height);
            }
            RecEvent::Analysis {
                seq: a.frame,
                pts_us: a.pts_us,
                width: a.width.into(),
                height: a.height.into(),
                luma: a.luma.into_owned(),
            }
        }
    })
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
        if plan.fast.is_some() {
            a.extend(["--mode".into(), "fast".into()]);
        }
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

    fn fast_mode(&self) -> Option<super::FastMode> {
        Some(FAST)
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
        let mut v = Vec::with_capacity(tvr1::HEADER_LEN + payload.len());
        v.extend_from_slice(tvr1::MAGIC);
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

    const INFO: &[u8] = br#"{"width":64,"height":48,"fps":30}"#;

    fn info() -> Vec<u8> {
        record(TYPE_INFO, 0, 0, INFO)
    }

    #[test]
    fn record_tvr1_parses_every_type() {
        let mut s = info();
        s.extend(record(TYPE_AU, 7, 1000, &[0, 0, 0, 1, 0x65, 1]));
        s.extend(analysis(7, 1000, 2, 3, &[1, 2, 3, 4, 5, 6]));
        s.extend(record(TYPE_END, 0, 0, br#"{"frames":1}"#));
        let ev = all(&s).unwrap();
        assert_eq!(ev.len(), 4);
        assert!(matches!(&ev[0], RecEvent::Info(v) if v["fps"] == 30.0 && v["width"] == 64));
        assert!(
            matches!(&ev[1], RecEvent::AccessUnit { seq: 7, pts_us: 1000, data } if data.len() == 6)
        );
        assert!(matches!(
            &ev[2],
            RecEvent::Analysis { seq: 7, width: 2, height: 3, luma, .. } if luma == &[1, 2, 3, 4, 5, 6]
        ));
        assert!(matches!(&ev[3], RecEvent::End(v) if v["frames"] == 1));
        assert!(all(&[]).unwrap().is_empty());
        // Cut off between records without the end record: a clean end.
        let mut no_end = info();
        no_end.extend(record(TYPE_AU, 1, 2, &[0, 0, 1, 0x65]));
        assert_eq!(all(&no_end).unwrap().len(), 2);
    }

    #[test]
    fn record_tvr1_rejects_garbage() {
        let mut good = info();
        let au = good.len();
        good.extend(record(TYPE_AU, 1, 2, &[0, 0, 1, 0x65]));
        let with = |f: &dyn Fn(&mut Vec<u8>)| {
            let mut g = good.clone();
            f(&mut g);
            g
        };
        let after_info = |r: Vec<u8>| {
            let mut s = info();
            s.extend(r);
            s
        };
        let cases: Vec<(Vec<u8>, &str)> = vec![
            (
                b"\xff\xd8\xff\xe0 a JPEG, not a video stream at all".to_vec(),
                "TVR1",
            ),
            (good[..au + 10].to_vec(), "header cut"),
            (good[..good.len() - 1].to_vec(), "truncated"),
            (with(&|g| g[au + 4] = 9), "unknown record type"),
            (with(&|g| g[au + 6] = 1), "reserved"),
            (
                with(&|g| g[au + 12..au + 16].copy_from_slice(&u32::MAX.to_le_bytes())),
                "exceeds the limit",
            ),
            (
                record(TYPE_AU, 1, 2, &[0, 0, 1, 0x65]),
                "before the info record",
            ),
            (
                after_info(analysis(1, 2, 4, 4, &[0; 15])),
                "4x4 needs 20 bytes",
            ),
            (after_info(analysis(1, 2, 0, 4, &[])), "analysis frame 0x4"),
            (
                after_info(record(TYPE_ANALYSIS, 1, 2, &[1])),
                "need 4 for the size",
            ),
            (
                record(TYPE_INFO, 0, 0, b"{not json"),
                "bad info record JSON",
            ),
            (
                after_info(record(TYPE_END, 0, 0, b"\"done\"")),
                "bad end record JSON",
            ),
            (after_info(record(TYPE_AU, 0, 0, b"")), "empty access unit"),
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
        let mut s = info();
        s.extend(record(TYPE_AU, 3, 4, &[0, 0, 1, 0x41, 9, 9]));
        s.extend(record(TYPE_END, 0, 0, br#"{"frames":1}"#));
        let mut r = Tvr1Reader::new(OneByte(&s));
        assert!(matches!(r.next_event().unwrap(), Some(RecEvent::Info(_))));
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
            fast: None,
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
        let fast = Plan {
            fast: Some(FAST),
            fps: Some(100.0),
            ..plain
        };
        assert_eq!(
            Cvi::args(&fast).join(" "),
            "--codec h264 --output - --timeout 2500 --mode fast --framerate 100.00"
        );
    }

    #[test]
    fn record_cvi_names_its_program() {
        let c = Cvi {
            program: "/opt/bin/cvi-still".into(),
        };
        assert_eq!(c.name(), "/opt/bin/cvi-still");
    }

    /// Fails the first `interrupts` reads with `Interrupted`, then reads
    /// `data`, then (when `then_err`) fails with a hard error.
    struct Flaky<'a> {
        interrupts: u32,
        data: &'a [u8],
        then_err: bool,
    }

    impl Read for Flaky<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.interrupts > 0 {
                self.interrupts -= 1;
                return Err(ErrorKind::Interrupted.into());
            }
            if self.data.is_empty() {
                return if self.then_err {
                    Err(ErrorKind::BrokenPipe.into())
                } else {
                    Ok(0)
                };
            }
            let n = self.data.len().min(buf.len());
            buf[..n].copy_from_slice(&self.data[..n]);
            self.data = &self.data[n..];
            Ok(n)
        }
    }

    #[test]
    fn record_tvr1_retries_an_interrupted_read() {
        let mut s = info();
        s.extend(record(TYPE_END, 0, 0, br#"{"frames":0}"#));
        let mut r = Tvr1Reader::new(Flaky {
            interrupts: 3,
            data: &s,
            then_err: false,
        });
        assert!(matches!(r.next_event().unwrap(), Some(RecEvent::Info(_))));
        assert!(matches!(r.next_event().unwrap(), Some(RecEvent::End(_))));
        assert!(r.next_event().unwrap().is_none());
    }

    #[test]
    fn record_tvr1_reports_a_failed_read() {
        let s = info();
        let mut r = Tvr1Reader::new(Flaky {
            interrupts: 1,
            data: &s,
            then_err: true,
        });
        assert!(matches!(r.next_event().unwrap(), Some(RecEvent::Info(_))));
        let e = format!("{:#}", r.next_event().unwrap_err());
        assert!(e.contains("read the recorder's stream"), "{e}");
        assert!(e.contains("pipe"), "{e}");
    }
}
