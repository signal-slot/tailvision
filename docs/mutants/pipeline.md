# Mutation testing: src/pipeline.rs

Owner: **unowned**. `pipeline.rs` has no video-recording code (capture -> decode -> detect -> rectify -> JPEG, the corner cache, `describe`), so none of its gaps belong to #495.

## Run

- Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --root "$TMPDIR/tools"`), stable x86_64-unknown-linux-gnu, host only.
- Command:

  ```
  cargo mutants --file src/pipeline.rs --jobs 4 --timeout 120 --build-timeout 600 \
      --output "$TMPDIR/mutants2" -- --bin tailvision -- pipeline::
  ```

- Wall time: 24 min 30 s (4 jobs, machine shared with other measurement items).
- Mutants: 56. **Caught 33, missed 10, timeout 0, unviable 13.**

### What was scoped, and why

The test run is not the full `cargo test`. It is `cargo test --bin tailvision -- pipeline::`, i.e. only the unit tests of the binary crate whose path starts with `pipeline::`.

- A first run with the full `cargo test` was stopped by the session's time limit after 20 of 56 mutants, because each mutant rebuilds every integration-test binary.
- A second run with `--bin tailvision` (all unit tests) failed the baseline: the unmutated `screen::tests::*` take over 120 s under load.
- The integration tests in `tests/*.rs` drive the built binary or scripts and cannot reach `pipeline.rs`. In `src/`, only `main.rs` (`take_debug`, `take_screen`, `describe` in the MCP handlers) and `web.rs` (`CornerCache::default()`) use it. The only test there that goes near it is `web::tests` calling `take_screenshot` with no camera. That fails inside `capture::take_shot`, before any mutated line.
- So the `pipeline::` filter should lose no kills. It is not a literal full `cargo test`.

## Survivors (10 MISSED, 0 TIMEOUT)

| # | Mutant | Class | Reason |
|---|--------|-------|--------|
| 1 | 109:26 `p.0 < 0.0` -> `<=` | real gap | No test uses a corner exactly on x = 0; the test only uses -1.0 and -0.5. |
| 2 | 109:39 `p.1 < 0.0` -> `<=` | real gap | Same, for y = 0. |
| 3 | 109:52 `p.0 > w` -> `>=` | real gap | No test uses x == frame width; the test uses 101. |
| 4 | 109:63 `p.1 > h` -> `>=` | real gap | Same, for y == frame height. |
| 5 | 151:5 `frame_lens` -> `None` | real gap | The lens path (`req.lens` set) is never run in a unit test. `take_screen`/`take_debug` need a camera, and `frame_lens` is not called directly. |
| 6 | 161:33 `take_screen`: `t0.elapsed() - t_capture` -> `+` | equivalent (output) | `t_decode` is only used for the `tracing::info!` timing fields and for `t_detect`. It affects no returned value or error. |
| 7 | 164:33 `t0.elapsed() - t_capture - t_decode` first `-` -> `+` | equivalent (output) | `t_detect` is only logged. |
| 8 | 164:45 same expression, second `-` -> `+` | equivalent (output) | `t_detect` is only logged. |
| 9 | 226:24 `describe`: `fill < 0.15` -> `<=` | real gap | No test has a fill of exactly 0.15; the tests use 0.25, 0.01 and 0.98. |
| 10 | 228:20 `describe`: `fill > 0.85` -> `>=` | real gap | Same, for exactly 0.85. |

Notes on the equivalent ones (6-8): in `Duration`, `a + b` does not panic here, so the mutation changes only logged millisecond numbers. It could be killed only by capturing the tracing output, which is not worth a test. `take_screen`/`take_debug` themselves cannot run on the host (they call `capture::take_shot`, which needs a camera). Everything in them is covered only through the pure helpers (`pick`, `resolve_corners`, `describe`, `CornerCache`), and mutants of those helpers are mostly caught.

Counts: 7 real gaps, 3 equivalent (log-timing only).

## Failing-test sketches

All live in `src/pipeline.rs` `mod tests`, next to the existing tests. None has been written. Each one fails on the named mutant and passes on the current code.

1. **`manual_corners_on_the_frame_edge_are_accepted`** (kills 1-4)
   - Frame `RgbImage::new(100, 80)`, `ScreenRequest { manual_corners: Some([(0.0, 0.0), (100.0, 0.0), (100.0, 80.0), (0.0, 80.0)]), .. }`.
   - Assert `resolve_corners(..).is_ok()`, `src == Source::Manual`, and `cache.get((100, 80)).is_some()`.
   - Kills `<`->`<=` (x = 0 or y = 0 rejected) and `>`->`>=` (x = 100 or y = 80 rejected).
   - To pin each of the four operands separately, add one variant per axis, e.g. one corner (0.0, 40.0) only (kills 1), (50.0, 0.0) only (kills 2), (100.0, 40.0) only (kills 3), (50.0, 80.0) only (kills 4). The other corners stay inside the frame.

2. **`frame_lens_builds_the_profile_for_this_frame_size`** (kills 5)
   - Build a `ScreenRequest` with `lens: Some(<a real Profile from lens.rs>)`, a `capture::Shot` with `crop: None` (fill the other fields with dummies), and a 640x480 `RgbImage`.
   - Assert `frame_lens(&req, &shot, &frame).is_some()`, and that it equals `profile.at(640, 480, None)`. Compare a distinguishing output such as `undistort_point`, if `Lens` has no `PartialEq`.
   - A second assertion with `req.lens = None` -> `None`.
   - Needs a `Shot` constructor or a `#[cfg(test)]` default. If `Shot` is awkward to build, extract `frame_lens(lens, w, h, crop)` first. That is a refactor for the file's owner.

3. **`describe_hint_boundaries_are_exclusive`** (kills 9, 10)
   - `shot()` with `frame_size (100, 100)`.
   - Corners `quad(0,0,50,30)` -> area 1500 -> fill exactly 0.15: assert `!describe(&s).contains("small in the frame")`.
   - Corners `quad(0,0,100,85)` -> area 8500 -> fill exactly 0.85: assert `!describe(&s).contains("nearly fills")`.
   - Assert the hint appears for a slightly smaller or larger quad (e.g. 49x30, 100x86).
   - `1500/10000` and `8500/10000` round to the f32 literals 0.15/0.85. If the exact equality turns out not to hold, pick a frame size where `area / (w*h)` is exact, and state that in the test.

## Handoff

- Unowned file. All 7 gaps are cheap unit tests, in the same `mod tests`; none needs a camera or a device.
- The only structural obstacle is gap 5 (`capture::Shot` construction).
- `take_screen` / `take_debug` have no host coverage at all. A test seam (a trait or a closure for `take_shot`) would be needed for real coverage; this plan does not change code.

## Re-measured (plan #604, cargo-mutants 27.1.0)

Nothing ran on a board. Host only, cargo-mutants 27.1.0, `-C --bin=tailvision`, `CARGO_PROFILE_DEV_DEBUG=0`, `-- --bin tailvision pipeline::`. The final numbers (**220 mutants: 186 caught, 3 missed, 3 timeout, 28 unviable**) were measured at 6724bf9 and re-confirmed on the final integration tip by pipeline-final-measure; `src/pipeline.rs` has not changed since 6724bf9. The plan-wide before/after totals and verdicts are in [docs/mutation-4.md](../mutation-4.md) (mutation-4).

### The 3 survivors at the final tip, by function

Line numbers are those of the final tip (they differ from b1dd22d and from the intermediate runs below).

| Function | Line | Mutant | Verdict | Reason |
|----------|------|--------|---------|--------|
| `undistort_in_place` | 409 | `need[y + 1]` -> `need[y * 1]` (suffix minimum) | equivalent | The lens map is monotonic in y, so a row's own lowest source row is already at or below every later row's; the suffix minimum over `need[y + 1]` never changes the value, and `need[y]` itself gives the same result. `lowest_source_row_never_falls_as_the_output_row_goes_down` pins that premise over barrel, pincushion, extreme and NaN λ. |
| `clamp_u8` | 516 | `v < 255.0` -> `v <= 255.0` | equivalent | Differs only at exactly 255.0, where the mutant returns `255.0 as u8` = 255, the same as the else branch. |
| `clamp_u8` | 517 | `v > 0.0` -> `v >= 0.0` | equivalent | Differs only at exactly 0.0, where the mutant returns `0.0 as u8` = 0, the same as the else branch. |

None of the survivors is device-only. The 3 timeouts are hangs and count as caught: `undistort_in_place` line 427 (`done += 1` -> `*=`) and `ring_slots` lines 452 (`&&` -> `||`) and 453 (`+=` -> `*=`); see "caught by timeout" below.

### How the numbers got there

`pipeline.rs` changed since b1dd22d: `undistort_in_place`, `lowest_source_row`, `bilinear`, `clamp_u8` (#597 b-reduce) and `CornerCache::last` (#602) are new, so the mutant set grew from 56. Survivors are matched by function.

| Run | Mutants | Caught | Missed | Timeout | Unviable |
|-----|---------|--------|--------|---------|----------|
| b1dd22d (above) | 56 | 33 | 10 | 0 | 13 |
| Tip, with the 7 gap tests + `CornerCache::last` test | 215 | 170 | 14 | 3 | 28 |
| Tip, with all tests of this change | 220 | 186 | 3 | 3 | 28 |

(The 215-mutant run is the intermediate one: it measures the first set of tests and found the `undistort_in_place` / `lowest_source_row` / `clamp_u8` survivors that the doc above predates. 220 is 215 plus the mutants of the two small helpers extracted below.)

### Verdict per survivor of the original 10

| Function | Verdict | Test |
|----------|---------|------|
| `fit_to_frame` x4 (edge `<`/`>`) | caught | `manual_corners_on_the_frame_edge_are_accepted` (each axis pinned), `fit_to_frame_tolerance_is_two_percent_of_the_frame`, `fit_to_frame_rejects_a_corner_past_any_single_edge` |
| `frame_lens` -> `None` | caught | `frame_lens_builds_the_profile_for_this_frame_size` (size, crop, no lens) |
| `describe` `<`/`>` 0.15 / 0.85 | caught | `describe_hint_boundaries_are_exclusive` (100x100: 1500/10000 and 8500/10000 are the f32 literals exactly; asserted in the test) |
| `take_screen` timings x3 (`screen_from_shot` 301, 304 x2) | caught after a seam | The three `-` moved into `stage_times([Duration; 4])`, which `screen_from_shot` calls for the log fields; behaviour unchanged. `stage_times_are_the_gaps_between_the_marks` pins the values. |

### New survivors at the tip, by function

| Function | Mutants | Verdict | Test / reason |
|----------|---------|---------|---------------|
| `CornerCache::last` | (all) | caught | `cache_last_returns_the_quad_with_its_frame_size` |
| `undistort_in_place` `w == 0 \|\| h == 0` -> `&&` | 1 | caught | `undistort_in_place_returns_an_empty_frame_untouched` (a 0 x 5 frame underflows `w - 1` in `lowest_source_row`) |
| `undistort_in_place` ring size (`+`->`*`, `-`->`+`, `<=`->`>`, `y + 1`->`y * 1`) | 4 | caught after a seam | The sizing loop moved into `ring_slots(&need)`; a bigger ring gives the same picture, so only exact sizes tell it apart: `ring_slots_is_the_most_rows_pending_at_once`. `undistort_in_place_keeps_few_rows_pending` now calls it instead of keeping a copy of the loop. |
| `undistort_in_place` / `ring_slots` `&& -> \|\|` (413:25), `+= -> *=` (414, 432) | 3 | caught by timeout | `done` starts at 0 and `0 *= 1` stays 0; with `\|\|` the loop never ends (`need` ends in `i64::MAX`). The mutant never terminates, so the run is killed at the timeout. No test can fail faster than a hang. |
| `undistort_in_place` `need[y + 1]` -> `need[y * 1]` (the suffix minimum, 406 / now 409) | 1 | equivalent | `need[y]` is `min(need[y + 1], own)`. The lens map is monotonic in y (the camera y of a point at a given x only grows with y, also past the `disc` clamp and for NaN λ), so `own` is already below every later row's and the suffix minimum is a safeguard. `lowest_source_row_never_falls_as_the_output_row_goes_down` pins that premise over barrel, pincushion, extreme and NaN λ. No lens makes it differ, so no test can. |
| `lowest_source_row` (448, 452, 454, 459) | 4 | caught | `lowest_source_row_is_exact_on_small_frames_of_every_lens`: every row of 14 widths x 3 heights x 10 λ x 4 crops (optical centre inside, on the edge, outside) against the brute-force minimum. |
| `clamp_u8` `v < 255.0` -> `<=`, `v > 0.0` -> `>=` | 2 | equivalent | At exactly 255.0 the mutant takes the middle branch and returns `255.0 as u8` = 255, the same as the else branch; at exactly 0.0 it returns `0.0 as u8` = 0, the same as the else branch. No input differs. `clamp_u8_clamps_and_truncates` pins the behaviour. |

### Production changes

Two behaviour-preserving extractions, both only to make arithmetic observable: `stage_times` (the timing subtractions of `screen_from_shot`) and `ring_slots` (the ring-size loop of `undistort_in_place`). No fault was found.

### Handoff

3 missed remain, all equivalent (above), plus 3 timeouts that are hangs (caught). Nothing is device-only. `take_screen` / `take_debug` themselves still have no host coverage (they call `capture::take_shot`); that is unchanged.

(The tip before any of these tests was not measured on its own: the first run already included the 7-gap tests, so "before" for the new functions is the 215-mutant row.)
