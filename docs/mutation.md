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

Owner: no open plan: new plan needed (`mjpeg.rs` repairs UVC frames, it has no
recording code, so #495 does not own it; its only caller is `capture.rs`).
Mutants at `3fb85377d1f7`: 3 missed (2 real, 1 equivalent), rest caught or timeout (totals above).
Since b1dd22d `490730e` added the EOI / stuffed `FF00` guard (18 lines), so
lines 100 and later moved by about 4 (re-checked at `6ad25cb` by
`spot-mut-lens-mjpeg`: the three survivors are still at 72:20, 72:44 and 97:19,
sketches verified against the source). The b1dd22d run (41 mutants: 35
caught, 3 missed, 3 timeouts, `docs/mutants/mjpeg.md`) found the same two real
gaps and one equivalent mutant as the later run. The b1dd22d run saw three
timeouts here; the later run's five timeouts are split between the two files
and its notes name only `mjpeg.rs:84:19` as detected by timeout alone. The
`6ad25cb` release re-run has 5 mjpeg timeouts: 84:19, 97:19 (`-=`), 106:19 (`-=`),
106:24 (`-`, `*`); the `-=` ones may be caught by an overflow panic in a debug
build (not run). The old `102:24` entry was wrong; the loop step is at 106.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| Medium | src/mjpeg.rs:97:19 | `i += 2` -> `i *= 2` (standalone SOI/TEM/RSTn) | A standalone marker after a segment (not at offset 2) makes the cursor overshoot, so the DHT is not inserted or lands at the wrong offset and the camera frame stays undecodable. Only the SOS at the right place hides it today | no open plan: new plan needed | `standalone_marker_after_a_segment_is_skipped_by_two`: `FF D8, FF E0 00 04 00 00, FF D0, FF DA 00 02 AA`; assert `out.len() == f.len() + 420`, DHT at offset 10 |
| Medium | src/mjpeg.rs:72:44 | `frame[0] != 0xFF \|\| frame[1] != SOI` -> `&&` | A frame where only one of `FF D8` matches is treated as a JPEG and gets 420 bytes inserted into non-JPEG data | no open plan: new plan needed | `half_matching_soi_passes_through`: `[0x00, SOI, FF, SOS, 00, 02, 11, 22]` and `[FF, D9, FF, SOS, ...]`; assert `ensure_dht(f) == f` |
| Low | src/mjpeg.rs:72:20 | `frame.len() < 4` -> `<=` | Equivalent: at length 4 the loop test `i + 4 <= len` fails at once, same bytes out | no open plan: new plan needed | None |
| not a survivor | src/mjpeg.rs:84:19, 97:19, 106:19, 106:24 | `i += 1` -> `*= 1`; `i += 2` -> `-= 2`; `i += 2 + len` -> `-= 2 + len`, `i += 2 - len`, `i += 2 * len` | TIMEOUT: endless loops on `FF FF` fill, on SOI at 2, on a zero-length segment. Detected only by the timeout (a hang, not a failure) in a release build; the `-=` forms may instead be caught by an overflow panic in a debug build (not run) | no open plan: new plan needed | Optional: run `ensure_dht` on a thread and `recv_timeout` the result so a hang fails fast; or bound the loop by `frame.len()` iterations |

Counts: 2 real gaps, 1 equivalent, 3 hang-detected at b1dd22d; at `6ad25cb` the same 2 real gaps and 1 equivalent survive, with 5 timeouts (84:19 hang-only in any build; the `-=` ones unconfirmed in debug).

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

**Per-mutant list not available.** The 193 missed and 8 timeout lines were in
the measuring task's `mutants.out/`, which did not travel, and the handoff kept
only the grouping below; no `docs/mutants/` report covers this file (that
report says all 551 were not run). The rows therefore name functions, not
lines. To recover the list, re-run the command above (many hours; use `-j 3`,
not 4+, which gives spurious timeouts, no shared `CARGO_TARGET_DIR`) or after
adding tests `--re 'clip|longest_run|separate'`.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/screen/multi.rs:494 (`score` in `outlines_of`) | arithmetic/comparison mutants in the inline `score = mean * (0.5 + 0.5 * weakest) * (0.5 + 0.5 * aspect)` (not a closure; not re-measured at aad3ccb) | `score` decides which panel wins when several are in view, so a wrong winner means touches land on the wrong screen | #495/#472/#503 | Refactor first: make `score` a pure function of its measured inputs. Then table test: two hand-built candidates where the formula's terms (area, contrast, aspect) order them one way; assert the winner, and flip each term in turn |
| High | src/screen/multi.rs: line fit (`Line::*`, the fit loop) | arithmetic and boundary mutants | Edge lines position the corners the user touches through | #495/#472/#503 | `Line::*` need no fixture: assert `Line` intersection, distance and angle on hand-computed lines (e.g. y = x and x = 5 meet at (5,5)). The fit loop must first become a pure `fit_line(points) -> Line`; test with exact collinear and noisy points |
| Medium | src/screen/multi.rs:232-238 (inline in `lines`) and 235 | **measured survivors at aad3ccb, 235:34, :43, :47, :61, :75**: `>`->`<`, `+`->`-`/`*`, `<`->`>`/`==`/`<=`, `-`->`+`/`/` in the bridge-one-pixel-gap condition `hit[i] \|\| (i > 0 && i + 1 < nr && hit[i-1] && hit[i+1])` | Wrong sums shift every box measure derived from them | #495/#472/#503 | The loop is inline in `lines`, not a builder: extract a pure `bridge_gaps(hit:&[bool]) -> Vec<bool>` and `prefix(&[bool]) -> Vec<u32>`; assert `[1,0,1] -> [1,1,1]`, that gaps at both ends are not bridged (`i>0`, `i+1<nr`), and `[1,1,0,1] -> prefix [0,1,2,2,3]` |
| Medium | src/screen/multi.rs: `separate` | boundary and comparison mutants | Decides whether two found panels are distinct; an error merges or duplicates screens | #495/#472/#503 | `separate` with hand-built `Found` values (no image): overlapping boxes merge, disjoint ones stay, touching boxes at the threshold boundary |
| Medium | src/screen/multi.rs: `clip` | boundary mutants | Clamps boxes to the frame | #495/#472/#503 | Table test: inputs at -1, 0, w-1, w, w+1 |
| Medium | src/screen/multi.rs: `longest_run` | boundary mutants | Run length used to find an edge | #495/#472/#503 | Table test on hand-made bool slices: empty, all false, one run, two runs of equal length |

Spot-check of this section ran at commit aad3ccb (`--file src/screen/multi.rs --re 'multi.rs:(2[3-5][0-9]|49[0-9]|5[1-8][0-9]):' --jobs 2 --build-timeout 1500`, test filter `screen::multi`). It was cut short by machine load (about 150 s per mutant): only the ten line-235 mutants above finished, all MISSED. The `clip`, `longest_run`, `separate` and `score` rows were not re-measured; the original handoff text was not available. Current function lines: `longest_run` 247, `clip` 512, `separate` 542.

The `clip`, `longest_run`, `Line::*` and `separate` tests are cheap: no image,
run in milliseconds and do not slow the mutation loop. The `score` (inline expression), prefix-sum
(inline in `lines`) and line-fit sketches cannot be written against the current inline code,
so the refactor into pure functions comes first. Ranks above are by function;
until the list is recovered individual mutants are not ranked.
The 8 timeouts and 12 unviable mutants were not examined individually; the
measuring item counts them as detected/ignored by the frame's rules.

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

Owner: no open plan: new plan needed (the earlier report named #528 as owner;
the plan statement says no open plan owns it, which is followed here). Mutants:
108 for the whole file (section 4). **Restriction: run with `--exclude-re
'set_hostname|write_local_dns'`** (they rewrite the real hostname and `/etc`),
which removes 19 mutants and leaves **89 tested**: caught 59, **missed 29**,
unviable 1, timeout 0 (score 59/88 = 67 %). Test oracle: the full `cargo test`
with `--skip screen::`. The non-parsing code (the nmcli dispatch, `hotspot_up`,
`internet_reachable`) is **not** excluded from the 89; its survivors are marked
"device". Since b1dd22d `441a6e9` and `c24e56c` added pure nmcli parse/decision
functions with host tests, so the A and B rows below are likely killed now.
The two excluded functions are untested for the accept side: `set_hostname`
only has rejection tests (no valid name, no 63/64 boundary), and
`write_local_dns` text generation has none; both stay unmeasured until made
pure and re-run without `--exclude-re`.
Sketches assume the pure helpers `parse_wifi_status`, `parse_scan`,
`parse_saved`, `any_online_from`, `usb_exists`, `connect_args` extracted from
the `async fn`s (the earlier report's preferred refactor).

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/netmgr.rs:207 | `connect`: delete `!` in `if !psk.is_empty()` | Decides whether the nmcli argument list carries the WPA-PSK key; open vs secured join built wrongly | no open plan | `connect_args("wlan0","S","")` has no `wifi-sec.key-mgmt`; with `"pw"` contains `["wifi-sec.key-mgmt","wpa-psk","wifi-sec.psk","pw"]` |
| High | src/netmgr.rs:276 | `hotspot_up`: delete `!` in `if !psk.is_empty()` (`pin_psk_only`) | The hotspot is pinned PSK-only only when it has a password; inverted, an open hotspot gets pinned or a protected one does not | no open plan | Recording `nmcli`/`busctl` shim (child process, `nm()` is a `OnceLock`): empty psk -> no `pin_psk_only` call, non-empty -> exactly one |
| High | src/netmgr.rs:81, 91 | `wifi_status` -> `Ok(Default::default())`; `>=` -> `<` on `f.len() >= 4` | Wi-Fi state and connection name shown on the setup page; short lines parsed, full ones ignored | no open plan | `parse_wifi_status("lo:loopback:unmanaged:\nwlan0:wifi:connected:Home\\:Net\nshort:wifi:connected\n","wlan0")` -> state `connected`, connection `Home:Net`; a 3-field line -> state `missing` |
| High | src/netmgr.rs:166, 173 (x2) | `saved_networks` -> `Ok(vec![])`; `&&` -> `\|\|`; `==` -> `!=` on `"802-11-wireless"` | The list of saved networks (and what Forget acts on) lists wired or hotspot profiles or nothing | no open plan | `parse_saved("Home:802-11-wireless\ntailvision-hotspot:802-11-wireless\neth:802-3-ethernet\nBad\n") == ["Home"]` |
| Medium | src/netmgr.rs:127, 146 (x2), 154 | `scan` -> `Ok(vec![])`; `\|\|` -> `&&` (hidden SSID / short line filter); `<` -> `<=`; `a.ssid == ap.ssid` -> `!=` | Hidden SSIDs and short lines leak into the scan list; duplicate BSSIDs do not collapse to the strongest | no open plan | `parse_scan("Home:40:WPA2\nHome:80:WPA2 WPA3\n:55:WPA2\nshort:1\nCafe:20:\nHome:80:WPA3\n")` gives SSIDs `["Home","Cafe"]`, `Home` with signal 80 and security `WPA2 WPA3` (equal signal keeps the first) |
| Medium | src/netmgr.rs:110, 117 (x2), 118 | `any_online` -> `Ok(false)`; `!=` -> `==`; `&&` -> `\|\|` (loopback and tun clauses) | "Online" decides whether to bring the hotspot up; a connected loopback or tun device must not count | no open plan | `any_online_from`: wlan0 connected -> true; `lo:loopback:connected` -> false; `tun0:tun:connected` -> false; hotspot and usb connection names -> false; disconnected -> false |
| Medium | src/netmgr.rs:462, 468 (x2) | `ensure_usb_ethernet` -> `()`; delete `!`; `l == USB_CONNECTION` -> `!=` | Idempotence: the usb connection must be added only when absent | no open plan | `usb_exists("a\ntailvision-usb\n")` true -> no `con add`; `"a\nb\n"` false -> one add. Or an `nmcli` shim recording argv in a child process |
| Medium | src/netmgr.rs:16, 127, 166, 179, 395, 414, 424, 462 (dispatch `nm()` / `!nm()`: 8 mutants) | `nm -> true`; delete `!` in `scan`, `saved_networks`, `forget`, `activate`, `hotspot_down`, `set_country`, `ensure_usb_ethernet` | Picks nmcli vs the wpa backend; wrong on a host without NetworkManager (device class) | no open plan | Child-process test with a `nmcli` shim on `PATH` (nm true: `scan` reads the shim output) versus an empty `PATH` (wpa path, shim not spawned) |
| Medium | src/netmgr.rs:293 | `pin_psk_only` -> `()` | Drives `busctl` against wpa_supplicant over D-Bus; device only | no open plan | `busctl` shim recording calls in a child process, or check on a Pi |
| Low | src/netmgr.rs:405 | `internet_reachable` -> `false` | Real TCP connect to `login.tailscale.com:443`; not exercised on purpose | no open plan | Make the address a parameter (`internet_reachable_at`); true against a loopback `TcpListener`, false against a closed port |
| Low | src/netmgr.rs:506 | `hostname` -> `Ok(String::new())` | Trivial | no open plan | `assert!(!hostname().await.unwrap().is_empty())` |

Summary: 29 survivors = 18 real gaps,
11 device-only; no equivalent mutant (`scan`'s `<` -> `<=` is the closest and
kept as a low-impact gap). Unviable: `127 scan -> Ok(vec![Default::default()])`.

### netmgr/wpa (`src/netmgr/wpa.rs` parsing)

Owner: no open plan: new plan needed (the earlier report named #536; the plan
statement says none is open, followed here). Mutants: 239 (section 4), **no
`--re` or `--exclude-re`: the whole file was mutated**, so the count includes
the device-facing code (hotspot, wpa_cli, `/sys`, `/proc`, `/run/tailvision`),
not only the parsing. Run: `cargo mutants --file src/netmgr/wpa.rs -j3 --
--bin tailvision netmgr::` (38 min; stub `wpa_cli`, `hostapd`, `dnsmasq`, `ip`,
`iw`, `killall` etc. first on `PATH` so no mutant could drive a real daemon).
Result: caught 118, **missed 106**, unviable 12, timeout 2 (`296:27`, `312:15`:
the loop index never advances, a hang that is itself the detection), FAILED 1
(`66:5` `pid_of` -> `Some(0)`: `stop_pidfile` then `kill(0, SIGTERM)` signals
the whole process group and kills the harness; counted as detected, but it
shows the hazard: keep `pid_of`'s `pid > 0` guard pinned). Score 121 of 227
viable detected, 53 %. Of the 106: **39 real gaps** in 14 groups (G1 to G14),
**2 equivalent**, **65 device-only** (they need a seam).
Since b1dd22d, 14 commits touched this file, among them `9de19df` (a `Sys`
command/file/process/clock seam with a fake for host tests), `474045c` to
`fdb5152` (board faults 1 to 9), `7be5a15` (`decode_conf_ssid` hex only for
ASCII hex) and `3f7f180` (validate `hostapd_conf`). The line numbers are those
of b1dd22d and the file has grown by 1500 lines; at the tip the tool lists
332 mutants (not run). The device-only rows are probably testable now through
the `Sys` seam, and many gap rows may be closed.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| High | src/netmgr/wpa.rs:188:25, 188:31, 192:58 (G6) | `network_block`: `==` -> `!=`, `&&` -> `\|\|` (x2) | The PSK written to `wpa_supplicant.conf`: 64-hex keys, 8 to 63 character passphrases, quote and non-ASCII rejection; wrong values store a bad credential or reject a good one | no open plan | `network_block`: a 64-hex key gives `psk=<key>` unquoted; a 64-char key containing `g` is an error ("8 to 63"); a passphrase with `"` or `é` is an error; a plain one is `psk="..."` |
| High | src/netmgr/wpa.rs:176:43, 176:55 (G5) | `conf_string`: `&&` -> `\|\|` (x2) | An SSID with a quote, backslash or control character must be hex-encoded or the conf line breaks (injection into the config) | no open plan | `conf_string("my\"net") == "6d79226e6574"`; `"a\\b"` and `"tab\there"` are hex; `"plain net" == "\"plain net\""` |
| High | src/netmgr/wpa.rs:162:35 (G4) | `decode_conf_ssid`: `\|\|` -> `&&` | Odd-length or empty hex SSID would slice out of range | no open plan | `decode_conf_ssid("abc") == None`, `("") == None`, `("68656c6c6f") == Some("hello")` |
| High | src/netmgr/wpa.rs:490:22, 490:27, 490:47 (G10) | `network_id`: `>=` -> `<`, `&&` -> `\|\|`, `==` -> `!=` | Picks the wpa network id of an SSID: forget or connect would act on the wrong saved network | no open plan | Extract `network_id_from(list, ssid)`; header + `0\tHome\tany\t[CURRENT]` + `1\tCafe\tany` gives `"1"` for Cafe; unknown SSID and header-only are errors; a one-field row is skipped; an escaped `\x20` SSID matches its decoded form |
| Medium | src/netmgr/wpa.rs:529:5 (G11) | `connect` -> `Ok(())` | A bad password must fail in `network_block` before any I/O, hermetic | no open plan | `connect("wlan0","Home","short")` is `Err` mentioning "8 to 63"; so is `"bad\"pass1"` |
| Medium | src/netmgr/wpa.rs:94:5 (x3), 98:28 (G3) | `ipv4` -> `Some("xyzzy")`, `Some("")`, `None`; `!=` -> `==` | The address shown on the setup page; `ip -o addr` parsing is trapped in an async fn | no open plan | Extract `parse_ipv4(out)`; `"2: wlan0    inet 192.168.1.7/24 brd ..."` -> `Some("192.168.1.7")`; empty -> `None`; `inet6 fe80::1/64` only -> `None` |
| Medium | src/netmgr/wpa.rs:428:31, 428:47 (x2) (G9) | `parse_scan_results`: guard -> `false`; `<` -> `==`, `<=` | Duplicate SSIDs must collapse to the strongest signal, equal signal keeps the first | no open plan | Two lines for one SSID at -80 and -50 give one AP with the stronger signal, in either order; two equal-signal lines keep the first's `security` |
| Medium | src/netmgr/wpa.rs:288:31 (x2), 288:35, 290:25, 300:23 (x2) (G7) | `decode_cli`: `+` -> `*`, `-`; `<` -> `<=`; guard -> `true`; `+=` -> `-=`, `*=` | Trailing backslash or truncated `\x` escape in a `wpa_cli` SSID: panic or hang (the two sibling mutants of this kind at `296:27`, `312:15` hang and are caught) | no open plan | `decode_cli("ab\\") == "ab\\"`; `("a\\x4") == "a\\x4"`; `("\\xZZ!") == "\\xZZ!"`; `("\\x41") == "A"` |
| Medium | src/netmgr/wpa.rs:334:5, 334:8, 336:13 (G8) | `wifi_status` -> `Ok(Default::default())`; delete `!`; delete field `state` | Missing-interface state (`/sys/class/net/nonexist0` does not exist; hermetic) | no open plan | `wifi_status("nonexist0")` is `Ok` with `state == "missing"`, `connection == None`, `ip == None` |
| Medium | src/netmgr/wpa.rs:779:8, 780:16, 787:35 (G14) | `set_hostname`: delete `!`; `!=` -> `==`; `==` -> `!=` | The `/etc/hosts` rewrite: wrong lines get the new name, or `board2` is rewritten when `board` is renamed | no open plan | Extract `rewrite_hosts(hosts, old, new)`; `127.0.1.1\tboard` with old `board`, new `tv-1` gives `127.0.1.1\ttv-1`; empty old or old == new returns the input; `board2` is untouched |
| Medium | src/netmgr/wpa.rs:77:41, 77:60 (x2) (G2) | `stop_pidfile`: `&&` -> `\|\|`; `<` -> `>`, `==` | `>` and `==` skip the 2 s SIGTERM grace and SIGKILL at once (`>` hung a whole run once); `&&` -> `\|\|` spins 2 s on a dead pid | no open plan | Spawn `sh -c 'trap "exit 0" TERM; while :; do sleep 0.1; done'`, write its pid, call `stop_pidfile`; the file is gone and the child exited with status 0, not by signal; a stale file returns in well under 2 s; a child ignoring TERM makes it take about 2 s and die by SIGKILL |
| Medium | src/netmgr/wpa.rs:34:5 (x2), 39:8 (G1) | `run` -> `Ok("xyzzy")`, `Ok("")`; delete `!` | The command runner swallows failures or returns fake output | no open plan | `run("echo",&["hi"]) == Ok("hi\n")`; `run("true",&[]) == Ok("")`; `run("false",&[])` is `Err` naming `false`; `run("no-such-binary-xyz",&[])` is `Err` |
| Medium | src/netmgr/wpa.rs:717:16, 717:33, 717:36 (G13) | `ensure_usb_ethernet`: delete `!` (x2), `&&` -> `\|\|` | The `ifname` filter (empty or containing `(`) picks the usb gadget interface | no open plan | Extract `usable_ifname(raw)`; `"usb1\n"` -> `Some("usb1")`, `""`/`"\n"`/`"(unnamed net_device) (uninitialized)"` -> `None` |
| Medium | src/netmgr/wpa.rs:690:5 (G12) | `write_local_dns` -> `()` | Sets the `LOCAL_NAME` static used by the hotspot dnsmasq conf | no open plan | `write_local_dns("tv-test")` then `LOCAL_NAME` is `Some("tv-test")` and `hotspot_dnsmasq_conf` contains it (lock the static) |
| Medium | 65 device-only mutants: `50:5` (x2), `89:5` (x2), `221:5` (x3), `225:5`, `234:5` (x2), `236:33`, `241:5`, `242:8`, `252:15`, `253:34` (x3), `276:5`, `349:13`, `357:28`, `360:20`, `382:5` (x2), `383:33`, `387:5` (x2), `388:8`, `388:27`, `438:5`, `446:29` (x3), `451:52`, `453:12`, `453:28`, `453:31`, `461:5` (x3), `465:5`, `476:5`, `477:32`, `485:5` (x2), `497:5`, `507:21`, `507:36`, `507:64`, `510:30` (x3), `531:32`, `541:5`, `587:5`, `596:5`, `614:8`, `614:30`, `614:33`, `635:5`, `676:5`, `681:26`, `712:5`, `775:5`, `805:5`, `805:42` | `wpa_cli` wrappers, `supplicant_running`, `start_client`/`stop_client`, `read_conf`/`write_conf`, `carrier`, `any_online`, `scan`, `saved_networks`, `forget`, `bring_up`, `activate`, `hotspot_up`/`down`, `ensure_link_local`, `set_hostname`, `set_country` | State machine of the wifi and hotspot backend: connect, retry thresholds and config round trip, which no host test can reach without a seam | no open plan | Needs an injectable command runner (canned `wpa_cli status` / `ip -o addr` text, argv recorded) and a base directory for `CONF`, `RUN_DIR`, pid files, `/sys`, `/proc`. At the tip the `Sys` seam (`9de19df`) may provide it; otherwise a board check |
| Low | src/netmgr/wpa.rs:77:60 (`<=`), 665:47 (`\|` -> `^`) | `stop_pidfile` `<` -> `<=`; `eui64_link_local` `\|` -> `^` | Equivalent: the exact 2 s nanosecond boundary; `hi << 8` and `lo as u16` occupy disjoint bits | no open plan | None |

Counts of the 106: 39 real gaps (G1 to G14, 26 hermetic with no refactor: G1,
G2, G4 to G9, G11, G12; 13 need a small pure extraction: G3, G10, G13, G14),
2 equivalent, 65 device-only.

## 6. Ranking and handoffs by owning plan

### 6.1 Overall ranking, all modules

High first; within a rank, credential and coordinate paths first, then cheapest
test. Owner in brackets. Screen rows cover only the measured shards.

1. [High] `wpa.rs` PSK/SSID handling (`network_block`, `conf_string`, `decode_conf_ssid`, `network_id`): a wrong value is written to wpa_supplicant [no open plan].
2. [High] `netmgr.rs:207, 276` psk arguments of `connect`/`hotspot_up`, `wifi_status`, `saved_networks` parsers [no open plan].
3. [High] `touch.rs:72, 84` `||` -> `&&` in `frame_to_screen`: touches outside the screen are accepted [no open plan].
4. [High] `tailscale.rs:91, 106, 117, 130, 214` peer, whois, `up_with_key` exit status and login URL [#501].
5. [High] `lens.rs:217-229` downscale path of `measure_once` (12 mutants, untested for every real capture) [no open plan].
6. [High] `lens.rs:252, 295, 302, 306` side window, pincushion grid bound, sub-grid refinement [no open plan].
7. [High] `screen.rs:97-106, 79, 81` `Quad::ordered`, `is_convex`; `multi.rs:494` `score` (inline expression in `outlines_of`, not a closure) and line fit [#495/#472/#503].
8. [High] `pipeline.rs:214` `frame_lens` -> `None` drops the lens profile [#493].
9. [Medium] `mjpeg.rs:97, 72` standalone-marker step and half-matching SOI [no open plan].
10. [Medium] `lens.rs` reach, MIN_SIDES, rms units, blank guard, band/threshold, `trim_outliers` [no open plan].
11. [Medium] `wpa.rs` remaining hermetic gaps, `netmgr.rs` scan/online parsers [no open plan]; `multi.rs:232-238` inline prefix sums in `lines` (ten measured survivors at line 235, aad3ccb), `separate`, `clip`, `longest_run` and `screen.rs` clip/`median`/`dist` [#495/#472/#503]; `pipeline.rs` `fit_to_frame` bounds (137-142, 16 survivors) and manual-corner edge operands (175) [#493]; `tailscale.rs` 255, 247, 97, 141-170 [#501].
12. [Low] logging, `Display` text, timing and tie-equivalent mutants everywhere; no test.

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
1045 not measured); screen/multi.rs 338/531 = 64 % (the b1dd22d full run; the aad3ccb spot-check re-measured only the ten line-235 mutants, all missed).

1. [High] screen.rs:97, 102, 103, 106 `Quad::ordered` -> `ordered_handles_tilted_and_offset_quads` (diamond in all 24 permutations, offset quad; `v[0]` has min x+y, positive signed area).
2. [High] screen.rs:79, 81 `is_convex` -> `is_convex_rejects_concave_and_skips_collinear`.
3. [High] multi.rs:494 `score` (inline expression `mean * (0.5 + 0.5 * weakest) * (0.5 + 0.5 * aspect)` in `outlines_of`, not a closure; not re-measured at aad3ccb) -> make it a pure function first, then a table test of which candidate wins.
4. [High] multi.rs line fit and `Line::*` -> pure `fit_line`, hand-computed `Line` tests.
5. [Medium] multi.rs:232-238 inline prefix sums in `lines` (ten survivors at line 235 measured at aad3ccb; extract pure `bridge_gaps` and `prefix` from `lines` first, as the 6.0 sketch says), `separate`, `clip`, `longest_run` -> cheap table tests with hand-built values, no images.
6. [Medium] screen.rs:308/309 clip, 302 `pts.len() < 64`, 232/221 `quads_from_points`, 245 holes, 349 oblique lines, 62 `dist`, 177 to 185 `median`, 268 cap, 209 `invert`: the sketches in section 5.
7. Unmeasured: finish the rest of `screen.rs` (line 350 on, including `score`, `border_contrast`, `is_frame_quad`, `refine_with_edges`) before ranking.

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

### No open plan: new plan needed  (files: src/lens.rs, src/mjpeg.rs, src/touch.rs, src/netmgr.rs, src/netmgr/wpa.rs; config.rs has no gap)

Score: lens.rs 339 caught of 413 mutants in lens and mjpeg together, 59 lens and 3 mjpeg missed; config.rs 7/7; touch.rs 55/57 viable caught (the earlier full-suite report says 55/55: reconcile); netmgr.rs 59/88; wpa.rs 121/227 (detected, 53 %).

1. [High] touch.rs:72, 84 `||` -> `&&` in `frame_to_screen` -> one-axis out-of-range tests.
2. [High] wpa.rs G6, G5, G4, G10 (`network_block`, `conf_string`, `decode_conf_ssid`, `network_id`): PSK and SSID handling.
3. [High] netmgr.rs:207, 276 (`connect` and `hotspot_up` psk arguments), 81/91 `wifi_status`, 166/173 `saved_networks` -> pure parsers and `connect_args`.
4. [Medium] wpa.rs G1, G2, G3, G7, G8, G9, G11 to G14: 26 hermetic with no refactor, 13 after a small extraction.
5. [Medium] netmgr.rs scan, `any_online`, `ensure_usb_ethernet` parsers; accept-side tests for the excluded `set_hostname` and `write_local_dns`.
6. [Medium] 65 wpa and 11 netmgr device-only mutants: need an injectable command runner and base paths (the `Sys` seam of `9de19df` may already give them), else board checks.
7. [High] lens.rs:217-229 downscale (`measure_on_a_frame_wider_than_1024`), 295 (`measure_recovers_a_pincushion_lens`), 302/306 (`measured_lambda_is_refined_below_the_grid_step`), 252 (`edge_points_cover_the_middle_84_percent_of_each_side`): new tests in `lens.rs`'s own `mod tests` with a synthetic-scene helper; see the lens section.
8. [Medium] lens.rs:282/284, 273, 317-319, 198, 232/234, `trim_outliers` 355/365; mjpeg.rs:97, 72: sketches in section 5.
9. [Low] lens.rs:204, 179, 249:21, 257; equivalent ties: no test. Bound the `lens.rs` grid loop and the `mjpeg.rs` scan loop (7 mutants, 2 lens and 5 mjpeg, are detected only by timeout in a release build).
