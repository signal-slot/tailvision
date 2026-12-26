# Mutation testing: src/record/rpicam.rs

First measurement of the Pi recorder path (`Rpicam`, its helpers and the V4L2 encoder
wrapper). Tests: `src/record/rpicam_tests.rs`. Everything ran on the host (x86_64, debug
profile); **nothing ran on a board** and no claim about Pi behaviour is made. No production
code changed: no test exposed a fault.

## Command

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=<own dir per run> \
  $CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants --file src/record/rpicam.rs \
  -j 1 -C --bin=tailvision --timeout 20 --shard <0|1>/2 -- --bin tailvision record::rpicam
```

cargo-mutants 27.1.0. Two shards ran at once, each with its own `CARGO_TARGET_DIR` (an
earlier `-j 2` run sharing one target dir blocked on cargo's build-directory lock and
reported false timeouts; it was discarded). Scope `record::rpicam` is this module's unit tests (11 before, 24 after). After the new tests the same command ran again with `--timeout 30`;
the two functions changed last (`lay_out_i420`, `Rpicam::run`) were re-run with
`--re 'lay_out_i420|Rpicam>::run'` (cut off by a time limit after those functions' mutants; the
other functions' tests did not change between the runs).

## Totals

| | mutants | caught | missed | unviable |
|---|---|---|---|---|
| Before (11 tests) | 313 | 235 | 69 | 9 |
| After (24 tests) | 313 | 276 | 28 | 9 |

*After* = full re-run (273 caught, 31 missed) plus the targeted re-run, which caught
`lay_out_i420:212:30`, `lay_out_i420:212:26` and `run:548:62 (* → /)`.

## Survivors after the new tests (28), by function

| Function | Survivors | Verdict | Reason |
|---|---|---|---|
| `lay_out_i420` line 212 (`/`→`%`, `*`→`+`/`/` ×2 each) | 5 | equivalent | the guard only skips computing `rows`; `rows.max(height)` follows, and below the guard's threshold the computed value is below `height`, so the result is identical |
| `Rpicam::run` line 548 (`24 * 3600` → `24 + 3600`) | 1 | equivalent | slack of 3624 s instead of 86400 s: both mean "never hung" for any recording |
| `open_v4l2` (`delete` a field of `EncoderConfig` ×9, `* → +`/`/` on `fps*1000` ×2, `== → !=` on the level) | 12 | device-only | needs `/dev/video11` (bcm2835-codec) to open; the config is only observable through the real driver |
| `V4l2Encoder::pump`, `describe` ×2, `encode` ×1 (→ `Ok(vec![])`) + the buffer-wait condition ×5 (line 326), `finish` | 10 | device-only | need an open V4L2 M2M encoder |

## Gaps closed (41 of the 69 before; tests added)

| Function | Test | Mutants killed |
|---|---|---|
| `frame_rate` | `record_rpicam_frame_rate_ignores_zero_and_infinite_requests` | `&&→\|\|`, `>→>=` |
| `output_size` | `record_rpicam_output_size_fits_a_wide_box_by_its_width` | `/→*` (width-limited fit) |
| `analysis_region` | `record_rpicam_analysis_region_is_relative_to_the_recorded_box` | 8 arithmetic mutants |
| `lay_out_i420` | `…with_only_one_kind_of_padding`, `…an_empty_frame_without_dividing_by_zero` | fast-path guard ×3, `stride > 0` guard ×2 |
| `open_v4l2` | `record_rpicam_open_v4l2_says_when_there_is_no_encoder_node` (skipped where `/dev/video11` exists) | `delete !` on the node check |
| `AuJoiner::take` | `record_rpicam_an_unknown_encoder_frame_time_is_an_error` | corrupt count, `<` pop order, match guard |
| `Rpicam::name` | `record_rpicam_names_its_program` | 2 |
| `Rpicam::run` | `…end_counts_dropped_and_estimated_frames`, `…a_few_refused_frames…`, `…ten_refused_frames_in_a_row…`, `…flagged_packets_are_counted_as_corrupt`, `…a_hung_recorder_ends_without_totals`, `…without_a_limit_a_slow_recorder_is_not_hung` | counters, `seq` after drops, refusal threshold, End gating (`complete`, `stream.is_ok()`), warnings, `slack` division |

Each test failed against its mutant: the mutant appeared in the first run's `missed.txt` and
in the re-run's caught list. Child-process tests use a stand-in `rpicam-vid` shell script
with deadlines of 0.5 s grace and 1.5 s limits against sleeps of 0.2–1.5 s, and
`record::tests::turn()` for the camera lock; the slow-child test waits 1.5 s against a 0.2 s
recording and a 24 h slack, so a loaded machine cannot make it flaky.
