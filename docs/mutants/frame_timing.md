# Mutation testing: src/frame_timing.rs

Tool: cargo-mutants 27.1.0 (`cargo install cargo-mutants --version 27.1.0 --locked --root "$CONNECTED_DEPS_DIR/cm"`), x86_64 host.
Nothing ran on a board: host-only, no device was touched.

## How it was measured

`src/frame_timing.rs` is **not a module of the `tailvision` binary**. Only
`tests/frame_timing_cases.rs` includes it, through `#[path]`, so cargo-mutants
found 0 mutants with `--file src/frame_timing.rs` on the repo as it is. The
measurement used a scratch copy of the tree with one added line in
`src/main.rs` (`#[allow(dead_code)] mod frame_timing;`). That line is not part
of this change, and no production code changed.

Command, run in the scratch copy with `CARGO_PROFILE_DEV_DEBUG=0` and
`CARGO_TARGET_DIR` unset:

```
cargo-mutants mutants --file src/frame_timing.rs -j 2 -C --bin=tailvision -- --bin tailvision frame_timing::
```

Leave `CARGO_TARGET_DIR` unset with `-j 2`. A shared target dir made the two
jobs wait on cargo's build-dir lock and ended as 20 s TIMEOUTs. A first run
that did so was discarded. Without it, cargo-mutants builds each job in its
own scratch tree.

The scope `frame_timing::` runs only the inline `#[cfg(test)] mod tests` of
`src/frame_timing.rs`. The 18 tests in `tests/frame_timing_cases.rs` do not
run, so a mutant only they catch shows as missed here. The new tests are
inline anyway, so "missed" below means "not caught by the inline module".
The integration file was not re-measured.

## Totals

| | before (HEAD, 10 inline tests) | after (+12 inline tests) |
|---|---|---|
| mutants generated | 128 | 128 |
| caught | 92 | 120 |
| missed | 30 | 2 |
| unviable (do not compile) | 6 | 6 |
| timeouts | 0 | 0 |

Unviable: `analyze`, `analyze_with_expected_interval`, `display_frame_seen` and
`display_frame_seen_with_default_refresh` -> `Default::default()` (the report
types do not implement `Default`); `>` -> `<` at 191:30 (`gap_us as f64 < ..`
parses as a generic); delete match arm at 219:9 (non-exhaustive match).

## Verdict per survivor

Line numbers are those of HEAD. Production lines are unchanged by this item.
Every "real gap" is missed before and caught after; the new test is named.

| function | line:col | mutation | verdict | test / reason |
|---|---|---|---|---|
| `analyze_with_expected_interval` | 144:67 | `e > 0` -> `==`, `<`, `>=` | real gap | `expected_interval_zero_is_ignored_and_a_positive_one_is_kept` |
| `analyze_with_expected_interval` | 165:45 | span `-` -> `+` | real gap | `nominal_interval_and_fps_are_exact_for_a_late_starting_stream` (stream starts at 5 ms, exact 100 fps) |
| `analyze_with_expected_interval` | 166:17 | `span > 0` -> `>=` | equivalent | The timestamps are deduplicated, so two or more of them always span more than 0. The `else` branch is a guard only. |
| `analyze_with_expected_interval` | 176:22 | guard `!diffs.is_empty()` -> `true` | equivalent | `nominal` is `Some` only when `diffs` is non-empty, so the guard cannot differ. (`false` and delete `!` are caught.) |
| `analyze_with_expected_interval` | 191:30 | gap `>` -> `>=` | real gap | `a_gap_of_exactly_gap_factor_is_not_a_drop` (15 ms against a 10 ms nominal, then 15.001 ms) |
| `analyze_with_expected_interval` | 220:25 | `1e6 / reference` -> `%` | real gap | `may_miss_follows_the_real_frame_interval_not_a_remainder` (600 ms interval at half coverage) |
| `build_sentence` | 372:23 | `\|\|` -> `&&` | real gap | `build_sentence_says_too_few_below_two_frames_only` (calls the private fn directly: `analyze` cannot reach count < 2 with `nominal` `Some`) |
| `build_sentence` | 372:38 | `<` -> `<=`, `==` | real gap | same test (counts 0, 1 and 2) |
| `build_sentence` | 399:40 | `cov < COVERAGE_FLOOR` -> `<=` | real gap | `coverage_exactly_at_the_floor_is_not_warned_about` (9 ms of 10 ms is exactly 0.9) |
| `build_sentence` | 407:27, 407:42 | `dropped_frames > 0` guard -> `false`, `>` -> `<` | real gap | `exposure_sentence_differs_with_and_without_dropped_frames` |
| `display_frame_seen` | 311:20 | guard -> `true` | real gap | `display_frame_seen_ignores_unusable_coverage_values` (NaN, ±inf, negative are assumed, not measured) |
| `display_frame_seen` | 311:34 | `&&` -> `\|\|` | real gap | same test (-0.5 is finite) |
| `median_u64` | 431:21 | `%` -> `+`, `/` | real gap | `median_u64_handles_odd_even_and_empty` |
| `median_f64` | 441:16, 441:20, 442:19, 444:24, 444:41 | `%`, `==`, `/`, `-` mutations | real gap | `median_f64_handles_odd_and_even` (1, 3, 4 and 6 elements) |
| `percentile_nearest_rank` | 453:19 | `q * n` -> `+`, `/` | real gap | `percentile_nearest_rank_picks_ceil_q_n` (20 values, q 0.95 -> 19.0) |
| `percentile_nearest_rank` | 454:52 | `len - 1` -> `+`, `/` | real gap | same test (q 1.5 clamps to the last element) |
| `analyze` / `analyze_with_expected_interval` / `display_frame_seen` / `display_frame_seen_with_default_refresh` | 125, 143, 310, 360 | body -> `Default::default()` | unviable | no `Default` impl |
| `analyze_with_expected_interval` | 191:30, 219:9 | `>` -> `<`; delete match arm | unviable | does not parse / non-exhaustive match |

No device-only survivors: the module is pure arithmetic with no I/O.

## Production code

None changed. No test exposed a fault in `src/frame_timing.rs`. The new tests
call the private `build_sentence`, `median_u64`, `median_f64` and
`percentile_nearest_rank` directly, as `mod tests` can through `use super::*`.

## Notes for others

- The module is reachable by cargo-mutants only from a bin or lib target, so
  anyone re-measuring it needs the scratch `mod frame_timing;` above, or a
  `--test frame_timing_cases` scope with a lib target that includes it.
- The new tests also run in `tests/frame_timing_cases.rs`
  (`cargo test --test frame_timing_cases`: 40 pass), since it includes the file.
  `cargo test --bin tailvision -- frame_timing::` matches 0 tests in the repo as
  it is, because the bin does not include the module.
