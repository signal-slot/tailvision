// SPDX-License-Identifier: MIT
//! glitch_scan: run the on-device glitch finder ([`glitch`], the same code
//! the boards run while recording) on any video file, on a workstation, by
//! decoding it with ffmpeg.
//!
//! ```text
//! glitch_scan FILE.mp4 [--region x0,y0,x1,y1] [--max WxH] [--json]
//!             [--out DIR] [--events N] [--ffmpeg BIN] [--ffprobe BIN]
//! ```
//!
//! ffmpeg decodes the file (or a region of it, with the same meaning as
//! take_screenshot's `region`) to 8-bit gray frames, scaled down to at most
//! `--max`, streamed through a pipe one frame at a time: no part of the video
//! is ever held in memory, and the finder itself keeps only its five-frame
//! window. Each frame goes into the same [`glitch::Finder`] the recorder uses,
//! and the report goes to stdout: events with frame number, timestamp, kind
//! and scores, the baseline (`d1` median / p95 / max, in percent of the
//! screen's contrast), the period between the reported events, and, with
//! `--out DIR`, the before / glitch / after stills of every event as PNGs.
//!
//! ffmpeg and ffprobe are needed at run time only (the binary has no ffmpeg
//! dependency and cross-builds like any other bin). Timestamps come from the
//! stream's average frame rate as reported by ffprobe, so they assume a
//! constant frame rate; a variable-frame-rate file gets evenly spaced
//! timestamps (the measured fps in the report shows what was decoded).

// The included `glitch` module is complete on its own (with its own tests);
// from here only part of it is used, and in a `cfg(test)` build of this bin
// that would make the rest look dead.
#![allow(dead_code)]

#[path = "../glitch.rs"]
mod glitch;

use std::fmt::Write as _;
use std::fs;
use std::io::{BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use clap::Parser;

use glitch::{Config, Finder, GLITCH_THRESHOLD, MIN_EVENT_SCORE, Report};

#[derive(Parser)]
#[command(
    about = "Run the glitch finder on any video file (decoded with ffmpeg)",
    version
)]
struct Args {
    /// The video file to scan.
    file: PathBuf,

    /// A box around the screen in pixels of the video frame, x0,y0,x1,y1
    /// (the same meaning as take_screenshot's region); default: the whole
    /// frame.
    #[arg(long, value_parser = parse_region)]
    region: Option<[u32; 4]>,

    /// Largest analysis frame, WxH (default 320x240; bounds the finder's
    /// cost and memory).
    #[arg(long, default_value = "320x240", value_parser = parse_wh)]
    max: [u32; 2],

    /// Print the report as JSON instead of text.
    #[arg(long)]
    json: bool,

    /// Write the before / glitch / after stills of every event as PNGs here.
    #[arg(long)]
    out: Option<PathBuf>,

    /// Events kept in the report, worst first (default 5).
    #[arg(long, default_value_t = 5)]
    events: usize,

    /// The ffmpeg executable (default: ffmpeg from PATH).
    #[arg(long, default_value = "ffmpeg")]
    ffmpeg: PathBuf,

    /// The ffprobe executable (default: ffprobe from PATH).
    #[arg(long, default_value = "ffprobe")]
    ffprobe: PathBuf,
}

fn parse_region(s: &str) -> Result<[u32; 4], String> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 4 {
        return Err(format!("region wants x0,y0,x1,y1, got {s:?}"));
    }
    let mut r = [0u32; 4];
    for (slot, p) in r.iter_mut().zip(parts) {
        *slot = p.trim().parse().map_err(|e| format!("region {s:?}: {e}"))?;
    }
    if r[2] <= r[0] || r[3] <= r[1] {
        return Err(format!(
            "region {s:?}: x1 and y1 must be larger than x0 and y0"
        ));
    }
    Ok(r)
}

fn parse_wh(s: &str) -> Result<[u32; 2], String> {
    let mut it = s.splitn(2, 'x');
    let (Some(w), Some(h)) = (it.next(), it.next()) else {
        return Err(format!("size wants WxH, got {s:?}"));
    };
    let w = w.parse().map_err(|e| format!("size {s:?}: {e}"))?;
    let h = h.parse().map_err(|e| format!("size {s:?}: {e}"))?;
    if w == 0 || h == 0 {
        return Err(format!("size {s:?}: both parts must be at least 1"));
    }
    Ok([w, h])
}

/// What ffprobe says about the video stream.
struct Probe {
    width: u32,
    height: u32,
    /// Average frame rate, or 0.0 if the file does not say.
    fps: f64,
    nb_frames: Option<u64>,
}

/// "30", "30/1" or "30000/1001" as a rate; 0.0 when missing, "0/0" or not a number.
fn rate(s: Option<&str>) -> f64 {
    let Some(s) = s else { return 0.0 };
    let (num, den) = match s.split_once('/') {
        Some((a, b)) => (a, b),
        None => (s, "1"),
    };
    let (Ok(num), Ok(den)) = (num.trim().parse::<f64>(), den.trim().parse::<f64>()) else {
        return 0.0;
    };
    if den > 0.0 { num / den } else { 0.0 }
}

fn probe(ffprobe: &Path, file: &Path) -> Result<Probe> {
    let out = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate,r_frame_rate,nb_frames",
            "-of",
            "json",
        ])
        .arg(file)
        .output()
        .with_context(|| format!("running {} (is ffmpeg installed?)", ffprobe.display()))?;
    if !out.status.success() {
        bail!(
            "{} failed on {}:\n{}",
            ffprobe.display(),
            file.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let v: serde_json::Value =
        serde_json::from_slice(&out.stdout).context("parsing the ffprobe JSON")?;
    let st = &v["streams"][0];
    let u32f = |k: &str| st[k].as_u64().and_then(|x| u32::try_from(x).ok());
    let (Some(width), Some(height)) = (u32f("width"), u32f("height")) else {
        bail!("{} has no video stream", file.display());
    };
    let fps = rate(st["avg_frame_rate"].as_str()).max(rate(st["r_frame_rate"].as_str()));
    let nb_frames = st["nb_frames"].as_u64();
    Ok(Probe {
        width,
        height,
        fps,
        nb_frames,
    })
}

/// The crop rectangle (clamped to the video) and the analysis size.
struct Plan {
    crop: [u32; 4],
    sw: u32,
    sh: u32,
    scaled: bool,
}

fn div_round(a: u64, b: u64) -> u64 {
    (a + b / 2) / b
}

fn plan(p: &Probe, region: Option<[u32; 4]>, max: [u32; 2]) -> Result<Plan> {
    let crop = match region {
        None => [0, 0, p.width, p.height],
        Some([x0, y0, x1, y1]) => [
            x0.min(p.width),
            y0.min(p.height),
            x1.min(p.width),
            y1.min(p.height),
        ],
    };
    let (cw, ch) = (crop[2] - crop[0], crop[3] - crop[1]);
    if cw == 0 || ch == 0 {
        bail!(
            "region [{}, {}, {}, {}] is outside the {}x{} video frame",
            crop[0],
            crop[1],
            crop[2],
            crop[3],
            p.width,
            p.height
        );
    }
    // Scale down to fit `max`, keeping the aspect (within one pixel); never
    // scale up. An explicit scale=W:H always produces exactly W x H.
    let (sw, sh, scaled) = if cw <= max[0] && ch <= max[1] {
        (cw, ch, false)
    } else if cw as u64 * max[1] as u64 >= ch as u64 * max[0] as u64 {
        (
            max[0],
            div_round(ch as u64 * max[0] as u64, cw as u64).clamp(1, max[1] as u64) as u32,
            true,
        )
    } else {
        (
            div_round(cw as u64 * max[1] as u64, ch as u64).clamp(1, max[0] as u64) as u32,
            max[1],
            true,
        )
    };
    Ok(Plan {
        crop,
        sw,
        sh,
        scaled,
    })
}

struct Scanned {
    probe: Probe,
    plan: Plan,
    report: Report,
}

/// Decode `file` with ffmpeg, one gray frame at a time, into the glitch
/// finder. Memory stays at one frame plus the finder's window.
fn scan(
    file: &Path,
    ffmpeg: &Path,
    ffprobe: &Path,
    region: Option<[u32; 4]>,
    max: [u32; 2],
    max_events: usize,
) -> Result<Scanned> {
    let probe = probe(ffprobe, file)?;
    let plan = plan(&probe, region, max)?;
    let (cw, ch) = (plan.crop[2] - plan.crop[0], plan.crop[3] - plan.crop[1]);
    let mut vf = format!("crop={cw}:{ch}:{}:{}", plan.crop[0], plan.crop[1]);
    if plan.scaled {
        vf.push_str(&format!(",scale={}:{}", plan.sw, plan.sh));
    }
    let mut child = Command::new(ffmpeg)
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(file)
        .args(["-vf", &vf, "-f", "rawvideo", "-pix_fmt", "gray", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("running {} (is ffmpeg installed?)", ffmpeg.display()))?;
    // Drain stderr on its own thread so a chatty ffmpeg cannot fill the pipe
    // and deadlock against the frame stream on stdout.
    let stderr = child.stderr.take().expect("stderr piped");
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = BufReader::new(stderr).read_to_end(&mut buf);
        buf
    });
    let stdout = child.stdout.take().expect("stdout piped");
    let mut reader = BufReader::new(stdout);
    let frame_len = (plan.sw * plan.sh) as usize;
    let mut buf = vec![0u8; frame_len];
    let mut finder = Finder::new(Config { max_events });
    let mut seq = 0u32;
    loop {
        match reader.read_exact(&mut buf) {
            Ok(()) => {}
            // A truncated last frame ends the stream; everything before it is
            // already analysed.
            Err(e) if e.kind() == ErrorKind::UnexpectedEof && seq > 0 => break,
            Err(e) => {
                return Err(anyhow::Error::new(e).context("reading the decoded frames from ffmpeg"));
            }
        }
        let pts_us = if probe.fps > 0.0 {
            (seq as f64 * 1e6 / probe.fps).round() as u64
        } else {
            0
        };
        finder.push(seq, pts_us, plan.sw, plan.sh, &buf);
        seq += 1;
    }
    let status = child.wait().context("waiting for ffmpeg")?;
    let stderr_text = String::from_utf8_lossy(&err_thread.join().unwrap_or_default()).into_owned();
    if !status.success() {
        let tail = stderr_text.chars().rev().take(2000).collect::<String>();
        bail!(
            "ffmpeg exited with {status} on {}:\n{}",
            file.display(),
            tail.chars().rev().collect::<String>()
        );
    }
    let report = finder.finish();
    if report.frames == 0 {
        bail!(
            "ffmpeg decoded no frames from {} (is it a video?)",
            file.display()
        );
    }
    Ok(Scanned {
        probe,
        plan,
        report,
    })
}

/// PNG stills (before, glitch, after) of every event, keyed by frame number;
/// empty without `--out`.
fn write_stills(report: &Report, out: &Path) -> Result<Vec<(u32, [PathBuf; 3])>> {
    fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
    let mut paths = Vec::new();
    for e in &report.events {
        let mut three = std::array::from_fn(|_| PathBuf::new());
        for (i, name) in ["before", "glitch", "after"].iter().enumerate() {
            let img = &e.stills[i];
            let p = out.join(format!("{:06}_{name}.png", e.seq));
            image::save_buffer(
                &p,
                img.as_raw(),
                img.width(),
                img.height(),
                image::ColorType::L8,
            )
            .with_context(|| format!("writing {}", p.display()))?;
            three[i] = p;
        }
        paths.push((e.seq, three));
    }
    Ok(paths)
}

fn stills_of(stills: &[(u32, [PathBuf; 3])], seq: u32) -> Option<&[PathBuf; 3]> {
    stills.iter().find(|(s, _)| *s == seq).map(|(_, t)| t)
}

fn region_text(plan: &Plan, region: Option<[u32; 4]>) -> String {
    let crop = format!(
        "[{}, {}, {}, {}]",
        plan.crop[0], plan.crop[1], plan.crop[2], plan.crop[3]
    );
    match region {
        None => "none (whole frame)".to_string(),
        Some(r) if r == plan.crop => crop,
        Some(r) => format!(
            "[{}, {}, {}, {}] (clamped to the video), crop {crop}",
            r[0], r[1], r[2], r[3]
        ),
    }
}

fn text_report(
    sc: &Scanned,
    file: &Path,
    region: Option<[u32; 4]>,
    stills: &[(u32, [PathBuf; 3])],
) -> String {
    let r = &sc.report;
    let p = &sc.plan;
    let mut chrono: Vec<&glitch::Event> = r.events.iter().collect();
    chrono.sort_by_key(|e| e.seq);
    let mut s = String::new();
    let _ = writeln!(s, "glitch_scan: {}", file.display());
    let mut v = format!(
        "video: {}x{} @ {:.3} fps (average), {} frames decoded",
        sc.probe.width, sc.probe.height, sc.probe.fps, r.frames
    );
    if let Some(n) = sc.probe.nb_frames {
        let _ = write!(v, " (ffprobe declared {n})");
    }
    if sc.probe.fps <= 0.0 {
        let _ = write!(v, " [no frame rate in the file: timestamps are all zero]");
    }
    let _ = writeln!(s, "{v}");
    let _ = writeln!(
        s,
        "region: {} -> analysis {}x{}{}",
        region_text(p, region),
        p.sw,
        p.sh,
        if p.scaled { " (scaled down)" } else { "" }
    );
    let _ = writeln!(
        s,
        "frames {} (dropped {}), {:.2} fps measured",
        r.frames, r.dropped, r.measured_fps
    );
    let _ = writeln!(
        s,
        "baseline frame-to-frame difference (% of screen contrast): median {:.2}, p95 {:.2}, max {:.2}",
        r.baseline.median, r.baseline.p95, r.baseline.max
    );
    if let Some(b) = &r.banding {
        let _ = writeln!(
            s,
            "banding: period {:.1} rows, drift {:+.1} rows/frame, strength {:.0}% (rolling shutter vs LCD refresh/PWM; not a glitch, excluded from the scores)",
            b.period_rows,
            b.drift_rows_per_frame,
            b.strength * 100.0
        );
    }
    if r.events.is_empty() {
        let _ = writeln!(
            s,
            "events: none (no frame stood out from its neighbours by {MIN_EVENT_SCORE} or more)"
        );
    } else {
        let _ = writeln!(
            s,
            "events ({} kept, worst first; listed chronologically; score >= {GLITCH_THRESHOLD} = glitch, below = weak, likely animation or noise):",
            r.events.len()
        );
        for (i, e) in chrono.iter().enumerate() {
            let _ = writeln!(
                s,
                "  {}. frame {}  t={:.3} s  pts={} us  {}  score {:.1}{}  d_prev {:.1}  d_next {:.1}  d_skip {:.1}  brightness {:+.1}  rows {:.0}%",
                i + 1,
                e.seq,
                e.t_s,
                e.pts_us,
                e.kind.as_str(),
                e.score,
                if e.score >= GLITCH_THRESHOLD {
                    ""
                } else {
                    " (weak)"
                },
                e.d_prev,
                e.d_next,
                e.d_skip,
                e.brightness_delta,
                e.rows_affected * 100.0
            );
            if let Some(t) = stills_of(stills, e.seq) {
                let _ = writeln!(s, "     stills: {}", t[0].display());
                let _ = writeln!(s, "             {}", t[1].display());
                let _ = writeln!(s, "             {}", t[2].display());
            }
        }
    }
    if chrono.len() >= 2 {
        let gaps: Vec<f32> = chrono.windows(2).map(|w| w[1].t_s - w[0].t_s).collect();
        let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
        let _ = write!(s, "periods between events:");
        for g in &gaps {
            let _ = write!(s, " {g:.3} s");
        }
        let _ = writeln!(s, " (mean {mean:.3} s)");
    } else {
        let _ = writeln!(s, "periods between events: n/a (fewer than two events)");
    }
    let _ = writeln!(
        s,
        "hint: a glitch differs from both neighbours (d_prev, d_next high) while they agree (d_skip low); animation changes steadily (d_prev ~ d_next ~ d_skip, near the baseline). Flicker scores are brightness steps in % of the mean brightness. Banding drifts steadily every frame and is factored out; a real glitch shows in one or two frames only."
    );
    s
}

fn json_report(sc: &Scanned, file: &Path, stills: &[(u32, [PathBuf; 3])]) -> serde_json::Value {
    let r = &sc.report;
    let mut chrono: Vec<&glitch::Event> = r.events.iter().collect();
    chrono.sort_by_key(|e| e.seq);
    let gaps: Vec<f32> = chrono.windows(2).map(|w| w[1].t_s - w[0].t_s).collect();
    let events: Vec<serde_json::Value> = chrono
        .iter()
        .map(|e| {
            let still_paths = stills_of(stills, e.seq).map(|t| {
                serde_json::json!({
                    "before": t[0],
                    "glitch": t[1],
                    "after": t[2],
                })
            });
            serde_json::json!({
                "seq": e.seq,
                "pts_us": e.pts_us,
                "t_s": e.t_s,
                "kind": e.kind.as_str(),
                "score": e.score,
                "glitch": e.score >= GLITCH_THRESHOLD,
                "d_prev": e.d_prev,
                "d_next": e.d_next,
                "d_skip": e.d_skip,
                "brightness_delta": e.brightness_delta,
                "rows_affected": e.rows_affected,
                "stills": still_paths,
            })
        })
        .collect();
    serde_json::json!({
        "file": file,
        "video": {
            "width": sc.probe.width,
            "height": sc.probe.height,
            "fps": sc.probe.fps,
            "frames_declared": sc.probe.nb_frames,
            "frames_decoded": r.frames,
        },
        "region": sc.plan.crop,
        "analysis": {
            "width": sc.plan.sw,
            "height": sc.plan.sh,
            "scaled": sc.plan.scaled,
        },
        "frames": r.frames,
        "dropped": r.dropped,
        "measured_fps": r.measured_fps,
        "baseline": {
            "median": r.baseline.median,
            "p95": r.baseline.p95,
            "max": r.baseline.max,
        },
        "banding": r.banding.as_ref().map(|b| serde_json::json!({
            "period_rows": b.period_rows,
            "drift_rows_per_frame": b.drift_rows_per_frame,
            "strength": b.strength,
        })),
        "events": events,
        "periods_s": gaps,
    })
}

fn run() -> Result<()> {
    let args = Args::parse();
    let sc = scan(
        &args.file,
        &args.ffmpeg,
        &args.ffprobe,
        args.region,
        args.max,
        args.events,
    )?;
    let stills = match &args.out {
        Some(dir) => write_stills(&sc.report, dir)?,
        None => Vec::new(),
    };
    if args.json {
        let v = json_report(&sc, &args.file, &stills);
        println!(
            "{}",
            serde_json::to_string_pretty(&v).context("serialising the JSON report")?
        );
    } else {
        print!("{}", text_report(&sc, &args.file, args.region, &stills));
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("glitch_scan: {e:#}");
        std::process::exit(1);
    }
}
