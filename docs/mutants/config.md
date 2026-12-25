# Mutation testing: src/config.rs

Owner: unowned (no open plan owns this file).

## Run

- Tool: cargo-mutants 27.1.0 (installed with `cargo install --locked cargo-mutants --root "$TMPDIR/tools"`), rustc stable x86_64-unknown-linux-gnu, host only.
- Command (from the repository root):

  ```
  cargo mutants --file src/config.rs --jobs 4 --timeout 300 --build-timeout 1200 --output "$TMPDIR/mout"
  ```

- Scoping: none. Every mutant ran against the full `cargo test` (unit tests in `src/` plus all of `tests/*.rs`, including `tests/pi_cli.rs`). Only `src/config.rs` was mutated.
- Wall time: 8 m 59 s (baseline: 41 s build + 116 s test; 4 jobs, 8 cores).
- Counts: 7 mutants found, 7 tested: **7 caught, 0 missed, 0 timeout, 0 unviable**.

## Mutants generated

cargo-mutants only generates function-body replacements, operator swaps and match-guard replacements. In this file that gives these 7, all caught:

| Line | Mutant | Result |
|---|---|---|
| 34:9 | `Store::load` -> `Ok(Default::default())` | caught |
| 37:23 | match guard `NotFound` check -> `false` | caught |
| 37:23 | match guard `NotFound` check -> `true` | caught |
| 37:32 | `==` -> `!=` in `Store::load` | caught |
| 43:9 | `Store::save` -> `Ok(())` | caught |
| 68:5 | `generate_key` -> `Ok(String::new())` | caught |
| 68:5 | `generate_key` -> `Ok("xyzzy".into())` | caught |

## Survivors

None. No MISSED or TIMEOUT mutants, so there are no real gaps and no equivalent mutants to classify, and no failing-test sketches are needed.

## Notes for the planner (not mutants, not actions)

- cargo-mutants does not mutate `Store::new`, the `Config` derives or the `.mode(0o600)` / `set_permissions` / `sync_all` / `rename` call sequence in `save`, because those are not whole-function bodies or operators it rewrites. The tests already cover the mode, stale-tmp and rename behaviour (`save_omits_none_fields_and_is_private`, `save_tightens_permissive_existing_files`, `save_replaces_a_stale_tmp_file`), so this is only a limit of the tool.
- A hand mutation would be needed to check that `sync_all` is required; it cannot be observed by a host test (durability across power loss), so it is untestable on the host rather than a gap.
- The suite takes about 2 minutes per mutant because the full `cargo test` runs for each one; for a 7-mutant file this was acceptable.

## Re-measured 2026-12-25 (plan #604, item config-gaps)

Tool: cargo-mutants 27.1.0, host only, nothing ran on a board. Command: `cargo-mutants mutants --file src/config.rs -j 1 --timeout 120 -- --bin tailvision config::` with `CARGO_PROFILE_DEV_DEBUG=0` (an earlier `-j 2` run with the auto 20 s timeout was used for the first measurement). The file has grown since the first run (sanitize, size cap, `check_camera`), so the tip generates 27 mutants, not 7; this section matches survivors by function.

| | found | caught | missed | timeout | unviable |
|---|---|---|---|---|---|
| Before (tip, `-j 2`) | 27 | 19 | 4 | 2 | 2 |
| After (tests added) | 27 | 25 | 0 | 0 | 2 |

Verdicts for every non-caught mutant:

| Function | Mutant | Before | Verdict |
|---|---|---|---|
| `Config::sanitize` (awb_gains) | delete `!` on `!r.is_finite()` | missed | caught now by `non_finite_awb_gain_in_either_channel_is_dropped` |
| `Config::sanitize` (awb_gains) | `\|\|` -> `&&` | missed | caught now by the same test (`[1e39,2.0]`, `[1.5,1e39]`) |
| `Store::load` | `MAX_CONFIG_BYTES + 1` -> `* 1` | missed | caught now by `file_one_byte_over_the_cap_is_rejected_even_when_the_prefix_is_valid` (valid JSON padded with whitespace to 65537 bytes) |
| `Store::load` | `>` -> `==` in the size check | missed | caught now by the same test |
| `MAX_CONFIG_BYTES` | `64 * 1024` -> `64 + 1024` | timeout | caught now by `the_cap_is_64_kib` (it was missed at `-j 1` before that test: the other cap tests are written in terms of the constant, so they move with the mutation) |
| `check_camera` | body -> `Ok("")` | timeout | caught: the timeout was load noise at `-j 2` with the 20 s auto timeout; at `-j 1` the existing `check_camera_accepts_the_three_documented_values` catches it |
| `Store::load` | match guard NotFound -> `true` | missed in the `-j 1` run before the new test (the `-j 2` run did not list it as missed) | caught now by `open_errors_other_than_not_found_are_read_errors` (state dir is a regular file, so open gives ENOTDIR) |
| `MAX_CONFIG_BYTES` | `*` -> `/` | unviable | unviable (cargo-mutants reports it does not build; not a test gap) |
| `Store::load` | `>` -> `<` | unviable | unviable (does not build; not a test gap) |

Production code: unchanged. No fault found; no seam needed. Only tests were added in `src/config.rs`.

Device-only / equivalent: none. The `sync_all` durability note above still stands (untestable on the host).
