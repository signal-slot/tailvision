# Glitch finder tuning note

Status: **the glitch finder is not implemented on this base.** There is no
`src/glitch.rs` and there are no `glitch_*` modules at commit `b1dd22d`. The
finder is a separate plan item (`glitch-finder`) still in review. This note
therefore does not name any score field, threshold or parameter, and it
gives no defaults. Every such item below says "not implemented on this base".
Update this file with the real names and defaults from the code once the
module has landed.

## Scores and units

| Item | On this base |
|---|---|
| Per-frame difference score and its unit | not implemented on this base |
| Neighbour-difference score (frame differs from both neighbours) | not implemented on this base |
| Baseline (for example a p95 of the scores) and how it is computed | not implemented on this base |
| Event threshold, as a multiple of the baseline or absolute | not implemented on this base |
| Minimum event length / merge gap | not implemented on this base |

## Concepts the finder is meant to separate

These describe the intended behaviour from the plan. They are not a
description of code.

- **One-frame spike.** Frame N differs strongly from N-1 and from N+1, while
  N-1 and N+1 resemble each other. The difference signal shows two large
  values in a row, then returns to baseline.
- **Step (UI page change).** Frame N differs from N-1, but N+1 resembles N.
  One large difference, and the content afterwards stays changed.
- **Smooth animation.** Many consecutive frames each differ a little from
  the previous one. The scores stay near or somewhat above the baseline for
  a long run and no single frame stands out.
- **Rolling-shutter / refresh beat banding.** Bands drift at a steady rate
  across the whole screen, so the score is periodic and steady in every
  frame. A real glitch breaks that pattern and lasts one or a few frames.
  A steady, repeating score at a fixed period is banding, not an event.
  Modelling this (`src/banding.rs`, `src/refresh_measure.rs`) is not
  implemented on this base.

## Parameters to change

| Situation | Parameter | Default |
|---|---|---|
| Noisy camera (sensor noise, many false events) | not implemented on this base | not implemented on this base |
| Busy UI (animation, many real changes) | not implemented on this base | not implemented on this base |
| Region / detection reuse | `region` and `reuse_detection` of `take_screenshot` exist in the existing tools; their use by the finder is not implemented on this base | see the existing tool definitions |

## Worked example (synthetic, illustrative only)

The numbers below do not come from code. They show how a reader should
interpret a score series once the finder exists. Units are arbitrary,
and the baseline is assumed to be 2.0.

| Frame | Diff to previous | Diff to next | Reading |
|---|---|---|---|
| 100 | 1.8 | 2.1 | quiet, near baseline |
| 101 | 2.1 | 41.0 | start of change |
| 102 | 41.0 | 40.5 | differs from both neighbours: one-frame spike |
| 103 | 40.5 | 2.0 | back to normal; frame 101 and 103 alike |
| 200 | 2.0 | 38.0 | step: content before and after differ |
| 201 | 38.0 | 2.2 | and stays changed, so a UI page change |
| 300-340 | 3-6 each | 3-6 each | smooth animation: no single frame stands out |
| every 7th frame | 8.0 | 8.0 | periodic at a fixed rate: suspect banding |

## Open points for the owner

- Fill in real names, units and defaults after `glitch-finder` lands.
- Camera noise and exposure settings are outside this file's scope.
