# Mutation testing: src/record_progress.rs and src/record_queue.rs

First measurement of these two modules (plan #545 never covered them).
Tool: cargo-mutants 27.1.0, x86_64 host. Nothing ran on a board; every
result here is host-only.

Command (one run per file, because `cargo test` takes a single name
filter, so one command cannot scope both modules; the `-j` and target
dir below are what was used):

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=$TMPDIR/tgt \
$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants --file src/record_progress.rs \
  -j 2 -C --bin=tailvision -- --bin tailvision record_progress::
$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants --file src/record_queue.rs \
  -j 2 -C --bin=tailvision -- --bin tailvision record_queue::
```

The "before" queue run and the "after" runs used `-j 1` (machine shared with
other measurements); the "before" progress run used `-j 2`. The literal
two-file command in the task text fails (`unexpected argument
'record_queue::'`).

## Totals

| file | | mutants | caught | timeout | missed | unviable |
|---|---|---|---|---|---|
| record_progress.rs | before | 19 | 13 | 0 | 2 | 4 |
| record_progress.rs | after | 19 | 11 | 4 | 0 | 4 |
| record_queue.rs | before | 44 | 19 | 4 | 5 | 16 |
| record_queue.rs | after | 44 | 25 | 2 | 1 | 16 |

A TIMEOUT is a mutant whose tests hang (20 s limit) instead of failing:
it is detected, but by a hang. Which mutants hang varies between runs with
machine load (compare the before/after queue timeouts), so the timeout
count is not stable. The after-run progress timeouts are `phase` mutants
that stall the sink-draining tests; they were all caught or timed out in
the before run too except the two missed ones below.

## Survivors and verdicts

| function | mutation | before | verdict | test |
|---|---|---|---|---|
| `Progress::phase` (174) | `<` -> `<=` in the throttle | missed | real gap, killed | `update_exactly_one_interval_later_is_sent` (fails against the mutant: 499 ms throttled, 500 ms sent). Note: the first measurement reported this missed while a hand-applied mutant fails `throttles_to_two_per_second`; the cargo-mutants copy was probably stale-built (same-second mtime). Re-measured after: timeout/caught. |
| `Progress::phase` (185) | `&&` -> `\|\|` in the monotonic bump | missed | real gap, killed | `progress_values_are_exact_unless_they_would_not_increase` asserts the exact progress values `0.0, 3.0, 3.001`; fails against the mutant |
| `FrameQueue::len` | `-> 0`, `-> 1` | missed | real gap, killed | `len_and_is_empty_track_the_queue` |
| `FrameQueue::is_empty` | `-> true`, `-> false` | missed | real gap, killed | `len_and_is_empty_track_the_queue` |
| `FrameQueue::push` (97) | `>` -> `>=` on `depth > max_depth` | missed | equivalent | When `depth == max_depth` the assignment writes the same value. Still missed after. |
| `FrameQueue::close` | `-> ()` | timeout | caught by hang | `pop` blocks forever on a queue that never closes; the tests hang rather than fail. |
| `FrameQueue::is_empty` | `==` -> `!=` | timeout before, caught after | caught | `len_and_is_empty_track_the_queue` now fails it directly. |
| `analyse_every_nth` | `>` -> `==` | timeout before, caught after | caught | `analyse_every_nth_switches_just_above_90` (90.5 -> 2). The old timeout was load. |
| `Progress::phase` | `delete !`, `&&`->`\|\|` (172), `<`->`==`, `<=`->`>` (185) | caught/timeout | caught by hang | The tests wait on a sink that never receives; they hang instead of failing. |
| `FrameQueue::push` (85, 86–95, 87) and `capacity` | operators and constants | timeout | caught by hang | A broken capacity or counter stalls the producer/consumer test. |
| `RmcpSink::send`, `Progress::none`, `from_context`, `with_parts` | `Default::default()` | unviable | unviable | Do not compile (no `Default`). |
| `FrameQueue::lock` (14 variants) | `MutexGuard::*` | unviable | unviable | Cannot construct a `MutexGuard`. |

Device-only: none. `RmcpSink::send` and `from_context` have no host-visible
mutants that compile (all unviable).

## Production code

No production code was changed. No real fault was found.

## Tests added

- `record_progress::tests::progress_values_are_exact_unless_they_would_not_increase`
- `record_progress::tests::update_exactly_one_interval_later_is_sent`
- `record_queue::tests::len_and_is_empty_track_the_queue`
- `record_queue::tests::stats_start_empty_and_max_depth_is_the_high_water_mark`
- `record_queue::tests::analyse_every_nth_switches_just_above_90`

The progress tests use the injectable clock, so there are no sleeps beyond
the existing 2 s `settle` poll (a deadline, not a tight sleep).
