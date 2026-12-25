# Mutation testing: src/record/cvi.rs and src/record/keep.rs

First cargo-mutants measurement of these two files (plan #545 never measured them), plus the
tests that close every host-observable gap. **Nothing ran on a board** (no Pi, LicheeRV or
`cvi-still`; the host only). No production code changed: every gap was a missing test, no test
exposed a fault.

## Command

cargo-mutants 27.1.0, x86_64 host, debug profile. Each file was run on its own with its own
`CARGO_TARGET_DIR` (two jobs at once, `-j 1` each, `tests/lichee_init.rs` not involved):

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR="$TMPDIR/tgt_<file>" \
  "$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants" mutants --file src/record/<file>.rs \
  -j 1 -C --bin=tailvision -o "$TMPDIR/m_<file>" -- --bin tailvision record::
```

(`<file>` = `cvi`, `keep`; the task's single `--file ... --file ... -j 2` form was run first
with one shared target dir and gave false survivors, because the two workers overwrote each
other's mutated builds — keep.rs survivors that a manual run killed. Use a target dir per job.)
Test scope `record::` (49 tests before, 59 after). A timeout counts as caught (hang).

## Totals

| file | mutants | | caught | timeout | unviable | missed |
|---|---|---|---|---|---|
| cvi.rs  | 27 | before | 16 | 2 | 4 | 5 |
| cvi.rs  | 27 | after  | 20 | 3 | 4 | 0 |
| keep.rs | 69 | before | 55 | 1 | 1 | 12 |
| keep.rs | 69 | after  | 67 | 1 | 1 | 0 |

Before: 17 survivors; after: 0 (the 3 + 1 + ... timeouts are hangs, caught). Unviable (not
survivors): cvi `next_event -> Ok(Some(Default::default()))`, `event -> Ok(Default::default())`,
`fast_mode -> Some(Default::default())`, `run -> Ok(Default::default())`; keep
`get -> Some(Box::leak(..))` (the `Frame`/`RunEnd`/`FastMode` types have no `Default`).

## Verdicts per survivor (all 17 were real gaps a host test can see)

| function | mutant(s) | verdict | killed by |
|---|---|---|---|
| `Cvi::name` (Recorder) | `-> ""`, `-> "xyzzy"` | caught after | `record_cvi_names_its_program` |
| `Tvr1Reader::next_event` | Interrupted guard `== -> !=`, guard `-> false` | caught after | `record_tvr1_retries_an_interrupted_read` |
| `Tvr1Reader::next_event` | Interrupted guard `-> true` (retries hard errors forever) | caught after, by hang/timeout | `record_tvr1_reports_a_failed_read` |
| `step` | `\|\| -> &&` (two), `/ -> *` | caught after | `step_*` tests (value 4.5, empty, short, shape) |
| `luma` | `* -> +` (w*h) | caught after | `step_reads_only_w_times_h_pixels` |
| `FrameKeep::push` | `+ -> -`, `+ -> *` in per-window estimate | caught after | `the_window_count_follows_the_picture_size` (65000-px pictures: 3 windows, not 4) |
| `FrameKeep::push` | `prio > 0.0` `> -> >=` | caught after | `a_still_scene_keeps_nothing` |
| `FrameKeep::candidate` | merge limit `< -> <=` | caught after | `windows_that_would_grow_past_the_span_stay_apart` |
| `FrameKeep::kept` | `-> (0,0)/(0,1)/(1,0)/(1,1)` | caught after | `kept_counts_frames_and_their_pixels` |
| `step` | `-> Some(-1.0)`, `!= -> ==` | caught after | first run only false survivors (shared target dir); killed by the same tests, and by the old ones in the clean run |

Timeouts (caught by hang, both before and after): cvi `next_event` `n == 0 -> !=` and the
`e.kind()`/`pos == len` `== -> !=` at line 82; keep `push` `> -> <` (line 118).

Device-only: none among the survivors. `Cvi::run` (spawns `cvi-still`, covered by the
`record::tests` fake `fake_cvi_still`) had only an unviable mutant; the real camera path was not
measured and nothing here says anything about LicheeRV behaviour.

## Notes

- Each new test fails against its mutant (the mutant run above shows them caught after,
  missed before) and passes on the original: `cargo test --bin tailvision -- record::` 59 ok.
- The tests are pure in-memory readers; no child process, so no deadline concerns. The one
  hang-based kill (`Interrupted` guard `-> true`) relies on cargo-mutants' timeout, not the test.
