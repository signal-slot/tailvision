# Mutation testing of the host-testable modules (plan #521, Track B)

Status: **complete for lens, mjpeg, pipeline, screen/multi, config, touch,
tailscale, board, netmgr and netmgr/wpa; `src/screen.rs` is covered only for
the shards listed in its section** (the four remaining sixths are added by
item `mutation-doc-screen-rest`). The cross-module ranking is section 6.
Host-only: no board was used and nothing here claims behaviour on a device.

## 1. Method

- Tool: **cargo-mutants 27.1.0** (`cargo install cargo-mutants --locked`,
  installed with `--root $CONNECTED_DEPS_DIR/cargo`; add its `bin/` to `PATH`).
  Toolchain at measurement: cargo 1.100.1.
- Why host-only: the modules chosen are pure logic (geometry, parsing, config,
  state machines) that the unit tests already exercise on x86_64 with no
  device. A mutant that survives there means a missing test, not a missing
  board. Code that needs V4L2, libcamera, LEDs or a real network is excluded.
- Command per module (one `--file` each, so runs stay separable and the
  per-module counts below stay comparable):

  ```
  cargo mutants --file src/lens.rs --timeout-multiplier 3 -j 2
  cargo mutants --file src/netmgr/wpa.rs --timeout-multiplier 3 -j 2
  ```

  Use `--list --file <f>` to enumerate without running (that is how the counts
  in section 4 were taken); `--list` prints one `file:line:col: description`
  per mutant. For netmgr parsing, restrict with `--re 'parse|…'` if the I/O
  parts are not testable, and say so in the section.
- Baseline `cargo test` on this machine (x86_64, warm target
  dir): **about 2 m 25 s wall** (first build from cold: 4 m 18 s). Most of it is
  compile and link of the test profile; the test run itself is a few seconds
  (largest suite 2.1 s). cargo-mutants rebuilds incrementally per mutant, so
  expect roughly 30 to 150 s per mutant unless a module is cheap to relink:
  budget `count x ~1 min / jobs` and prefer small modules first.
- Reading `mutants.out/`:
  - `caught.txt`: a test failed; the mutant is covered. Good.
  - `missed.txt`: all tests passed with the mutant applied. **These are the
    survivors this document ranks.**
  - `timeout.txt`: tests hung or exceeded the limit (baseline x multiplier).
    Counted as detected by cargo-mutants, but check for a mutation that turns
    a loop endless; it is not a survivor unless the timeout was spurious.
  - `unviable.txt`: the mutant did not compile; ignore.
  - `outcomes.json` / `log/`: per-mutant detail and the test output.
  - Score = caught / (caught + missed). Timeouts and unviable are excluded.
- Equivalent mutants (same behaviour for every input) are listed as Low and
  not turned into test sketches.

## 2. Owner map

Open plans are editing these files; this plan changes none of them. Plan
numbers come from the plan #521 task statement (the repository has no document
that names them).

| File | Owning plan | Note |
|---|---|---|
| src/v4l2.rs | #495 / #472 / #503 (screen work) | not mutated here (device I/O, unsafe) |
| src/screen.rs, src/screen/** (multi.rs, rig_tests.rs, timing_tests.rs) | #495 / #472 / #503 | screen.rs counts as `screen*` |
| src/glitch.rs, src/mp4.rs | #495 / #472 / #503 | **do not exist at b1dd22d**; plans may add them |
| src/web.rs | #491 | not mutated here |
| src/led.rs | #513 | not mutated here |
| src/board.rs, src/tailscale.rs | #501 | |
| src/pipeline.rs | #493 | |
| lichee/cvi-still | #485 | not Rust-host-testable here |
| src/lens.rs | no open plan: new plan needed | |
| src/mjpeg.rs | no open plan: new plan needed | |
| src/config.rs | no open plan: new plan needed | |
| src/touch.rs | no open plan: new plan needed | |
| src/netmgr.rs | no open plan: new plan needed | |
| src/netmgr/wpa.rs | no open plan: new plan needed | |

## 3. Ranking rubric

- **High**: a wrong value reaches the user or the device. Touch coordinates,
  screen geometry or lens maths that moves pixels, config values that are
  stored or loaded, network or credential parsing (SSID, PSK, wpa_supplicant
  and tailscale output).
- **Medium**: degraded behaviour or an error path: wrong fallback, swallowed
  error, retry or timeout off by one, state machine that recovers wrongly.
- **Low**: logging, `Display`/`Debug` text, and equivalent mutants.

Within a rank, order by blast radius (credential or coordinate first), then by
how cheap the test is. Each row needs a sketch of a test that would fail.

## 4. Mutants per module (`cargo mutants --list --file <f>`, at b1dd22d)

| Module | File | Mutants | Owner |
|---|---|---:|---|
| lens | src/lens.rs | 366 (371 at `6ad25cb`) | no open plan: new plan needed |
| mjpeg | src/mjpeg.rs | 41 (42 at `6ad25cb`) | no open plan: new plan needed |
| pipeline | src/pipeline.rs | 90 (re-listed at bb4ad47; was 56) | #493 |
| screen | src/screen.rs | 1263 | #495 / #472 / #503 |
| screen/multi | src/screen/multi.rs | 551 | #495 / #472 / #503 |
| config | src/config.rs | 7 | no open plan: new plan needed |
| touch | src/touch.rs | 57 | no open plan: new plan needed |
| tailscale | src/tailscale.rs | 41 | #501 |
| board | src/board.rs | 13 | #501 |
| netmgr | src/netmgr.rs (parsing) | 108 | no open plan: new plan needed |
| netmgr/wpa | src/netmgr/wpa.rs (parsing) | 239 | no open plan: new plan needed |
| **total** | | **2776** (2742 at b1dd22d, pipeline re-listed) | |

Counts are for the whole file; netmgr counts include non-parsing code, which
the netmgr item may exclude with `--re`/`--exclude-re` (it must state that).
Screen test files (rig_tests.rs, timing_tests.rs) are tests, not mutated.

## 5. Results per module

Table columns are fixed so the final writer only appends rows.

**Provenance and staleness (read first).** All counts and line numbers below
are for the tree at **b1dd22d**, the commit the measuring items used. The
survivor lists of the measuring items did not travel with their tasks
(`mutants.out/` stays in the task's `$TMPDIR`), and a re-run here was not
possible: the unmutated baseline build took 24 min and one mutant 5 to 7 min
with three runs sharing 7 GB of RAM (two runs were killed by the OOM killer),
so a 332-mutant `wpa.rs` run would need about 20 h. The per-mutant lists are
therefore taken from the earlier per-module reports in `docs/mutants/*.md`
(plan #545; same tool, cargo-mutants 27.1.0, same commit b1dd22d, same counts
as section 4), cross-checked against the figures the measuring items handed
over. Where the two disagree it is said in the section (touch).
**`main` has moved on since b1dd22d**: each section lists the commits that
touched its file afterwards (`git log b1dd22d..HEAD -- <file>`). A survivor may
be dead by now. Re-run `cargo mutants -f <file> -F '<line>'` before writing a
test, and treat line numbers as b1dd22d lines. **Exception:** the lens and mjpeg
sections were re-checked at `6ad25cb` by item `spot-mut-lens-mjpeg` (a re-run of
cargo-mutants on 189 mutants of `lens.rs` and `mjpeg.rs`; `src/lens.rs` and
`src/mjpeg.rs` are unchanged between `6ad25cb` and the tip `393c8f6`), and their
line numbers are current-file lines. Its raw `mutants.out/` did not travel either.

Rank: High / Medium / Low per section 3; within a rank the order is the order
of the table. "no open plan" means a new plan must be opened (section 6).

### lens (`src/lens.rs`)

Owner: no open plan: new plan needed. Mutants: 413 at `3fb85377d1f7`: caught
339, **missed 62** (59 lens, 3 mjpeg; this table is lens), timeout 5 (lens and
mjpeg together), unviable 7. Run: cargo-mutants 27.1.0, item `mut-lens-mjpeg`. Section
4 lists 366 for `lens.rs` at b1dd22d; at `6ad25cb` (= tip `393c8f6` for this file)
`--list` gives 371 for `lens.rs` and 42 for `mjpeg.rs`, 413 together. The extra
mutants are from `f4191f2`, `a7a2651`, `6806bb2` (finite/degenerate guards and
round-trip tests). **Re-checked at `6ad25cb` by `spot-mut-lens-mjpeg`**: every
survivor below still survives; no row is caught or gone. That re-run (189 mutants:
`--file src/lens.rs --file src/mjpeg.rs --re 'measure|trim_outliers|ensure_dht|fmt'`,
release build with LTO off, tests `lens:: mjpeg:: measures_the_lens`) gave 63
missed (60 lens, 3 mjpeg), 117 caught, 2 unviable, 7 timeouts (2 lens, 5 mjpeg).

**Provenance.** The per-mutant list of the `3fb85377d1f7` run did not travel
(`mutants.out/` stayed in that task's `$TMPDIR`), and neither did that of the
re-check. The rows below started from the b1dd22d list (`docs/mutants/lens.md`)
and were renumbered and corrected from the `6ad25cb` re-check
(`spot-mut-lens-mjpeg`); **line numbers are now the current file's lines**
(the b1dd22d ones were 13 to 14 lines lower, e.g. the grid loop `l += 0.005`
286 -> 300, `trim_outliers` 341 -> 355). Counts of 12 (downscale) and 6
(`reach`) replace the old 9 and 5: the b1dd22d list had missed some mutants of
those lines. The re-check judged survival from a release build; release wraps
integer overflow where debug panics. Two things follow: `src/lens.rs:246:50`
(`(i + 1) % 4`, `+` -> `-`) survives in release only because the sides are
merely permuted, and is probably caught in debug (not run), so it is not in the
table; and the full-suite upper bound was not run (only lens, mjpeg and the one
screen test below), so a survivor could be caught by an unrelated test.
Re-run `cargo mutants -f src/lens.rs -F measure` before writing a test.

The one test that reaches `measure_once` is `screen::tests::measures_the_lens_from_the_screen_edges`
(`src/screen.rs`). It uses a 960 px scene (so `k == 1`, no downscale), three barrel
lambdas and loose tolerances (`|lambda - actual| < 0.01`, `rms_px < 1.0`). `src/screen.rs`
is owned by #495/#472/#503, so the new tests belong in `lens.rs`'s own `mod tests`,
with a synthetic-scene helper there (`synthetic_scene` + `warp_with` as the screen test
builds it) or a shared `#[cfg(test)]` one.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/lens.rs:217, 218, 221, 222, 229 (12 mutants) | `k = (1024/w).min(1)` (217): `/` -> `%`, `*`; `k < 1` (218) -> `==`, `>`; resize (221, 222) `*` -> `+`, `/`; corner `p*k` (229:39, 229:48) -> `+`, `/` | The downscale path runs for every real capture (frames wider than 1024 px) and nothing tests it. A wrong `k` resizes to the wrong size or puts the corners off the edges, so the measured lambda, which `--lens-lambda` and the screen undistortion use, is wrong or the measure fails | no open plan: new plan needed | `measure_on_a_frame_wider_than_1024`: render the scene at 2048x1400 (quad scaled by 2.13), `lens = at(2048, 1400, None)`, distort by lambda -0.06; assert `|m.lambda + 0.06| < 0.003`, `m.rms_px < 1.5`, and `m.points` within +-15 % of the 1024 wide scene's. Best fixed by extracting `downscale_factor(w)` and testing it exactly (2048 -> 0.5, 960 -> 1.0) |
| High | src/lens.rs:295:19 | `hi + 1e-6` -> `hi * 1e-6` (grid upper bound) | The lambda grid stops at 0, so a pincushion lens (lambda > 0) is never found; every test uses barrel lambda < 0 | no open plan: new plan needed | `measure_recovers_a_pincushion_lens`: actual +0.05 and +0.09; assert `|m.lambda - actual| < 0.003` |
| High | src/lens.rs:302:22, 302:36, 306:20 (5 mutants) | golden section window `best -/+ 0.005` (302:22 and 302:36: `+` -> `-`, `*`); `cost(a) < cost(b)` (306:20) -> `==`, `>` | The refinement below the 0.005 grid step is wrong by up to 0.005 or runs the wrong way; the one test tolerates 0.01 so none of it shows | no open plan: new plan needed | `measured_lambda_is_refined_below_the_grid_step`: actual -0.0365 and -0.0425 (off the grid); assert `|m.lambda - actual| < 0.0015`. Exact version: extract `search_lambda(cost)` and give it a parabola `cost(l) = (l - 0.0123)^2`; assert result within 1e-4 |
| High | src/lens.rs:252:27, 252:46 (2 mutants) | `t` projection `u.0 - a.0`, `u.1 - a.1`: `-` -> `+` | The 8 % to 92 % window along each side moves, so the points used for the fit are the wrong ones (corners included) | no open plan: new plan needed | `edge_points_cover_the_middle_84_percent_of_each_side`: clean axis-aligned scene; assert `m.points` within +-5 % of `0.84 * perimeter_px`. Or extract `assign_side` and test one point per window |
| Medium | src/lens.rs:282, 284 (6 mutants) | `reach` `p*p` (282:23, 282:35) -> `+`, `/`; `p.0*p.0 + p.1*p.1` `+` -> `-` (282:29); `reach < 0.6` (284:14) -> `==` | The "screen too small in the frame" bail never fires, so a tiny screen is measured and yields a noisy lambda | no open plan: new plan needed | `measure_rejects_a_tiny_screen`: screen about a quarter of the frame width; assert `Err` containing "too small in the frame" |
| Medium | src/lens.rs:273:20 (2 mutants) | `sides.len() < MIN_SIDES` -> `==`, `<=` | With 3 usable sides `<=` refuses a valid frame; with 1 or 2 sides `==` accepts it | no open plan: new plan needed | `measure_needs_three_sides`: one side out of view -> `Ok`; two sides out -> `Err` "only 2 of the screen's sides". Paint the missing sides with the bezel colour if `detect` gives no quad |
| Medium | src/lens.rs:317:30, 318:42, 319:39 (5 mutants) | `cost(..) * px`: 317 `/` only (1 mutant); 318 and 319 `+`, `/` (2 each) | `rms_px`, `rms_px_before`, `rms_px_uncorrected` are reported (log, web UI) in the wrong unit; the test only asserts `rms_px < 1.0` | no open plan: new plan needed | `rms_values_are_in_pixels_and_ordered`: actual -0.09, 960 px scene; assert `rms_px_uncorrected > 3.0`, `rms_px_before > rms_px`, `rms_px_before < rms_px_uncorrected`, `rms_px > 0.05` |
| Medium | src/lens.rs:198 (8 mutants) | blank/too-small guard: `\|\|` -> `&&`, `<` -> `==`, `<=` | A tiny or low-contrast frame takes the wrong path; today only the message differs, because `detect` errors later and the test asserts `is_err()` only | no open plan: new plan needed | `measure_rejects_tiny_and_blank_frames_with_the_right_reason`: 1x64, 64x1, flat 640x480 and spread 7 -> `Err` containing "blank or too small"; 2x64 high contrast and spread exactly 8 -> must not contain it |
| Medium | src/lens.rs:234:23, 232:20 (3 mutants) | `band = 0.012 * size` (234:23) `*` -> `/` (floor 4 px instead of 11.5); `1.33 * median` (232:20) -> `+`, `/` | The edge band and the Canny threshold are mis-scaled; effect on lambda is small in the test scene (median ~125 clamps to 90) so it hides | no open plan: new plan needed | `edge_band_scales_with_frame_size` (soft bezel double edge 8 px outside the screen: points >= 1.8x); `measure_on_a_dim_scene` (median ~40: assert `m.points` at the right threshold +-5 %) |
| Medium | src/lens.rs:355:18 | `trim_outliers`: `pts.len() < MIN_POINTS` -> `<=` | Exactly 30 points are passed through untrimmed, so outliers stay in the fit | no open plan: new plan needed | `trim_outliers_at_exactly_min_points`: 29 points on y = 0.3 plus (0, 0.9); `trim_outliers(pts, 0.0, 0.001).len() == 29`; also a 30-point input that must be trimmed |
| Medium | src/lens.rs:365:38 | `trim_outliers`: median index `abs.len() / 2` -> `% 2` | The outlier limit becomes `min_spread`, dropping about 80 % of noisy but straight points | no open plan: new plan needed | `trim_outliers_keeps_noisy_but_straight_points`: 60 points on y = 0.3 with +-0.01 jitter, `min_spread` 0.001; assert at least 55 survive |
| Low | src/lens.rs:204:9 | delete field `rms_px_before` | Round 2's value is reported as "before"; log text only | no open plan: new plan needed | `rms_before_is_the_starting_lambdas_error`: start at -0.0365, actual -0.09; assert `m.rms_px_before > 2.0 * m.rms_px` |
| Low | src/lens.rs:179:9 | `Display for Measurement::fmt` -> `Ok(Default::default())` | The measurement log line prints nothing | no open plan: new plan needed | `display_formats_all_fields`: a fixed `Measurement`; assert the exact string (`"λ -0.0365: screen edges straight to 0.50 px RMS (2.25 px before, 7.00 px uncorrected; 1234 edge points)"`) |
| Low | src/lens.rs:257:56 (2 mutants) | nearest side `d < bd` -> `>`, `==` | Matters only if a pixel is inside two sides' bands, which needs a quad about 2 bands thin | no open plan: new plan needed | `nearest_side_wins_on_a_thin_quad` (optional): a 20x300 px strip screen; each side's `points` within +-10 % of the strip length |
| Low | src/lens.rs:249:21 | `len2 < 1.0` -> `==` | A degenerate side (shorter than 1 px) is no longer skipped; it needs a quad with a zero-length side, which `detect` does not produce, so the effect is a division by a near-zero length only | no open plan: new plan needed | `degenerate_side_is_skipped` (optional): feed the side-assignment step a quad with two coincident corners and assert that side yields no points; needs `assign_side` extracted first |
| Low | src/lens.rs:218, 249:21, 257:18, 257:56, 284, 295, 297, 306 (8 mutants) | `<` -> `<=` at exact ties (`249:21` and `257:56` only the `<=` form; `==` of those two is in their own rows); `hi + 1e-6` -> `hi - 1e-6` (295:19) | Equivalent: differ only on an exact float tie (k == 1.0, len2 == 1.0, d == band, reach == 0.6, cost tie) or drop the last grid point that the golden window covers | no open plan: new plan needed | None; not worth a test |
| not a survivor | src/lens.rs:300:11, 2 mutants | `l += 0.005` -> `-=`, `*=` | TIMEOUT: the grid loop `while l <= hi` never ends. Detected only by the timeout; a plain `cargo test` would hang, not fail | no open plan: new plan needed | `measure_terminates` is not possible as a plain test; add an iteration bound to the loop (or `for i in 0..=N`), after which both mutants fail with a wrong lambda |

Counts: 49 real gaps (1 weak: dim scene; 2 low value: nearest side), 9 equivalent,
for the b1dd22d list of 58; the `3fb85377d1f7` run has 59 lens survivors, and the
`6ad25cb` re-check finds the same 59 (60 in a release build, minus the
`246:50` overflow artifact). The one more than b1dd22d is `249:21` `len2 < 1.0` -> `==`
(new Low row). The 8 equivalent mutants are in one row. Source changes for
the future owner, not made here: split `measure_once` into pure parts
(`assign_side`, `search_lambda(cost)`, `downscale_factor`) so the High rows above
can be killed with exact unit tests instead of image tolerances, and bound the
grid loop.

### mjpeg (`src/mjpeg.rs`)

Owner: plan #566, item `mjpeg-gaps` (`mjpeg.rs` repairs UVC frames, it has no
recording code, so #495 does not own it; its only caller is `capture.rs`).
Re-measured on `1774ec2` with
`cargo mutants --file src/mjpeg.rs -j 2 --timeout-multiplier 3 -- mjpeg::`
(cargo-mutants 27.1.0, debug build, 20 s test timeout; host only, nothing was
run on a board). Before the change: 42 mutants, 36 caught, 3 missed (72:44,
72:20, 97:19 `*=`), 3 timeouts (84:19 `*=`, 97:19 `-=`, 106:24 `*`). After the
change: **44 mutants, 43 caught, 1 missed (72:20, equivalent), 0 timeouts**.

What changed: two tests were added, and the scan loop in `ensure_dht` is now
`for _ in 0..frame.len()` with an explicit `i + 4 > frame.len()` break (2 more
mutants, both caught). Every pass that does not return advances `i` by at
least 1, so the bound never cuts a real scan short and the output is the same
bytes as before (old and new `ensure_dht` compared on 9,229,056 inputs: every
prefix of the two `fuzz/seeds/mjpeg_dht` files, every frame of `FF D8` plus up
to 6 bytes from a 13-value marker alphabet, and 4,000,000 random marker-heavy
frames; the cargo-fuzz target itself needs a nightly toolchain and was not
run). A cursor that does not advance now runs out of passes and the frame is
handed back unchanged, so the former hang mutants fail a test or panic on
overflow instead of timing out. The rows below keep the b1dd22d/`6ad25cb` line
numbers that sections 4 and 6 use; in the file after the change the loop lines
are 6 lower (84 -> 90, 97 -> 103, 106 -> 112) and line 72 has not moved.

| Rank | file:line | Mutation | Status | Test that catches it |
|---|---|---|---|---|
| Medium | src/mjpeg.rs:97:19 | `i += 2` -> `i *= 2` (standalone SOI/TEM/RSTn) | caught | `standalone_marker_after_a_segment_is_skipped_by_two`: `FF D8, FF E0 00 04 00 00, FF D0, FF DA 00 02 AA`; the output is 420 bytes longer with the DHT at offset 10 |
| Medium | src/mjpeg.rs:72:44 | `frame[0] != 0xFF \|\| frame[1] != SOI` -> `&&` | caught | `half_matching_soi_passes_through`: `[00, D8, FF, DA, 00, 02, 11, 22]` and `[FF, D9, FF, DA, 00, 02, 11, 22]` come back unchanged |
| Low | src/mjpeg.rs:72:20 | `frame.len() < 4` -> `<=` | missed, kept as equivalent: at length 4 the scan stops at once (`i + 4 > len` with `i = 2`), same bytes out | none |
| was timeout | src/mjpeg.rs:84:19, 97:19 (`-=`), 106:19, 106:24 | `i += 1` -> `*= 1`; `i += 2` -> `-= 2`; `i += 2 + len` -> `-= 2 + len`, `i += 2 - len`, `i += 2 * len` | caught, no timeout | existing tests, now that the loop is bounded (`fill_bytes_between_markers_are_skipped` and others) |

Counts: 44 mutants, 43 caught, 1 missed (72:20, equivalent), 0 timeouts (before: 42 mutants, 36 caught, 3 missed, 3 timeouts).

### pipeline (`src/pipeline.rs`)

Owner: #493. Re-measured at `bb4ad47` (the first measurement, at b1dd22d, no
longer matches the file: `3d8d152` added `fit_to_frame`, `c2c4afb` changed
`describe`, so every line number moved). Mutants: 90 (was 56): caught 47,
**missed 26**, timeout 0, unviable 17 (score 47/73 = 64 %, down from 77 %
because `fit_to_frame` has no test of its own). Of the 26: 23 real gaps and 3
equivalent timing mutants.

Run (full file, 24 min with `--jobs 2`; tests restricted to the `pipeline::`
unit tests, because `tests/*.rs` cannot reach `pipeline.rs`):

```
cargo mutants --file src/pipeline.rs --jobs 2 --timeout 120 --build-timeout 1500 -- --bin tailvision -- pipeline::
```

Do **not** set `CARGO_TARGET_DIR` for this run: two earlier runs that shared one
target directory with an ordinary `cargo test` gave contradictory results
(different survivors per run, a mutant reported missed that does not compile,
and a unit test failing on the unmutated tip), so they were discarded. The
numbers here come from a run with cargo-mutants' own scratch build.
The handoff list (spot-mut-pipeline items 1-7) was not available to the item
that wrote this section, so the section was re-derived from this run; compare it
with that list if it turns up. Line numbers in this section were re-pinned
from `bb4ad47` to the current tip (`92a6edc` added 4 lines near the top of the
file and 43 after `frame_lens`: +4 up to `frame_lens`, +47 after it); the
mutants themselves were not re-run.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/pipeline.rs:214:5 | `frame_lens` -> `None` | The one survivor that changes the result outright: with `req.lens` set the lens profile is dropped, so corners are never undistorted and every touch/screen coordinate on a lensed camera moves. No unit test runs the lens path (`take_screen`/`take_debug` need a camera) | #493 | `frame_lens_builds_the_profile_for_this_frame_size`: `ScreenRequest` with `lens: Some(profile)`, a `Shot` with `crop: None`, a 640x480 `RgbImage`; assert `frame_lens(..).is_some()` and that `undistort(p)` equals `profile.at(640, 480, None)`'s; with `lens: None` assert `None`. If `Shot` is awkward to build, extract `frame_lens(lens, w, h, crop)` first |
| Medium | src/pipeline.rs:137:27 (`+`, `/`) | `fit_to_frame`: tolerance `w * OUT_OF_FRAME_TOLERANCE` | The 2 % band outside the frame is wrong (`/` makes it huge, `+` about one pixel), so cut-off screens are accepted or slightly-out ones rejected | #493 | `fit_to_frame_tolerance_is_two_percent_of_the_frame`: 100x80 frame, a quad with one corner at x = -1.9 is clamped to 0, one at x = -2.1 is `Err`; same on y (1.5 ok, 1.7 `Err`) |
| Medium | src/pipeline.rs:138:30 | `fit_to_frame`: `&&` -> `\|\|` in `c.0.is_finite() && c.1.is_finite()` | A corner with one NaN or infinite coordinate passes the guard when the other coordinate is finite (lens `distort` can produce one) | #493 | `fit_to_frame_rejects_a_half_non_finite_corner`: `(f32::NAN, 10.0)` and `(10.0, f32::INFINITY)` are both `Err`; a finite in-frame quad is `Ok` and unchanged |
| Medium | src/pipeline.rs:139:13, 140:13, 141:13 | `fit_to_frame`: `\|\|` -> `&&` between the bound checks | A corner out on only one side (left, top, right) is no longer rejected | #493 | `fit_to_frame_rejects_a_corner_past_any_single_edge`: four quads, each with exactly one corner 10 % past one of left, top, right, bottom, others inside; all `Err` naming that corner |
| Medium | src/pipeline.rs:139:20 (`<=`, `==`), 139:22 (delete `-`), 140:20 (`<=`, `==`) | `fit_to_frame`: left and top bounds `c.0 < -tx`, `c.1 < -ty` | Boundary of the tolerance on the left/top side: `<=` rejects a corner at exactly `-tx`, `==` accepts any corner outside by more than `tx`; deleting the `-` makes the bound `c.0 < tx`, rejecting every corner in the first 2 % | #493 | Same test family: x = 0, -1 on a 100x80 frame are `Ok` (clamped to 0), -2.0 (exactly `-tx`) is `Ok`, -5 is `Err`; the same on y |
| Medium | src/pipeline.rs:141:20 (`==`, `>=`), 141:24 (`*`, `-`), 142:20 (`>=`) | `fit_to_frame`: right and bottom bounds `c.0 > w + tx`, `c.1 > h + ty` | Right/bottom: `>=` rejects a corner at exactly `w + tx` / `h + ty`; `==` accepts any corner past the edge; `-` and `*` move the bound so a corner just outside is rejected (`-`) or one far outside is accepted (`*`) | #493 | x = w + 1 and w + tx (102.0) are `Ok` and clamped to w; w + 5 is `Err`; same for y with h |
| Medium | src/pipeline.rs:175:26, 175:39, 175:52, 175:63 (`<=`, `<=`, `>=`, `>=`) | `detect_corners`, manual corners: `p.0 < 0.0`, `p.1 < 0.0`, `p.0 > w`, `p.1 > h` | Edge corners are legal for a full-frame screen: each mutant rejects a manual corner that lies exactly on x = 0, y = 0, x = w or y = h | #493 | `manual_corners_on_the_frame_edge_are_accepted`: `RgbImage::new(100, 80)`, `manual_corners: Some([(0,0),(100,0),(100,80),(0,80)])`; assert `Ok`, `Source::Manual`, cache filled. Add one variant per operand (a single corner at (0, 40), (50, 0), (100, 40), (50, 80)) so each mutant fails alone |
| Low | src/pipeline.rs:334:24, 336:20 (`<=`, `>=`) | `describe`: `fill < 0.15`, `fill > 0.85` | The hints "small in the frame" / "nearly fills" appear at exactly 15 % / 85 % fill; the existing test uses 1 %, 25 % and 98 % only | #493 | `describe_hint_boundaries_are_exclusive`: `shot()` of 100x100 (areas are exact in f32): `quad(0,0,50,30)` (0.15) has no "small in the frame", `quad(0,0,49,30)` has it; `quad(0,0,100,85)` (0.85) has no "nearly fills", `quad(0,0,100,86)` has it |
| Low | src/pipeline.rs:267:33, 270:33, 270:45 (`+`) | `take_screen`: `t_decode` and `t_detect` computed with `+` | Only the logged `decode_ms`/`detect_ms` change (equivalent as to output) | #493 | None worth writing (needs captured tracing output) |

Summary: 23 real gaps (1 High, 20 Medium: 16 in `fit_to_frame` and 4 manual-corner
edges; 2 Low), 3 equivalent timing mutants. Changes against the b1dd22d
version of this section: `frame_lens` moved 151 -> 210; the manual-corner edge
check moved 109 -> 171 (its four `<=`/`>=` mutants still survive); `describe`'s
two boundary mutants moved 226/228 -> 287/289; the three timing mutants moved
161/164 -> 220/223; `fit_to_frame` (16 survivors, lines 133-138) is new, and
the existing tests `out_of_frame_corner_is_rejected_and_not_cached` and
`out_of_frame_corner_within_tolerance_is_clamped` already catch 13 more there (and 1 is unviable).

### screen (`src/screen.rs`)

Owner: #495 / #472 / #503. Mutants: 1263. **Partial: this measurement covers
only the first shard.** The run was `cargo mutants --file src/screen.rs --file
src/screen/multi.rs --shard 0/4 -- --bin tailvision screen` with
`CARGO_PROFILE_{TEST,DEV}_OPT_LEVEL=1`; it was stopped after **218 mutants**,
all in `src/screen.rs` lines 62 to 349 (geometry, thresholding and candidate
helpers): caught 167, unviable 17, **missed 31, timeout 3**. About 1045
mutants of `screen.rs` (everything from line 350 on: `refine*`, `rectify`,
`detect_screens`, `score`, `border_contrast`, `is_frame_quad`, lens measure) are
**not measured**, so nothing here says they are covered; the measuring items
expect the survivors there to matter most (they decide which panel wins and how
accurate the corners are). Finish with shards 1/4 to 3/4 and the rest of 0/4,
on a quiet machine with opt-level 1 or 2 (about 1.5 to 3 h per shard).
Since b1dd22d `src/screen.rs` changed in `d78884c`, `0071dd9`, `7c7088a`,
`d8458a9` (refine at full resolution, off-frame screens, plausibility rules,
small panels), so lines below may have moved.
Sketches go in `src/screen.rs` `mod tests`; none needs an image fixture. The 3
timeouts are listed as survivors (a timeout from a slowed test is not a
deliberate assertion).

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/screen.rs:97:55 (timeout), 102:28, 103:50, 106:38, 106:67 | `Quad::ordered`: centroid `/` -> `*`; sort key `-` -> `/` (2); start selection `+` -> `-`, `+` -> `*` | Corner order TL,TR,BR,BL feeds the homography and every touch coordinate; only one easy permutation is tested, so a tilted or offset quad would be mapped mirrored/rotated | #495/#472/#503 | `ordered_handles_tilted_and_offset_quads`: diamond `[(50,0),(100,50),(50,100),(0,50)]` in all 24 permutations, an offset quad `[(210,310),(300,305),(310,400),(205,405)]`, a rotated trapezoid; assert `v[0]` has min x+y and the signed shoelace area is positive |
| High | src/screen.rs:79:64, 81:24 (`==`) | `is_convex`: `%` -> `/`; `<` -> `==` | A concave dart is accepted as a screen, or a quad with a collinear vertex is rejected; both feed candidate filtering | #495/#472/#503 | `is_convex_rejects_concave_and_skips_collinear`: dart `[(0,0),(10,0),(4,4),(0,10)]` -> false; `[(0,0),(5,0),(10,0),(10,10)]` (collinear vertex skipped) -> true |
| Medium | src/screen.rs:308:39, 309:39 (4 mutants) | clip of the min-area-rect corners: `w - 1.0` / `h - 1.0` -> `+` or `/` | Corners no longer clamped inside the image (or off by one pixel), which breaks the rectified crop and the pixel at the edge | #495/#472/#503 | `ui_bright_quad_guards_and_clips`: content block touching the right and bottom edges of a 100x80 mask, rotated; assert every corner has `0 <= x <= 99` and `0 <= y <= 79` |
| Medium | src/screen.rs:302:18 (2 mutants) | `pts.len() < 64` -> `==`, `<=` | Fewer than 64 content pixels must give `None`; a 64 pixel boundary is untested | #495/#472/#503 | Same test: 63 set pixels -> `None`; 8x8 block of 64 -> `Some` |
| Medium | src/screen.rs:232:36, 221:25 (`<=`) | `quads_from_points`: `&&` -> `\|\|`; `len < 4` -> `<=` | Sub-4 px or non-convex 4-gons accepted as quads; an exact 4-point contour skipped | #495/#472/#503 | `quads_from_points_filters`: four-point square -> one quad; 3x3 square -> none; concave 4-gon -> none |
| Medium | src/screen.rs:245:47 | `candidates_from_mask`: `\|\|` -> `&&` | Hole contours or sub-4-point contours get processed, producing phantom candidates | #495/#472/#503 | `candidates_from_mask_ignores_holes`: 60x60 mask with a 40x40 white square holding a 20x20 black hole; assert only the outer quad is returned |
| Medium | src/screen.rs:349:27 | `line_rect_candidates`: `deg <= 15` -> `>` | Oblique lines count as vertical and enter the rectangle search | #495/#472/#503 | `line_rect_candidates_ignores_oblique_lines`: 200x200 edge map with an axis-aligned rectangle plus one 45 degree line; every returned quad edge within 15 degrees of the axes |
| Medium | src/screen.rs:62:11, 62:33 (both timeouts) | `dist`: `-` -> `/` | The 4 px shortest-side filter is distorted; detected only by slowness | #495/#472/#503 | `dist_pythagoras`: `dist((0,0),(3,4)) == 5`, `dist((1,1),(1,1)) == 0`, `dist((5,2),(2,6)) == 5` |
| Medium | src/screen.rs:177:5 (x2), 181:29 (x2), 185:16 | `median` -> `0`, `1`; `half` `*` -> `+`, `/`; `>=` -> `<` | The luma median sets thresholds (`detect` and the `>= 15` dark-frame guard); no direct test | #495/#472/#503 | `median_of_known_histograms`: 4x4 all 200 -> 200; `[10,10,200,200]` -> 10; `[1,2,3]` -> 2; 2x2 zeros -> 0 |
| Medium | src/screen.rs:268:27 | `bright_content_mask`: `p80 + 10` -> `*` | The cap on the percentile threshold for sparse bright content is unpinned; dim UI blocks on a dark frame vanish | #495/#472/#503 | `bright_content_mask_cap_and_size_filter`: dark 120x120 frame (10) with a dim 30x30 block (100) and a few very bright pixels; the dim block survives in the mask; a 6x6 blob (36 px < 50) is removed |
| Medium | src/screen.rs:209:5 | `invert` -> `Default::default()` | No test; the dark and bezel-hole masks do not change any asserted outcome | #495/#472/#503 | `invert_flips_every_pixel`: `[0,200]` -> `[255,55]`, double inversion is identity; plus a rig-level dark-panel frame whose result depends on the dark/bezel mask (if none exists the callers may be dead weight) |
| Low | src/screen.rs:70:11 | `polygon_area`: `+=` -> `-=` | Equivalent: only the absolute value is used | #495/#472/#503 | None |
| Low | src/screen.rs:81:24 (`<=`), 221:25 (`==`), 245:65 (2), 249:31, 284:39 (2) | `<` -> `<=`/`==`, `*` -> `/`/`+` on guards and `min_cc` | Equivalent: float-equality boundaries, early-outs, and `min_cc` is 0 at DETECT_SIZE so the 50 px floor wins either way (the floor itself is unpinned, see the `bright_content_mask` test) | #495/#472/#503 | None |

Summary of the 218 measured: 34 rows of survivors (31 missed + 3 timeout, of
which the 3 timeout rows are 62:11, 62:33 and 97:55), 26 real gaps and 8
equivalent. Note: the measuring item for this file described its run as
"shard 1 of the mutants"; the report it is based on calls it shard 0/4 and
218 of 454 mutants. They are the same data.

### screen/multi (`src/screen/multi.rs`)

Owner: #495 / #472 / #503. Mutants: 551. Run: `CARGO_PROFILE_DEV_OPT_LEVEL=2
cargo mutants --file src/screen/multi.rs -j 3 --timeout-multiplier 3 -- --bin
tailvision` at b1dd22d, cargo-mutants 27.1.0. Result: **caught 338, missed 193,
unviable 12, timeout 8** (score 338/531 = 64 %). Since b1dd22d the file changed
in `d8458a9` and `b8aba97` (new `multi/candidates.rs`).

**Spot-check at b4c4d22** (item spot-mut-screen-multi, read-only, cargo-mutants
27.1.0, opt-level 1, tests filtered with `-- --bin tailvision screen`): the six
groups in the table below (the prefix-sum row is part of `lines`) were re-run
at the tip, 331 mutants in 71 minutes:
**caught 237, missed 85, timeout 9, unviable 0**. The table's lines and counts
come from that run; "survive" counts missed plus timeout. The full 551-mutant
run was not repeated, so the 338/531 score above is unchecked at b4c4d22.
The positions it reports match `src/screen/multi.rs` as it is now (`score` at
494, `longest_run` at 247, `clip` at 512, `separate` at 542).

**Per-mutant list: partly available.** For the six groups below the spot-check
gives the survivor count and the line range, and for `score`, `Line::*` and
`longest_run` the exact positions. Its handoff did not keep the replacement
operator of each mutant, nor the individual positions inside `lines`, `clip`
and `separate`. Functions outside the six groups (`sides_and_outlines`, the
rest of `outlines_of`, `edgels`, `angle_gap`, `multi/candidates.rs`) were not
re-run and have no rows here; no `docs/mutants/` report covers this file (that
report says all 551 were not run). To get the missing positions, re-run one
group, e.g. `cargo mutants --file src/screen/multi.rs --re ' in clip$'` (the
earlier hint `--re 'clip|longest_run|separate'` was unanchored and matches
more than those three functions; use `--re ' in (clip|longest_run|separate)$'`).
Use `-j 3`, not 4+, which gives spurious timeouts, and no shared
`CARGO_TARGET_DIR`.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/screen/multi.rs:138:15 to 235:75 (`lines`) | 49 of 179 mutants survive: arithmetic, comparison and boundary mutants in the region growing (8-neighbour walk, 20 degree direction test, `0.7 * min_len` cut), the principal-axis fit, the duplicate-line test and the `backed` build | `lines` is the line fit (there is no `fit_line`): its lines become the screen's sides, and their intersections are the corners the user touches through. This is the largest gap of the section | #495/#472/#503 | `lines` takes plain `Edgel`s, so a `#[cfg(test)]` child module can call it with hand-built ones, no image. (a) Fit: a vertical run of edgels at x = 10, y = 20..=60, `dir` 0 gives exactly one `Line` with r = 10 and theta = 0 (mod pi); a 1 px diagonal from (10,10) to (60,60) gives theta = 135 degrees within 1 degree. (b) Region growing: a straight chain whose second half has `dir` 30 degrees off the first half is split in two, so with `min_len` above half its length no line is found; a chain of fewer than `0.7 * min_len` edgels gives no line and one just over it does; a chain along x = 0 and along y = h - 1 is found (frame-border neighbours). (c) Duplicates: two collinear chains give one `Line`, two parallel chains 5 px apart give two |
| High | src/screen/multi.rs:494:43, 494:54, 494:61, 494:67 (`let score = mean * (0.5 + 0.5 * weakest) * (0.5 + 0.5 * aspect);` in `outlines_of`) | 4 arithmetic mutants survive: on the `*` of `0.5 * weakest` (col 43), the `*` between the two brackets (54), the `+` (61) and the `*` (67) of `0.5 + 0.5 * aspect` | `score` decides which panel wins when several are in view, so a wrong winner means touches land on the wrong screen. It is a local expression, not a closure | #495/#472/#503 | Refactor first: move the expression into a pure `fn score(mean: f32, weakest: f32, aspect: f32) -> f32`. Then assert the exact value `score(0.8, 0.5, 0.5) == 0.45` (0.8 x 0.75 x 0.75), and that raising `weakest` or `aspect` alone raises the score. Do not use `weakest` or `aspect` of 1.0: there `0.5 * x` and `0.5 / x` are equal and the mutant survives |
| Medium | src/screen/multi.rs:224-235 (inside `lines`; the survivors are counted in the `lines` row, the last is 235:75) | mutants in the one-pixel gap bridge `hit[i] \|\| (i > 0 && i + 1 < nr && hit[i - 1] && hit[i + 1])` and the running sum that fills `Line::backed` | `backed` is a `Vec<u32>` prefix sum of edge counts per 1 px bin along the line; `Line::support` reads every side's backing from it, so a wrong sum shifts every side measure | #495/#472/#503 | No `prefix_sums(&[f32])` exists and `[1,2,3] -> [0,1,3,6]` does not fit: the sums count `bool` hits. Test through `lines` (same hand-built edgels as the `lines` row): a solid chain at x = 10, y = 20..=60 plus single edgels at y = 5 and 7 (1 px gap, bridged) and at y = 10 and 13 (2 px gap, not bridged) must give `backed.last() == Some(&46)` (41 + 3 + 2) and `backed.len() == nr + 1`. Or extract a pure `backed_from(hit: &[bool]) -> Vec<u32>` and assert `[T,F,T] -> [0,1,2,3]`, `[T,F,F,T] -> [0,1,1,1,2]`, and that a gap at index 0 or `nr - 1` is not bridged |
| Medium | src/screen/multi.rs:549 to 567 (`separate`) | 18 of 28 mutants survive: the threshold constants 0.5 (score floor), 0.7, 0.7 and 0.8 (container test), 0.2 (inner outlines apart) and 0.3 (overlap) and their comparisons are essentially untested | Decides whether two found panels are distinct; an error merges, duplicates or drops screens | #495/#472/#503 | `separate` with hand-built `Found` values (plain fields, no image): two disjoint outlines are both kept; of two overlapping outlines only the higher score stays, and an overlap share just under 0.3 keeps both; a score of exactly `0.5 * top` is kept and one just below is dropped. Container case: a big outline holding two disjoint good inner outlines is dropped, one holding a single inner outline is kept, and an inner outline stops counting when its score is under `0.7 *` the big one's, its area over `0.7 *` the big one's, or its share inside under 0.8 |
| Medium | src/screen/multi.rs:517 to 536 (`clip`) | 18 of 42 mutants survive: boundary mutants and also arithmetic ones in the `w - 1.0 - p.0` / `h - 1.0 - p.1` setup and in the output points `p + d * t` | Clamps a side to the frame (Liang-Barsky) before its backing is measured | #495/#472/#503 | Table test with exact output points, w = h = 10: inside segment (2,2)-(7,7) returns itself; crossing segment (5,5)-(15,5) returns ((5,5),(9,5)) and (-5,5)-(5,5) returns ((0,5),(5,5)); a segment parallel to an edge and outside the frame, (0,-1)-(9,-1), returns `None`; a fully outside segment (20,20)-(30,30) returns `None`; a corner touch (-1,1)-(1,-1) returns `None` (`t0 == t1`) |
| Medium | src/screen/multi.rs:254:63 (`longest_run`) | 2 of 12 mutants survive, both on the `+` of the run length `i - s + 1`. Not boundary mutants: the `<= 4` bridge boundary was caught | The run length is the sort key that ranks lines before `keep` cuts the list | #495/#472/#503 | Assert exact lengths on hand-made bool slices: `[T,T,T] -> 3` and `[F,T,T,T,T,F] -> 4`; a mutant returns 1 or 2 for the first |
| Low | src/screen/multi.rs:43:9 (`Line::support`), 58:22 (`Line::intersect`) | 3 of 60 `Line::*` mutants survive: `Line::support -> 1.0` (found only by timeout) and 2 on the `<` of `det.abs() < 1e-3` (effectively equivalent: no real pair of lines sits on that boundary) | The `Line` helpers are otherwise well covered; the old High rank was wrong | #495/#472/#503 | `Line` has `normal`, `along`, `support` and `intersect` only (no distance or angle method), and a line is `x cos(theta) + y sin(theta) = r`. Hand-built `Line`s, no image: theta = 0, r = 5 and theta = pi/2, r = 3 intersect at (5,3); two lines of the same theta return `None`; `support(0.0, 4.0)` on `t0 = 0`, `backed = [0,1,1,1,2]` is 0.5, which fails for the constant 1.0 without waiting for a timeout |

The `clip`, `longest_run`, `Line::*` and `separate` tests are cheap: no image,
run in milliseconds and do not slow the mutation loop. The `lines` and
prefix-sum sketches also need no refactor, because `lines` takes hand-built
`Edgel`s and returns the `Line`s with their `backed` sums. Only the `score`
sketch needs one: the formula is an inline expression in `outlines_of` and must
become a pure function first. The group sizes add up to the spot-check totals:
49 + 4 + 18 + 18 + 2 + 3 = 94 = 85 missed + 9 timeouts.
The 8 timeouts and 12 unviable mutants of the b1dd22d run were not examined
individually; the measuring item counts them as detected/ignored by the frame's
rules. Of the 9 timeouts at b4c4d22 the handoff names only `43:9`.

### config (`src/config.rs`)

Owner: no open plan: new plan needed. Mutants: 7: **caught 7, missed 0**,
timeout 0, unviable 0, against the full `cargo test` (9 min at `-j 4`). **No
survivors.** Not mutable by cargo-mutants and so not measured: `Store::new`,
`.mode(0o600)`, `set_permissions`, `sync_all` and `rename` in `save`; durability
across power loss cannot be observed on a host. Since b1dd22d `d6478a5` added
validation (blank `mcp_key`, out-of-range `lens_lambda`, 64 KiB cap), which is
new code outside this measurement.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | none | all 7 mutants caught | no open plan | none needed |

### touch (`src/touch.rs`)

Owner: no open plan: new plan needed. Mutants: 57: **2 survivors**, the
timeouts counted as caught, unviable 2 (both `*` -> `+`/`/` in `p * (x, y)`,
which does not compile). The measuring item restricted tests to `--bin
tailvision`; 36 mutants ended in TIMEOUT only because the whole unit-test
binary, including the slow `screen::` tests, ran per mutant, and they are
counted as caught (per-mutant logs checked for `FAILED`).
Disagreement to resolve: the earlier report `docs/mutants/touch.md` (full
`cargo test`, `-j 4`) found 0 survivors, so these two may be killed by an
integration test outside `--bin tailvision`; rerun `cargo mutants -f
src/touch.rs -F 'frame_to_screen'` with the full suite to settle it. Since
b1dd22d: `a18caae` (empty screenshot is an error) and `3fb8537` (HID tests).

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/touch.rs:72 | `frame_to_screen`: `\|\|` -> `&&` in the frame bounds check (`!(0..=fw).contains(&x) \|\| !(0..=fh).contains(&y)`) | A frame pixel outside on one axis only is accepted and then projected, giving a touch on a point that is not on the camera frame | no open plan | `frame_to_screen_rejects_a_point_outside_on_one_axis`: on a 640x480 frame with a valid quad, `frame_to_screen(-1.0, 240.0)`, `(641.0, 240.0)`, `(320.0, -1.0)`, `(320.0, 481.0)` are all `Err` |
| High | src/touch.rs:84 | `frame_to_screen`: `\|\|` -> `&&` in the +-0.02 slack check on `(u, v)` | A point outside the detected screen on one axis only (u or v beyond 1.02 / below -0.02, the other inside) is clamped onto the screen edge instead of rejected: a touch lands on the panel for a click that was off it | no open plan | `frame_to_screen_rejects_a_point_off_the_screen_on_one_axis`: quad 100..500 x 100..400 in a 640x480 frame; x = 502 with y inside gives `u > 1.02` -> `Err`; likewise y = 405 with x inside; also x = 98 (inside the slack) -> `Ok` with `u == 0.0` (the existing low-side test). A high-side case is also what the earlier report flagged as covered only indirectly |

### tailscale (`src/tailscale.rs`)

Owner: #501. Mutants: 41 (file-level count at b1dd22d; the earlier report's
combined run was 54 for board+tailscale). Result for this file: caught 17,
**missed 23 as first recorded, 26 corrected for board+tailscale after a flake
re-run**, unviable 1 (`97:24 &&` -> `||`, let-chains only take `&&`). Run:
`cargo mutants --file src/board.rs --file src/tailscale.rs --jobs 3` against
the full `cargo test`, 44 min; four `Login::start`/`247:27` mutants were first
"caught" only because `tests/lichee_init.rs::five_restarts_leave_one_loop_and_one_tailvision`
flaked under load, and were re-run with `--jobs 1`, where they survive. All
survivors spawn the real `tailscale` CLI through `PATH`; none needs a board.
Since b1dd22d three commits touched this file, `35f35e0` ("host tests for
status, arguments, errors and login; fix four faults", it adds about 24 tests),
`a68ffb6` and `ebb5175`; **most of the rows below may already be killed** and
the line numbers have moved. Re-measure before writing tests. Shared test
helper for all sketches: an executable `tailscale` shell script in a temp dir
prepended to `PATH` (the pattern in `tests/lichee_s95.rs`), guarded by a static
`Mutex`; give each test a distinct IP because the `is_peer` cache is a
process-global `OnceLock`.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/tailscale.rs:91:5 (x2) | `is_peer` -> `true` / `false` | `true`: every 100.x peer is treated as an authenticated tailnet peer (`web.rs classify`); `false`: every tailnet peer loses access | #501 | `is_peer_reads_whois_exit_and_node`: stub exit 0 + `{"Node":{}}` -> true; exit 0 + `{}` -> false; exit 1 + `{"Node":{}}` -> false |
| High | src/tailscale.rs:106:18 (x2) | `whois` guard `o.status.success()` -> `true` / `false` | `true`: a failed whois printing `{"Node":..}` is trusted as a peer; `false`: every real peer is denied | #501 | Same test (the exit-1 column kills `true`, the exit-0 column kills `false`) |
| High | src/tailscale.rs:117:5, 130:8 | `up_with_key` -> `Ok(())`; delete `!` | A rejected auth key reads as "joined the tailnet", or success is reported as an error | #501 | `up_with_key_maps_exit_status`: stub exit 0 -> `up_with_key(" tskey-abc ")` is `Ok` and recorded args contain `--auth-key tskey-abc`; stub `echo denied >&2; exit 1` -> `Err("tailscale up failed: denied")` |
| High | src/tailscale.rs:214:9 (x3) | `Login::start` -> `Ok(None)`, `Ok(Some(""))`, `Ok(Some("xyzzy"))` | The auth URL the user must open is never asserted: start would report "no URL" or hand a bogus URL to the setup page | #501 | `login_start_returns_the_auth_url`: stub `up` printing `{"AuthURL":"https://login.tailscale.com/a/abc"}` after 0.6 s then `sleep 3`; `start()` returns exactly that URL within about 2 s and `view().auth_url` equals it |
| Medium | src/tailscale.rs:255:37, 255:40 | `auth_url.is_some() \|\| !s.running`: `\|\|` -> `&&`; delete `!` | `&&` holds `start()` until `up` exits (10 s cap); deleting `!` returns after the first 250 ms tick before the URL is printed | #501 | Same test with timing: URL available within 2 s, not `None` |
| Medium | src/tailscale.rs:97:24 (x2) | cache age `<` -> `==`, `>` | The 60 s `whois` cache never hits (or serves only stale entries); a whois process per request | #501 | `is_peer_caches_for_a_minute`: stub appends a line to `$COUNT`; two calls for the same IP leave 1 line, a second IP makes 2 |
| Medium | src/tailscale.rs:141:5, 146:8 | `set_hostname` -> `Ok(())`; delete `!` | A failed `tailscale set --hostname` is silent, or a working rename reports failure | #501 | `set_hostname_maps_exit_status`: exit 0 -> Ok with args `set --hostname tailvision-01`; exit 1 with stderr `nope` -> `Err` containing `tailscale set failed: nope` |
| Medium | src/tailscale.rs:165:5, 170:8 | `logout` -> `Ok(())`; delete `!` | A failed logout resets the login state and tells the user "logged out"; or success becomes an error | #501 | `logout_maps_exit_status`: exit 0 -> Ok; `echo nope >&2; exit 1` -> `Err` containing `tailscale logout failed: nope` |
| Medium | src/tailscale.rs:247:27 (x2) | guard `st.success()` -> `true` / `false` | A failed `up` leaves `last_error` unset (no reason shown); a successful one stores `Some("")` | #501 | `login_start_exit_sets_last_error`: stub `echo boom >&2; exit 1` -> after start, `view().last_error == Some("boom")`; stub `exit 0` -> `last_error.is_none()` |
| Medium | src/tailscale.rs:27:5, 35:17, 36:17, 41:8, 43:13, 44:13 | `status` -> `Default::default()`; delete fields `backend_state`/`error` in the spawn-error and non-zero-exit branches; delete `!` in `if !out.status.success()` | The setup page shows the wrong or empty state/error text for a missing or failing CLI; success reported as `unavailable` | #501 | `status_reports_spawn_failure` (empty `PATH`: `backend_state == "unavailable"`, `error.is_some()`), `status_reports_failing_cli_stderr` (`echo 'daemon not running' >&2; exit 1`), `status_parses_running_json` (exit 0 + `{"BackendState":"Running",...}` -> `is_running()`, `error.is_none()`) |
| Low | src/tailscale.rs:97:24 (`<=`) | cache age `<` -> `<=` | Equivalent: differs only at exactly 60.000 s; no injectable clock | #501 | None |

Counts (board+tailscale combined, corrected): 26 survivors = 25 real gaps +
1 equivalent. The 5 `status` mutants (27:5 ... 44:13) are not rank-split
because they share three tests.

### board (`src/board.rs`)

Owner: #501. Mutants: 13: caught 10, **missed 0**, unviable 3 (the
`-> Board with Default::default()` mutants; `Board` has no `Default`). **No
survivors.** Covered by the unit tests in `board.rs` and
`boot_file_defaults_name_the_files` in `tests/pi_cli.rs`. Since b1dd22d `e9c4247`
added the `TAILVISION_DT_MODEL` override and a pure resolver, which is new code
outside this measurement.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | none | all 10 viable mutants caught | #501 | none needed |

### netmgr (`src/netmgr.rs` parsing)

Pinned to tip `9ce1234` (re-checked by spot-mut-netmgr; the measurement was at
b1dd22d). Owner: no open plan: new plan needed. The b1dd22d run (108 mutants,
`--exclude-re 'set_hostname|write_local_dns'`, 29 survivors) is superseded:
since then `441a6e9` and `c24e56c` added pure nmcli parsers with fixture tests,
and the re-check found every survivor inside `parse_scan` (121), `parse_saved`
(144), `parse_any_online` (106), `parse_wifi_status` (81), `connect_args` (152),
`hotspot_args` (177) and `has_connection` (531) now caught; they are removed
from this section. What survives are the `async fn` wrappers, which have no
command seam, plus `nm`, `pin_psk_only` and `internet_reachable`. They are
testable only with a command shim on `PATH` in a child process (`nm()` is a
`OnceLock`, so it cannot be flipped inside the test binary) or by making the
command runner a parameter. Not re-run, state unknown: `hostname` (586),
`set_hostname` (620) and `write_local_dns` (602); do not count them as caught.

| Rank | file:line (tip 9ce1234) | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| Medium | src/netmgr.rs:15 `nm`; dispatch `if !nm()` at 267, 283, 291, 312, 320, 328, 344, 470, 489, 499, 543 (11 sites; 603 and 624 are the excluded functions) | `nm -> true`; delete `!` in `wifi_status`, `any_online`, `scan`, `saved_networks`, `forget`, `connect`, `hotspot_up`, `activate`, `hotspot_down`, `set_country`, `ensure_usb_ethernet` | Picks nmcli vs the wpa backend; wrong on a host without NetworkManager (device class) | no open plan | Child-process test with a `nmcli` shim on `PATH` (nm true: `scan` reads the shim output) versus an empty `PATH` (wpa path, shim never spawned) |
| Medium | src/netmgr.rs:266, 282, 290, 311, 327, 343, 469, 488, 498, 542 (async wrappers) | `wifi_status`, `any_online`, `scan`, `saved_networks`, `connect`, `hotspot_up`, `activate`, `hotspot_down`, `ensure_usb_ethernet` -> `Ok(Default::default())` / `Ok(vec![])` / `Ok(false)` / `()` | The wrappers run nmcli and feed the pure parsers; replacing the body passes because no test calls them | no open plan | With the `nmcli` shim printing the fixtures of `tests/fixtures/nmcli/`: `scan("wlan0")` returns the parsed list, `saved_networks()` returns `["Home"]`, `any_online()` is true for a connected wlan0, `forget("x")` records `con delete id x`, `ensure_usb_ethernet()` records exactly one `con add` when the shim lists no `tailvision-usb` and none when it does |
| Medium | src/netmgr.rs:352 (in `hotspot_up`, 343) and 367 `pin_psk_only` | delete `!` in `if !psk.is_empty()`; `pin_psk_only` -> `()` | The hotspot is pinned PSK-only through `busctl` only when it has a password; inverted, an open hotspot gets pinned or a protected one does not; device only | no open plan | Recording `nmcli` and `busctl` shims (child process): empty psk -> no `busctl` call, non-empty -> the `busctl` calls of `pin_psk_only`; or a check on a Pi |
| Low | src/netmgr.rs:479 | `internet_reachable` -> `false` | Real TCP connect to `login.tailscale.com:443`; not exercised on purpose | no open plan | Make the address a parameter (`internet_reachable_at`); true against a loopback `TcpListener`, false against a closed port |

Summary at tip: 4 groups of confirmed survivors, all in non-pure code (3
Medium, 1 Low); no survivor remains in the pure parsers and argument builders.


#### Re-measurement by netmgr-gaps (supersedes the survivor counts above)

Re-measured at 9ce1234 plus the netmgr-gaps tests (host only; nothing was run
on a board, no nmcli was run). Tool: cargo-mutants 27.1.0.

**Restriction 1 (whole file minus the real-/etc functions):** `cargo mutants
--file src/netmgr.rs --exclude-re 'set_hostname|write_local_dns' -j 2
--timeout-multiplier 3 -- netmgr::` found 129 mutants (the file grew since
b1dd22d's 108): caught 81, missed 46, unviable 2, timeout 0. This was run
before the last test below; with it, `parse_scan` `<` -> `<=` is also caught
(45 missed, all device-only, listed next). `hotspot_up`'s `!psk.is_empty()` was
inline in the async fn; it is now the pure predicate `needs_psk_pin(psk)`
(behaviour unchanged) and is caught.

**Restriction 2 (pure logic):** `--re 'connect_args|hotspot_args|parse_|
needs_psk_pin|valid_|local_dns_text|has_connection|split_terse'` found 80
mutants: **caught 79, unviable 1, missed 0, timeout 0.**

Tests added: exact psk tail of `connect_args` and `hotspot_args`, 
`needs_psk_pin`, hostname 63/64 and hyphen boundaries, and equal-signal
`parse_scan` keeps the first entry. The earlier High/Medium rows for `connect`
psk, `hotspot_up` psk, `wifi_status`, `saved_networks` (parser), `scan`
(parser) and `any_online` (parser) are caught.

Still missed, all device-only (need a real `nmcli`/`busctl`/network; the
`nm()` dispatch is a `OnceLock` that probes the host):

| file:line | Mutation | Why still missed |
|---|---|---|
| 16 | `nm` -> `true`/`false` | host probe of NetworkManager |
| 47, 52 | `nmcli` -> `Ok("xyzzy")`/`Ok("")`; delete `!` | runs the real `nmcli` |
| 267 | `nmcli_owned` -> `Ok(..)` (x2) | same |
| 272, 277 | `wifi_status` -> `Default`; delete `!`; `==` -> `!=` | async nmcli glue; the parsing is in `parse_wifi_status` (caught) |
| 288, 296, 317, 325, 333, 349, 475, 494, 504, 548, 554 | `!nm()` deletions and whole-body replacements of `any_online`, `scan`, `saved_networks`, `forget`, `connect`, `hotspot_up`, `activate`, `hotspot_down`, `set_country`, `ensure_usb_ethernet`, `radio_on` | dispatch to nmcli vs the wpa backend; needs a shim on `PATH` in a child process |
| 373, 420 (x3), 466 (x2) | `pin_psk_only` -> `()`, match guard, `&&` -> `\|\|` | `busctl` against wpa_supplicant over D-Bus |
| 485 | `internet_reachable` -> `true`/`false` | real TCP connect to `login.tailscale.com:443` |
| 592 | `hostname` -> `Ok("")`/`Ok("xyzzy")` | reads the real hostname |

`set_hostname` and `write_local_dns` remain unmeasured (they rewrite the real
hostname and `/etc`); their pure parts `valid_hostname` and `local_dns_text`
are caught (restriction 2).

### netmgr/wpa (`src/netmgr/wpa.rs` parsing)

Pinned to tip `9ce1234` (re-checked by spot-mut-netmgr; the measurement was at
b1dd22d, 239 mutants, whole file, caught 118, missed 106, unviable 12, timeout 2).
Owner: no open plan: new plan needed. Since b1dd22d the file gained the `Sys`
seam (`9de19df`), the board faults 1 to 9, `7be5a15` and `3f7f180`; the tool now
lists 332 mutants. The re-check found G1 (`run`), G4 (`decode_conf_ssid`), G5
(`conf_string`) and G6 (`network_block`) caught at the tip; they are removed.
The rows below are the survivors it confirmed. Not re-run, state unknown, so
not listed as survivors: `pid_of` (179; keep its `pid > 0` guard pinned: the
`Some(0)` mutant makes `stop_pidfile` call `kill(0, SIGTERM)` and kills the
harness), `set_hostname` (1166, old G14: the `/etc/hosts` rewrite), `write_local_dns`
(1080, old G12) and the 65 device-only mutants of the b1dd22d run (wrappers
over `wpa_cli`, `supplicant_running`, `start_client`/`stop_client`,
`read_conf`/`write_conf`, `carrier`, `bring_up`, `hotspot_up`/`down`,
`ensure_link_local`, `set_country`); the `Sys` fake of the tip may reach most of
them. Re-run the tool on the file before ranking those.

| Rank | file:line (tip 9ce1234) | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/netmgr/wpa.rs:764-773 (G10) | `network_id`: `>=` -> `<`, `&&` -> `\|\|`, `==` -> `!=` (the `f.len() >= 2 && decode_cli(f[1]) == ssid` line, 770) | Picks the wpa network id of an SSID: forget or connect would act on the wrong saved network | no open plan | Extract `network_id_from(list, ssid)`, or drive `network_id` through the `Sys` fake: header + `0\tHome\tany\t[CURRENT]` + `1\tCafe\tany` gives `"1"` for Cafe; unknown SSID and header-only are errors; a one-field row is skipped; an escaped `\x20` SSID matches its decoded form |
| Medium | src/netmgr/wpa.rs:874-878 (G11) | `connect` -> `Ok(())` | A bad password must fail in `network_block` before any I/O, hermetic (`connect_in` 878 is the body) | #591: closed (see 6.2 #591) | `connect("wlan0","Home","short")` is `Err` mentioning "8 to 63"; so is `"bad\"pass1"`; or call `connect_in` on the fake |
| Medium | src/netmgr/wpa.rs:295-303 (G3) | `ipv4` -> `Some("xyzzy")`, `Some("")`, `None`; `!=` -> `==` in `skip_while` | The address shown on the setup page; `ip -o addr` parsing is trapped in an async fn | #591: closed (see 6.2 #591) | With the `Sys` fake returning `"2: wlan0    inet 192.168.1.7/24 brd ..."` -> `Some("192.168.1.7")`; empty output -> `None`; `inet6 fe80::1/64` only -> `None`; or extract `parse_ipv4(out)` |
| Medium | src/netmgr/wpa.rs:742-760, guard 746, compare 755 (G9) | `parse_scan_results`: guard -> `false`; `<` -> `==`, `<=` in `existing.signal < ap.signal` | Duplicate SSIDs must collapse to the strongest signal, equal signal keeps the first | #591: closed (see 6.2 #591) | Two lines for one SSID at -80 and -50 give one AP with the stronger signal, in either order; two equal-signal lines keep the first's `security` |
| Medium | src/netmgr/wpa.rs:601-632 (G7) | `decode_cli`: `+` -> `*`, `-` in `i + 1 < b.len()` (606) and `i + 4 <= b.len()` (608); `<` -> `<=`; guard -> `true`; `+=` -> `-=`, `*=` (614, 618, 627, 630) | Trailing backslash or truncated `\x` escape in a `wpa_cli` SSID: panic or hang (the sibling index-advance mutants hang and are detected by timeout) | #591: closed (see 6.2 #591) | `decode_cli("ab\\") == "ab\\"`; `("a\\x4") == "a\\x4"`; `("\\xZZ!") == "\\xZZ!"`; `("\\x41") == "A"` |
| Medium | src/netmgr/wpa.rs:655-661 (G8) | `wifi_status_in` (was `wifi_status`): -> `Ok(Default::default())`; delete `!` at 656; delete field `state` | Missing-interface state (the `/sys/class/net/<iface>` check; hermetic with the fake's `path`) | #591: closed (see 6.2 #591) | `wifi_status_in(fake, "nonexist0")` is `Ok` with `state == "missing"`, `connection == None`, `ip == None` |
| Medium | src/netmgr/wpa.rs:217-231 (G2) | `stop_pidfile`: `&&` -> `\|\|`; `<` -> `>`, `==` in line 222 | `>` and `==` skip the 2 s SIGTERM grace and SIGKILL at once; `&&` -> `\|\|` spins 2 s on a dead pid | #591: closed (see 6.2 #591) | With the `Sys` fake (virtual clock): a process that exits on TERM is signalled once with TERM and never KILL; one ignoring TERM gets KILL only after the virtual 2 s; a stale pid file returns without advancing the clock |
| Medium | src/netmgr/wpa.rs:1173-1176, 1180 (G13) | `ensure_usb_ethernet`: delete `!` (x2), `&&` -> `\|\|` in `!name.is_empty() && !name.contains('(')` (1175) | The `ifname` filter (empty or containing `(`) picks the usb gadget interface | #591: closed (see 6.2 #591) | Extract `usable_ifname(raw)`; `"usb1\n"` -> `Some("usb1")`, `""`/`"\n"`/`"(unnamed net_device) (uninitialized)"` -> `None` |
| Low | src/netmgr/wpa.rs:222 (`<=`), 1047 `eui64_link_local` (`\|` -> `^` in `g`, 1056) | `stop_pidfile` `<` -> `<=`; `eui64_link_local` `\|` -> `^` | Equivalent: the exact 2 s nanosecond boundary; `hi << 8` and `lo as u16` occupy disjoint bits | no open plan | None |

Summary at tip: 8 groups of confirmed survivors (G10, G11, G3, G9, G7, G8, G2,
G13) and 2 equivalent mutants; G1, G4, G5, G6 are caught. G12, G14, `pid_of`
and the device-only group are not re-run (see above).
Later: G2, G3, G7, G8, G9, G11 and G13 are closed under #591 (tests at
`95111bf` and `65b81b8`, whole-file re-run at `f2d3658`); see 6.2 #591. The
Low row's `stop_pidfile` `<` -> `<=` is no longer equivalent: on the test
fake's virtual clock it SIGKILLs at 2.1 s instead of 2 s, and a test catches it.


## 6. Ranking and handoffs by owning plan

### 6.1 Overall ranking, all modules

High first; within a rank, credential and coordinate paths first, then cheapest
test. Owner in brackets. Screen rows cover only the measured shards.

1. [High] `wpa.rs:764` `network_id` (G10): forget or connect acts on the wrong saved network [no open plan]; `network_block`, `conf_string`, `decode_conf_ssid` are caught at tip 9ce1234.
2. [Medium] `netmgr.rs` async wrappers, `nm` dispatch, `pin_psk_only` (352, 367): need a command shim; the pure parsers and `connect_args` are caught at tip 9ce1234 [no open plan].
3. [High] `touch.rs:72, 84` `||` -> `&&` in `frame_to_screen`: touches outside the screen are accepted [no open plan].
4. [High] `tailscale.rs:91, 106, 117, 130, 214` peer, whois, `up_with_key` exit status and login URL [#501].
5. [High] `lens.rs:217-229` downscale path of `measure_once` (12 mutants, untested for every real capture) [no open plan].
6. [High] `lens.rs:252, 295, 302, 306` side window, pincushion grid bound, sub-grid refinement [no open plan].
7. [High] `screen.rs:97-106, 79, 81` `Quad::ordered`, `is_convex`; `multi.rs:494` `score` (4 survivors at b4c4d22) and `multi.rs:138-235` `lines`, the line fit (49 of 179 survive, prefix sum of `backed` included) [#495/#472/#503].
8. [High] `pipeline.rs:214` `frame_lens` -> `None` drops the lens profile [#493].
9. [Medium] `mjpeg.rs:97, 72` standalone-marker step and half-matching SOI [no open plan].
10. [Medium] `lens.rs` reach, MIN_SIDES, rms units, blank guard, band/threshold, `trim_outliers` [no open plan].
11. [Medium] `wpa.rs` G2, G3, G7, G8, G9, G11, G13: closed [#591, see 6.2]; `multi.rs:549-567` `separate` (18 of 28 survive), `multi.rs:517-536` `clip` (18 of 42), `multi.rs:254` `longest_run` (2 of 12) and `screen.rs` clip/`median`/`dist` [#495/#472/#503]; `pipeline.rs` `fit_to_frame` bounds (137-142, 16 survivors) and manual-corner edge operands (175) [#493]; `tailscale.rs` 255, 247, 97, 141-170 [#501].
12. [Low] logging, `Display` text, timing and tie-equivalent mutants everywhere; no test. Also Low, with a cheap test: `multi.rs:43, 58` `Line::support` and `Line::intersect` (3 of 60 survive) [#495/#472/#503].

Not a survivor but worth one line: the timeouts (`lens.rs:300` x2, `mjpeg.rs:84, 97, 106`) mean a plain `cargo test` would hang on those regressions; bound the loops.

### 6.2 Missing tests by owning plan

Layout (one subsection per owner, ordered as in the owner map; list High first):

```
### #NNN  <plan topic>  (files: ...)
Score: caught/(caught+missed) per file.
1. [High] file:line  mutation  -> test to add (name, input, expected value)
2. [Medium] ...
```

Lines are b1dd22d lines and the owning files have changed since (section 5);
re-measure the file before writing a test. The cross-module ranking is in
6.1; the per-owner lists follow.

### #495 / #472 / #503  screen work  (files: src/screen.rs, src/screen/multi.rs)

Score: screen.rs **167/198 = 84 % on the measured 218 mutants only** (about
1045 not measured); screen/multi.rs 338/531 = 64 % at b1dd22d. The spot-check
at b4c4d22 re-ran six groups (331 mutants: caught 237, missed 85, timeout 9);
the multi.rs lines below are from it, the sketches are in section 5, screen/multi.

1. [High] screen.rs:97, 102, 103, 106 `Quad::ordered` -> `ordered_handles_tilted_and_offset_quads` (diamond in all 24 permutations, offset quad; `v[0]` has min x+y, positive signed area).
2. [High] screen.rs:79, 81 `is_convex` -> `is_convex_rejects_concave_and_skips_collinear`.
3. [High] multi.rs:138 to 235 `lines` (the line fit, 49 of 179 survive) -> hand-built `Edgel`s: exact theta and r, region growing, the `0.7 * min_len` cut, duplicates.
4. [High] multi.rs:494 `score` (inline expression in `outlines_of`, 4 survive at cols 43, 54, 61, 67) -> make it a pure function first, then assert its exact value.
5. [Medium] multi.rs:224-235 `backed` prefix sum (inside `lines`, counted there), 549-567 `separate` (18 of 28, add the container case), 517-536 `clip` (18 of 42), 254:63 `longest_run` (2 of 12) -> cheap table tests with hand-built values, no images.
6. [Medium] screen.rs:308/309 clip, 302 `pts.len() < 64`, 232/221 `quads_from_points`, 245 holes, 349 oblique lines, 62 `dist`, 177 to 185 `median`, 268 cap, 209 `invert`: the sketches in section 5.
7. [Low] multi.rs:43:9 `Line::support -> 1.0` (timeout only) and 58:22 `Line::intersect` boundary (2, effectively equivalent): 3 of 60 `Line::*` mutants -> hand-built `Line`s in the `x cos(theta) + y sin(theta) = r` form.
8. Unmeasured: finish the rest of `screen.rs` (line 350 on, including `score`, `border_contrast`, `is_frame_quad`, `refine_with_edges`) before ranking.

### #493  pipeline  (files: src/pipeline.rs)

Score: 47/73 = 64 % (26 survivors, 3 equivalent) at bb4ad47.

1. [High] pipeline.rs:214 `frame_lens` -> `None` -> `frame_lens_builds_the_profile_for_this_frame_size`.
2. [Medium] pipeline.rs:137-142 `fit_to_frame` (16 mutants: tolerance, half-finite guard, `||` chain, left/top and right/bottom bounds) -> `fit_to_frame_tolerance_is_two_percent_of_the_frame`, `fit_to_frame_rejects_a_half_non_finite_corner`, `fit_to_frame_rejects_a_corner_past_any_single_edge`, plus per-edge accept/clamp/reject cases at exactly `-tx`, `w + tx`.
3. [Medium] pipeline.rs:175 (4 `<=`/`>=` mutants) -> `manual_corners_on_the_frame_edge_are_accepted`, one variant per operand.
4. [Low] pipeline.rs:334, 336 `describe` hint boundaries (2 mutants) -> `describe_hint_boundaries_are_exclusive`.
5. [Low] pipeline.rs:267, 270 (3 timing mutants, equivalent) -> no test.

### #501  tailscale and board  (files: src/tailscale.rs, src/board.rs)

Score: board.rs 10/10 (no survivors); tailscale.rs 17 caught, 26 missed as corrected (about 40 %).
Re-measure first: `35f35e0` added host tests for most of these.

1. [High] tailscale.rs:91 `is_peer` -> true/false, 106 `whois` guard -> `is_peer_reads_whois_exit_and_node`.
2. [High] tailscale.rs:117, 130 `up_with_key` -> `up_with_key_maps_exit_status`.
3. [High] tailscale.rs:214 `Login::start` (3 mutants) -> `login_start_returns_the_auth_url`.
4. [Medium] tailscale.rs:255, 247, 97, 141/146, 165/170, 27 to 44 -> the matching tests in section 5.

### #591  wpa.rs pid files and survivors  (files: src/netmgr/wpa.rs)

G8, G9, G11 and G13 re-measured at `95111bf` (tests added there; the H1/H2
fix `6b0b6b6` is in). Re-measured again at `66f4638` (the tip; wpa.rs unchanged since
`0efd50b`): the same 31 mutants, 28 caught, 1 missed, 0 timeout, 2 unviable,
so the counts below hold. No new survivor; the groups stay closed. That run
used `-C --bin=tailvision --timeout 120 -j 2 -- netmgr::wpa` (the filter is
needed: the whole unit-test binary takes 273 s and trips the baseline
timeout). Before the tests, at `0a72bf7`: 27 mutants, 15 caught,
11 missed, 1 unviable. Command (about 6 minutes):

```
RE='(\b(wifi_status_in|parse_scan_results|connect|connect_in|ensure_usb_ethernet|usable_ifname)\b)'
cargo mutants --file src/netmgr/wpa.rs --re "$RE" --timeout 120 -j 2 -- netmgr::wpa
```

Result: 31 mutants (the 27, plus `usable_ifname`'s own whole-function
replacements), 28 caught, 1 missed, 0 timeout, 2 unviable.

| Group | Function (line at 66f4638) | Caught | Missed | Unviable | State | Tests |
|---|---|---|---|---|---|---|
| G8 | `wifi_status_in` (655) | 6 | 0 | 0 | caught | `wifi_status_of_a_missing_interface_says_missing`, `wifi_status_without_a_supplicant_says_unavailable`, `wifi_status_reports_the_address_only_when_connected` |
| G9 | `parse_scan_results` (742) | 13 | 0 | 1 | caught | `scan_results_keep_the_strongest_row_of_an_ssid`, `scan_results_keep_the_first_row_of_an_ssid_on_equal_signal` |
| G11 | `connect` / `connect_in` (874, 878) | 3 | 0 | 0 | caught | `connect_refuses_a_short_password_before_touching_the_system` |
| G13 | `usable_ifname` (1173), `ensure_usb_ethernet` (1180) | 6 | 1 | 1 | caught, one equivalent | `usb_ifname_is_used_only_once_the_kernel_named_it` |

- G9 unviable: 743:5 `parse_scan_results -> vec![Default::default()]`
  (`AccessPoint` has no `Default`).
- G13: the ifname filter is now the pure function `usable_ifname` (no
  behaviour change); its 6 mutants are caught. Unviable: `&&` ->
  `||` in the `if let ... && let ...` chain of `ensure_usb_ethernet`
  (1210:13 at the tip `36c101d`; 1188:13 at `66f4638`). It does not compile:
  rustc says "`||` operators are not supported in let chain conditions"
  (checked by hand at `36c101d`). It is not a survivor, so no test is
  possible or needed.
- G13 missed, equivalent for any host test: 1203:5 (1181:5 at `66f4638`) `replace
  ensure_usb_ethernet with ()`. It is a public entry point on the real
  system with no `Sys` argument: it reads configfs and `/sys/class/net`,
  writes `/proc/sys/net/ipv4/ip_forward` and runs `ip`, `dnsmasq` and
  `iptables` as root. A unit test cannot run it, and moving its body onto
  the `Sys` seam would still leave this `REAL` wrapper with the same
  survivor. Only a board check (the USB gadget link up at 10.42.1.1/24)
  sees it.

Re-run at `36c101d` for `ensure_usb_ethernet` only (c3-usbeth-fix;
`cargo mutants --file src/netmgr/wpa.rs --re ensure_usb_ethernet --timeout 300
-- netmgr::wpa`, 15 min): 4 mutants, 2 caught (658:13 and 671:13 `delete field
state` in `wifi_status_in`, which the `--re` also matches; G8 tests), 1 missed
(1203:5 `-> ()`, equivalent, above), 1 unviable (1210:13 `&&` -> `||`).

Settled at `5a4224a` (c3-1210-close), cargo-mutants 27.1.0, one mutant only:
`cargo mutants --file src/netmgr/wpa.rs --re '1210:13' --timeout 300 --jobs 1
-- netmgr::wpa` (the `--re` also matches the two `wifi_status_in` 658/671
mutants): "3 mutants tested in 4m: 2 caught, 1 unviable". The 1210:13 log
(`mutants.out/log/src__netmgr__wpa.rs_line_1210_col_13.log:187`) has rustc's
"error: `||` operators are not supported in let chain conditions". So 1210:13
is unviable, not missed; no test is possible or needed, and none was added.

Also added at `95111bf` (not mutation groups; h1h2-review):
`stop_procs_sends_no_sigterm_to_a_pid_that_is_no_longer_the_daemon`
(fails with the `if !ours(pid) { continue; }` before SIGTERM removed) and
`stop_pidfile_does_not_signal_a_stranger_the_pid_file_names_during_the_wait`.

G2, G3 and G7 re-measured at `65b81b8` (tests added there; test code
only). Before, wpa-measure-a counted for G2 5 of 9 caught and 1 timeout,
and for G3 and G7 the missed mutants of the rows in section 5. A first run
with draft tests (not a clean baseline) still missed 222:34 `<` -> `<=` in
`stop_pidfile` and timed out on 222:13 `&&` -> `||`, 614:27 and 618:23 `+=`
-> `*=`. Command:

```
RE='(replace (stop_pidfile|ipv4|decode_cli)\b| in (stop_pidfile|ipv4|decode_cli)$)'
CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=aslimit.sh \
  cargo mutants --file src/netmgr/wpa.rs --re "$RE" -C --bin=tailvision \
  --timeout 120 -j 2 -- netmgr::wpa
```

`aslimit.sh` is `exec prlimit --as=2147483648 -- "$@"`: it caps each test
process at 2 GiB of address space. Some `decode_cli` index mutants loop
forever and push a byte on each turn. Without the cap they eat the machine's
memory until the OOM killer or the timeout ends them; on an 8 GB worker that
killed the run twice. `-C --bin=tailvision` builds only the unit-test
binary (the 92 `tests/` targets do not contain this module). Running jobs in
parallel without it made the test phase wait on cargo's package-cache lock.
Those waits showed up as false timeouts. The `--re` also matches the two
`delete field state` mutants of `wifi_status_in` (G8, both caught).

Result: 46 mutants (G2 9, G3 4, G7 31, G8 2), 44 caught, 0 missed,
0 timeout, 2 unviable.

| Group | Function (line at 65b81b8) | Caught | Missed | Unviable | State | Tests |
|---|---|---|---|---|---|---|
| G2 | `stop_pidfile` (217) | 7 | 0 | 2 | caught | `stop_pidfile_sigkills_a_daemon_ignoring_sigterm_exactly_at_two_seconds`, with the H1/H2 tests above it |
| G3 | `ipv4` (295) | 4 | 0 | 0 | caught | `ipv4_is_the_inet_address_without_its_prefix` (new `ip_addr` knob on the test fake) |
| G7 | `decode_cli` (601) | 31 | 0 | 0 | caught | `decode_cli_keeps_a_cut_off_escape_as_it_is`, `cli_escapes` |

- G2 unviable: 222:26 `-` -> `+`, `/` in `sys.now() - asked` (no `Instant +
  Instant` or `Instant / Instant`).
- G2 222:34 `<` -> `<=` was listed as equivalent (the exact 2 s boundary).
  On the fake's virtual clock 20 polls of 100 ms make exactly 2 s. With
  `<=` the wait takes one more poll and SIGKILLs at 2.1 s, so the new test
  asserts exactly 2 s. 222:13 `&&` -> `||` never ends the wait for a daemon
  that ignores SIGTERM. That test, and the older
  `stop_procs_and_stop_pidfile_still_end_a_daemon_that_ignores_sigterm`,
  now fail from an `on_sleep` guard after 10 virtual seconds, where before
  they hung until the timeout.
- G7: the malformed escapes in the new test stand at index 0, and the valid
  `\x41` is mid-string (`a\x41b`), so the index-advance mutants panic on
  underflow or skip a byte. Two of them still loop: 618:23 `+=` -> `*=`
  (`i *= 1` on the fallback path) and 614:27 `+=` -> `-=` (through older
  tests that decode a `\x` escape mid-string). Under the 2 GiB cap their test process aborts with
  "memory allocation ... failed", so cargo-mutants counts them caught.
  Without the cap they are detected only by timeout or OOM. That is how
  the code behaves: no input can stop an endless loop in a pure function.

Whole file at the tip `f2d3658` (cargo-mutants 27.1.0; c3-doc-reconcile; the
`65b81b8` run, 359 mutants, is superseded). Command, with the runner above:

```
CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=aslimit.sh \
  cargo mutants --file src/netmgr/wpa.rs -C --bin=tailvision -j 3 \
  --timeout 300 -o "$TMPDIR/mut" -- netmgr::wpa
```

369 mutants in 35 minutes: 276 caught, 57 missed, 2 timeout, 33 unviable,
1 failure. The failure is 206:5 `pid_of -> Some(0)`: `stop_pidfile(&REAL,
...)` in `stop_pidfile_removes_a_stale_file_without_signalling` then sends
`kill(0, SIGTERM)` to the test's own process group, and cargo ends on
SIGTERM, so the mutant is detected. Keep this in mind before running the
tool outside a process group of its own.

None of the 57 missed and 2 timeouts is in G2, G3, G7, G8, G9, G11 or G13,
apart from the documented equivalent 1203:5 `ensure_usb_ethernet -> ()`
(G13, above). 1210:13 `&&` -> `||` in `ensure_usb_ethernet` is unviable
(a let chain does not compile with `||`). No test was added by this run.
The rest are outside the seven groups:
- device-only wrappers over the real system: `Real`'s `alive` (107),
  `signal` (113), `processes` (117, 4 mutants) and `sleep` (139);
  `hostname` (308, 2), `wifi_status` (652, the `REAL` wrapper of the G8 body
  `wifi_status_in`, so equivalent for host tests for the same reason as
  `ensure_usb_ethernet`), `carrier` (704, 705), `any_online` (709, 2),
  `any_online_in` (713, 715:8, 715:30), `scan` (770), `saved_networks` (819, 3),
  `reconfigure` (827), `forget` (834), `activate` (929), `hotspot_up` (1024),
  `ensure_link_local` (1120), `hotspot_down` (1161), `write_local_dns`
  (1175, old G12), `set_hostname` (1268, 1273, 1274:16, 1281; old G14),
  `set_country` (1299, 2);
- `ensure_client -> Ok(())` (766:5): missed (earlier versions of this
  section listed it as a timeout); not in a c3 group;
- `pid_of` 211:10 `>` -> `>=` (pid 0 also fails the `/proc/0` name check);
  `stop_procs` 277:54 `<` -> `<=` (the 2 s boundary, as G2's was);
  `parse_conf` 376:32 `-=` -> `+=`, `/=`; `start_client` 556:36 (3);
  `scan_in` 783:31, 788:52; `forget_in` 839:32; `bring_up` 875:36, 878:32 (3);
  `ap_enabled` 1091:22 (3), 1106:18; `hotspot_down_in` 1166:29;
  `eui64_link_local` 1150:47 `|` -> `^` (equivalent, see the table in
  section 5);
- timeouts (2): `stop_procs` 261:32 `>=` -> `<` and 277:33 `&&` -> `||`.

The 33 unviable are type errors (`Instant + Instant`, `Instant / Instant`,
`Default` missing on `AccessPoint`, `Network`, `Out`, `Shared`), the
`&&` -> `||` let chains (1210:13, 1274:9, 1275:9) and `+` -> `-`, `*` on
`String + &str` (1287:54).

G10 (`network_id`) has no missed mutant in this run.

### No open plan: new plan needed  (files: src/lens.rs, src/mjpeg.rs, src/touch.rs, src/netmgr.rs, src/netmgr/wpa.rs; config.rs has no gap)

Score: lens.rs 339 caught of 413 mutants in lens and mjpeg together, 59 lens and 3 mjpeg missed; config.rs 7/7; touch.rs 55/57 viable caught (the earlier full-suite report says 55/55: reconcile); netmgr.rs and wpa.rs: the b1dd22d scores (59/88, 121/227) are superseded, see the netmgr sections (tip 9ce1234).

1. [High] touch.rs:72, 84 `||` -> `&&` in `frame_to_screen` -> one-axis out-of-range tests.
2. [High] wpa.rs:764 G10 `network_id` (G4, G5, G6 are caught at tip 9ce1234).
3. [Medium] netmgr.rs async wrappers, `nm`, `pin_psk_only` (tip 9ce1234): command shim in a child process; the parsers and `connect_args` are caught.
4. (closed) wpa.rs G2, G3, G7, G8, G9, G11, G13: all closed under #591 above (G1 is caught; G12, G14 are not in it, see the whole-file run there).
5. [Medium] accept-side tests for `set_hostname` and `write_local_dns` (not re-run; the scan, `any_online` and `has_connection` parsers are caught).
6. [Medium] wpa device-only mutants (not re-run) and the netmgr wrappers: the `Sys` seam of `9de19df` covers wpa.rs; netmgr.rs needs a shim.
7. [High] lens.rs:217-229 downscale (`measure_on_a_frame_wider_than_1024`), 295 (`measure_recovers_a_pincushion_lens`), 302/306 (`measured_lambda_is_refined_below_the_grid_step`), 252 (`edge_points_cover_the_middle_84_percent_of_each_side`): new tests in `lens.rs`'s own `mod tests` with a synthetic-scene helper; see the lens section.
8. [Medium] lens.rs:282/284, 273, 317-319, 198, 232/234, `trim_outliers` 355/365; mjpeg.rs:97, 72: sketches in section 5.
9. [Low] lens.rs:204, 179, 249:21, 257; equivalent ties: no test. Bound the `lens.rs` grid loop and the `mjpeg.rs` scan loop (7 mutants, 2 lens and 5 mjpeg, are detected only by timeout in a release build).
