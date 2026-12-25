# Mutation testing: src/record_caps.rs and src/record_params.rs

First measurement of both files (plan #545 never covered them). Tool:
cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`), x86_64 host.

Command (`CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_TARGET_DIR` unset, scratch copies under `$TMPDIR`):

```
cargo-mutants mutants --file src/record_caps.rs --file src/record_params.rs \
  -j 2 -C --bin=tailvision -- --bin tailvision -- record_caps:: record_params::
```

The test filters go after the second `--` because `cargo test` accepts one
positional filter before it. A first run with a shared `CARGO_TARGET_DIR`
under `-j 2` gave 21 false timeouts ("Blocking waiting for file lock on
build directory"); its numbers are discarded. Leave `CARGO_TARGET_DIR` unset
so each job builds in its own scratch copy.

Nothing ran on a board. Everything is host-only: the encoder checks use a
fake root directory in the test.

## Totals

| file | generated | caught before | missed before | unviable | caught after | missed after |
|---|---|---|---|---|---|---|
| src/record_caps.rs | 33 | 20 | 9 | 4 | 27 | 2 |
| src/record_params.rs | 51 | 37 | 11 | 3 | 48 | 0 |
| total | 84 | 57 | 20 | 7 | 75 | 2 |

No timeouts in the valid runs. Before: 20 missed; after: 2 missed, both equivalent.

Unviable (do not compile): `modes`, `select_mode`, `route_for`, `route_for_with` ->
`Default::default()` variants (`Route`, `Selected` have no `Default`);
`RecordParams::validate`, `clamp_fps` -> `Default::default()`; `&&` -> `||`
in `validate` line 132 (let-chain).

## Verdicts for the 20 survivors of the first clean run

"Killed by" names the new test. Each was verified by re-running cargo-mutants
on the new tests: all of the "real gap" rows are caught after.

| line | function | mutation | class | killed by / reason |
|---|---|---|---|---|
| 53:9 | `SensorMode::frame_interval_ms` | body -> `1.0` | real gap | `frame_interval_is_one_second_over_max_fps` (the old test only checked `> 0`) |
| 53:16 | `SensorMode::frame_interval_ms` | `/` -> `%` | real gap | same |
| 53:16 | `SensorMode::frame_interval_ms` | `/` -> `*` | real gap | same |
| 155:48 | `select_mode` | `*` -> `+` in `area` | equivalent | `max_by_key` picks the last maximum. Both mode tables are sorted by ascending area, so the largest area is always the last candidate; `w+h` keeps the same order. Cannot be told apart through the public tables. |
| 155:48 | `select_mode` | `*` -> `/` in `area` | equivalent | All modes are 16:9, so `w/h` is equal for every mode; ties go to the last element, which is the largest (same reason). |
| 186:27 | `select_mode` | `>` -> `>=` in `fps_clamped` | real gap | `fps_equal_to_the_mode_maximum_is_not_clamped` (56 fps on a 56 fps mode is not clamped) |
| 278:5 | `hw_encoder_present` | body -> `true` | real gap | `pi_encoder_is_found_by_sysfs_name_or_video11`, `lichee_encoder_is_any_known_vendor_node`, `unknown_board_has_no_encoder_even_with_every_node` (fake root tree) |
| 278:5 | `hw_encoder_present` | body -> `false` | real gap | same |
| 288:19 | `hw_encoder_present` | `\|\|` -> `&&` | real gap | `pi_encoder_is_found_by_sysfs_name_or_video11` (encoder by sysfs name alone, and by `dev/video11` alone) |
| 132:49 | `RecordParams::validate` | `>` -> `==` | real gap | `fps_bounds` (241 fps is rejected, 0.5 over the maximum) |
| 132:49 | `RecordParams::validate` | `>` -> `>=` | real gap | `fps_bounds` (exactly 240 fps is accepted) |
| 148:48 | `RecordParams::validate` | `\|\|` -> `&&` | real gap | `region_values_must_be_finite_and_non_negative` (negative finite and infinite corners) |
| 148:54 | `RecordParams::validate` | `<` -> `==` | real gap | same (-0.5 rejected) |
| 148:54 | `RecordParams::validate` | `<` -> `<=` | real gap | same (0.0 accepted) |
| 160:19 | `RecordParams::validate` | `>` -> `>=` | real gap | `stills_boundary` (12 accepted, 13 rejected) |
| 192:35 | `clamp_fps` | `&&` -> `\|\|` | real gap | `clamp_fps_ignores_unusable_modes` (NaN / infinite / negative modes dropped) |
| 192:41 | `clamp_fps` | `>` -> `>=` | real gap | same (a 0 fps mode is not a mode) |
| 204:20 | `clamp_fps` | `<` -> `==` | real gap | `clamp_fps_tolerance_between_close_modes` (request just below the slowest mode) |
| 204:20 | `clamp_fps` | `<` -> `<=` | real gap | same (request equal to the slowest mode, with a mode 0.0005 above it) |
| 213:36 | `clamp_fps` | `>` -> `>=` | real gap | `clamp_fps_note_threshold_is_strict` (difference of exactly 1e-3 gives no note) |

The `204:20 <`/`==`/`<=` cases only matter when two modes are within 1e-3 of
each other, which no real board has. They are killed with a synthetic mode
list, so they are real gaps in the logic but with no effect on a shipped table.

## Production code

Unchanged. No test exposed a fault.

## Gate

`cargo test --bin tailvision -- record_caps:: record_params::` 29 passed;
`cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` clean;
`cargo build --release` for `arm-unknown-linux-musleabihf` and
`riscv64gc-unknown-linux-musl` both build.
