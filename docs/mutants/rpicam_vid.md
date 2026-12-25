# Mutation testing: src/rpicam_vid.rs

First measurement of the `rpicam-vid` launcher (plan #545's sweep never reached it). Everything ran
on the host (x86_64, debug profile). **Nothing ran on a board**: no Pi, no LicheeRV, no real camera
and no real `rpicam-vid`; the tests use `/bin/sh` stand-ins and pipes, as `libcamera.rs` does.

## Run

- Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`),
  rustc 1.100.1.
- Command, from the repository root (same for both measurements):

  ```
  CARGO_PROFILE_DEV_DEBUG=0 cargo-mutants mutants --file src/rpicam_vid.rs -j 2 \
      -C --bin=tailvision -o "$TMPDIR/mut-<before|after>" -- --bin tailvision rpicam_vid::
  ```

  `CARGO_TARGET_DIR` is **not** set. cargo-mutants copies the tree once per `-j` job and builds each
  copy in its own `target/`; a shared `CARGO_TARGET_DIR` let the two jobs overwrite each other's test
  binary, and a first attempt that way produced false survivors (e.g. `Frame` mutants that cannot
  compile showing as MISSED, `v > 0` in the child's `pre_exec` surviving although it makes every spawn
  fail). It was discarded; only the numbers below are used.
- Before: tip of `main` (`9b2e5fc`), 13 module tests, baseline build 44 s, test 3 s, 19 min.
- After: same file plus the new tests and one seam (below), 37 module tests, 24 min.

| | mutants | caught | timeout (caught by hang) | **missed** | unviable |
|---|---|---|---|---|---|
| before | 262 | 179 | 8 | **61** | 14 |
| after | 264 | 221 | 18 | **11** | 14 |

(264 after: the seam adds one function with two more mutants. The after run precedes only the
`cargo fmt` and clippy `redundant_closure` clean-up of two test lines.)

All 50 closed survivors are killed by the new tests; the 11 that remain are equivalent mutants.

## Production change

One minimal seam, no behaviour change: `program()` is now `pick_program(on_path)`, where
`pick_program(has)` takes the PATH lookup as a closure. Without it `program()` could only be tested by
rewriting the process-wide `PATH` (other tests' children read it). No fault was found in the module:
every new test passes on the original logic.

## New tests (all in `rpicam_vid::tests`)

Pure or hand-fed (no process): `the_duration_and_rate_limits_are_inclusive`,
`the_frame_size_must_be_even_and_at_least_64`,
`the_level_steps_up_above_30_fps_and_the_level_4_1_macroblock_rate`,
`the_program_is_rpicam_vid_then_libcamera_vid_then_missing`, `the_board_program_is_what_the_path_lookup_finds`,
`runnable_takes_an_executable_file_with_any_execute_bit`, `nal_types_come_from_the_byte_after_each_start_code`,
`find_start_looks_from_the_given_index`, `the_stream_may_start_with_a_short_start_code_or_garbage`,
`a_zero_header_byte_before_a_start_code_does_not_reach_into_the_start_code`,
`a_stream_ending_right_after_a_start_code_loses_only_that`.

`bare()` builds a `Recorder` with no program and feeds it reader events by hand, so the pairing
arithmetic is checked without timing: `frames_without_any_timestamp_are_spaced_by_the_frame_interval`,
`frames_after_the_last_timestamp_extend_from_it`, `a_dropped_frame_is_counted_from_the_timestamp_gap`,
`a_lagging_timestamp_file_hands_out_estimated_frames_past_the_pending_limit`,
`exactly_the_pending_limit_still_waits_for_the_timestamp`.

Reader threads against real pipes: `raw_frames_are_cut_from_a_stream_that_arrives_in_pieces`,
`timestamp_lines_are_read_leniently`, `a_failing_read_ends_the_video_with_its_error` (a read of a
write-only fd gives EBADF; the wait has a 20 s deadline), `an_interrupted_read_is_retried_not_reported`
(waits until the reader thread sleeps in `read`, state `S` in `/proc/self/task/<tid>/stat` with a 20 s
deadline, then sends it SIGUSR1 through a handler installed without `SA_RESTART`, so the `read` returns
EINTR for certain).

Stand-in `rpicam-vid` scripts: `end_hands_back_how_it_ended_and_the_video_read_error`,
`finish_reports_a_video_read_error`, `the_pid_is_the_programs` (the script writes `$$`; deadline
polling), `an_error_carries_the_last_40_stderr_lines`. No new test sleeps for a fixed time to wait on
a child; the existing process tests are unchanged. 6 concurrent copies of the module and
`--test-threads 16` all passed (3 s each).

## Survivors (61 before)

Verdicts: **gap** = real gap, now killed; **equiv** = equivalent; device-only and unviable below.
Lines are from the "before" tree (`9b2e5fc`).

| Function | Mutants (line) | Verdict | Killed by / reason |
|---|---|---|---|
| `VidOptions::check` | 136, 137, 138 `\|\|`→`&&` (the four width/height conditions) | gap | `the_frame_size_must_be_even_and_at_least_64` (one case per condition) |
| `h264_level` | 226 `>`→`==`/`>=` (macroblocks), 226:27 `>`→`>=` (rate), 233 `>`→`==`/`>=` | gap | `the_level_steps_up_…`: 30 vs 30.5 fps, 8192 macroblocks, 245 760/s, 522 240/s and a hair over |
| `program` | `Ok("")`, `Ok("xyzzy")` | gap | seam `pick_program`; `the_board_program_is_what_the_path_lookup_finds` compares `program()` with the lookup (either result), `the_program_is_…_then_missing` pins the order |
| `runnable` | 254 `&&`→`\|\|`, `&`→`\|`, `&`→`^` | gap | `runnable_takes_an_executable_file_with_any_execute_bit` (0o111, 0o605, 0o644, a directory, a missing path) |
| `Recorder::pid` | `→ 0` | gap | `the_pid_is_the_programs` |
| `Recorder::end` | `(None, None)`, `(None, Some(""))`, `(None, Some("xyzzy"))` | gap | `end_hands_back_how_it_ended_…` (clean end and a truncated raw frame) |
| `Recorder::take` | 515 `>`→`<`, 516 `-=`→`+=`/`/=` | gap | `a_lagging_timestamp_file_hands_out_estimated_frames_past_the_pending_limit` (skip count above 1) |
| `Recorder::frame` | 527 `-=`→`+=`/`/=` (pending bytes), 536 `*`→`+`/`/` (estimate with no timestamp yet) | gap | `frames_without_any_timestamp_…`, `…_extend_from_it` (checks `pending_bytes == 0` and exact times) |
| `Recorder::next` | 568 `>`→`==`/`>=`, 570 `+=`→`-=`/`*=` | gap | the lagging test, and `exactly_the_pending_limit_still_waits_for_the_timestamp` (pending exactly 8 MiB) |
| `keep` | 663 `==`→`!=` (stderr tail ring) | gap | `an_error_carries_the_last_40_stderr_lines` |
| `keep` | 635 (pre_exec): `v < 0`, `p < 0`, `dup2(v,3) < 0`, `dup2(p,4) < 0` → `==`/`<=` (8 mutants) | equiv | F_DUPFD_CLOEXEC with a floor of 10 returns ≥ 10 or -1, `dup2` returns 3/4 or -1: never 0, so `<`, `<=`, `==` agree |
| `keep` | 635:22 first `\|\|`→`&&` | equiv | when only one `fcntl` fails the other half still fails: `dup2(-1, n)` returns -1, so the spawn error is the same |
| `interrupt` | 713 `<`→`<=` | equiv | differs only when the elapsed time is exactly 0 ns |
| `read_h264` | 737 guard `→ true`/`false`, `==`→`!=` | gap | `an_interrupted_read_is_retried_not_reported` (EINTR must not be an error), `a_failing_read_…` (a real error must end the reader; the mutants that retry it forever are stopped by the test's deadline or by cargo-mutants' timeout) |
| `read_raw` | 762 guard `→ true`/`false`, `==`→`!=`; 772 `>`→`<` | gap | the same two tests; `raw_frames_are_cut_from_a_stream_that_arrives_in_pieces` (partial frame error, clean EOF) |
| `read_pts` | 789 guard `p.is_finite() → true` | gap | `timestamp_lines_are_read_leniently` (NaN, inf, -inf are dropped) |
| `read_pts` | 785 `\|\|`→`&&` (empty or `#` line) | equiv | a blank or `#` line then fails to parse and is skipped with a warning: the same events, only the log differs |
| `find_start` | 812 `<`→`==`/`<=` | gap | `find_start_looks_from_the_given_index` (length 3 and shorter) |
| `AuSplitter::push` | 847 (`p > 0 && buf[p-1] == 0`: `&&`→`\|\|`, `>`→`>=`, `-`→`+`/`/`, 853 `-`→`+`, 861 `hdr + 1`→`-`/`*`, 867 `>`→`>=`, `hdr + 1`→`-`/`*` | gap | `the_stream_may_start_…` (3-byte start code at byte 0, garbage ending in non-zero, garbage before a 4-byte code, in one push), `a_zero_header_byte_before_a_start_code_…` |
| `AuSplitter::finish` | 883 `>`→`>=` | gap | `a_stream_ending_right_after_a_start_code_loses_only_that` (the mutant indexes past the buffer) |

Timeouts before (8, counted as caught by a hang, no gap): `start_with` 404 `/`→`%` (zero-size raw
frames), `stop → ()`, `shut_down` 486 (two), `interrupt → (Default, _)` (two), `nal_types` 805 `+`→`*`,
`push` 868 `-=`→`/=`. After: 18 timeouts, the extra ones are the reader-error mutants above and
`find_start → Some(0|1)`, all hangs of the mutant, not of the original.

Unviable (14, both runs, no `Default` for the type): `start`, `start_program`, `start_with`, `finish`,
`end` (three `Some(Default)` variants), `shut_down`, `frame`, `next`, `pipe`, `keep` each
`→ Ok/Some(Default::default())`; `start_with` 369 `+`→`*` (type error), `push` 883:13 `&&`→`||`
(a let-chain).

Device-only: none. Every live mutant was reachable with stand-ins; `rpicam-vid`'s own behaviour
(sensor modes, encoder, flags it accepts) is outside what this module computes and was not claimed.

## After: 11 survivors, all equivalent

`keep` 640 (the nine pre_exec mutants above), `interrupt` 718 `<`→`<=`, `read_pts` 790 `||`→`&&`
(line numbers of the "after" tree). No real or device-only gaps remain.

## For the planner

- A `-j N` run must not set `CARGO_TARGET_DIR` (see Run); the plan's "give each -j job its own
  CARGO_TARGET_DIR" is what cargo-mutants already does with its per-job copies. A shared one gives
  false survivors.
- `tests/fuzz_regressions.rs` includes this source file by path, so the new tests also compile there
  (clippy `--all-targets` checked).
