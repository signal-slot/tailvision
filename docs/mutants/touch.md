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

## Re-measured 2026-12-25 (tip 9b2e5fc)

Command (cargo-mutants 27.1.0, host x86_64, nothing ran on a board):

```
CARGO_PROFILE_DEV_DEBUG=0 cargo-mutants mutants --file src/touch.rs -j 2 \
  --timeout 120 --build-timeout 600 -- --bin tailvision touch::
```

Each `-j` job used cargo-mutants' own copy and target directory. A first attempt that exported one shared `CARGO_TARGET_DIR` for both jobs was discarded: the jobs overwrote each other's builds, so 52 mutants timed out and the plain tests failed. It said nothing about the tests. Wall time of the valid run: 7 min (the old whole-suite run took 77 min).

| Outcome  | Before (b1dd22d report) | After (tip) |
|----------|------:|------:|
| generated | 57 | 62 |
| caught   | 55 | 60 |
| missed   | 0 | 0 |
| timeout  | 0 | 0 |
| unviable | 2 | 2 |

Survivors: none, so there is no per-survivor verdict to give and no test was added. The count rose from 57 to 62 because `touch.rs` has changed since b1dd22d (not verified which edits; no new gap resulted). The 2 unviable mutants are unchanged: `p * (x, y)` with `+` or `/` has no `Add`/`Div` impl for `Projection` × tuple, so they do not compile.

The two caveats above still stand and are not survivors: the high side of the ±0.02 slack is unpinned, and `rotation_degrees` that is not a multiple of 90 falls through to the identity. No production code was changed.
