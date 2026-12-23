// SPDX-License-Identifier: MIT
//! Cases for the per-frame score CSV (src/score_csv.rs): 60 s recordings at
//! 56 and 120 fps with dropped frames, parse-back, streaming, I/O errors.

#[path = "../src/score_csv.rs"]
mod score_csv;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use score_csv::{ScoreCsvWriter, csv_path, summary};

const COLS: [&str; 3] = ["diff", "luma", "band"];

/// A unique temp directory, removed on drop so an early panic leaves nothing.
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
    let base = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = base.join(format!("score_csv_cases_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let d = TempDir(d);
    fs::create_dir_all(&*d).unwrap();
    d
}

/// One generated row, exactly what is handed to the writer.
#[derive(Clone, Debug)]
struct Row {
    frame: u32,
    t_ms: f64,
    dropped: u32,
    values: [f32; 3],
    event: Option<String>,
}

/// 60 s at `fps`; every 500th frame number is skipped (a gap of 1) and frame
/// 1000 skips 3. Timestamps follow the frame number, so gaps show in time too.
fn gen_rows(fps: u32) -> Vec<Row> {
    let total = 60 * fps;
    let mut rows = Vec::new();
    let mut n = 0u32;
    let mut dropped = 0u32;
    for slot in 0..total {
        if slot == 1000 {
            n += 3;
            dropped = 3;
        } else if slot > 0 && slot % 500 == 0 {
            n += 1;
            dropped = 1;
        }
        let t_ms = n as f64 * 1000.0 / fps as f64;
        let v = [
            (slot % 97) as f32 * 0.37,
            100.0 + (slot % 13) as f32 * 0.25,
            0.0001 * (slot % 1000) as f32,
        ];
        let event = (slot % 1500 == 777).then(|| format!("glitch, slot {slot}"));
        rows.push(Row {
            frame: n,
            t_ms,
            dropped,
            values: v,
            event,
        });
        n += 1;
        dropped = 0;
    }
    rows
}

fn write_all(p: &std::path::Path, rows: &[Row]) {
    let mut w = ScoreCsvWriter::create(p, &COLS).unwrap();
    for r in rows {
        w.row(r.frame, r.t_ms, r.dropped, &r.values, r.event.as_deref())
            .unwrap();
    }
    assert_eq!(w.finish().unwrap(), p);
}

/// Minimal CSV line split honouring the writer's quoting of the last field.
fn parse_line(l: &str) -> (Vec<String>, String) {
    let mut it = l.splitn(7, ',');
    let f: Vec<String> = it.by_ref().take(6).map(String::from).collect();
    let rest = it.next().unwrap_or("").to_string();
    let ev = match rest.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        Some(q) => q.replace("\"\"", "\""),
        None => rest,
    };
    (f, ev)
}

fn check_roundtrip(fps: u32) {
    let d = dir(&format!("rt{fps}"));
    let p = csv_path(&d.join("rec.mp4"));
    assert!(p.to_string_lossy().ends_with("rec.scores.csv"));
    let rows = gen_rows(fps);
    assert_eq!(rows.len() as u32, 60 * fps);
    write_all(&p, &rows);
    assert!(!d.join("rec.scores.csv.part").exists());

    let text = fs::read_to_string(&p).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next().unwrap(),
        "frame,t_ms,dropped_before,diff,luma,band,event"
    );
    let mut back = Vec::new();
    for l in lines {
        back.push(parse_line(l));
    }
    assert_eq!(back.len(), rows.len());

    let mut last_t = f64::NEG_INFINITY;
    let mut last_frame: Option<u32> = None;
    let mut drops_seen = 0u32;
    for (r, (f, ev)) in rows.iter().zip(&back) {
        assert_eq!(f[0].parse::<u32>().unwrap(), r.frame);
        let t: f64 = f[1].parse().unwrap();
        assert!((t - r.t_ms).abs() < 5e-5, "{t} vs {}", r.t_ms);
        assert_eq!(f[2].parse::<u32>().unwrap(), r.dropped);
        for (i, v) in r.values.iter().enumerate() {
            let b: f32 = f[3 + i].parse().unwrap();
            assert!((b - v).abs() < 5e-5, "col {i}: {b} vs {v}");
        }
        assert_eq!(ev, r.event.as_deref().unwrap_or(""));
        // Monotonic time and frame numbers.
        assert!(t > last_t, "time must increase: {t} after {last_t}");
        last_t = t;
        // Dropped frames are visible: the gap in frame numbers equals the
        // dropped_before column.
        if let Some(lf) = last_frame {
            let gap = r.frame - lf - 1;
            assert_eq!(gap, r.dropped, "frame {} gap vs dropped_before", r.frame);
        }
        drops_seen += r.dropped;
        last_frame = Some(r.frame);
    }
    assert!(drops_seen >= 3 + 60 * fps / 500 - 1);

    let s = summary(&p).unwrap();
    assert_eq!(s.rows, rows.len() as u64);
    assert_eq!(
        s.events,
        rows.iter().filter(|r| r.event.is_some()).count() as u64
    );
    assert_eq!(s.columns.len(), 3);
    for (i, c) in s.columns.iter().enumerate() {
        assert_eq!(c.name, COLS[i]);
        let max = rows.iter().map(|r| r.values[i]).fold(f32::MIN, f32::max);
        assert!((c.max - max).abs() < 5e-5);
        assert!(c.p50 <= c.p95 && c.p95 <= c.max);
    }
}

#[test]
fn sixty_seconds_at_56_fps_round_trips() {
    check_roundtrip(56);
}

#[test]
fn sixty_seconds_at_120_fps_round_trips() {
    check_roundtrip(120);
}

#[test]
fn writes_are_streamed_not_held() {
    let d = dir("stream");
    let p = d.join("s.scores.csv");
    let part = d.join("s.scores.csv.part");
    let mut w = ScoreCsvWriter::create(&p, &COLS).unwrap();
    let rows = gen_rows(120);
    let mut total = 0usize;
    for (i, r) in rows.iter().enumerate() {
        w.row(r.frame, r.t_ms, r.dropped, &r.values, r.event.as_deref())
            .unwrap();
        total += 1;
        if i % 1000 == 999 {
            // Before finish() the data is already on disk, and the file lags
            // the rows written by no more than the 16 KiB buffer.
            let on_disk = fs::metadata(&part).unwrap().len();
            let line = 40u64; // a row is at least ~35 bytes
            assert!(
                on_disk + 16 * 1024 + 256 >= total as u64 * line.min(35),
                "after {total} rows only {on_disk} bytes on disk"
            );
        }
    }
    let before = fs::metadata(&part).unwrap().len();
    assert!(before > 200_000, "only {before} bytes before finish");
    assert!(!p.exists(), "final name must not exist before finish");
    w.finish().unwrap();
    let after = fs::metadata(&p).unwrap().len();
    assert!(after >= before && after - before <= 16 * 1024);
}

#[test]
#[ignore = "BUG: src/score_csv.rs writes NaN/inf as the text `NaN`/`inf` (format {:.4}); \
            nothing documents or sanitises it"]
fn non_finite_scores_are_not_written() {
    let d = dir("nan");
    let p = d.join("n.scores.csv");
    let mut w = ScoreCsvWriter::create(&p, &["a"]).unwrap();
    w.row(0, 0.0, 0, &[f32::NAN], None).unwrap();
    w.row(1, 16.0, 0, &[f32::INFINITY], None).unwrap();
    w.finish().unwrap();
    let t = fs::read_to_string(&p).unwrap().to_lowercase();
    assert!(!t.contains("nan") && !t.contains("inf"), "{t}");
}

#[test]
#[ignore = "BUG: src/score_csv.rs writes NaN/inf as the text `NaN`/`inf` (format {:.4}); \
            module docs say nothing, and summary() parses them so max becomes NaN/inf"]
fn non_finite_scores_do_not_poison_summary() {
    let d = dir("nan2");
    let p = d.join("n.scores.csv");
    let mut w = ScoreCsvWriter::create(&p, &["a"]).unwrap();
    w.row(0, 0.0, 0, &[1.0], None).unwrap();
    w.row(1, 16.0, 0, &[f32::NAN], None).unwrap();
    w.row(2, 32.0, 0, &[f32::INFINITY], None).unwrap();
    w.finish().unwrap();
    let s = summary(&p).unwrap();
    assert!(s.columns[0].max.is_finite() && s.columns[0].p95.is_finite());
}

#[test]
fn current_non_finite_text_is_nan_and_inf() {
    // Pins today's behaviour so a change is noticed.
    let d = dir("nan3");
    let p = d.join("n.scores.csv");
    let mut w = ScoreCsvWriter::create(&p, &["a"]).unwrap();
    w.row(0, 0.0, 0, &[f32::NAN], None).unwrap();
    w.row(1, 1.0, 0, &[f32::NEG_INFINITY], None).unwrap();
    w.finish().unwrap();
    let t = fs::read_to_string(&p).unwrap();
    assert!(t.contains(",NaN,\n") && t.contains(",-inf,\n"), "{t}");
}

#[test]
fn create_error_is_reported() {
    let d = dir("ioerr");
    let Err(e) = ScoreCsvWriter::create(&d.join("missing/x.scores.csv"), &COLS) else {
        panic!("create in a missing directory must fail");
    };
    assert!(format!("{e:#}").contains("create"), "{e:#}");
}

#[test]
fn write_error_is_reported_by_row_or_finish() {
    // `<name>.part` is a symlink to /dev/full: every write gets ENOSPC.
    if !std::path::Path::new("/dev/full").exists() {
        return;
    }
    let d = dir("full");
    let p = d.join("f.scores.csv");
    symlink("/dev/full", d.join("f.scores.csv.part")).unwrap();
    // Creating may already fail on some systems; either way an error shows.
    let Ok(mut w) = ScoreCsvWriter::create(&p, &COLS) else {
        return;
    };
    let mut failed = false;
    for i in 0..2000u32 {
        if w.row(i, i as f64, 0, &[1.0, 2.0, 3.0], None).is_err() {
            failed = true;
            break;
        }
    }
    if !failed {
        failed = w.finish().is_err();
    }
    assert!(failed, "a full disk must surface as an error");
    assert!(!p.exists());
}

#[test]
fn rename_error_is_reported() {
    let d = dir("rename");
    let p = d.join("r.scores.csv");
    fs::create_dir_all(p.join("occupied")).unwrap(); // dest is a non-empty dir
    let mut w = ScoreCsvWriter::create(&p, &COLS).unwrap();
    w.row(0, 0.0, 0, &[1.0, 2.0, 3.0], None).unwrap();
    let e = w.finish().expect_err("rename onto a directory must fail");
    assert!(format!("{e:#}").contains("rename"), "{e:#}");
}

#[test]
fn bad_input_is_rejected() {
    let d = dir("bad");
    let p = d.join("b.csv");
    for c in ["", "a,b", "a\"b", "a\nb"] {
        assert!(ScoreCsvWriter::create(&p, &[c]).is_err(), "{c:?}");
    }
    let mut w = ScoreCsvWriter::create(&p, &COLS).unwrap();
    assert!(w.row(0, 0.0, 0, &[1.0], None).is_err());
    let not_csv = d.join("x.txt");
    fs::write(&not_csv, "hello\n").unwrap();
    assert!(summary(&not_csv).is_err());
    assert!(summary(&d.join("nope.csv")).is_err());
}
