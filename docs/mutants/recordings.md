# Mutation testing: src/recordings.rs

First measurement of this module (plan #545 did not cover it). Tool:
cargo-mutants 27.1.0 (`$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants`), x86_64 host.
**Nothing ran on a board.** Everything is host-only (temp directories under the
test's own scratch path).

Command (run from the repository root, once on the tip before the new tests
and once with them):

```
CARGO_PROFILE_DEV_DEBUG=0 cargo-mutants mutants --file src/recordings.rs \
  -j 1 --timeout 120 -C --bin=tailvision -- --bin tailvision recordings::
```

The test run is narrowed to the `recordings::` unit tests of the binary.
`CARGO_TARGET_DIR` was deliberately **not** set: cargo-mutants copies the tree
per job and each copy needs its own `target/`. A first pair of `-j 2` runs with
one shared `CARGO_TARGET_DIR` let the two jobs overwrite each other's binaries
and gave wrong catches and misses, so those numbers were thrown away (the
default 20 s test timeout also counts the per-mutant build, so `--timeout 120`
is needed). Before and after were run at `-j 1` each, side by side.

## Totals (173 mutants)

| | before | after |
|---|---|---|
| caught | 138 | 166 |
| timeout (infinite loop, counted as caught) | 1 | 1 |
| missed | 30 | 2 |
| unviable (do not compile) | 4 | 4 |

Unviable: `From<io::Error> for Error` -> `Default::default()`, `Store::root` ->
`Box::leak(Default::default())`, `Store::allocate` -> `Ok(Default::default())`
and `Store::list` -> `Ok(vec![Default::default()])` (`Error`, `Path`,
`Allocation` and `Recording` have no `Default`).

Timeout: `Store::stem_exists` -> `true` makes `allocate` loop forever, so every
test that allocates hangs; caught by the timeout, before and after. The new
`stem_exists_matches_whole_stem_only` also fails it directly.

No production code changed. No test exposed a fault.

## Verdicts

Line numbers are from the tip before the new tests (production lines did not
move; the tests were only appended).

| function | mutation(s) | before | verdict |
|---|---|---|---|
| consts (38, 40) | `*` -> `+` / `/` in `DEFAULT_MAX_BYTES`, `DEFAULT_MIN_FREE` (8) | missed | real gap, caught by `defaults_are_the_documented_sizes` |
| `Store::free_bytes` | `Ok(1)` | missed | real gap, caught by `free_bytes_is_real_and_fails_on_missing_dir` (asserts > 1 MB) |
| `Store::allocate` | `%` -> `/`, `%` -> `+` on the counter (166) | missed | real gap, caught by `allocate_stem_shape_and_counter_wrap` (counter is the value mod 10000, four digits) |
| `Store::allocate` | guard `kind() == AlreadyExists` -> `true`, `==` -> `!=` (185) | missed | real gap, caught by `allocate_reports_a_non_collision_error_instead_of_looping` (read-only root: must return `PermissionDenied`, not spin; skips itself when run as root) |
| `Store::allocate` | `<` -> `<=` in `free < min_free` (157) | missed | device-only: it differs only when free space equals `min_free` to the byte. That needs a filesystem of controlled size (root-mounted tmpfs); free space on a real volume moves between the two calls. |
| `Store::allocate` | guard `kind() == AlreadyExists` -> `false` (185) | missed | equivalent on a host: the arm is reached only if `create_new` finds the file after `stem_exists` found nothing, a race with another writer. Single-threaded it never fires; the arm after it returns `Err` instead of retrying, which a test cannot observe without a second process creating the exact stem in that window. |
| `Store::stem_exists` | `false` (192) | missed | real gap, caught by `stem_exists_matches_whole_stem_only` |
| `Store::stem_exists` | `true` | timeout | caught (infinite loop in `allocate`) |
| `Store::list` | guard `kind() == NotFound` -> `true` / `false`, `==` -> `!=` (206) | missed | real gap, caught by `list_missing_root_is_empty_but_other_errors_surface` (missing root is empty, a file as root is `Err`) |
| `Store::enforce_retention_keeping` | `Ok(vec![])`, `Ok(vec![""])`, `Ok(vec!["xyzzy"])` (261) | missed | real gap, caught by `trim_keeping_does_not_delete_keep_even_if_oldest` (asserts the returned stems) |
| `Store::trim` | `total > max_bytes` -> `>=` (279:60) | missed | real gap, caught by `trim_boundaries_are_inclusive` (total == max_bytes keeps all) |
| `Store::trim` | `total -= r.bytes` -> `+=`, `/=` (285) | missed | real gap, caught by `trim_tracks_the_running_total_and_count` (stops after exactly 3 of 6) |
| `Allocation::extra_part_path` | `\|\|` -> `&&` (335) | missed | real gap, caught by `allocation_accessors_and_extra_paths` (`a.part` rejected) |
| `utc_stamp` | `-` -> `+` / `/` (427:48), `+` -> `-` (427:33), `+` -> `-` / `*` (431:29) | missed | real gap (only matter on the last day of a 400-year era, century years and Jan/Feb), caught by `utc_stamp_matches_a_day_by_day_calendar` (every day 1970..=2400 against a walked calendar) |
| `From<io::Error> for Error`, `Store::root`, `Store::allocate`, `Store::list` | `Default::default()` bodies | unviable | unviable |

The other 130 or so mutants were caught by the existing tests plus the new
ones (`open_counts_only_removed_part_files`, `open_keeps_non_part_files_and_non_files`,
`list_skips_invalid_names_that_are_not_part_files`, `list_orders_and_sums_multiple_files`,
`trim_either_limit_alone_deletes`, `lookup_returns_the_store_path`,
`finish_returns_final_names_mp4_first_and_renames_all`,
`finish_error_names_the_missing_mp4`, `error_display_texts`).

## Notes for later work

- `allocate_stem_shape_and_counter_wrap` raises the shared `COUNTER` with
  `fetch_max(25_000)`, never down and never across a wrap to `0000`, because
  other tests rely on stems sorting by creation order within one second.
- The remaining miss that a test could kill (`AlreadyExists` -> `false`) needs
  an injectable file-creation step; that seam was not added (no production
  change was warranted).
