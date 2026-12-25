# Mutation testing: src/record_cleanup.rs and src/record_report.rs

First measurement of these two files (plan #545 never ran them). Tool:
cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0
--root "$CONNECTED_DEPS_DIR/cm"`), x86_64 Linux host. **Nothing ran on a
board**; everything is host-only.

Command (run from the repo root, `CARGO_PROFILE_DEV_DEBUG=0`, no shared
`CARGO_TARGET_DIR`, so each of the two jobs builds in its own copy of the
tree):

```
cargo-mutants mutants --file src/record_cleanup.rs --file src/record_report.rs \
  -j 2 -C --bin=tailvision -- --bin tailvision -- record_cleanup:: record_report::
```

The test filters go after the second `--`: `cargo test` takes one positional
test name only, so `-- --bin tailvision record_cleanup:: record_report::`
fails the baseline with "unexpected argument". Do not set one
`CARGO_TARGET_DIR` for both jobs: the second job then blocks on cargo's
build-directory lock and every mutant ends as a timeout (a first attempt did
exactly that).

## Totals

| file | generated | | caught | missed | timeout | unviable |
|---|---|---|---|---|---|---|
| `record_cleanup.rs` | 90 | before | 59 | 28 | 0 | 3 |
| | | after | 81 | 5 | 1 | 3 |
| `record_report.rs` | 51 | before | 35 | 15 | 0 | 1 |
| | | after | 49 | 1 | 0 | 1 |
| **both** | **141** | before | 94 | 43 | 0 | 4 |
| | | after | 130 | 6 | 1 | 4 |

In "after" the one timeout counts as a detection: with `&&` -> `||` in the `kill`
wait loop a SIGTERM-ignoring process keeps the loop spinning past the
deadline for ever, so the test hangs and cargo-mutants stops it. That is a
detection. The 6 missed after the new tests are all equivalent or
host-unreachable (below). No production code was changed: no test exposed a
real fault.

## Verdict for every survivor of the first run

"Failing first": each new test was written against the survivors below and
the whole file re-measured; a mutant listed as caught is one the new test
fails against and the original passes (also run 40 times in a loop for
flakes). Line numbers are those of the file at the tip, which the new tests
do not shift (they are appended to the test modules).

### `src/record_cleanup.rs`

| function | mutation | verdict | test / reason |
|---|---|---|---|
| `find_orphans` | `ppid > 1` -> `>= 1` (129) | caught (real gap) | `a_recorder_whose_parent_is_pid_1_is_an_orphan_even_if_pid_1_is_tailvision`: fake /proc where pid 1 is named `tailvision`; its child recorder must still be an orphan |
| `alive` | `&&` -> `\|\|` in the zombie test (166) | caught (real gap) | `alive_is_false_for_a_zombie_and_for_a_reaped_pid`: a real exited-but-unreaped child |
| `alive` | `kill(..)==0` -> `!=` (169) | caught (real gap) | same test: the reaped pid has no `/proc` entry, so the `kill(0)` fallback must say false |
| `errno` | -> `0`, `-1` | caught (real gap) | `a_refused_signal_is_reported_with_its_errno`: a live process of another user (found in /proc, checked with signal 0 to be refused with EPERM) gives `Failed(EPERM)`. The test returns early with a message where no such process exists or when running as root (never signals anything it is not refused on) |
| `errno` | -> `1` | equivalent | The only failure reachable on a host is EPERM, which is 1 on Linux. The ESRCH branch is a race (below) |
| `kill` | `target > 0 && kill == 0` -> `\|\|` (188) | caught | `kills_a_real_process` now requires `Terminated` (SIGTERM alone ends the sleeper); with the mutant SIGTERM is never sent and it is `Killed` |
| `kill` | `target > 0` -> `>= 0` (188, 225) | equivalent | `target` comes from `signal_target(pid).unwrap_or(0)` after `alive(pid)`, which is false for every pid `signal_target` rejects, so `target >= 2` always |
| `kill` | `errno() == ESRCH` -> `!=` (190) | caught | refused-signal test: EPERM must be `Failed`, not `Gone` |
| `kill` | `Instant::now() + grace` -> `-` (206) | caught | `a_process_that_exits_within_the_grace_is_terminated_not_killed` (needs 0.4 s to exit after SIGTERM; a deadline in the past SIGKILLs at once and reports `Killed`) |
| `kill` | `&&` -> `\|\|` (207:43) | caught (timeout) | infinite loop for a SIGTERM-ignoring process; the exit-within-grace test also bounds the elapsed time (< 3 s of a 4 s grace) |
| `kill` | `<` -> `==`, `>` (207:72) | caught | exit-within-grace test (loop never waits, SIGKILL at once) |
| `kill` | `<` -> `<=` (207:72) | equivalent | `Instant::now()` equal to the deadline to the nanosecond; the loop sleeps 20 ms each round |
| `kill` | `&&` -> `\|\|`, delete `!` (209) | caught | `a_process_that_ignores_sigterm_is_killed_after_the_grace`: the pending flag must stay set while the process is alive |
| `kill` | delete `!` (216, 219:12, 219:29), `\|\|` -> `&&` (219:26) | caught | ignore-SIGTERM test (needs SIGKILL) and `a_pid_that_changed_program_during_the_grace_is_not_sigkilled` (the process `exec`s another program on SIGTERM: alive, different command line, must not be SIGKILLed) |
| `kill` | `&&` -> `\|\|`, `>` -> `<`, `==` (225) | caught | ignore-SIGTERM test: outcome `Killed` and the child really reaped (`try_wait` is `Some`) |
| `kill` | `>` -> `>=` (225) | equivalent | as 188 |
| `kill` | delete `!` in the reap loop (228) | caught | ignore-SIGTERM test asserts the child is reaped when `kill` returns (timing-dependent: it also lengthens the run by 0.5 s) |
| `kill` | `errno() == ESRCH` -> `!=` after SIGKILL (234) | equivalent | reached only if SIGKILL fails, i.e. the process vanished between `alive`/`same_process` and the `kill(2)` call; not reproducible on purpose |

### `src/record_report.rs`

| function | mutation | verdict | test |
|---|---|---|---|
| `RecordReport::text` | guard `(r - actual).abs() > 0.05` -> `true`; `-` -> `+`, `/`; `>` -> `>=` (133) | caught (real gap) | `requested_fps_is_shown_only_when_it_differs_by_more_than_0_05` (equal, 0.04 apart both ways, 0.1 apart both ways, exactly 0.05 with actual 0.0, `None`) |
| `RecordReport::text` | `\|\|` -> `&&` (150) | caught (real gap) | `sensor_line_with_only_one_of_mode_and_exposure` (mode only; exposure only) |
| `RecordReport::text` | delete arm `(Some(e), None)` (166) | caught (real gap) | same test: `Sensor: exposure 20.0 ms` |
| `noise_warning` | -> `None` (207) | caught (real gap) | `noise_warning_thresholds` (also checks the warning reaches `text` and `json`) |
| `noise_warning` | `p95 > 0.0` -> `==`, `<`, `>=` (210:23) | caught (real gap) | low-ratio case (p95 4, score 6) and p95 0 with a score of -1, which a division would turn into -inf |
| `noise_warning` | `score / p95` -> `*` (210:64), `<` -> `==`, `<=` (210:70) | caught (real gap) | score exactly 2x p95 gives no warning; p95 4 with score 6 (ratio 1.5) must warn, which `score * p95` (24) would not; p95 4 with score 9 must not |
| `noise_warning` | `\|\|` -> `&&` (211) | caught (real gap) | high baseline alone (p95 9, score 100) must warn, and low ratio alone must warn |
| `analysis_text` | `n > max_events` -> `>=` (274) | caught (real gap) | `exactly_max_events_are_all_listed_with_no_more_line`: no "+0 more" line |
| `json` | `a.events.len() > max_events` -> `>=` (293:31) | equivalent | with equal length `extra` is 0 and `truncate(len)` is a no-op; `events_omitted` is only set for `extra > 0` |

Unviable (do not compile, not counted as gaps): `find_orphans` and `kill`
-> `vec![Default::default()]` (`Orphan` and `KillReport` have no `Default`),
`+` -> `*` on `Instant` (206), and `&&` -> `||` in `json` (293:13, a let-chain).

## Survivors left after the new tests (re-measured)

| function | mutation | class |
|---|---|---|
| `errno` | -> `1` | equivalent (EPERM is 1) |
| `kill` | `target > 0` -> `>= 0` (188, 225:31) | equivalent (`target >= 2`) |
| `kill` | `<` -> `<=` (207:72) | equivalent (clock equality) |
| `kill` | `==` -> `!=` (234) | equivalent on a host (race-only path) |
| `json` | `>` -> `>=` (293:31) | equivalent |

There are no device-only survivors: the code reads `/proc` (faked in
tests, or real for the test's own children) and sends signals to the test's
own children. Nothing ran on a board and no board-specific behaviour (the
`cvi-still` process of the LicheeRV, `rpicam-vid` on the Pi) is covered
beyond the process names passed as parameters.

## Test-robustness changes

* `kills_a_real_process` now kills its libtest stand-in on drop, so a failing
  assertion no longer leaves a 30 s sleeper behind.
* The shell stand-ins in the new tests wait until `/proc/<pid>/cmdline` shows
  the `sh` exec (before it, it shows the parent's arguments, which made about
  one run in eight report `Gone`).
