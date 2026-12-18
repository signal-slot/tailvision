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
