# tailvision-01 lens fixtures (plan #556, item lens-tv01)

Raw frames of the farm unit tailvision-01 (LicheeRV Nano W + Raspberry Pi
Camera Module 3 Wide, IMX708 wide lens), 2304x1296, and a plumb-line
measurement of the barrel-distortion λ of `lens::IMX708_WIDE` (default
λ = -0.0365) from long straight edges in its view. Everything was measured
on the host from frames fetched read-only from the unit; nothing on the
unit was changed.

## Result in one paragraph

With the product's one-parameter model and centre (`Profile::at(2304, 1296,
None)`), all seven edges together are straightest at **λ = -0.0184
(sd 0.0010, range -0.0199 .. -0.0173 over 5 frames)**: 2.70-2.98 px RMS
against 2.74-3.07 px at the default -0.0365 and 2.75-3.10 px at λ = 0. That
curve is flat (±0.01 around the optimum adds only 0.03 px) and the number
depends far more on WHICH edges are used than on the frame: the edges that
stay within r/f ≤ 1.06 of the centre (top, left, bottom of the screen) want
λ ≈ -0.007 .. -0.011 (less barrel than the default; RMS 0.77-0.98 px
against 1.62-1.69 px at the default), while the two lines along the
tablet's right edge (r/f 1.10-1.21) want λ ≈ -0.20 .. -0.22 (much more
barrel). No single λ straightens both regions; a two-term radial model
(diagnostic only, not the product's) fits much better (1.56-1.71 px vs
2.63-2.98 px). So on this unit: the default over-corrects the inner field
and under-corrects the far right of the field; a single replacement value
from this unit alone would be -0.007 .. -0.018 depending on the region
that matters, and this frame cannot decide it.

## The unit as found (read only)

* Scene: the item description says the camera "is not aimed at a screen";
  on 2026-12-19 it **was**: it looks down at a tablet LCD (a Slint "Shader
  Effects" demo, animated: dots, a ripple and a magnifier move between
  frames) lying among dev boards and cables. The tablet's screen and bezel
  give long straight edges reaching far from the centre on the top, left,
  right and bottom; those are the edges used. The camera did not move
  between frames (only screen content changed).
* `/var/lib/tailvision/config.json` (mcp_key not shown) holds
  `"lens_lambda": 0.109998755` and a `camera_lock` (lens_position 6.58,
  shutter 32691 us, gain 5.48, awb [2.64, 1.31]); the file was written
  2026-12-19 00:16:53 UTC. tailvision (pid 403, `/usr/bin/tailvision`, no
  arguments; `/etc/default/tailvision` does not exist) was started at boot,
  about 2026-12-18 23:57 UTC (`uptime` said "up 15:55" at 15:52:08). So a
  `calibrate_camera` call made by someone else about 20 minutes after boot
  stored λ = +0.11 (pincushion!), and since `lens_profile()` reads the
  stored value per request, **tailvision-01 currently corrects with
  λ = +0.11, not with the default -0.0365** (unlike what
  `tv02_rig.md` records for tailvision-02). +0.11 is the upper limit
  `lens::measure` can reach from the default start (each round scans up
  to 0.10 and refines by ±0.005; the second round starts from the
  first's 0.105) and it is the worst value of all on these
  frames (5.6-5.7 px RMS at λ = 0.11, against 2.7-3.0 px at the optimum).
  This item did not change it (read-only lease, non-goal).
* Log: the start-up lines (`correcting lens distortion lens=... lambda=...`
  and `CSI camera model=...`) have rotated out of `/var/log/messages*`
  (the oldest line kept is from 00:33:11), so the log no longer says which
  λ was used at start; the only tailvision lines left are MCP sessions and
  `screenshot ... source=Auto`. The MCP server has no tool that reports λ
  (only `calibrate_camera` replies with it, and it was not called).
* Crop: on the LicheeRV the frame comes from `/usr/bin/cvi-still`, which
  always captures the sensor's 2x2-binned 2304x1296 mode of the full
  4608x2592 array (`lichee/cvi-still/cvi-still.c` lines 24 and 942: mode
  `(0, 0)/4608x2592 crop`), i.e. the full field of view, and the backend
  reports no `ScalerCrop`. The right mapping is therefore
  `IMX708_WIDE.at(2304, 1296, None)`: centre (1152, 648), f = 982.14 camera
  px (f_out 932.82 at λ = -0.0365); 1 normalised unit (r/f = 1) = 982 px.

## Files

Raw `/shot.jpg` bytes exactly as the unit sent them (no re-encode),
2304x1296, fetched on the unit with `curl -H "Authorization: Bearer <key
from its own config.json>" http://localhost/shot.jpg` over `ssh
root@tailvision-01` and copied back through that ssh session's stdout (the
same route as `tv02_rig.md`). Times are UTC, 2026-12-19.

| fixture | run frame | time | bytes | sha256 |
|---|---|---|---|---|
| `lens_tv01_01.jpg` | f1 | 15:52:47 | 1095212 | `58fb4bc2b4a383c9b9d12bf502b13c93d2cd8f9fb27dde0a5e5f2796e151c152` |
| (not committed) | f2 | 15:54:09 | 1093609 | `9ab2bec2136fc2632aac346f69a64b3960c8260548cc51cb79a7f6b2bcba1e3d` |
| `lens_tv01_02.jpg` | f3 | 15:55:22 | 1083556 | `c9e2f00fe30aa8eaded6785855f56d4ad8a6897d1e37dd3f1e2524dae7b97e30` |
| (not committed) | f4 | 15:56:36 | 1072613 | `7122366303c60c903a8852d0c4c4daee0ef77abbc9865ded5b8a3e3cf2c0e3a5` |
| `lens_tv01_03.jpg` | f5 | 15:57:50 | 997203 | `ca64518017358e6524e3069c821295a3923b526a50f1f766145c8b916e581228` |

f2 and f4 differ from the committed frames only in the animated screen
content; their numbers are in the tables for the spread.

## Method

1. Edges were picked by eye on f1 (3x enlarged crops with a 20 px grid),
   as a start point, an end point and (for `R_out`) a point near the middle;
   each with the kind of feature it is. The same seeds are used for every
   frame (the camera did not move). The file is `edges.txt` below.
2. Edge points (harness `edge_points`): the frame is converted to grey and
   blurred (Gaussian σ = 1 px). Along each seed segment, every ~8 px
   (t = 0.03 .. 0.97), a profile perpendicular to it is sampled bilinearly
   (0.25 px step) and the strongest response of the edge's kind is taken
   (`step+`/`step-`: signed gradient, `any`: |gradient|, `ridge`: a thin
   bright line, centre minus the mean of ±2.5 px), refined with a parabola.
   Pass 1 searches ±halfwidth around the seed; a quadratic offset(t) is
   fitted with 3·MAD outlier trimming (floor 2 px); pass 2 searches ±3 px
   around that quadratic and is trimmed again (floor 0.75 px). The quadratic
   only follows the curve so the search window stays on the edge; the fit
   below uses the points, not the quadratic. Points were drawn on the frame
   and checked by eye for every edge.
3. Plumb-line fit (harness `rms`, `best_lambda`): for a λ, the lens is
   `IMX708_WIDE.with_lambda(λ).at(2304, 1296, None)`; every point goes
   through `Lens::undistort`, each edge gets its total-least-squares line
   (`lens::line_fit`), and the RMS of all points' distances is converted
   back to camera pixels (× f / f_out), the same quantity
   `lens::Measurement::rms_px` reports. λ is scanned from -0.30 to +0.30 in
   steps of 0.001, then refined by golden section. "own λ" fits one edge
   alone, "LOO λ" leaves that edge out.
4. Cross-checks: the RMS-vs-λ curve; named edge subsets; a free optical
   centre (±200 px, 10 px grid) and a two-term radial model
   ρu = ρd / (1 + l1 ρd² + l2 ρd⁴) as diagnostics (they are not the
   product's model); and `lens::measure` itself on each frame (it is a pure
   function; run on the host, starting from λ = -0.0365, +0.11 and 0).

## Edges

Endpoints are the first and last accepted edge points on f1, camera
pixels of the raw frame. "dist" is the perpendicular distance of the chord
from the optical centre (1152, 648); r_max is the farthest point's radius
(px and in focal lengths). An edge constrains λ more the farther it lies
from the centre and the longer it is.

| edge | feature (kind, halfwidth) | endpoints on f1 | length px | dist px (r/f) | r_max px | r_max/f |
|---|---|---|---|---|---|---|
| `T_act` | top edge of the lit panel against the black bezel (step+, 15) | (596,423)-(1729,394) | 1133 | 239 (0.24) | 630 | 0.64 |
| `T_out` | top outer edge of the bezel against the scene behind it, which changes along it (any, 10) | (585,387)-(1738,365) | 1154 | 272 (0.28) | 651 | 0.66 |
| `L_act` | left edge of the lit panel against the bezel (step-, 15) | (539,473)-(310,1034) | 607 | 634 (0.65) | 927 | 0.94 |
| `L_glass` | bright highlight line on the left bezel/glass edge (ridge, 10) | (524,419)-(239,1070) | 711 | 667 (0.68) | 1006 | 1.02 |
| `R_glass` | bright highlight line along the inner right bezel (ridge, 20) | (1779,417)-(2184,959) | 677 | 640 (0.65) | 1078 | 1.10 |
| `R_out` | bright line at the tablet's outer right edge (ridge, 8; mid seed (2140,797)) | (1806,392)-(2280,1026) | 792 | 677 (0.69) | 1190 | 1.21 |
| `B_act` | bottom edge of the lit panel against the bezel (step-, 15) | (609,1184)-(2119,1028) | 1518 | 477 (0.49) | 1039 | 1.06 |

The bottom-left corner of the panel is washed out by a light reflection,
so `L_*` stop at y ≈ 1070 and `B_act` starts at x ≈ 610. Points per edge
70-182 (741-810 per frame). Endpoints vary by ≤ 8 px between frames
(content near the ends), except `B_act` on f4 which ends at x 2036 (83 px
shorter).

## Results per frame (one-parameter model, centre fixed)

RMS in camera px of all edge points from their straight lines.

| frame | λ* (all 7 edges) | RMS at -0.0365 | RMS at λ* | RMS at 0 | RMS at +0.11 |
|---|---|---|---|---|---|
| f1 = `lens_tv01_01` | -0.0173 | 2.837 | 2.702 | 2.804 | 5.700 |
| f2 | -0.0179 | 2.950 | 2.832 | 2.936 | 5.755 |
| f3 = `lens_tv01_02` | -0.0189 | 2.743 | 2.634 | 2.751 | 5.593 |
| f4 | -0.0180 | 2.836 | 2.720 | 2.823 | 5.592 |
| f5 = `lens_tv01_03` | -0.0199 | 3.068 | 2.984 | 3.096 | 5.736 |
| mean (sd) | **-0.0184 (0.0010)** | | | | |

Subsets (λ* and RMS at -0.0365 / at λ* / at 0):

| frame | `inner` = T_act,T_out,L_act,L_glass,B_act (r/f ≤ 1.06) | `clean` = T_act,L_act,L_glass,R_glass,B_act | `right` = R_glass,R_out (r/f 1.10-1.21) |
|---|---|---|---|
| f1 | -0.0068: 1.661 / 0.772 / 0.837 | -0.0103: 1.778 / 1.189 / 1.291 | -0.2054: 5.155 / 3.069 / 5.739 |
| f2 | -0.0074: 1.642 / 0.807 / 0.880 | -0.0110: 1.740 / 1.184 / 1.299 | -0.2143: 5.439 / 3.372 / 5.991 |
| f3 | -0.0077: 1.616 / 0.837 / 0.911 | -0.0111: 1.731 / 1.204 / 1.313 | -0.1998: 4.895 / 2.857 / 5.488 |
| f4 | -0.0068: 1.640 / 0.820 / 0.878 | -0.0105: 1.735 / 1.188 / 1.287 | -0.2054: 5.128 / 3.100 / 5.701 |
| f5 | -0.0076: 1.686 / 0.975 / 1.036 | -0.0106: 1.835 / 1.337 / 1.427 | -0.2210: 5.552 / 3.330 / 6.109 |
| mean (sd) | **-0.0072 (0.0004)** | **-0.0107 (0.0003)** | **-0.2092 (0.0084)** |

Per edge on f1 (RMS of that edge at -0.0365 / at the all-edge λ* / at 0;
own λ = that edge alone; LOO = all others), and the range of own λ over
the 5 frames:

| edge | RMS -0.0365 / λ* / 0 | own λ (f1) | own λ range f1-f5 | LOO λ (f1) |
|---|---|---|---|---|
| `T_act` | 0.605 / 0.415 / 0.619 | -0.0188 | -0.0198 .. +0.0113 (f5: content hid part of it, 95 pts) | -0.0172 |
| `T_out` | 1.623 / 1.295 / 1.160 | +0.0033 | -0.0085 .. +0.0033 | -0.0189 |
| `L_act` | 0.810 / 0.487 / 0.278 | +0.0061 | -0.0007 .. +0.0098 | -0.0176 |
| `L_glass` | 0.806 / 0.823 / 1.057 | -0.0279 | -0.0473 .. -0.0279 | -0.0167 |
| `R_glass` | 2.269 / 2.550 / 2.813 | -0.1104 | -0.1128 .. -0.1104 | -0.0149 |
| `R_out` | 6.929 / 7.296 / 7.613 | -0.2666 | -0.2903 .. -0.2545 | -0.0092 |
| `B_act` | 2.570 / 1.037 / 0.688 | -0.0060 | -0.0067 .. -0.0058 | -0.0559 |

Single short edges constrain λ weakly (`T_act`/`T_out` lie only
0.24-0.28 f from the centre), so their own λ moves with content; the
far-reaching ones (`L_*`, `R_*`, `B_act`) repeat to ±0.003 across frames,
i.e. their disagreement is systematic, not noise. Leaving out `B_act`
moves the joint λ to -0.056 (it is the longest edge, 175-182 points, and
pulls towards 0); leaving out `R_out` moves it to -0.009.

### Spread and sensitivity

* Frame-to-frame (same edges, camera still, content animated): sd 0.0010
  (all), 0.0004 (inner), 0.0003 (clean), 0.0084 (right).
* Edge choice: -0.007 (inner) .. -0.018 (all) .. -0.21 (right), and single
  edges from +0.010 to -0.29. This is the real uncertainty.
* Flatness, all edges (f1): RMS 2.702 at λ*, 2.712 at ±0.005, 2.739 at
  ±0.01, 2.85 at ±0.02; -0.10: 4.78, -0.08: 3.99, -0.06: 3.34,
  -0.05: 3.09, -0.04: 2.89, -0.0365: 2.84, -0.03: 2.76, -0.02: 2.71,
  -0.01: 2.72, 0: 2.80, +0.02: 3.14, +0.05: 3.89, +0.11: 5.70. Other
  frames have the same shape (raw curves in the run output). The
  default -0.0365 costs only +0.13 px over the optimum on all edges, but
  +0.9 px (+115 %) on the inner subset.

### Diagnostics (not the product's model)

| frame | free centre: offset, λ, RMS (fixed-centre RMS) | two-term, centre fixed: l1, l2, RMS |
|---|---|---|
| f1 | (-180, +200) px, -0.024, 2.659 (2.702) | +0.064, -0.072, 1.592 |
| f2 | (-120, +200) px, -0.024, 2.794 (2.832) | +0.068, -0.076, 1.692 |
| f3 | (-200, +200) px, -0.024, 2.583 (2.634) | +0.060, -0.070, 1.568 |
| f4 | (-170, +200) px, -0.024, 2.679 (2.720) | +0.064, -0.074, 1.561 |
| f5 | (-90, +200) px, -0.026, 2.945 (2.984) | +0.072, -0.080, 1.712 |

Moving the centre helps only 1-2 % and runs into the search limit, so a
decentred lens does not explain the disagreement. A second radial term
cuts the RMS by 40 %: slight pincushion near the centre, strong barrel
beyond r/f ≈ 1 ("moustache"; l1 r² + l2 r⁴ is +0.014 at r = 0.65 f and
-0.057 at r = 1.2 f). One caveat: the two right-hand lines are highlights
and an outer outline of the tablet's bezel rather than the printed panel
edge, and their bend could include the bezel's own shape; this view cannot
exclude that. The inner subset (panel edges only, plus `T_out`/`L_glass`)
does not depend on them.

### `lens::measure` on the same frames (host, cross-check)

| frame | start -0.0365 | start +0.11 | start 0 |
|---|---|---|---|
| f1 | λ 0.0679, 13.80 px RMS (4249 pts) | λ 0.1200, 3.48 px (302 pts) | λ 0.1050, 1.65 px (291 pts) |
| f2 | λ 0.0581, 14.23 px (3861 pts) | error: edge points on only 1 side | λ 0.0542, 12.12 px (3038 pts) |
| f3 | λ -0.1717, 1.96 px (406 pts) | λ 0.1050, 5.29 px (344 pts) | λ 0.0924, 13.89 px (4476 pts) |
| f4 | error: edge points on only 2 sides | λ -0.1001, 18.64 px (1187 pts) | λ -0.1841, 2.11 px (412 pts) |
| f5 | λ 0.1050, 8.49 px (397 pts) | λ 0.1200, 5.93 px (353 pts) | λ 0.0620, 13.01 px (3322 pts) |

The product's screen-based fit does not work on this view: the detector's
quad is not the tablet's panel (thousands of "edge points" at 12-14 px
RMS, or a few hundred on the wrong outline), and the answer jumps between
-0.18 and +0.12 with the start value, often at the search limits
(0.105/0.12). That is very likely how +0.11 got into the unit's config.

## What ran and what did not

Ran (on tailvision-01, read only, over `ssh root@tailvision-01`):
* read `/var/lib/tailvision/config.json` (key not copied),
  `/proc/403/cmdline`, `/proc/uptime`, `/etc/init.d/S96tailvision`,
  `/var/log/messages*` (grep), `ls -l` of the binaries and config;
* 5 × `curl http://localhost/shot.jpg` on the unit, about 70 s apart.

Ran (host only, on the fetched bytes):
* the harness below in a throwaway copy of the repository (`git archive
  HEAD` into `$TMPDIR`, the module included from the copy's `src/lens.rs`),
  `cargo test --release --bin tailvision tv01 -- --ignored --nocapture`,
  on all 5 frames; Python/PIL only to draw grids and the edge points on
  crops for checking;
* `cargo test` of this repository (unchanged code) passes.

Did not run / not done:
* `calibrate_camera` (forbidden: it would lock the camera and store λ);
  no MCP tool of the unit was called at all (frames came from `/shot.jpg`
  via ssh), so no `take_screenshot`/`capture_debug` output is recorded;
* nothing installed, restarted or changed on the unit; the stored
  `lens_lambda` = 0.11 and `camera_lock` were left as found;
* `/debug.jpg` was not fetched (it would run detection with the stored
  λ = 0.11; not needed for the fit);
* the unit's start-up log line with the lens/λ could not be read (rotated
  out);
* no other unit was touched; `docs/lens-lambda.md` is not written here
  (item lens-doc).

## Reproducing

Copy the repository to a scratch directory, put the harness below there as
`src/lens_tv01_harness.rs`, append to that copy's `src/lens.rs`:

```rust
#[cfg(test)]
#[path = "lens_tv01_harness.rs"]
mod tv01;
```

save `edges.txt`, and run (frames f1/f3/f5 = the three fixtures):

```sh
TV01_FRAMES="tests/fixtures/lens_tv01_01.jpg tests/fixtures/lens_tv01_02.jpg tests/fixtures/lens_tv01_03.jpg" \
TV01_EDGES=edges.txt TV01_OUT=out \
TV01_SUBSETS="clean:T_act,L_act,L_glass,R_glass,B_act inner:T_act,T_out,L_act,L_glass,B_act right:R_glass,R_out" \
cargo test --release --bin tailvision tv01 -- --ignored --nocapture
```

This was re-run on the three committed fixtures and gives the f1/f3/f5
numbers above exactly; across the three alone: all -0.0187 (sd 0.0013),
clean -0.0107 (0.0004), inner -0.0074 (0.0005), right -0.2087 (0.0110).

`TV01_OUT` receives `<frame>_pts.csv` (edge name, x, y of every accepted
point). The free-centre and two-term diagnostics take about 10 s per frame
in release.

### edges.txt

```text
# name x0 y0 x1 y1 mode halfwidth   (camera px of the raw 2304x1296 frame)
T_act   560 430 1765 397  step+ 15
T_out   548 392 1775 362  any   10
L_act   535 450  300 1060 step- 15
L_glass 533 398  232 1092 ridge 10
R_glass 1765 400 2205 1000 ridge 20
R_out   1790 372 2140 797 2290 1050 ridge 8
B_act   560 1188 2190 1012 step- 15
```

### Harness source (`src/lens_tv01_harness.rs` of the throwaway copy; not committed as code)

```rust
//! Throwaway plumb-line harness for tailvision-01 (plan #556, item lens-tv01).
//! Lives only in a copy of the repository; included from the copy's
//! src/lens.rs as `#[cfg(test)] #[path = "lens_tv01_harness.rs"] mod tv01;`
//! so it can use Lens's private fields and `line_fit` (`super::*`).
//!
//! Run: TV01_FRAMES="a.jpg b.jpg" TV01_EDGES=edges.txt TV01_OUT=dir \
//!      cargo test --release tv01 -- --nocapture --ignored
//!
//! edges.txt, one edge per line: name x0 y0 x1 y1 mode halfwidth
//!   mode = step+ | step- (intensity rises / falls along the normal, which
//!   is the direction A->B turned 90 degrees towards +y when A->B points
//!   to +x), ridge (thin bright line), any (strongest |gradient|).
use super::*;
use image::GrayImage;
use std::fmt::Write as _;

const W: u32 = 2304;
const H: u32 = 1296;
const DEFAULT: f32 = -0.0365;

struct Edge {
    name: String,
    a: Pt,
    b: Pt,
    mode: String,
    hw: f32,
    /// Optional third point near the middle of the edge: seeds the search
    /// with a parabola through it instead of the straight chord.
    mid: Option<Pt>,
}

fn read_edges(path: &str) -> Vec<Edge> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let v: Vec<&str> = l.split_whitespace().collect();
            let f = |i: usize| v[i].parse::<f32>().unwrap();
            if v.len() == 9 {
                Edge { name: v[0].into(), a: (f(1), f(2)), mid: Some((f(3), f(4))), b: (f(5), f(6)), mode: v[7].into(), hw: f(8) }
            } else {
                Edge { name: v[0].into(), a: (f(1), f(2)), mid: None, b: (f(3), f(4)), mode: v[5].into(), hw: f(6) }
            }
        })
        .collect()
}

fn bil(g: &GrayImage, x: f32, y: f32) -> f32 {
    let (w, h) = (g.width() as i32, g.height() as i32);
    let (x0, y0) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |xi: i32, yi: i32| g.get_pixel(xi.clamp(0, w - 1) as u32, yi.clamp(0, h - 1) as u32)[0] as f32;
    p(x0, y0) * (1.0 - fx) * (1.0 - fy)
        + p(x0 + 1, y0) * fx * (1.0 - fy)
        + p(x0, y0 + 1) * (1.0 - fx) * fy
        + p(x0 + 1, y0 + 1) * fx * fy
}

/// Quadratic least squares fit of offset(t): returns coefficients.
fn quad_fit(ts: &[f32], os: &[f32]) -> [f64; 3] {
    let mut m = [[0f64; 4]; 3];
    for (&t, &o) in ts.iter().zip(os) {
        let b = [1.0, t as f64, (t * t) as f64];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += b[i] * b[j];
            }
            m[i][3] += b[i] * o as f64;
        }
    }
    for c in 0..3 {
        let p = (c..3).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs())).unwrap();
        m.swap(c, p);
        for r in 0..3 {
            if r != c && m[c][c].abs() > 1e-12 {
                let k = m[r][c] / m[c][c];
                for j in c..4 {
                    m[r][j] -= k * m[c][j];
                }
            }
        }
    }
    [m[0][3] / m[0][0], m[1][3] / m[1][1], m[2][3] / m[2][2]]
}

/// Sub-pixel edge points along one hand-picked segment, in camera pixels.
fn edge_points(g: &GrayImage, e: &Edge) -> Vec<Pt> {
    let (dx, dy) = (e.b.0 - e.a.0, e.b.1 - e.a.1);
    let len = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    let n = ((len / 8.0) as usize).max(40);
    let ts: Vec<f32> = (0..n).map(|i| 0.03 + 0.94 * i as f32 / (n - 1) as f32).collect();
    let score = |x: f32, y: f32| -> f32 {
        let at = |s: f32| bil(g, x + s * nx, y + s * ny);
        match e.mode.as_str() {
            "step+" => at(0.5) - at(-0.5),
            "step-" => at(-0.5) - at(0.5),
            "any" => (at(0.5) - at(-0.5)).abs(),
            "ridge" => at(0.0) - 0.5 * (at(-2.5) + at(2.5)),
            m => panic!("mode {m}"),
        }
    };
    let search = |guess: &dyn Fn(f32) -> f32, hw: f32| -> Vec<(f32, f32)> {
        let mut out = Vec::new();
        for &t in &ts {
            let c = guess(t);
            let (bx, by) = (e.a.0 + t * dx + c * nx, e.a.1 + t * dy + c * ny);
            let steps = (2.0 * hw / 0.25) as i32;
            let mut best = (f32::MIN, 0.0f32);
            let mut vals = Vec::with_capacity(steps as usize + 1);
            for k in 0..=steps {
                let s = -hw + k as f32 * 0.25;
                let v = score(bx + s * nx, by + s * ny);
                vals.push(v);
                if v > best.0 {
                    best = (v, s);
                }
            }
            // Parabolic refinement on the 0.25 px grid; skip maxima at the window ends.
            let k = ((best.1 + hw) / 0.25).round() as usize;
            if k == 0 || k + 1 >= vals.len() || best.0 < 4.0 {
                continue;
            }
            let (l, m, r) = (vals[k - 1], vals[k], vals[k + 1]);
            let den = l - 2.0 * m + r;
            let d = if den.abs() > 1e-6 { 0.5 * (l - r) / den } else { 0.0 };
            out.push((t, c + best.1 + d.clamp(-0.5, 0.5) * 0.25));
        }
        out
    };
    let trim = |pts: Vec<(f32, f32)>, floor: f32| -> (Vec<(f32, f32)>, [f64; 3]) {
        let mut pts = pts;
        let mut q = [0.0; 3];
        for _ in 0..4 {
            if pts.len() < 8 {
                break;
            }
            let (t, o): (Vec<f32>, Vec<f32>) = pts.iter().copied().unzip();
            q = quad_fit(&t, &o);
            let r: Vec<f32> = pts
                .iter()
                .map(|&(t, o)| o - (q[0] + q[1] * t as f64 + q[2] * (t * t) as f64) as f32)
                .collect();
            let mut a: Vec<f32> = r.iter().map(|x| x.abs()).collect();
            a.sort_by(f32::total_cmp);
            let lim = (3.0 * 1.4826 * a[a.len() / 2]).max(floor);
            pts = pts.into_iter().zip(r).filter(|(_, r)| r.abs() <= lim).map(|(p, _)| p).collect();
        }
        (pts, q)
    };
    let seed = |t: f32| -> f32 {
        match e.mid {
            None => 0.0,
            Some(m) => {
                let (px, py) = (m.0 - e.a.0, m.1 - e.a.1);
                let tm = (px * ux + py * uy) / len;
                let om = px * nx + py * ny;
                om * t * (1.0 - t) / (tm * (1.0 - tm))
            }
        }
    };
    let p1 = search(&seed, e.hw);
    let (_, q) = trim(p1, 2.0);
    let p2 = search(&|t| (q[0] + q[1] * t as f64 + q[2] * (t * t) as f64) as f32, 3.0);
    let (p2, _) = trim(p2, 0.75);
    p2.into_iter()
        .map(|(t, o)| (e.a.0 + t * dx + o * nx, e.a.1 + t * dy + o * ny))
        .collect()
}

/// RMS (camera px) of the points from their best straight lines after
/// undistorting with lambda, for all edges together and for each one.
fn rms(sides: &[Vec<Pt>], lambda: f32) -> (f32, Vec<f32>) {
    let lens = IMX708_WIDE.with_lambda(lambda).at(W, H, None);
    let to_cam = lens.f / lens.f_out; // corrected px -> camera px at the centre
    let (mut sum, mut n) = (0.0, 0usize);
    let mut each = Vec::new();
    for pts in sides {
        let u: Vec<Pt> = pts.iter().map(|p| lens.undistort(*p)).collect();
        let s = line_fit(&u).0 * to_cam * to_cam;
        each.push((s / pts.len() as f32).sqrt());
        sum += s;
        n += pts.len();
    }
    ((sum / n.max(1) as f32).sqrt(), each)
}

/// Diagnostic only (not the product's model): RMS in camera px with the
/// distortion centre moved by (dcx, dcy) and a second radial term l2:
/// rho_u = rho_d / (1 + l1 rho_d^2 + l2 rho_d^4).
fn rms_general(sides: &[Vec<Pt>], dcx: f32, dcy: f32, l1: f32, l2: f32) -> f32 {
    let l = IMX708_WIDE.at(W, H, None);
    let (cx, cy, f) = (l.cx + dcx, l.cy + dcy, l.f);
    let (mut sum, mut n) = (0.0, 0usize);
    for pts in sides {
        let u: Vec<Pt> = pts
            .iter()
            .map(|p| {
                let (x, y) = ((p.0 - cx) / f, (p.1 - cy) / f);
                let r2 = x * x + y * y;
                let s = 1.0 / (1.0 + l1 * r2 + l2 * r2 * r2);
                (x * s, y * s)
            })
            .collect();
        sum += line_fit(&u).0;
        n += pts.len();
    }
    (sum / n.max(1) as f32).sqrt() * f
}

fn best_1d(cost: &dyn Fn(f32) -> f32, lo: f32, hi: f32, step: f32) -> (f32, f32) {
    let (mut best, mut bc) = (lo, f32::MAX);
    let mut l = lo;
    while l <= hi {
        let c = cost(l);
        if c < bc {
            (best, bc) = (l, c);
        }
        l += step;
    }
    (best, bc)
}

fn diagnostics(sides: &[Vec<Pt>]) {
    // Free centre, one-parameter model.
    let mut b = (0.0, 0.0, 0.0, f32::MAX);
    let mut dy = -200.0;
    while dy <= 200.0 {
        let mut dx = -200.0;
        while dx <= 200.0 {
            let (l, c) = best_1d(&|l| rms_general(sides, dx, dy, l, 0.0), -0.3, 0.3, 0.002);
            if c < b.3 {
                b = (dx, dy, l, c);
            }
            dx += 10.0;
        }
        dy += 10.0;
    }
    println!(
        "  diag free centre: dcx {:+.0} dcy {:+.0} lambda {:.4} RMS {:.3} (fixed centre, same model: {:.3})",
        b.0, b.1, b.2, b.3, rms_general(sides, 0.0, 0.0, best_lambda(sides), 0.0)
    );
    // Fixed centre, two radial terms.
    let mut b2 = (0.0, 0.0, f32::MAX);
    let mut l2 = -0.2;
    while l2 <= 0.2 {
        let (l1, c) = best_1d(&|l| rms_general(sides, 0.0, 0.0, l, l2), -0.3, 0.3, 0.002);
        if c < b2.2 {
            b2 = (l1, l2, c);
        }
        l2 += 0.002;
    }
    println!("  diag two-term (centre fixed): l1 {:.4} l2 {:.4} RMS {:.3}", b2.0, b2.1, b2.2);
}

fn best_lambda(sides: &[Vec<Pt>]) -> f32 {
    let cost = |l: f32| rms(sides, l).0;
    let (mut best, mut bc) = (0.0f32, f32::MAX);
    let mut l = -0.30f32;
    while l <= 0.30 {
        let c = cost(l);
        if c < bc {
            (best, bc) = (l, c);
        }
        l += 0.001;
    }
    let (mut lo, mut hi) = (best - 0.001, best + 0.001);
    let g = 0.618_034f32;
    for _ in 0..30 {
        let (a, b) = (hi - g * (hi - lo), lo + g * (hi - lo));
        if cost(a) < cost(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    (lo + hi) / 2.0
}

#[test]
#[ignore]
fn tv01() {
    let frames: Vec<String> = std::env::var("TV01_FRAMES").unwrap().split_whitespace().map(String::from).collect();
    let edges = read_edges(&std::env::var("TV01_EDGES").unwrap());
    let out = std::env::var("TV01_OUT").unwrap();
    let lens0 = IMX708_WIDE.at(W, H, None);
    println!(
        "lens: IMX708_WIDE.at({W},{H},None): cx {} cy {} f {} f_out {} (lambda {})",
        lens0.cx, lens0.cy, lens0.f, lens0.f_out, lens0.lambda
    );
    let mut all_l = Vec::new();
    let mut subset_l: std::collections::BTreeMap<String, Vec<f32>> = Default::default();
    for fpath in &frames {
        let img = crate::screen::decode_jpeg(&std::fs::read(fpath).unwrap()).unwrap();
        assert_eq!((img.width(), img.height()), (W, H));
        let gray = gaussian_blur_f32(&imageops::grayscale(&img), 1.0);
        let sides: Vec<Vec<Pt>> = edges.iter().map(|e| edge_points(&gray, e)).collect();
        let mut csv = String::new();
        for (e, pts) in edges.iter().zip(&sides) {
            for p in pts {
                writeln!(csv, "{},{:.3},{:.3}", e.name, p.0, p.1).unwrap();
            }
        }
        let stem = std::path::Path::new(fpath).file_stem().unwrap().to_string_lossy().to_string();
        std::fs::write(format!("{out}/{stem}_pts.csv"), csv).unwrap();

        let lb = best_lambda(&sides);
        all_l.push(lb);
        let (r_def, e_def) = rms(&sides, DEFAULT);
        let (r_best, e_best) = rms(&sides, lb);
        let (r_zero, e_zero) = rms(&sides, 0.0);
        println!("\n== {stem}: lambda* {lb:.4}  RMS px: at -0.0365 {r_def:.3}  at lambda* {r_best:.3}  at 0 {r_zero:.3}  (points {})",
            sides.iter().map(Vec::len).sum::<usize>());
        println!("  edge        pts  len_px  chord_dist_c  r_max_px  r_max/f  | RMS def  best   zero | own lambda  LOO lambda");
        for (i, (e, pts)) in edges.iter().zip(&sides).enumerate() {
            let (a, b) = (pts.first().copied().unwrap_or(e.a), pts.last().copied().unwrap_or(e.b));
            let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
            // perpendicular distance of the chord from the optical centre
            let (cx, cy) = (lens0.cx, lens0.cy);
            let d = ((b.0 - a.0) * (a.1 - cy) - (b.1 - a.1) * (a.0 - cx)).abs() / len.max(1.0);
            let rmax = pts.iter().map(|p| ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()).fold(0.0, f32::max);
            let own = best_lambda(&sides[i..=i]);
            let loo: Vec<Vec<Pt>> = sides.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, s)| s.clone()).collect();
            let loo = best_lambda(&loo);
            println!(
                "  {:<10} {:>4} {:>7.0}  {:>10.0}  {:>8.0}  {:>7.3}  | {:>6.3} {:>6.3} {:>6.3} | {:>9.4}  {:>9.4}   ({:.0},{:.0})-({:.0},{:.0})",
                e.name, pts.len(), len, d, rmax, rmax / lens0.f, e_def[i], e_best[i], e_zero[i], own, loo, a.0, a.1, b.0, b.1
            );
        }
        print!("  curve RMS(lambda):");
        for l in [-0.10, -0.08, -0.06, -0.05, -0.04, -0.0365, -0.03, -0.02, -0.01, 0.0, 0.02, 0.05, 0.11] {
            print!(" {l}:{:.3}", rms(&sides, l).0);
        }
        println!();
        for dl in [0.005f32, 0.01, 0.02] {
            print!("  RMS at lambda*±{dl}: {:.3} / {:.3};", rms(&sides, lb - dl).0, rms(&sides, lb + dl).0);
        }
        println!();
        diagnostics(&sides);
        // Named subsets of the edges: TV01_SUBSETS="name:E1,E2 name2:E3,..."
        for sub in std::env::var("TV01_SUBSETS").unwrap_or_default().split_whitespace() {
            let (name, list) = sub.split_once(':').unwrap();
            let want: Vec<&str> = list.split(',').collect();
            let ss: Vec<Vec<Pt>> = edges.iter().zip(&sides).filter(|(e, _)| want.contains(&e.name.as_str())).map(|(_, s)| s.clone()).collect();
            let l = best_lambda(&ss);
            println!(
                "  subset {name}: lambda* {l:.4}  RMS at -0.0365 {:.3}  at lambda* {:.3}  at 0 {:.3}  (±0.01: {:.3}/{:.3})",
                rms(&ss, DEFAULT).0, rms(&ss, l).0, rms(&ss, 0.0).0, rms(&ss, l - 0.01).0, rms(&ss, l + 0.01).0
            );
            subset_l.entry(name.to_string()).or_insert_with(Vec::new).push(l);
        }
        // The screen-based fit of the product, as a cross-check (pure function, host only).
        for start in [DEFAULT, 0.11, 0.0] {
            match measure(&img, &IMX708_WIDE.with_lambda(start).at(W, H, None)) {
                Ok(m) => println!("  lens::measure (start {start}): {m}"),
                Err(e) => println!("  lens::measure (start {start}): error: {e:#}"),
            }
        }
    }
    subset_l.insert("all".into(), all_l);
    for (name, v) in &subset_l {
        let n = v.len() as f32;
        let mean = v.iter().sum::<f32>() / n;
        let sd = (v.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / (n - 1.0).max(1.0)).sqrt();
        let (mn, mx) = v.iter().fold((f32::MAX, f32::MIN), |(a, b), &l| (a.min(l), b.max(l)));
        println!("ACROSS FRAMES [{name}]: lambda* mean {mean:.4} sd {sd:.4} min {mn:.4} max {mx:.4} (n {})", v.len());
    }
}
```
