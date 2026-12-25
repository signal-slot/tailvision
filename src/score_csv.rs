// SPDX-License-Identifier: MIT
//! Per-frame glitch scores as CSV, written while a recording runs.
//!
//! `x.mp4` gets `x.scores.csv` next to it: one line per frame with the
//! frame number, its time, how many frames were dropped just before it, one
//! column per score and an optional event label. Rows stream through a
//! `BufWriter` (nothing is kept in memory), the file is written as
//! `<name>.part` and renamed when [`ScoreCsvWriter::finish`] has flushed and
//! fsynced it. [`summary`] reads the file back, streaming, for p50/p95/max.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Path of the score CSV that belongs to a recording: `x.mp4` -> `x.scores.csv`.
pub fn csv_path(mp4: &Path) -> PathBuf {
    mp4.with_extension("scores.csv")
}

/// Streaming CSV writer. Holds only the file and its `BufWriter`.
pub struct ScoreCsvWriter {
    out: BufWriter<File>,
    part: PathBuf,
    dest: PathBuf,
    columns: usize,
}

fn part_path(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// Quote a text field if it has a comma, quote or line break.
fn quote(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        let flat = s.replace(['\n', '\r'], " ");
        format!("\"{}\"", flat.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

impl ScoreCsvWriter {
    /// Create `<path>.part` and write the header
    /// `frame,t_ms,dropped_before,<columns...>,event`.
    pub fn create(path: &Path, columns: &[&str]) -> Result<Self> {
        for c in columns {
            if c.contains([',', '"', '\n', '\r']) || c.is_empty() {
                bail!("bad CSV column name {c:?}");
            }
        }
        let part = part_path(path);
        let file = File::create(&part).with_context(|| format!("create {}", part.display()))?;
        let mut out = BufWriter::with_capacity(16 * 1024, file);
        write!(out, "frame,t_ms,dropped_before")?;
        for c in columns {
            write!(out, ",{c}")?;
        }
        writeln!(out, ",event")?;
        Ok(Self {
            out,
            part,
            dest: path.to_path_buf(),
            columns: columns.len(),
        })
    }

    /// Append one frame. `values` must have one entry per column.
    pub fn row(
        &mut self,
        frame: u32,
        t_ms: f64,
        dropped_before: u32,
        values: &[f32],
        event: Option<&str>,
    ) -> Result<()> {
        if values.len() != self.columns {
            bail!(
                "row has {} values, header has {}",
                values.len(),
                self.columns
            );
        }
        write!(self.out, "{frame},{t_ms:.4},{dropped_before}")?;
        for v in values {
            write!(self.out, ",{v:.4}")?;
        }
        match event {
            Some(e) => writeln!(self.out, ",{}", quote(e))?,
            None => writeln!(self.out, ",")?,
        }
        Ok(())
    }

    /// Flush, fsync and rename `.part` to the final name. Returns that path.
    pub fn finish(mut self) -> Result<PathBuf> {
        self.out.flush()?;
        self.out.get_ref().sync_all()?;
        fs::rename(&self.part, &self.dest).with_context(|| {
            format!("rename {} -> {}", self.part.display(), self.dest.display())
        })?;
        Ok(self.dest)
    }
}

#[allow(dead_code)] // read back by tests and host tools
/// p50 / p95 / max of one score column.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnSummary {
    pub name: String,
    pub p50: f32,
    pub p95: f32,
    pub max: f32,
}

#[allow(dead_code)] // read back by tests and host tools
#[derive(Debug, Clone, PartialEq)]
pub struct CsvSummary {
    pub rows: u64,
    /// Rows with a non-empty event label.
    pub events: u64,
    pub columns: Vec<ColumnSummary>,
}

#[allow(dead_code)] // read back by tests and host tools
const BINS: usize = 8192;

#[allow(dead_code)] // read back by tests and host tools
/// Split one data line into numeric fields (frame, t_ms, dropped, scores...);
/// the event label is the rest and may hold commas inside quotes.
fn numeric_fields(line: &str, n: usize) -> Option<(Vec<&str>, &str)> {
    let mut it = line.splitn(n + 1, ',');
    let nums: Vec<&str> = it.by_ref().take(n).collect();
    if nums.len() != n {
        return None;
    }
    Some((nums, it.next().unwrap_or("")))
}

#[allow(dead_code)] // read back by tests and host tools
/// Read the CSV back twice, streaming: pass 1 finds min/max per column, pass 2
/// fills a 8192-bin histogram. Percentiles are accurate to (max-min)/8192;
/// `max` is exact. Memory is O(columns), not O(rows).
pub fn summary(path: &Path) -> Result<CsvSummary> {
    let open = || -> Result<BufReader<File>> {
        Ok(BufReader::new(
            File::open(path).with_context(|| format!("open {}", path.display()))?,
        ))
    };
    let mut r = open()?;
    let mut header = String::new();
    r.read_line(&mut header)?;
    let names: Vec<String> = header.trim_end().split(',').map(String::from).collect();
    if names.len() < 4 || names[0] != "frame" || names.last().map(String::as_str) != Some("event") {
        bail!("{} is not a score CSV", path.display());
    }
    let ncol = names.len() - 4;
    let nfields = 3 + ncol;

    let mut min = vec![f32::INFINITY; ncol];
    let mut max = vec![f32::NEG_INFINITY; ncol];
    let mut rows = 0u64;
    let mut events = 0u64;
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            break;
        }
        let l = line.trim_end_matches(['\n', '\r']);
        if l.is_empty() {
            continue;
        }
        let (f, ev) =
            numeric_fields(l, nfields).with_context(|| format!("short row {}", rows + 1))?;
        for c in 0..ncol {
            let v: f32 = f[3 + c]
                .parse()
                .with_context(|| format!("row {} column {}", rows + 1, names[3 + c]))?;
            min[c] = min[c].min(v);
            max[c] = max[c].max(v);
        }
        rows += 1;
        if !ev.is_empty() {
            events += 1;
        }
    }

    let mut hist = vec![vec![0u64; BINS]; ncol];
    let bin = |c: usize, v: f32| -> usize {
        let span = max[c] - min[c];
        if span <= 0.0 {
            0
        } else {
            (((v - min[c]) / span * BINS as f32) as usize).min(BINS - 1)
        }
    };
    let mut r = open()?;
    r.read_line(&mut line)?; // header
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            break;
        }
        let l = line.trim_end_matches(['\n', '\r']);
        if l.is_empty() {
            continue;
        }
        let Some((f, _)) = numeric_fields(l, nfields) else {
            continue;
        };
        for c in 0..ncol {
            if let Ok(v) = f[3 + c].parse::<f32>() {
                hist[c][bin(c, v)] += 1;
            }
        }
    }

    let pct = |c: usize, p: f64| -> f32 {
        if rows == 0 {
            return 0.0;
        }
        let target = ((rows as f64 * p).ceil() as u64).max(1);
        let mut acc = 0u64;
        for (i, n) in hist[c].iter().enumerate() {
            acc += n;
            if acc >= target {
                let span = max[c] - min[c];
                // Upper edge of the bin, never above the exact max.
                return (min[c] + span * (i as f32 + 1.0) / BINS as f32).min(max[c]);
            }
        }
        max[c]
    };
    let columns = (0..ncol)
        .map(|c| ColumnSummary {
            name: names[3 + c].clone(),
            p50: pct(c, 0.5),
            p95: pct(c, 0.95),
            max: if rows == 0 { 0.0 } else { max[c] },
        })
        .collect();
    Ok(CsvSummary {
        rows,
        events,
        columns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Temp directory removed on drop, also when the test panics.
    struct TempDir(PathBuf);

    impl std::ops::Deref for TempDir {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn dir(name: &str) -> TempDir {
        let d = std::env::temp_dir().join(format!("score_csv_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        TempDir(d)
    }

    #[test]
    fn csv_path_replaces_extension() {
        assert_eq!(
            csv_path(Path::new("/a/x.mp4")),
            PathBuf::from("/a/x.scores.csv")
        );
    }

    #[test]
    fn header_and_rows() {
        let d = dir("rows");
        let p = d.join("x.scores.csv");
        let mut w = ScoreCsvWriter::create(&p, &["diff", "luma"]).unwrap();
        w.row(0, 0.0, 0, &[0.5, 100.0], None).unwrap();
        w.row(1, 16.6667, 2, &[12.34567, 99.0], Some("glitch"))
            .unwrap();
        w.finish().unwrap();
        let s = fs::read_to_string(&p).unwrap();
        assert_eq!(
            s,
            "frame,t_ms,dropped_before,diff,luma,event\n\
             0,0.0000,0,0.5000,100.0000,\n\
             1,16.6667,2,12.3457,99.0000,glitch\n"
        );
    }

    #[test]
    fn quoting() {
        let d = dir("quote");
        let p = d.join("q.scores.csv");
        let mut w = ScoreCsvWriter::create(&p, &["a"]).unwrap();
        w.row(0, 0.0, 0, &[1.0], Some("band, tear")).unwrap();
        w.row(1, 1.0, 0, &[2.0], Some("say \"hi\"")).unwrap();
        w.finish().unwrap();
        let s = fs::read_to_string(&p).unwrap();
        assert!(s.contains("1.0000,\"band, tear\"\n"));
        assert!(s.contains("\"say \"\"hi\"\"\"\n"));
        let sum = summary(&p).unwrap();
        assert_eq!((sum.rows, sum.events), (2, 2));
    }

    #[test]
    fn part_rename() {
        let d = dir("part");
        let p = d.join("r.scores.csv");
        let mut w = ScoreCsvWriter::create(&p, &["a"]).unwrap();
        w.row(0, 0.0, 0, &[1.0], None).unwrap();
        assert!(d.join("r.scores.csv.part").exists());
        assert!(!p.exists());
        w.finish().unwrap();
        assert!(p.exists());
        assert!(!d.join("r.scores.csv.part").exists());
    }

    #[test]
    fn wrong_value_count_and_bad_column() {
        let d = dir("bad");
        let p = d.join("b.csv");
        assert!(ScoreCsvWriter::create(&p, &["a,b"]).is_err());
        let mut w = ScoreCsvWriter::create(&p, &["a"]).unwrap();
        assert!(w.row(0, 0.0, 0, &[1.0, 2.0], None).is_err());
    }

    #[test]
    fn summary_10k_rows() {
        let d = dir("sum");
        let p = d.join("s.scores.csv");
        let mut w = ScoreCsvWriter::create(&p, &["diff", "flat"]).unwrap();
        for i in 0..10_000u32 {
            let ev = (i == 5000).then_some("one, glitch");
            w.row(i, i as f64 * 16.6667, 0, &[i as f32 / 100.0, 3.0], ev)
                .unwrap();
        }
        w.finish().unwrap();
        let s = summary(&p).unwrap();
        assert_eq!(s.rows, 10_000);
        assert_eq!(s.events, 1);
        let c = &s.columns[0];
        assert_eq!(c.name, "diff");
        assert_eq!(c.max, 99.99);
        assert!((c.p50 - 50.0).abs() < 0.05, "{}", c.p50);
        assert!((c.p95 - 95.0).abs() < 0.05, "{}", c.p95);
        let f = &s.columns[1];
        assert_eq!((f.p50, f.p95, f.max), (3.0, 3.0, 3.0));
    }

    #[test]
    fn writer_memory_stays_bounded() {
        let d = dir("mem");
        let p = d.join("m.scores.csv");
        let mut w = ScoreCsvWriter::create(&p, &["a", "b", "c"]).unwrap();
        let cap = w.out.capacity();
        for i in 0..100_000u32 {
            w.row(i, i as f64, 0, &[1.0, 2.0, 3.0], None).unwrap();
            assert!(w.out.buffer().len() <= cap);
        }
        assert!(w.out.buffer().len() <= cap);
        w.finish().unwrap();
        assert_eq!(summary(&p).unwrap().rows, 100_000);
    }

    fn write_raw(d: &Path, name: &str, body: &str) -> PathBuf {
        let p = d.join(name);
        fs::write(&p, body).unwrap();
        p
    }

    #[test]
    fn summary_rejects_headers_that_are_not_score_csv() {
        let d = dir("hdr");
        for (name, body) in [
            ("short", "frame,t_ms,event\n"),
            ("three", "frame,event,event\n"),
            ("first", "idx,t_ms,dropped_before,a,event\n0,0,0,1,\n"),
            ("last", "frame,t_ms,dropped_before,a,tail\n0,0,0,1,\n"),
            ("both", "idx,t_ms,dropped_before,a,tail\n0,0,0,1,\n"),
        ] {
            let p = write_raw(&d, name, body);
            assert!(summary(&p).is_err(), "{name}");
        }
        assert!(summary(&d.join("missing")).is_err());
    }

    #[test]
    fn summary_without_score_columns_counts_rows_and_events() {
        let d = dir("nocol");
        let p = write_raw(
            &d,
            "n.csv",
            "frame,t_ms,dropped_before,event\n0,0.0,0,\n1,1.0,0,seen\n\n2,2.0,0,\n",
        );
        let s = summary(&p).unwrap();
        assert_eq!((s.rows, s.events), (3, 1));
        assert!(s.columns.is_empty());
    }

    #[test]
    fn summary_reports_short_and_unparsable_rows() {
        let d = dir("badrow");
        let p = write_raw(&d, "s.csv", "frame,t_ms,dropped_before,a,event\n0,0,0\n");
        assert!(summary(&p).is_err());
        let p = write_raw(&d, "p.csv", "frame,t_ms,dropped_before,a,event\n0,0,0,x,\n");
        assert!(summary(&p).is_err());
    }

    #[test]
    fn summary_percentiles_use_the_right_columns_and_bin_edges() {
        let d = dir("exact");
        // frame 0..3, dropped_before 50 (must not be read as a score), two
        // score columns. `a` spans 0..8192 so a bin is exactly 1 wide;
        // `b` has a non-zero minimum.
        let p = d.join("e.scores.csv");
        let mut w = ScoreCsvWriter::create(&p, &["a", "b"]).unwrap();
        let a = [0.0f32, 100.0, 4000.0, 8192.0];
        let b = [7.0f32, 5.0, 3.0, 1.0];
        for i in 0..4 {
            w.row(i as u32, i as f64, 50, &[a[i], b[i]], None).unwrap();
        }
        w.finish().unwrap();
        let s = summary(&p).unwrap();
        assert_eq!(s.rows, 4);
        let (ca, cb) = (&s.columns[0], &s.columns[1]);
        assert_eq!((ca.name.as_str(), cb.name.as_str()), ("a", "b"));
        // p50 targets the 2nd value (100) -> upper edge of its bin = 101.
        assert_eq!((ca.p50, ca.p95, ca.max), (101.0, 8192.0, 8192.0));
        // b sorted 1,3,5,7: p50 -> 3 (bin width 6/8192), p95 -> 7.
        assert!((cb.p50 - 3.0).abs() < 1e-3, "{}", cb.p50);
        assert_eq!((cb.p95, cb.max), (7.0, 7.0));
    }

    #[test]
    fn summary_of_header_only_file_is_zeroed() {
        let d = dir("empty");
        let p = write_raw(&d, "h.csv", "frame,t_ms,dropped_before,a,event\n");
        let s = summary(&p).unwrap();
        assert_eq!((s.rows, s.events), (0, 0));
        let c = &s.columns[0];
        assert_eq!((c.p50, c.p95, c.max), (0.0, 0.0, 0.0));
    }
}
