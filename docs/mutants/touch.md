# Mutation testing: `src/touch.rs`

Owner: open plan #520 (with `src/gadget.rs`). No code was changed; this report is documentation only.

## Command

```
cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"   # cargo-mutants 27.1.0
cargo mutants --file src/touch.rs -j 4 -o $TMPDIR/mout2
```

Host x86_64, whole `cargo test` suite as the test oracle (unmutated baseline: 37 s build + 200 s test; auto timeout 1001 s). Wall time 77 min.

## Totals

57 mutants generated: **55 caught, 0 missed, 0 timeout, 2 unviable.**

| Outcome  | Count |
|----------|------:|
| caught   | 55 |
| missed   | 0 |
| timeout  | 0 |
| unviable | 2 |

Unviable (do not compile, so they say nothing about the tests):

| Line | Function | Mutation |
|-----:|----------|----------|
| 83 | `ScreenGeometry::frame_to_screen` | replace `*` with `+` in `p * (x, y)` (no `Add` for `Projection` × tuple) |
| 83 | `ScreenGeometry::frame_to_screen` | replace `*` with `/` in `p * (x, y)` |

## Missed mutants

None. Every viable mutant of `new`, `screenshot_to_screen`, `frame_to_screen` and `to_digitizer` (bounds checks, rotation/flip arithmetic, clamps, the ±0.02 slack, `TOUCH_MAX` scaling) is killed by the existing unit tests.

| Line | Function | Mutation | Class | Reason |
|-----:|----------|----------|-------|--------|
| – | – | – | – | no survivors |

## Test sketches for real gaps

No real gaps found, so no failing-test sketches are needed.

Caveat for the owner: the pass says the unit tests are strong against single-operator mutants, not that behaviour is complete. Two spots are covered only indirectly:

- the ±0.02 slack at line 84 is pinned only on the low side (`98.0` → `u == 0.0`); a high-side test (e.g. x = 502 on the 100..500 quad) would be a cheap addition if #520 touches this;
- `rotation_degrees` values that are not multiples of 90 fall through to the identity arm; no test pins that (it is not a mutant survivor, just unspecified behaviour).

Nothing here is device-only code: `src/touch.rs` is pure and fully host-testable.

## Handoff

- Owner: **#520** (`src/touch.rs`). No test gaps to close from this report; the file needs no mutation-driven tests.
- For `docs/mutants/README.md`: touch = 57 mutants, 55 caught, 0 missed, 0 timeout, 2 unviable.
- Run note for anyone re-running: the full suite takes ~200 s per mutant, so a whole-file run is ~77 min at `-j 4`; restricting the test command (`-- touch::`) would be faster but would stop `web`/other tests from catching mutants.
