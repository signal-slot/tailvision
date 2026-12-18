# Mutation testing: src/screen.rs and src/screen/multi.rs

Owner: no open plan (**unowned**). Measurement only; no code was changed.

## Result in one line

**Partial run.** Only 218 of the 1814 mutants were tested (all in `src/screen.rs`, lines 62-349, i.e. the geometry,
thresholding and candidate-generation helpers). 31 survived (MISSED) and 3 timed out. The other 1596 mutants,
including **all 551 mutants of `src/screen/multi.rs`**, were **not run**. Nothing below says anything about them.
Reason: the machine was shared (load average 20-30 on 8 cores) and each mutant cost 1-3 minutes of wall time, so
the full 1814 would have needed many hours (see "Why partial").

## Environment, tool, commands

- cargo-mutants 27.1.0, installed with `cargo install --locked cargo-mutants --root "$TMPDIR/tools"` (no copy in `$CONNECTED_DEPS_DIR/cargo-tools`).
- rustc/cargo 1.100.1, x86_64 Linux, 8 cores.
- Mutant count: `cargo mutants --file src/screen.rs --file src/screen/multi.rs --list` gives **1814** (1263 in screen.rs, 551 in multi.rs). `rig_tests.rs` and `timing_tests.rs` are not targets (not named with `--file`; `#[cfg(test)]` modules are skipped by cargo-mutants).
- Test scoping: `-- --bin tailvision screen`, i.e. `cargo test --bin tailvision screen` (the 15 tests whose path contains `screen`: `screen::tests::*`, `screen::rig_tests::*`, `screen::timing_tests::*`, plus `pipeline::tests::*screen*` and `touch::tests::screenshot_*`). The integration tests in `tests/` and all other unit tests do not reach screen code and were not run. Caveat: a mutant that only a non-`screen`-named unit test catches (e.g. something in `pipeline::tests` that drives detection) would show as MISSED here; I found none among the survivors.
- Profile overrides, via environment only (Cargo.toml untouched), because the debug-profile `screen::tests` take 108 s per run (full `cargo test --bin tailvision` 125 s):
  `CARGO_PROFILE_TEST_OPT_LEVEL=1 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_{TEST,DEV}_CODEGEN_UNITS=16 CARGO_PROFILE_{TEST,DEV}_DEBUG=0 CARGO_INCREMENTAL=1`. At opt-level 1 the scoped tests take about 4-10 s. (opt-level 2 was tried first and abandoned: 60 s builds per mutant.)
- Run command (shard loop, only shard 0 got to run before I stopped it):
  `cargo mutants --file src/screen.rs --file src/screen/multi.rs --shard 0/4 --jobs 8 --timeout 90 --output "$TMPDIR/mutants-s0" -- --bin tailvision screen`
- Baseline: unmutated build 126 s + test 4 s.
- Wall time: 87 min from start to stop (including a first abandoned attempt of about 20 min; the shard-0 run itself was about 65 min).

## Counts

| Shard | Mutants | Run | Caught | Unviable | MISSED | TIMEOUT | Not run |
|---|---|---|---|---|---|---|---|
| 0/4 | 454 | 218 | 167 | 17 | 31 | 3 | 236 (stopped; the run reached screen.rs line 349) |
| 1/4 | ~454 | 0 | | | | | all (not run) |
| 2/4 | ~453 | 0 | | | | | all (not run) |
| 3/4 | ~453 | 0 | | | | | all (not run) |

So multi.rs (551 mutants) and screen.rs from line 350 on (refine/rectify/detect_screens code) are **uncovered by this measurement**. To finish: rerun the same command with `--shard 0/4`
through `3/4` (each shard is about 454 mutants, about 1.5-3 h on a loaded 8-core
machine, so run them on separate machines or at a quiet time). Shard 0 can be resumed cheaply only by re-running it whole;
the 218 done are those listed in `$TMPDIR/mutants-s0/mutants.out/{caught,missed,timeout,unviable}.txt` (not preserved).

### Why partial
Per-mutant cost was an incremental rebuild plus 4-10 s of tests, but wall time per mutant was 1-3 min with eight
parallel builds on a machine at load 20-30. Throughput averaged about 3.4 mutants/min, which projects to about 9 h for 1814.

## Surviving mutants (MISSED and TIMEOUT), shard 0, screen.rs lines 62-349

"Real" = a behaviour a test should pin and does not. "Equiv" = no observable difference (or only an optimisation).
Test module for all sketches: `src/screen.rs` `mod tests` (pure helpers, no image fixtures needed) unless stated.
Existing relevant tests: `ordering_and_area` (one shuffled axis-aligned square, one bow-tie), the fixture/synthetic detection tests.

| # | Location | Mutant | Status | Class | Reason |
|---|---|---|---|---|---|
| 1 | 62:11 | `-`→`/` in `dist` | TIMEOUT | Real (likely detected only by slowness) | `dist` has no unit test; the mutation distorts the 4 px shortest-side filter and made a test run past 90 s. A timeout is not a deliberate assertion. See G1 |
| 2 | 62:33 | `-`→`/` in `dist` | TIMEOUT | Real | same as 1 |
| 3 | 70:11 | `+=`→`-=` in `polygon_area` | MISSED | **Equiv** | `s` is only ever negated, and the result is `(s/2).abs()` |
| 4 | 79:64 | `%`→`/` in `is_convex` | MISSED | Real | third point index `(i+2)/n` is wrong, but the only convexity tests use the bow-tie and a square. See G2 |
| 5 | 81:24 | `<`→`==` in `is_convex` | MISSED | Real | collinear (near-zero cross) vertices are no longer skipped; no test has a collinear vertex. See G2 |
| 6 | 81:24 | `<`→`<=` in `is_convex` | MISSED | **Equiv** | differs only when `|cross| == 1e-3` exactly |
| 7 | 97:55 | `/`→`*` (centroid, `Quad::ordered`) | TIMEOUT | Real | centroid goes far off, clockwise order lost; only a single, already easy permutation is tested. See G3 |
| 8 | 102:28 | `-`→`/` in `ordered` sort key | MISSED | Real | See G3 |
| 9 | 103:50 | `-`→`/` in `ordered` sort key | MISSED | Real | See G3 |
| 10 | 106:38 | `+`→`-` in `ordered` start selection | MISSED | Real | "nearest top-left" (min x+y) picks the wrong start only for tilted/diamond inputs. See G3 |
| 11 | 106:67 | `+`→`*` in `ordered` start selection | MISSED | Real | same. G3 |
| 12 | 177:5 | `median`→`0` | MISSED | Real | no direct test; used at `detect` (line 692 `med`, and 1146 `median(&gray) >= 15`). See G4 |
| 13 | 177:5 | `median`→`1` | MISSED | Real | G4 |
| 14 | 181:29 | `*`→`+` in `median` `half` | MISSED | Real | G4 |
| 15 | 181:29 | `*`→`/` in `median` `half` | MISSED | Real | G4 |
| 16 | 185:16 | `>=`→`<` in `median` | MISSED | Real | G4 |
| 17 | 209:5 | `invert`→`Default::default()` | MISSED | Real | `invert` has no test; the two callers (lines 700-701, dark and bezel-hole masks) evidently do not change any asserted outcome. See G5 |
| 18 | 221:25 | `<`→`==` in `quads_from_points` | MISSED | **Equiv** | `len<4` guard is an early-out; with fewer than 4 points `approximate_polygon_dp` cannot return 4 points |
| 19 | 221:25 | `<`→`<=` in `quads_from_points` | MISSED | Real (small) | a contour of exactly 4 points is now skipped. G6 |
| 20 | 232:36 | `&&`→`||` in `quads_from_points` | MISSED | Real | the "shortest side >= 4 AND convex" filter becomes OR; no test feeds a sub-4-px or non-convex 4-gon. G6 |
| 21 | 245:47 | `||`→`&&` in `candidates_from_mask` | MISSED | Real | hole (non-Outer) contours or <4-point contours would be processed; no mask with a hole is tested. G7 |
| 22 | 245:65 | `<`→`==` | MISSED | **Equiv** | contours of <4 points yield no quad anyway |
| 23 | 245:65 | `<`→`<=` | MISSED | **Equiv** | a 4-point outer contour is at most a few pixels, below any `min_area` the callers pass |
| 24 | 249:31 | `<`→`<=` (area vs `min_area`) | MISSED | **Equiv** | float equality boundary |
| 25 | 268:27 | `+`→`*` in `bright_content_mask` cap (`p80+10`) | MISSED | Real | the cap on the percentile threshold for sparse bright content is untested. G8 |
| 26 | 284:39 | `*`→`/` in `min_cc` | MISSED | **Equiv** | `(w*h)/100000` → `w/h/100000` = 0 at DETECT_SIZE (max 480), so `50` wins either way |
| 27 | 284:39 | `*`→`+` in `min_cc` | MISSED | **Equiv** (today) | `(w+h)/100000` is 0 at DETECT_SIZE 480, so the `50` floor wins either way; the 50 px floor itself is unpinned (G8) |
| 28 | 302:18 | `<`→`==` (`pts.len() < 64`) | MISSED | Real | fewer than 64 content pixels should give `None`; no test. G9 |
| 29 | 302:18 | `<`→`<=` | MISSED | Real (boundary) | 64 exact pixels. G9 |
| 30 | 308:39 | `-`→`+` in clip x (`w - 1.0`) | MISSED | Real | corners are no longer clamped inside the image. G9 |
| 31 | 308:39 | `-`→`/` in clip x | MISSED | Real (boundary) | clamp to `w` instead of `w-1`, off by one pixel. G9 |
| 32 | 309:39 | `-`→`/` in clip y | MISSED | Real (boundary) | same for y. G9 |
| 33 | 309:39 | `-`→`+` in clip y | MISSED | Real | G9 |
| 34 | 349:27 | `<=`→`>` (`deg <= 15`) in `line_rect_candidates` | MISSED | Real | every non-horizontal line would count as vertical, so oblique lines enter the rectangle search; no test with a diagonal in the edge map. G10 |

Totals of the 34 rows: **Equiv 8** (rows 3, 6, 18, 22, 23, 24, 26, 27), **Real 26** (including the 3 TIMEOUT rows 1, 2, 7).

## Failing-test sketches (for real gaps)

All are plain unit tests in `src/screen.rs` `mod tests`; none needs a fixture image.

- **G1 `dist_pythagoras`** (rows 1,2): `assert_eq!(dist((0.0,0.0),(3.0,4.0)), 5.0); assert_eq!(dist((1.0,1.0),(1.0,1.0)), 0.0); assert_eq!(dist((5.0,2.0),(2.0,6.0)), 5.0);`. Fails on `-`→`/` (gives wrong, or NaN/inf). Same test pins the `shortest >= 4.0` filter indirectly via G6.
- **G2 `is_convex_rejects_concave_and_skips_collinear`** (rows 4,5): (a) concave "dart" `[(0,0),(10,0),(4,4),(0,10)]` → `false` (kills `%`→`/`, since with the wrong third index the cross signs of a dart go uniform); (b) a quad with a midpoint on an edge, 4 points `[(0,0),(5,0),(10,0),(10,10)]`: the `0,5,10` vertex has cross 0, must be skipped → `true` (kills `<`→`==`, where `signum(0.0)=1` can disagree with the real turn direction); also test clockwise and counter-clockwise orientation both true.
- **G3 `ordered_handles_tilted_and_offset_quads`** (rows 7-11): input a diamond `[(50,0),(100,50),(50,100),(0,50)]` shuffled in all 24 permutations (loop) plus a quad away from the origin `[(210,310),(300,305),(310,400),(205,405)]` plus a rotated trapezoid; assert result order is TL,TR,BR,BL, i.e. `v[0]` has min x+y, and the signed shoelace area is positive (clockwise in image coords). Fails on wrong centroid, wrong atan2 operands, and wrong start key.
- **G4 `median_of_known_histograms`** (rows 12-16): `GrayImage::from_pixel(4,4,Luma([200]))` → 200; 4x1 image `[10,10,200,200]` → 10 (half=2, `acc>=half` at first bin: kills `>=`→`<`, which returns 0); 3x1 `[1,2,3]` → 2 (odd: `div_ceil`); 2x2 all 0 → 0; image `[0,255,255]` → 255. Kills `0`/`1` constants, `*`→`+` (w+h instead of w*h) and `*`→`/`.
- **G5 `invert_flips_every_pixel`** (row 17): `invert(&from_raw(2,1,[0,200]))` → `[255,55]`, and that `invert(&invert(x)) == x`. In addition a detection-level test (module `rig_tests`): a dark-panel/dark-bezel synthetic frame whose result depends on the `bezel_hole`/`dark` masks, to show the callers matter; if no such frame exists, the callers may be dead weight (planner question).
- **G6 `quads_from_points_filters`** (rows 19,20): (a) exactly four points `[(0,0),(10,0),(10,10),(0,10)]` → one quad (kills `len<=4` skip); (b) a 3x3-px square contour (shortest side 3 < 4) → empty (kills `&&`→`||`); (c) a concave 4-gon that `approximate_polygon_dp` returns as 4 points → empty.
- **G7 `candidates_from_mask_ignores_holes`** (row 21): 60x60 mask with a 40x40 white square that has a 20x20 black hole (find_contours returns Outer + Hole); with `min_area` small, assert exactly the quad(s) of the outer contour, none from the hole (kills `||`→`&&`, which would also emit the hole's quad).
- **G8 `bright_content_mask_cap_and_size_filter`** (row 25; also pins the 50 px floor of rows 26-27): (a) a mostly-dark 120x120 frame (value 10) with one dim UI block (value 100, 30x30) and a few very bright pixels so p92 is huge: assert the dim block survives in the mask (needs `t = min(t, max(p80+10, 2*p50))`; kills `+`→`*`); (b) a 6x6 bright blob (36 px < 50) is removed while a 20x20 blob stays (pins `min_cc` ≥ 50).
- **G9 `ui_bright_quad_guards_and_clips`** (rows 28-33): (a) a mask with 63 set pixels → `None`; with 64 in a 8x8 block → `Some` (kills both `<` mutants); (b) a content block touching the right and bottom edges of a 100x80 mask, rotated so that `min_area_rect` corners fall outside; assert every corner `x <= 99.0` and `y <= 79.0` and `>= 0.0` (kills `-`→`+`, and the `/` mutants because the max would be 100/80).
- **G10 `line_rect_candidates_ignores_oblique_lines`** (row 34): edge image 200x200 with a clean axis-aligned rectangle's four border lines plus one 45-degree line of full length; assert every returned quad has all edges within 15 deg of horizontal/vertical (i.e. the oblique line is not used as a vertical). With `deg <= 15`→`>`, the oblique line becomes a vertical candidate and produces an extra, tilted quad.

## Not covered

- All 551 mutants of `src/screen/multi.rs` (multi-screen merging/tracking). Not run.
- `src/screen.rs` mutants from line 350 on, and the 236 undone mutants in shard 0, plus shards 1/4, 2/4, 3/4 (1360 mutants). Not run. These include the Hough/line-rect candidate selection after 349, `refine`, `rectify`, `detect_screens`, the lens-measure code and `describe`.
- The two test files `rig_tests.rs` and `timing_tests.rs` were excluded as requested (the latter is mostly `#[ignore]`d).
- Tests outside the `screen` filter (tests/*.rs, other modules) never ran against these mutants.

## Notes for the planner

- Verdict on the 218 mutants run: 167 caught, 17 unviable; 34 survive/timeout, of which 8 are equivalent and 26 real. The existing synthetic/fixture detection tests do not pin the pure geometry helpers (`dist`, `is_convex`, `Quad::ordered`, `median`, `invert`) at all: direct unit tests for them are cheap (no images) and would close most of the gap.
- The debug-profile `screen::tests` take about 108 s; at opt-level 1 about 5 s. Anyone repeating this should set the profile overrides above instead of editing Cargo.toml; a `[profile.test] opt-level` setting would also speed up the project's normal `cargo test` (a later plan's decision; not done here).
