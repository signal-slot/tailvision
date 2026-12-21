# Glitch finder tuning note

Status: describes `src/glitch.rs`, `src/glitch_period.rs` and `src/banding.rs`
as they are on this branch. Every number below is a constant in that code or
a line of output from its tests (`cargo test --release glitch`,
`tests/am62p_flicker_sim.rs`). If a constant changes, change this note.

The finder has **no run-time tuning knobs except `Config::max_events`**
(default 5). Thresholds are constants; "tuning" means reading the scores
against them and the baseline, as described below.

## Scores and units

All frame differences are computed on the screen region's luma, block-averaged
to a grid of at most 160x120. Two frames are compared row by row after each
row's mean brightness is equalised (gains clamped to 0.5..2), so banding,
backlight flicker and exposure ramps cancel and only content changes count.

| Field | Meaning | Unit |
|---|---|---|
| `d1` (per frame, internal) | difference between a frame and the one before | % of the screen's contrast; 100 = an inverted screen |
| `Contrast` | p95 - p5 of the grid luma, never below `MIN_CONTRAST` = 24 levels (so a near-blank screen's noise is not inflated) | luma levels |
| `Event.score` | ranking score. Transient/tear: per tile `min(d_prev, d_next) - d_skip`, then the mean of the worst tile and the average positive tile | % of contrast |
| `d_prev` | difference to the frame before the event | % of contrast |
| `d_next` | difference to the frame after the event | % of contrast |
| `d_skip` | frame before vs frame after (the event removed). Low = the neighbours agree | % of contrast |
| `brightness_delta` | mean luma of the event frame minus the frame before | luma levels (0..255) |
| `rows_affected` | fraction of the region's rows affected | 0..1 (shown as %) |
| `Kind` | how it was found: `transient` (1-2 frame corruption), `flicker` (brightness steps up/down for 1-3 frames and returns), `tear` (a horizontal band explained by a shift), `jump` (abrupt change that lasts: `d(t-1,t+1) - max(d(t-3,t-1), d(t+1,t+3))`) | |
| `Class` | what it looks like; shape scores 0..1 (`brightness`, `blank`, `band`, `tear`, `shift`, `local`) plus `banding` and `animation`; the first of black/blank, dip/rise, tear, shift, band, local reaching 0.5 is the shape, otherwise `other` | |

**Flicker events are different:** their `score`, `d_prev`, `d_next`, `d_skip`
are brightness steps in **% of the region's mean brightness**, not % of
contrast. A 25 % backlight dip scores about 25 on a dark and a bright screen
alike.

## Baseline (the p95)

For every frame pair the finder adds the whole-region `d1` to a histogram of
4000 bins of 0.05 % (range 0..200 %); nothing grows with the recording
length. At the end `Report.baseline` holds:

- `median` = the 50th percentile of `d1`,
- `p95` = the 95th percentile: the smallest bin whose cumulative count reaches
  `ceil(0.95 * n)`, reported at the bin centre `(i + 0.5) * 0.05`, capped at
  the largest value seen,
- `max` = the largest `d1`.

Animation shows up here, not in the event scores: a steady scroll gives
`d_prev ~ d_next ~ d_skip`, so the transient scores stay near zero while the
baseline rises (about 3 in the synthetic animation tests, 0.4-0.6 on a static
or dark screen).

## Thresholds and defaults

| Constant | Value | Effect |
|---|---|---|
| `GLITCH_THRESHOLD` | 8.0 | `score >= 8` = glitch. Below is shown as "(weak)". The synthetic animation and banding sequences in the tests stay below 1. |
| `MIN_EVENT_SCORE` | 2.0 | candidates below this are not kept at all |
| `NEAR` | 2 frames | events closer than this are one incident |
| `Config::max_events` | 5 | events kept in the report, worst first |
| `MIN_CONTRAST` | 24 luma levels | contrast floor |
| `GRID_MAX_W` x `GRID_MAX_H` | 160 x 120 | analysis grid |
| `RING` | 5 frames | analysis window (stills of before / event / after are kept for the top events) |
| `BASE_STEP`, `BASE_BINS` | 0.05 %, 4000 | baseline histogram |

Relabelling at the end (`relabel`), once baseline and banding are known:

- **Animation:** a weak event (`score < 8`) whose `max(d_prev, d_next)` is
  within `1.5 * baseline.p95 + 1.0` (flicker events excluded), or that is
  steady motion (the event frame is the frame before moved one way and the
  frame after moved on the same way), becomes `animation`, unless it looks
  like a dip, rise, black or blank frame. `Class::is_glitch` is false for it.
- **Banding:** a weak (`score < 8`) dip/rise/band/other whose row pattern has
  the detected banding's period (within 15 %) and whose mean brightness
  barely moved (less than `0.25 * strength + 0.02`; fully rejected from
  `0.5 * strength + 0.04`) becomes `banding`.
- An event at or above 8 is **never** relabelled animation or banding.

### Noisy camera (many weak events)

Sensor noise raises the baseline and produces weak events at 2..8. There is
no switch: read the report as "score >= 8 only". Weak events inside
`1.5 * p95 + 1` are already relabelled `animation`. A noisy recording shows a
high `baseline.p95` in the summary line; if p95 itself approaches 8 the
region is too noisy (too small, too dark or out of focus) for one-frame
detection and the recording should be repeated with a larger region
(`region`, `reuse_detection`) or better exposure rather than a lower
threshold. `MIN_CONTRAST` already protects dark, near-blank screens.

### Busy UI (animation, many real changes)

Animation raises `baseline.median` and `p95`, and the `1.5 * p95 + 1` rule
widens with it, so smooth animation is excluded automatically. An abrupt page
change shows as a `jump` (one large `d_prev`, `d_next` near the baseline,
`d_skip` large): that is a step, not corruption. Only events with `score >= 8`
where `d_prev` and `d_next` are both high while `d_skip` is low are
one-frame corruption. Raise `max_events` (in the
code's `Config`) if a busy UI fills the top 5 with page changes.

### Region / detection reuse

The finder works on the luma region the recorder gives it (at most about
320x240, the same region for the whole recording). The region comes from the
same detection as `take_screenshot`; `region` and `reuse_detection` have the
same meaning as there. The AM62P case uses a region of about 470x410 px of
luma before the downsample.

## Banding rule

Rolling shutter against LCD refresh or backlight PWM paints horizontal bands
that drift steadily frame to frame (`src/banding.rs`: spacing `1 / (f * tl)`
rows, drift `-wrap(f * Tf) * spacing` rows per frame, contrast
`|sinc(f * E)|`; an exposure that is a whole number of flicker periods cancels
the fundamental).

The finder detects it on the log ratio of consecutive row-mean profiles,
searching one periodic component (period 4 grid rows .. a quarter of the
height). It reports `Banding` (period in rows, drift in rows/frame, strength
as a fraction of brightness) only if

1. at least 8 frame pairs were analysed,
2. the same period (a window of three neighbouring frequency bins) is found in
   at least **50 %** of them, and
3. the phase step is consistent: the vector sum of the unit phases has length
   at least **60 %** of that count.

Static banding (no drift) is the same in every frame, invisible to the
differences and not reported. Banding is factored out of the scores. The
standalone model `banding::estimate` calls a pattern steady at
`STEADY_THRESHOLD` = 0.8 steadiness, and lists `break_frames` where one frame
breaks the pattern. Rule of thumb: a steady pattern at a fixed period in
**every** frame is banding; a real glitch lasts one to a few frames and breaks
it.

## Worked examples (real output)

From `cargo test --release glitch -- --nocapture` (synthetic frames at
320x240, 30 fps; the numbers are the finder's own output):

| Scenario | Baseline median / p95 / max | Frame | Kind | Score | d_prev | d_next | d_skip | Reading |
|---|---|---|---|---|---|---|---|---|
| inverted frame (`glitch_inverted_frame`) | 3.0 / 3.6 / 58.3 | 40 | transient | 76.3 | 58.3 | 58.2 | 4.0 | differs from both neighbours, which agree: one-frame corruption |
| corrupted block, 5 % of screen (`glitch_corrupted_block`) | 3.0 / 3.6 / 4.9 | 50 | transient | 14.2 | 4.9 | 4.9 | 4.0 | small `d`, but score 14 >= 8 and class `local` |
| torn frame (`glitch_torn_frame`) | 3.0 / 3.5 / 7.1 | 45 | tear | 26.5 | 6.5 | 7.1 | 4.6 | tear at row 120, bottom shifted dx=+8 |
| 2-frame brightness rise (`glitch_two_frame_flicker`) | 3.0 / 3.2 / 3.7 | 60 | flicker | 25.2 | 27.5 | 26.4 | 1.2 | +28 % for 2 frames (values in % of mean brightness) |
| screen switch (`glitch_jump_screen_switch`) | 3.0 / 3.2 / 46.9 | 30 | jump | 42.8 | 46.9 | 0.6 | 46.9 | `d_skip` as large as `d_prev`: the change stays, a UI page change |
| static screen (`glitch_static_screen`) | 0.6 / 0.6 / 0.6 | - | - | - | - | - | - | no events |

How to read them:

- **One-frame corruption:** `d_prev` and `d_next` both high, `d_skip` low
  (neighbours agree), `score >= 8`, class a glitch class, area limited or
  whole-screen with one frame duration.
- **Step (UI page change / screen switch):** one big `d_prev` (or `d_skip` as
  big as `d_prev`), `d_next` at the baseline; kind `jump`.
- **Smooth animation:** `d_prev ~ d_next ~ d_skip` near the baseline, score
  below 8, class `animation`.
- **Banding:** `banding` line in the summary, weak events with a high `banding`
  class score, never above 8.

Always compare to the baseline line first: an event score far above
`baseline.p95` and above 8 is real; one inside `1.5 * p95 + 1` is noise.

### AM62P: dark scene, an event about every 2 s

`tests/am62p_flicker_sim.rs` synthesises the measured AM62P flicker (the
screen goes dark for 2-3 frames about every 1.85 s, 470x410 px region with a
moving element, mild noise, steady banding) and runs it through the finder
and `glitch_period::analyze`. Real output at 56 fps:

```
== 56 fps: 1008 frames, 9 injected, baseline median 0.38 p95 0.53 max 0.74
inj_frame dur | found_frame frames score  class   kind
       58   2 |          58      2   40.1  dip     flicker
      162   2 |         162      2   40.1  dip     flicker
      263   3 |         263      3   40.1  dip     flicker
   ...
period 1.866 s jitter Some(62500) us, occurrences 9, periodic: 9 occurrences every 1.87 s (±0.06 s), each 2-3 frames (36-54 ms)
```

At 30 fps the same scenario gives 9 occurrences, period 1.900 s, jitter
50 ms, each 1-2 frames (33-67 ms), score 40.0-40.2, class `dip`.

How to read it:

- The scene is dark and calm: the baseline is 0.4-0.5 (`median 0.38`, `p95 0.53`),
  far below 8. The events are score about 40 (a roughly 40 % brightness dip,
  flicker kind, in % of mean brightness), 75 times the p95. They are glitches,
  not noise or animation.
- `glitch_period::analyze` merges events on consecutive frames into one
  occurrence, takes the **median interval** as the period (timestamps, so
  dropped frames do not distort it) and the **MAD of the per-period-normalised
  intervals** as jitter. It says `periodic` only when **all** of these hold
  (`src/glitch_period.rs`): at least `MIN_OCCURRENCES` = **4** occurrences,
  jitter at most `JITTER_LIMIT` = **15 %** of the period, the worst single
  interval (per period spanned) within `MAX_DEV_LIMIT` = **30 %** of the
  period, and missing slots at most `MISSING_LIMIT` = **34 %** of the
  occurrences. Here: 1.87 s +- 0.06 s, so about every 2 s, 2-3 frames
  (36-54 ms) long.
- Duration in frames depends on the frame rate: 1-2 frames at 30 fps,
  2-3 at 56 fps, so quote milliseconds.
- `missing_count` ("N expected occurrence(s) missing") is reliable since
  `period-slot-fix` (cumulative slot fitting). In
  `tests/am62p_flicker_variants.rs` all 9 injected events give `missing 0`,
  and two deliberately skipped events in 20 s give `missing_count == 2`.
  Slots that fall into a dropped-frame gap are not counted; the text says
  "N slot(s) fall in dropped frames" instead.

### How long to record for a period

Periodicity needs **at least 4 occurrences**. With fewer, the summary says
"not periodic" (or "single occurrence") even for a perfectly regular event,
so a short recording cannot confirm a period. Record at least about **4x the
expected period**, and more for margin: the AM62P's ~2 s needs at least about
8 s, so use **10-20 s** (`am62p_flicker_variants` and the simulation use 20 s,
9 occurrences). One missed occurrence in a short run also weighs more against
the 34 % missing limit.

## Event split across camera frames (phase)

A brief event starts at a random point of a camera frame, so its energy is
split over two (or three) frames and the steps into and out of it are
half-way steps. Since `glitch-phase-fix` (`phase_split` in `src/glitch.rs`)
such an event is reported **once**, as `flicker`:

- `seq` / `pts` is its **first affected frame**.
- `frames` counts every frame of the run whose deviation from the frame
  before is at least `SPLIT_EDGE` = **15 %** of the peak (in the peak's
  direction); an edge frame with only a sliver (or noise) belongs to
  before/after and is not counted. Run lengths of 1..=3 frames are tried.
- `score` is the **peak dip** (strongest frame), judged against the frames just
  outside the run: `min(peak - before, peak - after) - |after - before|`,
  minus how far the inner frames fall short of the peak, in % of the mean
  brightness (floor `MIN_CONTRAST`). A fully-on plateau scores the same way.

Before the fix such events scored "weak" (`tests/am62p_flicker_variants.rs`:
6.4 for a -23 % dip at 40 fps, 3.2 at 30 fps, 4.5 for the band variant) or
were missed; the `random_phase_*` tests (+-20 ms jitter) now find every event
once with `missing 0`. Because the frame count depends on the phase, quote
the duration in ms and expect 1-2 frames at 30-40 fps for a 1-2 panel-frame
event (e.g. "each 1-2 frames (33-67 ms)").

## Dark scene, high gain

`tests/glitch_dark_scene.rs` (200x150 dim screen, mean luma about 30, 20 s at
30 fps, a -30 % dip every 2 s, 10 injected) shows what gain does. Noise
raises the baseline and eats the ratio of event score to `baseline.p95`, but
the absolute 8 % threshold still separates the dips from noise:

| Gain (sigma at luma 30) | Noise only: p95 / max event score | With dips: p95 | Weakest dip score / p95 | Found / spurious |
|---|---|---|---|---|
| 1x (1.5) | 3.88 / 2.07 | 3.88 | **7.7** | 10/10, 0 |
| 8x (4.2) | 10.12 / 2.11 | 10.18 | 2.9 | 10/10, 0 |
| 32x (8.5) | 19.18 / 4.05 | 19.18 | **1.5** | 10/10, 0 |

How to read it:

- At high gain the **score/p95 ratio is no guide**: it falls from 7.7 to 1.5,
  and `baseline.p95` (19) is well above the 8 threshold. The p95 rule
  "p95 approaching 8 means too noisy" is therefore a warning about margin, not
  proof that dips are lost: in this test all 10 dips are still found with no
  spurious event, because noise-only event scores stay below 8 (max 4.05 at
  32x) while the dips score above it.
- Weak events inside `1.5 * p95 + 1` are relabelled `animation`; a dip with
  score >= 8 is never relabelled.
- The margin shrinks with gain, though. The ignored sweep
  (`dip_detection_limit_sweep`, sigma 12..64) finds where a 30 % dip is lost.
  Prefer lower gain or a larger region (`region`, `reuse_detection`) when the
  scene is dark; the AM62P is watched at about 304 gain.


## Open points

- The thresholds (8.0 and 2.0) come from synthetic scenarios; they have not
  been re-measured on tailvision camera footage in this note (`ffmpeg` was
  not available on the machine that filled it in, so
  `tests/glitch_clip_fixture.rs` skipped its decoding checks).
- Camera noise and exposure settings are outside this file's scope.
