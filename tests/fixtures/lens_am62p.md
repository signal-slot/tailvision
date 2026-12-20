# Lens λ on tailvision-am62p (Camera Module 3 Wide, AM62P LCD in view)

Item `lens-am62p` of plan #556. Raw frames: `tests/fixtures/lens_am62p_01.jpg` … `_05.jpg`.
Default under test: `IMX708_WIDE.lambda = -0.0365` (src/lens.rs, fitted only to the datasheet's 102° FOV).

**Result in one line:** stock `lens::measure` locks onto the AM62P LCD on all 5 frames and measures
**λ = -0.0228 ± 0.0026** (mean ± sd, range -0.0264…-0.0194). The same four LCD sides fitted at full resolution
(4608 px, manual corners) give **-0.0269 ± 0.0007**. The top + right sides alone at 4608 px give **-0.0376 ± 0.0039**.
Either way the gain in straightness over the default is small: the measured λ straightens the LCD outline by
0.02–0.05 px RMS compared with -0.0365 (1–3 % at 1024 px, 5–9 % at 4608 px). Best estimate from this unit: **λ ≈ -0.025, plausible
range about -0.040…-0.019**. -0.0365 lies inside that range, near its barrel end. This is weak evidence for a
slightly weaker barrel distortion, not proof that the constant is wrong.

## 1. Fetch

- Method: `GET http://<unit>.<tailnet>.ts.net/shot.jpg` (and `/debug.jpg`) with `curl -o`, run from the task
  machine over the tailnet, so the bytes are exactly as sent. No MCP tool of the unit was called in this run.
- Image size: 4608x2592, i.e. the full-sensor mode of the imx708_wide. An earlier attempt at this item recorded the
  sensor modes with MCP `list_formats`: `SRGGB10_CSI2P` 1536x864 (crop (768,432)/3072x1728), 2304x1296 (crop
  (0,0)/4608x2592) and 4608x2592 (crop (0,0)/4608x2592). **Crop assumption:** ScalerCrop = (0,0)/4608x2592,
  hence `IMX708_WIDE.at(4608, 2592, None)` (cx 2304, cy 1296, f 1964.3 px, f_out 1865.6). Neither the frames nor
  /shot.jpg report a ScalerCrop. Exif: Make "Raspberry Pi", Model "imx708_wide", Software "rpicam-apps". Exposure is
  automatic (not locked).

| Frame | Fetched (UTC, request start) | Exif time (unit clock) | HTTP time | Bytes | sha256 |
|---|---|---|---|---|---|
| lens_am62p_01.jpg | 2026-12-20 00:47:06 | 2026:12:20 09:47:13 | 9.8 s | 676 005 | `6d15c47dcccb766c66b79704897babd5a55d970e0eed082dc86a4724029e8741` |
| lens_am62p_02.jpg | 00:58:25 | 09:58:31 | 9.2 s | 657 686 | `f78cc8dab97c83b6aae62d7a3d2f5ab4f9b1ea943f8afdd3a735c37a3f9c758c` |
| lens_am62p_03.jpg | 00:59:29 | 09:59:36 | 9.8 s | 673 841 | `e4c61d76d98910bcb9cad7abaaa60238fe32193a59329175aac1c73adc960732` |
| lens_am62p_04.jpg | 01:00:34 | 10:00:40 | 9.4 s | 661 064 | `bb37ea8cf23dd86a8090b92d242ade95ad78c2a085d78f04bf627b22dfe06edb` |
| lens_am62p_05.jpg | 01:01:38 | 10:01:45 | 9.8 s | 683 145 | `1932fcc663fd3cc4f2be34202e3ee7e673ee689a83d2c87a01242d56bac3d8e1` |
| /debug.jpg (not committed) | 01:01:48 | – | 59.0 s | 623 274 | `f78240fd93e963de4ea62f174f58dc06a0b046540ebb2949b722b0fe25c9fda2` |

The frames are 1 to 11 minutes apart (the gap between 01 and 02 is 11 min).

Scene: the room is dark and there is no glare. The whole AM62P LCD is in the frame, lower centre-right. It shows a
plain full-screen colour gradient (violet to olive) with no UI, so all four sides of the lit area are clean
edges. The lit-area corners, read off frame 01 at full resolution in camera px, are TL (1413,873), TR (3250,946),
BR (3086,2346), BL (1216,1813). The camera did not move across the 5 frames: the stock detect quads agree to within
a few px.

/debug.jpg (the unit's own detection, corrected with the unit's λ): one green and yellow outline on the whole LCD,
numbered "1", with its four corner dots on the LCD corners. No false quad and no content quads.

## 2. Did lens::measure lock onto the LCD?

**Yes.** `screen::detect(frame, 0.05, Some(&lens))`, the call `measure_once` makes, returns the LCD outline on every
frame. Round 2 (corrected px at the round-1 λ), frame 01: (1440,878) (3245,951) (3050,2329) (1240,1795).
The overlay of frame 01 (stock quad in green, its edge points coloured by side) was checked by eye: the quad and
the points lie on the LCD's four edges. A few stray left-side points sit on the dark bezel near the top-left
corner; that is why the left side alone gives +0.067 on frame 01. No input constraint was needed. The harness's
"S" block repeats `measure` round by round with the same code and gives exactly the same λ and RMS as
`lens::measure` (compare the `A stock measure` and `S round 2` lines in the log). This is how the RMS at -0.0365
on the **same** point set and the per-side values below were obtained.

(This differs from an earlier, unmerged attempt at this item on 2026-12-19, when the LCD showed the Slint
"Shader Effects" demo. There `screen::detect` picked a content region inside the LCD, and λ pinned at the top of
the search range, +0.110. With a plain full-screen image the problem is gone.)

## 3. Per-frame results

### 3.1 Stock `lens::measure` (headline; 1024 px = `MEASURE_SIZE`, all four LCD sides)

RMS is the distance of the edge points from straight lines, in full-size camera px, on the round-2 point set at
each λ. "Before" is `rms_px_before` as `measure` reports it (round 1 points at -0.0365).

| Frame | Edge points (top / right / bottom / left) | **λ measured** | RMS @ -0.0365 | RMS @ measured | RMS uncorrected | `rms_px_before` |
|---|---|---|---|---|---|---|
| 01 | 1177 (366 / 211 / 365 / 235) | **-0.0194** | 2.035 | 1.984 | 2.049 | 2.08 |
| 02 | 1176 (376 / 235 / 367 / 198) | **-0.0240** | 1.733 | 1.700 | 1.816 | 1.73 |
| 03 | 1056 (364 / 165 / 377 / 150) | **-0.0264** | 1.723 | 1.699 | 1.853 | 1.72 |
| 04 | 1174 (386 / 201 / 370 / 217) | **-0.0215** | 1.794 | 1.750 | 1.837 | 1.79 |
| 05 | 1262 (382 / 309 / 361 / 210) | **-0.0229** | 1.781 | 1.740 | 1.851 | 1.78 |

Edges used: all four LCD sides, points with t in 0.08…0.92 along each side, reach 0.623–0.626 focal lengths.

λ of each side alone (same points; `S side` lines):

| Frame | top | right | bottom | left |
|---|---|---|---|---|
| 01 | -0.0314 | -0.0139 | -0.0227 | +0.0669 |
| 02 | -0.0441 | +0.0019 | -0.0234 | -0.0030 |
| 03 | -0.0278 | +0.0343 | -0.0284 | +0.0079 |
| 04 | -0.0268 | +0.0127 | -0.0241 | +0.0148 |
| 05 | -0.0281 | -0.0144 | -0.0250 | -0.0135 |

The long sides (top and bottom, about 1840 px and 1945 px long) agree on about -0.025…-0.03. The short, nearly
vertical sides (right about 1410 px, left about 960 px, and dimmer) scatter around 0 and carry little weight.
Leaving the bottom out moves λ towards 0 on 4 of 5 frames (to -0.008…-0.019; frame 02: -0.026). Leaving any other side out moves it by ≤ 0.005.

### 3.2 Full-resolution cross-checks (4608 px, manual LCD corners)

At 1024 px one pixel is 4.5 camera px, so `measure`'s RMS floor is about 1.7 px. At 4608 px the same edges are
straight to about 0.4–0.6 px.

| Frame | C4608, all four sides: λ | RMS @ -0.0365 | RMS @ measured | RMS uncorrected | E4608, top + right (iterative trim): λ | RMS @ -0.0365 | RMS @ measured | RMS uncorrected |
|---|---|---|---|---|---|---|---|---|
| 01 | -0.0260 | 0.64 | 0.60 | 0.83 | -0.0394 | 0.410 | 0.408 | 0.687 |
| 02 | -0.0272 | 0.58 | 0.54 | 0.83 | -0.0332 | 0.417 | 0.413 | 0.674 |
| 03 | -0.0280 | 0.65 | 0.62 | 0.88 | -0.0433 | 0.407 | 0.394 | 0.770 |
| 04 | -0.0268 | 0.58 | 0.53 | 0.81 | -0.0358 | 0.406 | 0.406 | 0.707 |
| 05 | -0.0267 | 0.61 | 0.57 | 0.84 | -0.0363 | 0.489 | 0.489 | 0.750 |

C4608 uses 4 sides with 409–676 (left, right) to 1456–1696 (top, bottom) points each. Its per-side RMS at
-0.0365 → measured is: top 0.42–0.50 → 0.46–0.54, right 0.68–0.79 → 0.67–0.75, **bottom 0.54–0.58 → 0.38–0.40**,
left 0.77–1.17 → 0.76–1.16 px. The bottom is the side that pulls λ away from the default. E4608's right side
covers only t ≈ 0.2…0.9, and its points are trimmed iteratively, so its λ leans on the top edge (top alone at
4608 px: -0.0354…-0.0440).

## 4. Spread

| Set | n | Mean λ | SD | Min | Max |
|---|---|---|---|---|---|
| **Stock `lens::measure`, 1024 px, 4 sides (headline)** | 5 | **-0.0228** | **0.0026** | -0.0264 | -0.0194 |
| C1024, manual corners, 4 sides | 5 | -0.0231 | 0.0026 | -0.0263 | -0.0204 |
| C4608, manual corners, 4 sides | 5 | -0.0269 | 0.0007 | -0.0280 | -0.0260 |
| D1024, top + right, single-pass trim | 5 | -0.0244 | 0.0041 | -0.0301 | -0.0204 |
| E1024, top + right, iterative trim | 5 | -0.0248 | 0.0060 | -0.0331 | -0.0180 |
| D4608, top + right, single-pass trim | 5 | -0.0375 | 0.0032 | -0.0416 | -0.0336 |
| E4608, top + right, iterative trim | 5 | -0.0376 | 0.0039 | -0.0433 | -0.0332 |
| E4608, top alone | 5 | -0.0392 | 0.0032 | -0.0440 | -0.0354 |

Reading the spread:
- The frame-to-frame SD (0.001–0.004) is **not** the uncertainty. The choice of edges moves λ by about 0.015:
  top + right gives about -0.038, while all four sides give about -0.025. Likely causes: the optical centre is not
  exactly at the frame centre, the panel is not perfectly planar or rectangular, or the lit edge sits at a slightly
  different depth behind the bezel on each side. Sides that reach only about 0.62 focal lengths from the axis
  cannot separate these. A fit of the optical centre would be needed.
- Straightness at the default λ compared with the measured one: 0.02–0.05 px RMS better at the measured λ with stock
  `measure` (1024 px), and 0.03–0.05 px in C4608. Both are 0.07–0.29 px better than uncorrected (λ = 0). On this rig,
  the default -0.0365 leaves at most about 0.05 px RMS of bow on the LCD's outline.
- Best estimate from this unit: **λ ≈ -0.025** (stock `measure` and C4608 agree within 0.004), **plausible range
  about -0.040…-0.019**. -0.0365 lies inside that range. Whether that counts as a material difference is for the doc
  item to decide, with the other units' results.
- Agreement with the earlier attempt (2026-12-19, other frames, top + right at 1024 px only): -0.0236 ± 0.0017.
  That is consistent with this run's 1024-px results.

## 5. Ran / not run

Ran (tailvision-am62p, 2026-12-20, 00:47–01:03 UTC):
1. Five raw `/shot.jpg` frames, saved byte-exact and committed as lens_am62p_01…05.jpg.
2. One `/debug.jpg`, inspected: a single outline "1" on the whole LCD, no false quad. It is not committed, to keep the
   fixtures to raw frames; its sha256 is above.
3. Host harness (a copy of the repo at this branch's base in `$TMPDIR`, with a `#[cfg(test)]` module; source below):
   stock `screen::detect`, `detect_all` and `lens::measure` (A); stock measure replayed round by round with
   same-point-set RMS and per-side λ (S); region-constrained `detect_in` (B); manual corners on all sides (C); manual
   corners on top + right with single-pass (D) and iterative (E) trimming, at 1024 and 4608 px. The overlays of the
   stock quad and its edge points were checked by eye.
4. `cargo test --release --no-fail-fast` on the work tree, with these fixtures added: every test target passed (0 failed).
   No test reads these fixtures. `cargo clippy --all-targets -- -D warnings` passed.

Not run:
- `calibrate_camera`: forbidden, never called. Nor were any other MCP tools of the unit: no `take_screenshot`,
  `capture_debug`, `list_formats`, tap, swipe or keys. /debug.jpg was used instead of capture_debug, and the sensor
  modes are taken from the earlier attempt's `list_formats` call.
- No config change, install, restart or flash. The unit's stored `lens_lambda` and the installed binary's
  `--lens-lambda` were not read: that needs ssh to the Pi or a config read, and neither was in scope.
- ScalerCrop: not reported by /shot.jpg. It is assumed from the full-sensor 4608x2592 mode.
- No sub-pixel edge localisation and no fit of the optical centre (3-parameter fit). Both would be needed to settle
  the disagreement between top + right and all four sides. They are out of scope for a fit that uses
  lens::measure's own method.
- No straight edges outside the LCD were fitted.
- The earlier attempt's frames (2026-12-19) were not reused or committed: this run fetched new ones.

## 6. Reproduce

```sh
mkdir -p "$TMPDIR/harness" && git archive HEAD | tar -x -C "$TMPDIR/harness"
cd "$TMPDIR/harness"
# save the source below as src/lens_harness.rs, then hook it into src/lens.rs of the COPY:
printf '\n#[cfg(test)]\n#[path = "lens_harness.rs"]\nmod harness;\n' >> src/lens.rs
mkdir -p "$TMPDIR/out"
LENS_FRAMES=<repo>/tests/fixtures LENS_OUT="$TMPDIR/out" \
  cargo test --release --bin tailvision lens::harness::harness -- --nocapture 2>&1 \
  | grep -E '^(==|A |B |C|D|E|S |   |SUMMARY)'
```

In the output, the `A stock measure` and `S round 2` lines give the headline. The `SUMMARY` line covers C1024. The
`crops` test is only a helper for reading corners (`LENS_CROP=<jpg> LENS_PTS="x,y;…"`).

Harness source (`src/lens_harness.rs` in the copy; never committed as code):

```rust
//! Throwaway plumb-line harness for tests/fixtures/lens_am62p_*.jpg.
//! Lives in a copy of the repo only; hooked into src/lens.rs of that copy as
//! `#[cfg(test)] #[path = "lens_harness.rs"] mod harness;` so it can reach the
//! private helpers (straightness, trim_outliers, Lens fields, ...).
//! Run: LENS_FRAMES=<dir with lens_am62p_*.jpg> cargo test --release harness -- --nocapture
use super::*;
use crate::screen::{self, Quad};

const DEFAULT: f32 = -0.0365;
/// Rough box around the AM62P LCD in corrected-frame pixels (read off debug.jpg).
const REGION: [f32; 4] = [950.0, 650.0, 3650.0, 2592.0];
/// LCD active-area corners in CAMERA pixels (TL, TR, BR, BL), read off
/// lens_am62p_01.jpg at full resolution; the camera did not move.
const LCD_CAM: [Pt; 4] = [(1413.0, 873.0), (3250.0, 946.0), (3086.0, 2346.0), (1216.0, 1813.0)];
const SIDE: [&str; 4] = ["top", "right", "bottom", "left"];

/// measure_once's point gathering, for a given quad (corrected-frame px of `lens`).
/// Returns (side index, normalised camera points) for the sides that survive.
fn gather(frame: &RgbImage, lens: &Lens, quad: &Quad) -> (Vec<(usize, Vec<Pt>)>, f32, f32) {
    gather_at(frame, lens, quad, MEASURE_SIZE)
}

fn gather_at(frame: &RgbImage, lens: &Lens, quad: &Quad, size: u32) -> (Vec<(usize, Vec<Pt>)>, f32, f32) {
    let k = (size as f32 / frame.width().max(frame.height()) as f32).min(1.0);
    let small = imageops::resize(
        frame,
        (frame.width() as f32 * k).round() as u32,
        (frame.height() as f32 * k).round() as u32,
        imageops::FilterType::Triangle,
    );
    let ls = lens.scaled(k);
    let corners = quad.0.map(|p| (p.0 * k, p.1 * k));
    let gray = gaussian_blur_f32(&imageops::grayscale(&small), 1.2);
    let hi = (1.33 * median(&gray)).clamp(25.0, 90.0);
    let edges = canny(&gray, hi * 0.4, hi);
    let band = (0.012 * small.width().max(small.height()) as f32).max(4.0);
    let mut sides: [Vec<Pt>; 4] = Default::default();
    for (x, y, p) in edges.enumerate_pixels() {
        if p[0] == 0 {
            continue;
        }
        let u = ls.undistort((x as f32, y as f32));
        let mut best: Option<(usize, f32)> = None;
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = dx * dx + dy * dy;
            if len2 < 1.0 {
                continue;
            }
            let t = ((u.0 - a.0) * dx + (u.1 - a.1) * dy) / len2;
            if !(0.08..=0.92).contains(&t) {
                continue;
            }
            let d = ((u.0 - a.0) * dy - (u.1 - a.1) * dx).abs() / len2.sqrt();
            if d < band && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((i, d));
            }
        }
        if let Some((i, _)) = best {
            sides[i].push(((x as f32 - ls.cx) / ls.f, (y as f32 - ls.cy) / ls.f));
        }
    }
    let kept: Vec<(usize, Vec<Pt>)> = sides
        .into_iter()
        .enumerate()
        .map(|(i, pts)| (i, trim_outliers(pts, lens.lambda, 1.0 / ls.f)))
        .filter(|(_, pts)| pts.len() >= MIN_POINTS)
        .collect();
    let reach = kept
        .iter()
        .flat_map(|(_, p)| p)
        .map(|p| (p.0 * p.0 + p.1 * p.1).sqrt())
        .fold(0.0, f32::max);
    (kept, reach, k)
}

/// Iterative trimming (unlike trim_outliers' single pass): drop points more
/// than max(2.5 × median |residual|, 0.5 px) off the side's line under `lambda`.
fn trim_iter(mut pts: Vec<Pt>, lambda: f32, px: f32) -> Vec<Pt> {
    for _ in 0..6 {
        if pts.len() < MIN_POINTS {
            break;
        }
        let u: Vec<Pt> = pts.iter().map(|p| undistort_normalised(*p, lambda)).collect();
        let (_, res) = line_fit(&u);
        let mut abs: Vec<f32> = res.iter().map(|r| r.abs()).collect();
        abs.sort_by(f32::total_cmp);
        let limit = (2.5 * abs[abs.len() / 2]).max(0.5 / px);
        pts = pts.into_iter().zip(res).filter(|(_, r)| r.abs() <= limit).map(|(p, _)| p).collect();
    }
    pts
}

/// Fraction of the side's length (camera px corners a→b) that the points span.
fn coverage(pts: &[Pt], lens: &Lens, a: Pt, b: Pt) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let ts: Vec<f32> = pts
        .iter()
        .map(|p| {
            let (x, y) = (lens.cx + p.0 * lens.f, lens.cy + p.1 * lens.f);
            ((x - a.0) * dx + (y - a.1) * dy) / len2
        })
        .collect();
    let lo = ts.iter().cloned().fold(f32::MAX, f32::min);
    let hi = ts.iter().cloned().fold(f32::MIN, f32::max);
    (lo, hi)
}

/// measure_once's search (grid -0.30..0.10 step 0.005, then golden section).
fn fit(sides: &[Vec<Pt>], start: f32) -> f32 {
    let cost = |l: f32| straightness(sides, l);
    let (mut best, mut best_cost) = (start, cost(start));
    let mut l = -0.30f32;
    while l <= 0.10 + 1e-6 {
        let c = cost(l);
        if c < best_cost {
            (best, best_cost) = (l, c);
        }
        l += 0.005;
    }
    let (mut lo, mut hi) = (best - 0.005, best + 0.005);
    let g = 0.618_034f32;
    for _ in 0..24 {
        let (a, b) = (hi - g * (hi - lo), lo + g * (hi - lo));
        if cost(a) < cost(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    (lo + hi) / 2.0
}

fn q(quad: &Quad) -> String {
    quad.0
        .iter()
        .map(|p| format!("({:.0},{:.0})", p.0, p.1))
        .collect::<Vec<_>>()
        .join(" ")
}

fn overlay(frame: &RgbImage, lens: &Lens, sides: &[(usize, Vec<Pt>)], quads: &[(&Quad, Rgb<u8>)], out: &str) {
    let k = 0.25;
    let mut img = imageops::resize(
        frame,
        (frame.width() as f32 * k) as u32,
        (frame.height() as f32 * k) as u32,
        imageops::FilterType::Triangle,
    );
    let col = [Rgb([255, 0, 0]), Rgb([0, 255, 0]), Rgb([0, 128, 255]), Rgb([255, 0, 255])];
    for (i, pts) in sides {
        for p in pts {
            let (x, y) = ((lens.cx + p.0 * lens.f) * k, (lens.cy + p.1 * lens.f) * k);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                    if xx >= 0 && yy >= 0 && (xx as u32) < img.width() && (yy as u32) < img.height() {
                        img.put_pixel(xx as u32, yy as u32, col[*i]);
                    }
                }
            }
        }
    }
    // Quads are in corrected-frame px: draw them mapped back to camera px.
    for (quad, c) in quads {
        for i in 0..4 {
            let (a, b) = (quad.0[i], quad.0[(i + 1) % 4]);
            for s in 0..=400 {
                let t = s as f32 / 400.0;
                let p = lens.distort((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                let (x, y) = ((p.0 * k) as i32, (p.1 * k) as i32);
                if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
                    img.put_pixel(x as u32, y as u32, *c);
                }
            }
        }
    }
    img.save(out).unwrap();
}

#[test]
fn harness() {
    let Ok(dir) = std::env::var("LENS_FRAMES") else {
        eprintln!("LENS_FRAMES not set; skipping");
        return;
    };
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy().to_string();
            n.starts_with("lens_am62p_") && n.ends_with(".jpg")
        })
        .collect();
    names.sort();
    let mut lambdas = Vec::new();
    for path in names {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let frame = screen::decode_jpeg(&std::fs::read(&path).unwrap()).unwrap();
        let (w, h) = frame.dimensions();
        let lens = IMX708_WIDE.at(w, h, None);
        println!("== {name} {w}x{h} lens cx={} cy={} f={:.1} f_out={:.1}", lens.cx, lens.cy, lens.f, lens.f_out);

        // A) stock lens::measure: which quad does screen::detect pick?
        match screen::detect(&frame, 0.05, Some(&lens)) {
            Ok(d) => println!("A stock detect quad: {}", q(&d)),
            Err(e) => println!("A stock detect: error {e}"),
        }
        match screen::detect_all(&frame, 0.05, Some(&lens)) {
            Ok(all) => println!("A stock detect_all: {}", all.iter().map(q).collect::<Vec<_>>().join(" | ")),
            Err(e) => println!("A stock detect_all: error {e}"),
        }
        match measure(&frame, &lens) {
            Ok(m) => println!("A stock measure: {m}"),
            Err(e) => println!("A stock measure: error {e}"),
        }

        // S) stock measure replayed round by round (gather == measure_once's
        // point gathering): the round-2 point set at -0.0365, measured λ and 0,
        // per side, plus an overlay of the stock quad and its points.
        {
            let mut l = DEFAULT;
            for round in 1..=2 {
                let lr = lens.with_lambda(l);
                let Ok(quad) = screen::detect(&frame, 0.05, Some(&lr)) else {
                    println!("S round {round}: detect error");
                    break;
                };
                let (sides, reach, _) = gather(&frame, &lr, &quad);
                let pts: Vec<Vec<Pt>> = sides.iter().map(|(_, p)| p.clone()).collect();
                let fitted = fit(&pts, l);
                let px = lens.f;
                println!(
                    "S round {round}: start λ {l:.4} quad {} reach {reach:.3} sides {:?} → λ {fitted:.4} rms {:.3} (at -0.0365 {:.3}, uncorrected {:.3}) px",
                    q(&quad),
                    sides.iter().map(|(i, p)| format!("{}:{}", SIDE[*i], p.len())).collect::<Vec<_>>(),
                    straightness(&pts, fitted) * px,
                    straightness(&pts, DEFAULT) * px,
                    straightness(&pts, 0.0) * px,
                );
                if round == 2 {
                    for (i, p) in &sides {
                        let one = vec![p.clone()];
                        println!(
                            "   S side {:6} n={:4} λ alone {:.4} rms -0.0365 {:.3} / measured {:.3} / uncorrected {:.3} px",
                            SIDE[*i],
                            p.len(),
                            fit(&one, fitted),
                            straightness(&one, DEFAULT) * px,
                            straightness(&one, fitted) * px,
                            straightness(&one, 0.0) * px
                        );
                    }
                    for j in 0..sides.len() {
                        let rest: Vec<Vec<Pt>> = sides
                            .iter()
                            .enumerate()
                            .filter(|(n, _)| *n != j)
                            .map(|(_, (_, p))| p.clone())
                            .collect();
                        println!("   S without {:6} λ {:.4}", SIDE[sides[j].0], fit(&rest, fitted));
                    }
                    let out = format!(
                        "{}/overlayS_{}.png",
                        std::env::var("LENS_OUT").unwrap_or(dir.clone()),
                        name.trim_end_matches(".jpg")
                    );
                    let manual = Quad(LCD_CAM.map(|p| lr.undistort(p)));
                    overlay(&frame, &lr, &sides, &[(&quad, Rgb([0, 255, 0])), (&manual, Rgb([255, 255, 0]))], &out);
                }
                l = fitted;
            }
        }

        // B) constrained: the LCD quad from detect_in(REGION), two rounds.
        let mut l = DEFAULT;
        let mut last = None;
        for round in 1..=2 {
            let lr = lens.with_lambda(l);
            let quad = match screen::detect_in(&frame, REGION, Some(&lr)) {
                Ok(qd) => qd,
                Err(e) => {
                    println!("B round {round}: detect_in error {e}");
                    break;
                }
            };
            let (sides, reach, _) = gather(&frame, &lr, &quad);
            let pts: Vec<Vec<Pt>> = sides.iter().map(|(_, p)| p.clone()).collect();
            let fitted = fit(&pts, l);
            let px = lens.f;
            println!(
                "B round {round}: start λ {l:.4} quad {} reach {reach:.3} sides {:?} → λ {fitted:.4} rms {:.2} (at start {:.2}, at -0.0365 {:.2}, uncorrected {:.2}) px",
                q(&quad),
                sides.iter().map(|(i, p)| format!("{}:{}", SIDE[*i], p.len())).collect::<Vec<_>>(),
                straightness(&pts, fitted) * px,
                straightness(&pts, l) * px,
                straightness(&pts, DEFAULT) * px,
                straightness(&pts, 0.0) * px,
            );
            if round == 2 {
                for (i, p) in &sides {
                    let one = vec![p.clone()];
                    println!(
                        "   side {:6} n={:4} rms -0.0365 {:.2} / measured {:.2} / uncorrected {:.2} px",
                        SIDE[*i],
                        p.len(),
                        straightness(&one, DEFAULT) * px,
                        straightness(&one, fitted) * px,
                        straightness(&one, 0.0) * px
                    );
                }
                // Leave one side out: how much λ moves.
                for j in 0..sides.len() {
                    let rest: Vec<Vec<Pt>> = sides
                        .iter()
                        .enumerate()
                        .filter(|(n, _)| *n != j)
                        .map(|(_, (_, p))| p.clone())
                        .collect();
                    println!("   without {:6} λ {:.4}", SIDE[sides[j].0], fit(&rest, fitted));
                }
                let stock = screen::detect(&frame, 0.05, Some(&lr)).ok();
                let mut quads = vec![(&quad, Rgb([255, 255, 0]))];
                if let Some(s) = stock.as_ref() {
                    quads.push((s, Rgb([0, 255, 0])));
                }
                let out = format!("{}/overlay_{}.png", std::env::var("LENS_OUT").unwrap_or(dir.clone()), name.trim_end_matches(".jpg"));
                overlay(&frame, &lr, &sides, &quads, &out);
                last = Some(fitted);
            }
            l = fitted;
        }
        let _ = last;
        // E) top + right with iterative trimming, three rounds of re-trim at the fitted λ.
        for size in [MEASURE_SIZE, 4608] {
            let quad = Quad(LCD_CAM.map(|p| lens.undistort(p)));
            let (sides, _, _) = gather_at(&frame, &lens, &quad, size);
            let get = |i: usize| sides.iter().find(|(j, _)| *j == i).map(|(_, p)| p.clone()).unwrap_or_default();
            let px = lens.f;
            let raw = [get(0), get(1)];
            let mut l = DEFAULT;
            let mut cur = raw.clone();
            for _ in 0..3 {
                cur = [trim_iter(raw[0].clone(), l, px), trim_iter(raw[1].clone(), l, px)];
                l = fit(&cur, l);
            }
            let both = cur.to_vec();
            let ct = coverage(&cur[0], &lens, LCD_CAM[0], LCD_CAM[1]);
            let cr = coverage(&cur[1], &lens, LCD_CAM[1], LCD_CAM[2]);
            println!(
                "E{size}: top n={} t {:.2}..{:.2} right n={} t {:.2}..{:.2} | λ {l:.4} rms {:.3} px (at -0.0365 {:.3}, uncorrected {:.3}) | λ(top) {:.4} λ(right) {:.4} | top rms -0.0365 {:.3} meas {:.3} | right rms -0.0365 {:.3} meas {:.3}",
                cur[0].len(), ct.0, ct.1, cur[1].len(), cr.0, cr.1,
                straightness(&both, l) * px, straightness(&both, DEFAULT) * px, straightness(&both, 0.0) * px,
                fit(&[cur[0].clone()], l), fit(&[cur[1].clone()], l),
                straightness(&[cur[0].clone()], DEFAULT) * px, straightness(&[cur[0].clone()], l) * px,
                straightness(&[cur[1].clone()], DEFAULT) * px, straightness(&[cur[1].clone()], l) * px,
            );
            let curve: Vec<String> = [-0.15f32, -0.10, -0.06, -0.0365, -0.02, 0.0, 0.02, 0.05]
                .iter()
                .map(|x| format!("{x}:{:.3}", straightness(&both, *x) * px))
                .collect();
            println!("   curveE {}", curve.join(" "));
            if size == 4608 {
                let out = format!("{}/overlayE_{}.png", std::env::var("LENS_OUT").unwrap_or(dir.clone()), name.trim_end_matches(".jpg"));
                overlay(&frame, &lens, &[(0, cur[0].clone()), (1, cur[1].clone())], &[(&quad, Rgb([255, 255, 0]))], &out);
            }
        }
        // D) manual corners, quad mapped with the default λ only (no second
        // round), clean sides only: top + right. Per-side fits and cost curves.
        for size in [MEASURE_SIZE, 4608] {
            let quad = Quad(LCD_CAM.map(|p| lens.undistort(p)));
            let (sides, _, _) = gather_at(&frame, &lens, &quad, size);
            let get = |i: usize| sides.iter().find(|(j, _)| *j == i).map(|(_, p)| p.clone());
            let (Some(top), Some(right)) = (get(0), get(1)) else {
                println!("D{size}: top or right missing");
                continue;
            };
            let px = lens.f;
            let both = vec![top.clone(), right.clone()];
            let lb = fit(&both, DEFAULT);
            let lt = fit(&[top.clone()], DEFAULT);
            let lr_ = fit(&[right.clone()], DEFAULT);
            // Split-half: even / odd points of each side.
            let half = |par: usize| -> Vec<Vec<Pt>> {
                both.iter().map(|v| v.iter().enumerate().filter(|(n, _)| n % 2 == par).map(|(_, p)| *p).collect()).collect()
            };
            println!(
                "D{size}: top n={} right n={} | λ(top+right) {lb:.4} rms {:.3} px (at -0.0365 {:.3}, uncorrected {:.3}) | λ(top) {lt:.4} λ(right) {lr_:.4} | halves {:.4} {:.4}",
                top.len(), right.len(),
                straightness(&both, lb) * px, straightness(&both, DEFAULT) * px, straightness(&both, 0.0) * px,
                fit(&half(0), DEFAULT), fit(&half(1), DEFAULT),
            );
            let curve: Vec<String> = [-0.15f32, -0.10, -0.08, -0.06, -0.0365, -0.02, 0.0, 0.02, 0.05]
                .iter()
                .map(|l| format!("{l}:{:.3}", straightness(&both, *l) * px))
                .collect();
            println!("   curve(top+right) {}", curve.join(" "));
            if size == 4608 {
                let out = format!("{}/overlayD_{}.png", std::env::var("LENS_OUT").unwrap_or(dir.clone()), name.trim_end_matches(".jpg"));
                let tr: Vec<(usize, Vec<Pt>)> = sides.iter().filter(|(i, _)| *i < 2).cloned().collect();
                overlay(&frame, &lens, &tr, &[(&quad, Rgb([255, 255, 0]))], &out);
            }
        }
        // C) manual LCD corners (camera px), mapped into each round's corrected frame.
        for size in [MEASURE_SIZE, 4608] {
            let mut l = DEFAULT;
            for round in 1..=2 {
                let lr = lens.with_lambda(l);
                let quad = Quad(LCD_CAM.map(|p| lr.undistort(p)));
                let (sides, reach, _) = gather_at(&frame, &lr, &quad, size);
                let pts: Vec<Vec<Pt>> = sides.iter().map(|(_, p)| p.clone()).collect();
                if pts.len() < MIN_SIDES {
                    println!("C{size} round {round}: only {} sides", pts.len());
                    break;
                }
                let fitted = fit(&pts, l);
                let px = lens.f;
                println!(
                    "C{size} round {round}: start λ {l:.4} reach {reach:.3} sides {:?} → λ {fitted:.4} rms {:.2} (at start {:.2}, at -0.0365 {:.2}, uncorrected {:.2}) px",
                    sides.iter().map(|(i, p)| format!("{}:{}", SIDE[*i], p.len())).collect::<Vec<_>>(),
                    straightness(&pts, fitted) * px,
                    straightness(&pts, l) * px,
                    straightness(&pts, DEFAULT) * px,
                    straightness(&pts, 0.0) * px,
                );
                if round == 2 {
                    for (i, p) in &sides {
                        let one = vec![p.clone()];
                        println!(
                            "   side {:6} n={:4} rms -0.0365 {:.2} / measured {:.2} / uncorrected {:.2} px",
                            SIDE[*i], p.len(),
                            straightness(&one, DEFAULT) * px,
                            straightness(&one, fitted) * px,
                            straightness(&one, 0.0) * px
                        );
                    }
                    for j in 0..sides.len() {
                        let rest: Vec<Vec<Pt>> = sides.iter().enumerate().filter(|(n, _)| *n != j).map(|(_, (_, p))| p.clone()).collect();
                        println!("   without {:6} λ {:.4}", SIDE[sides[j].0], fit(&rest, fitted));
                    }
                    if size == MEASURE_SIZE {
                        lambdas.push(fitted);
                        let out = format!("{}/overlayC_{}.png", std::env::var("LENS_OUT").unwrap_or(dir.clone()), name.trim_end_matches(".jpg"));
                        overlay(&frame, &lr, &sides, &[(&quad, Rgb([255, 255, 0]))], &out);
                    }
                }
                l = fitted;
            }
        }
    }
    let n = lambdas.len() as f32;
    if n > 0.0 {
        let mean = lambdas.iter().sum::<f32>() / n;
        let sd = (lambdas.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / (n - 1.0).max(1.0)).sqrt();
        let (mn, mx) = lambdas.iter().fold((f32::MAX, f32::MIN), |(a, b), l| (a.min(*l), b.max(*l)));
        println!("SUMMARY n={n} mean {mean:.4} sd {sd:.4} min {mn:.4} max {mx:.4}");
    }
}

/// Helper for reading corners: LENS_CROP=<jpg> LENS_PTS="x,y;x,y" writes
/// 300x300 crops (upscaled x2) centred on each point to $LENS_OUT/crop_N.png.
#[test]
fn crops() {
    let (Ok(f), Ok(pts)) = (std::env::var("LENS_CROP"), std::env::var("LENS_PTS")) else { return };
    let out = std::env::var("LENS_OUT").unwrap();
    let frame = screen::decode_jpeg(&std::fs::read(f).unwrap()).unwrap();
    for (n, p) in pts.split(';').enumerate() {
        let v: Vec<u32> = p.split(',').map(|s| s.trim().parse().unwrap()).collect();
        let c = imageops::crop_imm(&frame, v[0] - 150, v[1] - 150, 300, 300).to_image();
        let mut c = imageops::resize(&c, 600, 600, imageops::FilterType::Nearest);
        for i in 0..600 { c.put_pixel(i, 300, Rgb([255, 0, 0])); c.put_pixel(300, i, Rgb([255, 0, 0])); }
        c.save(format!("{out}/crop_{n}.png")).unwrap();
    }
}
```

<details><summary>Run log (the harness output the tables come from)</summary>

```text
    Finished `release` profile [optimized] target(s) in 3m 15s
     Running unittests src/main.rs (target/release/build/tailvision/b6af1a70c8ff0d63/out/tailvision-b6af1a70c8ff0d63)
== lens_am62p_01.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1459,891) (3232,956) (3034,2307) (1256,1785)
A stock detect_all: (1458,887) (3207,963) (3047,2316) (1257,1787)
A stock measure: λ -0.0194: screen edges straight to 1.98 px RMS (2.08 px before, 2.05 px uncorrected; 1177 edge points)
S round 1: start λ -0.0365 quad (1459,891) (3232,956) (3034,2307) (1256,1785) reach 0.623 sides ["top:367", "right:210", "bottom:364", "left:236"] → λ -0.0199 rms 2.037 (at -0.0365 2.083, uncorrected 2.102) px
S round 2: start λ -0.0199 quad (1440,878) (3245,951) (3050,2329) (1240,1795) reach 0.624 sides ["top:366", "right:211", "bottom:365", "left:235"] → λ -0.0194 rms 1.984 (at -0.0365 2.035, uncorrected 2.049) px
   S side top    n= 366 λ alone -0.0314 rms -0.0365 1.600 / measured 1.610 / uncorrected 1.684 px
   S side right  n= 211 λ alone -0.0139 rms -0.0365 1.870 / measured 1.851 / uncorrected 1.858 px
   S side bottom n= 365 λ alone -0.0227 rms -0.0365 1.569 / measured 1.462 / uncorrected 1.734 px
   S side left   n= 235 λ alone 0.0669 rms -0.0365 3.128 / measured 3.047 / uncorrected 2.973 px
   S without top    λ -0.0177
   S without right  λ -0.0197
   S without bottom λ -0.0080
   S without left   λ -0.0236
B round 1: start λ -0.0365 quad (1457,890) (3216,962) (3047,2320) (1257,1789) reach 0.628 sides ["top:367", "right:214", "bottom:367", "left:237"] → λ -0.0205 rms 2.04 (at start 2.08, at -0.0365 2.08, uncorrected 2.11) px
B round 2: start λ -0.0205 quad (1442,881) (3242,956) (3057,2337) (1237,1799) reach 0.628 sides ["top:366", "right:214", "bottom:368", "left:238"] → λ -0.0200 rms 2.03 (at start 2.03, at -0.0365 2.08, uncorrected 2.10) px
   side top    n= 366 rms -0.0365 1.60 / measured 1.61 / uncorrected 1.68 px
   side right  n= 214 rms -0.0365 1.88 / measured 1.85 / uncorrected 1.86 px
   side bottom n= 368 rms -0.0365 1.57 / measured 1.46 / uncorrected 1.75 px
   side left   n= 238 rms -0.0365 3.27 / measured 3.20 / uncorrected 3.13 px
   without top    λ -0.0185
   without right  λ -0.0203
   without bottom λ -0.0083
   without left   λ -0.0239
E1024: top n=355 t 0.08..0.89 right n=201 t 0.33..0.92 | λ -0.0283 rms 1.576 px (at -0.0365 1.581, uncorrected 1.635) | λ(top) -0.0330 λ(right) -0.0132 | top rms -0.0365 1.492 meas 1.492 | right rms -0.0365 1.729 meas 1.715
   curveE -0.15:2.494 -0.1:1.935 -0.06:1.651 -0.0365:1.581 -0.02:1.582 0:1.635 0.02:1.740 0.05:1.971
E4608: top n=1410 t 0.08..0.87 right n=502 t 0.29..0.67 | λ -0.0394 rms 0.408 px (at -0.0365 0.410, uncorrected 0.687) | λ(top) -0.0401 λ(right) -0.0200 | top rms -0.0365 0.340 meas 0.335 | right rms -0.0365 0.563 meas 0.565
   curveE -0.15:1.649 -0.1:0.957 -0.06:0.502 -0.0365:0.410 -0.02:0.491 0:0.687 0.02:0.924 0.05:1.305
D1024: top n=369 right n=210 | λ(top+right) -0.0274 rms 1.705 px (at -0.0365 1.710, uncorrected 1.757) | λ(top) -0.0317 λ(right) -0.0125 | halves -0.0203 -0.0352
   curve(top+right) -0.15:2.606 -0.1:2.057 -0.08:1.896 -0.06:1.780 -0.0365:1.710 -0.02:1.708 0:1.757 0.02:1.854 0.05:2.074
D4608: top n=1595 right n=573 | λ(top+right) -0.0400 rms 0.513 px (at -0.0365 0.515, uncorrected 0.765) | λ(top) -0.0406 λ(right) -0.0210 | halves -0.0399 -0.0399
   curve(top+right) -0.15:1.693 -0.1:1.011 -0.08:0.773 -0.06:0.588 -0.0365:0.515 -0.02:0.587 0:0.765 0.02:0.992 0.05:1.365
C1024 round 1: start λ -0.0365 reach 0.623 sides ["top:369", "right:210", "bottom:370", "left:237"] → λ -0.0213 rms 2.04 (at start 2.08, at -0.0365 2.08, uncorrected 2.12) px
C1024 round 2: start λ -0.0213 reach 0.623 sides ["top:368", "right:210", "bottom:369", "left:237"] → λ -0.0204 rms 2.03 (at start 2.03, at -0.0365 2.08, uncorrected 2.10) px
   side top    n= 368 rms -0.0365 1.60 / measured 1.60 / uncorrected 1.68 px
   side right  n= 210 rms -0.0365 1.87 / measured 1.85 / uncorrected 1.86 px
   side bottom n= 369 rms -0.0365 1.57 / measured 1.48 / uncorrected 1.78 px
   side left   n= 237 rms -0.0365 3.27 / measured 3.20 / uncorrected 3.12 px
   without top    λ -0.0189
   without right  λ -0.0208
   without bottom λ -0.0080
   without left   λ -0.0242
C4608 round 1: start λ -0.0365 reach 0.591 sides ["top:1595", "right:573", "bottom:1445", "left:489"] → λ -0.0278 rms 0.61 (at start 0.64, at -0.0365 0.64, uncorrected 0.86) px
C4608 round 2: start λ -0.0278 reach 0.591 sides ["top:1583", "right:566", "bottom:1456", "left:488"] → λ -0.0260 rms 0.60 (at start 0.60, at -0.0365 0.64, uncorrected 0.83) px
   side top    n=1583 rms -0.0365 0.42 / measured 0.46 / uncorrected 0.75 px
   side right  n= 566 rms -0.0365 0.70 / measured 0.69 / uncorrected 0.70 px
   side bottom n=1456 rms -0.0365 0.58 / measured 0.39 / uncorrected 0.87 px
   side left   n= 488 rms -0.0365 1.15 / measured 1.13 / uncorrected 1.08 px
   without top    λ -0.0228
   without right  λ -0.0261
   without bottom λ -0.0354
   without left   λ -0.0264
== lens_am62p_02.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1461,889) (3216,958) (3038,2308) (1258,1784)
A stock detect_all: (1458,887) (3216,961) (3046,2315) (1255,1787)
A stock measure: λ -0.0240: screen edges straight to 1.70 px RMS (1.73 px before, 1.82 px uncorrected; 1176 edge points)
S round 1: start λ -0.0365 quad (1461,889) (3216,958) (3038,2308) (1258,1784) reach 0.623 sides ["top:377", "right:235", "bottom:365", "left:197"] → λ -0.0243 rms 1.696 (at -0.0365 1.727, uncorrected 1.814) px
S round 2: start λ -0.0243 quad (1449,879) (3212,954) (3054,2322) (1244,1793) reach 0.623 sides ["top:376", "right:235", "bottom:367", "left:198"] → λ -0.0240 rms 1.700 (at -0.0365 1.733, uncorrected 1.816) px
   S side top    n= 376 λ alone -0.0441 rms -0.0365 1.580 / measured 1.614 / uncorrected 1.755 px
   S side right  n= 235 λ alone 0.0019 rms -0.0365 2.045 / measured 2.002 / uncorrected 1.967 px
   S side bottom n= 367 λ alone -0.0234 rms -0.0365 1.555 / measured 1.455 / uncorrected 1.748 px
   S side left   n= 198 λ alone -0.0030 rms -0.0365 1.911 / measured 1.882 / uncorrected 1.864 px
   S without top    λ -0.0209
   S without right  λ -0.0257
   S without bottom λ -0.0260
   S without left   λ -0.0249
B round 1: start λ -0.0365 quad (1460,890) (3218,962) (3046,2319) (1257,1788) reach 0.626 sides ["top:377", "right:237", "bottom:367", "left:197"] → λ -0.0245 rms 1.70 (at start 1.73, at -0.0365 1.73, uncorrected 1.82) px
B round 2: start λ -0.0245 quad (1449,883) (3225,957) (3061,2321) (1242,1802) reach 0.623 sides ["top:377", "right:235", "bottom:367", "left:199"] → λ -0.0244 rms 1.70 (at start 1.70, at -0.0365 1.73, uncorrected 1.82) px
   side top    n= 377 rms -0.0365 1.58 / measured 1.61 / uncorrected 1.76 px
   side right  n= 235 rms -0.0365 2.04 / measured 2.00 / uncorrected 1.97 px
   side bottom n= 367 rms -0.0365 1.55 / measured 1.46 / uncorrected 1.76 px
   side left   n= 199 rms -0.0365 1.91 / measured 1.88 / uncorrected 1.86 px
   without top    λ -0.0210
   without right  λ -0.0260
   without bottom λ -0.0260
   without left   λ -0.0253
E1024: top n=372 t 0.08..0.92 right n=218 t 0.27..0.92 | λ -0.0331 rms 1.619 px (at -0.0365 1.620, uncorrected 1.710) | λ(top) -0.0408 λ(right) -0.0121 | top rms -0.0365 1.516 meas 1.521 | right rms -0.0365 1.783 meas 1.774
   curveE -0.15:2.602 -0.1:1.986 -0.06:1.682 -0.0365:1.620 -0.02:1.634 0:1.710 0.02:1.843 0.05:2.119
E4608: top n=1439 t 0.08..0.89 right n=557 t 0.20..0.83 | λ -0.0332 rms 0.413 px (at -0.0365 0.417, uncorrected 0.674) | λ(top) -0.0354 λ(right) -0.0263 | top rms -0.0365 0.349 meas 0.350 | right rms -0.0365 0.555 meas 0.543
   curveE -0.15:1.998 -0.1:1.177 -0.06:0.602 -0.0365:0.417 -0.02:0.465 0:0.674 0.02:0.944 0.05:1.380
D1024: top n=379 right n=235 | λ(top+right) -0.0301 rms 1.767 px (at -0.0365 1.770, uncorrected 1.837) | λ(top) -0.0431 λ(right) 0.0019 | halves -0.0313 -0.0292
   curve(top+right) -0.15:2.738 -0.1:2.137 -0.08:1.962 -0.06:1.839 -0.0365:1.770 -0.02:1.775 0:1.837 0.02:1.953 0.05:2.205
D4608: top n=1638 right n=672 | λ(top+right) -0.0336 rms 0.551 px (at -0.0365 0.553, uncorrected 0.781) | λ(top) -0.0393 λ(right) -0.0165 | halves -0.0336 -0.0337
   curve(top+right) -0.15:2.074 -0.1:1.252 -0.08:0.956 -0.06:0.706 -0.0365:0.553 -0.02:0.595 0:0.781 0.02:1.037 0.05:1.467
C1024 round 1: start λ -0.0365 reach 0.623 sides ["top:379", "right:235", "bottom:368", "left:198"] → λ -0.0251 rms 1.70 (at start 1.73, at -0.0365 1.73, uncorrected 1.83) px
C1024 round 2: start λ -0.0251 reach 0.623 sides ["top:379", "right:235", "bottom:368", "left:198"] → λ -0.0251 rms 1.70 (at start 1.70, at -0.0365 1.73, uncorrected 1.83) px
   side top    n= 379 rms -0.0365 1.58 / measured 1.61 / uncorrected 1.75 px
   side right  n= 235 rms -0.0365 2.04 / measured 2.01 / uncorrected 1.97 px
   side bottom n= 368 rms -0.0365 1.54 / measured 1.46 / uncorrected 1.79 px
   side left   n= 198 rms -0.0365 1.91 / measured 1.88 / uncorrected 1.85 px
   without top    λ -0.0222
   without right  λ -0.0268
   without bottom λ -0.0255
   without left   λ -0.0260
C4608 round 1: start λ -0.0365 reach 0.591 sides ["top:1638", "right:672", "bottom:1431", "left:410"] → λ -0.0289 rms 0.54 (at start 0.57, at -0.0365 0.57, uncorrected 0.84) px
C4608 round 2: start λ -0.0289 reach 0.591 sides ["top:1628", "right:676", "bottom:1474", "left:409"] → λ -0.0272 rms 0.54 (at start 0.54, at -0.0365 0.58, uncorrected 0.83) px
   side top    n=1628 rms -0.0365 0.43 / measured 0.47 / uncorrected 0.77 px
   side right  n= 676 rms -0.0365 0.78 / measured 0.73 / uncorrected 0.75 px
   side bottom n=1474 rms -0.0365 0.54 / measured 0.40 / uncorrected 0.93 px
   side left   n= 409 rms -0.0365 0.79 / measured 0.79 / uncorrected 0.78 px
   without top    λ -0.0245
   without right  λ -0.0280
   without bottom λ -0.0316
   without left   λ -0.0273
== lens_am62p_03.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1465,883) (3206,967) (3044,2306) (1259,1788)
A stock detect_all: (1458,886) (3210,962) (3046,2313) (1255,1785)
A stock measure: λ -0.0264: screen edges straight to 1.70 px RMS (1.72 px before, 1.85 px uncorrected; 1056 edge points)
S round 1: start λ -0.0365 quad (1465,883) (3206,967) (3044,2306) (1259,1788) reach 0.624 sides ["top:362", "right:164", "bottom:372", "left:153"] → λ -0.0276 rms 1.703 (at -0.0365 1.721, uncorrected 1.865) px
S round 2: start λ -0.0276 quad (1450,883) (3193,954) (3057,2324) (1249,1791) reach 0.624 sides ["top:364", "right:165", "bottom:377", "left:150"] → λ -0.0264 rms 1.699 (at -0.0365 1.723, uncorrected 1.853) px
   S side top    n= 364 λ alone -0.0278 rms -0.0365 1.657 / measured 1.650 / uncorrected 1.718 px
   S side right  n= 165 λ alone 0.0343 rms -0.0365 1.862 / measured 1.839 / uncorrected 1.795 px
   S side bottom n= 377 λ alone -0.0284 rms -0.0365 1.562 / measured 1.523 / uncorrected 1.945 px
   S side left   n= 150 λ alone 0.0079 rms -0.0365 2.074 / measured 2.039 / uncorrected 1.990 px
   S without top    λ -0.0261
   S without right  λ -0.0271
   S without bottom λ -0.0167
   S without left   λ -0.0274
B round 1: start λ -0.0365 quad (1467,888) (3208,963) (3051,2321) (1256,1789) reach 0.624 sides ["top:362", "right:166", "bottom:376", "left:151"] → λ -0.0274 rms 1.71 (at start 1.73, at -0.0365 1.73, uncorrected 1.87) px
B round 2: start λ -0.0274 quad (1449,884) (3221,958) (3058,2330) (1246,1795) reach 0.624 sides ["top:363", "right:166", "bottom:379", "left:152"] → λ -0.0262 rms 1.73 (at start 1.73, at -0.0365 1.76, uncorrected 1.88) px
   side top    n= 363 rms -0.0365 1.66 / measured 1.65 / uncorrected 1.72 px
   side right  n= 166 rms -0.0365 1.89 / measured 1.87 / uncorrected 1.83 px
   side bottom n= 379 rms -0.0365 1.56 / measured 1.52 / uncorrected 1.94 px
   side left   n= 152 rms -0.0365 2.22 / measured 2.19 / uncorrected 2.15 px
   without top    λ -0.0259
   without right  λ -0.0270
   without bottom λ -0.0173
   without left   λ -0.0273
E1024: top n=344 t 0.08..0.89 right n=152 t 0.44..0.92 | λ -0.0180 rms 1.500 px (at -0.0365 1.525, uncorrected 1.524) | λ(top) -0.0229 λ(right) 0.0319 | top rms -0.0365 1.483 meas 1.467 | right rms -0.0365 1.615 meas 1.572
   curveE -0.15:2.505 -0.1:1.941 -0.06:1.625 -0.0365:1.525 -0.02:1.500 0:1.524 0.02:1.600 0.05:1.797
E4608: top n=1476 t 0.08..0.90 right n=475 t 0.30..0.75 | λ -0.0433 rms 0.394 px (at -0.0365 0.407, uncorrected 0.770) | λ(top) -0.0440 λ(right) -0.0327 | top rms -0.0365 0.394 meas 0.373 | right rms -0.0365 0.446 meas 0.452
   curveE -0.15:1.731 -0.1:0.969 -0.06:0.471 -0.0365:0.407 -0.02:0.532 0:0.770 0.02:1.040 0.05:1.464
D1024: top n=365 right n=164 | λ(top+right) -0.0220 rms 1.707 px (at -0.0365 1.722, uncorrected 1.739) | λ(top) -0.0275 λ(right) 0.0392 | halves -0.0229 -0.0215
   curve(top+right) -0.15:2.635 -0.1:2.093 -0.08:1.928 -0.06:1.805 -0.0365:1.722 -0.02:1.708 0:1.739 0.02:1.820 0.05:2.018
D4608: top n=1664 right n=595 | λ(top+right) -0.0416 rms 0.530 px (at -0.0365 0.536, uncorrected 0.827) | λ(top) -0.0427 λ(right) -0.0255 | halves -0.0416 -0.0416
   curve(top+right) -0.15:1.792 -0.1:1.055 -0.08:0.798 -0.06:0.602 -0.0365:0.536 -0.02:0.625 0:0.827 0.02:1.076 0.05:1.482
C1024 round 1: start λ -0.0365 reach 0.624 sides ["top:365", "right:164", "bottom:376", "left:153"] → λ -0.0274 rms 1.71 (at start 1.73, at -0.0365 1.73, uncorrected 1.88) px
C1024 round 2: start λ -0.0274 reach 0.624 sides ["top:365", "right:164", "bottom:379", "left:153"] → λ -0.0263 rms 1.72 (at start 1.72, at -0.0365 1.75, uncorrected 1.88) px
   side top    n= 365 rms -0.0365 1.66 / measured 1.65 / uncorrected 1.72 px
   side right  n= 164 rms -0.0365 1.86 / measured 1.84 / uncorrected 1.79 px
   side bottom n= 379 rms -0.0365 1.56 / measured 1.52 / uncorrected 1.94 px
   side left   n= 153 rms -0.0365 2.21 / measured 2.18 / uncorrected 2.15 px
   without top    λ -0.0261
   without right  λ -0.0270
   without bottom λ -0.0171
   without left   λ -0.0272
C4608 round 1: start λ -0.0365 reach 0.591 sides ["top:1664", "right:595", "bottom:1458", "left:514"] → λ -0.0294 rms 0.62 (at start 0.64, at -0.0365 0.64, uncorrected 0.90) px
C4608 round 2: start λ -0.0294 reach 0.591 sides ["top:1670", "right:596", "bottom:1478", "left:514"] → λ -0.0280 rms 0.62 (at start 0.62, at -0.0365 0.65, uncorrected 0.88) px
   side top    n=1670 rms -0.0365 0.48 / measured 0.53 / uncorrected 0.85 px
   side right  n= 596 rms -0.0365 0.68 / measured 0.67 / uncorrected 0.69 px
   side bottom n=1478 rms -0.0365 0.55 / measured 0.39 / uncorrected 0.89 px
   side left   n= 514 rms -0.0365 1.17 / measured 1.16 / uncorrected 1.13 px
   without top    λ -0.0241
   without right  λ -0.0281
   without bottom λ -0.0388
   without left   λ -0.0282
== lens_am62p_04.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1460,887) (3218,960) (3036,2308) (1257,1786)
A stock detect_all: (1457,887) (3219,960) (3044,2313) (1256,1785)
A stock measure: λ -0.0215: screen edges straight to 1.75 px RMS (1.79 px before, 1.84 px uncorrected; 1174 edge points)
S round 1: start λ -0.0365 quad (1460,887) (3218,960) (3036,2308) (1257,1786) reach 0.626 sides ["top:387", "right:198", "bottom:371", "left:218"] → λ -0.0225 rms 1.754 (at -0.0365 1.793, uncorrected 1.848) px
S round 2: start λ -0.0225 quad (1442,881) (3253,951) (3043,2324) (1243,1794) reach 0.626 sides ["top:386", "right:201", "bottom:370", "left:217"] → λ -0.0215 rms 1.750 (at -0.0365 1.794, uncorrected 1.837) px
   S side top    n= 386 λ alone -0.0268 rms -0.0365 1.659 / measured 1.653 / uncorrected 1.716 px
   S side right  n= 201 λ alone 0.0127 rms -0.0365 1.993 / measured 1.947 / uncorrected 1.909 px
   S side bottom n= 370 λ alone -0.0241 rms -0.0365 1.572 / measured 1.489 / uncorrected 1.777 px
   S side left   n= 217 λ alone 0.0148 rms -0.0365 2.149 / measured 2.103 / uncorrected 2.065 px
   S without top    λ -0.0207
   S without right  λ -0.0229
   S without bottom λ -0.0131
   S without left   λ -0.0231
B round 1: start λ -0.0365 quad (1460,889) (3213,963) (3047,2320) (1258,1789) reach 0.628 sides ["top:387", "right:202", "bottom:371", "left:218"] → λ -0.0223 rms 1.76 (at start 1.80, at -0.0365 1.80, uncorrected 1.85) px
B round 2: start λ -0.0223 quad (1444,882) (3235,955) (3054,2336) (1241,1797) reach 0.628 sides ["top:386", "right:204", "bottom:372", "left:217"] → λ -0.0210 rms 1.75 (at start 1.75, at -0.0365 1.80, uncorrected 1.84) px
   side top    n= 386 rms -0.0365 1.66 / measured 1.65 / uncorrected 1.72 px
   side right  n= 204 rms -0.0365 2.00 / measured 1.95 / uncorrected 1.91 px
   side bottom n= 372 rms -0.0365 1.60 / measured 1.50 / uncorrected 1.77 px
   side left   n= 217 rms -0.0365 2.14 / measured 2.10 / uncorrected 2.06 px
   without top    λ -0.0199
   without right  λ -0.0224
   without bottom λ -0.0135
   without left   λ -0.0224
E1024: top n=378 t 0.08..0.91 right n=170 t 0.34..0.92 | λ -0.0209 rms 1.533 px (at -0.0365 1.553, uncorrected 1.569) | λ(top) -0.0256 λ(right) 0.0015 | top rms -0.0365 1.573 meas 1.563 | right rms -0.0365 1.509 meas 1.464
   curveE -0.15:2.641 -0.1:2.010 -0.06:1.659 -0.0365:1.553 -0.02:1.533 0:1.569 0.02:1.666 0.05:1.901
E4608: top n=1406 t 0.08..0.90 right n=524 t 0.31..0.92 | λ -0.0358 rms 0.406 px (at -0.0365 0.406, uncorrected 0.707) | λ(top) -0.0376 λ(right) -0.0295 | top rms -0.0365 0.355 meas 0.356 | right rms -0.0365 0.520 meas 0.518
   curveE -0.15:1.959 -0.1:1.138 -0.06:0.568 -0.0365:0.406 -0.02:0.480 0:0.707 0.02:0.984 0.05:1.427
D1024: top n=389 right n=197 | λ(top+right) -0.0204 rms 1.747 px (at -0.0365 1.766, uncorrected 1.777) | λ(top) -0.0271 λ(right) 0.0097 | halves -0.0210 -0.0200
   curve(top+right) -0.15:2.761 -0.1:2.175 -0.08:1.996 -0.06:1.860 -0.0365:1.766 -0.02:1.747 0:1.777 0.02:1.861 0.05:2.068
D4608: top n=1617 right n=633 | λ(top+right) -0.0362 rms 0.547 px (at -0.0365 0.547, uncorrected 0.810) | λ(top) -0.0405 λ(right) -0.0223 | halves -0.0359 -0.0365
   curve(top+right) -0.15:2.032 -0.1:1.213 -0.08:0.920 -0.06:0.677 -0.0365:0.547 -0.02:0.609 0:0.810 0.02:1.073 0.05:1.508
C1024 round 1: start λ -0.0365 reach 0.624 sides ["top:389", "right:197", "bottom:372", "left:218"] → λ -0.0223 rms 1.75 (at start 1.79, at -0.0365 1.79, uncorrected 1.84) px
C1024 round 2: start λ -0.0223 reach 0.624 sides ["top:388", "right:199", "bottom:372", "left:218"] → λ -0.0208 rms 1.75 (at start 1.75, at -0.0365 1.80, uncorrected 1.83) px
   side top    n= 388 rms -0.0365 1.66 / measured 1.65 / uncorrected 1.71 px
   side right  n= 199 rms -0.0365 1.99 / measured 1.94 / uncorrected 1.91 px
   side bottom n= 372 rms -0.0365 1.61 / measured 1.51 / uncorrected 1.77 px
   side left   n= 218 rms -0.0365 2.14 / measured 2.09 / uncorrected 2.06 px
   without top    λ -0.0198
   without right  λ -0.0220
   without bottom λ -0.0135
   without left   λ -0.0222
C4608 round 1: start λ -0.0365 reach 0.625 sides ["top:1617", "right:633", "bottom:1430", "left:448"] → λ -0.0282 rms 0.54 (at start 0.57, at -0.0365 0.57, uncorrected 0.83) px
C4608 round 2: start λ -0.0282 reach 0.625 sides ["top:1623", "right:628", "bottom:1458", "left:447"] → λ -0.0268 rms 0.53 (at start 0.53, at -0.0365 0.58, uncorrected 0.81) px
   side top    n=1623 rms -0.0365 0.46 / measured 0.50 / uncorrected 0.81 px
   side right  n= 628 rms -0.0365 0.73 / measured 0.69 / uncorrected 0.74 px
   side bottom n=1458 rms -0.0365 0.56 / measured 0.38 / uncorrected 0.87 px
   side left   n= 447 rms -0.0365 0.77 / measured 0.76 / uncorrected 0.73 px
   without top    λ -0.0234
   without right  λ -0.0273
   without bottom λ -0.0342
   without left   λ -0.0269
== lens_am62p_05.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1472,884) (3205,963) (3045,2312) (1251,1785)
A stock detect_all: (1456,886) (3213,960) (3049,2315) (1253,1786)
A stock measure: λ -0.0229: screen edges straight to 1.74 px RMS (1.78 px before, 1.85 px uncorrected; 1262 edge points)
S round 1: start λ -0.0365 quad (1472,884) (3205,963) (3045,2312) (1251,1785) reach 0.626 sides ["top:374", "right:306", "bottom:364", "left:210"] → λ -0.0236 rms 1.738 (at -0.0365 1.775, uncorrected 1.858) px
S round 2: start λ -0.0236 quad (1444,881) (3252,951) (3043,2322) (1239,1795) reach 0.626 sides ["top:382", "right:309", "bottom:361", "left:210"] → λ -0.0229 rms 1.740 (at -0.0365 1.781, uncorrected 1.851) px
   S side top    n= 382 λ alone -0.0281 rms -0.0365 1.638 / measured 1.633 / uncorrected 1.713 px
   S side right  n= 309 λ alone -0.0144 rms -0.0365 2.055 / measured 1.986 / uncorrected 2.007 px
   S side bottom n= 361 λ alone -0.0250 rms -0.0365 1.512 / measured 1.436 / uncorrected 1.760 px
   S side left   n= 210 λ alone -0.0135 rms -0.0365 2.011 / measured 1.995 / uncorrected 1.998 px
   S without top    λ -0.0221
   S without right  λ -0.0250
   S without bottom λ -0.0193
   S without left   λ -0.0231
B round 1: start λ -0.0365 quad (1457,889) (3218,962) (3047,2321) (1255,1789) reach 0.629 sides ["top:379", "right:311", "bottom:364", "left:209"] → λ -0.0232 rms 1.74 (at start 1.78, at -0.0365 1.78, uncorrected 1.86) px
B round 2: start λ -0.0232 quad (1447,881) (3227,958) (3061,2337) (1239,1798) reach 0.629 sides ["top:377", "right:310", "bottom:366", "left:210"] → λ -0.0228 rms 1.74 (at start 1.74, at -0.0365 1.78, uncorrected 1.85) px
   side top    n= 377 rms -0.0365 1.62 / measured 1.62 / uncorrected 1.71 px
   side right  n= 310 rms -0.0365 2.06 / measured 1.99 / uncorrected 2.02 px
   side bottom n= 366 rms -0.0365 1.53 / measured 1.44 / uncorrected 1.76 px
   side left   n= 210 rms -0.0365 2.01 / measured 1.99 / uncorrected 2.00 px
   without top    λ -0.0218
   without right  λ -0.0248
   without bottom λ -0.0203
   without left   λ -0.0231
E1024: top n=367 t 0.08..0.92 right n=282 t 0.08..0.92 | λ -0.0236 rms 1.614 px (at -0.0365 1.638, uncorrected 1.691) | λ(top) -0.0318 λ(right) -0.0175 | top rms -0.0365 1.517 meas 1.522 | right rms -0.0365 1.784 meas 1.726
   curveE -0.15:3.289 -0.1:2.343 -0.06:1.800 -0.0365:1.638 -0.02:1.616 0:1.691 0.02:1.861 0.05:2.234
E4608: top n=1501 t 0.08..0.90 right n=583 t 0.26..0.89 | λ -0.0363 rms 0.489 px (at -0.0365 0.489, uncorrected 0.750) | λ(top) -0.0389 λ(right) -0.0197 | top rms -0.0365 0.399 meas 0.399 | right rms -0.0365 0.667 meas 0.666
   curveE -0.15:1.916 -0.1:1.136 -0.06:0.618 -0.0365:0.489 -0.02:0.552 0:0.750 0.02:1.006 0.05:1.425
D1024: top n=379 right n=301 | λ(top+right) -0.0223 rms 1.763 px (at -0.0365 1.790, uncorrected 1.826) | λ(top) -0.0297 λ(right) -0.0170 | halves -0.0195 -0.0253
   curve(top+right) -0.15:3.395 -0.1:2.470 -0.08:2.176 -0.06:1.947 -0.0365:1.790 -0.02:1.763 0:1.826 0.02:1.979 0.05:2.327
D4608: top n=1682 right n=634 | λ(top+right) -0.0361 rms 0.581 px (at -0.0365 0.581, uncorrected 0.817) | λ(top) -0.0396 λ(right) -0.0160 | halves -0.0353 -0.0368
   curve(top+right) -0.15:1.974 -0.1:1.196 -0.08:0.921 -0.06:0.698 -0.0365:0.581 -0.02:0.635 0:0.817 0.02:1.062 0.05:1.475
C1024 round 1: start λ -0.0365 reach 0.624 sides ["top:379", "right:301", "bottom:365", "left:208"] → λ -0.0235 rms 1.71 (at start 1.75, at -0.0365 1.75, uncorrected 1.84) px
C1024 round 2: start λ -0.0235 reach 0.624 sides ["top:378", "right:306", "bottom:366", "left:207"] → λ -0.0227 rms 1.73 (at start 1.73, at -0.0365 1.77, uncorrected 1.84) px
   side top    n= 378 rms -0.0365 1.61 / measured 1.61 / uncorrected 1.70 px
   side right  n= 306 rms -0.0365 2.06 / measured 1.99 / uncorrected 2.01 px
   side bottom n= 366 rms -0.0365 1.53 / measured 1.45 / uncorrected 1.77 px
   side left   n= 207 rms -0.0365 1.98 / measured 1.95 / uncorrected 1.95 px
   without top    λ -0.0213
   without right  λ -0.0248
   without bottom λ -0.0195
   without left   λ -0.0231
C4608 round 1: start λ -0.0365 reach 0.612 sides ["top:1682", "right:634", "bottom:1474", "left:424"] → λ -0.0281 rms 0.57 (at start 0.60, at -0.0365 0.60, uncorrected 0.86) px
C4608 round 2: start λ -0.0281 reach 0.613 sides ["top:1696", "right:640", "bottom:1471", "left:424"] → λ -0.0267 rms 0.57 (at start 0.57, at -0.0365 0.61, uncorrected 0.84) px
   side top    n=1696 rms -0.0365 0.50 / measured 0.54 / uncorrected 0.83 px
   side right  n= 640 rms -0.0365 0.79 / measured 0.75 / uncorrected 0.75 px
   side bottom n=1471 rms -0.0365 0.58 / measured 0.40 / uncorrected 0.90 px
   side left   n= 424 rms -0.0365 0.80 / measured 0.79 / uncorrected 0.77 px
   without top    λ -0.0233
   without right  λ -0.0273
   without bottom λ -0.0339
   without left   λ -0.0268
SUMMARY n=5 mean -0.0230 sd 0.0026 min -0.0263 max -0.0204
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 508 filtered out; finished in 46.56s
```

</details>
