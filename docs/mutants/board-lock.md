# Mutation testing: src/board.rs and src/camera_lock.rs

Tool: cargo-mutants 27.1.0 (`$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants`), x86_64 host,
`CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_TARGET_DIR` under `$TMPDIR`. First
measurement of these two files; plan #545 never covered them.

Command (the two name filters need their own `--`, otherwise cargo rejects the
second one):

```
cargo-mutants mutants --file src/board.rs --file src/camera_lock.rs -j 2 \
  -C --bin=tailvision -- --bin tailvision -- board:: camera_lock::
```

Nothing ran on a board. Everything is host-only, and no production code
changed (no real fault was found).

## Totals

54 mutants in both runs.

| file | | caught | missed | unviable | timeout |
|---|---|---|---|---|---|
| src/board.rs | before | 11 | 6 | 5 | 2 |
| src/board.rs | after | 15 | 4 | 4 | 1 |
| src/camera_lock.rs | before | 21 | 0 | 9 | 0 |
| src/camera_lock.rs | after | 21 | 0 | 9 | 0 |

Before: 32 caught, 6 missed, 14 unviable, 2 timeouts. After: 36 caught,
4 missed, 13 unviable, 1 timeout. The unviable count differs by one
between the runs, which is a run-to-run difference in which mutants compile or
are generated, not a code change. The timeouts are the 20 s auto-timeout hit
under `-j 2` load: `ModelSource::describe` and `describe` -> `"xyzzy"` are
killed by `log_message`; re-run alone with `--timeout 120` both are caught. They
are caught, not gaps.

## Survivors

| function | mutation | class | verdict |
|---|---|---|---|
| `boot_dir` | body -> `""` | real gap, now caught | `boot_file_joins` only checked `starts_with(boot_dir())`, true for any string. New `boot_dir_is_a_boot_partition_path` asserts it is `/boot` or `/boot/firmware` and equals `boot_dir_in(current(), "/")`; `boot_file_joins` also asserts the exact join. |
| `boot_dir` | body -> `"xyzzy"` | real gap, now caught | same tests |
| `current` (84:12) | delete `!` in the `--version` check | real gap, not closed | Only a log line differs (info message emitted or suppressed for `--version`/`-V`). `current` is cached in a process-wide `OnceLock`, and `std::env::args()` is the test binary's, so a host test cannot drive or observe it. Closing it needs a seam, e.g. extracting `fn wants_version(args)` and a log capture. Left out of scope (no production change allowed here). |
| `current` (84:40) | `==` -> `!=` (`--version`) | real gap, not closed | same |
| `current` (84:55) | `\|\|` -> `&&` | real gap, not closed | same |
| `current` (84:60) | `==` -> `!=` (`-V`) | real gap, not closed | same |
| `ModelSource::describe`, `describe` | -> `"xyzzy"` | caught | timeouts were load; `log_message` kills both |

Unviable (do not compile, nothing to test): `Board::from_model_bytes`,
`Board::from_model`, `resolve` (two variants), `current` -> `Default::default()`
(`Board` has no `Default`); in camera_lock `CameraLock::st` (four `MutexGuard`
constructors), `busy_recording`, `still`, `try_record`, `record` -> `Ok(Default::default())`
or `Some(Default::default())`, and `status` -> `Default::default()`.

No survivor in `camera_lock.rs`: the existing tests (contention between
a still and a recording, queued stills, cancel/timeout clearing the
reservation, release on drop and panic, `remaining`/`utc_hms`) kill all 21
viable mutants. No lock test was added, so no new timing was introduced.

## Device-only

None. `/proc/device-tree/model` is only read inside `current()`'s closure;
`resolve` and `boot_dir_in` take the model and root as arguments and are fully
covered on the host.

## Failing-first evidence

`boot_dir_is_a_boot_partition_path` fails against both `boot_dir` mutants (they
were MISSED before, CAUGHT in the re-measure) and passes on the original code:
`cargo test --bin tailvision -- board:: camera_lock::` runs 25 tests, all ok.

## Follow-up: `wants_version` seam (board-version)

The four `current` version-log survivors are closed. **Production change made
for testability, no behaviour change:** the `--version`/`-V` check in
`current()` is extracted into `fn wants_version(args)` (generic over any
iterator of `AsRef<str>`), and `current()` now returns early with
`if wants_version(std::env::args())` instead of `if !…`, so no `!` is left in
`current` to mutate unseen. New tests `wants_version_detects_both_flags_in_any_position`
and `wants_version_rejects_other_args` cover present, absent, other flags
(`-v`, `--versions`, `-V1`) and position.

Re-measure (cargo-mutants 27.1.0, `--file src/board.rs`, scoped to `board::`):
25 mutants, 20 caught, 0 missed, 5 unviable, 0 timeouts. Nothing ran on a board.
