# Lens λ on tailvision-am62p (Camera Module 3 Wide, AM62P LCD in view)

Item `lens-am62p` of plan #556. Raw frames: `tests/fixtures/lens_am62p_01.jpg` … `_05.jpg`.
Default under test: `IMX708_WIDE.lambda = -0.0365` (src/lens.rs, fitted only to the datasheet's 102° FOV).

**Result in one line:** stock `lens::measure` does **not** measure this rig. On every frame `screen::detect` picks a
content sub-region of the LCD, and λ pins at the top of its search range (+0.110). With hand-picked LCD
corners, only the **top and right** sides of the LCD are clean edges. They give **λ = -0.0236 ± 0.0017** (mean ± sd,
5 frames, range -0.0256…-0.0218) at lens::measure's resolution. The top edge alone gives about -0.036, and the
right edge alone about -0.015. The measured λ is straighter than the default by only 0.02–0.04 px RMS (2–3 %).
So this unit points to slightly weaker barrel distortion than -0.0365, with a systematic uncertainty of about
±0.01. That is weak evidence, not a replacement constant: -0.0365 lies at the edge of the plausible range,
not outside it.

## 1. Fetch

- Method: `GET http://<unit>.<tailnet>.ts.net/shot.jpg` (and `/debug.jpg`) with `curl -o`, run from the task
  machine over the tailnet, so the bytes are exactly as sent. No other call was made on the unit except
  MCP `list_formats` (read-only).
- Sensor modes (`list_formats`, imx708_wide 4608x2592 10-bit RGGB): `SRGGB10_CSI2P` 1536x864 (crop
  (768,432)/3072x1728), 2304x1296 (crop (0,0)/4608x2592), 4608x2592 (crop (0,0)/4608x2592).
  /shot.jpg is 4608x2592, i.e. the full-sensor mode. **Crop assumption:** ScalerCrop = (0,0)/4608x2592, hence
  `IMX708_WIDE.at(4608, 2592, None)` (cx 2304, cy 1296, f 1964.3 px, f_out 1865.6). Neither the frames nor
  any read-only tool report a ScalerCrop. Exif: Make "Raspberry Pi", Model "imx708_wide", Software
  "rpicam-apps". Exposure is automatic (not locked).

| Frame | Fetched (UTC) | Exif time (unit clock) | HTTP time | Bytes | sha256 |
|---|---|---|---|---|---|
| lens_am62p_01.jpg | 2026-12-19 18:27:04 | 2026:12:20 03:27:08 | 7.9 s | 1 040 158 | `5b96cf0d4a8c00e91ae13201b5c92a4198fcbfa355778dbd124b1a28198f175c` |
| lens_am62p_02.jpg | 18:28:12 | 03:28:16 | 8.5 s | 936 806 | `d61674b073c3d77e314d8f2dca7288083960f3589b288fcf0ff44939001233ee` |
| lens_am62p_03.jpg | 18:29:20 | 03:29:24 | 7.0 s | 1 084 882 | `9c1cd6b58f6982638b792ca04439e9798c525d8c883a54b40d522505f19db468` |
| lens_am62p_04.jpg | 18:30:27 | 03:30:31 | 6.8 s | 945 251 | `395189543eea29fe9aaa735645efe3927c3d5505123e56623a80ae45cf53df9f` |
| lens_am62p_05.jpg | 18:31:34 | 03:31:38 | 7.2 s | 1 099 117 | `29bd0d8a0934185b05878b941b0288172e169f92f83b8b1c7267d8ea08bf93ac` |
| /debug.jpg (not committed) | 18:31:43 | – | 78.7 s | 982 197 | `f397ea1ec9b0d34a4ca009e5c951412419d3b27b8849b3171005447224390c96` |

Scene: the room is dark and there is no glare. The whole AM62P LCD is in the frame, lower centre-right, and shows the Slint
"Shader Effects" demo (animated). The lit-area corners, read off frame 01 at full resolution in
camera px, are TL (1411,872), TR (3256,946), BR (3083,2364), BL (1210,1816). The camera did not move across the 5
frames: stock detect quads agree to within a few px.

/debug.jpg (the unit's own detection, corrected with -0.0365): a green outline on the whole LCD, plus
three yellow numbered quads ("1", "2", "3") that are content regions inside the LCD (card groups).
This time there is no false quad over the desk.

## 2. Did lens::measure lock onto the LCD?

**No.** `screen::detect(frame, 0.05, Some(&lens))`, the call `measure_once` makes, returns a quad
inset from the LCD (corrected px; frame 01: (1493,909) (3210,951) (3052,2290) (1280,1783)), i.e. the content area
inside the LCD's top bar and side margins. On frame 01 its right side sits at x ≈ 3210, while the LCD's right
edge maps to x > 3256 once corrected. `detect_all` returns two smaller content quads. Stock `lens::measure`:

| Frame | Stock `lens::measure` |
|---|---|
| 01 | λ **0.1100**, 21.65 px RMS (25.75 before, 23.08 uncorrected; 1953 pts) |
| 02 | λ **0.1100**, 22.07 px RMS (22.57 before, 23.59 uncorrected; 1987 pts) |
| 03 | λ **0.1100**, 21.27 px RMS (23.51 before, 22.63 uncorrected; 1983 pts) |
| 04 | λ **0.1100**, 21.01 px RMS (22.10 before, 22.36 uncorrected; 1950 pts) |
| 05 | λ **0.1100**, 20.55 px RMS (22.51 before, 21.91 uncorrected; 1921 pts) |

These values are meaningless: they sit at the grid edge (-0.30…+0.10, then ±0.005 golden section), and an RMS
of 20+ px means the "edges" are not lines.

How the input was constrained (all in the throwaway harness). The full 4608x2592 frame and
`IMX708_WIDE.at(4608, 2592, None)` are always used, never a crop, so the lens geometry stays correct:

- **B: `screen::detect_in(frame, [950,650,3650,2592], lens)`**, a region box around the LCD, two rounds like
  `measure`. Round 2 pins at λ 0.110 on every frame (RMS 17–22 px): the bottom picks up content and the
  case. **Rejected.**
- **C: manual corners (camera px above, mapped with `lens.undistort`), all four sides, two rounds.** The bottom
  side (the slider bar and card edges next to it) is 24.7–25.8 px RMS, and the left side (dim edge; the points land
  on card edges) is 20–22 px RMS. Every frame pins at λ 0.110. At -0.0365, top and right alone are 1.3–1.5 px.
  **Rejected.**
- **D/E: manual corners, top + right only.** These are the only sides whose points lie on one straight edge.
  D uses `measure`'s single-pass `trim_outliers`. E trims iteratively (drops points beyond max(2.5 × median |r|,
  0.5 px), 6 passes, re-trims at the fitted λ, 3 rounds). **E is the headline.** The overlays were checked by eye: the red top
  points lie on the LCD's top edge, and the green right points lie on its right edge (1024 px). At 4608 px the right side
  also collects sensor-noise edges in the dark area beyond the LCD (Canny's high threshold clamps at 25 on
  this dark frame), so the 4608 right/combined values are not usable. The 4608 **top** side is clean.

## 3. Per-frame results (E, top + right, manual LCD corners, 1024 px = lens::measure's `MEASURE_SIZE`)

RMS is the distance of the edge points from straight lines, in full-size camera px, on the **same** point set at each λ.

| Frame | Edge points (top / right) | Side span t | **λ measured** | RMS @ -0.0365 | RMS @ measured | RMS uncorrected | λ top alone | λ right alone |
|---|---|---|---|---|---|---|---|---|
| 01 | 348 / 267 | 0.08–0.92 both | **-0.0227** | 1.384 | 1.351 | 1.436 | -0.0325 | -0.0159 |
| 02 | 348 / 270 | 0.08–0.92 both | **-0.0252** | 1.374 | 1.351 | 1.457 | -0.0378 | -0.0165 |
| 03 | 348 / 272 | 0.08–0.92 both | **-0.0218** | 1.405 | 1.368 | 1.447 | -0.0342 | -0.0136 |
| 04 | 350 / 270 | 0.08–0.92 both | **-0.0227** | 1.394 | 1.361 | 1.446 | -0.0376 | -0.0125 |
| 05 | 359 / 265 | 0.08–0.92 both | **-0.0256** | 1.408 | 1.388 | 1.491 | -0.0389 | -0.0157 |

(t is the position along the side from its first corner. `measure` itself only takes points with t in 0.08…0.92.)

Cross-check, top edge alone at full resolution (4608 px, 1541–1603 points, span 0.08–0.92): λ(top) -0.0367,
-0.0325, -0.0362, -0.0317, -0.0339. At -0.0365 the top edge is straight to 0.33–0.61 px RMS.

RMS against λ for top + right, frame 01: -0.15: 3.20, -0.10: 2.19, -0.06: 1.58, **-0.0365: 1.38**, -0.02: 1.35,
0: 1.44, +0.02: 1.63, +0.05: 2.04 px. The other frames have the same shape (see the run log). The minimum is
shallow: the band -0.04…-0.01 lies within 0.05 px of the best.

## 4. Spread

| Set | n | Mean λ | SD | Min | Max |
|---|---|---|---|---|---|
| **E 1024, top + right (headline)** | 5 | **-0.0236** | **0.0017** | -0.0256 | -0.0218 |
| E 1024, top alone | 5 | -0.0362 | 0.0027 | -0.0389 | -0.0325 |
| E 1024, right alone | 5 | -0.0148 | 0.0017 | -0.0165 | -0.0125 |
| D 1024, top + right, single-pass trim | 5 | -0.0231 | 0.0012 | -0.0245 | -0.0222 |
| E 4608, top alone | 5 | -0.0342 | 0.0022 | -0.0367 | -0.0317 |
| A stock measure / B detect_in / C all four sides | 5 each | +0.110 (grid edge) | 0 | – | – |

Reading the spread:
- The frame-to-frame SD (0.0017) is **not** the uncertainty. Top alone and right alone differ by about 0.02 on
  every frame, which points to a systematic error. Possible causes: the optical centre is not exactly at the frame centre, the
  panel is not exactly planar or rectangular, or the edge points sit at slightly different depths into the bezel. Two
  sides that reach only about 0.63 focal lengths from the axis cannot separate these.
- Straightness at the default λ against the measured one: **0.02–0.04 px RMS** better at the measured λ (2–3 %). Both
  are better than uncorrected (λ = 0) by 0.05–0.10 px. On this rig the default -0.0365 leaves at most about 0.04 px RMS of
  bow on the clean edges.
- Best estimate from this unit: **λ ≈ -0.024, plausible range about -0.039…-0.013** (top-only to right-only).
  -0.0365 is inside that range, at its barrel end. This alone is not a material difference: the doc item should
  weigh it together with the other units.

## 5. Ran / not run

Ran (tailvision-am62p, 2026-12-19, 18:27–18:33 UTC):
1. Five raw `/shot.jpg` frames, about 68 s apart, saved byte-exact and committed as lens_am62p_01…05.jpg.
2. One `/debug.jpg`, inspected (green outline on the LCD, three content quads numbered 1–3). Not committed, to keep
   the fixtures to raw frames; its sha256 is above.
3. MCP `list_formats` (read-only): sensor modes recorded above.
4. Host harness (a copy of the repo at this branch's base in $TMPDIR, `#[cfg(test)]` module, source below):
   stock `screen::detect`, `detect_all` and `lens::measure` (A); region-constrained `detect_in` (B); manual corners
   on all sides (C); manual corners top + right with single-pass (D) and iterative (E) trimming, at 1024 and 4608 px.
   Overlays were drawn and checked by eye.
5. `cargo test` on the work tree: 345 passed, 2 failed, 6 ignored. The two failures are
   `screen::multi::candidates::tests::candidates_hold_both_tv02_panels` and
   `screen::rig_tests::tv02_region_corners_within_2px`. They fail on the unmodified base too: this change adds only
   fixtures that no test reads, and touches no code.

Not run:
- `calibrate_camera`: forbidden, never called. Nor were `take_screenshot`, `capture_debug`, tap, swipe or keys
  (/debug.jpg served instead of capture_debug).
- No config change, install, restart or flash. The unit's stored `lens_lambda` and the installed binary's
  `--lens-lambda` were not read (that needs ssh to the Pi or a config read; neither was in scope).
- ScalerCrop: not reported by /shot.jpg or by any read-only tool. It is assumed from the full-sensor 4608x2592 mode.
- No sub-pixel edge localisation and no fit of the optical centre (3-parameter fit). Both are needed to settle the
  disagreement between top and right. They are out of scope for a fit that uses lens::measure's own method.
- The bottom and left LCD edges were not usable (content against the bottom edge; dim left edge). No other straight
  edges in the scene were fitted.
- An earlier, unmerged attempt at this item (same day, about 16:00 UTC, different lighting with a lamp glare on the
  LCD) got -0.0085 ± 0.0055 from the same top + right method. Its frames were not reused: this run fetched
  new ones. The difference between the two runs is a further sign that the systematic error dominates.

## 6. Reproduce

```sh
mkdir -p "$TMPDIR/harness" && git archive HEAD | tar -x -C "$TMPDIR/harness"
cd "$TMPDIR/harness"
# save the source below as src/lens_harness.rs, then hook it into src/lens.rs of the COPY:
printf '\n#[cfg(test)]\n#[path = "lens_harness.rs"]\nmod harness;\n' >> src/lens.rs
mkdir -p "$TMPDIR/out"
LENS_FRAMES=<repo>/tests/fixtures LENS_OUT="$TMPDIR/out" \
  cargo test --release --bin tailvision lens::harness::harness -- --nocapture 2>&1 \
  | grep -E '^(==|A |B |C|D|E|   |SUMMARY)'
```

In the output, the `SUMMARY` line covers method C (pinned at 0.110), not the headline. The headline numbers are the
`E1024` lines. The `crops` test is only a helper for reading corners (`LENS_CROP=<jpg> LENS_PTS="x,y;…"`).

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
const LCD_CAM: [Pt; 4] = [(1411.0, 872.0), (3256.0, 946.0), (3083.0, 2364.0), (1210.0, 1816.0)];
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
== lens_am62p_01.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1493,909) (3210,951) (3052,2290) (1280,1783)
A stock detect_all: (1852,1008) (2470,1051) (2300,2096) (1688,1911) | (2455,1148) (3183,1211) (3058,2257) (2310,2034)
A stock measure: λ 0.1100: screen edges straight to 21.65 px RMS (25.75 px before, 23.08 px uncorrected; 1953 edge points)
B round 1: start λ -0.0365 quad (1451,1053) (3188,1214) (3056,2332) (1283,1805) reach 0.640 sides ["top:574", "right:220", "bottom:622", "left:476"] → λ 0.1050 rms 20.26 (at start 21.71, at -0.0365 21.71, uncorrected 21.27) px
B round 2: start λ 0.1050 quad (1315,818) (3367,906) (3155,2468) (1100,1866) reach 0.629 sides ["top:346", "right:264", "bottom:750", "left:387"] → λ 0.1100 rms 17.28 (at start 17.32, at -0.0365 18.78, uncorrected 18.31) px
   side top    n= 346 rms -0.0365 1.34 / measured 2.79 / uncorrected 1.44 px
   side right  n= 264 rms -0.0365 1.46 / measured 3.15 / uncorrected 1.38 px
   side bottom n= 750 rms -0.0365 24.11 / measured 22.26 / uncorrected 23.52 px
   side left   n= 387 rms -0.0365 21.50 / measured 19.35 / uncorrected 20.92 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
E1024: top n=348 t 0.08..0.92 right n=267 t 0.08..0.92 | λ -0.0227 rms 1.351 px (at -0.0365 1.384, uncorrected 1.436) | λ(top) -0.0325 λ(right) -0.0159 | top rms -0.0365 1.335 meas 1.346 | right rms -0.0365 1.446 meas 1.359
   curveE -0.15:3.198 -0.1:2.191 -0.06:1.580 -0.0365:1.384 -0.02:1.352 0:1.436 0.02:1.629 0.05:2.042
E4608: top n=1565 t 0.08..0.92 right n=5874 t 0.08..0.92 | λ 0.1150 rms 13.058 px (at -0.0365 15.213, uncorrected 14.620) | λ(top) -0.0367 λ(right) 0.1200 | top rms -0.0365 0.334 meas 2.648 | right rms -0.0365 17.119 meas 14.631
   curveE -0.15:17.359 -0.1:16.358 -0.06:15.620 -0.0365:15.213 -0.02:14.939 0:14.620 0.02:14.315 0.05:13.883
D1024: top n=348 right n=268 | λ(top+right) -0.0222 rms 1.355 px (at -0.0365 1.391, uncorrected 1.437) | λ(top) -0.0325 λ(right) -0.0152 | halves -0.0219 -0.0224
   curve(top+right) -0.15:3.220 -0.1:2.208 -0.08:1.868 -0.06:1.591 -0.0365:1.391 -0.02:1.356 0:1.437 0.02:1.628 0.05:2.040
D4608: top n=1587 right n=5915 | λ(top+right) 0.1050 rms 13.315 px (at -0.0365 15.353, uncorrected 14.760) | λ(top) -0.0369 λ(right) 0.1050 | halves 0.1050 0.1050
   curve(top+right) -0.15:17.498 -0.1:16.497 -0.08:16.121 -0.06:15.760 -0.0365:15.353 -0.02:15.079 0:14.760 0.02:14.455 0.05:14.024
C1024 round 1: start λ -0.0365 reach 0.631 sides ["top:348", "right:268", "bottom:634", "left:367"] → λ 0.1050 rms 13.21 (at start 14.21, at -0.0365 14.21, uncorrected 13.82) px
C1024 round 2: start λ 0.1050 reach 0.628 sides ["top:347", "right:264", "bottom:773", "left:370"] → λ 0.1100 rms 17.67 (at start 17.70, at -0.0365 19.07, uncorrected 18.62) px
   side top    n= 347 rms -0.0365 1.34 / measured 2.80 / uncorrected 1.44 px
   side right  n= 264 rms -0.0365 1.46 / measured 3.16 / uncorrected 1.39 px
   side bottom n= 773 rms -0.0365 24.90 / measured 23.19 / uncorrected 24.34 px
   side left   n= 370 rms -0.0365 20.62 / measured 18.52 / uncorrected 20.06 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.632 sides ["top:1587", "right:5915", "bottom:5167", "left:2141"] → λ 0.1050 rms 15.42 (at start 17.22, at -0.0365 17.22, uncorrected 16.67) px
C4608 round 2: start λ 0.1050 reach 0.630 sides ["top:1572", "right:6769", "bottom:6764", "left:2186"] → λ 0.1100 rms 18.97 (at start 19.02, at -0.0365 20.92, uncorrected 20.36) px
   side top    n=1572 rms -0.0365 0.33 / measured 2.59 / uncorrected 0.74 px
   side right  n=6769 rms -0.0365 20.80 / measured 18.07 / uncorrected 20.06 px
   side bottom n=6764 rms -0.0365 23.39 / measured 21.90 / uncorrected 22.91 px
   side left   n=2186 rms -0.0365 20.74 / measured 18.60 / uncorrected 20.17 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
== lens_am62p_02.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1488,907) (3215,949) (3049,2317) (1268,1784)
A stock detect_all: (1885,1008) (2471,1050) (2304,2090) (1694,1917) | (2456,1147) (3185,1211) (3060,2260) (2312,2037)
A stock measure: λ 0.1100: screen edges straight to 22.07 px RMS (22.57 px before, 23.59 px uncorrected; 1987 edge points)
B round 1: start λ -0.0365 quad (1452,884) (3223,959) (3058,2335) (1247,1796) reach 0.635 sides ["top:348", "right:273", "bottom:643", "left:380"] → λ 0.1050 rms 13.75 (at start 14.74, at -0.0365 14.74, uncorrected 14.36) px
B round 2: start λ 0.1050 quad (1313,817) (3370,905) (3153,2491) (1106,1811) reach 0.638 sides ["top:345", "right:273", "bottom:957", "left:367"] → λ 0.1100 rms 22.45 (at start 22.50, at -0.0365 24.41, uncorrected 23.84) px
   side top    n= 345 rms -0.0365 1.31 / measured 2.91 / uncorrected 1.48 px
   side right  n= 273 rms -0.0365 1.47 / measured 3.32 / uncorrected 1.40 px
   side bottom n= 957 rms -0.0365 31.93 / measured 29.39 / uncorrected 31.20 px
   side left   n= 367 rms -0.0365 22.15 / measured 19.96 / uncorrected 21.57 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
E1024: top n=348 t 0.08..0.92 right n=270 t 0.08..0.92 | λ -0.0252 rms 1.351 px (at -0.0365 1.374, uncorrected 1.457) | λ(top) -0.0378 λ(right) -0.0165 | top rms -0.0365 1.315 meas 1.335 | right rms -0.0365 1.447 meas 1.372
   curveE -0.15:3.175 -0.1:2.162 -0.06:1.557 -0.0365:1.374 -0.02:1.356 0:1.457 0.02:1.664 0.05:2.093
E4608: top n=1541 t 0.08..0.92 right n=2779 t 0.08..0.92 | λ 0.0660 rms 5.002 px (at -0.0365 5.483, uncorrected 5.201) | λ(top) -0.0325 λ(right) 0.0942 | top rms -0.0365 0.388 meas 1.674 | right rms -0.0365 6.830 meas 6.111
   curveE -0.15:7.056 -0.1:6.245 -0.06:5.727 -0.0365:5.483 -0.02:5.340 0:5.201 0.02:5.098 0.05:5.014
D1024: top n=348 right n=271 | λ(top+right) -0.0245 rms 1.356 px (at -0.0365 1.382, uncorrected 1.458) | λ(top) -0.0379 λ(right) -0.0158 | halves -0.0245 -0.0245
   curve(top+right) -0.15:3.201 -0.1:2.182 -0.08:1.842 -0.06:1.570 -0.0365:1.382 -0.02:1.360 0:1.458 0.02:1.663 0.05:2.091
D4608: top n=1626 right n=2812 | λ(top+right) 0.0703 rms 5.213 px (at -0.0365 5.733, uncorrected 5.437) | λ(top) -0.0350 λ(right) 0.1050 | halves 0.0702 0.0703
   curve(top+right) -0.15:7.346 -0.1:6.518 -0.08:6.236 -0.06:5.985 -0.0365:5.733 -0.02:5.584 0:5.437 0.02:5.327 0.05:5.231
C1024 round 1: start λ -0.0365 reach 0.631 sides ["top:348", "right:271", "bottom:648", "left:381"] → λ 0.1050 rms 13.99 (at start 14.98, at -0.0365 14.98, uncorrected 14.61) px
C1024 round 2: start λ 0.1050 reach 0.631 sides ["top:345", "right:267", "bottom:801", "left:387"] → λ 0.1100 rms 18.68 (at start 18.71, at -0.0365 20.08, uncorrected 19.64) px
   side top    n= 345 rms -0.0365 1.31 / measured 2.93 / uncorrected 1.49 px
   side right  n= 267 rms -0.0365 1.47 / measured 3.20 / uncorrected 1.40 px
   side bottom n= 801 rms -0.0365 25.73 / measured 24.11 / uncorrected 25.20 px
   side left   n= 387 rms -0.0365 22.43 / measured 20.13 / uncorrected 21.81 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.633 sides ["top:1626", "right:2812", "bottom:4486", "left:2167"] → λ 0.1050 rms 14.42 (at start 15.75, at -0.0365 15.75, uncorrected 15.30) px
C4608 round 2: start λ 0.1050 reach 0.631 sides ["top:1612", "right:2794", "bottom:5509", "left:2260"] → λ 0.1100 rms 17.60 (at start 17.62, at -0.0365 18.69, uncorrected 18.32) px
   side top    n=1612 rms -0.0365 0.44 / measured 2.58 / uncorrected 0.76 px
   side right  n=2794 rms -0.0365 7.04 / measured 6.22 / uncorrected 6.66 px
   side bottom n=5509 rms -0.0365 23.52 / measured 22.52 / uncorrected 23.15 px
   side left   n=2260 rms -0.0365 21.71 / measured 19.50 / uncorrected 21.12 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
== lens_am62p_03.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1485,906) (3208,951) (3049,2317) (1279,1779)
A stock detect_all: (1383,1309) (3134,1613) (3050,2322) (1282,1786) | (2491,927) (3212,958) (3109,1828) (2374,1678)
A stock measure: λ 0.1100: screen edges straight to 21.27 px RMS (23.51 px before, 22.63 px uncorrected; 1983 edge points)
B round 1: start λ -0.0365 quad (1454,885) (3220,960) (3064,2260) (1263,1739) reach 0.610 sides ["top:347", "right:259", "bottom:1108", "left:361"] → λ 0.1050 rms 24.96 (at start 26.32, at -0.0365 26.32, uncorrected 25.90) px
B round 2: start λ 0.1050 quad (1315,818) (3367,906) (3167,2391) (1111,1805) reach 0.608 sides ["top:346", "right:254", "bottom:901", "left:365"] → λ 0.1100 rms 18.13 (at start 18.18, at -0.0365 19.97, uncorrected 19.42) px
   side top    n= 346 rms -0.0365 1.35 / measured 2.82 / uncorrected 1.46 px
   side right  n= 254 rms -0.0365 1.46 / measured 2.85 / uncorrected 1.37 px
   side bottom n= 901 rms -0.0365 25.21 / measured 22.85 / uncorrected 24.50 px
   side left   n= 365 rms -0.0365 21.59 / measured 19.46 / uncorrected 21.03 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
E1024: top n=348 t 0.08..0.92 right n=272 t 0.08..0.92 | λ -0.0218 rms 1.368 px (at -0.0365 1.405, uncorrected 1.447) | λ(top) -0.0342 λ(right) -0.0136 | top rms -0.0365 1.340 meas 1.359 | right rms -0.0365 1.483 meas 1.380
   curveE -0.15:3.235 -0.1:2.223 -0.06:1.606 -0.0365:1.405 -0.02:1.369 0:1.447 0.02:1.635 0.05:2.045
E4608: top n=1583 t 0.08..0.92 right n=6529 t 0.08..0.92 | λ 0.1150 rms 13.388 px (at -0.0365 15.484, uncorrected 14.910) | λ(top) -0.0362 λ(right) 0.1200 | top rms -0.0365 0.350 meas 2.707 | right rms -0.0365 17.259 meas 14.863
   curveE -0.15:17.554 -0.1:16.590 -0.06:15.878 -0.0365:15.484 -0.02:15.219 0:14.910 0.02:14.614 0.05:14.195
D1024: top n=350 right n=272 | λ(top+right) -0.0224 rms 1.376 px (at -0.0365 1.410, uncorrected 1.459) | λ(top) -0.0354 λ(right) -0.0136 | halves -0.0243 -0.0205
   curve(top+right) -0.15:3.231 -0.1:2.220 -0.08:1.881 -0.06:1.607 -0.0365:1.410 -0.02:1.377 0:1.459 0.02:1.650 0.05:2.062
D4608: top n=1589 right n=6532 | λ(top+right) 0.1050 rms 13.510 px (at -0.0365 15.488, uncorrected 14.914) | λ(top) -0.0363 λ(right) 0.1050 | halves 0.1050 0.1050
   curve(top+right) -0.15:17.556 -0.1:16.592 -0.08:16.230 -0.06:15.881 -0.0365:15.488 -0.02:15.223 0:14.914 0.02:14.618 0.05:14.200
C1024 round 1: start λ -0.0365 reach 0.631 sides ["top:350", "right:272", "bottom:637", "left:370"] → λ 0.1050 rms 13.25 (at start 14.28, at -0.0365 14.28, uncorrected 13.89) px
C1024 round 2: start λ 0.1050 reach 0.628 sides ["top:348", "right:266", "bottom:783", "left:371"] → λ 0.1100 rms 17.72 (at start 17.75, at -0.0365 19.07, uncorrected 18.63) px
   side top    n= 348 rms -0.0365 1.35 / measured 2.89 / uncorrected 1.48 px
   side right  n= 266 rms -0.0365 1.48 / measured 3.07 / uncorrected 1.39 px
   side bottom n= 783 rms -0.0365 24.80 / measured 23.18 / uncorrected 24.27 px
   side left   n= 371 rms -0.0365 20.75 / measured 18.66 / uncorrected 20.20 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.632 sides ["top:1589", "right:6532", "bottom:5388", "left:2695"] → λ 0.1050 rms 15.49 (at start 17.16, at -0.0365 17.16, uncorrected 16.65) px
C4608 round 2: start λ 0.1050 reach 0.630 sides ["top:1574", "right:7502", "bottom:7527", "left:2743"] → λ 0.1100 rms 19.32 (at start 19.37, at -0.0365 21.09, uncorrected 20.57) px
   side top    n=1574 rms -0.0365 0.35 / measured 2.60 / uncorrected 0.74 px
   side right  n=7502 rms -0.0365 20.65 / measured 18.03 / uncorrected 19.94 px
   side bottom n=7527 rms -0.0365 23.74 / measured 22.54 / uncorrected 23.34 px
   side left   n=2743 rms -0.0365 20.55 / measured 18.64 / uncorrected 20.04 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
== lens_am62p_04.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1484,908) (3215,948) (3048,2319) (1269,1783)
A stock detect_all: (1879,1008) (2475,1051) (2302,2098) (1691,1914) | (2459,1148) (3185,1211) (3060,2260) (2312,2036)
A stock measure: λ 0.1100: screen edges straight to 21.01 px RMS (22.10 px before, 22.36 px uncorrected; 1950 edge points)
B round 1: start λ -0.0365 quad (1451,884) (3223,959) (3066,2264) (1259,1741) reach 0.612 sides ["top:349", "right:260", "bottom:1003", "left:356"] → λ 0.1050 rms 24.00 (at start 25.69, at -0.0365 25.69, uncorrected 25.18) px
B round 2: start λ 0.1050 quad (1312,817) (3370,905) (3172,2383) (1094,1880) reach 0.606 sides ["top:347", "right:252", "bottom:873", "left:395"] → λ 0.1100 rms 20.97 (at start 21.01, at -0.0365 22.51, uncorrected 22.04) px
   side top    n= 347 rms -0.0365 1.32 / measured 2.91 / uncorrected 1.48 px
   side right  n= 252 rms -0.0365 1.44 / measured 2.86 / uncorrected 1.37 px
   side bottom n= 873 rms -0.0365 29.50 / measured 27.62 / uncorrected 28.93 px
   side left   n= 395 rms -0.0365 21.63 / measured 19.48 / uncorrected 21.06 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
E1024: top n=350 t 0.08..0.92 right n=270 t 0.08..0.92 | λ -0.0227 rms 1.361 px (at -0.0365 1.394, uncorrected 1.446) | λ(top) -0.0376 λ(right) -0.0125 | top rms -0.0365 1.324 meas 1.352 | right rms -0.0365 1.479 meas 1.372
   curveE -0.15:3.212 -0.1:2.202 -0.06:1.590 -0.0365:1.394 -0.02:1.362 0:1.446 0.02:1.638 0.05:2.052
E4608: top n=1603 t 0.08..0.92 right n=2764 t 0.08..0.92 | λ 0.0439 rms 5.259 px (at -0.0365 5.575, uncorrected 5.352) | λ(top) -0.0317 λ(right) 0.0677 | top rms -0.0365 0.438 meas 1.430 | right rms -0.0365 7.000 meas 6.520
   curveE -0.15:7.053 -0.1:6.268 -0.06:5.788 -0.0365:5.575 -0.02:5.458 0:5.352 0.02:5.286 0.05:5.261
D1024: top n=350 right n=271 | λ(top+right) -0.0222 rms 1.365 px (at -0.0365 1.401, uncorrected 1.446) | λ(top) -0.0375 λ(right) -0.0117 | halves -0.0208 -0.0234
   curve(top+right) -0.15:3.240 -0.1:2.223 -0.08:1.880 -0.06:1.603 -0.0365:1.401 -0.02:1.366 0:1.446 0.02:1.637 0.05:2.051
D4608: top n=1634 right n=2793 | λ(top+right) 0.0371 rms 5.455 px (at -0.0365 5.720, uncorrected 5.521) | λ(top) -0.0331 λ(right) 0.0602 | halves 0.0353 0.0389
   curve(top+right) -0.15:7.133 -0.1:6.372 -0.08:6.127 -0.06:5.917 -0.0365:5.720 -0.02:5.614 0:5.521 0.02:5.469 0.05:5.462
C1024 round 1: start λ -0.0365 reach 0.631 sides ["top:350", "right:271", "bottom:649", "left:382"] → λ 0.1050 rms 13.80 (at start 14.76, at -0.0365 14.76, uncorrected 14.39) px
C1024 round 2: start λ 0.1050 reach 0.631 sides ["top:347", "right:269", "bottom:807", "left:394"] → λ 0.1100 rms 18.68 (at start 18.71, at -0.0365 20.02, uncorrected 19.59) px
   side top    n= 347 rms -0.0365 1.32 / measured 2.93 / uncorrected 1.49 px
   side right  n= 269 rms -0.0365 1.50 / measured 3.13 / uncorrected 1.38 px
   side bottom n= 807 rms -0.0365 25.75 / measured 24.21 / uncorrected 25.24 px
   side left   n= 394 rms -0.0365 22.10 / measured 19.86 / uncorrected 21.50 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.633 sides ["top:1634", "right:2793", "bottom:4454", "left:2163"] → λ 0.1050 rms 14.81 (at start 16.04, at -0.0365 16.04, uncorrected 15.62) px
C4608 round 2: start λ 0.1050 reach 0.631 sides ["top:1622", "right:2766", "bottom:5525", "left:2240"] → λ 0.1100 rms 18.18 (at start 18.20, at -0.0365 19.34, uncorrected 18.96) px
   side top    n=1622 rms -0.0365 0.49 / measured 2.61 / uncorrected 0.78 px
   side right  n=2766 rms -0.0365 7.07 / measured 6.61 / uncorrected 6.77 px
   side bottom n=5525 rms -0.0365 24.74 / measured 23.51 / uncorrected 24.31 px
   side left   n=2240 rms -0.0365 21.43 / measured 19.26 / uncorrected 20.85 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
== lens_am62p_05.jpg 4608x2592 lens cx=2304 cy=1296 f=1964.3 f_out=1865.6
A stock detect quad: (1492,908) (3210,952) (3044,2314) (1274,1781)
A stock detect_all: (1848,1007) (2471,1052) (2299,2074) (1691,1910) | (2455,1147) (3181,1212) (3049,2328) (2296,2093)
A stock measure: λ 0.1100: screen edges straight to 20.55 px RMS (22.51 px before, 21.91 px uncorrected; 1921 edge points)
B round 1: start λ -0.0365 quad (1455,886) (3219,961) (3055,2331) (1252,1794) reach 0.632 sides ["top:356", "right:268", "bottom:634", "left:383"] → λ 0.1050 rms 13.45 (at start 14.38, at -0.0365 14.38, uncorrected 14.02) px
B round 2: start λ 0.1050 quad (1316,819) (3366,907) (3166,2394) (1111,1813) reach 0.605 sides ["top:347", "right:250", "bottom:923", "left:372"] → λ 0.1100 rms 21.45 (at start 21.49, at -0.0365 22.92, uncorrected 22.48) px
   side top    n= 347 rms -0.0365 1.38 / measured 2.78 / uncorrected 1.49 px
   side right  n= 250 rms -0.0365 1.42 / measured 2.95 / uncorrected 1.40 px
   side bottom n= 923 rms -0.0365 29.81 / measured 28.03 / uncorrected 29.27 px
   side left   n= 372 rms -0.0365 21.54 / measured 19.44 / uncorrected 20.98 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
E1024: top n=359 t 0.08..0.92 right n=265 t 0.08..0.92 | λ -0.0256 rms 1.388 px (at -0.0365 1.408, uncorrected 1.491) | λ(top) -0.0389 λ(right) -0.0157 | top rms -0.0365 1.381 meas 1.402 | right rms -0.0365 1.443 meas 1.368
   curveE -0.15:3.139 -0.1:2.157 -0.06:1.579 -0.0365:1.408 -0.02:1.393 0:1.491 0.02:1.691 0.05:2.105
E4608: top n=1584 t 0.08..0.92 right n=6231 t 0.08..0.92 | λ 0.1150 rms 13.231 px (at -0.0365 15.220, uncorrected 14.668) | λ(top) -0.0339 λ(right) 0.1200 | top rms -0.0365 0.607 meas 2.712 | right rms -0.0365 17.042 meas 14.754
   curveE -0.15:17.228 -0.1:16.288 -0.06:15.599 -0.0365:15.220 -0.02:14.965 0:14.668 0.02:14.386 0.05:13.988
D1024: top n=359 right n=267 | λ(top+right) -0.0244 rms 1.397 px (at -0.0365 1.422, uncorrected 1.492) | λ(top) -0.0389 λ(right) -0.0141 | halves -0.0250 -0.0238
   curve(top+right) -0.15:3.189 -0.1:2.194 -0.08:1.864 -0.06:1.602 -0.0365:1.422 -0.02:1.400 0:1.492 0.02:1.688 0.05:2.102
D4608: top n=1669 right n=6234 | λ(top+right) 0.1050 rms 13.394 px (at -0.0365 15.281, uncorrected 14.729) | λ(top) 0.0170 λ(right) 0.1050 | halves 0.1050 0.1050
   curve(top+right) -0.15:17.290 -0.1:16.350 -0.08:15.999 -0.06:15.661 -0.0365:15.281 -0.02:15.026 0:14.729 0.02:14.446 0.05:14.047
C1024 round 1: start λ -0.0365 reach 0.631 sides ["top:359", "right:267", "bottom:622", "left:366"] → λ 0.1050 rms 12.86 (at start 13.85, at -0.0365 13.85, uncorrected 13.46) px
C1024 round 2: start λ 0.1050 reach 0.628 sides ["top:357", "right:263", "bottom:769", "left:368"] → λ 0.1100 rms 17.42 (at start 17.45, at -0.0365 18.79, uncorrected 18.35) px
   side top    n= 357 rms -0.0365 1.39 / measured 2.96 / uncorrected 1.55 px
   side right  n= 263 rms -0.0365 1.45 / measured 3.17 / uncorrected 1.39 px
   side bottom n= 769 rms -0.0365 24.71 / measured 23.00 / uncorrected 24.15 px
   side left   n= 368 rms -0.0365 20.15 / measured 18.09 / uncorrected 19.60 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
C4608 round 1: start λ -0.0365 reach 0.632 sides ["top:1669", "right:6234", "bottom:5629", "left:1967"] → λ 0.1050 rms 15.27 (at start 17.09, at -0.0365 17.09, uncorrected 16.53) px
C4608 round 2: start λ 0.1050 reach 0.629 sides ["top:1647", "right:7007", "bottom:7884", "left:1989"] → λ 0.1100 rms 19.05 (at start 19.10, at -0.0365 21.05, uncorrected 20.47) px
   side top    n=1647 rms -0.0365 4.07 / measured 4.34 / uncorrected 3.99 px
   side right  n=7007 rms -0.0365 19.91 / measured 17.41 / uncorrected 19.23 px
   side bottom n=7884 rms -0.0365 24.18 / measured 22.31 / uncorrected 23.61 px
   side left   n=1989 rms -0.0365 19.95 / measured 17.98 / uncorrected 19.42 px
   without top    λ 0.1150
   without right  λ 0.1150
   without bottom λ 0.1150
   without left   λ 0.1150
SUMMARY n=5 mean 0.1100 sd 0.0000 min 0.1100 max 0.1100
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 354 filtered out; finished in 44.12s
```

</details>
