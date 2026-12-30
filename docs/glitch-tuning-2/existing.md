# Existing footage rescored against 8.0 and 2.0 (glitch-tuning-2, item a-existing-footage)

This is **existing footage rescored on the host. No new recordings were made**,
no device was used, and no constant, source or test was changed.
Thresholds: `GLITCH_THRESHOLD = 8.0` (an event is a GLITCH) and
`MIN_EVENT_SCORE = 2.0` (an event is reported at all, `src/glitch.rs`).

## Result in short

**The repository holds no real recorded video.** Every video file in git is
synthetic or an encoder test clip. The real camera material is stills (JPEG)
plus the scores that the real recordings produced, which were copied into
prose in `docs/recording-check.md`. The real MP4s themselves were deleted by
retention or never committed, so the real-camera scores below are quoted from
that note and **could not be rescored**.

## Inventory

| File(s) | What it is | Real camera video? |
|---|---|---|
| `tests/fixtures/glitch-clip/{smooth,dip,black,tear,band}.mp4` | 320x240, 60 fps, 240 frames, made by `make.sh` from ffmpeg lavfi sources (`expected.json`) | No, synthetic |
| `tests/fixtures/mp4/clip_64x48_30f_gop15.h264` | 30 frames 64x48 x264 of a lavfi box, an encoder/muxer test clip (`tests/mp4_ffprobe.rs`). Raw Annex-B, 1104 bytes | No, encoder test |
| `tests/fixtures/am62p_*.jpg`, `am62p_region*`, `lens_am62p_*`, `lens_tv01_*`, `scene0*`, `tv02_*` | Real camera stills (tailvision-01, tailvision-am62p, tailvision-02), 2304x1296 or 4608x2592 | Real, but a single frame each, nothing to score over time |
| `docs/recording-check/**.jpg`, `docs/recording-check.md` | Real stills cut from real recordings, with the on-board and host-side finder outputs written down | Stills and numbers only; MP4s not in the repository |
| `tests/record_report_am62p.rs`, `tests/am62p_flicker_*.rs` | Use synthetic `Event` lists and generated frames, no footage | No |
| `tests/fixtures/tv02_*` | Left to #472 (not touched) | n/a |

## Tooling

* ffmpeg/ffprobe: `ffmpeg version 7.0.2-static https://johnvansickle.com/ffmpeg/`
  (and `ffprobe version 7.0.2-static`), x86_64, from
  `https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz`,
  in `$CONNECTED_DEPS_DIR/ffmpeg/x/` (outside the repository).
* Commands (rustc 1.100.1; `--json` event counts were read from the output):

```text
cargo run --bin glitch_scan -- tests/fixtures/glitch-clip/<clip>.mp4 --ffmpeg $CONNECTED_DEPS_DIR/ffmpeg/x/ffmpeg
cargo run --bin glitch_scan -- tests/fixtures/glitch-clip/<clip>.mp4 --json --ffmpeg $CONNECTED_DEPS_DIR/ffmpeg/x/ffmpeg
```

## Rescored: the synthetic clips (for reference only, not real footage)

`glitch_scan` lists at most 5 events per clip, so "events" below is that list.
Baseline is the d1 noise, in percent of contrast.

| Clip | Truth (`expected.json`) | Baseline median / p95 / max | Event scores | >= 2.0 | >= 8.0 |
|---|---|---|---|---|---|
| smooth | none | 1.08 / 4.53 / 5.98 | 8.2, 6.7, 6.7, 6.6, 6.6 | 5 | **1 (false positive)** |
| dip | 3-frame 40 % dip at frames 60-62 | 1.08 / 4.53 / 15.52 | 29.0 (f63, end of dip), 13.6 (f60), 8.2, 6.7, 6.7 | 5 | 3 (2 real, 1 as in smooth) |
| black | 1 black frame at f120 | 1.08 / 4.53 / 17.70 | 39.1 (f120), 8.2, 6.7, 6.7, 6.6 | 5 | 2 (1 real, 1 as in smooth) |
| tear | torn frame at f180 | 1.08 / 4.53 / 5.98 | 10.9 (f180), 8.2, 6.7, 6.7, 6.6 | 5 | 2 (1 real, 1 as in smooth) |
| band | none (banding negative control) | 1.08 / 1.62 / 2.69 | 2.1 (f132) | 1 | 0 |

The 8.2 / 6.7 / 6.7 / 6.6 / 6.6 events at frames 132, 141, 199, 9, 209 appear
in all four clips that have the sweeping bar: they are the animation (bar
wrap) hitting the finder, not a glitch. The 8.2 at frame 132 is just above the
threshold in a clip with no glitch. This is a property of the synthetic
scene (an animated bar over a mostly static screen), so it says little about
real footage, but it shows the 8.0 margin is thin there. The 2.0 band-clip
event (2.1 at f132) is the same frame, so even the negative control reaches
2.0 and not 8.0.

## Real camera scores, quoted from `docs/recording-check.md` (not rescored)

All with threshold 8; scores are percent of contrast. "Real?" is what the note
says the event was.

| Recording (note section) | Baseline | Events | Real? | >= 2.0 | >= 8.0 |
|---|---|---|---|---|---|
| rec3, 120 fps fast, gain 512 | p95 21.4-34.8 | 5 weak: 3.4, 3.2, 3.1, 2.9, 2.7 | animation/noise, class "not a glitch" | 5 | 0 |
| rec5, 30 fps locked, gain 512 | p95 13.2-13.8 | f161 **9.9**, then 7.1, 5.5, 5.3, 5.1 | f161: noise only, nothing on the panel (false positive) | 5 | **1 (false positive)** |
| rec1, real 3.2 s panel blanking, gain 512 | box noise 26-30 % (p95 26.3) | on-board: none; host `glitch_scan`: 5 weak 3.4-4.6 at I-frames (f90, 210, 240, 270, 420) | real blanking **missed**; events are encoder I-frame noise | 5 | 0 (miss) |
| try 1 (unlit TFT, AM62P) | noise, gain-dominated | f343 **9.8** (d_prev 29.5, d_next 17.8) | not screen content (TFT is off); possibly next to a camera-dropped frame | 1+ | **1 (false positive)** |
| try 8 (room light off) | 26 % after the step | f279 **10.8**, dip -61 % lasting | real change (lights off), classed `dip`, not a one-frame glitch | 1 | 1 (real UI/scene change) |
| five AM62P recordings, 85 s / 4,569 frames | gain 16 noise | 4 weak events, 2.6-5.1, all in the first 0.45 s | camera start-up exposure settling | 4 | 0 |
| injected frames in rec (verify02, frames 300 and 600) | noisy | found at exactly those frames, 4.7-8.3 times over threshold; the untouched file has nothing above 2.5 | known injected glitches | 2 | 2 (true positives) |
| further single-event reports (frame 29: 4.9; frame 37: 6.4, later run 7.9; frame 37 at 0.40 s: 3.5) | | as listed | brightness dips / exposure changes, classed `jump`/`dip`/`flicker`, all `weak` | 3 | 0 |

Tally of the rows above that the note itself classifies: noise or
non-glitch events at or over 8.0: 2 (rec5 f161 9.9, try 1 f343 9.8); real
changes over 8.0: 1 (try 8, light off, 10.8) plus the 2 injected glitches;
one real event (the 3.2 s blanking) fell below the noise baseline and was
missed. The dark, high-gain scene puts the baseline (13-30 %) above 8.0, so
8.0 is exceeded by noise there and a real small-step event is lost; the note
says `calibrate_camera` plus `full_exposure:false` keeps gain 16. These
counts are taken from the note's text and were not recomputed.

## Not possible from what is in the repository

* No real clip can be rescored with `glitch_scan`, so no new numbers for
  real footage exist in this item. The 2.0 and 8.0 constants therefore are
  neither confirmed nor refuted by this item; the real numbers above are the
  ones `docs/recording-check.md` already holds.
* The rec5 f161 and try 1 f343 false positives (9.9, 9.8) are the strongest
  hints that 8.0 is exceeded by real noise at gain 512, but they were at
  gain 512 in a dark room, a condition `full_exposure:false` avoids.
* The synthetic `smooth` clip reaches 8.2 (> 8.0) with no glitch, a
  false positive of the existing constants against `expected.json`, which says the finder "must report nothing
  here". Not changed; for the planner and a-analysis.

**Mechanism of the synthetic 8.2.** The 8.2 is a `jump` event at frame 132
of `smooth.mp4`, caused by an edge-clipped exit, not by a luminance step. The
sweeping bar leaves the screen, the bar plus the two static items then cover
only just under the 5 % percentile cut and the frame's contrast (`p95 - p5`)
falls from 106 to 0-4 in one frame. The cut is crossed when the bar shows
about 21.3 px of its 40 px width (derivation below; this replaces the earlier
"14 px against 12 px", which could not be reproduced). `pair_diff` then divides by the floor
`MIN_CONTRAST = 24` instead of 106, which scales the differences by 4.4x
(true about 2.2 % of contrast, scored 9.9 %, event score 8.2). The full
trace and reproduction (`glitch_scan`, §1 of that doc) are in
[smooth-fp.md](smooth-fp.md); its recommendation is to leave
`GLITCH_THRESHOLD` (8.0) and `MIN_EVENT_SCORE` (2.0) unchanged
([Recommendation for a-analysis](smooth-fp.md#recommendation-for-a-analysis)).
The smooth scene's `expected.json` ("must report nothing") therefore does
not match the current scorer; it is left unchanged on purpose.

**Derivation of the clip point (re-done in smooth-fp-close, from `make.sh`
and `Frame::fill`).** `Frame::fill` takes the 5th and 95th percentile of the
grid; the 5 % target is `ceil(N * 5 / 100)` pixels. Lit pixels in the
scene: green square 40x40 = 1600, grey underline 120x8 = 960, so 2560 of
76800 (the grid count smooth-fp.md uses), against a 5 % target of 3840. The
bar is 60 rows high, so it must show more than (3840 - 2560) / 60 = 21.3
columns to keep the lit share above 5 %. The bar's x is `mod(t*360,400)-80`
(6 px per frame), so the visible width is 26 px at frame 129 (x = 294,
contrast 106), 20 px at frame 130 (x = 300, contrast 4); on re-entry it is
18 px at frame 143 (contrast 4) and 24 px at frame 144 (contrast 106).
Those four frames match the contrast column of the trace in smooth-fp.md. The
ratio is the same on a 160x120 grid (640 + 30 per column against 960). It
is a hand calculation checked against those four contrast values; the
exact 14 px and 12 px of the earlier item were not found by it.

**Contrast of the real clips against `MIN_CONTRAST = 24`** (measured by
printing `Frame::contrast` for every frame in a throwaway patch of
`Frame::fill`, not committed; `glitch_scan` with ffmpeg 7.0.2-static from
`$CONNECTED_DEPS_DIR/ffmpeg-static/x/`):

| Real clip | Frames | Contrast min / median / max | Frames under 24 |
|---|---|---|---|
| `tests/fixtures/glitch-real/rt1170/quiet.mp4` (lit RT1170 LCD, default analysis size and `--max 152x264`, same values) | 26 | 159 / 160 / 161 | 0 |

For comparison, the synthetic `smooth.mp4`: min 0, median 106, max 106.
This clip is the only real video in the repository (see Inventory); the
real recordings quoted above are not in git, so their contrast was not
measured. **Verdict: no real clip in the repository comes near the floor**
(159 against 24, 6.6 times over), so the term behind the synthetic 8.2 (the
floor replacing a collapsed contrast) is never active on the real footage
available. This does not show it cannot occur on a very sparse real screen.

Still unmeasured (as marked in smooth-fp.md): the grey-level change of the
bar's exit (about 2.4 levels per pixel is only computed back from 9.89 at
c = 24, not read from pixels).
