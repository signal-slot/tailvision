# Mutation testing: `src/lens.rs`

Owner of the file: **unowned** (no open plan).
Tool: `cargo-mutants 27.1.0`. Machine: 8 cores, Linux x86_64, host only.

## Command

```sh
# cargo-mutants was installed with:
#   cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"
export PATH="$CONNECTED_DEPS_DIR/cargo-tools/bin:$PATH"
export CARGO_PROFILE_TEST_OPT_LEVEL=2 CARGO_PROFILE_DEV_OPT_LEVEL=2   # env only, no Cargo.toml change
cargo mutants --file src/lens.rs --jobs 4 --timeout 90 --build-timeout 600 \
    --output "$TMPDIR/mutants" \
    -- --bin tailvision --test http_surface --test pi_cli
```

What was scoped, and why:

* **Tests run per mutant:** the unit tests (`--bin tailvision`, 231 tests, which include the
  `screen`, `pipeline` and `config` tests that call into `lens`) plus the two integration tests
  that spawn the binary (`http_surface`, `pi_cli`).
  The other eight `tests/*.rs` files (`image_lichee_*`, `lichee_init`, `lichee_s95`, `pi_build_image`,
  `pi_install`, `pi_update_via_bridge`, `setup_page`) are shell and image-script tests. They never run
  the lens code, and `lichee_init` alone takes 16 s, so they were left out.
  Full `cargo test` was not run per mutant.
  A grep shows `lens` is mentioned in `tests/pi_cli.rs` only as a CLI flag (`--lens-lambda`).
* **Optimisation level:** the debug build runs the lens tests in ~95 s (the `measure` tests are
  CPU-bound image work). With opt-level 2 set through the two env vars above, the whole unit
  suite takes 9 s. The env vars change only the profile and touch no file. Overflow checks stay
  on in `test`/`dev`, so integer-overflow behaviour is unchanged.
* `--timeout 90` (baseline test 9 s). `--jobs 4` (each job builds an optimised copy).

Wall time: **~106 min** (366 mutants; baseline 102 s build + 9 s test).

## Counts

| total | caught | missed | timeout | unviable |
|------:|-------:|-------:|--------:|---------:|
| 366   | 299    | 58     | 2       | 7        |

Mutation score (caught / (caught + missed + timeout)) = 299/359 = 83 %.

* **Unviable (7)** do not compile, because `Profile`, `Lens` and `Measurement` have no `Default`:
  `for_model`, `Profile::with_lambda`, `Profile::at`, `Lens::with_lambda`, `Lens::scaled`,
  `measure` and `measure_once` replaced by a `Default::default()` body. They are not a gap.
* **Timeout (2)** are both at `lens.rs:286` and are discussed under the survivors table.

## What the survivors have in common

Everything that survived is in `measure`/`measure_once` (lines 165-305) or `trim_outliers`
(341, 351). The pure maths (`for_model`, `Profile::at`, `Lens::new/undistort/distort/undistort_image`,
`line_fit`, `straightness`, `median`, `undistort_normalised`) has no survivors.

The reason is that the success path of `measure_once` is exercised by one test only,
`screen::tests::measures_the_lens_from_the_screen_edges` (`src/screen.rs:1862`).
That test uses a 960-px-wide synthetic scene (so the resize branch is never taken, `k == 1`),
three barrel λ values, and only loose assertions: `|λ - actual| < 0.01` and `rms_px < 1.0`.
`lens.rs`'s own tests only check that `measure` returns `Err` for a blank image (`is_err()`, no message).

## Survivors (58 MISSED + 2 TIMEOUT)

Column "gap" refers to the sketches below. **real** = a test can distinguish the mutant;
**equiv** = no test can (or only a vacuous one).

| line:col | mutation (in fn) | class | gap | reason |
|---|---|---|---|---|
| 165:9 | `Display for Measurement::fmt` → `Ok(Default::default())` | real | G1 | no test formats a `Measurement` (only `eprintln!`, which is not asserted) |
| 184:26 | `\|\|` → `&&` (width<2 \|\| height<2) | real | G2 | the blank tests use flat images, so the contrast term alone rejects them |
| 184:48 | `\|\|` → `&&` (height<2 \|\| contrast) | real | G2 | same |
| 184:22 | `<` → `==` (width) | real | G2 | a 1-px-wide contrasty frame differs; only width 0 is equivalent, and it is caught by the contrast term |
| 184:22 | `<` → `<=` (width) | real | G2 | width 2 is wrongly rejected; the failure is invisible as the later path also errors, only the message differs |
| 184:44 | `<` → `==` (height) | real | G2 | as width |
| 184:44 | `<` → `<=` (height) | real | G2 | as width |
| 184:73 | `<` → `==` (contrast) | real | G2 | flat frame (spread 0) no longer hits the guard but `detect` errors later, and the test asserts only `is_err()` |
| 184:73 | `<` → `<=` (contrast) | real | G2 | spread exactly 8 is wrongly rejected as blank; only the message differs |
| 190:9 | delete field `rms_px_before` | real | G3 | `..second` then reports round 2's value; no test reads `rms_px_before` |
| 203:34 | `/` → `%` (k) | real | G4 | `k` is only ever clamped to 1.0 in the 960-px scene; no frame is wider than 1024 |
| 203:34 | `/` → `*` (k) | real | G4 | as above: `k` clamps to 1.0 either way, so the resize is never taken |
| 204:22 | `<` → `==` (k<1) | real | G4 | resize is skipped for big frames |
| 204:22 | `<` → `>` | real | G4 | resize skipped for big frames and run (as identity) for `k == 1` |
| 204:22 | `<` → `<=` | equiv | - | at `k == 1.0` a Triangle resize to the identical size is an identity copy; `k > 1` is impossible because of `.min(1.0)` |
| 207:35 | `*` → `+` (resize width) | real | G4 | needs `k < 1` |
| 207:35 | `*` → `/` | real | G4 | needs `k < 1` |
| 208:36 | `*` → `/` (resize height) | real | G4 | needs `k < 1` |
| 208:36 | `*` → `+` | real | G4 | needs `k < 1` |
| 215:39 | `*` → `+` (corner x · k) | real | G4 | with `k == 1`, `p + 1` shifts the corners by 1 px, absorbed by the 11 px band; at `k < 1` the shift is large |
| 215:39 | `*` → `/` | real | G4 | `p / 1 == p * 1` at `k == 1`; differs only for `k < 1` |
| 215:48 | `*` → `+` (corner y · k) | real | G4 | as 215:39 |
| 215:48 | `*` → `/` | real | G4 | as 215:39 |
| 218:20 | `*` → `+` (`1.33 * median`) | real, weak | G5 | the scene's median (~125) puts `1.33·m` far above the 90 clamp, so `+`, `*` and `/` all clamp to 90. Needs a mid-grey frame (median 19-68) |
| 218:20 | `*` → `/` | real, weak | G5 | as above |
| 220:23 | `*` → `/` (band = 0.012·size) | real | G6 | `0.012 / 960` is below the `max(4.0)` floor, so band = 4 px instead of 11.5 px; no test counts edge points |
| 235:21 | `<` → `==` (len2 < 1) | equiv | - | a side shorter than 1 px has len2 < 1; without the skip `t` is `x/0 = NaN` or ±inf, and `!(0.08..=0.92).contains(NaN)` skips it anyway. `detect` never returns such a side |
| 235:21 | `<` → `<=` | equiv | - | differs only at len2 == 1.0 exactly |
| 238:27 | `-` → `+` (`u.0 - a.0` in t) | real | G7 | `t` is mis-projected so the 8-92 % window moves; the sides still keep ≥ 30 points, so λ is still within 0.01 |
| 238:46 | `-` → `+` (`u.1 - a.1`) | real | G7 | same |
| 243:56 | `<` → `>` (`d < bd`, nearest side) | real, low value | G15 | only matters if one pixel is inside the band of two sides' windows; impossible for a normal quad (corners are excluded by 8 % ≈ 43 px > band 11 px). Needs a quad about 2 bands thin |
| 243:56 | `<` → `==` | real, low value | G15 | as above |
| 243:56 | `<` → `<=` | equiv | - | tie of two float distances |
| 243:18 | `d < band` → `<=` | equiv | - | tie at exactly `band` |
| 259:20 | `sides.len() < MIN_SIDES` → `==` | real | G8 | frames with 1-2 usable sides no longer bail ("only N of the screen's sides") |
| 259:20 | `<` → `<=` | real | G8 | exactly 3 usable sides must succeed; none of the tests has one |
| 268:23 | `*` → `+` (`p.0*p.0` in reach) | real | G9 | reach is inflated, so the "too small" bail never fires; the one test scene fills the frame (reach ≫ 0.6) |
| 268:23 | `*` → `/` | real | G9 | as above |
| 268:35 | `*` → `/` (`p.1*p.1`) | real | G9 | as above |
| 268:35 | `*` → `+` | real | G9 | as above |
| 270:14 | `reach < 0.6` → `==` | real | G9 | as above |
| 270:14 | `<` → `<=` | equiv | - | tie at exactly 0.6 |
| 281:19 | `hi + 1e-6` → `hi - 1e-6` | equiv | - | only drops the last grid point (λ = +0.10), which is a 1-ULP float question, and the golden-section window (±0.005) covers it anyway. A lens with true λ = +0.10 is outside any real use |
| 281:19 | `hi + 1e-6` → `hi * 1e-6` | real | G10 | the grid then stops at λ ≈ 0, so pincushion lenses (λ > 0) are never found. All three tests use barrel λ < 0 |
| 283:14 | `c < best_cost` → `<=` | equiv | - | only differs on an exact cost tie with the starting λ |
| 288:22 | `best - 0.005` → `best + 0.005` (lo) | real | G11 | the golden-section window collapses to a point 0.005 away. The result is off by 0.005, inside the test's 0.01 tolerance |
| 288:36 | `best + 0.005` → `best - 0.005` (hi) | real | G11 | as above, shifted the other way |
| 288:36 | `best + 0.005` → `best * 0.005` (hi) | real | G11 | the window is [best-0.005, ~0], so the result stays within ~0.005-0.01 |
| 292:20 | `cost(a) < cost(b)` → `==` | real | G11 | golden search always moves the same end, converging to a window end, ≥ 0.0035 away |
| 292:20 | `<` → `>` | real | G11 | search moves the wrong way |
| 292:20 | `<` → `<=` | equiv | - | exact tie of two f32 costs |
| 303:30 | `cost(lambda) * px` → `/` | real | G12 | `rms_px` becomes ~0 and the test only asserts `rms_px < 1.0` |
| 304:42 | `cost(lens.lambda) * px` → `/` | real | G12 | `rms_px_before` is never asserted |
| 304:42 | `*` → `+` | real | G12 | same |
| 305:39 | `cost(0.0) * px` → `+` | real | G12 | `rms_px_uncorrected` is never asserted |
| 305:39 | `*` → `/` | real | G12 | same |
| 341:18 | `pts.len() < MIN_POINTS` → `<=` (trim_outliers) | real | G13 | the test only uses inputs well below 30 |
| 351:38 | `abs.len() / 2` → `% 2` (median index) | real | G14 | `trim_outliers` is only reached via `measure`, whose edge noise is below `min_spread`; so the limit mostly falls to `min_spread` either way |
| 286:11 | TIMEOUT: `l += 0.005` → `-=` | caught by hang | - | the grid loop never ends (`l` falls, `l <= hi` always true), so the test run hangs and is killed at 90 s. A hang is detection of a kind, not a gap in the asserts; no sketch needed |
| 286:11 | TIMEOUT: `l += 0.005` → `*=` | caught by hang | - | `l → 0` forever, same infinite loop |

Tally of the 58 MISSED rows: **49 real gaps** (including 2 weak ones, G5, and 2 low-value ones, G15) and
**9 equivalent** (204:22 `<=`, 235:21 `==` and `<=`, 243:56 `<=`, 243:18, 270:14 `<=`, 281:19 `-`, 283:14, 292:20 `<=`).
The 2 TIMEOUT rows are detected by a hang.

## Test sketches for the real gaps

All would live in `#[cfg(test)] mod tests` of `src/lens.rs`, except where noted. A shared helper is
useful: a distorted synthetic scene, as `screen::tests::measures_the_lens_from_the_screen_edges` builds it
(`synthetic_scene(...)` + `warp_with(.., |x,y| real.undistort((x,y)), ..)`). `synthetic_scene`
lives in `screen.rs`'s test module, so either move it to a shared `#[cfg(test)]` helper, or put G3-G12
next to that test in `screen.rs` (not `lens.rs`; `screen.rs` is owned by the `mut-screen` item's owner).

* **G1 `display_formats_all_fields`**: `Measurement { lambda: -0.0365, rms_px: 0.5, rms_px_before: 2.25, rms_px_uncorrected: 7.0, points: 1234 }`.
  Assert `to_string() == "λ -0.0365: screen edges straight to 0.50 px RMS (2.25 px before, 7.00 px uncorrected; 1234 edge points)"`.
  Kills 165:9.
* **G2 `measure_rejects_tiny_and_blank_frames_with_the_right_reason`**: build
  (a) `RgbImage::from_fn(1, 64, |_, y| Rgb([(y*4) as u8; 3]))`, (b) the same 64×1, (c) 2×64 high contrast,
  (d) 640×480 flat 128, (e) 640×480 flat 128 with one pixel at 128+8 (spread exactly 8), (f) 640×480 with spread 7.
  Assert (a), (b), (d), (f) are `Err` whose message contains `"blank or too small"`; (c) and (e) must **not**
  contain that text (they should fail later, or pass, with `"found clear edge points"`/`"no screen"` wording).
  Kills the 184 group (9 mutants).
* **G3 `rms_before_is_the_starting_lambdas_error`**: reuse the `λ_actual = -0.09`, start = `IMX708_WIDE.at(..)` (λ = -0.0365) case.
  Assert `m.rms_px_before > 2.0 * m.rms_px` (the second round starts from the measured λ, so its own "before" ≈ `rms_px`).
  Kills 190:9.
* **G4 `measure_on_a_frame_wider_than_1024`**: render the same scene at 2048×1400 (scale the quad by 2.13, `lens = at(2048, 1400, None)`),
  distort by λ = -0.06. Assert `|m.lambda - actual| < 0.003`, `m.rms_px < 1.5` and `m.points` within ±15 % of the
  1024-wide scene's `points` (edge points are counted after the downscale, so they must not double).
  Kills 203, 204 (`==`, `>`), 207, 208, 215 (8 mutants).
* **G5 `measure_on_a_dim_scene`**: same as G4 but with a mid-grey scene whose blurred median is ~40 (e.g. background 40, bezel 5, screen 70).
  Assert `m.points` equals the count at the correct threshold ±5 %, and `|λ - actual| < 0.003`.
  The mutant thresholds (`m + 1.33`: 41; `m / 1.33`: 30) differ from 53 enough to change Canny's output.
  Kills 218 (weak: the effect on λ is small, so assert the points count).
* **G6 `edge_band_scales_with_frame_size`**: a 960 px scene with a soft-bezel double edge 8 px outside the screen.
  Assert the double-edge points are counted: `m.points` ≥ 1.8 × the single-edge count. At band = 4 px, they are dropped.
  Kills 220:23. (Or assert `points` of the plain scene against the expected value at band 11.5.)
* **G7 `edge_points_cover_the_middle_84_percent_of_each_side`**: for a clean axis-aligned scene, assert
  `m.points` is within ±5 % of `0.84 × perimeter_in_px` (perimeter taken from the known quad; measure it once and pin the number
  with a tolerance). Kills 238:27 and 238:46, which shift the window and halve the points.
* **G8 `measure_needs_three_sides`**: crop the scene so one side is out of view → 3 sides: assert `Ok` and `|λ - actual| < 0.01`.
  Crop two sides → `Err` containing `"only 2 of the screen's sides"`.
  Kills 259 `==` and `<=`. (If `detect` does not return a quad for a cropped frame, paint the missing sides with the bezel colour.)
* **G9 `measure_rejects_a_tiny_screen`**: the scene with the screen filling about a quarter of the frame width (reach ≈ 0.3).
  Assert `Err` with `"too small in the frame"`. Kills 268 (4 mutants) and 270 `==`.
* **G10 `measure_recovers_a_pincushion_lens`**: `actual = +0.05` (and a case on the grid edge, +0.09).
  Assert `|m.lambda - actual| < 0.003`. Kills 281 `*`.
* **G11 `measured_lambda_is_refined_below_the_grid_step`**: `actual = -0.0365` (not on the 0.005 grid, off by 0.0015 from -0.035) and `actual = -0.0425`.
  Assert `|m.lambda - actual| < 0.0015`, tighter than the grid half-step 0.0025.
  Kills 288 (3 mutants) and 292 `==`/`>`.
* **G12 `rms_values_are_in_pixels_and_ordered`**: `actual = -0.09`, 960 px scene.
  Assert `m.rms_px_uncorrected > 3.0`, `m.rms_px_before > m.rms_px`, `m.rms_px_before < m.rms_px_uncorrected`,
  `m.rms_px > 0.05` (lower bound; the existing `< 1.0` is only an upper one).
  Kills 303, 304, 305.
* **G13 `trim_outliers_at_exactly_min_points`**: 29 points on the line y = 0.3 (x spread over -0.5..0.5) + one at (0, 0.9);
  `trim_outliers(pts, 0.0, 0.001).len() == 29`. Kills 341:18.
* **G14 `trim_outliers_keeps_noisy_but_straight_points`**: 60 points on y = 0.3 + ±0.01 jitter (deterministic pattern), `min_spread = 0.001`;
  assert at least 55 points survive (median-residual-based limit ≈ 3×0.005). With `abs.len() % 2` the limit becomes 0.001 and ~80 % drop.
  Kills 351:38.
* **G15 `nearest_side_wins_on_a_thin_quad`** (low value, optional): a frame whose screen is a 20×300 px strip, so both long sides fall within one `band`.
  Assert that each side's `points` is within ±10 % of the strip length. Kills 243:56 `>` and `==`.

## Notes for the planner

* The cheapest, highest-yield fix is to tighten the one existing test and add G4, G7, G8, G9, G11, G12: together with G1-G3, G13 and G14 they kill 45 of the 49 real survivors (G5, G6, G10, G15 cover the rest) with the shared scene helper.
* G1, G2, G13, G14 are small standalone unit tests.
* The test-profile opt-level trick above makes the mutation run ~10× faster; it may be worth a `[profile.test]` change in a later plan (not done here).
* The mutant run's raw output (`mutants.out/`) was in `$TMPDIR` and is not kept.

## Re-measured (plan #604)

Full report: [docs/mutation-4.md](../mutation-4.md) (written by a later item of plan #604).

After totals, measured at `b8a19cc` (before: `b1dd22d`, the table above):

| | mutants | caught | missed | timeout | unviable |
|---|---:|---:|---:|---:|---:|
| before (b1dd22d) | 366 | 299 | 58 | 2 | 7 |
| after (b8a19cc) | 534 | 523 | 2 | 0 | 9 |

Score (caught / (caught + missed + timeout)): 523/525 = 99.6 %, up from 83 %. The mutant count rose
from 366 to 534 because the file grew since b1dd22d (for example the sub-pixel edge helpers).

Measured on the host only (x86_64); nothing ran on a board. Command:

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR="$TMPDIR/tgt" \
  $CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants -f src/lens.rs -j 1 -C --bin=tailvision \
  -- --bin tailvision lens::
```

(opt-level 2 was set through the environment, as in the section above.) The test scope is narrower
than before: `lens::` unit tests only, not the whole bin suite plus `http_surface` and `pi_cli`. A
mutant caught only by a `screen::`, `pipeline::` or integration test would show up as missed. None of the
2 survivors is of that kind.

The 2 old timeouts (`l += 0.005`) no longer exist, and all other old survivors are caught. Match survivors by function,
not line: the line numbers above are from b1dd22d.

### Remaining survivors

| function | mutation | verdict | reason |
|---|---|---|---|
| `edge_sides_at` | `k < 1.0` -> `k <= 1.0` (the old 204:22) | equivalent | at `k == 1.0` the frame is resized to its own size. `imageops::resize` copies the image when the size is unchanged, so the pixels are the same either way. `k > 1` is impossible because of `.min(1.0)`. |
| `edge_sides_at` | `reach < 0.6` -> `reach <= 0.6` (the old 270:14, now line 354) | equivalent | float tie. It differs only when the farthest edge point lies at exactly 0.6, which no real quad or test input produces. |

Neither is device-only, and no host-testable lens gap is left. (The two are also noted in a comment in
the tests of `src/lens.rs`.) The other old "equivalent" rows (235:21, 243:18, 243:56 `<=`, 281:19 `-`,
283:14, 292:20 `<=`) were not reported as survivors at b8a19cc: they no longer survive at b8a19cc
(caught, or the code around them changed). Not re-examined here.
