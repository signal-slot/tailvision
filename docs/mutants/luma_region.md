# Mutation testing: src/luma_region.rs

First measurement of `src/luma_region.rs`, the screen-region luma extraction for the glitch
finder: the rectangle box filter, the quad bounding box, and the perspective quad warp. Plan #545
never measured this file. This is item mut-luma-region of plan #604.

**Nothing ran on a board.** Everything ran on one x86_64 host
(stable x86_64-unknown-linux-gnu, rustc/cargo 1.100.1) using synthetic luma buffers built inside
the tests. No camera, V4L2 device or unit was used.

## Run

- Tool: cargo-mutants 27.1.0, installed with
  `cargo install cargo-mutants --version 27.1.0 --locked --root "$CONNECTED_DEPS_DIR/cm"`.
- Command, run from the repository root:

  ```
  CARGO_PROFILE_DEV_DEBUG=0 "$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants" mutants \
      --file src/luma_region.rs -j 2 -C --bin=tailvision \
      -o "$TMPDIR/mut/<before|after>" -- --bin tailvision luma_region::
  ```

  `CARGO_TARGET_DIR` was left unset on purpose. With it unset, cargo-mutants builds each of the
  two jobs in its own copy of the tree under `$TMPDIR` (never `/tmp`), and each copy has its own
  `target/`. A single shared `CARGO_TARGET_DIR` would make both jobs use the same directory.
- Scope: only the unit tests of the binary crate whose path starts with `luma_region::`.
  `tests/luma_region_cases.rs` also covers this file: it pulls in the whole module with
  `#[path]`, so it runs the module's own unit tests plus 17 cases of its own. That test is outside
  this scope, so the scoped run can only *under*count kills. All 38 survivors that remain are
  equivalent for reasons that hold for any test, so the scope hides no real gap.
- Base: tip `41bfa94`. Line numbers below are at that tip. The new tests were added after the last
  production line, so the production line numbers are the same before and after.

| Run | Wall time | Generated | Caught | Missed | Timeout | Unviable |
|---|---:|---:|---:|---:|---:|---:|
| before (tip, no new tests) | 49 min | 679 | 591 | 87 | 0 | 1 |
| after (new tests), full run | 40 min | 679 | 639 | 39 | 0 | 1 |
| after, plus the bow-tie case (targeted re-run of `429:23`, 2 mutants, both caught) | 71 s | 679 | **640** | **38** | 0 | 1 |

The full "after" run took place before the second bow-tie quad was added to
`a_self_intersecting_quad_is_rejected_as_wound_backwards`. That case kills `429:23 * -> +`. Its
kill was confirmed with `--re '429:23'`, using the same command and arguments. Adding a test case
cannot uncatch a mutant, so the final totals are the full run's totals with that one mutant moved
from missed to caught.

The one unviable mutant is `94:9 Region::rescale -> Default::default()`. `Region` has no
`Default`, so it does not compile.

**Verdict over the 87 "before" survivors: 49 real gaps (all now killed), 38 equivalent,
0 device-only.** No production code changed. No test exposed a fault.

## Real gaps, now killed (49)

Each test below is in `src/luma_region.rs` `mod tests`. Each one passes on the original code (the
unmutated baseline of the "after" run, and `cargo test --bin tailvision -- luma_region::`). Each
one fails on the mutants listed against it: they were MISSED before and CAUGHT after, and the
failing test names come from the per-mutant logs.

| Function | Mutants (line:col, change) | Killed by |
|---|---|---|
| `Region::rescale` | 94:23 `\|\|`->`&&`; 94:38 `\|\|`->`&&`; 101:63 `*`->`+`, `*`->`/`; 101:71 `*`->`+`, `*`->`/` | `rescale_moves_quad_corners_and_leaves_a_zero_sided_frame_alone`. No test rescaled a quad or passed a zero-sided `from` straight to `rescale`. |
| `output_size` | 144:39 `/`->`*`; 146:18 `*`->`/` | `a_height_limited_region_keeps_its_aspect`. Every earlier downscale was limited by width. |
| `extract` (quad bounding box) | 190:29 `\|\|`->`&&` | `a_region_outside_the_frame_on_one_axis_only_is_an_error` |
| `rect_bounds` | 247:17 `\|\|`->`&&` | `a_region_outside_the_frame_on_one_axis_only_is_an_error`. Earlier "outside" regions missed the frame on both axes. |
| `check_out` | 208:5 `-> Ok(())`; 217:36 `*`->`+`, `*`->`/` | `an_output_buffer_short_of_the_maximum_is_rejected_even_if_this_output_fits` |
| `box_filter` (buffer re-check) | 313:19 `<`->`==`, `<`->`<=`; 313:51 `<`->`==`, `<`->`<=`; 313:66 `-`->`+`, `-`->`/` | `an_output_buffer_of_exactly_the_maximum_is_accepted` (rejecting a buffer that is exactly big enough) |
| `quad_warp` (buffer re-check) | 398:19 `<`->`==`, `<`->`<=`; 398:51 `<`->`==`, `<`->`<=`; 398:66 `-`->`+`, `-`->`/` | `an_output_buffer_of_exactly_the_maximum_is_accepted` (warp half) |
| `quad_warp` (fixed-point scale) | 414:37 `/`->`*` | `quad_warp_at_full_frame_coordinates_does_not_overflow`. Translation terms of about 1000 overflow i64 when the scale multiplies instead of divides. |
| `quad_warp` (corner denominator check) | 429:23 `*`->`+` | `a_self_intersecting_quad_is_rejected_as_wound_backwards` (second quad: only the BR denominator is negative) |
| `quad_warp` (per-pixel denominator, y numerator) | 439:27 `*`->`+`; 439:31 `+`->`-`, `+`->`*`; 439:37 `*`->`+`; 441:28 `*`->`+` | `quad_warp_of_a_true_perspective_quad_follows_both_axes`, `quad_warp_at_full_frame_coordinates_does_not_overflow`. The earlier "perspective" test used a parallelogram (g = h = 0) and stripes that vary only in x. |
| `sample_bilinear` | 454:11 `<`->`==`, `<`->`<=`; 454:15 `\|\|`->`&&`; 454:21 `<`->`==`, `<`->`<=`; 454:25 `\|\|`->`&&`; 454:31 `+`->`-`, `+`->`*`; 454:57 `\|\|`->`&&`; 454:63 `+`->`-`, `+`->`*` | `bilinear_sampling_is_black_exactly_where_it_leaves_the_plane` (tight 4x3 plane, samples on row/column 0, one and two pixels outside, half a pixel past the last centre) |
| `sample_bilinear` | 469:14 `<<`->`>>` (round to truncate) | `bilinear_sampling_rounds_to_nearest` |
| `homography` | 481:43 delete `-`; 481:46 `*`->`+`; 481:51 delete `-`; 482:47 delete `-`; 507:20 `/`->`*` | `homography_maps_each_output_corner_onto_its_quad_corner`. The earlier warp tests built their f64 reference with `homography` itself, so a broken solve broke the reference the same way. The new test checks the defining property instead (each dst corner maps onto its src corner), and the two warp tests above also check it before they trust the reference. |

## Remaining survivors (38): all equivalent

| # | Function | Mutant (line:col, change) | Verdict | Reason |
|---|---|---|---|---|
| 1 | `box_filter` | 313:33 `\|\|`->`&&` | equivalent | The per-output buffer re-check runs after `check_out`, which already guarantees `stride >= max_width >= ow` and `len >= stride * max_height >= (oh-1)*stride + ow`. Weakening the re-check cannot change any result. (The mutants that make it *stricter* were real gaps and are killed.) |
| 2 | `box_filter` | 313:84 `+`->`-` | equivalent | Same: the bound only gets smaller, and `check_out` already holds. |
| 3 | `box_filter` | 313:71 `*`->`+` | equivalent | Same. |
| 4 | `box_filter` | 313:71 `*`->`/` | equivalent | Same. |
| 5 | `box_filter` | 329:27 `-`->`+` (`xb = (x1f+1)>>16`) | equivalent | Changes `xb` only when `x1f` lies on a pixel boundary, and then pixel `xb` has zero overlap. On the full path, the right-edge term is guarded by `xe > (last_full+1)<<16`, which is false in that case. The partial path never sees a box that ends on a boundary: boxes are at least 1 px wide (`ow <= rw`, so `sx >= 65536`), so such a box always contains a fully covered pixel. |
| 6 | `box_filter` | 329:27 `-`->`/` | equivalent | `(x1f/1)>>16`: same as #5. |
| 7 | `box_filter` | 330:33 `<<`->`>>` | equivalent | `xs = x0f.max(xa<<16)` is always `x0f`, because `xa = x0f>>16`. With `>>`, `xa>>16` is 0 for any plane narrower than 65536 px, and `x0f >= 0`, so `xs` is still `x0f`. |
| 8 | `box_filter` | 331:39 `<<`->`>>` | equivalent | `xe` becomes 0, so `last_full = -1` and every box takes the partial path. The partial path computes the same per-pixel weights (`min(x1f,(x+1)<<16) - max(x0f,x<<16)`) for full and edge pixels alike, so the integer sums are identical. The full path is only a speed-up. |
| 9 | `box_filter` | 333:43 `>>`->`<<` | equivalent | `first_full` becomes huge, so every box takes the partial path (see #8). |
| 10 | `box_filter` | 333:34 `+`->`*` | equivalent | `(xs*65535)>>16` is about `xs` in 16.16 units, i.e. far past `last_full` for every box except the first column of a region starting at x = 0. There `xs = 0`, so it gives the same 0 as the original. So: the partial path, or the same value. |
| 11 | `box_filter` | 340:31 `<=`->`>` | equivalent | Swaps the two paths. Original full-path boxes go to the exact partial path (#8). Original partial-path boxes have exactly two partial pixels (`xb = xa+1`, because the box is at least 1 px wide). The full path then has an empty interior and adds both edge pixels with the right weights, so the sum is identical. |
| 12 | `box_filter` | 346:38 `&&`->`\|\|` | equivalent | `xs > xa<<16` (the box starts mid-pixel) and `xa < first_full` are the same predicate: `first_full = xa+1` exactly when the box starts mid-pixel, and `xa` otherwise. |
| 13 | `box_filter` | 346:27 `>`->`>=` | equivalent | When `xs == xa<<16`, the other operand `xa < first_full` is false, so the result is unchanged. |
| 14 | `box_filter` | 346:32 `<<`->`>>` | equivalent | The other operand decides (see #12). |
| 15 | `box_filter` | 346:44 `<`->`<=` | equivalent | When `xa == first_full`, the box starts on a boundary and `xs > xa<<16` is false. |
| 16 | `box_filter` | 350:51 `&&`->`\|\|` | equivalent | `xe > (last_full+1)<<16` (the box ends mid-pixel) and `last_full < xb` are the same predicate (right-edge mirror of #12). |
| 17 | `box_filter` | 350:27 `>`->`>=` | equivalent | When equal, the box ends on a boundary and `last_full < xb` is false. |
| 18 | `box_filter` | 350:45 `<<`->`>>` | equivalent | The other operand decides. |
| 19 | `box_filter` | 350:40 `+`->`-` | equivalent | `(last_full-1)<<16 < xe` always holds, so the other operand decides. |
| 20 | `box_filter` | 350:40 `+`->`*` | equivalent | `last_full<<16 < xe` always holds, so the other operand decides. |
| 21 | `box_filter` | 350:64 `<`->`<=` | equivalent | `last_full <= xb` always holds, so the first operand decides. |
| 22 | `quad_warp` | 394:25 `&&`->`\|\|` | equivalent | `extract` has already checked that the corners are finite, so `nw` and `nh` are finite and the finiteness clause is constant. |
| 23 | `quad_warp` | 394:44 `\|\|`->`&&` | equivalent | Finiteness is constant (#22). The size check is redundant: a quad with `nw < 2` or `nh < 2` gets a 1-pixel output side, which makes two `dst` corners coincide. `homography` then returns `None` and the warp errors anyway ("the quad is degenerate"). Both versions give `Err`; only the message differs. |
| 24 | `quad_warp` | 394:56 `\|\|`->`&&` | equivalent | Same as #23. |
| 25 | `quad_warp` | 394:50 `<`->`==` | equivalent | Same as #23. |
| 26 | `quad_warp` | 394:50 `<`->`<=` | equivalent | Same as #23 (`nw == 1.0` also gives a 1-pixel side). |
| 27 | `quad_warp` | 394:62 `<`->`==` | equivalent | Same as #23. |
| 28 | `quad_warp` | 394:62 `<`->`<=` | equivalent | Same as #23. |
| 29 | `quad_warp` | 398:33 `\|\|`->`&&` | equivalent | The weakened buffer re-check is already guaranteed by `check_out` (as #1). |
| 30 | `quad_warp` | 398:84 `+`->`-` | equivalent | As #2. |
| 31 | `quad_warp` | 398:71 `*`->`+` | equivalent | As #3. |
| 32 | `quad_warp` | 398:71 `*`->`/` | equivalent | As #4. |
| 33 | `quad_warp` | 440:63 `/`->`%` (`den % 2` rounding offset) | equivalent (below resolution) | Only the rounding offset of the 16.16 coordinate changes: truncate instead of round, at most 1/65536 px. The bilinear weights are Q8 (1/256 px), so this moves a sample by less than one weight step. Seeing it would need a coordinate that falls within 2^-16 px of a Q8 step boundary, which ties the test to the f64 rounding of one particular homography. No test is owed. |
| 34 | `quad_warp` | 440:63 `/`->`*` (`den * 2`) | equivalent (below resolution) | Adds exactly 2/65536 px to x. Same reasoning as #33. |
| 35 | `quad_warp` | 441:63 `/`->`%` | equivalent (below resolution) | As #33, for y. |
| 36 | `quad_warp` | 441:63 `/`->`*` | equivalent (below resolution) | As #34, for y. |
| 37 | `homography` | 487:32 `<`->`<=` | equivalent | The result differs only when the pivot's magnitude is exactly `1e-9` (a one-instant tie). Real pivots of a degenerate quad are 0 or close to it; those of a valid quad are many orders of magnitude larger. |
| 38 | `homography` | 504:21 `+`->`*` (`for c in r..8`) | equivalent | The extra term is `a[r][r] * h[r]`, and `h[r]` is still 0 at that point. It is written on the next line, and `h` starts all zeros. |

Device-only: none. Every line of the file is pure computation on caller-provided buffers.

## Notes for later work (not changed here)

- `sample_bilinear` returns 0 for a sample point exactly on the last column or row
  (`xi + 1 >= width` even when the fraction is 0). So a warp quad whose right or bottom corner sits
  exactly on pixel `w-1` / `h-1` gets a black last output column or row. That matches the
  function's conservative "all four neighbours or black" rule, and detected screen quads lie
  inside the frame. It was not changed, and no test pins that exact case: the new test samples
  half a pixel past the last centre.
- The new unit tests also run inside `tests/luma_region_cases.rs`, because that file includes the
  whole module with `#[path]`. They take about 20 ms.
