# Mutation testing: src/record_headers.rs, src/record_meta.rs, src/record_preflight.rs

Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`), x86_64 host. First measurement of these
three files (plan #545 never measured them). Nothing ran on a board: every test is a host test.

Command (run from the repository root; `CARGO_TARGET_DIR` under `$TMPDIR`):

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=$TMPDIR/tgt \
  $CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants \
  --file src/record_headers.rs --file src/record_meta.rs --file src/record_preflight.rs \
  -j 2 -C --bin=tailvision --timeout 300 \
  -- --bin tailvision -- record_headers:: record_meta:: record_preflight::
```

Notes on the command:

- The `--` before the three filters is required. Without it `cargo test` rejects the
  second filter (`unexpected argument 'record_meta::'`) and cargo-mutants reports
  "cargo test failed in an unmutated tree".
- `--timeout 300` is needed. The auto-set timeout was 20 s (the unmutated test run is
  under 1 s), but the `write_atomic` tests `fsync` and took 15-25 s on this shared disk.
  With the auto timeout, 49 of 62 mutants came back as false `TIMEOUT`s.
- `-j 2` runs gave **unreliable single results in both directions**. Mutant
  `record_preflight.rs:53:19 < -> >` was reported missed in two `-j 2` batches and
  caught in every isolated `-j 1` run; `76:19 < -> <=` was reported caught in a batch and
  missed in isolation (it is equivalent, below). So the table below uses `-j 1` reruns
  of each batch survivor (`--re 'record_preflight.rs:(53:19|66:|76:19|107:5|110:54|118:53|127:44)'`)
  and a full `-j 1` run of `record_headers.rs` + `record_meta.rs`. Treat batch results of
  this file set as indicative only.

## Totals

Mutants generated: 62. The unviable ones are the same before and after.

| file | mutants | before: caught / missed / unviable | after: caught / missed / unviable |
|---|---|---|---|
| `src/record_headers.rs` | 17 | 16 / 0 / 1 | 16 / 0 / 1 |
| `src/record_meta.rs` | 10 | 8 / 0 / 2 | 8 / 0 / 2 |
| `src/record_preflight.rs` | 35 | 26 / 7 / 2 | 31 / 2 / 2 |
| **total** | **62** | **50 / 7 / 5** | **55 / 2 / 5** |

"Before" is the tree at 41bfa94 (the batch run reported 11 missed in `record_preflight.rs`;
the `-j 1` rerun confirms 7 of them, see above). `record_headers.rs` and `record_meta.rs`
had no survivor before; their added tests are boundary and error-path pins, not gap kills
(see "Added tests"). The "before" figures for those two files are from the `-j 2` batch.

No timeouts.

Unviable (do not compile, no `Default`): `hv -> HeaderValue` with `Default::default()`;
`RecordMeta::capped` and `RecordMeta::read` with `Default::default()`;
`check` and `check_with` with `Ok(Default::default())` (`Preflight` has no `Default`).

## Verdict per survivor (before)

| function | mutation | class | reason / killing test |
|---|---|---|---|
| `check_with` (53:19) | `<` -> `<=` in `free_bytes < expected_bytes` | equivalent | Differs only when the free space equals the expected size to the byte. Free space of a real mount cannot be pinned, and `statvfs` is not injectable. Still missed after. |
| `check_with` (66:30) | `<` -> `<=` in `avail < min_mem_available` | **real gap**, killed | `mem_available_exactly_at_minimum_is_allowed`: meminfo is an injectable file, so MemAvailable == minimum must pass and minimum + 1 byte must fail. |
| `check_with` (76:19) | `<` -> `<=` in `free_bytes < expected*2` | equivalent | Same as 53:19: needs free == 2 x expected exactly. Still missed after. |
| `fs_info` (110:54) | `!= 0` -> `== 0` after `statvfs` | **real gap**, killed | The old tests skipped (via `real_disk_dir`) when `fs_info` failed, so an always-failing `fs_info` looked like "no real disk". `fs_info_reports_magic_and_free_space_of_a_real_mount` unwraps `fs_info("/")` unconditionally. |
| `fs_info` (118:53) | `!= 0` -> `== 0` after `statfs` | **real gap**, killed | Same test. |
| `fs_info` (127:44) | `&` -> `\|` in the magic mask | **real gap**, killed | Same test: `f_type` must not be `0xffffffff`, and `/dev/shm` must report `TMPFS_MAGIC` when `/proc/mounts` says it is tmpfs. |
| `fs_info` (127:44) | `&` -> `^` in the magic mask | **real gap**, killed on hosts with tmpfs `/dev/shm` or ext4 `/` | Same test checks `TMPFS_MAGIC` for `/dev/shm` and `0xEF53` for an ext4 `/`; on a host with neither mount type that part is skipped (host-dependent, noted). |

The `fs_info -> Ok((1, 1))` mutant was missed in one `-j 2` batch and caught in isolation
(`fs_info` free-space/magic assertions and `check_with` messages depend on real values).
It is caught after.

## Added tests (all in each module's own `#[cfg(test)] mod tests`)

Each was checked against the mutants above (and the original code passes them):

- `record_headers.rs`: `safe_id_keeps_allowed_chars_and_caps_at_64` (64-char cap
  boundary, `_`/`-` kept), `num_rejects_negative_and_non_finite`, `safe_url_drops_unsafe_chars`,
  `resolution_and_negative_headers` (resolution header, negative fps/duration, link dropped
  when the URL sanitises to empty).
- `record_meta.rs`: `exactly_max_events_is_not_capped` (200 events: no note; 201: note text
  and head kept), `write_without_file_name_or_dir_fails_cleanly`, `read_rejects_garbage_and_missing`,
  `sidecar_replaces_any_extension`.
- `record_preflight.rs`: `mem_available_exactly_at_minimum_is_allowed`,
  `unreadable_meminfo_warns_and_reports_free_space`, `low_disk_warning_text_and_threshold`
  (margins of free/8 around the 2x line, exact message), `mem_available_parsing_edges`,
  `expected_bytes_rounding`, `fs_info_rejects_interior_nul`,
  `fs_info_reports_magic_and_free_space_of_a_real_mount`, `fs_info_on_missing_dir_names_the_dir`.

I did not run each new test against each mutant by hand beyond the cargo-mutants runs
above; the "killed" verdicts are cargo-mutants' own (the failing test names are in its
per-mutant logs). The pre-existing tests already had no failing-first gap in
`record_headers.rs` / `record_meta.rs`.

## Remaining survivors (after)

Both are equivalent (`53:19 <=` and `76:19 <=` in `check_with`, see the table).

## Production code

No production code changed. No test exposed a real fault.

## Notes for others

- `real_disk_dir()` in the preflight tests silently skips the disk tests when the working
  directory is on tmpfs. On such a host the preflight survivors above would come back; the
  tests that must not skip (`fs_info_reports_magic_and_free_space_of_a_real_mount`,
  `fs_info_on_missing_dir_names_the_dir`) use `/` and a missing path instead.
- `write_atomic` tests are slow under disk contention (`sync_all`); keep
  `--timeout 300` when measuring.
