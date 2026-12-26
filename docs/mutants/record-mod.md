# Mutation testing: src/record/mod.rs

First measurement of `src/record/mod.rs` (494 mutants). Host only; **nothing ran on a board**
(no Pi, no LicheeRV, no real camera, cvi-still or rpicam-vid; the recorders are shell-script
stand-ins and an in-process `Scripted` recorder). No production code changed: no test exposed a
fault, and no seam was needed.

## Command

cargo-mutants 27.1.0 (`$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants`), `CARGO_PROFILE_DEV_DEBUG=0`,
no shared `CARGO_TARGET_DIR` (see the caveat), from the repository root (before: a clean
worktree of the tip, 839907c):

```
cargo-mutants mutants --file src/record/mod.rs -j 2 -C --bin=tailvision --timeout 40 \
    -o "$TMPDIR/mut" -- --bin tailvision record::
```

After: the same command with `-F '<regex of the 163 survivors | lines >= 1525>'` on the tree with
the new tests (274 mutants).

**Caveat found on the way:** a first full run with one shared `CARGO_TARGET_DIR` for both `-j`
jobs gave wrong results (a mutant `/ -> %` in `screen_box` showed as missed although the existing
test fails when applied by hand). Jobs share test binaries when the target dir is shared. That run
was discarded; leave `CARGO_TARGET_DIR` unset and let each job build in its own scratch copy.

## Totals

| | tested | missed | caught | timeout (counts as caught) | unviable |
|---|---|---|---|---|---|
| Before (tip) | 391 of 494 | 163 | 192 | 22 | 14 |
| After, same 163 survivors | 163 | 53 | 110 | 0 | 0 |
| After, the 111 mutants at lines >= 1525 (never measured before: the run was killed at 391) | 111 | 3 | 108 | 0 | 0 |

The 103 mutants after the kill point (111 re-run counts those from line 1525 on) were not measured before; measured once, with the new tests.
Of all 494, 3 + 53 = 56 survive. The 228 mutants caught, timed out or unviable before the kill point and not re-run are
assumed still caught (tests only added). Existing tests unchanged; `record_holds_the_camera_while_recording`
keeps its deadline and the hang test its load-robust form. New child-process tests use the
existing deadline-free fixture pattern (scripts that end on their own, `turn()` lock).

## New tests (src/record/tests.rs, 21 added; 59 -> 80 record tests)

`record_choose_mode_uses_the_fast_view_up_to_its_edges_and_not_past_them`, `record_hw_root_...`,
`record_runnable_...`, `record_startup_cleanup_removes_partials_...`,
`record_ignores_an_fps_that_is_not_a_positive_finite_number`,
`record_partial_glitch_reports_the_box_...`, `record_event_box_maps_the_affected_cells_...`,
`record_ids_follow_the_calendar_across_centuries`, `record_new_directories_in_the_same_millisecond_...`,
`record_event_jpeg_panels_keep_their_rows`, `record_analysis_rows_carry_...`,
`record_analysis_keeps_a_frame_only_when_it_is_whole`, `record_scene_regions_are_the_fractions_...`,
`record_checks_the_streams_level_and_profile_against_the_claim` (in-process `Scripted` recorder),
`record_describe_judges_the_gap_between_exposures`, `record_describe_explains_the_stills_...`,
`record_exposure_plan_starts_from_the_locked_shutter_and_gain`,
`record_without_a_frame_says_how_the_recorder_ended`, `record_warns_of_a_failed_exit_...`,
`record_screen_box_follows_the_edges_a_lens_bends`, `record_screen_box_without_finite_corners_...`.
Each was checked by running the suite against the mutants (the after run); the first run of
each passed on the original code.

## Verdicts

Caught: every mutant not listed below, in `choose_mode` (edge boundaries), `hw_root`, `runnable`,
`startup_cleanup`, the fps filter, `event_box` (box scaling, fallback), `describe`, `screen_box`
(NaN/degenerate/lens edges), `recording_id`, `new_recording_dir` (`==`), the no-frame error text,
the exit-status warning, the level claim and the locked shutter/gain.

Surviving (56). "Gap" = a host test could observe it; not written within this item's time box.

| Function (lines) | Survivors | Verdict |
|---|---|---|
| `MIN_FREE_BYTES` (263), `MIN_MEM_AVAILABLE` (278) | `<<` to `>>` | device-only: needs a host with < 12 MiB MemAvailable or a free-space limit of 100 MiB; the preflight is given `min_free: 0` by tests |
| `select_for` (375) | `&&` to `\|\|` (LicheeRvNano arm) | gap: needs a fake `still` that is cvi-still-named but not runnable, on a faked board |
| `record` (484) | `\|\|` to `&&` in `crop \|\| analyse` | gap: entry point needs the board's camera; only `record_with` is tested |
| `record_with` scene region (559, 560), 11 | arithmetic of the scene-motion region | gap: unobservable through the message (ring is 0 either way for the real 5 % margin); needs a seam that returns the region (small extraction) |
| `record_with` SPS search (645, 646) | `<` to `<=`, `+=` to `*=` | gap: needs a stream whose SPS comes after `SPS_SEARCH_AUS` access units |
| `record_with` (803) | `==` to `!=` for backend `rpicam-vid` | equivalent here: the fixture is High profile, so a 100 claim equals the stream; a non-High fixture would catch it |
| `record_with` (859, 865) | `*f > 0.0` filter in the end-stage fps, `plan.analysis.is_some()` guard | gap: needs the NaN/0 fps and the no-analysis report paths of the reply |
| `Analysis::push` (1041, 1071, 1072, 1079, 1096), 9 | `>=`/`<=` boundaries of the drop count, region width/height `*`, ring `<`, measured-frame test | gap: boundary cases of `seq` wrap and a scene with confidence 0 (a flat-but-measurable scene gives confidence, see the probe in `record_scene_regions_...`) |
| `Analysis::finish` (1121), 3 | `>` mutants of "too flat" | gap: needs a scene whose measured count stays 0 |
| `event_box` (1269, 1285, 1296), 7 | `>=` boundaries and `\|\|`/`&&` of stills-size checks, bbox width | gap: zero-size/equal-edge boxes (mostly equivalent for sizes that never reach 0 on real streams) |
| `reply_events` (1329) | `==` to `!=` | gap: needs two events with sheets |
| `sheet_frames` (1351, 1354), `write_sheets` (1372, 1398), 5 | tile counts and window centre | gap: needs a multi-frame event whose sheet is inspected (frame labels) |
| `screen_box` (1470) | `(i + 1) % 4` mutants | equivalent for the no-lens case and for lenses whose edge points stay inside the corners' hull; the lens test covers edge points but the last edge (corner 3 to 0) is not bent beyond the others |
| `new_recording_dir` (1508) | guard to `true` | equivalent: `true` only skips the non-AlreadyExists error, which the existing blocker test turns into the `bail!` after 100 tries instead of an early error (same Err) |
| `event_jpeg` (1584, 1596, 1598), 3 | `\|\|` to `&&` of the size check; `-` to `+` in the difference | gap: needs mismatched-size stills and a still with a darker glitch (saturating diff) |

## Handoff for the planner

- The remaining 56 are listed above; the largest cluster (scene region, 11) wants a small
  `scene_region(box margin)` extraction in `mod.rs` to test directly.
- Measuring this file takes about 1.5 h per full pass at `-j 2`; use `-F` with the survivor list.
- Do not share `CARGO_TARGET_DIR` between `-j` jobs.

## After: scene region (2026-12-26, item record-mod-region)

Production change for testability only, no behaviour change: the scene-region
arithmetic in `record_with` is now the private pure function
`scene_region(screen_located: bool, analysing: bool) -> Option<[f32; 4]>`.

Tests: `record_scene_region_is_the_box_less_its_margin` (exact fractions
0.0454545 / 0.9090909, margin symmetry) and
`record_scene_region_needs_both_a_located_screen_and_analysis` (the three
`None` cases).

Re-measured with cargo-mutants 27.1.0, `-f src/record/mod.rs --re
'scene_region|record_with' -j 2 -- --bin tailvision -- record::`: 65 mutants,
55 caught, 2 unviable, 8 missed. Before: 11 survivors in the scene region;
after: 0 (all `scene_region` mutants caught). The 8 misses are the unchanged
older gaps in `record_with` (SPS search `<`/`+=`, backend `==`, the fps
`> 0.0` filter x3, the `plan.analysis.is_some()` guard x2), not part of this item.
Nothing ran on a board.

## After: `Analysis::push` and `Analysis::finish` (2026-12-26, item record-mod-analysis)

Host only; **nothing ran on a board**. No production code changed: no test exposed a fault.

Before, at the tip (94da800), cargo-mutants 27.1.0, `CARGO_PROFILE_DEV_DEBUG=0`,
`-f src/record/mod.rs --re 'Analysis' --timeout 120 -j 2 -C --bin=tailvision -- --bin tailvision -- record::`:
68 mutants, 11 missed, 55 caught, 2 unviable. After the new tests (same command): 68 mutants,
1 missed, 65 caught, 2 unviable. A `-j 2` run once showed a second miss-free catch of
`push` 1049 `>` to `>=` through a false catch (a stray rpicam-vid orphan from the other job
failed `record_startup_cleanup_...`); the `-j 1` re-run of `Analysis::push` (59 mutants: 57 caught,
1 unviable, 1 missed) shows the true result, listed below.

New tests (src/record/tests.rs): `record_scene_check_of_a_flat_scene_says_it_is_too_flat_to_tell`
(finish `> 1`, push measured-frame test: confidence 0 frames, one-check and two-check cases),
`record_scene_region_width_and_height_set_the_thinnest_side` (region w/h `*`, ring `<`),
`record_analysis_counts_a_forward_jump_as_drops_up_to_half_the_sequence_space` (`d < 1 << 31`).

| Function | Before | Verdict |
|---|---|---|
| `push` region width/height `*` to `/` (2) | missed | caught: only the right/bottom side is thin |
| `push` `ring < SCENE_MIN_RING` to `<=` | missed | caught: a ring of exactly 2 must pass |
| `push` measured-frame test (4: `&&`/`||`, `>` to `==`/`>=` on frame, `>` to `>=` on confidence) | missed | caught: confidence-0 frames are not measured |
| `finish` `sum.frames > 1` to `==`, `<`, `>=` (3) | missed | caught: 1 vs 3 checked frames |
| `push` `d < 1 << 31` to `<=` | (found missed by the second run) | caught: jump of exactly 2^31 counts no drops |
| `push` `d > 1` to `>=` (1049) | missed | equivalent: at `d == 1` the result is `d - 1 == 0`, the same as the else arm |

Remaining Analysis survivors: 1, with the verdict above (equivalent).
