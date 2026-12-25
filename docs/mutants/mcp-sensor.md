# Mutation testing: src/mcp_content.rs and src/sensor_modes.rs

First measurement (plan #545 never covered these two). Tool: cargo-mutants 27.1.0, x86_64 host. Nothing ran on a board.

Command (run with `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_TARGET_DIR` under `$TMPDIR`):

```
cargo-mutants mutants --file src/mcp_content.rs --file src/sensor_modes.rs -j 1 -C --bin=tailvision -- --bin tailvision -- mcp_content:: sensor_modes::
```

Notes on the command:

- The task's form `-- --bin tailvision mcp_content:: sensor_modes::` fails the baseline (`cargo test` rejects a second positional filter), so a second `--` is needed before the filters.
- `-j 1`, not `-j 2`. Two jobs sharing one `CARGO_TARGET_DIR` gave wrong results in a first run (12 spurious timeouts, and a `Default::default()` mutant reported as missed although it does not compile). Use one target dir per job if you run `-j 2`.

## Totals

| file | | generated | caught | missed | unviable |
|---|---|---|---|---|
| mcp_content.rs | before | 49 | 38 | 5 | 6 |
| mcp_content.rs | after | 49 | 43 | 0 | 6 |
| sensor_modes.rs | before | 18 | 11 | 4 | 3 |
| sensor_modes.rs | after | 18 | 14 | 1 | 3 |

No timeouts in either run. "After" is the re-measure with the new tests.

## Survivors (before) and verdicts

| function | mutation | verdict | test / reason |
|---|---|---|---|
| `DEFAULT_STILL_BUDGET` (const, line 9) | `*` -> `+`, `*` -> `/` | real gap, killed | `default_still_budget_is_600_kib` pins 614400 |
| `host_is_safe` (61) | `\|\|` -> `&&` | real gap, killed | `host_length_limit_is_255`: a 256-char host is rejected (an empty host is rejected later by the empty-name check, so only the length half is observable) |
| `host_is_safe` (61) | `>` -> `==` | real gap, killed | same test (256 must fail) |
| `host_is_safe` (61) | `>` -> `>=` | real gap, killed | same test (255 must pass) |
| `Binning::label` | -> `""`, -> `"xyzzy"` | real gap, killed | `markdown_row_names_binning_and_measured` checks the `2x2` and `none` cells |
| `fastest` (145) | `>` -> `>=` | real gap, killed | `fastest_tie_goes_to_the_larger_picture` on a synthetic tied table (the real tables have strictly rising fps, so a tie needs a custom slice) |
| `pick` (164) | match guard `x.max_fps >= m.max_fps` -> `false` | **equivalent** | With `false`, the fold keeps the last mode that passes the width filter. The tables are sorted with fps strictly rising (asserted by `tables_sorted_and_nonempty`), so the last mode is also the fastest and the result is identical. Not observable without breaking that invariant. (`pick_returns_the_table_entry_itself` is an added guard that `pick` returns the table entry, not a copy.) |

Unviable (do not compile, no `Default` for the types): `stills_content` and `recording_link` -> `vec![Default::default()]` variants, `host_is_safe` `&&` -> `||` at 85:9, `base_url` `&&` -> `||` at 106:17 (let-chains), `modes`, `fastest` and `pick` `Default::default()` replacements.

## Production code

Unchanged. No test exposed a fault.

## Tests added

- `mcp_content::tests`: `host_length_limit_is_255`, `default_still_budget_is_600_kib`
- `sensor_modes::tests`: `fastest_tie_goes_to_the_larger_picture`, `pick_returns_the_table_entry_itself`, `markdown_row_names_binning_and_measured`

Each was shown to kill its mutants by the before/after runs above (the same mutant set, same command; the listed mutants went from missed to caught).
