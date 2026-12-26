# Mutation testing: src/event_area.rs and src/occlusion.rs

First measurement of both files (plan #545 never measured them). Tool:
cargo-mutants 27.1.0, x86_64 host. Nothing ran on a board.

Command (as given for the item, with the `--` that `cargo test` needs before
the test filters, and a longer test timeout):

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=$TMPDIR/<own dir> \
$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants --file src/event_area.rs \
  --file src/occlusion.rs -j 1 --shard N/2 --timeout 120 -C --bin=tailvision \
  -- --bin tailvision -- event_area:: occlusion::
```

Two shards (N = 0, 1), one process each with its own `CARGO_TARGET_DIR`.
Notes on the method:

- Without `--` before the filters `cargo test` rejects the second filter
  (`unexpected argument 'occlusion::'`), so no mutant is tested.
- The auto timeout (20 s, from a 2 s baseline) turned most mutants into
  timeouts on this loaded machine, so `--timeout 120` was used.
- A first run with `-j 2` and one shared `CARGO_TARGET_DIR` gave wrong
  verdicts (for example `cy0 == 0 && cy1 == rows` at line 201 was reported
  missed, but fails `corner_and_bad_input` when applied by hand). It was
  discarded; every number below is from the shard runs, "before" on a clean
  worktree of the tip (`41bfa94`), "after" with the new tests.

## Totals

| file | mutants | | caught | missed | unviable | timeout |
|---|---|---|---|---|---|---|
| `src/event_area.rs` | 172 | before | 139 | 29 | 2 | 2 |
| | 172 | after | 169 | 1 | 2 | 0 |
| `src/occlusion.rs` | 201 | before | 175 | 25 | 1 | 0 |
| | 201 | after | 199 | 1 | 1 | 0 |

The two before-timeouts (`median` line 75:14 `/`→`*`, `analyze_grid` 189:28
`/`→`%`) were survivors that ran past 120 s on the loaded machine; they are
caught after. Unviable: `analyze` and `analyze_grid` → `Default::default()`
(`EventArea` has no `Default`), `Detector::classify` → `Some(Default::default())`.

Production code was not changed; no test exposed a real fault.

## Verdicts per survivor (before)

Line numbers are those of `41bfa94` (the test modules grew below them).

### src/event_area.rs

| function | lines | mutation | verdict | test / reason |
|---|---|---|---|---|
| `median` | 70 | body → 0.0 / 1.0 / -1.0 | caught after | `median_odd_even_and_single` (also pinned through the threshold tests). The old tests never depended on the exact median. |
| `median` | 72, 73, 75 | `%`, `==`, `/`, `-`, `+` operators of the odd/even index arithmetic (13 mutants, 2 of them timeouts) | caught after | `median_odd_even_and_single` (odd, even, two-element and one-element slices) |
| `analyze_grid` | 119:54 | `reference.len() < n` → `>` | caught after | `short_reference_is_none` (only `glitch` was ever short before) |
| `analyze_grid` | 142:18 | `a > 0` → `>=` | **equivalent** | `cols`/`rows` are clamped to `width`/`height`, so every cell has at least one pixel and `a == 0` never happens. The guard is defensive only. |
| `analyze_grid` | 144:37 | `refm[i] = sr / a` → `*` | caught after | `luma_change_is_relative_to_reference_mean_of_hit_cells` (relative change 20/75) |
| `analyze_grid` | 151:51, 152:24 | MAD deviation `a - med` → `+`/`/`; `1.4826 * median` → `+` | caught after | `threshold_when_most_cells_moved_subtracts_scaled_mad`, `threshold_when_few_cells_moved_adds_scaled_mad` (exact thresholds) |
| `analyze_grid` | 155:28 | `med > MIN_CELL_DIFF` → `>=` | caught after | `threshold_branch_at_exactly_min_cell_diff_adds_mad` (median exactly 2) |
| `analyze_grid` | 158:14, 158:18 | `(med + k * sigma)` → `-`, `*`, `+`, `/` | caught after | same two threshold tests, plus `threshold_floor_is_min_cell_diff` |
| `analyze_grid` | 189:28 | `bbox.x0 / width` → `*` | caught after | `local_bbox_and_norm_are_exact` (non-zero `x0`, exact `bbox_norm`, text) |
| `analyze_grid` | 199:26 | `norm.y1 - norm.y0` → `+`, `/` | caught after | `band_in_lower_half_is_a_band` (band at 56–67%, where `y1 + y0` and `y1 / y0` are >= 0.85) |
| `analyze_grid` | 200:37, 201:37 | `cx1 == cols` / `cy1 == rows` → `!=` | caught after | `bottom_right_corner_and_large_edge_block` (corners at the right and bottom edges, blocks touching one edge only) |
| `analyze_grid` | 206:25 | `at_x_edge && at_y_edge` → `\|\|` | caught after | same test (left-only and top-only blocks must be `Local`) |

### src/occlusion.rs

| function | lines | mutation | verdict | test / reason |
|---|---|---|---|---|
| `Region::bbox` | 27:54 | `i == 0` → `!=` (x and y swapped) | caught after | `bbox_of_rect_and_quad` (floor of minima, ceil of maxima, x/y not mixed) |
| `Region::contains` | 44, 47, 48, 49, 50, 52 | pixel centre `+ 0.5`, `% 4`, the cross-product operators, `>` / `<` / `!` (14 mutants) | caught after | `quad_contains_matches_pixel_centres_for_both_windings`: every pixel around a diamond, both windings, edge centres inside (exactly 220 pixels). The old tests only counted `screen_px` loosely. |
| `Detector::classify` | 120:23 | `width == 0 \|\| height == 0` → `&&` on the first `\|\|` | **equivalent** | With `width == 0` the screen is clipped to `sx1 = min(x1, 0) = 0`, so `sx0 >= sx1` returns `None` on the next check anyway. |
| `Detector::classify` | 120:38 | second `\|\|` → `&&` | caught after | `short_buffer_and_zero_height_are_rejected` (`height == 0` would underflow `height - 1`) |
| `Detector::classify` | 123:27, 123:42 | `stride * (height - 1) + width` → `+`, `/`, `-` | caught after | same test (buffer one byte short of `need` is rejected, exactly `need` is accepted) |
| `Detector::classify` | 130:23 | `sx0 >= sx1 \|\| sy0 >= sy1` → `&&` | **equivalent** | A region degenerate in only one axis still passes through the loop with `sn == 0` (no pixel is inside), which returns `None` as well. |
| `Detector::classify` | 135:25 | `by1 - by0` → `+` | caught after | `ring_margins_follow_screen_size_away_from_the_origin` (screen not at the origin, so `by0 != 0`; ring pixel count exact) |
| `Detector::classify` | 158:26 | `rn > 0` → `>=` (ring mean of an empty ring) | caught after | `empty_ring_reports_zero_and_never_counts_as_changed` (ring must be `0.0`, not NaN) |
| `Detector::classify` | 160:51 | `rn > 0` → `>=` in `r` | caught after | same test (`ring_threshold = 0`, empty ring: `ScreenOnly`, not a ring change) |
| `Detector::classify` | 162:54 | `dominance * ring` → `+` | caught after | `dominance_is_a_ratio_not_a_sum` (screen 24, ring 12: `Occlusion` at 3.0, `Both` at 2.0) |

Remaining survivors after the new tests: 2, both equivalent
(`analyze_grid` 142:18, `Detector::classify` 130:23). No device-only class
applies to these two files.

## Tests added

`src/event_area.rs`: `median_odd_even_and_single`,
`threshold_when_most_cells_moved_subtracts_scaled_mad`,
`threshold_when_few_cells_moved_adds_scaled_mad`,
`threshold_floor_is_min_cell_diff`,
`threshold_branch_at_exactly_min_cell_diff_adds_mad`,
`luma_change_is_relative_to_reference_mean_of_hit_cells`,
`local_bbox_and_norm_are_exact`, `band_in_lower_half_is_a_band`,
`bottom_right_corner_and_large_edge_block`, `short_reference_is_none`.

`src/occlusion.rs`: `bbox_of_rect_and_quad`,
`quad_contains_matches_pixel_centres_for_both_windings`,
`short_buffer_and_zero_height_are_rejected`,
`ring_margins_follow_screen_size_away_from_the_origin`,
`empty_ring_reports_zero_and_never_counts_as_changed`,
`dominance_is_a_ratio_not_a_sum`.

All are built from synthetic frames in the tests. Each one failed against its
mutants in the "before" run (they are the survivors it listed) and passes on
the unmodified code (`cargo test --bin tailvision -- event_area:: occlusion::`:
29 passed).

## Checks

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and
`cargo build --release --locked` for `arm-unknown-linux-musleabihf` and
`riscv64gc-unknown-linux-musl` all pass. Everything ran on the host; nothing
ran on a board.
