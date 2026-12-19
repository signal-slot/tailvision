# Lens λ on tailvision-am62p (Camera Module 3 Wide, AM62P LCD in view)

Item `lens-am62p` of plan #556. Raw frames: `tests/fixtures/lens_am62p_01.jpg` … `_05.jpg`.
Default under test: `IMX708_WIDE.lambda = -0.0365` (src/lens.rs, fitted to the datasheet's 102° FOV only).

**Result in one line:** stock `lens::measure` does **not** measure this rig. On every frame it locks onto a
wrong quad: a sub-region of the LCD content, or the large false quad over the desk. Its λ then pins at the
top of its search range (+0.105…+0.110), or it bails. On the LCD's own edges, with hand-picked corners, only
the **top and right** sides are clean. They give **λ = -0.0085 ± 0.0055** (mean ± sd over 5 frames, range
-0.0174…-0.0024) at lens::measure's resolution. The two sides disagree with each other (top alone ≈ -0.033,
right alone ≈ +0.008). The improvement over the default is ≤ 0.2 px RMS. So this unit says "weaker barrel
than -0.0365, probably", and the uncertainty is about ±0.03, not the frame-to-frame ±0.006. Treat it as
weak evidence, not as a replacement constant.

## 1. Fetch

- Method: `GET http://tailvision-am62p.example-tailnet.ts.net/shot.jpg` (and `/debug.jpg`), run from the task
  machine over the tailnet. No key was needed: the unit classifies tailnet peers as `Client::Tailnet`.
  The bytes were saved exactly as sent (`curl -o`). Nothing else was called on the unit. The only MCP
  call was `list_formats` (read-only).
- Unit: Raspberry Pi with `imx708_wide`, up 51 days. Nothing was changed on it.
- Sensor modes (`list_formats`): `SRGGB10_CSI2P` 1536x864 (crop (768,432)/3072x1728), 2304x1296 (crop
  (0,0)/4608x2592), 4608x2592 (crop (0,0)/4608x2592). /shot.jpg is 4608x2592, so it is the full-sensor mode.
  **Crop assumption:** ScalerCrop = (0,0)/4608x2592, so `IMX708_WIDE.at(4608, 2592, None)` (cx 2304,
  cy 1296, f 1964.3 px). The frames carry no ScalerCrop of their own. Exif: Make "Raspberry Pi", Model
  "imx708_wide", Software "rpicam-apps", exposure 0.059994 s, ISO 264–277 (auto exposure, not locked).

| Frame | Fetched (UTC) | Exif time (unit, JST) | HTTP time | Bytes | sha256 |
|---|---|---|---|---|---|
| lens_am62p_01.jpg | 2026-12-19 15:56:22 | 2026:12:20 00:56:26 | 6.9 s | 831 146 | `334a5827f27287315f84926d1253a8f0d801e25c74ca2386b1db507190f466d7` |
| lens_am62p_02.jpg | 15:57:29 | 00:57:33 | 8.3 s | 815 260 | `4bb086bc11f4d15d5b97c3d87d2f47e656685c3a0dd0139593a92040904a0efd` |
| lens_am62p_03.jpg | 15:58:38 | 00:58:41 | 6.6 s | 839 786 | `2472d4e675eadc848d90ee09ba10900e8b2e8ee8641e361b3de7d1299324e7d9` |
| lens_am62p_04.jpg | 15:59:44 | 00:59:49 | 7.2 s | 874 952 | `f41708169e6cca7535636c4096373103af91f6251c4d07b7ad8b11c3d67d6736` |
| lens_am62p_05.jpg | 16:00:51 | 01:00:56 | 7.4 s | 829 158 | `7a0b76e6e18fb04e36ad9f616164d44d7769edf1fb880f4cbf8407d3b0b36154` |
| /debug.jpg (not committed) | 16:00:59 | – | 161.7 s | 913 184 | `6abd72ff5fe957bb320d62c833bf1d32c3a12fff9ba29b66d0dba9412e32bc04` |

Scene: the whole AM62P LCD is now inside the frame, lower centre-right. The corners of the lit area in
camera px are TL (1385,865), TR (3270,933), BR (3100,2372), BL (1162,1992). That differs from
docs/pi-board-check.md, where BR fell below the frame. The LCD shows the Slint "Shader Effects" demo
(animated). A large white glare disc (a lamp reflection) sits on its upper-left half. The LCD sits in a
black 3D-printed case, with cables and a board in front of its left edge.

/debug.jpg (the unit's own detection, lens-corrected with -0.0365): a yellow outline "1" around the LCD,
plus the green default pick, a false quad over the desk and cables whose corners read off the image are roughly
(1560,20) (4220,700) (3740,2580) (1072,1920) in corrected px. The same picture as docs/pi-board-check.md.

## 2. Did lens::measure lock onto the LCD?

**No.** `screen::detect(frame, 0.05, Some(&lens))` is the call `measure_once` makes, and it returned these
quads (corrected px):

| Frame | Stock detect quad | Stock `lens::measure` |
|---|---|---|
| 01 | (1476,883) (3192,1142) (2967,2213) (1290,1796): a content sub-region inside the LCD | **error**: "the screen is too small in the frame to measure the lens" (reach < 0.6) |
| 02 | (0,10) (3333,84) (3037,2532) (584,2530): the false desk quad | λ **0.1050**, 27.28 px RMS (25.18 before, 30.16 uncorrected; 2273 pts) |
| 03 | (0,6) (3326,91) (3032,2531) (588,2537): the false desk quad | λ **0.1050**, 27.88 px RMS (25.29 before, 30.38 uncorrected; 2425 pts) |
| 04 | (1451,878) (3222,950) (3062,2313) (1249,1796): a content sub-region | λ **0.1100**, 27.57 px RMS (18.41 before, 31.17 uncorrected; 2600 pts) |
| 05 | (1446,877) (3224,948) (3063,2332) (1252,1797): a content sub-region | λ **0.1100**, 25.55 px RMS (18.52 before, 28.94 uncorrected; 2621 pts) |

The stock λ values are meaningless. They sit at the edge of the grid (-0.30…+0.10, then ±0.005 golden
section), and the RMS is 18–28 px, so the "edges" are not straight lines.

How the input was constrained (all in the throwaway harness; the lens geometry is untouched because the
full 4608x2592 frame and `IMX708_WIDE.at(4608, 2592, None)` are always used, never a crop):

- **B: `screen::detect_in(frame, [950,650,3650,2592], lens)`**, a region box around the LCD, two rounds
  like `measure`. It locks onto the **outer black case** (bezel and frame edge), not the LCD active area.
  Round 1 hits the grid edge (λ 0.105, RMS 21–26 px). Round 2 gives λ +0.0135, -0.0089, +0.0458, -0.0020,
  -0.0016 at RMS 4.3–10.9 px. The left side is 8–22 px RMS (cables), and the "bottom" is the case's bottom
  edge. **Rejected.**
- **C: manual corners (the camera-px LCD corners above, mapped with `lens.undistort`), all four sides,
  two rounds.** The bottom (dark content against the black bezel, so no LCD edge; the points land on the
  case and on a content card) and the left (cables) are 19–44 px RMS. Every frame pins at λ 0.110.
  **Rejected.**
- **D/E: manual corners, top + right only.** These are the only two sides whose points lie on one straight
  edge. D uses `measure`'s single-pass `trim_outliers`. E trims iteratively (drop points beyond
  max(2.5 × median |r|, 0.5 px), 6 passes, re-trim at the fitted λ, 3 rounds). E is the result reported
  below. Overlays were checked by eye: the red top points lie on the LCD's top edge, and the green right
  points lie on its right edge. Both are drawn back into camera px through `Lens::distort`.

## 3. Per-frame results (E, top + right, manual LCD corners)

RMS is the distance of the edge points from straight lines, in full-size camera px, on the **same** point
set at each λ. "1024" is lens::measure's own resolution (`MEASURE_SIZE`, k = 0.222). "4608" is the same
edge gathering at full resolution, as a cross-check.

| Frame | Res | Edge points (top / right) | Side span t (top; right) | **λ measured** | RMS @ -0.0365 | RMS @ measured | RMS uncorrected | λ top alone | λ right alone |
|---|---|---|---|---|---|---|---|---|---|
| 01 | 1024 | 335 / 238 | 0.08–0.90; 0.08–0.92 | **-0.0073** | 1.606 | 1.469 | 1.478 | -0.0305 | +0.0097 |
| 02 | 1024 | 337 / 230 | 0.08–0.92; 0.09–0.92 | **-0.0174** | 1.531 | 1.472 | 1.519 | -0.0415 | +0.0036 |
| 03 | 1024 | 330 / 259 | 0.08–0.92; 0.08–0.92 | **-0.0081** | 1.651 | 1.516 | 1.527 | -0.0303 | +0.0048 |
| 04 | 1024 | 326 / 247 | 0.08–0.92; 0.08–0.92 | **-0.0024** | 1.738 | 1.554 | 1.555 | -0.0344 | +0.0174 |
| 05 | 1024 | 325 / 252 | 0.08–0.92; 0.08–0.92 | **-0.0075** | 1.633 | 1.489 | 1.499 | -0.0274 | +0.0050 |
| 01 | 4608 | 1634 / 734 | 0.10–0.53; 0.41–0.92 | -0.0186 | 1.218 | 1.212 | 1.218 | -0.0299 | -0.0104 |
| 02 | 4608 | 1646 / 509 | 0.08–0.54; 0.20–0.82 | +0.0546 | 1.561 | 1.292 | 1.392 | +0.0115 | +0.0765 |
| 03 | 4608 | 1590 / 615 | 0.08–0.53; 0.20–0.90 | +0.0787 | 1.757 | 1.121 | 1.444 | +0.0749 | +0.0796 |
| 04 | 4608 | 1995 / 859 | 0.08–0.70; 0.30–0.92 | -0.0051 | 1.436 | 1.379 | 1.381 | -0.0017 | -0.0104 |
| 05 | 4608 | 1788 / 819 | 0.08–0.55; 0.33–0.92 | -0.0124 | 1.310 | 1.292 | 1.297 | -0.0121 | -0.0125 |

(t = position along the side from its first corner. `measure` itself only takes points with t in
0.08…0.92.)

RMS against λ for top + right, frame 01 at 1024: -0.15: 3.64, -0.10: 2.58, -0.06: 1.89, **-0.0365: 1.61**,
-0.02: 1.50, **0: 1.48**, +0.02: 1.59, +0.05: 1.92 px. The curves of the other frames have the same shape
(see the run log in §6). The minimum is shallow: the whole band -0.04…+0.02 is within 0.15 px of the best.

## 4. Spread

| Set | n | Mean λ | SD | Min | Max |
|---|---|---|---|---|---|
| **E 1024, top + right (headline)** | 5 | **-0.0085** | **0.0055** | -0.0174 | -0.0024 |
| E 1024, top alone | 5 | -0.0328 | 0.0055 | -0.0415 | -0.0274 |
| E 1024, right alone | 5 | +0.0081 | 0.0057 | +0.0036 | +0.0174 |
| D 1024, top + right, single-pass trim | 5 | -0.0149 | 0.0082 | -0.0246 | -0.0021 |
| E 4608, top + right | 5 | +0.0194 | 0.0442 | -0.0186 | +0.0787 |
| E 4608, right alone, frames 01/04/05 only (clean lower segment) | 3 | -0.0111 | – | -0.0125 | -0.0104 |
| B (detect_in; the outer case, rejected) | 5 | +0.0094 | 0.0220 | -0.0089 | +0.0458 |

Reading the spread:
- The frame-to-frame SD (0.0055) is **not** the uncertainty. Top alone and right alone differ by about
  0.04 on every frame, which points to a systematic error. Candidates: the optical centre is not exactly
  at the frame centre (the model assumes it is), the top points sit partly on the bezel line rather than
  on the active-area edge, or the residual tilt and perspective of a real panel. With only two sides, one
  of them short of the frame's edges (reach ≈ 0.67 focal lengths), the fit cannot separate these.
- At full resolution, frames 02 and 03 keep a short segment of the right edge near t ≈ 0.20–0.27, inside
  the glare, that is offset by a few pixels. It alone drives λ to +0.05…+0.08. The frames whose clean
  lower segment survives (01, 04, 05) agree on -0.005…-0.019, and right alone on -0.010…-0.0125.
- Straightness at the default λ against the measured one: **0.06–0.18 px RMS** better at the measured λ
  (1024), i.e. 4–11 %. Uncorrected (λ = 0) is within 0.01–0.05 px of the measured λ on every frame. On
  this rig's clean edges, the default -0.0365 leaves at most about 0.2 px RMS of bow. Over the visible
  span of these edges, that is not distinguishable from "no correction" either.

Best estimate from this unit: **λ ≈ -0.01, with a plausible range of about -0.04…+0.02.** The default
-0.0365 is at the barrel end of that range, not outside it.

## 5. Ran / not run

Ran:
1. Five raw `/shot.jpg` frames, about 66 s apart, saved byte-exact and committed as lens_am62p_01…05.jpg.
2. One `/debug.jpg`, inspected (yellow "1" on the LCD, plus the green false quad). Not committed, to keep
   the fixtures to the raw frames; its sha256 is above.
3. MCP `list_formats` (read-only): sensor modes recorded.
4. Host harness (a copy of the repo in $TMPDIR, `#[cfg(test)]` module, below). It ran stock
   `lens::measure` and stock `screen::detect`, region-constrained `detect_in` (B), manual-corner all-sides
   (C), and manual-corner top + right with single-pass (D) and iterative (E) trimming, at 1024 and 4608 px.
   It drew overlays and checked them by eye.

Not run:
- `calibrate_camera`: forbidden, never called. No `take_screenshot`, `capture_debug`, tap, swipe or keys
  either (/debug.jpg was used instead of capture_debug).
- No config change, install, restart or flash. The unit's stored `lens_lambda` was not read (that would
  need a config read over ssh). The installed binary's `--lens-lambda` was not checked.
- The ScalerCrop is not reported by /shot.jpg or by any read-only tool. It is assumed from the
  full-sensor 4608x2592 mode (above).
- No sub-pixel edge localisation and no fit of the optical centre (a 3-parameter fit). Both would be
  needed to settle the top-against-right disagreement. They are out of scope for a fit that uses
  lens::measure's method.
- The bottom and left LCD edges were not usable (dark content against the bezel; cables). No other
  straight edges in the scene (the case, the black box upper right) were fitted.

## 6. Reproduce

```sh
cp -r <repo> "$TMPDIR/harness"          # without target/ and .git/
cd "$TMPDIR/harness"
# save the source below as src/lens_harness.rs, then hook it into src/lens.rs of the COPY:
printf '\n#[cfg(test)]\n#[path = "lens_harness.rs"]\nmod harness;\n' >> src/lens.rs
LENS_FRAMES=<repo>/tests/fixtures LENS_OUT="$TMPDIR/out" \
  cargo test --release --bin tailvision harness -- --nocapture 2>&1 | grep -E '^(==|A |B |C|D|E|   |SUMMARY)'
```

In the output, the `SUMMARY` line covers method C (pinned at 0.110), not the headline. The headline
numbers are the `E1024` lines. `screen.rs` prints its own `outline …` debug lines under `cfg(test)`; the
grep drops them. Run on main at b1dd22d (rustc via cargo 1.100.1): every number in §2–§4 is from that run.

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
const LCD_CAM: [Pt; 4] = [(1385.0, 865.0), (3270.0, 933.0), (3100.0, 2372.0), (1162.0, 1992.0)];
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
        match measure(&frame, &lens) {
            Ok(m) => println!("A stock measure: {m}"),
            Err(e) => println!("A stock measure: error {e}"),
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
```

<details><summary>Run log (the harness output these tables come from)</summary>

```text
   Compiling tailvision v0.1.0 (/home/user/connected-work/task.tmp/harness)
    Finished `release` profile [optimized] target(s) in 2m 48s
     Running unittests src/main.rs (/home/user/connected-work/task.tmp/target/release/build/tailvision/7cd580045cab8779/out/tailvision-7cd580045cab8779)
== lens_am62p_01.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1476,883) (3192,1142) (2967,2213) (1290,1796)
A stock measure: error the screen is too small in the frame to measure the lens; move the camera closer so the screen nearly fills the frame
B round 1: start λ -0.0365 quad (1460,830) (3451,878) (3246,2838) (1188,2060) reach 0.831 sides ["top:725", "right:393", "bottom:506", "left:525"] → λ 0.1050 rms 21.36 (at start 23.13, at -0.0365 23.13, uncorrected 22.54) px
B round 2: start λ 0.1050 quad (1310,793) (3630,904) (3372,2808) (1061,1986) reach 0.820 sides ["top:371", "right:336", "bottom:400", "left:278"] → λ 0.0135 rms 7.79 (at start 8.39, at -0.0365 8.01, uncorrected 7.81) px
   side top    n= 371 rms -0.0365 2.19 / measured 2.37 / uncorrected 2.28 px
   side right  n= 336 rms -0.0365 4.19 / measured 2.98 / uncorrected 3.18 px
   side bottom n= 400 rms -0.0365 3.44 / measured 4.48 / uncorrected 4.09 px
   side left   n= 278 rms -0.0365 16.58 / measured 15.99 / uncorrected 16.14 px
   without top    λ 0.0174
   without right  λ 0.0032
   without bottom λ 0.0774
   without left   λ -0.0155
E1024: top n=335 t 0.08..0.90 right n=238 t 0.08..0.92 | λ -0.0073 rms 1.469 px (at -0.0365 1.606, uncorrected 1.478) | λ(top) -0.0305 λ(right) 0.0097 | top rms -0.0365 1.431 meas 1.491 | right rms -0.0365 1.824 meas 1.437
   curveE -0.15:3.635 -0.1:2.576 -0.06:1.886 -0.0365:1.606 -0.02:1.495 0:1.478 0.02:1.586 0.05:1.921
E4608: top n=1634 t 0.10..0.53 right n=734 t 0.41..0.92 | λ -0.0186 rms 1.212 px (at -0.0365 1.218, uncorrected 1.218) | λ(top) -0.0299 λ(right) -0.0104 | top rms -0.0365 1.434 meas 1.435 | right rms -0.0365 0.458 meas 0.391
   curveE -0.15:1.547 -0.1:1.346 -0.06:1.247 -0.0365:1.218 -0.02:1.212 0:1.218 0.02:1.240 0.05:1.299
D1024: top n=372 right n=264 | λ(top+right) -0.0144 rms 1.994 px (at -0.0365 2.056, uncorrected 2.019) | λ(top) -0.0511 λ(right) 0.0161 | halves -0.0125 -0.0161
   curve(top+right) -0.15:3.774 -0.1:2.813 -0.08:2.500 -0.06:2.249 -0.0365:2.056 -0.02:1.998 0:2.019 0.02:2.133 0.05:2.440
D4608: top n=1946 right n=1055 | λ(top+right) 0.0720 rms 2.173 px (at -0.0365 2.643, uncorrected 2.385) | λ(top) -0.0781 λ(right) 0.0899 | halves 0.0733 0.0708
   curve(top+right) -0.15:3.906 -0.1:3.280 -0.08:3.058 -0.06:2.854 -0.0365:2.643 -0.02:2.515 0:2.385 0.02:2.284 0.05:2.193
C1024 round 1: start λ -0.0365 reach 0.670 sides ["top:372", "right:264", "bottom:315", "left:523"] → λ 0.1050 rms 24.96 (at start 26.45, at -0.0365 26.45, uncorrected 26.00) px
C1024 round 2: start λ 0.1050 reach 0.665 sides ["top:369", "right:307", "bottom:271", "left:447"] → λ 0.1100 rms 18.61 (at start 18.68, at -0.0365 21.07, uncorrected 20.36) px
   side top    n= 369 rms -0.0365 1.97 / measured 3.60 / uncorrected 2.19 px
   side right  n= 307 rms -0.0365 4.72 / measured 4.77 / uncorrected 4.45 px
   side bottom n= 271 rms -0.0365 23.00 / measured 19.45 / uncorrected 21.93 px
   side left   n= 447 rms -0.0365 32.32 / measured 28.71 / uncorrected 31.36 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.670 sides ["top:1946", "right:1055", "bottom:865", "left:1035"] → λ 0.1050 rms 14.84 (at start 16.49, at -0.0365 16.49, uncorrected 16.03) px
C4608 round 2: start λ 0.1050 reach 0.670 sides ["top:1967", "right:978", "bottom:800", "left:902"] → λ 0.1100 rms 19.19 (at start 19.25, at -0.0365 21.21, uncorrected 20.66) px
   side top    n=1967 rms -0.0365 2.34 / measured 2.50 / uncorrected 2.35 px
   side right  n= 978 rms -0.0365 2.67 / measured 2.14 / uncorrected 2.21 px
   side bottom n= 800 rms -0.0365 19.35 / measured 19.72 / uncorrected 19.45 px
   side left   n= 902 rms -0.0365 44.33 / measured 39.15 / uncorrected 42.97 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ -0.0454
== lens_am62p_02.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (0,10) (3333,84) (3037,2532) (584,2530)
A stock measure: λ 0.1050: screen edges straight to 27.28 px RMS (25.18 px before, 30.16 px uncorrected; 2273 edge points)
B round 1: start λ -0.0365 quad (1457,839) (3457,864) (3244,2838) (1185,2061) reach 0.831 sides ["top:1017", "right:392", "bottom:498", "left:449"] → λ 0.1050 rms 26.03 (at start 27.37, at -0.0365 27.37, uncorrected 26.92) px
B round 2: start λ 0.1050 quad (1307,796) (3632,898) (3373,2811) (1061,1988) reach 0.814 sides ["top:400", "right:327", "bottom:396", "left:221"] → λ -0.0089 rms 4.33 (at start 5.86, at -0.0365 4.45, uncorrected 4.34) px
   side top    n= 400 rms -0.0365 1.75 / measured 2.00 / uncorrected 2.11 px
   side right  n= 327 rms -0.0365 4.75 / measured 3.91 / uncorrected 3.70 px
   side bottom n= 396 rms -0.0365 3.40 / measured 3.80 / uncorrected 4.01 px
   side left   n= 221 rms -0.0365 7.81 / measured 7.63 / uncorrected 7.58 px
   without top    λ -0.0033
   without right  λ -0.0367
   without bottom λ 0.0261
   without left   λ -0.0143
E1024: top n=337 t 0.08..0.92 right n=230 t 0.09..0.92 | λ -0.0174 rms 1.472 px (at -0.0365 1.531, uncorrected 1.519) | λ(top) -0.0415 λ(right) 0.0036 | top rms -0.0365 1.368 meas 1.441 | right rms -0.0365 1.742 meas 1.517
   curveE -0.15:3.366 -0.1:2.365 -0.06:1.747 -0.0365:1.531 -0.02:1.473 0:1.519 0.02:1.675 0.05:2.048
E4608: top n=1646 t 0.08..0.54 right n=509 t 0.20..0.82 | λ 0.0546 rms 1.292 px (at -0.0365 1.561, uncorrected 1.392) | λ(top) 0.0115 λ(right) 0.0765 | top rms -0.0365 1.444 meas 1.437 | right rms -0.0365 1.891 meas 0.626
   curveE -0.15:2.428 -0.1:1.997 -0.06:1.704 -0.0365:1.561 -0.02:1.476 0:1.392 0.02:1.333 0.05:1.293
D1024: top n=381 right n=262 | λ(top+right) -0.0246 rms 2.182 px (at -0.0365 2.198, uncorrected 2.248) | λ(top) -0.0679 λ(right) 0.0149 | halves -0.0240 -0.0252
   curve(top+right) -0.15:3.645 -0.1:2.780 -0.08:2.517 -0.06:2.322 -0.0365:2.198 -0.02:2.184 0:2.248 0.02:2.390 0.05:2.713
D4608: top n=2099 right n=721 | λ(top+right) 0.0471 rms 2.095 px (at -0.0365 2.267, uncorrected 2.150) | λ(top) -0.0771 λ(right) 0.1030 | halves 0.0478 0.0466
   curve(top+right) -0.15:2.991 -0.1:2.613 -0.08:2.486 -0.06:2.375 -0.0365:2.267 -0.02:2.206 0:2.150 0.02:2.113 0.05:2.096
C1024 round 1: start λ -0.0365 reach 0.670 sides ["top:381", "right:262", "bottom:307", "left:472"] → λ 0.1050 rms 23.08 (at start 24.25, at -0.0365 24.25, uncorrected 23.88) px
C1024 round 2: start λ 0.1050 reach 0.652 sides ["top:377", "right:331", "bottom:287", "left:379"] → λ 0.1100 rms 17.57 (at start 17.63, at -0.0365 19.78, uncorrected 19.13) px
   side top    n= 377 rms -0.0365 2.11 / measured 3.93 / uncorrected 2.42 px
   side right  n= 331 rms -0.0365 6.92 / measured 6.64 / uncorrected 6.65 px
   side bottom n= 287 rms -0.0365 25.38 / measured 21.98 / uncorrected 24.35 px
   side left   n= 379 rms -0.0365 29.73 / measured 26.44 / uncorrected 28.85 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.670 sides ["top:2099", "right:721", "bottom:595", "left:742"] → λ 0.1050 rms 7.34 (at start 8.34, at -0.0365 8.34, uncorrected 8.05) px
C4608 round 2: start λ 0.1050 reach 0.669 sides ["top:2087", "right:606", "bottom:593", "left:423"] → λ 0.1100 rms 14.17 (at start 14.21, at -0.0365 15.61, uncorrected 15.22) px
   side top    n=2087 rms -0.0365 2.15 / measured 2.43 / uncorrected 2.19 px
   side right  n= 606 rms -0.0365 1.57 / measured 2.02 / uncorrected 1.49 px
   side bottom n= 593 rms -0.0365 13.08 / measured 12.77 / uncorrected 12.99 px
   side left   n= 423 rms -0.0365 43.24 / measured 38.68 / uncorrected 42.06 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.0524
== lens_am62p_03.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (0,6) (3326,91) (3032,2531) (588,2537)
A stock measure: λ 0.1050: screen edges straight to 27.88 px RMS (25.29 px before, 30.38 px uncorrected; 2425 edge points)
B round 1: start λ -0.0365 quad (1462,830) (3450,879) (3242,2835) (1190,2059) reach 0.829 sides ["top:780", "right:388", "bottom:494", "left:544"] → λ 0.1050 rms 21.20 (at start 23.17, at -0.0365 23.17, uncorrected 22.53) px
B round 2: start λ 0.1050 quad (1311,798) (3628,899) (3370,2809) (1062,1989) reach 0.814 sides ["top:394", "right:322", "bottom:404", "left:371"] → λ 0.0458 rms 10.86 (at start 11.03, at -0.0365 11.24, uncorrected 10.97) px
   side top    n= 394 rms -0.0365 1.95 / measured 2.99 / uncorrected 2.31 px
   side right  n= 322 rms -0.0365 4.34 / measured 3.09 / uncorrected 3.36 px
   side bottom n= 404 rms -0.0365 3.53 / measured 5.66 / uncorrected 4.20 px
   side left   n= 371 rms -0.0365 21.77 / measured 20.52 / uncorrected 21.20 px
   without top    λ 0.0588
   without right  λ 0.0524
   without bottom λ 0.1050
   without left   λ -0.0204
E1024: top n=330 t 0.08..0.92 right n=259 t 0.08..0.92 | λ -0.0081 rms 1.516 px (at -0.0365 1.651, uncorrected 1.527) | λ(top) -0.0303 λ(right) 0.0048 | top rms -0.0365 1.410 meas 1.464 | right rms -0.0365 1.915 meas 1.580
   curveE -0.15:3.749 -0.1:2.651 -0.06:1.938 -0.0365:1.651 -0.02:1.540 0:1.527 0.02:1.643 0.05:1.992
E4608: top n=1590 t 0.08..0.53 right n=615 t 0.20..0.90 | λ 0.0787 rms 1.121 px (at -0.0365 1.757, uncorrected 1.444) | λ(top) 0.0749 λ(right) 0.0796 | top rms -0.0365 1.438 meas 1.288 | right rms -0.0365 2.391 meas 0.465
   curveE -0.15:3.038 -0.1:2.431 -0.06:1.991 -0.0365:1.757 -0.02:1.606 0:1.444 0.02:1.307 0.05:1.167
D1024: top n=370 right n=277 | λ(top+right) -0.0152 rms 1.985 px (at -0.0365 2.048, uncorrected 2.016) | λ(top) -0.0542 λ(right) 0.0117 | halves -0.0180 -0.0122
   curve(top+right) -0.15:3.878 -0.1:2.856 -0.08:2.522 -0.06:2.254 -0.0365:2.048 -0.02:1.988 0:2.016 0.02:2.145 0.05:2.480
D4608: top n=2109 right n=941 | λ(top+right) 0.0776 rms 2.232 px (at -0.0365 2.668, uncorrected 2.437) | λ(top) -0.0373 λ(right) 0.1006 | halves 0.0757 0.0793
   curve(top+right) -0.15:3.793 -0.1:3.233 -0.08:3.036 -0.06:2.855 -0.0365:2.668 -0.02:2.554 0:2.437 0.02:2.345 0.05:2.258
C1024 round 1: start λ -0.0365 reach 0.668 sides ["top:370", "right:277", "bottom:322", "left:531"] → λ 0.1050 rms 25.01 (at start 26.43, at -0.0365 26.43, uncorrected 25.99) px
C1024 round 2: start λ 0.1050 reach 0.668 sides ["top:374", "right:311", "bottom:269", "left:498"] → λ 0.1100 rms 19.92 (at start 20.00, at -0.0365 22.76, uncorrected 21.96) px
   side top    n= 374 rms -0.0365 2.34 / measured 3.98 / uncorrected 2.59 px
   side right  n= 311 rms -0.0365 4.28 / measured 4.47 / uncorrected 4.00 px
   side bottom n= 269 rms -0.0365 21.95 / measured 18.39 / uncorrected 20.87 px
   side left   n= 498 rms -0.0365 35.13 / measured 30.82 / uncorrected 33.99 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.669 sides ["top:2109", "right:941", "bottom:1638", "left:1259"] → λ 0.1050 rms 17.16 (at start 19.21, at -0.0365 19.21, uncorrected 18.65) px
C4608 round 2: start λ 0.1050 reach 0.669 sides ["top:2076", "right:848", "bottom:1147", "left:1079"] → λ 0.1100 rms 22.82 (at start 22.87, at -0.0365 24.53, uncorrected 24.07) px
   side top    n=2076 rms -0.0365 2.40 / measured 2.53 / uncorrected 2.40 px
   side right  n= 848 rms -0.0365 2.37 / measured 1.36 / uncorrected 1.79 px
   side bottom n=1147 rms -0.0365 30.41 / measured 30.74 / uncorrected 30.50 px
   side left   n=1079 rms -0.0365 43.27 / measured 38.29 / uncorrected 41.97 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ -0.1903
== lens_am62p_04.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1451,878) (3222,950) (3062,2313) (1249,1796)
A stock measure: λ 0.1100: screen edges straight to 27.57 px RMS (18.41 px before, 31.17 px uncorrected; 2600 edge points)
B round 1: start λ -0.0365 quad (1462,834) (3450,872) (3241,2835) (1190,2056) reach 0.829 sides ["top:927", "right:399", "bottom:497", "left:462"] → λ 0.1050 rms 24.61 (at start 25.93, at -0.0365 25.93, uncorrected 25.49) px
B round 2: start λ 0.1050 quad (1311,798) (3626,900) (3370,2805) (1064,1985) reach 0.814 sides ["top:388", "right:346", "bottom:397", "left:245"] → λ -0.0020 rms 6.09 (at start 7.14, at -0.0365 6.23, uncorrected 6.09) px
   side top    n= 388 rms -0.0365 1.94 / measured 2.17 / uncorrected 2.19 px
   side right  n= 346 rms -0.0365 4.49 / measured 3.49 / uncorrected 3.45 px
   side bottom n= 397 rms -0.0365 3.63 / measured 4.26 / uncorrected 4.31 px
   side left   n= 245 rms -0.0365 12.73 / measured 12.41 / uncorrected 12.39 px
   without top    λ 0.0027
   without right  λ -0.0239
   without bottom λ 0.0447
   without left   λ -0.0162
E1024: top n=326 t 0.08..0.92 right n=247 t 0.08..0.92 | λ -0.0024 rms 1.554 px (at -0.0365 1.738, uncorrected 1.555) | λ(top) -0.0344 λ(right) 0.0174 | top rms -0.0365 1.450 meas 1.566 | right rms -0.0365 2.057 meas 1.538
   curveE -0.15:3.861 -0.1:2.766 -0.06:2.044 -0.0365:1.738 -0.02:1.604 0:1.555 0.02:1.633 0.05:1.937
E4608: top n=1995 t 0.08..0.70 right n=859 t 0.30..0.92 | λ -0.0051 rms 1.379 px (at -0.0365 1.436, uncorrected 1.381) | λ(top) -0.0017 λ(right) -0.0104 | top rms -0.0365 1.684 meas 1.633 | right rms -0.0365 0.521 meas 0.358
   curveE -0.15:2.362 -0.1:1.853 -0.06:1.550 -0.0365:1.436 -0.02:1.392 0:1.381 0.02:1.415 0.05:1.542
D1024: top n=356 right n=273 | λ(top+right) -0.0021 rms 1.883 px (at -0.0365 2.048, uncorrected 1.884) | λ(top) -0.0479 λ(right) 0.0282 | halves -0.0069 0.0027
   curve(top+right) -0.15:4.091 -0.1:3.015 -0.08:2.646 -0.06:2.329 -0.0365:2.048 -0.02:1.929 0:1.884 0.02:1.950 0.05:2.222
D4608: top n=2460 right n=1189 | λ(top+right) 0.0622 rms 2.504 px (at -0.0365 2.918, uncorrected 2.672) | λ(top) 0.0141 λ(right) 0.0947 | halves 0.0626 0.0618
   curve(top+right) -0.15:4.192 -0.1:3.554 -0.08:3.330 -0.06:3.126 -0.0365:2.918 -0.02:2.795 0:2.672 0.02:2.582 0.05:2.511
C1024 round 1: start λ -0.0365 reach 0.668 sides ["top:356", "right:273", "bottom:315", "left:480"] → λ 0.1050 rms 24.09 (at start 25.13, at -0.0365 25.13, uncorrected 24.80) px
C1024 round 2: start λ 0.1050 reach 0.668 sides ["top:374", "right:304", "bottom:264", "left:433"] → λ 0.1100 rms 18.54 (at start 18.61, at -0.0365 21.07, uncorrected 20.34) px
   side top    n= 374 rms -0.0365 2.05 / measured 3.76 / uncorrected 2.31 px
   side right  n= 304 rms -0.0365 4.51 / measured 4.38 / uncorrected 4.16 px
   side bottom n= 264 rms -0.0365 22.05 / measured 18.78 / uncorrected 21.05 px
   side left   n= 433 rms -0.0365 33.10 / measured 29.17 / uncorrected 32.05 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.669 sides ["top:2460", "right:1189", "bottom:2729", "left:1731"] → λ 0.1050 rms 12.18 (at start 13.74, at -0.0365 13.74, uncorrected 13.30) px
C4608 round 2: start λ 0.1050 reach 0.668 sides ["top:2453", "right:1084", "bottom:1684", "left:1463"] → λ 0.1100 rms 19.39 (at start 19.43, at -0.0365 20.76, uncorrected 20.38) px
   side top    n=2453 rms -0.0365 2.59 / measured 2.71 / uncorrected 2.52 px
   side right  n=1084 rms -0.0365 2.56 / measured 1.83 / uncorrected 2.07 px
   side bottom n=1684 rms -0.0365 27.51 / measured 27.76 / uncorrected 27.58 px
   side left   n=1463 rms -0.0365 32.90 / measured 28.55 / uncorrected 31.75 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ -0.0877
== lens_am62p_05.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1446,877) (3224,948) (3063,2332) (1252,1797)
A stock measure: λ 0.1100: screen edges straight to 25.55 px RMS (18.52 px before, 28.94 px uncorrected; 2621 edge points)
B round 1: start λ -0.0365 quad (1461,829) (3452,878) (3245,2836) (1188,2060) reach 0.831 sides ["top:790", "right:380", "bottom:512", "left:496"] → λ 0.1050 rms 21.04 (at start 22.72, at -0.0365 22.72, uncorrected 22.16) px
B round 2: start λ 0.1050 quad (1310,794) (3629,904) (3371,2814) (1061,1985) reach 0.809 sides ["top:385", "right:327", "bottom:401", "left:266"] → λ -0.0016 rms 6.32 (at start 7.34, at -0.0365 6.46, uncorrected 6.32) px
   side top    n= 385 rms -0.0365 2.43 / measured 2.47 / uncorrected 2.48 px
   side right  n= 327 rms -0.0365 4.46 / measured 3.48 / uncorrected 3.45 px
   side bottom n= 401 rms -0.0365 3.93 / measured 4.53 / uncorrected 4.57 px
   side left   n= 266 rms -0.0365 12.65 / measured 12.34 / uncorrected 12.33 px
   without top    λ 0.0007
   without right  λ -0.0201
   without bottom λ 0.0481
   without left   λ -0.0160
E1024: top n=325 t 0.08..0.92 right n=252 t 0.08..0.92 | λ -0.0075 rms 1.489 px (at -0.0365 1.633, uncorrected 1.499) | λ(top) -0.0274 λ(right) 0.0050 | top rms -0.0365 1.400 meas 1.439 | right rms -0.0365 1.891 meas 1.551
   curveE -0.15:3.758 -0.1:2.651 -0.06:1.928 -0.0365:1.633 -0.02:1.516 0:1.499 0.02:1.613 0.05:1.966
E4608: top n=1788 t 0.08..0.55 right n=819 t 0.33..0.92 | λ -0.0124 rms 1.292 px (at -0.0365 1.310, uncorrected 1.297) | λ(top) -0.0121 λ(right) -0.0125 | top rms -0.0365 1.545 meas 1.538 | right rms -0.0365 0.499 meas 0.382
   curveE -0.15:1.831 -0.1:1.525 -0.06:1.363 -0.0365:1.310 -0.02:1.294 0:1.297 0.02:1.323 0.05:1.403
D1024: top n=380 right n=270 | λ(top+right) -0.0181 rms 2.101 px (at -0.0365 2.144, uncorrected 2.142) | λ(top) -0.0525 λ(right) 0.0074 | halves -0.0201 -0.0162
   curve(top+right) -0.15:3.841 -0.1:2.870 -0.08:2.562 -0.06:2.320 -0.0365:2.144 -0.02:2.101 0:2.142 0.02:2.273 0.05:2.602
D4608: top n=2089 right n=1166 | λ(top+right) 0.0771 rms 2.163 px (at -0.0365 2.660, uncorrected 2.398) | λ(top) -0.0402 λ(right) 0.0959 | halves 0.0783 0.0763
   curve(top+right) -0.15:3.912 -0.1:3.294 -0.08:3.074 -0.06:2.872 -0.0365:2.660 -0.02:2.531 0:2.398 0.02:2.292 0.05:2.192
C1024 round 1: start λ -0.0365 reach 0.670 sides ["top:380", "right:270", "bottom:330", "left:485"] → λ 0.1050 rms 23.26 (at start 24.42, at -0.0365 24.42, uncorrected 24.05) px
C1024 round 2: start λ 0.1050 reach 0.666 sides ["top:376", "right:317", "bottom:301", "left:418"] → λ 0.1100 rms 18.34 (at start 18.41, at -0.0365 20.80, uncorrected 20.09) px
   side top    n= 376 rms -0.0365 2.10 / measured 3.68 / uncorrected 2.30 px
   side right  n= 317 rms -0.0365 5.46 / measured 5.56 / uncorrected 5.24 px
   side bottom n= 301 rms -0.0365 24.19 / measured 20.84 / uncorrected 23.16 px
   side left   n= 418 rms -0.0365 31.84 / measured 28.08 / uncorrected 30.84 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.670 sides ["top:2089", "right:1166", "bottom:1158", "left:1251"] → λ 0.1050 rms 10.71 (at start 11.74, at -0.0365 11.74, uncorrected 11.44) px
C4608 round 2: start λ 0.1050 reach 0.669 sides ["top:2075", "right:1072", "bottom:1027", "left:971"] → λ 0.1100 rms 18.03 (at start 18.06, at -0.0365 18.95, uncorrected 18.69) px
   side top    n=2075 rms -0.0365 2.17 / measured 2.34 / uncorrected 2.18 px
   side right  n=1072 rms -0.0365 2.47 / measured 1.84 / uncorrected 1.99 px
   side bottom n=1027 rms -0.0365 28.46 / measured 28.92 / uncorrected 28.58 px
   side left   n= 971 rms -0.0365 32.08 / measured 28.68 / uncorrected 31.19 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ -0.1638
SUMMARY n=5 mean 0.1100 sd 0.0000 min 0.1100 max 0.1100
```

</details>
