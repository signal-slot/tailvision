# Mutation testing: src/encode_params.rs and src/exposure_plan.rs

First measurement of these two modules (plan #545 never covered them).
Tool: cargo-mutants 27.1.0, x86_64 host. Nothing ran on a board.

Command (the whole item, as given):

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=$TMPDIR/tt0 \
$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants --file src/encode_params.rs \
  --file src/exposure_plan.rs -j 1 --shard K/4 -C --bin=tailvision \
  -- --bin tailvision -- encode_params:: exposure_plan::
```

Notes on how it was run:

- The test filters must come after a second `--`; with a single `--`
  cargo-mutants' baseline fails with `unexpected argument 'exposure_plan::'`.
- A first run with `-j 2` and one shared `CARGO_TARGET_DIR` was **discarded**:
  the jobs blocked on each other's build-directory lock, 9 mutants "timed
  out" and some survivors were false (a mutant was tested against another
  job's build, "Finished in 0.09s"). The numbers below come from four
  sequential shards (`--shard 0/4` … `3/4`, `-j 1`), one target dir.
  Each `-j` job needs its own `CARGO_TARGET_DIR`.

## Totals

| file | | mutants | caught | missed | unviable | timeout |
|---|---|---|---|---|---|
| src/encode_params.rs | before | 48 | 41 | 6 | 1 | 0 |
| src/encode_params.rs | after | 48 | 46 | 1 | 1 | 0 |
| src/exposure_plan.rs | before | 44 | 34 | 9 | 1 | 0 |
| src/exposure_plan.rs | after | 44 | 43 | 0 | 1 | 0 |

Unviable: `choose -> Default::default()` and `full_frame -> Default::default()`
(`EncodeParams`/`ExposurePlan` do not implement `Default`).

## Survivors (line numbers are of the file before the new tests; tests were
only appended, so they did not move)

| line | function | mutation | verdict | test / reason |
|---|---|---|---|---|
| encode_params 87:39, 87:52 (3 mutants) | `choose` | `/`→`*`, `*`→`+`, `*`→`/` in `need = bitrate / 8.0 * secs * OVERHEAD` | caught after | `free_space_threshold_is_exact`: 2 Mbit/s for 10 s needs exactly 2 625 000 B; 2 624 999 reduces, 2 625 001 does not, 1 312 500 gives 1 Mbit/s. |
| encode_params 88:17 | `choose` | `need > free` → `>=` | caught after | same test: free == need must not reduce (no "reduced" note). |
| encode_params 111:9 | `rpicam_vid_args` | delete arm `"4.1"` | caught after | `rpicam_level_4_1_is_kept` (`choose` never yields 4.1 for rpicam, so the params are built by hand). |
| encode_params 113:28 | `rpicam_vid_args` | `level_rank(l) > level_rank("4.2")` → `>=` | **equivalent** | Level `"4.2"` is taken by the earlier `"4.2"` arm, so the guard is never evaluated with rank equal to 4.2's; for every other level `>=` and `>` agree. |
| exposure_plan 52:34 | `full_frame` | `is_finite() && fps > 0` → `||` | caught after | `invalid_fps_falls_back_to_30` (inf, -5). |
| exposure_plan 52:41 | `full_frame` | `fps > 0.0` → `>=` | caught after | same test (fps 0.0 must give 30 and a warning). |
| exposure_plan 70:37 | `full_frame` | `current_exposure_us > 0` → `>=` | caught after | `current_gain_or_exposure_unusable_gives_no_gain` (exposure 0, gain 2.0). |
| exposure_plan 70:41 | `full_frame` | first `&&` → `||` | caught after | same test (exposure 0, gain finite). |
| exposure_plan 70:69 | `full_frame` | second `&&` → `||` | caught after | same test (gain inf with exposure > 0). |
| exposure_plan 70:85 | `full_frame` | `current_gain > 0.0` → `>=` | caught after | same test (gain 0.0 with exposure > 0). |
| exposure_plan 75:21 | `full_frame` | `exposure < current_exposure_us` → `<=` | caught after | `unchanged_exposure_leaves_gain_alone` (equal exposure: no "gain raised" note). |
| exposure_plan 80:19 | `full_frame` | `scaled > MAX_GAIN` → `>=` | caught after | `gain_exactly_at_the_cap_or_the_floor_is_not_clamped` (gain exactly 16: no warning). |
| exposure_plan 86:26 | `full_frame` | `scaled < 1.0` → `<=` | caught after | same test (gain exactly 1.0: no warning). |

Each new test passes on the original code (`cargo test --bin tailvision --
encode_params:: exposure_plan::`: 20 passed) and kills its mutant, shown by the
re-measurement above (the 13 mutants it caught were the ones that survived
before).

## Production code

Unchanged. No test exposed a fault.

## Checks

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and release
builds for `arm-unknown-linux-musleabihf` and `riscv64gc-unknown-linux-musl`
pass. Nothing was run on a board.
