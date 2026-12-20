# Lens λ on tailvision-am62p (Camera Module 3 Wide, AM62P LCD in view)

Item `lens-am62p` of plan #556. Raw frames: `tests/fixtures/lens_am62p_01.jpg` … `_05.jpg`.
Default under test: `IMX708_WIDE.lambda = -0.0365` (src/lens.rs, fitted only to the datasheet's 102° FOV).

**Result in one line:** stock `lens::measure` locks onto the AM62P LCD on all 5 frames and measures
**λ = -0.0244 ± 0.0023** (mean ± sample sd, range -0.0266…-0.0211). The same four LCD sides fitted at full
resolution (4608 px, manual corners) give **-0.0278 ± 0.0015**. The top + right sides alone at 4608 px give
**-0.0412 ± 0.0035**. Either way the gain in straightness over the default is small: the measured λ straightens the
LCD outline by 0.02–0.06 px RMS compared with -0.0365 (1–3 % at 1024 px, 3–7 % at 4608 px with four sides). Best estimate from this
unit: **λ ≈ -0.026, plausible range about -0.045…-0.021**. -0.0365 lies inside that range. This is weak evidence
for a slightly weaker barrel distortion, not proof that the constant is wrong.

## 1. Fetch

- Method: `GET /shot.jpg` (and `/debug.jpg`) on the unit's HTTP port (`http://<unit>.<tailnet>.ts.net/shot.jpg`)
  with `curl -o`, run from the task machine, so the bytes are exactly as sent. The committed files are those
  bytes (sha256 below).
- Image size: 4608x2592, the full-sensor mode of the imx708_wide. MCP `list_formats` (read-only, called in this
  run) reports: sensor `imx708_wide [4608x2592 10-bit RGGB]`, modes `SRGGB10_CSI2P` 1536x864 (crop
  (768,432)/3072x1728), 2304x1296 (crop (0,0)/4608x2592) and 4608x2592 (crop (0,0)/4608x2592).
  **Crop assumption:** ScalerCrop = (0,0)/4608x2592, hence `IMX708_WIDE.at(4608, 2592, None)` (cx 2304, cy 1296,
  f 1964.3 px, f_out 1865.6). Neither the frames nor /shot.jpg report a ScalerCrop. Exif: Make "Raspberry Pi",
  Model "imx708_wide", Software "rpicam-apps". Exposure is automatic (not locked).

| Frame | Fetched (UTC, request start) | Exif time (unit clock) | HTTP time | Bytes | sha256 |
|---|---|---|---|---|---|
| lens_am62p_01.jpg | 2026-12-20 03:25:58 | 2026:12:20 12:26:05 | 8.8 s | 642 828 | `7347eb2549a5f67b998c2f27c84e0f207c27f0247e8beff7beba7e6547204a62` |
| lens_am62p_02.jpg | 03:27:12 | 12:27:18 | 10.4 s | 642 224 | `423c85d7fcf2daf1bba30c26f102a7435c83496dbdd8269b60437d8d93fa4f0d` |
| lens_am62p_03.jpg | 03:28:28 | 12:28:34 | 9.4 s | 650 437 | `bce84ac1fad7bde05323229c133ae15c12b21d24a872c27c6993e0e728828d5c` |
| lens_am62p_04.jpg | 03:29:42 | 12:29:48 | 8.8 s | 640 914 | `20626f1e3a9b1b66e9420f8b0636b964335e5a99bda72217d8b0629e21c4b684` |
| lens_am62p_05.jpg | 03:30:56 | 12:31:02 | 10.2 s | 655 224 | `bebc68dc8a4de9552467393432ee69d201439f231fcaf956234ef3ae27779d9b` |
| /debug.jpg (not committed) | 03:31:06 | – | 58.0 s | 598 586 | `3665ae21c0c6c5e1a447af91a99db51fe92314949e298309b6685bbdef06407f` |

The frames are 74–76 s apart (start to start; 65 s pause after each download).

Scene: the room is dark and there is no glare. The whole AM62P LCD is in the frame, lower centre-right. It shows a
plain full-screen colour gradient (violet to olive) with no UI, so all four sides of the lit area are clean
edges. The camera did not move across the 5 frames: the stock detect quads agree to within about 20 px (the
right side wanders most; it is the dimmest edge).

/debug.jpg (the unit's own detection, corrected with the unit's λ): one green and yellow outline on the whole LCD,
numbered "1", with its four corner dots on the LCD corners. No false quad and no content quads.

## 2. Did lens::measure lock onto the LCD?

**Yes.** `screen::detect(frame, 0.05, Some(&lens))`, the call `measure_once` makes, returns the LCD outline on every
frame. Round 2 (corrected px at the round-1 λ), frame 01: (1456,887) (3228,957) (3030,2314) (1254,1786).
The overlay of frame 01 (stock quad in green, its edge points coloured by side) was checked by eye: the quad and
the points lie on the LCD's four edges. No input constraint was needed; the region-constrained run (B, `detect_in`
with a box around the LCD) gives the same λ within 0.001. The harness's "S" block repeats `measure` round by round
with the same code and gives exactly the same λ and RMS as `lens::measure` (compare the `A stock measure` and
`S round 2` lines in the log). This is how the RMS at -0.0365 on the **same** point set and the per-side values
below were obtained.

(The false green quad that docs/pi-board-check.md describes did not appear in this run. With other LCD content it
can: with a UI demo on the LCD, an earlier unmerged attempt at this item saw `screen::detect` pick a content region
inside the LCD and λ pin at the top of the search range. A plain full-screen image avoids that.)

## 3. Per-frame results

### 3.1 Stock `lens::measure` (headline; 1024 px = `MEASURE_SIZE`, all four LCD sides)

RMS is the distance of the edge points from straight lines, in full-size camera px, on the round-2 point set at
each λ. "Before" is `rms_px_before` as `measure` reports it (round 1 points at -0.0365).

| Frame | Edge points (top / right / bottom / left) | **λ measured** | RMS @ -0.0365 | RMS @ measured | RMS uncorrected | `rms_px_before` |
|---|---|---|---|---|---|---|
| 01 | 1156 (389 / 208 / 350 / 209) | **-0.0260** | 1.783 | 1.765 | 1.869 | 1.78 |
| 02 | 1035 (353 / 209 / 370 / 103) | **-0.0211** | 1.635 | 1.579 | 1.680 | 1.62 |
| 03 | 1087 (383 / 212 / 371 / 121) | **-0.0231** | 1.749 | 1.709 | 1.821 | 1.76 |
| 04 | 1078 (370 / 201 / 359 / 148) | **-0.0266** | 1.697 | 1.676 | 1.814 | 1.70 |
| 05 | 1039 (381 / 194 / 361 / 103) | **-0.0252** | 1.669 | 1.640 | 1.776 | 1.65 |

Edges used: all four LCD sides, points with t in 0.08…0.92 along each side, reach 0.612–0.626 focal lengths.

λ of each side alone (same points; `S side` lines):

| Frame | top | right | bottom | left |
|---|---|---|---|---|
| 01 | -0.0451 | +0.0179 | -0.0261 | +0.0177 |
| 02 | -0.0399 | +0.0012 | -0.0197 | -0.0071 |
| 03 | -0.0410 | -0.0123 | -0.0226 | +0.0413 |
| 04 | -0.0512 | +0.0053 | -0.0260 | +0.0265 |
| 05 | -0.0451 | +0.0267 | -0.0237 | +0.1050 (search limit) |

The long sides disagree with each other: the top (about 1840 px long) wants -0.040…-0.051, the bottom (about
1945 px) -0.020…-0.026. The short, nearly vertical sides (right about 1410 px, left about 960 px, and dimmer)
scatter around 0 and above and carry little weight. Leaving the top out moves λ towards 0 (to -0.0185…-0.0227).
Leaving any other side out moves it by ≤ 0.007, mostly towards the default.

### 3.2 Full-resolution cross-checks (4608 px, manual LCD corners)

At 1024 px one pixel is 4.5 camera px, so `measure`'s RMS floor is about 1.6 px. At 4608 px the same edges are
straight to about 0.4–0.6 px.

| Frame | C4608, all four sides: λ | RMS @ -0.0365 | RMS @ measured | RMS uncorrected | E4608, top + right (iterative trim): λ | RMS @ -0.0365 | RMS @ measured | RMS uncorrected |
|---|---|---|---|---|---|---|---|---|
| 01 | -0.0268 | 0.63 | 0.59 | 0.86 | -0.0443 | 0.418 | 0.404 | 0.720 |
| 02 | -0.0286 | 0.55 | 0.53 | 0.81 | -0.0453 | 0.384 | 0.358 | 0.796 |
| 03 | -0.0270 | 0.66 | 0.62 | 0.87 | -0.0374 | 0.424 | 0.423 | 0.702 |
| 04 | -0.0302 | 0.58 | 0.56 | 0.87 | -0.0406 | 0.425 | 0.420 | 0.770 |
| 05 | -0.0266 | 0.60 | 0.56 | 0.83 | -0.0385 | 0.433 | 0.432 | 0.704 |

C4608 uses 4 sides with 162–780 (right), 416–469 (left) and 1410–1670 (top, bottom) points each. Its per-side RMS
at -0.0365 → measured is: top 0.42–0.50 → 0.47–0.52, right 0.70–1.01 → 0.69–1.00, **bottom 0.53–0.68 → 0.39–0.56**,
left 0.70–1.16 → 0.69–1.15 px. The bottom is the side that pulls λ away from the default; the top gets slightly
worse. The right edge is dim and yields few points at 4608 px on frames 01, 02 and 04 (125–310 after trimming,
t within 0.36…0.75 only), so E4608 is in effect the top edge alone there (top alone at 4608 px: -0.0392…-0.0457).

## 4. Spread

SD is the sample standard deviation (n − 1) of the per-frame λ.

| Set | n | Mean λ | SD | Min | Max |
|---|---|---|---|---|---|
| **Stock `lens::measure`, 1024 px, 4 sides (headline)** | 5 | **-0.0244** | **0.0023** | -0.0266 | -0.0211 |
| C1024, manual corners, 4 sides | 5 | -0.0244 | 0.0015 | -0.0258 | -0.0221 |
| C4608, manual corners, 4 sides | 5 | -0.0278 | 0.0015 | -0.0302 | -0.0266 |
| D1024, top + right, single-pass trim | 5 | -0.0349 | 0.0030 | -0.0400 | -0.0323 |
| E1024, top + right, iterative trim | 5 | -0.0361 | 0.0054 | -0.0446 | -0.0315 |
| D4608, top + right, single-pass trim | 5 | -0.0400 | 0.0026 | -0.0429 | -0.0370 |
| E4608, top + right, iterative trim | 5 | -0.0412 | 0.0035 | -0.0453 | -0.0374 |
| E4608, top alone | 5 | -0.0420 | 0.0029 | -0.0457 | -0.0392 |

Reading the spread:
- The frame-to-frame SD (0.002–0.005) is **not** the uncertainty. The choice of edges moves λ by about 0.015:
  top + right gives about -0.035…-0.041, while all four sides give about -0.024…-0.028. Likely causes: the optical
  centre is not exactly at the frame centre, the panel is not perfectly planar or rectangular, or the lit edge sits
  at a slightly different depth behind the bezel on each side. Sides that reach only about 0.62 focal lengths from
  the axis cannot separate these. A fit of the optical centre would be needed.
- Straightness at the default λ compared with the measured one: 0.02–0.06 px RMS better at the measured λ with stock
  `measure` (1024 px), and 0.02–0.04 px in C4608. Both are 0.10–0.31 px better than uncorrected (λ = 0). On this
  rig, the default -0.0365 leaves at most about 0.06 px RMS of bow on the LCD's outline.
- Best estimate from this unit: **λ ≈ -0.026** (stock `measure` and C4608 agree within 0.004), **plausible range
  about -0.045…-0.021**. -0.0365 lies inside that range. Whether that counts as a material difference is for the doc
  item to decide, with the other units' results.
- Repeatability: an earlier fetch of the same scene on the same day (5 other frames, 00:47–01:02 UTC, not
  committed) gave -0.0228 ± 0.0026 with stock `measure` and -0.0269 ± 0.0007 with C4608. Both agree with this run
  within one SD.

## 5. Ran / not run

Ran (tailvision-am62p, 2026-12-20, 03:25–03:32 UTC):
1. MCP `list_formats` (read-only): sensor and modes, quoted in section 1.
2. Five raw `/shot.jpg` frames, saved byte-exact and committed as lens_am62p_01…05.jpg.
3. One `/debug.jpg`, inspected: a single outline "1" on the whole LCD, no false quad. It is not committed, to keep the
   fixtures to raw frames; its sha256 is above.
4. Host harness (a copy of the repo at this branch's base in `$TMPDIR`, with a `#[cfg(test)]` module; source below):
   stock `screen::detect`, `detect_all` and `lens::measure` (A); stock measure replayed round by round with
   same-point-set RMS and per-side λ (S); region-constrained `detect_in` (B); manual corners on all sides (C); manual
   corners on top + right with single-pass (D) and iterative (E) trimming, at 1024 and 4608 px. The overlay of the
   stock quad and its edge points on frame 01 was checked by eye.
5. On the work tree, with these fixtures added: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
   `cargo test`. No test reads these fixtures.

Not run:
- `calibrate_camera`: forbidden, never called. Of the unit's MCP tools only `list_formats` was called: no
  `take_screenshot`, `capture_debug`, tap, swipe or keys. /debug.jpg was used instead of capture_debug.
- No config change, install, restart or flash, and no ssh to the unit. The unit's stored `lens_lambda` and the
  installed binary's `--lens-lambda` were not read.
- ScalerCrop: not reported by /shot.jpg. It is assumed from the full-sensor 4608x2592 mode.
- The manual LCD corners in the harness (`LCD_CAM`, used by C, D and E) were read off a frame of the earlier fetch
  of the same scene and were not read again from these frames. The stock quads of both fetches agree within about
  20 px, and C1024 agrees with stock `measure` within 0.001 on every frame.
- No sub-pixel edge localisation and no fit of the optical centre (3-parameter fit). Both would be needed to settle
  the disagreement between top + right and all four sides. They are out of scope for a fit that uses
  lens::measure's own method.
- No straight edges outside the LCD were fitted (the room is dark; there are none to use).

## 6. Reproduce

```sh
mkdir -p "$TMPDIR/harness" && git archive HEAD | tar -x -C "$TMPDIR/harness"
cd "$TMPDIR/harness"
# save the source below as src/lens_harness.rs, then hook it into src/lens.rs of the COPY:
printf '\n#[cfg(test)]\n#[path = "lens_harness.rs"]\nmod harness;\n' >> src/lens.rs
mkdir -p "$TMPDIR/out"
LENS_FRAMES=<repo>/tests/fixtures LENS_OUT="$TMPDIR/out" \
  cargo test --release --bin tailvision lens::harness::harness -- --nocapture 2>&1 \
  | grep -E '^(==|A |B |C|D|E|S |   |SUMMARY)' | grep -v curve
```

In the output, the `A stock measure` and `S round 2` lines give the headline. The `SUMMARY` line covers C1024. The
`crops` test is only a helper for reading corners (`LENS_CROP=<jpg> LENS_PTS="x,y;…"`). The harness reads only
`lens_am62p_*.jpg` from `LENS_FRAMES`.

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

<details><summary>Run log (the harness output the tables come from, filtered as above)</summary>

```text
== lens_am62p_01.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1473,889) (3214,963) (3029,2300) (1265,1783)
A stock detect_all: (1466,891) (3195,963) (3044,2312) (1262,1783)
A stock measure: λ -0.0260: screen edges straight to 1.76 px RMS (1.78 px before, 1.87 px uncorrected; 1156 edge points)
S round 1: start λ -0.0365 quad (1473,889) (3214,963) (3029,2300) (1265,1783) reach 0.621 sides ["top:387", "right:205", "bottom:348", "left:211"] → λ -0.0271 rms 1.763 (at -0.0365 1.778, uncorrected 1.874) px
S round 2: start λ -0.0271 quad (1456,887) (3228,957) (3030,2314) (1254,1786) reach 0.623 sides ["top:389", "right:208", "bottom:350", "left:209"] → λ -0.0260 rms 1.765 (at -0.0365 1.783, uncorrected 1.869) px
   S side top    n= 389 λ alone -0.0451 rms -0.0365 1.633 / measured 1.663 / uncorrected 1.819 px
   S side right  n= 208 λ alone 0.0179 rms -0.0365 2.040 / measured 2.003 / uncorrected 1.947 px
   S side bottom n= 350 λ alone -0.0261 rms -0.0365 1.565 / measured 1.517 / uncorrected 1.789 px
   S side left   n= 209 λ alone 0.0177 rms -0.0365 2.091 / measured 2.058 / uncorrected 2.007 px
   S without top    λ -0.0213
   S without right  λ -0.0280
   S without bottom λ -0.0259
   S without left   λ -0.0279
B round 1: start λ -0.0365 quad (1469,891) (3202,968) (3044,2314) (1263,1785) reach 0.623 sides ["top:387", "right:207", "bottom:348", "left:211"] → λ -0.0266 rms 1.76 (at start 1.77, at -0.0365 1.77, uncorrected 1.86) px
B round 2: start λ -0.0266 quad (1455,887) (3221,961) (3046,2323) (1252,1792) reach 0.623 sides ["top:389", "right:208", "bottom:349", "left:210"] → λ -0.0261 rms 1.76 (at start 1.76, at -0.0365 1.78, uncorrected 1.86) px
   side top    n= 389 rms -0.0365 1.63 / measured 1.66 / uncorrected 1.82 px
   side right  n= 208 rms -0.0365 2.01 / measured 1.98 / uncorrected 1.92 px
   side bottom n= 349 rms -0.0365 1.57 / measured 1.52 / uncorrected 1.79 px
   side left   n= 210 rms -0.0365 2.09 / measured 2.05 / uncorrected 2.00 px
   without top    λ -0.0215
   without right  λ -0.0281
   without bottom λ -0.0259
   without left   λ -0.0280
E1024: top n=378 t 0.08..0.92 right n=186 t 0.35..0.92 | λ -0.0378 rms 1.574 px (at -0.0365 1.574, uncorrected 1.693) | λ(top) -0.0436 λ(right) -0.0078 | top rms -0.0365 1.525 meas 1.523 | right rms -0.0365 1.670 meas 1.674
E4608: top n=1297 t 0.08..0.83 right n=125 t 0.59..0.66 | λ -0.0443 rms 0.404 px (at -0.0365 0.418, uncorrected 0.720) | λ(top) -0.0444 λ(right) 0.1050 | top rms -0.0365 0.389 meas 0.372 | right rms -0.0365 0.646 meas 0.649
D1024: top n=392 right n=206 | λ(top+right) -0.0346 rms 1.764 px (at -0.0365 1.764, uncorrected 1.853) | λ(top) -0.0448 λ(right) 0.0113 | halves -0.0346 -0.0348
D4608: top n=1515 right n=162 | λ(top+right) -0.0396 rms 0.561 px (at -0.0365 0.562, uncorrected 0.780) | λ(top) -0.0399 λ(right) 0.1050 | halves -0.0394 -0.0399
C1024 round 1: start λ -0.0365 reach 0.623 sides ["top:392", "right:206", "bottom:349", "left:213"] → λ -0.0266 rms 1.76 (at start 1.78, at -0.0365 1.78, uncorrected 1.87) px
C1024 round 2: start λ -0.0266 reach 0.623 sides ["top:392", "right:209", "bottom:350", "left:212"] → λ -0.0258 rms 1.77 (at start 1.77, at -0.0365 1.79, uncorrected 1.88) px
   side top    n= 392 rms -0.0365 1.63 / measured 1.66 / uncorrected 1.82 px
   side right  n= 209 rms -0.0365 2.06 / measured 2.02 / uncorrected 1.97 px
   side bottom n= 350 rms -0.0365 1.57 / measured 1.52 / uncorrected 1.79 px
   side left   n= 212 rms -0.0365 2.13 / measured 2.09 / uncorrected 2.03 px
   without top    λ -0.0210
   without right  λ -0.0278
   without bottom λ -0.0249
   without left   λ -0.0279
C4608 round 1: start λ -0.0365 reach 0.589 sides ["top:1515", "right:162", "bottom:1551", "left:417"] → λ -0.0283 rms 0.60 (at start 0.63, at -0.0365 0.63, uncorrected 0.89) px
C4608 round 2: start λ -0.0283 reach 0.589 sides ["top:1519", "right:162", "bottom:1551", "left:416"] → λ -0.0268 rms 0.59 (at start 0.59, at -0.0365 0.63, uncorrected 0.86) px
   side top    n=1519 rms -0.0365 0.50 / measured 0.52 / uncorrected 0.75 px
   side right  n= 162 rms -0.0365 1.01 / measured 1.00 / uncorrected 0.98 px
   side bottom n=1551 rms -0.0365 0.68 / measured 0.56 / uncorrected 0.99 px
   side left   n= 416 rms -0.0365 0.70 / measured 0.69 / uncorrected 0.67 px
   without top    λ -0.0246
   without right  λ -0.0268
   without bottom λ -0.0374
   without left   λ -0.0269
== lens_am62p_02.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1465,890) (3238,960) (3020,2303) (1258,1783)
A stock detect_all: (1459,888) (3213,962) (3043,2314) (1257,1786)
A stock measure: λ -0.0211: screen edges straight to 1.58 px RMS (1.62 px before, 1.68 px uncorrected; 1035 edge points)
S round 1: start λ -0.0365 quad (1465,890) (3238,960) (3020,2303) (1258,1783) reach 0.623 sides ["top:353", "right:207", "bottom:364", "left:102"] → λ -0.0223 rms 1.572 (at -0.0365 1.618, uncorrected 1.678) px
S round 2: start λ -0.0223 quad (1451,880) (3218,957) (3051,2325) (1244,1793) reach 0.624 sides ["top:353", "right:209", "bottom:370", "left:103"] → λ -0.0211 rms 1.579 (at -0.0365 1.635, uncorrected 1.680) px
   S side top    n= 353 λ alone -0.0399 rms -0.0365 1.547 / measured 1.577 / uncorrected 1.680 px
   S side right  n= 209 λ alone 0.0012 rms -0.0365 1.809 / measured 1.772 / uncorrected 1.752 px
   S side bottom n= 370 λ alone -0.0197 rms -0.0365 1.628 / measured 1.471 / uncorrected 1.677 px
   S side left   n= 103 λ alone -0.0071 rms -0.0365 1.579 / measured 1.544 / uncorrected 1.537 px
   S without top    λ -0.0185
   S without right  λ -0.0220
   S without bottom λ -0.0274
   S without left   λ -0.0215
B round 1: start λ -0.0365 quad (1460,890) (3210,965) (3044,2318) (1259,1788) reach 0.626 sides ["top:354", "right:209", "bottom:370", "left:102"] → λ -0.0220 rms 1.57 (at start 1.62, at -0.0365 1.62, uncorrected 1.68) px
B round 2: start λ -0.0220 quad (1445,881) (3226,960) (3056,2335) (1242,1797) reach 0.628 sides ["top:354", "right:212", "bottom:371", "left:104"] → λ -0.0214 rms 1.59 (at start 1.59, at -0.0365 1.64, uncorrected 1.69) px
   side top    n= 354 rms -0.0365 1.55 / measured 1.58 / uncorrected 1.69 px
   side right  n= 212 rms -0.0365 1.81 / measured 1.78 / uncorrected 1.76 px
   side bottom n= 371 rms -0.0365 1.63 / measured 1.47 / uncorrected 1.68 px
   side left   n= 104 rms -0.0365 1.62 / measured 1.59 / uncorrected 1.58 px
   without top    λ -0.0187
   without right  λ -0.0222
   without bottom λ -0.0283
   without left   λ -0.0217
E1024: top n=348 t 0.08..0.89 right n=201 t 0.35..0.92 | λ -0.0322 rms 1.557 px (at -0.0365 1.558, uncorrected 1.631) | λ(top) -0.0399 λ(right) -0.0059 | top rms -0.0365 1.471 meas 1.476 | right rms -0.0365 1.699 meas 1.689
E4608: top n=1430 t 0.08..0.89 right n=210 t 0.36..0.66 | λ -0.0453 rms 0.358 px (at -0.0365 0.384, uncorrected 0.796) | λ(top) -0.0457 λ(right) 0.0403 | top rms -0.0365 0.364 meas 0.329 | right rms -0.0365 0.499 meas 0.513
D1024: top n=357 right n=207 | λ(top+right) -0.0323 rms 1.643 px (at -0.0365 1.644, uncorrected 1.714) | λ(top) -0.0412 λ(right) -0.0007 | halves -0.0375 -0.0273
D4608: top n=1601 right n=261 | λ(top+right) -0.0429 rms 0.475 px (at -0.0365 0.486, uncorrected 0.823) | λ(top) -0.0438 λ(right) 0.0849 | halves -0.0429 -0.0429
C1024 round 1: start λ -0.0365 reach 0.623 sides ["top:357", "right:207", "bottom:374", "left:104"] → λ -0.0226 rms 1.58 (at start 1.63, at -0.0365 1.63, uncorrected 1.70) px
C1024 round 2: start λ -0.0226 reach 0.623 sides ["top:357", "right:208", "bottom:374", "left:104"] → λ -0.0221 rms 1.59 (at start 1.59, at -0.0365 1.64, uncorrected 1.70) px
   side top    n= 357 rms -0.0365 1.56 / measured 1.59 / uncorrected 1.70 px
   side right  n= 208 rms -0.0365 1.81 / measured 1.78 / uncorrected 1.76 px
   side bottom n= 374 rms -0.0365 1.63 / measured 1.48 / uncorrected 1.70 px
   side left   n= 104 rms -0.0365 1.60 / measured 1.57 / uncorrected 1.57 px
   without top    λ -0.0193
   without right  λ -0.0229
   without bottom λ -0.0295
   without left   λ -0.0222
C4608 round 1: start λ -0.0365 reach 0.590 sides ["top:1601", "right:261", "bottom:1405", "left:469"] → λ -0.0299 rms 0.53 (at start 0.55, at -0.0365 0.55, uncorrected 0.83) px
C4608 round 2: start λ -0.0299 reach 0.590 sides ["top:1626", "right:257", "bottom:1410", "left:469"] → λ -0.0286 rms 0.53 (at start 0.53, at -0.0365 0.55, uncorrected 0.81) px
   side top    n=1626 rms -0.0365 0.45 / measured 0.50 / uncorrected 0.84 px
   side right  n= 257 rms -0.0365 0.70 / measured 0.69 / uncorrected 0.65 px
   side bottom n=1410 rms -0.0365 0.53 / measured 0.39 / uncorrected 0.82 px
   side left   n= 469 rms -0.0365 0.80 / measured 0.79 / uncorrected 0.76 px
   without top    λ -0.0237
   without right  λ -0.0288
   without bottom λ -0.0409
   without left   λ -0.0288
== lens_am62p_03.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1463,887) (3223,959) (3037,2308) (1253,1786)
A stock detect_all: (1457,888) (3207,959) (3051,2315) (1255,1787)
A stock measure: λ -0.0231: screen edges straight to 1.71 px RMS (1.76 px before, 1.82 px uncorrected; 1087 edge points)
S round 1: start λ -0.0365 quad (1463,887) (3223,959) (3037,2308) (1253,1786) reach 0.624 sides ["top:387", "right:210", "bottom:370", "left:122"] → λ -0.0233 rms 1.721 (at -0.0365 1.759, uncorrected 1.835) px
S round 2: start λ -0.0233 quad (1448,880) (3223,957) (3051,2329) (1242,1793) reach 0.626 sides ["top:383", "right:212", "bottom:371", "left:121"] → λ -0.0231 rms 1.709 (at -0.0365 1.749, uncorrected 1.821) px
   S side top    n= 383 λ alone -0.0410 rms -0.0365 1.640 / measured 1.669 / uncorrected 1.794 px
   S side right  n= 212 λ alone -0.0123 rms -0.0365 1.789 / measured 1.766 / uncorrected 1.767 px
   S side bottom n= 371 λ alone -0.0226 rms -0.0365 1.599 / measured 1.489 / uncorrected 1.755 px
   S side left   n= 121 λ alone 0.0413 rms -0.0365 2.353 / measured 2.271 / uncorrected 2.165 px
   S without top    λ -0.0198
   S without right  λ -0.0235
   S without bottom λ -0.0246
   S without left   λ -0.0249
B round 1: start λ -0.0365 quad (1458,888) (3209,965) (3051,2323) (1255,1789) reach 0.628 sides ["top:383", "right:213", "bottom:373", "left:122"] → λ -0.0244 rms 1.72 (at start 1.75, at -0.0365 1.75, uncorrected 1.84) px
B round 2: start λ -0.0244 quad (1447,883) (3231,957) (3058,2336) (1240,1797) reach 0.628 sides ["top:386", "right:213", "bottom:373", "left:122"] → λ -0.0235 rms 1.72 (at start 1.72, at -0.0365 1.76, uncorrected 1.84) px
   side top    n= 386 rms -0.0365 1.65 / measured 1.67 / uncorrected 1.80 px
   side right  n= 213 rms -0.0365 1.78 / measured 1.76 / uncorrected 1.76 px
   side bottom n= 373 rms -0.0365 1.60 / measured 1.50 / uncorrected 1.79 px
   side left   n= 122 rms -0.0365 2.42 / measured 2.33 / uncorrected 2.22 px
   without top    λ -0.0205
   without right  λ -0.0240
   without bottom λ -0.0237
   without left   λ -0.0255
E1024: top n=371 t 0.08..0.92 right n=194 t 0.32..0.92 | λ -0.0315 rms 1.534 px (at -0.0365 1.536, uncorrected 1.619) | λ(top) -0.0374 λ(right) -0.0078 | top rms -0.0365 1.524 meas 1.528 | right rms -0.0365 1.558 meas 1.544
E4608: top n=1394 t 0.08..0.87 right n=583 t 0.16..0.73 | λ -0.0374 rms 0.423 px (at -0.0365 0.424, uncorrected 0.702) | λ(top) -0.0392 λ(right) -0.0290 | top rms -0.0365 0.346 meas 0.345 | right rms -0.0365 0.567 meas 0.568
D1024: top n=386 right n=210 | λ(top+right) -0.0340 rms 1.698 px (at -0.0365 1.699, uncorrected 1.788) | λ(top) -0.0409 λ(right) -0.0093 | halves -0.0379 -0.0304
D4608: top n=1610 right n=713 | λ(top+right) -0.0370 rms 0.580 px (at -0.0365 0.580, uncorrected 0.803) | λ(top) -0.0412 λ(right) -0.0191 | halves -0.0374 -0.0368
C1024 round 1: start λ -0.0365 reach 0.624 sides ["top:386", "right:210", "bottom:373", "left:121"] → λ -0.0246 rms 1.71 (at start 1.74, at -0.0365 1.74, uncorrected 1.84) px
C1024 round 2: start λ -0.0246 reach 0.624 sides ["top:386", "right:210", "bottom:375", "left:121"] → λ -0.0240 rms 1.71 (at start 1.71, at -0.0365 1.75, uncorrected 1.84) px
   side top    n= 386 rms -0.0365 1.64 / measured 1.67 / uncorrected 1.80 px
   side right  n= 210 rms -0.0365 1.79 / measured 1.77 / uncorrected 1.76 px
   side bottom n= 375 rms -0.0365 1.61 / measured 1.52 / uncorrected 1.81 px
   side left   n= 121 rms -0.0365 2.32 / measured 2.24 / uncorrected 2.14 px
   without top    λ -0.0211
   without right  λ -0.0246
   without bottom λ -0.0251
   without left   λ -0.0258
C4608 round 1: start λ -0.0365 reach 0.592 sides ["top:1610", "right:713", "bottom:1495", "left:435"] → λ -0.0285 rms 0.63 (at start 0.65, at -0.0365 0.65, uncorrected 0.90) px
C4608 round 2: start λ -0.0285 reach 0.592 sides ["top:1620", "right:717", "bottom:1505", "left:433"] → λ -0.0270 rms 0.62 (at start 0.62, at -0.0365 0.66, uncorrected 0.87) px
   side top    n=1620 rms -0.0365 0.45 / measured 0.49 / uncorrected 0.78 px
   side right  n= 717 rms -0.0365 0.82 / measured 0.79 / uncorrected 0.81 px
   side bottom n=1505 rms -0.0365 0.56 / measured 0.40 / uncorrected 0.91 px
   side left   n= 433 rms -0.0365 1.16 / measured 1.15 / uncorrected 1.13 px
   without top    λ -0.0240
   without right  λ -0.0274
   without bottom λ -0.0346
   without left   λ -0.0271
== lens_am62p_04.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1464,889) (3204,965) (3035,2308) (1262,1781)
A stock detect_all: (1462,890) (3205,962) (3045,2312) (1259,1786)
A stock measure: λ -0.0266: screen edges straight to 1.68 px RMS (1.70 px before, 1.81 px uncorrected; 1078 edge points)
S round 1: start λ -0.0365 quad (1464,889) (3204,965) (3035,2308) (1262,1781) reach 0.612 sides ["top:370", "right:201", "bottom:359", "left:147"] → λ -0.0272 rms 1.678 (at -0.0365 1.696, uncorrected 1.822) px
S round 2: start λ -0.0272 quad (1455,883) (3211,959) (3042,2316) (1249,1789) reach 0.612 sides ["top:370", "right:201", "bottom:359", "left:148"] → λ -0.0266 rms 1.676 (at -0.0365 1.697, uncorrected 1.814) px
   S side top    n= 370 λ alone -0.0512 rms -0.0365 1.627 / measured 1.660 / uncorrected 1.822 px
   S side right  n= 201 λ alone 0.0053 rms -0.0365 1.921 / measured 1.894 / uncorrected 1.858 px
   S side bottom n= 359 λ alone -0.0260 rms -0.0365 1.528 / measured 1.467 / uncorrected 1.801 px
   S side left   n= 148 λ alone 0.0265 rms -0.0365 1.919 / measured 1.867 / uncorrected 1.769 px
   S without top    λ -0.0227
   S without right  λ -0.0279
   S without bottom λ -0.0286
   S without left   λ -0.0284
B round 1: start λ -0.0365 quad (1462,891) (3206,965) (3045,2317) (1260,1787) reach 0.612 sides ["top:371", "right:201", "bottom:362", "left:147"] → λ -0.0264 rms 1.68 (at start 1.70, at -0.0365 1.70, uncorrected 1.82) px
B round 2: start λ -0.0264 quad (1454,886) (3218,961) (3054,2327) (1248,1794) reach 0.612 sides ["top:370", "right:201", "bottom:361", "left:148"] → λ -0.0256 rms 1.67 (at start 1.67, at -0.0365 1.70, uncorrected 1.81) px
   side top    n= 370 rms -0.0365 1.63 / measured 1.66 / uncorrected 1.82 px
   side right  n= 201 rms -0.0365 1.92 / measured 1.89 / uncorrected 1.86 px
   side bottom n= 361 rms -0.0365 1.54 / measured 1.46 / uncorrected 1.78 px
   side left   n= 148 rms -0.0365 1.92 / measured 1.86 / uncorrected 1.76 px
   without top    λ -0.0217
   without right  λ -0.0269
   without bottom λ -0.0285
   without left   λ -0.0273
E1024: top n=357 t 0.08..0.89 right n=180 t 0.32..0.89 | λ -0.0446 rms 1.505 px (at -0.0365 1.510, uncorrected 1.649) | λ(top) -0.0498 λ(right) -0.0212 | top rms -0.0365 1.497 meas 1.482 | right rms -0.0365 1.536 meas 1.549
E4608: top n=1476 t 0.08..0.92 right n=310 t 0.39..0.75 | λ -0.0406 rms 0.420 px (at -0.0365 0.425, uncorrected 0.770) | λ(top) -0.0410 λ(right) -0.0077 | top rms -0.0365 0.367 meas 0.358 | right rms -0.0365 0.633 meas 0.636
D1024: top n=373 right n=201 | λ(top+right) -0.0400 rms 1.732 px (at -0.0365 1.733, uncorrected 1.838) | λ(top) -0.0516 λ(right) 0.0053 | halves -0.0364 -0.0436
D4608: top n=1665 right n=373 | λ(top+right) -0.0424 rms 0.547 px (at -0.0365 0.555, uncorrected 0.876) | λ(top) -0.0429 λ(right) 0.0078 | halves -0.0424 -0.0424
C1024 round 1: start λ -0.0365 reach 0.612 sides ["top:373", "right:201", "bottom:364", "left:147"] → λ -0.0261 rms 1.68 (at start 1.70, at -0.0365 1.70, uncorrected 1.82) px
C1024 round 2: start λ -0.0261 reach 0.612 sides ["top:373", "right:201", "bottom:363", "left:147"] → λ -0.0254 rms 1.67 (at start 1.67, at -0.0365 1.70, uncorrected 1.81) px
   side top    n= 373 rms -0.0365 1.62 / measured 1.66 / uncorrected 1.83 px
   side right  n= 201 rms -0.0365 1.92 / measured 1.89 / uncorrected 1.86 px
   side bottom n= 363 rms -0.0365 1.54 / measured 1.46 / uncorrected 1.78 px
   side left   n= 147 rms -0.0365 1.93 / measured 1.86 / uncorrected 1.76 px
   without top    λ -0.0213
   without right  λ -0.0266
   without bottom λ -0.0289
   without left   λ -0.0273
C4608 round 1: start λ -0.0365 reach 0.590 sides ["top:1665", "right:373", "bottom:1435", "left:454"] → λ -0.0313 rms 0.56 (at start 0.58, at -0.0365 0.58, uncorrected 0.89) px
C4608 round 2: start λ -0.0313 reach 0.590 sides ["top:1670", "right:373", "bottom:1429", "left:452"] → λ -0.0302 rms 0.56 (at start 0.56, at -0.0365 0.58, uncorrected 0.87) px
   side top    n=1670 rms -0.0365 0.46 / measured 0.50 / uncorrected 0.87 px
   side right  n= 373 rms -0.0365 0.86 / measured 0.86 / uncorrected 0.84 px
   side bottom n=1429 rms -0.0365 0.53 / measured 0.44 / uncorrected 0.92 px
   side left   n= 452 rms -0.0365 0.78 / measured 0.78 / uncorrected 0.76 px
   without top    λ -0.0260
   without right  λ -0.0303
   without bottom λ -0.0407
   without left   λ -0.0303
== lens_am62p_05.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1462,889) (3233,961) (3034,2307) (1255,1785)
A stock detect_all: (1459,887) (3213,963) (3024,2311) (1255,1786)
A stock measure: λ -0.0252: screen edges straight to 1.64 px RMS (1.65 px before, 1.78 px uncorrected; 1039 edge points)
S round 1: start λ -0.0365 quad (1462,889) (3233,961) (3034,2307) (1255,1785) reach 0.624 sides ["top:384", "right:190", "bottom:360", "left:103"] → λ -0.0270 rms 1.632 (at -0.0365 1.652, uncorrected 1.789) px
S round 2: start λ -0.0270 quad (1449,884) (3238,954) (3043,2320) (1251,1793) reach 0.624 sides ["top:381", "right:194", "bottom:361", "left:103"] → λ -0.0252 rms 1.640 (at -0.0365 1.669, uncorrected 1.776) px
   S side top    n= 381 λ alone -0.0451 rms -0.0365 1.635 / measured 1.668 / uncorrected 1.822 px
   S side right  n= 194 λ alone 0.0267 rms -0.0365 2.021 / measured 1.980 / uncorrected 1.917 px
   S side bottom n= 361 λ alone -0.0237 rms -0.0365 1.542 / measured 1.448 / uncorrected 1.742 px
   S side left   n= 103 λ alone 0.1050 rms -0.0365 1.476 / measured 1.456 / uncorrected 1.416 px
   S without top    λ -0.0214
   S without right  λ -0.0269
   S without bottom λ -0.0315
   S without left   λ -0.0256
B round 1: start λ -0.0365 quad (1463,890) (3211,963) (3049,2322) (1256,1788) reach 0.628 sides ["top:377", "right:193", "bottom:364", "left:103"] → λ -0.0257 rms 1.62 (at start 1.65, at -0.0365 1.65, uncorrected 1.77) px
B round 2: start λ -0.0257 quad (1454,884) (3228,958) (3055,2332) (1243,1796) reach 0.628 sides ["top:378", "right:196", "bottom:366", "left:104"] → λ -0.0248 rms 1.64 (at start 1.64, at -0.0365 1.67, uncorrected 1.78) px
   side top    n= 378 rms -0.0365 1.64 / measured 1.67 / uncorrected 1.83 px
   side right  n= 196 rms -0.0365 2.01 / measured 1.97 / uncorrected 1.91 px
   side bottom n= 366 rms -0.0365 1.56 / measured 1.45 / uncorrected 1.74 px
   side left   n= 104 rms -0.0365 1.47 / measured 1.45 / uncorrected 1.41 px
   without top    λ -0.0210
   without right  λ -0.0264
   without bottom λ -0.0322
   without left   λ -0.0251
E1024: top n=359 t 0.08..0.92 right n=164 t 0.36..0.92 | λ -0.0342 rms 1.505 px (at -0.0365 1.505, uncorrected 1.604) | λ(top) -0.0404 λ(right) 0.0000 | top rms -0.0365 1.493 meas 1.495 | right rms -0.0365 1.531 meas 1.524
E4608: top n=1413 t 0.08..0.87 right n=649 t 0.18..0.76 | λ -0.0385 rms 0.432 px (at -0.0365 0.433, uncorrected 0.704) | λ(top) -0.0399 λ(right) -0.0326 | top rms -0.0365 0.356 meas 0.352 | right rms -0.0365 0.565 meas 0.567
D1024: top n=380 right n=190 | λ(top+right) -0.0336 rms 1.758 px (at -0.0365 1.759, uncorrected 1.839) | λ(top) -0.0445 λ(right) 0.0236 | halves -0.0333 -0.0339
D4608: top n=1557 right n=781 | λ(top+right) -0.0383 rms 0.568 px (at -0.0365 0.569, uncorrected 0.800) | λ(top) -0.0420 λ(right) -0.0262 | halves -0.0379 -0.0386
C1024 round 1: start λ -0.0365 reach 0.624 sides ["top:380", "right:190", "bottom:365", "left:105"] → λ -0.0254 rms 1.62 (at start 1.65, at -0.0365 1.65, uncorrected 1.77) px
C1024 round 2: start λ -0.0254 reach 0.624 sides ["top:380", "right:193", "bottom:367", "left:105"] → λ -0.0245 rms 1.64 (at start 1.64, at -0.0365 1.68, uncorrected 1.78) px
   side top    n= 380 rms -0.0365 1.65 / measured 1.68 / uncorrected 1.83 px
   side right  n= 193 rms -0.0365 2.03 / measured 1.98 / uncorrected 1.92 px
   side bottom n= 367 rms -0.0365 1.56 / measured 1.45 / uncorrected 1.75 px
   side left   n= 105 rms -0.0365 1.46 / measured 1.44 / uncorrected 1.41 px
   without top    λ -0.0209
   without right  λ -0.0261
   without bottom λ -0.0308
   without left   λ -0.0248
C4608 round 1: start λ -0.0365 reach 0.591 sides ["top:1557", "right:781", "bottom:1513", "left:431"] → λ -0.0279 rms 0.56 (at start 0.60, at -0.0365 0.60, uncorrected 0.86) px
C4608 round 2: start λ -0.0279 reach 0.591 sides ["top:1551", "right:780", "bottom:1512", "left:429"] → λ -0.0266 rms 0.56 (at start 0.56, at -0.0365 0.60, uncorrected 0.83) px
   side top    n=1551 rms -0.0365 0.42 / measured 0.47 / uncorrected 0.76 px
   side right  n= 780 rms -0.0365 0.79 / measured 0.77 / uncorrected 0.81 px
   side bottom n=1512 rms -0.0365 0.58 / measured 0.39 / uncorrected 0.93 px
   side left   n= 429 rms -0.0365 0.82 / measured 0.81 / uncorrected 0.79 px
   without top    λ -0.0239
   without right  λ -0.0268
   without bottom λ -0.0353
   without left   λ -0.0267
SUMMARY n=5 mean -0.0243 sd 0.0015 min -0.0258 max -0.0221
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 513 filtered out; finished in 48.59s
```

</details>
