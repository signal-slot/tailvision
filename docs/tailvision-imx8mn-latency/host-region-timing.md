# Host timing of the screen pipeline per region size (plan #635, item host-region-timing)

**These are host numbers only (x86-64, 8 cores, `cargo test --release`). No device was touched. Nothing here says how
tailvision-imx8mn or tailvision-01 behave; the board estimate in section 4 is arithmetic on an old ratio, not a measurement.**

Commit used: `0d6556451eb7` (main, 2026-12-30). The repository was not changed: the harness was an `#[ignore]`d test
appended to a scratch copy of `git archive HEAD` under `$TMPDIR` (decode with `screen::decode_jpeg`, detect with
`screen::detect_in(frame, region, None)`, or `screen::detect(frame, 0.05, None)` for no region), run with
`RAW=docs/tailvision-imx8mn-check/raw.jpg cargo test --release --bin tailvision region_timing -- --ignored --nocapture`.

## 1. Input

`docs/tailvision-imx8mn-check/raw.jpg`, 2304x1296, is the unit's lens-corrected frame, so detection ran with `lens=None`
(the lens is applied before, not by the detector). Caveat: that file is the `capture_debug` output and has the green/yellow
outlines drawn on it, so it is not the camera's pristine frame. Camera capture, warp, JPEG encode and the camera lock are not
in these numbers (the item asks for decode, detect, total = decode + detect).

## 2. Times (ms, mean of 3 runs, one process, quiet machine)

| Region (w x h) | box | decode | detect | total |
|---|---|---|---|---|
| none (`detect`, 0.05) | - | 17.4 | 90.3 | 107.7 |
| 840x770 (fast on unit, 21 s) | [470,350,1310,1120] | 16.3 | 164.6 | 180.9 |
| 870x780 (fast on unit, 18 s) | [440,340,1310,1120] | 17.7 | 173.7 | 191.5 |
| 900x830 | [400,300,1300,1130] | 19.2 | 168.3 | 187.5 |
| 960x880 | [380,290,1340,1170] | 18.0 | 59.2 | 77.3 |
| 1020x940 | [360,280,1380,1220] | 19.6 | 346.5 | 366.1 |
| **1080x990 (never answered on unit)** | [330,260,1410,1250] | 19.4 | 432.6 | 452.1 |

Single runs (ms detect): 840x770 155/186/152; 870x780 177/171/173; 1080x990 396/453/449; 1020x940 330/371/339; 960x880 55/59/64.
Spread within a size is up to ~20%. Decode is flat (16-25 ms).

## 3. Does cost grow with region size? Where is the time?

No explosion: the largest region is 0.45 s, about 2.6x the 840x770 box and 4x no region, and nothing near seconds. The curve
is not smooth, it has two steps:

* **960x880 is fast (59 ms) because detection found two outlines** in the crop (`all_outlines` n=2) and returned early; that is
  a content effect, not a size effect.
* **Above 960 px on the long side the cost jumps by ~+180 ms** (900x830 168 ms -> 1020x940 347 ms -> 1080x990 433 ms). Cause,
  from timing marks in a scratch copy (not committed) in `screen::detect_in`: the crop is sampled at `f = DETECT_SIZE(480) /
  max(rw, rh)`, from a copy at `g = min(2f, 1)`. For a long side <= 960, `g == 1` and the frame is used as is. Above 960,
  `g < 1` and `imageops::resize(frame, ..., Triangle)` resizes the whole 2304x1296 frame first. Marks, run with some other
  load on the machine, so about 1.5x the table: the crop warp took 13 ms for 840-900 px boxes and **~250 ms for 1020x940 and
  1080x990**. That one `resize` is the hot function (`image::imageops::resize`, called at src/screen.rs, `detect_in`, the
  `scaled = imageops::resize(...)` branch). The rest (`multi::all_outlines` on the 480x440 crop, ~50 ms; `refine::refine`, 4 ms;
  fallback `find_screen_quad`, ~190 ms when `all_outlines` finds nothing) costs the same for every size, since the crop is 480 px
  wide whatever the box.
* `perf` could not be used (`perf_event_paranoid` forbids it on this machine), hence the timing marks.
* In every large-box case `all_outlines` returned n=0 and the code fell back to `find_screen_quad(&crop, 0.1)`; the 1080x990 quad
  `(654,260) (1408,260) (1408,1248) (596,1248)` is clamped to the box edges, i.e. it is the box, not the panel (same symptom as
  the plan #620 quads at x=1308).

## 4. What this says about the board (an estimate, not a measurement)

docs/lichee-pipeline-timing.md: tailvision-01 (C906) ran about 3.4 s per 2304x1296 frame for decode + lens-corrected
`detect_all`, against 0.12 s on x86 (23x-32x, centre ~28x). Applying ~28x (range 23-32x) to the host numbers gives, for
tailvision-01-class hardware: 1080x990 about 12.7 s total (10-14 s), 840x770 about 5 s, no region about 3 s. Not the imx8mn:
its CPU was not measured here and the ratio of the C906 does not transfer; plan #620 measured 18-21 s end to end for the
small boxes on it, so that unit is slower than this guess or carries more than detection.

Even with a generous factor the detector cannot be the cause of a ~124 s no-answer: the host cost of the 1080x990 box is only 2.6x
that of the 840x770 box which answered in 21 s. If the large box only costs ~2.6x the small one's detect time, it should have
answered in well under a minute. So the missing answer is not explained by region size in detection. The other candidates stay
open and are for imx8mn-observe: capture/camera-lock queueing behind abandoned earlier calls (the three failing calls were
sent after earlier long ones), memory pressure, or the transport (slow tailnet path cut mid-body). This file cannot tell which.

## 5. Handoff for plan #472 (detection belongs to it; nothing here was changed in src/screen*)

1. `detect_in` has a size step at `max(rw, rh) > 2 * DETECT_SIZE = 960` px: the whole frame is Triangle-resized before the
   crop warp (~+180 ms host, ~250 ms in the marked run). Sampling the crop directly (bilinear from the frame, as already done for
   `g == 1`) or resizing only the box (crop first, then resize) would remove the step; the output is meant to be near-equal but
   would shift edges slightly, so re-run `tv02_region_corners_within_2px` and the region_edge tests. Alternatively cap `g` so
   the resize is of the crop region only.
2. Large boxes on this scene give `all_outlines` n=0 and then the fallback `find_screen_quad(&crop, 0.1)`, which returns the box
   border (clamped at x=1408/y=1248). That is a quality problem for the round panel, worth checking against
   `screenshot-region*.jpg`; it costs ~190 ms host, not minutes.
3. Do not read the 59 ms of 960x880 as a speed-up from size; it is an early return on a different outline set.
4. `raw.jpg` has overlays; use a clean frame for #472's detection experiments if one can be pulled from the unit.

## 6. What ran and what did not

Ran: host timing in release, 7 settings x 3 runs, one marked timing run, on this machine only. Did not run: any device, perf
sampling (not permitted), the full `take_screen` including capture/warp/encode, uncorrected-frame path (not needed: the frame is
already corrected and `detect_in` was given `lens=None`), the five gate commands against anything but this doc-only change
(see the task report).
