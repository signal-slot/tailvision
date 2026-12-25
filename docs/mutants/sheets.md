# Mutation testing: src/contact_sheet.rs and src/event_sheet.rs

First measurement of these two modules (plan #545 never ran them).
Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`), x86_64 host.
Nothing in this report ran on a board: every number is from host `cargo test`.

Command (run at the tip, 1627281, before and after the new tests):

```
CARGO_PROFILE_DEV_DEBUG=0 $CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants \
  --file src/contact_sheet.rs --file src/event_sheet.rs -j 2 -C --bin=tailvision \
  -- --bin tailvision -- contact_sheet:: event_sheet::
```

Notes on the command:

- The test filters go after a second `--`: `cargo test` takes one positional
  filter before it, so `-- --bin tailvision contact_sheet:: event_sheet::`
  fails with "unexpected argument" and the baseline build is rejected.
- `CARGO_TARGET_DIR` is **not** set. cargo-mutants copies the tree into
  `$TMPDIR` for each of the two jobs and builds there. With one shared
  `CARGO_TARGET_DIR` the jobs saw each other's builds as `Fresh` and several
  mutants were tested against the unmutated binary (a first run reported
  `* -> /` in `layout` as missed although `downscales_to_max_width` asserts the
  value). Those numbers were thrown away.
- The module tests take about 1 s (`contact_sheet::` plus `event_sheet::`, 15
  tests before, 38 after), and the whole run about 35 min at `-j 2`.

## Totals

| file | mutants | caught | missed | timeout | unviable |
|---|---|---|---|---|---|
| `contact_sheet.rs` before | 223 | 135 | **85** | 0 | 3 |
| `contact_sheet.rs` after | 223 | 213 | **1** | 6 | 3 |
| `event_sheet.rs` before | 37 | 29 | **6** | 1 | 1 |
| `event_sheet.rs` after | 37 | 35 | **0** | 1 | 1 |
| both before | 260 | 164 | **91** | 1 | 4 |
| both after | 260 | 248 | **1** | 7 | 4 |

Timeouts count as detected: the mutant makes a test hang or allocate without
bound (see the table below), and the run kills it at the auto timeout (20 s).
The one remaining miss is equivalent. No production code changed: no test
exposed a fault.

## Survivors before, by function

Every one of the 91 passed the existing tests. The "killed by" tests are in the
module's own `#[cfg(test)] mod tests`; the re-measure above shows each is now
caught.

| function | survivors | class | killed by |
|---|---|---|---|
| `LABEL_H` (const, `GLYPH_H + 2`, 27:30 `+`→`-`/`*`) | 2 | real gap | `layout_exact_geometry` (`LABEL_H == 9`, sheet heights) |
| `layout` | 10 | real gap | `layout_exact_geometry`, `layout_tile_height_rounds_to_nearest`, `layout_max_width_boundary`, `layout_jpeg_limit_boundary`, `layout_rejects_each_empty_dimension` (`src_w == 0 \|\| src_h == 0` as `&&`: one zero side was accepted, `src_w == 0` then divides by zero) |
| `build` | 10 | real gap | `build_error_messages_name_the_check` (pixel-length check, channel and per-axis size checks, messages), `size_cap_error_names_quality_one` (`quality == 1`), `quality_steps_down_by_ten_then_four` (`quality > 20`; reads the quality from the first DQT entry, so the 85, 75 … 15, 11, 7, 3, 1 ladder is pinned), `tiles_land_in_their_grid_cells`, `tiles_fill_their_whole_cells` (`% / /` column and `+ SEP` cell origins), `labels_sit_in_every_cell_of_a_grid` and `label_text_starts_two_pixels_in_and_one_down` (label origin `x0 + 2`, `y0 + 1`) |
| `fill` | 5 | real gap | `fill_paints_exactly_the_rectangle` (body, loop bounds and index arithmetic) |
| `scale_into` | 25 | real gap | `scale_into_box_filter_rounds_to_nearest` (5x3 → 2x2 with uneven boxes and `.5` sums), `scale_into_copies_rgb_channels_in_place` (interleaving, per-channel average), `scale_into_upscale_repeats_pixels` (the `clamp(sy0 + 1, ..)` and `clamp(sx0 + 1, ..)` lower bounds) |
| `glyph` | 16 | real gap | `every_label_glyph_exists` (all 15 characters have a distinct non-blank glyph, others none; also `Some([1; 7])`), `draw_text_places_glyphs_pixel_exact` |
| `draw_text` | 17 | real gap | `draw_text_places_glyphs_pixel_exact` (ASCII-art `1f`, unknown characters keep their cell), `draw_text_clips_at_the_tile_width` (limit `x - 2 + max_w`, boundary at 12/13) |
| `label` (event) | 1 | real gap | `label_without_a_frame_rate_shows_zero_time` (`fps > 0.0`: rate 0 printed `inf`) |
| `sheet_numbered` (event) | 5 | real gap | `frame_count_limit_is_nine` (`n > MAX_TILES`, the `total == 0 \|\| n == 0` pair), `width_shrinks_by_three_quarters_per_step` (`max_width * 3 / 4`: the sheet widths seen while the cap tightens are 1278, 958, 718 … and every one is a step of the 3/4 walk), `missing_frame_error_names_the_frame_number` |

## Survivors after: the verdict for each remaining mutant

| line | function | mutation | result | class | reason |
|---|---|---|---|---|---|
| 187:30 | `build` | `>` → `>=` in `quality > 20` | missed | **equivalent** | The ladder runs 85, 75, …, 25, 15 and then the `saturating_sub(4)` branch. Quality 20 is never visited, so `> 20` and `>= 20` choose the same branch for every reachable value. |
| 109:40 | `layout` | `+` → `*` in the tile-height rounding | timeout | caught by hang | `src_h * tile_w * src_w / 2` makes a huge tile height and the canvas allocation or the pixel loops do not end in 20 s. Also caught by `layout_tile_height_rounds_to_nearest` when it does finish. |
| 111:41 | `layout` | `+` → `*` in `columns * tile_w + seps` | timeout | caught by hang | Same: a very wide sheet. |
| 112:41 | `layout` | `+` → `*` in the sheet height | timeout | caught by hang | Same: a very tall sheet. |
| 210:34 | `scale_into` | `/` → `*` | timeout | caught by hang | Box bounds far past the tile: the sums run over a huge range before the clamp. |
| 212:26 | `scale_into` | `*` → `/` | timeout | caught by hang | Same. |
| 213:38 | `scale_into` | `/` → `*` | timeout | caught by hang | Same. |
| 143:42 | `sheet_numbered` | `*` → `+` in `max_width * 3 / 4` | timeout | caught by hang | `max_width + 3 / 4` is `max_width`, so the shrink loop never ends once the byte cap is unmet. `width_shrinks_by_three_quarters_per_step` bounds its own walk and would fail instead of hanging, but the run stops the mutant first. |

Which mutants time out depends on how large the mutated sheet gets; in the
three earlier runs the set of timeouts varied by one or two entries and the
rest were caught. None of them is a miss.

## Unviable

| line | function | mutation | why |
|---|---|---|---|
| 20:42 | `DEFAULT_MAX_BYTES` | `*` → `+`, `*` → `/` (2) | does not build: `src/record/mod.rs:292` asserts `SHEET_MAX_BYTES <= contact_sheet::DEFAULT_MAX_BYTES` at compile time, so the constant is guarded already |
| 86:5 | `layout` | body → `Ok(Default::default())` | `Layout` has no `Default` |
| 58:5 | `tile` (event) | body → `Ok(Default::default())` | `Tile` has no `Default` |

## Tests added

`src/contact_sheet.rs`: `layout_exact_geometry`, `layout_tile_height_rounds_to_nearest`,
`layout_max_width_boundary`, `layout_jpeg_limit_boundary`,
`layout_rejects_each_empty_dimension`, `build_error_messages_name_the_check`,
`quality_steps_down_by_ten_then_four`, `size_cap_error_names_quality_one`,
`tiles_land_in_their_grid_cells`, `tiles_fill_their_whole_cells`,
`label_text_starts_two_pixels_in_and_one_down`, `labels_sit_in_every_cell_of_a_grid`,
`fill_paints_exactly_the_rectangle`, `scale_into_box_filter_rounds_to_nearest`,
`scale_into_copies_rgb_channels_in_place`, `scale_into_upscale_repeats_pixels`,
`every_label_glyph_exists`, `draw_text_places_glyphs_pixel_exact`,
`draw_text_clips_at_the_tile_width`.

`src/event_sheet.rs`: `label_without_a_frame_rate_shows_zero_time`,
`frame_count_limit_is_nine`, `missing_frame_error_names_the_frame_number`,
`width_shrinks_by_three_quarters_per_step`.

Notes on how they observe the JPEG: the sheet is lossy, so the grid and label
tests compare box means with a tolerance (tiles are 150 to 200 levels away from
the separator gray) or count mismatches of a bright-pixel mask against the
expected glyphs and require the true origin to be at least 3x better than a
shifted one. The quality ladder is read from the first quantisation-table
entry, and the event sheet's width from the SOF0 header. The heaviest new test
(`width_shrinks_by_three_quarters_per_step`) takes a few seconds in a
debug build (10 s under load) and bounds its own loops, so a mutant that ignores the cap fails
it instead of hanging.

## Production code

Unchanged. No test exposed a fault. `layout_rejects_each_empty_dimension`
pins the `src_w == 0 || src_h == 0` guard: with `&&`, a tile with only a zero
width would reach a division by zero in the tile-height rounding.
