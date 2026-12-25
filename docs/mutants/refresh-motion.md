# Mutation testing: src/refresh_measure.rs and src/scene_motion.rs

First cargo-mutants measurement of these two modules (plan #545 never
measured them). Tool: cargo-mutants 27.1.0
(`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`),
x86_64 host, measured at main `610218e`. Nothing ran on a board: both modules
are pure functions over synthetic luma frames and row profiles.

Command (`$TMPDIR` is the task's own directory, never `/tmp`):

```
CARGO_PROFILE_DEV_DEBUG=0 $CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants \
  --file src/refresh_measure.rs --file src/scene_motion.rs -j 2 \
  -C --bin=tailvision --output "$TMPDIR/mout" \
  -- --bin tailvision -- refresh_measure:: scene_motion::
```

Notes on the invocation:

* `cargo test` takes one test name, so the two filters go after a second
  `--` (the first `--` ends cargo-mutants' options and starts cargo's; the
  second starts the test binary's). `-- --bin tailvision refresh_measure::
  scene_motion::` fails with "unexpected argument".
* Do **not** set `CARGO_TARGET_DIR` with `-j 2`. All mutated copies then share
  one target directory and cargo treats the mutated tree as fresh ("Finished
  in 0.05s"), so the unmutated tests run and almost every mutant is falsely
  "missed" (a first attempt showed 118 missed, including mutants that cannot
  compile). Without it each job builds in its own copy under `$TMPDIR`.

## Totals

| file | mutants | caught before | missed before | unviable | caught after | missed after |
|---|---|---|---|---|---|---|
| src/refresh_measure.rs | 262 | 157 | 102 | 3 | 252 | 7 |
| src/scene_motion.rs | 123 | 95 | 25 | 3 | 119 | 1 |
| total | 385 | 252 | 127 | 6 | 371 | 8 |

No timeouts. Unviable (`Default::default()` replacements that do not
compile): `RefreshReport::none`, `measure`, `fits_band_pattern`,
`SceneMotion::push`, `SceneMotion::summary`, and one `>=` -> `<` in
`SceneMotion::sad` (`src/scene_motion.rs:224:21`) that cargo-mutants reports
unviable.

Tests: 12 before; now 37 under `refresh_measure:: scene_motion::`
(20 + 17).

## Verdicts

Every one of the 127 first-run survivors, keyed by function. "real gap" means
a host test can observe it; each was killed by the test named, and each of
those tests fails on the mutant (the re-measure above is the proof: the
mutants are in the first list and absent from the second).

| function | survivors | verdict | killed by |
|---|---|---|---|
| `row_profile` | 6 | real gap (size guard, row mean divisor) | `row_profile_removes_the_mean_and_checks_the_size` |
| `rms` | 4 | real gap (empty, `/ len`, constant replacement) | `rms_is_the_root_mean_square` |
| `dominant_period` (guards `n < 8`, `rms < MIN_RMS`) | 5 | real gap | `dominant_period_needs_eight_rows_and_enough_rms` (the floor is hit exactly: `[a,a,-a,-a]` has rms `a`) |
| `dominant_period` (frequency grid, coarse pass, keep threshold, fine pass) | 29 killed | real gap | `dominant_period_values_are_exact_on_the_search_grid` (pinned period and share), `coarse_search_finds_what_the_exhaustive_scan_finds` (bit-identical to an exhaustive scan on 336 profiles; the test asserts it holds more than 10 weak hits, share under 0.7, which the `COARSE_KEEP / best` mutant needs) |
| `dominant_period`, the other 7 of its 41 | 7 | equivalent, below | |
| `corr_at` | 9 | real gap (edge rows `x == 0`, `x == n-1`, interpolation, silence) | `corr_at_samples_the_overlap_with_interpolation` (against an independent oracle) |
| `estimate_shift` | 19 | real gap (length and size guard, tie choice, parabolic refinement) | `estimate_shift_finds_the_peak_and_refines_it`, `estimate_shift_on_silence_prefers_the_first_offset`, `estimate_shift_needs_equal_lengths_of_at_least_eight` |
| `RefreshReport::steady` | 7 | real gap (both limits, boundaries, no banding) | `steady_follows_the_two_spread_limits` |
| `measure` | 13 | real gap (two-profile minimum, half-the-profiles rule, median index, variance, beat, band rate, row time) | `measure_needs_two_profiles`, `measure_wants_half_the_profiles_to_show_a_period`, `measure_takes_the_upper_median_period`, `measure_reports_beat_band_rate_and_drift_spread` |
| `fits_band_pattern` | 3 | real gap (guard `||`, `len < 8`) | `fits_band_pattern_needs_banding_and_matching_profiles_of_eight` |
| `Summary::describe` | 2 | real gap (never compared, not even non-empty) | `describe_tells_a_persistent_move_from_a_returned_one` |
| `SceneMotion::downscale` | 3 | real gap (cell bounds, sample count) | `downscale_averages_the_sampled_pixels_of_each_cell` (scales 3 and 5, partial last cells) |
| `SceneMotion::sad` | 2 | real gap (`valid[r] && valid[c]`, mean) | `sad_matches_a_cell_by_cell_count`, `sad_needs_exactly_min_cells` |
| `SceneMotion::push` | 15 of 16 | real gap | `frame_between_sum_and_product_of_the_size_is_short` (length check), `ties_keep_the_smallest_shift` (offset sort key and strict `<`), `confidence_is_one_minus_best_over_mean` (total, count, mean, confidence), `a_shift_must_beat_four_fifths_of_the_zero_shift` (`< 0.8 * sad0` exactly at 4.0 against 5.0), `moved_frames_and_return_are_counted` |
| `SceneMotion::push` 1 survivor left | 1 | equivalent, below | |
| `SceneMotion::summary` | 2 | real gap (`returned` logic) | `moved_frames_and_return_are_counted` |

The two small-frame tests use a 9 x 8 frame whose columns hold chosen
levels (scale 1, 72 cells). Only the offsets `(0,0)`, `(+1,0)` and `(-1,0)`
have the 64 comparable cells `MIN_CELLS` needs, so the SAD values are exact
(5.0, 4.0 or 3.875, 5.25) and the `0.8 * sad0` and confidence cases can be
placed exactly on their boundaries.

### Remaining survivors (8): all equivalent

| location | function | mutation | verdict |
|---|---|---|---|
| `refresh_measure.rs:91:17` | `dominant_period` | delete `!` in `(!steps.is_multiple_of(COARSE_STRIDE)).then_some(steps)` | equivalent: `steps = n * 8` is always a multiple of 8, so the original never adds the extra last point; the mutant adds `steps` a second time (it is already in `0..=steps` step 8), a duplicate coarse entry that changes no result. |
| `refresh_measure.rs:98:20` | `dominant_period` | `re += v * c` -> `re -= v * c` | equivalent: the coarse pass only ranks by `re² + im²`; negating `re` leaves the power unchanged. |
| `refresh_measure.rs:99:20` | `dominant_period` | `im += v * si` -> `im -= ...` | equivalent: same reason. |
| `refresh_measure.rs:127:16` | `dominant_period` | `re += v * a.cos()` -> `-=` | equivalent: `share(re, im)` squares both, so the sign of `re` cannot show. |
| `refresh_measure.rs:128:16` | `dominant_period` | `im += v * a.sin()` -> `-=` | equivalent: same. |
| `refresh_measure.rs:117:25` | `dominant_period` | `(s + COARSE_STRIDE).min(steps)` -> `(s * COARSE_STRIDE).min(steps)` | equivalent in result: the upper edge of the fine window becomes `8 s` instead of `s + 8`, a superset for `s >= 2` and the same for `s = 1`. At `s = 0` it shrinks to `[0, 0]`, but then the best coarse point is 0, so the coarse point at 8 (a quarter bin away, with at least half the power) is kept as well and its window `[0, 64]` covers the peak. The mutant only costs time. |
| `refresh_measure.rs:131:14` | `dominant_period` | `p > best.0` -> `>=` | equivalent: it picks the later of two grid points with exactly equal power; two distinct frequencies give bitwise-equal sums only by accident, and a zero power fails `MIN_POWER_SHARE` anyway. |
| `scene_motion.rs:283:34` | `SceneMotion::push` | `mean > 0.0` -> `>=` | equivalent: `mean` is the average over the offsets that have enough cells, and the zero shift is one of them with `sad0 > STATIC_MAD`, so `mean > 0` always; the `else` branch is unreachable. |

## Production code

Unchanged. No test exposed a fault; the changes are tests inside the two
modules' own `#[cfg(test)]` blocks. (`dominant_period`'s doc comment says the
coarse search was checked bit-identical against an exhaustive scan on 1500
profiles; `coarse_search_finds_what_the_exhaustive_scan_finds` now keeps a
smaller version of that check in the test suite.)

## Checks

`cargo test --bin tailvision -- refresh_measure:: scene_motion::` (37 pass),
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and the
release builds for `arm-unknown-linux-musleabihf` and
`riscv64gc-unknown-linux-musl` all pass. Nothing ran on a board.
