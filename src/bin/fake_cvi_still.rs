// SPDX-License-Identifier: MIT
//! Host stand-in for `cvi-still`'s video mode (lichee/cvi-still/cvi-still.c).
//!
//! Takes the same video arguments and writes the same TVR1 stream (info
//! record, per frame an analysis record then an H.264 record, end record) to
//! stdout or `--output FILE`, so the recording engine can be tested without
//! a LicheeRV. Real time by default (one frame per period); `--fake-fast`
//! skips the sleeping.
//!
//! ```text
//! fake_cvi_still --codec h264 --output - --timeout MS [--framerate F]
//!     [--mode wide|fast] [--width W --height H] [--analysis X,Y,W,H]
//!     [--analysis-max W,H] [--intra N] [--bitrate BPS] [--full-exposure]
//!     [--fake-glitch black@2.0,flash@5.5,tear@8.1] [--fake-drop N@T,...]
//!     [--fake-fast]
//! ```
//!
//! Other cvi-still options are accepted and ignored. The analysis picture is
//! a bright bar moving over a grey background. Events last one frame: `black`
//! (all 0), `flash` (all 255), `tear` (lower half shifted a quarter width).
//! `--fake-drop N@T` leaves out N frames from second T (a gap in the frame
//! numbers). The H.264 payloads are the 30 frames (64x48, IDR every 15) of
//! tests/fixtures/mp4/clip_64x48_30f_gop15.h264, repeated: decodable, but
//! not the size the info record names. Frame numbers start at 33, times at
//! 1 s. SIGTERM/SIGINT end the stream with the end record and status 0.
//! Exit 2: bad arguments, 1: output error.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const CLIP: &[u8] = include_bytes!("../../tests/fixtures/mp4/clip_64x48_30f_gop15.h264");
const FIRST_FRAME: u32 = 33;
const FIRST_PTS_US: u64 = 1_000_000;

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Glitch {
    Black,
    Flash,
    Tear,
}

#[derive(Debug)]
struct Opts {
    output: String,
    timeout_ms: u64,
    fps: f64,
    mode: String,
    size: Option<(u32, u32)>,
    analysis: Option<[u32; 4]>,
    analysis_max: (u32, u32),
    intra: u32,
    bitrate: u64,
    full_exposure: bool,
    glitches: Vec<(f64, Glitch)>,
    drops: Vec<(u32, f64)>,
    fast: bool,
}

fn nums<const N: usize>(s: &str) -> Result<[u32; N], String> {
    let v: Vec<u32> = s.split(',').map_while(|p| p.trim().parse().ok()).collect();
    v.try_into()
        .map_err(|_| format!("{s:?}: want {N} comma-separated numbers"))
}

fn at<T: std::str::FromStr>(s: &str) -> Result<(T, f64), String> {
    let (a, b) = s
        .split_once('@')
        .ok_or(format!("{s:?}: want NAME@SECONDS"))?;
    Ok((
        a.parse().map_err(|_| format!("{a:?}: bad value"))?,
        b.parse().map_err(|_| format!("{b:?}: bad seconds"))?,
    ))
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        output: "-".into(),
        timeout_ms: 5000,
        fps: 30.0,
        mode: "wide".into(),
        size: None,
        analysis: None,
        analysis_max: (320, 240),
        intra: 0,
        bitrate: 4_000_000,
        full_exposure: false,
        glitches: vec![],
        drops: vec![],
        fast: false,
    };
    let (mut w, mut h) = (0, 0);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        i += 1;
        let flag = matches!(
            a,
            "--full-exposure"
                | "--hflip"
                | "--vflip"
                | "--nopreview"
                | "--fake-fast"
                | "--autofocus-on-capture"
        );
        let val = if flag || !a.starts_with("--") {
            ""
        } else {
            i += 1;
            args.get(i - 1)
                .map(String::as_str)
                .ok_or(format!("{a}: needs a value"))?
        };
        let bad = |_: &dyn std::any::Any| format!("{a} {val}: bad value");
        match a {
            "--output" => o.output = val.into(),
            "--timeout" => o.timeout_ms = val.parse().map_err(|e| bad(&e))?,
            "--framerate" => o.fps = val.parse().map_err(|e| bad(&e))?,
            "--mode" => o.mode = val.into(),
            "--width" => w = val.parse().map_err(|e| bad(&e))?,
            "--height" => h = val.parse().map_err(|e| bad(&e))?,
            "--analysis" => o.analysis = Some(nums::<4>(val)?),
            "--analysis-max" => {
                let [x, y] = nums::<2>(val)?;
                o.analysis_max = (x, y);
            }
            "--intra" => o.intra = val.parse().map_err(|e| bad(&e))?,
            "--bitrate" => o.bitrate = val.parse().map_err(|e| bad(&e))?,
            "--full-exposure" => o.full_exposure = true,
            "--fake-fast" => o.fast = true,
            "--fake-glitch" => {
                for p in val.split(',').filter(|p| !p.is_empty()) {
                    let (k, t): (String, f64) = at(p)?;
                    let g = match k.as_str() {
                        "black" => Glitch::Black,
                        "flash" => Glitch::Flash,
                        "tear" => Glitch::Tear,
                        _ => return Err(format!("{k:?}: glitches are black, flash, tear")),
                    };
                    o.glitches.push((t, g));
                }
            }
            "--fake-drop" => {
                for p in val.split(',').filter(|p| !p.is_empty()) {
                    o.drops.push(at::<u32>(p)?);
                }
            }
            "--codec" if val != "h264" => return Err("--codec: only h264".into()),
            _ => {}
        }
    }
    if o.fps.is_nan() || o.fps < 1.0 {
        return Err("--framerate F: at least 1".into());
    }
    let (maxf, mode) = match o.mode.as_str() {
        "wide" | "2304x1296" => (56.02, "2304x1296"),
        "fast" | "1536x864" | "1536:864" => (120.12, "1536x864"),
        m => return Err(format!("--mode {m}: the modes are wide, fast")),
    };
    o.mode = mode.into();
    o.fps = o.fps.min(maxf);
    if w > 0 && h > 0 {
        o.size = Some((w, h));
    }
    if o.intra == 0 {
        o.intra = o.fps.round() as u32;
    }
    Ok(o)
}

/// Analysis frame size: the region fitted into `max`, shape kept, never enlarged.
fn analysis_size(r: [u32; 4], max: (u32, u32)) -> (u32, u32) {
    let (w, h) = (r[2].max(1), r[3].max(1));
    let s = (max.0 as f64 / w as f64)
        .min(max.1 as f64 / h as f64)
        .min(1.0);
    (
        ((w as f64 * s) as u32).max(1),
        ((h as f64 * s) as u32).max(1),
    )
}

/// Split Annex B into access units: each ends with its slice (NAL 1 or 5);
/// SPS/PPS/SEI in front belong to the next slice.
fn access_units(d: &[u8]) -> Vec<&[u8]> {
    let mut starts = vec![];
    let mut i = 0;
    while i + 3 < d.len() {
        if d[i..i + 3] == [0, 0, 1] {
            starts.push(if i > 0 && d[i - 1] == 0 { i - 1 } else { i });
            i += 3;
        } else {
            i += 1;
        }
    }
    let (mut aus, mut from) = (vec![], 0);
    for (k, &s) in starts.iter().enumerate() {
        let nal = d[s..]
            .iter()
            .position(|&b| b == 1)
            .map_or(0, |p| d[s + p + 1] & 31);
        if nal == 1 || nal == 5 {
            let end = starts.get(k + 1).copied().unwrap_or(d.len());
            aus.push(&d[from..end]);
            from = end;
        }
    }
    aus
}

fn record(
    out: &mut impl Write,
    kind: u8,
    frame: u32,
    pts: u64,
    payload: &[u8],
) -> std::io::Result<()> {
    let mut h = [0u8; 24];
    h[..4].copy_from_slice(b"TVR1");
    h[4] = kind;
    h[8..12].copy_from_slice(&frame.to_le_bytes());
    h[12..16].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    h[16..].copy_from_slice(&pts.to_le_bytes());
    out.write_all(&h)?;
    out.write_all(payload)
}

fn luma(w: usize, h: usize, n: u64, g: Option<Glitch>) -> Vec<u8> {
    let bar = (n as usize * 3) % w;
    let mut px = vec![100u8; w * h];
    for row in px.chunks_mut(w) {
        for x in 0..(w / 8).max(1) {
            row[(bar + x) % w] = 200;
        }
    }
    match g {
        Some(Glitch::Black) => px.fill(0),
        Some(Glitch::Flash) => px.fill(255),
        Some(Glitch::Tear) => {
            for row in px.chunks_mut(w).skip(h / 2) {
                row.rotate_left(w / 4);
            }
        }
        None => {}
    }
    px
}

fn run(o: &Opts, out: &mut impl Write) -> std::io::Result<()> {
    let period_us = (1e6 / o.fps).round() as u64;
    let total = (o.timeout_ms as f64 * o.fps / 1000.0).round().max(1.0) as u64;
    let (ew, eh) = o.size.unwrap_or((1536, 864));
    let an = o.analysis.map(|r| (r, analysis_size(r, o.analysis_max)));
    let json = serde_json::json!({
        "mode": o.mode, "origin": [0, 0], "width": ew, "height": eh, "fps": o.fps,
        "frame_period_us": period_us, "exposure_us": period_us.saturating_sub(640),
        "full_exposure": o.full_exposure, "roi": [0, 0, ew, eh],
        "analysis": an.map(|(r, (aw, ah))| [r[0], r[1], r[2], r[3], aw, ah]),
        "max_fps": if o.mode == "1536x864" { 120.12 } else { 56.02 },
        "requested_fps": o.fps, "fps_clamped": false, "exposure_margin_us": 640,
        "frame_lines": 1336, "exposure_lines": 1288, "gain": 1.12,
        "bitrate": o.bitrate, "intra": o.intra,
    });
    record(out, 3, 0, 0, json.to_string().as_bytes())?;
    let aus = access_units(CLIP);
    let (t0, mut sent, mut dropped, mut last) = (Instant::now(), 0u64, 0u64, 0u64);
    for n in 0..total {
        if STOP.load(Ordering::Relaxed) {
            break;
        }
        let t = n as f64 / o.fps;
        let drop = o
            .drops
            .iter()
            .any(|&(c, from)| t >= from && t < from + c as f64 / o.fps - 1e-9);
        if drop {
            dropped += 1;
            continue;
        }
        if !o.fast {
            let due = t0 + Duration::from_micros(n * period_us);
            if let Some(d) = due.checked_duration_since(Instant::now()) {
                std::thread::sleep(d);
            }
        }
        let frame = FIRST_FRAME + n as u32;
        let pts = FIRST_PTS_US + n * period_us;
        let g = o
            .glitches
            .iter()
            .find(|&&(gt, _)| (gt * o.fps).round() as u64 == n)
            .map(|x| x.1);
        if let Some((_, (aw, ah))) = an {
            let mut p = Vec::with_capacity(4 + (aw * ah) as usize);
            p.extend_from_slice(&(aw as u16).to_le_bytes());
            p.extend_from_slice(&(ah as u16).to_le_bytes());
            p.extend(luma(aw as usize, ah as usize, n, g));
            record(out, 2, frame, pts, &p)?;
        }
        record(out, 1, frame, pts, aus[n as usize % aus.len()])?;
        sent += 1;
        last = n;
    }
    let stopped = STOP.load(Ordering::Relaxed);
    let end = serde_json::json!({
        "frames": sent, "dropped": dropped, "encoder_errors": 0,
        "elapsed_ms": (last * period_us + period_us) / 1000,
        "analysis_frames": if an.is_some() { sent } else { 0 }, "stopped": stopped,
    });
    record(out, 4, 0, 0, end.to_string().as_bytes())?;
    out.flush()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let o = match parse(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("fake_cvi_still: {e}");
            std::process::exit(2);
        }
    };
    unsafe {
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
    }
    let r = if o.output == "-" {
        run(&o, &mut std::io::BufWriter::new(std::io::stdout().lock()))
    } else {
        std::fs::File::create(&o.output).and_then(|f| run(&o, &mut std::io::BufWriter::new(f)))
    };
    if let Err(e) = r {
        eprintln!("fake_cvi_still: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[allow(dead_code)]
#[path = "../tvr1.rs"]
mod tvr1;

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(args: &str) -> Vec<tvr1::Record<'static>> {
        let a: Vec<String> = args.split_whitespace().map(String::from).collect();
        let o = parse(&a).unwrap();
        let mut buf = vec![];
        run(&o, &mut buf).unwrap();
        let mut p = tvr1::Parser::new();
        let (mut d, mut recs) = (&buf[..], vec![]);
        while !d.is_empty() {
            let (n, r) = p.feed(d).unwrap();
            d = &d[n..];
            recs.extend(r.map(|r| r.into_owned()));
        }
        p.finish().unwrap();
        recs
    }

    const BASE: &str =
        "--codec h264 --output - --timeout 3000 --framerate 10 --analysis 0,0,640,480 --fake-fast";

    #[test]
    fn round_trip_with_glitch_and_drop() {
        let recs = stream(&format!(
            "{BASE} --fake-glitch black@1.0,flash@2.0 --fake-drop 2@0.5"
        ));
        let mut info = None;
        let (mut vid, mut frames_a, mut end) = (vec![], vec![], None);
        for r in recs {
            match r {
                tvr1::Record::Info(i) => info = Some(i),
                tvr1::Record::Video(v) => vid.push(v.frame),
                tvr1::Record::Analysis(a) => frames_a.push(a),
                tvr1::Record::End(e) => end = Some(e),
            }
        }
        assert_eq!(info.unwrap().analysis_size(), Some((320, 240)));
        let end = end.unwrap();
        assert_eq!((end.frames, end.dropped, end.stopped), (28, 2, false));
        assert_eq!(vid.len(), 28);
        assert!(
            vid.windows(2).any(|w| w[1] - w[0] == 3),
            "gap of two frames"
        );
        assert_eq!(frames_a.len(), 28);
        let at = |f: u32| frames_a.iter().find(|a| a.frame == f).unwrap();
        assert!(at(FIRST_FRAME + 10).luma.iter().all(|&b| b == 0));
        assert!(at(FIRST_FRAME + 20).luma.iter().all(|&b| b == 255));
        assert!(at(FIRST_FRAME + 11).luma.contains(&200));
        assert_eq!(
            at(FIRST_FRAME + 11).pts_us - at(FIRST_FRAME + 10).pts_us,
            100_000
        );
    }

    #[test]
    fn clip_splits_into_30_units_and_keyframes() {
        let aus = access_units(CLIP);
        assert_eq!(aus.len(), 30);
        assert_eq!(aus.concat(), CLIP);
        let recs = stream("--codec h264 --timeout 3000 --framerate 10 --fake-fast");
        let key: Vec<bool> = recs
            .iter()
            .filter_map(|r| {
                if let tvr1::Record::Video(v) = r {
                    Some(v.keyframe)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(key.len(), 30);
        assert!(key[0] && key[15] && !key[1]);
    }

    #[test]
    fn bad_arguments() {
        assert!(parse(&["--fake-glitch".into(), "melt@1".into()]).is_err());
        assert!(parse(&["--mode".into(), "huge".into()]).is_err());
    }
}
