# tailvision-02: λ cross-check (plan #556, item lens-tv02)

A weak cross-check of the Camera Module 3 Wide's barrel distortion λ on the
farm unit tailvision-02 (LicheeRV Nano W, IMX708 wide, 2304x1296 raw frames).
The default in `src/lens.rs` is `IMX708_WIDE.lambda = -0.0365` (fitted to the
datasheet FOV only); per `tv02_rig.md` the unit runs with exactly that (no
`--lens-lambda`, no stored `lens_lambda`, no ScalerCrop).

**Bottom line.** On the four existing raw frames (`tv02_01..04.jpg`) the
plumb-line fit over all usable straight edges gives **λ = -0.0841**
(per frame -0.0810 .. -0.0869, frame-to-frame range 0.006), and RMS
straightness drops from 1.04-1.48 px at -0.0365 to 0.41-0.48 px. That number is
carried almost entirely by **one** long edge near the left of the frame (the
white shelf post). Without it, the remaining scene edges give -0.048 .. -0.054
with a curve so flat that -0.0365 is inside it; the two **screens alone do not
constrain λ at all**. So tailvision-02 points the same way as a materially
more negative λ than the default, but on its own it is not a measurement to
change the constant on; use it as a cross-check of the am62p / tv01 results.

**No new frames.** The unit's camera was broken during this run (every
`/shot.jpg` and MCP `capture_debug` returned `cvi-still failed: ioctl
SYS_ION_ALLOC failed`), so no `lens_tv02_*.jpg` fixtures are committed; all
numbers below come from the existing `tv02_0*.jpg` frames, which reproduce on
any host. See "Steps that ran / did not run".

## Steps that ran / did not run

Ran:

1. Read `tv02_rig.md` / `tv02_rig.json` (corners, lens setup, camera static).
2. On the unit (ssh root@tailvision-02, read-only), 2026-12-19 UTC: five
   `curl -H "Authorization: Bearer <mcp_key from its config.json>"
   http://localhost/shot.jpg` at 15:52:21, 15:52:24, 15:53:20, 16:02:34 and
   16:03:09, plus one MCP `capture_debug(raw=true)` at about 16:02:50. **All
   failed**: HTTP 500, body `cvi-still failed: ioctl SYS_ION_ALLOC failed`.
   Read-only diagnosis on the unit: syslog shows `[SYS-ERR]
   cvi_sys.c:672:_SYS_IonAlloc(): alloc failed.` followed by a segfault of
   `cvi-still` on every attempt; the ION carveout heap
   (`/sys/kernel/debug/ion/cvi_carveout_heap_dump`) holds 54.1 of 110.1 MB in
   about 25 leftover `ISP_SHARED_BUFFER_0` buffers plus a 13.4 MB `VbPool0`,
   unchanged across the 11 minutes, i.e. leaked by earlier capture processes;
   and `/etc/init.d/S96tailvision.orig` is running next to `S96tailvision`
   and restarts a second `tailvision` every ~3 s, which fails with
   `bind [::]:80: Address in use`. Uptime 15 h 55 min. Fixing this needs a
   restart of the unit / service, which this item is not allowed to do.
   Re-checked in a later turn (2026-12-19 16:56:57 and 17:07:41 UTC, uptime
   17 h, both `S96tailvision` and `S96tailvision.orig` still running): same
   HTTP 500 `cvi-still failed: ioctl SYS_ION_ALLOC failed`; once more at
   17:09:45 UTC (uptime 17 h 12 min, so no restart in between), same HTTP
   500. Nobody answered
   whether to restart the unit, so it was not restarted.
3. Host harness (source below) on `tv02_01.jpg .. tv02_04.jpg`:
   `lens::measure` with `IMX708_WIDE.at(2304, 1296, None)`, then the
   hand-seeded plumb-line fit, per frame. Re-run on a second host from the
   source block below exactly as written (extracted from this file); every
   number in "Results" came out the same.

Did not run:

* Fetching >= 3 new raw frames a minute apart: camera broken (above); hence
  no `lens_tv02_*.jpg` fixtures and no fit on new frames.
* `calibrate_camera`: not called (forbidden; it would also store
  `lens_lambda`). No install, restart, config change or flash on the unit.
* Anything on the M5Stack's LCD edges: they are not visible in these frames
  (see `tv02_rig.md`); its front face was used instead.

## Method

Harness: a throwaway copy of the repository in `$TMPDIR`, with
`#[cfg(test)] mod tv02_harness;` appended to its `src/lens.rs` and the module
below as `src/lens/tv02_harness.rs`, so it can call the private
`straightness` / `trim_outliers` that `lens::measure` itself minimises. Not
committed. Run:

    TV02_FRAMES=tests/fixtures/tv02_01.jpg,... TV02_OUT=<dir> \
      cargo test --release --bin tailvision tv02_harness -- --ignored --nocapture

1. **`lens::measure`** as calibrate_camera would call it.
2. **Plumb-line fit seeded by hand.** Each edge is a seed chord in raw pixels
   (FRDM: the `tv02_rig.json` corners; the others read off `tv02_01.jpg`; the
   camera did not move between the four frames, so one seed set serves all).
   The chord is straightened under the default λ and mapped back, so the
   search follows the bent edge. Every 2 px along 10-90 % of it, a profile
   across the edge (±window, 0.25 px step, bilinear on the σ = 1 px blurred
   grey image) gives the strongest gradient, refined by a parabola. Weak
   picks (< 40 % of the edge's median strength) are dropped, then
   `trim_outliers` (3x median residual under -0.0365, at least 0.5 px) twice.
   Cost = `straightness` (RMS distance of all points from per-edge
   total-least-squares lines after `undistort_normalised`), the same cost
   `lens::measure` minimises, converted to raw camera px (f = 982.1 px).
   λ is scanned on [-0.25, +0.10] in 0.0005 steps, then golden-section
   refined. "Width" = the λ interval where RMS <= 1.1x its minimum; "(open)"
   means it runs into the scan limit. Leave-one-edge-out refits give the
   jackknife spread. Edge picks were checked by eye on overlays.

Edges (raw px, lengths of the kept 10-90 % span in `tv02_01.jpg`; reach = max
distance from the optical centre in focal lengths):

| edge | group | length | reach | notes |
|---|---|---|---|---|
| frdm-top/right/bottom/left | panel | 199/146/198/144 px | 0.19-0.30 | lit grey area vs. inner rim, sign-matched; per-edge RMS 0.12-0.16 px |
| m5-face-top/left/right | panel | 142/126/128 px | 0.46-0.54 | M5Stack front face (LCD edges invisible); bottom side not used (dark side wall) |
| box-left | scene | 243 px | 0.73 | plastic box, above the USB cable; alone it wants λ >= +0.03 (see caveats) |
| box-right | scene | 180 px | 0.57 | above the strap |
| box-recess-top | scene | 236 px | 0.68 | moulded recess rim under the lid |
| wall-post | scene | 690 px | 0.56 | white post right of the box, y 20-880 (strap below) |
| wall-corner | scene | 690 px | 0.57 | post / wall boundary |
| shelf-post | scene | 871 px | 1.11 | inner edge of the white shelf post at the left, x ≈ 150-190 |
| box-bottom | excluded | 300 px | 0.42 | picks follow the rim but the rim bows (alone: λ ≈ -0.25); not in any group fit |

## Results

`lens::measure(frame, IMX708_WIDE.at(2304, 1296, None))`:

| frame | result |
|---|---|
| tv02_01 | Ok, but on a wrong outline: λ **+0.1100**, 7.54 px RMS (6.21 before, 8.03 uncorrected; 626 points) |
| tv02_02 | Err: "the screen is too small in the frame to measure the lens; move the camera closer so the screen nearly fills the frame" |
| tv02_03 | Err: same |
| tv02_04 | Ok, but on a wrong outline: λ **+0.1100**, 6.91 px RMS (7.61 before, 7.34 uncorrected; 599 points) |

`detect` picks none of the panels (as in `tv02_rig.md`); in 01 and 04 it
outlines a box/scene region and the fit ends at the +0.10 edge of its scan
(meaningless); in 02 and 03 the reach check (< 0.6 focal lengths) stops it.
Even with a correct panel outline, `measure` would refuse: both panels lie
within 0.30 (FRDM) / 0.54 (M5 face) focal lengths of the centre.

Seeded plumb-line fit, RMS in raw camera px:

| frame | edges | λ fitted | RMS @ fitted | RMS @ -0.0365 | RMS @ 0 | width (RMS <= 1.1 min) | leave-one-edge-out λ | points |
|---|---|---|---|---|---|---|---|---|
| tv02_01 | ALL (12) | **-0.0846** | 0.429 | 1.281 | 2.002 | [-0.0910, -0.0775] | [-0.0848, -0.0513] | 2274 |
| tv02_02 | ALL (12) | **-0.0869** | 0.480 | 1.481 | 2.276 | [-0.0935, -0.0800] | [-0.0870, -0.0499] | 2344 |
| tv02_03 | ALL (12) | **-0.0810** | 0.414 | 1.044 | 1.658 | [-0.0885, -0.0730] | [-0.0813, -0.0467] | 2254 |
| tv02_04 | ALL (12) | **-0.0838** | 0.413 | 1.252 | 1.973 | [-0.0900, -0.0770] | [-0.0839, -0.0527] | 2265 |
| tv02_01 | scene w/o shelf-post (6) | -0.0526 | 0.395 | 0.400 | 0.445 | [-0.0985, -0.0060] | | 1163 |
| tv02_02 | scene w/o shelf-post | -0.0513 | 0.436 | 0.439 | 0.477 | [-0.1030, +0.0010] | | 1176 |
| tv02_03 | scene w/o shelf-post | -0.0478 | 0.382 | 0.384 | 0.423 | [-0.0930, -0.0020] | | 1160 |
| tv02_04 | scene w/o shelf-post | -0.0544 | 0.363 | 0.369 | 0.417 | [-0.0970, -0.0110] | | 1144 |
| tv02_01 | panels (frdm + m5 face, 7) | +0.1005 (scan limit) | 0.241 | 0.252 | 0.248 | [-0.1215, +0.10 open] | | 646 |
| tv02_02 | panels | +0.1005 (limit) | 0.215 | 0.226 | 0.221 | [-0.0960, +0.10 open] | | 641 |
| tv02_03 | panels | +0.1004 (limit) | 0.221 | 0.231 | 0.226 | [-0.1100, +0.10 open] | | 642 |
| tv02_04 | panels | +0.1005 (limit) | 0.243 | 0.255 | 0.250 | [-0.1115, +0.10 open] | | 653 |
| tv02_01 | frdm only (4) | -0.0112 | 0.137 | 0.138 | 0.137 | [-0.1750, +0.10 open] | | 411 |
| tv02_02 | frdm only | -0.0044 | 0.131 | 0.131 | 0.131 | [-0.1600, +0.10 open] | | 409 |
| tv02_03 | frdm only | -0.0285 | 0.137 | 0.137 | 0.138 | [-0.1925, +0.10 open] | | 411 |
| tv02_04 | frdm only | -0.0495 | 0.136 | 0.136 | 0.138 | [-0.2130, +0.10 open] | | 411 |

Per-edge fits (each edge alone), λ and RMS @ fitted / @ -0.0365:

| edge | tv02_01 | tv02_02 | tv02_03 | tv02_04 |
|---|---|---|---|---|
| shelf-post | -0.0849 [-0.0890, -0.0805]; 0.61 / 2.75 | -0.0871 [-0.0915, -0.0825]; 0.70 / 3.04 | -0.0815 [-0.0865, -0.0765]; 0.60 / 2.23 | -0.0841 [-0.0885, -0.0795]; 0.61 / 2.68 |
| wall-post | -0.0635 [-0.1035, -0.0230]; 0.31 / 0.32 | -0.0630; 0.29 / 0.31 | -0.0577; 0.32 / 0.32 | -0.0574; 0.30 / 0.31 |
| wall-corner | -0.0573 [-0.0935, -0.0205]; 0.43 / 0.45 | -0.0599; 0.39 / 0.41 | -0.0542; 0.40 / 0.41 | -0.0630; 0.35 / 0.38 |
| box-recess-top | -0.0559 [-0.1145, +0.0080]; 0.35 / 0.35 | -0.0281; 0.37 / 0.37 | -0.0458; 0.34 / 0.34 | -0.0534; 0.33 / 0.34 |
| box-left | +0.1005 (limit) [+0.032, open]; 0.33 / 0.45 | +0.1005; 0.37 / 0.49 | +0.1005; 0.32 / 0.45 | +0.1005; 0.33 / 0.46 |
| box-right | flat (open both ends); 0.45 / 0.45 | flat; 0.77 / 0.77 | flat; 0.45 / 0.45 | flat; 0.43 / 0.43 |
| FRDM / M5 face sides | flat (open), 0.12-0.48 / same ±0.04 | same | same | same |
| box-bottom (excluded) | -0.2505 (limit); 0.82 / 0.99 | -0.2505; 0.91 / 1.10 | -0.2505; 1.39 / 1.49 | -0.2076; 0.70 / 0.75 |

**Spread.** ALL: mean -0.0841, range -0.0869 .. -0.0810 (0.0059), sample SD
0.0024 over the four frames; curve width about ±0.007 around the minimum. Scene
without the shelf post: mean -0.0515, range 0.0066, but curve width ±0.05.

**How straight the screen outlines come out.** FRDM sides: 0.137 px RMS at
-0.0365 vs 0.137 at the fitted λ (tv02_01; the same within 0.001 px in every
frame); at the all-edges λ -0.0846 the FRDM sides read 0.140 px (curve
below). The panels with the M5 face: 0.252 px at -0.0365, 0.258 at -0.08.
The screens are straight to well under a pixel with either λ; they cannot
tell the two apart.

RMS-vs-λ curve, tv02_01 (px; from the harness `curve.csv`):

| λ | ALL | panels | frdm | scene |
|---|---|---|---|---|
| -0.20 | 4.428 | 0.283 | 0.155 | 5.230 |
| -0.15 | 2.218 | 0.271 | 0.147 | 2.616 |
| -0.12 | 1.171 | 0.265 | 0.144 | 1.374 |
| -0.10 | 0.622 | 0.261 | 0.142 | 0.717 |
| -0.09 | 0.456 | 0.260 | 0.141 | 0.513 |
| -0.08 | 0.447 | 0.258 | 0.140 | 0.503 |
| -0.07 | 0.583 | 0.256 | 0.139 | 0.670 |
| -0.05 | 0.993 | 0.254 | 0.138 | 1.163 |
| -0.04 | 1.207 | 0.252 | 0.138 | 1.417 |
| -0.03 | 1.416 | 0.251 | 0.138 | 1.666 |
| 0.00 | 2.002 | 0.248 | 0.137 | 2.361 |
| +0.05 | 2.828 | 0.244 | 0.139 | 3.339 |
| +0.10 | 3.492 | 0.241 | 0.144 | 4.124 |

The FRDM curve changes by 0.02 px over Δλ = 0.35; the edge-pick noise is
0.13 px. The ALL curve is a clear V around -0.084, but only because of the
shelf post.

## Why this is a weak check

Under the division model a straight edge bends by roughly
λ · d · h² · f px (d = its distance from the optical centre, h = its
half-length, both in focal lengths). Short edges near the centre barely bend
for any plausible λ. Mid-chord sagitta change between λ = -0.0365 and
-0.0841, from the edge points of `tv02_01.jpg`:

| edge | length | sagitta change |
|---|---|---|
| frdm-top / right / bottom / left | 199 / 146 / 198 / 144 px | -0.10 / 0.00 / +0.01 / -0.06 px |
| m5-face-top / left / right | 142 / 126 / 128 px | -0.13 / +0.06 / +0.01 px |
| box-left / box-right / box-recess-top | 243 / 180 / 236 px | +0.38 / -0.02 / -0.42 px |
| wall-post / wall-corner | 690 / 690 px | -0.55 / -0.86 px |
| shelf-post | 871 px | **+9.09 px** |

With edge-pick noise of 0.13-0.4 px, the screens (<= 0.13 px) cannot tell
-0.0365 from -0.084; the box and wall-post edges see 0.4-0.9 px, which is why
they lean to about -0.05 with a ±0.05 wide curve; only the shelf post
discriminates. Hence:

* The **screens give no information on λ** here (1-2 % of the frame,
  sides 126-199 px, within 0.30 / 0.54 focal lengths of the centre).
  `lens::measure` agrees: it refuses (reach < 0.6) or fits a wrong outline.
* The **λ ≈ -0.084 rests on one edge.** Leave-one-out moves λ only when the
  shelf post is left out (to about -0.05). Assumptions that are not checked:
  that the post is physically straight (a white shelf side; a bow of a few
  px over 1100 px would shift λ by about 0.01-0.02), and that the
  one-parameter model holds out to 1.1 focal lengths. The post keeps
  0.6-0.7 px RMS at its best λ against 0.3-0.4 px for the other edges, so
  some curvature is not explained by λ (higher-order distortion, an
  off-centre optical axis, or a slightly bent post).
* **One edge disagrees:** box-left wants λ >= +0.03 in every frame
  (0.45 -> 0.33 px). It is a moulded box wall, a short edge at 0.73 focal
  lengths; side-wall draft or bowing is the likely cause, but it is not
  proven.
* All four frames are from the same static rig a few minutes apart, so the
  frame-to-frame spread (0.006) measures pick noise, not lens or rig
  uncertainty.

## For the lens-doc item

* tv02 result to carry: **λ = -0.084 ± 0.003 (frames) / ±0.007 (curve
  width)**, all edges, dominated by one long edge at the left of the frame;
  without that edge **-0.05 ± 0.05** (includes the default). Screens alone:
  no constraint.
* `lens::measure` on this rig: unusable (wrong outline -> +0.110, or the
  "too small" refusal). This is expected behaviour of `measure`, not a bug.
* RMS @ -0.0365 vs @ -0.084, all edges: 1.04-1.48 px vs 0.41-0.48 px; FRDM
  screen outline alone: 0.13-0.14 px at both.
* To reproduce: copy the repo to `$TMPDIR`, append
  `#[cfg(test)] mod tv02_harness;` to `src/lens.rs`, save the module below as
  `src/lens/tv02_harness.rs`, run the command in "Method".

## Harness source (`src/lens/tv02_harness.rs` in the throwaway copy)

```rust
//! Throwaway plumb-line harness for tailvision-02 (plan #556, item lens-tv02).
//! NOT part of the repository: lives in a $TMPDIR copy, hooked in with
//! `#[cfg(test)] mod tv02_harness;` at the end of src/lens.rs, so it can use
//! the private `straightness` / `trim_outliers` that `measure` uses.
//!
//!   TV02_FRAMES=a.jpg,b.jpg TV02_OUT=dir \
//!     cargo test tv02_harness -- --ignored --nocapture
//!
//! 1. `lens::measure(frame, IMX708_WIDE.at(w, h, None))` as calibrate_camera
//!    would call it; result printed.
//! 2. Hand-seeded plumb-line fit: each edge is a seed chord (raw px). The
//!    chord is straightened under the default λ (undistort endpoints,
//!    interpolate, distort back), so the search follows the bent edge. Every
//!    2 px along it (10-90 % of its length) a 0.25 px profile across the
//!    edge (±`win` px) is sampled bilinearly from the σ=1 px blurred grey
//!    image; the strongest gradient (of the given sign, if any) is refined
//!    by a parabola. Weak picks (< 40 % of the edge's median strength) are
//!    dropped, then `trim_outliers` (3x median residual under the default λ,
//!    at least 0.5 px) twice. Cost = `straightness` (the RMS line-fit
//!    residual `measure` minimises), reported in camera px.
//!    λ is scanned on [-0.25, 0.10] in steps of 0.0005, then refined.

use super::*;
use image::GrayImage;

struct Edge {
    name: &'static str,
    group: &'static str,
    a: Pt,
    b: Pt,
    win: f32,
    /// +1: brighter on the left of a→b (image coords, y down), -1: darker, 0: either.
    sign: f32,
}

const fn e(name: &'static str, group: &'static str, a: Pt, b: Pt, win: f32, sign: f32) -> Edge {
    Edge { name, group, a, b, win, sign }
}

/// Seeds read off tv02_01.jpg (the camera did not move between frames).
const EDGES: &[Edge] = &[
    // FRDM panel: grey lit area against the brighter inner rim of the touch
    // glass (rim on the left of a→b = brighter outward, sign +1), chords from
    // the tv02_rig.json corners.
    e("frdm-top", "panel", (850.9, 602.0), (1060.4, 468.6), 3.0, 1.0),
    e("frdm-right", "panel", (1060.4, 468.6), (1157.1, 624.0), 3.0, 1.0),
    e("frdm-bottom", "panel", (1157.1, 624.0), (946.9, 754.3), 3.0, 1.0),
    e("frdm-left", "panel", (946.9, 754.3), (850.9, 602.0), 3.0, 1.0),
    // M5Stack front face (its LCD edges are not visible, see tv02_rig.md).
    e("m5-face-top", "panel", (885.0, 184.0), (1062.0, 169.0), 8.0, 0.0),
    e("m5-face-left", "panel", (876.0, 200.0), (895.0, 362.0), 8.0, 0.0),
    e("m5-face-right", "panel", (1079.0, 188.0), (1093.0, 350.0), 8.0, 0.0),
    // Plastic box (upper parts, above the cables / strap) and the shelf and
    // wall posts around it.
    e("box-left", "scene", (698.0, 40.0), (700.0, 370.0), 8.0, 1.0),
    e("box-right", "scene", (1183.0, 60.0), (1183.0, 385.0), 8.0, 0.0),
    e("box-recess-top", "scene", (790.0, 55.0), (1085.0, 52.0), 10.0, 0.0),
    e("wall-post", "scene", (1255.0, 20.0), (1255.0, 880.0), 14.0, 0.0),
    e("wall-corner", "scene", (1290.0, 20.0), (1290.0, 880.0), 12.0, 0.0),
    e("shelf-post", "scene", (188.0, 100.0), (152.0, 1240.0), 25.0, 0.0),
    // Seen but not straight: the box's bottom rim bows (fitted alone it wants
    // λ ≈ -0.25); kept out of every group fit, reported per edge only.
    e("box-bottom", "excluded", (775.0, 874.0), (1150.0, 859.0), 12.0, 0.0),
];

fn bilinear(g: &[f32], w: usize, h: usize, x: f32, y: f32) -> Option<f32> {
    if !(x >= 0.0 && y >= 0.0 && x < (w - 1) as f32 && y < (h - 1) as f32) {
        return None;
    }
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |xx: usize, yy: usize| g[yy * w + xx];
    Some(
        p(x0, y0) * (1.0 - fx) * (1.0 - fy)
            + p(x0 + 1, y0) * fx * (1.0 - fy)
            + p(x0, y0 + 1) * (1.0 - fx) * fy
            + p(x0 + 1, y0 + 1) * fx * fy,
    )
}

/// Edge points of one seeded edge, raw camera px.
fn sample(gray: &GrayImage, lens0: &Lens, e: &Edge) -> Vec<Pt> {
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    let g: Vec<f32> = gray.pixels().map(|p| p[0] as f32).collect();
    let (ua, ub) = (lens0.undistort(e.a), lens0.undistort(e.b));
    let len = ((ub.0 - ua.0).powi(2) + (ub.1 - ua.1).powi(2)).sqrt();
    let n = (len / 2.0) as usize;
    let mut picks: Vec<(Pt, f32)> = vec![];
    for i in 0..=n {
        let t = 0.1 + 0.8 * i as f32 / n.max(1) as f32;
        let at = |t: f32| lens0.distort((ua.0 + t * (ub.0 - ua.0), ua.1 + t * (ub.1 - ua.1)));
        let p = at(t);
        let (q0, q1) = (at(t - 0.002), at(t + 0.002));
        let (tx, ty) = (q1.0 - q0.0, q1.1 - q0.1);
        let tl = (tx * tx + ty * ty).sqrt();
        // Normal pointing to the left of a→b (y down: (ty, -tx)).
        let (nx, ny) = (ty / tl, -tx / tl);
        let steps = (e.win / 0.25) as i32;
        let prof: Option<Vec<f32>> = (-steps - 1..=steps + 1)
            .map(|k| {
                let s = k as f32 * 0.25;
                bilinear(&g, w, h, p.0 + s * nx, p.1 + s * ny)
            })
            .collect();
        let Some(prof) = prof else { continue };
        // grad[k] at s = (k - steps) * 0.25, positive = brighter to the left.
        let grad: Vec<f32> = (1..prof.len() - 1).map(|k| (prof[k + 1] - prof[k - 1]) / 0.5).collect();
        let score = |v: f32| if e.sign == 0.0 { v.abs() } else { v * e.sign };
        let (k, best) = grad
            .iter()
            .enumerate()
            .skip(1)
            .take(grad.len() - 2)
            .map(|(k, v)| (k, score(*v)))
            .fold((0, f32::MIN), |a, b| if b.1 > a.1 { b } else { a });
        if best <= 0.0 {
            continue;
        }
        let (gm, gp) = (score(grad[k - 1]), score(grad[k + 1]));
        let den = gm - 2.0 * best + gp;
        let off = if den < 0.0 { 0.5 * (gm - gp) / den } else { 0.0 };
        let s = (k as f32 + off.clamp(-1.0, 1.0) - steps as f32) * 0.25;
        picks.push(((p.0 + s * nx, p.1 + s * ny), best));
    }
    let mut st: Vec<f32> = picks.iter().map(|p| p.1).collect();
    st.sort_by(f32::total_cmp);
    let med = st.get(st.len() / 2).copied().unwrap_or(0.0);
    picks.into_iter().filter(|p| p.1 >= 0.4 * med).map(|p| p.0).collect()
}

struct Fit {
    lambda: f32,
    rms: f32,
    rms_default: f32,
    rms_zero: f32,
    /// λ interval where RMS <= 1.1 x its minimum (the curve's width).
    width: (f32, f32),
    points: usize,
}

fn fit(sides: &[Vec<Pt>], f: f32) -> Fit {
    let cost = |l: f32| straightness(sides, l) * f;
    let grid: Vec<(f32, f32)> = (0..=700).map(|i| -0.25 + i as f32 * 0.0005).map(|l| (l, cost(l))).collect();
    let (mut best, _) = grid.iter().copied().fold((0.0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
    let (mut lo, mut hi) = (best - 0.0005, best + 0.0005);
    for _ in 0..30 {
        let g = 0.618_034f32;
        let (a, b) = (hi - g * (hi - lo), lo + g * (hi - lo));
        if cost(a) < cost(b) { hi = b } else { lo = a }
    }
    best = (lo + hi) / 2.0;
    let m = cost(best);
    let inside: Vec<f32> = grid.iter().filter(|(_, c)| *c <= 1.1 * m).map(|(l, _)| *l).collect();
    Fit {
        lambda: best,
        rms: m,
        rms_default: cost(IMX708_WIDE.lambda),
        rms_zero: cost(0.0),
        width: (inside[0], inside[inside.len() - 1]),
        points: sides.iter().map(Vec::len).sum(),
    }
}

fn show(label: &str, r: &Fit) {
    let open = |v: f32| if v <= -0.2499 || v >= 0.0999 { "(open)" } else { "" };
    println!(
        "  {label:<26} λ {:+.4}  rms {:.3} px  @-0.0365 {:.3}  @0 {:.3}  width(1.1x) [{:+.4}{}, {:+.4}{}]  n={}",
        r.lambda, r.rms, r.rms_default, r.rms_zero, r.width.0, open(r.width.0), r.width.1, open(r.width.1), r.points
    );
}

#[test]
#[ignore]
fn tv02_harness() {
    let frames = std::env::var("TV02_FRAMES").expect("TV02_FRAMES");
    let out = std::env::var("TV02_OUT").expect("TV02_OUT");
    for path in frames.split(',') {
        let frame = image::open(path).unwrap().to_rgb8();
        let (w, h) = frame.dimensions();
        let lens0 = IMX708_WIDE.at(w, h, None);
        let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy().to_string();
        println!("== {name} {w}x{h}");
        match measure(&frame, &lens0) {
            Ok(m) => println!("  lens::measure: Ok({m})"),
            Err(e) => println!("  lens::measure: Err({e:#})"),
        }
        let gray = gaussian_blur_f32(&imageops::grayscale(&frame), 1.0);
        let f = lens0.f;
        let norm = |p: Pt| ((p.0 - lens0.cx) / f, (p.1 - lens0.cy) / f);
        let mut csv = String::from("edge,x,y\n");
        let mut sides: Vec<(&Edge, Vec<Pt>)> = vec![];
        for e in EDGES {
            let raw = sample(&gray, &lens0, e);
            let mut pts: Vec<Pt> = raw.iter().map(|p| norm(*p)).collect();
            for _ in 0..2 {
                pts = trim_outliers(pts, IMX708_WIDE.lambda, 0.5 / f);
            }
            for p in &pts {
                csv += &format!("{},{:.3},{:.3}\n", e.name, p.0 * f + lens0.cx, p.1 * f + lens0.cy);
            }
            let reach = pts.iter().map(|p| (p.0 * p.0 + p.1 * p.1).sqrt()).fold(0.0, f32::max);
            let one = fit(std::slice::from_ref(&pts), f);
            println!(
                "  edge {:<15} {:<5} kept {:>3}/{:<3} reach {:.2}  λ {:+.4} width [{:+.4}, {:+.4}] rms {:.3} @-0.0365 {:.3}",
                e.name, e.group, pts.len(), raw.len(), reach, one.lambda, one.width.0, one.width.1, one.rms, one.rms_default
            );
            if pts.len() >= 30 {
                sides.push((e, pts));
            }
        }
        std::fs::write(format!("{out}/{name}.points.csv"), csv).unwrap();
        let pick = |pred: &dyn Fn(&Edge) -> bool| -> Vec<Vec<Pt>> {
            sides.iter().filter(|(e, _)| pred(e)).map(|(_, p)| p.clone()).collect()
        };
        let all = pick(&|e| e.group != "excluded");
        show("panels (frdm+m5 face)", &fit(&pick(&|e| e.group == "panel"), f));
        show("frdm only", &fit(&pick(&|e| e.name.starts_with("frdm")), f));
        show("scene (box, posts)", &fit(&pick(&|e| e.group == "scene"), f));
        show("scene w/o shelf-post", &fit(&pick(&|e| e.group == "scene" && e.name != "shelf-post"), f));
        let r = fit(&all, f);
        show("ALL", &r);
        // Leave one edge out.
        let mut jk = vec![];
        for i in 0..sides.len() {
            if sides[i].0.group == "excluded" {
                continue;
            }
            let rest: Vec<Vec<Pt>> = sides.iter().enumerate().filter(|(j, s)| *j != i && s.0.group != "excluded").map(|(_, s)| s.1.clone()).collect();
            jk.push((sides[i].0.name, fit(&rest, f).lambda));
        }
        let (mn, mx) = jk.iter().fold((f32::MAX, f32::MIN), |a, b| (a.0.min(b.1), a.1.max(b.1)));
        println!("  ALL leave-one-edge-out λ: [{mn:+.4}, {mx:+.4}]  {}", jk.iter().map(|(n, l)| format!("-{n}:{l:+.4}")).collect::<Vec<_>>().join(" "));
        // RMS-vs-λ curve of ALL and of panels, for the doc.
        let mut curve = String::from("lambda,all,panels,frdm,scene\n");
        let (pa, fr, sc) = (pick(&|e| e.group == "panel"), pick(&|e| e.name.starts_with("frdm")), pick(&|e| e.group == "scene"));
        for i in 0..=35 {
            let l = -0.25 + i as f32 * 0.01;
            curve += &format!("{l:.2},{:.3},{:.3},{:.3},{:.3}\n", straightness(&all, l) * f, straightness(&pa, l) * f, straightness(&fr, l) * f, straightness(&sc, l) * f);
        }
        std::fs::write(format!("{out}/{name}.curve.csv"), curve).unwrap();
    }
}
```
