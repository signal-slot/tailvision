// SPDX-License-Identifier: MIT
//! Host tool: run the glitch finder on any video file.
//!
//! ```text
//! glitch_scan FILE.mp4 [--region x0,y0,x1,y1] [--max 320x240] [--json]
//!             [--out DIR] [--ffmpeg PATH]
//! ```
//!
//! Needs `ffmpeg` at run time only. Two passes, both with the same
//! crop/scale filters: the first (`-f null`, `showinfo`) learns the analysis
//! size and every frame's presentation time; the second streams gray raw
//! frames through a pipe into [`glitch::Finder`], one frame in memory at a
//! time. Frames are never dropped or duplicated (`-fps_mode passthrough`).
//! `--region` is in source pixels, x1/y1 exclusive.

#[cfg_attr(test, allow(dead_code))]
#[path = "../glitch.rs"]
mod glitch;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde_json::json;

const USAGE: &str = "usage: glitch_scan FILE [--region x0,y0,x1,y1] [--max WxH] [--json] [--out DIR] [--ffmpeg PATH]";

#[derive(Debug)]
struct Args {
    file: PathBuf,
    region: Option<(u32, u32, u32, u32)>,
    max: (u32, u32),
    json: bool,
    out: Option<PathBuf>,
    ffmpeg: String,
}

fn parse_nums<const N: usize>(s: &str, sep: char) -> Option<[u32; N]> {
    let v: Vec<u32> = s
        .split(sep)
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    v.try_into().ok()
}

fn parse_args<I: Iterator<Item = String>>(mut it: I) -> Result<Args> {
    let mut a = Args {
        file: PathBuf::new(),
        region: None,
        max: (320, 240),
        json: false,
        out: None,
        ffmpeg: "ffmpeg".into(),
    };
    let mut file = None;
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().with_context(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--json" => a.json = true,
            "--region" => {
                let [x0, y0, x1, y1] = parse_nums::<4>(&val("--region")?, ',')
                    .context("--region wants x0,y0,x1,y1")?;
                if x1 <= x0 || y1 <= y0 {
                    bail!("--region must have x1 > x0 and y1 > y0");
                }
                a.region = Some((x0, y0, x1, y1));
            }
            "--max" => {
                let v = val("--max")?.to_lowercase();
                let [w, h] = parse_nums::<2>(&v, 'x').context("--max wants WxH")?;
                if w == 0 || h == 0 {
                    bail!("--max must be positive");
                }
                a.max = (w, h);
            }
            "--out" => a.out = Some(val("--out")?.into()),
            "--ffmpeg" => a.ffmpeg = val("--ffmpeg")?,
            "-h" | "--help" => bail!("{USAGE}"),
            s if s.starts_with("--") => bail!("unknown option {s}\n{USAGE}"),
            _ => {
                if file.replace(PathBuf::from(arg)).is_some() {
                    bail!("only one input file\n{USAGE}");
                }
            }
        }
    }
    a.file = file.with_context(|| USAGE.to_string())?;
    Ok(a)
}

fn filter(a: &Args, tail: &str) -> String {
    let mut f = String::new();
    if let Some((x0, y0, x1, y1)) = a.region {
        f += &format!("crop={}:{}:{x0}:{y0},", x1 - x0, y1 - y0);
    }
    f += &format!(
        "scale=w=min(iw\\,{}):h=min(ih\\,{}):force_original_aspect_ratio=decrease{tail}",
        a.max.0, a.max.1
    );
    f
}

fn ffmpeg(a: &Args) -> Command {
    let mut c = Command::new(&a.ffmpeg);
    c.args(["-hide_banner", "-nostdin", "-v", "info", "-i"])
        .arg(&a.file)
        .args(["-map", "0:v:0", "-an", "-sn", "-fps_mode", "passthrough"]);
    c
}

/// Pass 1: analysis size and per-frame times (seconds since the first).
fn probe(a: &Args) -> Result<((u32, u32), Vec<f64>)> {
    let out = ffmpeg(a)
        .args(["-vf", &filter(a, ",showinfo"), "-f", "null", "-"])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("cannot run {}", a.ffmpeg))?;
    let text = String::from_utf8_lossy(&out.stderr);
    let mut size = None;
    let mut pts = Vec::new();
    for line in text.lines().filter(|l| l.contains("Parsed_showinfo")) {
        let Some(p) = field(line, "pts_time:") else {
            continue;
        };
        pts.push(p.parse::<f64>().ok().filter(|v| v.is_finite()));
        if size.is_none()
            && let Some(s) = field(line, " s:")
            && let Some([w, h]) = parse_nums::<2>(s, 'x')
        {
            size = Some((w, h));
        }
    }
    if !out.status.success() || size.is_none() {
        let tail: Vec<&str> = text.lines().rev().take(4).collect();
        bail!(
            "ffmpeg could not decode {}: {}",
            a.file.display(),
            tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
        );
    }
    // Frames without a time continue at the previous interval.
    let mut t = Vec::with_capacity(pts.len());
    let (mut last, mut step) = (None::<f64>, 0.0);
    for p in pts {
        let v = match (p, last) {
            (Some(v), _) => v,
            (None, Some(l)) => l + step,
            (None, None) => 0.0,
        };
        if let Some(l) = last
            && v > l
        {
            step = v - l;
        }
        t.push(v);
        last = Some(v);
    }
    let t0 = t.first().copied().unwrap_or(0.0);
    t.iter_mut().for_each(|v| *v -= t0);
    Ok((size.unwrap(), t))
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = &line[line.find(key)? + key.len()..];
    rest.split_whitespace().next()
}

/// Pass 2: stream the frames into the finder. Returns the report and the
/// number of frames read.
fn scan(a: &Args, size: (u32, u32), times: &[f64]) -> Result<glitch::Report> {
    let (w, h) = size;
    let mut child = ffmpeg(a)
        .args([
            "-vf",
            &filter(a, ""),
            "-pix_fmt",
            "gray",
            "-f",
            "rawvideo",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("cannot run {}", a.ffmpeg))?;
    let mut stdout = child.stdout.take().context("no ffmpeg stdout")?;
    let mut finder = glitch::Finder::new(glitch::Config::default());
    let mut buf = vec![0u8; w as usize * h as usize];
    let mut n = 0usize;
    let mut read = || -> Result<()> {
        // Stop at the frame count of pass 1, so a frame count disagreement
        // can never make us read without bound.
        while n < times.len() {
            match stdout.read_exact(&mut buf) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(e.into()),
            }
            let pts_us = (times[n].max(0.0) * 1e6).round() as u64;
            finder.push(n as u32, pts_us, w, h, &buf);
            n += 1;
        }
        Ok(())
    };
    let res = read();
    drop(stdout);
    if res.is_err() || n < times.len() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    res?;
    if n < times.len() {
        bail!(
            "ffmpeg delivered {n} of {} frames (exit {status})",
            times.len()
        );
    }
    Ok(finder.finish())
}

/// Gaps between the times of the given events (sorted), seconds.
fn intervals(events: &[&glitch::Event]) -> Vec<f32> {
    let mut t: Vec<f32> = events.iter().map(|e| e.t_s).collect();
    t.sort_by(f32::total_cmp);
    t.windows(2).map(|w| w[1] - w[0]).collect()
}

fn median(v: &[f32]) -> Option<f32> {
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    s.get(s.len() / 2).copied()
}

fn save_stills(dir: &Path, rank: usize, e: &glitch::Event) -> Result<Vec<String>> {
    std::fs::create_dir_all(dir)?;
    let mut names = Vec::new();
    for (img, tag) in e.stills.iter().zip(["before", "glitch", "after"]) {
        let name = format!("event{}_frame{}_{tag}.png", rank + 1, e.seq);
        img.save(dir.join(&name))
            .with_context(|| format!("writing {name}"))?;
        names.push(name);
    }
    Ok(names)
}

fn run(a: &Args) -> Result<String> {
    let (size, times) = probe(a)?;
    if times.is_empty() {
        bail!("no video frames in {}", a.file.display());
    }
    let report = scan(a, size, &times)?;
    // The period is that of the glitches; weak candidates only if too few.
    let mut by_time: Vec<&glitch::Event> = report
        .events
        .iter()
        .filter(|e| e.score >= glitch::GLITCH_THRESHOLD)
        .collect();
    if by_time.len() < 2 {
        by_time = report.events.iter().collect();
    }
    let gaps = intervals(&by_time);
    let mut stills = Vec::new();
    for (i, e) in report.events.iter().enumerate() {
        stills.push(match &a.out {
            Some(d) => save_stills(d, i, e)?,
            None => Vec::new(),
        });
    }
    if a.json {
        let ev: Vec<_> = report
            .events
            .iter()
            .zip(&stills)
            .map(|(e, s)| {
                json!({
                    "frame": e.seq, "t_s": e.t_s, "kind": e.kind.as_str(),
                    "score": e.score, "d_prev": e.d_prev, "d_next": e.d_next,
                    "d_skip": e.d_skip, "brightness_delta": e.brightness_delta,
                    "rows_affected": e.rows_affected,
                    "glitch": e.score >= glitch::GLITCH_THRESHOLD, "stills": s,
                })
            })
            .collect();
        let v = json!({
            "file": a.file, "frames": report.frames, "dropped": report.dropped,
            "analysis_size": [size.0, size.1], "measured_fps": report.measured_fps,
            "baseline": {"median": report.baseline.median, "p95": report.baseline.p95,
                         "max": report.baseline.max},
            "threshold": glitch::GLITCH_THRESHOLD,
            "events": ev, "event_intervals_s": gaps,
            "median_interval_s": median(&gaps),
            "banding": report.banding.map(|b| json!({
                "period_rows": b.period_rows, "drift_rows_per_frame": b.drift_rows_per_frame,
                "strength": b.strength})),
        });
        return Ok(serde_json::to_string_pretty(&v)?);
    }
    let mut s = format!(
        "{}: {} frames at {:.1} fps, analysed at {}x{}, {} dropped\n",
        a.file.display(),
        report.frames,
        report.measured_fps,
        size.0,
        size.1,
        report.dropped
    );
    s += &format!(
        "baseline d1 (percent of contrast): median {:.2}, p95 {:.2}, max {:.2}; glitch threshold {}\n",
        report.baseline.median,
        report.baseline.p95,
        report.baseline.max,
        glitch::GLITCH_THRESHOLD
    );
    if report.events.is_empty() {
        s += "no events\n";
    }
    for (e, st) in report.events.iter().zip(&stills) {
        s += &format!(
            "frame {:>5}  t={:8.3}s  {:<9} score {:6.1}{}  prev {:.1} next {:.1} skip {:.1}  dBright {:+.1}  rows {:.0}%{}\n",
            e.seq,
            e.t_s,
            e.kind.as_str(),
            e.score,
            if e.score >= glitch::GLITCH_THRESHOLD {
                " GLITCH"
            } else {
                ""
            },
            e.d_prev,
            e.d_next,
            e.d_skip,
            e.brightness_delta,
            e.rows_affected * 100.0,
            if st.is_empty() {
                String::new()
            } else {
                format!("  {}", st.join(" "))
            },
        );
    }
    if let Some(m) = median(&gaps) {
        s += &format!(
            "period between events: median {m:.3} s (gaps: {})\n",
            gaps.iter()
                .map(|g| format!("{g:.3}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if let Some(b) = report.banding {
        s += &format!(
            "banding: period {:.1} rows, drift {:+.2} rows/frame, strength {:.2} (not an event)\n",
            b.period_rows, b.drift_rows_per_frame, b.strength
        );
    }
    Ok(s)
}

fn main() {
    match parse_args(std::env::args().skip(1)).and_then(|a| run(&a)) {
        Ok(s) => println!("{}", s.trim_end()),
        Err(e) => {
            eprintln!("glitch_scan: {e:#}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn have_ffmpeg() -> bool {
        Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Removes the directory on drop, so a panic before the end of the test
    /// does not leave it behind.
    struct TempDir(std::path::PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn glitch_scan_finds_black_frame() {
        if !have_ffmpeg() {
            eprintln!("skipped: no ffmpeg");
            return;
        }
        let guard =
            TempDir(std::env::temp_dir().join(format!("glitch_scan_test_{}", std::process::id())));
        let dir = guard.0.clone();
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        let st = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x120:rate=30:duration=2",
            ])
            .args([
                "-vf",
                "drawbox=x=0:y=0:w=iw:h=ih:color=black:t=fill:enable='eq(n,30)'",
            ])
            .args(["-c:v", "libx264", "-crf", "10", "-g", "30", "-y"])
            .arg(&clip)
            .status()
            .unwrap();
        if !st.success() {
            eprintln!("skipped: ffmpeg cannot encode H.264");
            return;
        }
        let out = dir.join("stills");
        let a = parse_args(
            [
                clip.to_str().unwrap(),
                "--json",
                "--out",
                out.to_str().unwrap(),
            ]
            .map(String::from)
            .into_iter(),
        )
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&run(&a).unwrap()).unwrap();
        assert_eq!(v["frames"], 60);
        let ev = &v["events"][0];
        assert_eq!(ev["frame"], 30, "{v}");
        assert!((ev["t_s"].as_f64().unwrap() - 1.0).abs() < 0.01);
        assert_eq!(ev["glitch"], true, "{v}");
        assert!(out.join("event1_frame30_glitch.png").exists());
    }

    #[test]
    fn glitch_scan_args() {
        let p = |v: &[&str]| parse_args(v.iter().map(|s| s.to_string()));
        assert!(p(&[]).is_err());
        assert!(p(&["a.mp4", "--region", "1,2,3"]).is_err());
        assert!(p(&["a.mp4", "--region", "5,0,5,9"]).is_err());
        let a = p(&["a.mp4", "--region", "1,2,30,40", "--max", "64x48"]).unwrap();
        assert_eq!(a.region, Some((1, 2, 30, 40)));
        assert_eq!(a.max, (64, 48));
    }
}
