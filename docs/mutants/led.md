# Mutation testing: src/led.rs

Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"`), x86_64 host.

Command:

```
cargo mutants --file src/led.rs --no-shuffle --jobs 3 -- --bin tailvision -- led::
```

The test run was narrowed to the `led::` unit tests of the binary. The full
`cargo test` takes about 2.5 min per mutant, and a first full-suite attempt
reached only 9 of 49 mutants in 20 min. `src/led.rs` is used only by
`src/supervisor.rs`, and no file in `tests/` tests it directly. Supervisor
tests were not run, so a mutant caught only there would show up as missed.
That does not apply to the two below: nothing outside `led::` tests
exercises `read_state`'s brightness, and `Led::find` is only called from
`supervisor.rs:388`.

## Totals

| | count |
|---|---|
| mutants generated | 49 |
| caught | 40 |
| missed | 2 |
| unviable (do not compile) | 7 |
| timeouts | 0 |

Unviable: `Led::find` and `Led::find_in` -> `Some(Default::default())`, four
`soft_blink` return-value replacements, and `&&` -> `||` in `Drop for Led`
(line 264, `was_soft && let ...`). That last one does not compile because it
is a let-chain.

## Missed mutants

| line | function | mutation | class | reason |
|---|---|---|---|---|
| 92:46 | `read_state` | delete `!` in `.filter(\|b\| !b.is_empty())` | **real gap** | A saved non-empty brightness is dropped (`None`) and an empty one is kept. The unclean-exit tests only assert the restored *trigger*, never the restored *brightness*. |
| 100:9 | `Led::find` | replace body with `None` | device-only | One-line wrapper that passes the hard-coded `RUN_DIR` (`/run/tailvision`) to `find_in`. Its only caller is `supervisor.rs:388`. All of its logic is in `find_in`, which is fully covered. On a host with no `/sys/class/leds/{ACT,led0,led-user}` it is `None` either way. A host test would need to write into real sysfs and `/run`. |

## Failing-test sketch for the real gap

Mutant 92:46. Extend `find_after_unclean_exit_soft_keeps_first_original` (or
add a sibling test). The first run saved brightness `0`. The test sets the
LED to `1` through the soft blinker, then leaks the `Led`. The next
`find_in` must restore `0`:

```rust
// after the second find_in, original is the saved record, not sysfs:
let led = Led::find_in(Some(&dir), &run).unwrap();
assert_eq!(led.original_brightness.as_deref(), Some("0"));
std::fs::write(dir.join("brightness"), "1").unwrap();   // our own blink state
drop(led);
assert_eq!(read(&dir, "brightness"), "0");              // fails with the mutant: None, stays "1"
```

A direct `read_state` unit test also kills it: write `"<dir>\nheartbeat\n0\n"`
and assert `Some(("heartbeat".into(), Some("0".into())))`. Add a second case
`"<dir>\nheartbeat\n\n"` that must give `(.., None)`.

## Handoff

Owner: open plan **#513** (`src/led.rs`).

- Add the brightness assertion above (one real gap, mutant 92:46).
- Treat `Led::find` -> `None` as device-only. Do not chase it on the host. If a
  test is wanted, make `RUN_DIR` and the candidate list injectable, which is a
  code change outside this plan.
- Everything else in the file (patterns, soft-blink thread, trigger
  parsing, Drop restore, failure logging) is covered: 40 of 42 viable mutants
  are caught.

## Re-measured (plan #604)

Full report for the plan: [docs/mutation-4.md](../mutation-4.md) (written by a later item of plan #604).
Nothing ran on a board; this is a host-only measurement.

Where and how: cargo-mutants 27.1.0, x86_64 host, at `3a7bf31` (main). Command:

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR="$TMPDIR/tgt-led" \
  "$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants" mutants -f src/led.rs -j 1 -C --bin=tailvision \
  -- --bin tailvision led::
```

The test scope is the `led::` unit tests of the binary, as before. Wall time 9 min.

| | total | caught | missed | timeout | unviable | score |
|---|------:|-------:|-------:|--------:|---------:|------:|
| before (b1dd22d, above) | 49 | 40 | 2 | 0 | 7 | 95 % |
| after (3a7bf31) | 52 | 44 | 1 | 0 | 7 | 97.8 % |

What changed:

* `read_state` delete `!` (the old real gap) is caught now: the unclean-exit test asserts the
  restored brightness (`mjpeg-led` item).
* `sleep_while` now calls `sleep_while_with`, which takes the step and the sleeper as parameters
  (`led-sleep-deadline` item). All 11 mutants of the two functions (return-value replacements,
  the `>` loop condition, `-=` and the `!=` state check) are caught by an assertion. None
  is a timeout.
* The 7 unviable mutants are the same kinds as before: `Led::find` and `Led::find_in` ->
  `Some(Default::default())`, four `soft_blink` return-value replacements, and `&&` -> `||` in
  `Drop for Led` (a let-chain).

Line numbers above are from b1dd22d; the survivor is matched by function.

| function | mutation | verdict | reason |
|---|---|---|---|
| `Led::find` | replace body with `None` | device-only | a one-line wrapper that passes the hard-coded `RUN_DIR` (`/run/tailvision`) to `find_in`. On a host with no `/sys/class/leds/{ACT,led0,led-user}` it returns `None` either way, so a host test would have to write into real sysfs and `/run`. All its logic is in `find_in`, which is covered. Same as the table above. |
