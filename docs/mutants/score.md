# Mutation testing: src/score_csv.rs and src/score_plot.rs

Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`), x86_64 host.
First measurement of these two files (plan #545 never covered them). Nothing ran on a board.

Command, as given by the plan:

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=$TMPDIR/... \
  cargo-mutants mutants --file src/score_csv.rs --file src/score_plot.rs \
  -j 2 -C --bin=tailvision -- --bin tailvision -- score_csv:: score_plot::
```

Two deviations, both forced:

* The test filters need their own `--` (`... -- --bin tailvision -- score_csv:: score_plot::`);
  with the filters before it, `cargo test` rejects the second one.
* `-j 2` shares one `CARGO_TARGET_DIR`, so the two jobs block each other on
  cargo's build lock ("Blocking waiting for file lock on build directory") and
  most mutants end in a bogus timeout. A first run done that way was thrown
  away. The numbers below come from two `--shard 0/2` and `--shard 1/2` runs
  at `-j 1`, each with its own `CARGO_TARGET_DIR`, `--no-shuffle --timeout 60`.

## Totals

| file | mutants | | caught | missed | timeout | unviable |
|---|---|---|---|---|---|---|
| `score_csv.rs` | 74 | before | 61 | 11 | 0 | 2 |
| | | after | 70 | 0 | 2 | 2 |
| `score_plot.rs` | 134 | before | 66 | 64 | 4 | 0 |
| | | after | 124 | 6 | 4 | 0 |
| total | 208 | before | 127 | 75 | 4 | 2 |
| | | after | 194 | 6 | 6 | 2 |

"After" = unchanged production code plus 22 new tests (5 + 17) in `score_csv::tests` and
`score_plot::tests` (`cargo test --bin tailvision -- score_csv:: score_plot::`:
34 pass). Every "before" survivor below is the same mutant that the new tests
now catch (or that hangs), which is the failing-first evidence: the baseline
suite passes against the mutant, the new suite does not.

A *timeout* is a mutant that makes a loop run forever; the test run is killed
after 60 s. These count as caught. After: `summary` read loops
(`read_line == 0` -> `!= 0` at lines 170 and 205; the new header-only test
spins on EOF), `render` `delete !` at 60:8, `t1 - t0` -> `t1 / t0` at 64:39 and
`k += 1.0` -> `*=`/`-=` at 139:11 (the tick loop never ends). Before, 170/205
died quickly in a failing test; the 4 plot timeouts are the same as after.

Unviable: `ScoreCsvWriter::create` and `summary` -> `Ok(Default::default())`
(the types have no `Default`).

## Survivors before, and their verdict

Mutants were matched by function and source line (line numbers from the tip
before this change). Counts are mutants.

### `summary` (score_csv.rs), 11 missed, all real gaps -> caught

| line | mutation | class | test that now catches it |
|---|---|---|---|
| 157 `<`, `\|\|` x2 | `<` -> `==`/`<=`, `\|\|` -> `&&` in the header check | real gap | `summary_rejects_headers_that_are_not_score_csv`, `summary_without_score_columns_counts_rows_and_events` (4-name header with no score column must be accepted, 3-name rejected) |
| 194 | `-` -> `+` in `bin`'s span | real gap | `summary_percentiles_use_the_right_columns_and_bin_edges` (column `b` has a non-zero minimum; the old 10k test had min 0, so `max+min == max-min`) |
| 198 | `-` -> `+` in `v - min` | real gap | same |
| 216 | `3 + c` -> `3 - c` / `3 * c` | real gap | same (dropped_before is 50, frame is 0..3, two score columns) |
| 231 | `-` -> `+` in the percentile span | real gap | same |
| 233 x2 | `+` -> `-`/`*` in `(i + 1.0)` | real gap | same: column `a` has a 1-wide bin, p50 must be exactly 101.0 |
| 240 | `3 + c` -> `3 - c` (column name) | real gap | same (names `a`, `b` asserted) |

### `render` (score_plot.rs), 64 missed

| line | mutation | class | test that now catches it |
|---|---|---|---|
| 38 | `h / 4` -> `*` | real gap | `tick_strip_shrinks_on_short_images` (h = 16) |
| 45 | `&&` -> `\|\|` (finite filter) | real gap | `non_finite_points_do_not_move_the_time_range` |
| 47:44 | `&&` -> `\|\|` (baseline) | real gap | `no_baseline_line_without_points_or_without_baseline` (baseline `inf`) |
| 47:60 | `>` -> `>=` (`baseline > 0.0`) | **equivalent** | baseline 0.0 gives `base = 0.0` on both branches |
| 60 | delete `!` | real gap | `time_axis_maps_first_to_first_and_last_to_last_column`, `events_without_points_use_a_unit_range` (hangs on the empty case, counted as timeout) |
| 64:22, 64:27, 64:39 | span threshold `-` -> `+`/`/`, `>` -> `>=` | real gap | `time_axis_*`, `time_span_threshold_is_strict`, `a_single_instant_gets_a_one_second_axis` |
| 66 x5 | `col_of` arithmetic (`/`, `-`) | real gap | `time_axis_maps_first_to_first_and_last_to_last_column` (t0 = 5, exact columns 0, 16, 64) and the tick tests |
| 68:28 x3 | `(w - 1)` -> `w + 1` / `w / 1` as the clamp's upper bound | **equivalent** | the argument is already <= `w - 1` for every caller: points lie in `[t0, t1]`, events are range-checked, tick times are at most `t0 + span + 1e-4`, which rounds to `w - 1` |
| 75:14 | `s > col_max[c]` -> `>=` | **equivalent** | equal values give the same maximum |
| 80 x6 | log switch (`base > 0`, `&&`, `/`, `> 20`) | real gap | `log_switch_is_strictly_above_twenty_times_baseline`, `zero_baseline_keeps_the_scale_linear` |
| 84 x3 | log value `/` -> `%`/`*` | real gap | `log_scale_baseline_row_is_exact` (includes a score below `base / 10`) |
| 89 x2 | `base * 1.1` -> `+`/`/` | real gap | `baseline_below_data_peak_floor_scales_to_one_point_one` |
| 92 x2 | `(plot_h - 1)` -> `+`/`/` | real gap | `baseline_row_and_dash_pattern_are_exact` |
| 93:24 x2 | `plot_h - 1` -> `+`/`/` in `top.min(..)` | **equivalent** | `f` is clamped to `[0, 1]`, so `top <= plot_h - 1` already; a larger bound never applies |
| 97 x3 | `base > 0 && !pts.is_empty()` | real gap | `no_baseline_line_without_points_or_without_baseline` |
| 100, 101 x7 | dash pattern, `y * w + x` | real gap | `baseline_row_and_dash_pattern_are_exact` |
| 115 | `y * w + x` | real gap | `time_axis_*` (top-row check) |
| 120 x6 | event range filter | real gap | `events_outside_the_data_range_or_not_finite_are_skipped`, `events_on_the_range_edges_are_drawn` |
| 125 | `y * w + x` in the event line | real gap | `events_on_the_range_edges_are_drawn` |
| 130-139 (about 20) | tick step, first tick, bound, column, long/short length, loop increment | real gap | `second_ticks_have_long_and_short_marks_and_a_separator`, `tick_step_switches_to_ten_seconds_above_120_s`, `ticks_are_placed_on_the_right_columns_with_an_offset_start`, `a_single_instant_*` |
| 139 x2 | `k += 1.0` -> `*=`/`-=` | real gap, hangs | any tick test; the run is killed by the 60 s timeout |
| 143 x4 | separator row | real gap | `second_ticks_*`, `tick_strip_shrinks_*` |

## Remaining after the change

| function | mutant | verdict |
|---|---|---|
| `render` 47:60 | `>` -> `>=` | equivalent (above) |
| `render` 68:28 | `-` -> `+`, `-` -> `/` | equivalent (above) |
| `render` 75:14 | `>` -> `>=` | equivalent (above) |
| `render` 93:24 | `-` -> `+`, `-` -> `/` | equivalent (above) |
| `render` 60:8, 64:39, 139:11 x2 | hang | timeout, caught |
| `summary` 170:36, 205:36 | `== 0` -> `!= 0` | timeout, caught |
| `create`, `summary` | `Ok(Default::default())` | unviable |

No device-only survivors: both modules are pure host code.

## Production code

Unchanged. No test exposed a fault. The only edits are `#[cfg(test)]` tests in
`src/score_csv.rs` and `src/score_plot.rs`.
