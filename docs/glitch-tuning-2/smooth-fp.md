<!-- SPDX-License-Identifier: MIT -->
# Why the synthetic `smooth` clip scores 8.2 (item smooth-fp-trace)

Status: host trace only, no device. No constant or code was changed; the
trace used a temporary `eprintln!` in `src/glitch.rs` that was reverted
(`git diff` shows only this file).

## Answer in one paragraph

The 8.2 is a `jump` event at frame 132, produced by the **contrast
normalisation** in `pair_diff` (`src/glitch.rs:462`), not by the luminance
step itself. When the sweeping bar leaves the screen, the frame's contrast
(`p95 - p5` of the 160x120 grid) collapses from 106 to 0-4 in one frame,
because the bar plus the two static items cover only about 6.5 % of the
image, i.e. just over the 5 % percentile cut, and the bar's shrinking
exit area pushes the content under it. `pair_diff` then divides by
`max(contrast, MIN_CONTRAST = 24)` instead of 106, which multiplies every
difference by 106/24 = 4.4x. The bar's exit moves an average of only about
2.4 grey levels per grid pixel over two frames (back-computed from
9.89 = 100 x 2.4 / 24), but that is scored as 9.9 % of contrast. The scene's low
contrast is a property of how the synthetic scene was made (sparse bright
content on a dark ground), the amplification is a property of the scorer.

## Reproduction

```text
FF=$CONNECTED_DEPS_DIR/ffmpeg-static/dl/ffmpeg-7.0.2-amd64-static/ffmpeg
cargo run -q --bin glitch_scan -- tests/fixtures/glitch-clip/smooth.mp4 --ffmpeg $FF
```

(ffmpeg 7.0.2 static from johnvansickle.com, fetched into
`$CONNECTED_DEPS_DIR/ffmpeg-static/dl/`.) Output, first event:

```text
frame   132  t=   2.200s  jump      score    8.2 GLITCH  prev 6.0 next 4.5 skip 9.9  dBright -0.8  rows 25%
```

The per-frame numbers below came from a throwaway `eprintln!` of `h.0`
(d1 total), `h.1` (d2 total), the frame's `contrast` and `mean` after
`self.hist.push_back(h)` in `Finder::push`, and of `mid/before/after` in
`check_jump`; the patch was reverted with `git checkout src/glitch.rs`.
(`f` is the finder's frame index, 0-based, equal to the frame number
`glitch_scan` prints.)

## Per-frame trace around the event

d1 = difference to the previous frame, d2 = difference to the frame two
back, both in the scorer's "percent of contrast".

| f | d1 | d2 | contrast of frame | mean luma |
|---|---|---|---|---|
| 128 | 1.05 | 2.07 | 106 | 36.76 |
| 129 | 1.05 | 1.99 | 106 | 36.17 |
| 130 | 1.03 | 2.00 | **4** | 35.60 |
| 131 | 2.99 | 1.65 | **3** | 35.22 |
| 132 | 5.98 | 8.70 | **1** | 34.45 |
| 133 | 4.47 | **9.89** | **0** | 33.88 |
| 134 | 1.51 | 5.91 | 0 | 33.69 |
| 135 | 0.00 | 1.51 | 0 | 33.69 |
| 136-140 | 0.00 | 0.00 | 0 | 33.69 |
| 141 | 4.69 | 4.69 | 1 | 34.30 |
| 142 | 4.33 | 8.69 | 3 | 34.86 |
| 143 | 4.56 | 8.51 | 4 | 35.43 |
| 144 | 1.03 | 1.96 | 106 | 36.01 |

Frames 135-140 are identical (the bar is fully off screen: its x is
`mod(t*360,400)-80`, see `tests/fixtures/glitch-clip/make.sh:65`); the
mean luma falls smoothly (about 0.5 per frame) while it leaves and rises
smoothly while it re-enters. Nothing flickers.

## Breakdown of the 8.2

The 8.2 is `check_jump` (`src/glitch.rs`, `score = mid - before.max(after)`),
evaluated when frame 135 arrives (`mid` is the d2 of frame 133, i.e. frame
131 -> 133):

```text
mid    = d2[f133] = 9.890   (pair 131 -> 133)
before = d2[f131] = 1.648
after  = d2[f135] = 1.505
score  = 9.890 - max(1.648, 1.505) = 8.242
```

The glitch frame is chosen as age 3 because d1[f132] = 5.98 >= d1[f133] =
4.47, hence the event is reported at frame 132. It is `jump` (no transient,
no flicker terms reach 8: the flicker brightness steps are about 0.6 levels,
`dBright -0.8`).

Term by term:

* **Luminance step**: small. Mean luma moves 35.22 -> 33.88 (1.3 levels)
  over the two frames; the grid's mean absolute change is of that order
  (about 2.4 levels per pixel with `scale = 100 / (256 * c)`:
  about 2.4 levels at c = 24). In
  percent of the true (106) contrast this would be 9.89 x 24 / 106 = **2.2**.
* **Normalisation by contrast** (`pair_diff`: `c = a.contrast.max(b.contrast)
  .max(MIN_CONTRAST)`): the contrast of frames 131 and 133 is 3 and 0, so the
  floor 24 applies. This is the term that pushes it over: it inflates
  every difference in this window by 106/24 = 4.4x, `2.2 -> 9.9`.
  The same inflation produces the other four events of this clip (6.7, 6.7,
  6.6, 6.6 at frames 141, 199, 9, 209): all four sit in the contrast-collapse
  windows (frames 7-10, 64-76, 130-143, 197-206 in the contrast column
  of the full per-frame dump), and every frame with contrast below 106 in the 240 is in such a window
  (including the start of the clip, frames 0-10).
* **Baseline subtraction** (`before`, `after` = 1.65, 1.51): these are the
  d2 of pairs that also have contrast < 24 and differ from each other by
  almost nothing (the bar already mostly off screen), so they subtract
  little. Normal frames (contrast 106) have d2 around 2.0 and d1 around
  1.09 (the clip's baseline median is 1.08).
* **Noise floor**: not the cause. `MIN_CONTRAST = 24` is the noise floor in
  the sense of the doc comment ("so a blank screen's noise is not
  inflated"); it is used here as intended, but 24 is lower than the
  scene's real range, so a mostly blank frame with a moving object leaving
  is exactly the case it amplifies.

## Cause: scene or scorer?

Both contribute, and the weight is on the scorer:

* The scene makes the contrast unstable: dark background with 4960 of
  76800 grid pixels (6.5 %) lit; `p95 - p5` is therefore 106 only while the
  bar plus the static items cover more than 5 % and collapses to 0-4 as
  soon as the bar's visible area is too small to keep the lit share above 5 %
  (observed at frame 130, where the bar is partly out). A real
  UI with 6 % sparse content would be equally unstable, but a real screen
  is rarely that sparse.
* The scorer takes a metric that jumps (a percentile cut) as the divisor of
  every pair, and takes the max of the two frames' contrasts (so the
  floor wins only when both frames are collapsed; that is the case here
  because the collapse lasts 6+ frames). The score is then not invariant
  to the content leaving the screen: the same bar movement scores 2.2
  while the bar is in view and 9.9 when it is leaving.

It is therefore not a too-low noise floor of the scene generation (no
noise is added to the clip), and not a luminance step: the step is
2.4 grey levels over two frames in an unchanged scene. It is the contrast
divisor that was floored at 24.

## Recommendation for a-analysis

1. **Leave the constants.** 8.0 and 2.0 are not shown wrong by this clip:
   the clip is a worst case of the contrast collapse and the other
   synthetic clips (dip 29.0/13.6, black 39.1, tear 10.9) keep their
   separation. A threshold change would hide the symptom (8.2 -> e.g. 8.5)
   without removing the cause, and the next 9.9-style frame would pass it.
2. **Do not count `smooth`'s 8.2 as evidence about real footage** in
   glitch-tuning-2.md; write it as "synthetic, sparse content leaving the
   screen, contrast floor 24 amplifies 4.4x".
3. **Check real footage for the mechanism, not for the number.** In the
   real clips (RT1170, MCXN947) list frames where `contrast` < 24 (the
   `MIN_CONTRAST` floor active) and whether any event sits in them. If
   real screens never reach the floor, leave the scorer alone. If they do
   (a dark screen with a sparse bright item moving out), test a scorer
   change against that footage first, for example taking the contrast from
   the max over the ring (the last six frames) or a robust span such as
   `p99 - p1`, so that one object leaving does not rescale the whole
   difference; failing-first test on a cut fixture, per the plan goal.
4. If the owner prefers a fixture-only fix: widen the bar (or add static
   content) in `make.sh` so that it never drops below the 5 % cut, but that
   changes fixtures and `expected.json`, which are outside this item and
   would hide the finder's behaviour rather than fix it.

## Open point

Not measured: the exact number of grey levels per pixel changed by the bar
over 131 -> 133 (about 2.4 is computed back from 9.89 at c = 24, not read
from the pixels), and whether any real recording reaches the 24 floor.
