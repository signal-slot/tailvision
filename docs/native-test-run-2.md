# Native test run 2

Plan: #567. Follows [native-test-run.md](native-test-run.md) (plan #519).

Numbers below come from the handoff reports of the board-lichee, board-rpi5
and qemu-proof items. Where a report did not carry a number, this file says
"not recorded" instead of filling it in.

## 1. What this is, and what it is not

This is a **CPU/ABI result**: tailvision's own test executables, built on the
host with `cargo test --no-run --release --target <target>`, run on two real
CPUs (a T-Head C906 and a Cortex-A76 in AArch32 mode), plus one qemu user-mode
CPU check. It is **not** a camera, Wi-Fi, gadget or LED board result. No
camera, Wi-Fi radio, USB gadget or LED hardware was exercised or judged, and
nothing was installed on either board. The test executables went to a scratch
directory and were removed afterwards.

| Track | Machine | CPU | Target |
|---|---|---|---|
| A | tailvision-01 (LicheeRV Nano, 128 MB RAM) | C906, single hart | riscv64gc-unknown-linux-musl |
| B | rpi5 | Cortex-A76 in AArch32 EL0, 16 KiB-page kernel | arm-unknown-linux-musleabihf (armv6 executables) |
| C | task machine | qemu-riscv64 8.2.2 user mode, `taskset -c 0` | riscv64gc-unknown-linux-musl |

## 2. Track A: tailvision-01 (C906, riscv64)

- **Commit:** `884f929a9182e00baefa5913dd22cb83ef8c5e5d`, the workspace HEAD
  the item started from (assumption of the board-lichee agent).
- **Commands:** the host built the 91 test executables with
  `cargo test --no-run --release --target riscv64gc-unknown-linux-musl`,
  copied them over ssh to a scratch directory on the SD card (`TMPDIR` on the
  SD card, not the 64 MB tmpfs) and ran each twice, with `--test-threads=1` and
  with default threads. The tests ran with `oom_score_adj` 1000 so the OOM
  killer could not pick the service. The exact command lines are not in the
  handoff and are not recorded here.
- **Per-executable counts, wall time, peak RSS:** the per-executable tables
  were in the board-lichee report. Only its summary reached this file, so the
  counts, wall times and RSS per executable are **not recorded** here. Wall
  times in that report are indicative only: the board clock disagrees with
  libtest's own timer.
- **Verdict lines:** all 91 executables have a `test result:` verdict in both
  thread modes. The board has 128 MB of RAM, so the OOM killer took tests in
  5 executables; those were re-run with the killed tests skipped (the skip
  lists are not recorded here).
- **Failures, environment (all of them):**
  - no checkout on the board: `deploy/`, README files, `tests/fixtures` and
    `fuzz/seeds` are missing;
  - the `tailvision` binary the tests spawn is not at its baked path;
  - BusyBox `sleep` dispatches on `argv[0]`, so the `record_cleanup` stand-ins
    exit at once;
  - the batch runner left SIGINT ignored, which broke 3 `rpicam_vid` tests. All
    13 `rpicam_vid` tests passed when re-run from a foreground ssh session;
  - unresolved: `mp4_stream_cases::mp4_ffprobe_accepts_streamed_vfr_output`. The
    board's ffprobe 4.4.4 complains about the synthetic payload and the task
    machine has no ffprobe to compare. Probably tool-version strictness, not
    confirmed. It is listed as a handoff below.
- **Failures, real:** none seen.
- **Fixed tests on this board:** `led::tests::writes_trigger_files` and
  `led::tests::vanishing_directory_does_not_hang_soft_blink` pass in both
  thread modes. `web::tests::camera_line_does_not_wait_for_a_capture` passed
  20 of 20 runs on the single hart.
- **Temp-dir leak count:** `tv-init-*`, `lichee_s95_*` and `tv-pi-image-*`:
  0 before and 0 after. Other tests left `glitch_scan_test_*`,
  `mp4_probe_cases-*` and `pi_install_active_*` directories in the scratch
  temp (counts not recorded); they went with the scratch directory.
- **Service:** tailvision service PID 408 before and 408 after.
  `/usr/bin/tailvision` is 6208200 bytes, `Dec 22 12:44`, before and after.
- **Untouched:** nothing was touched under `/usr` or `/etc`; no package was
  installed; no repository file was changed.
- **Cleanup proof:** the scratch directory was removed. (The `ls` output is not
  in the handoff; the report states the removal.)

## 3. Track B: rpi5 (AArch32 on a Cortex-A76)

Two runs are recorded. The re-run (board-rerun-arm) is the current result; the
first run (board-rpi5) is kept below it for comparison.

### 3.1 Re-run at `b54027b` (board-rerun-arm)

- **Commit:** `b54027b`.
- **Executables:** 93 = 91 hash-suffixed test targets plus the unit and
  `fuzz_regressions` executables (the first run counted 91).
- **Commands:** built on the host with
  `cargo test --no-run --release --target arm-unknown-linux-musleabihf`, copied
  to a scratch directory on rpi5 and run with `--test-threads=1` and with
  default threads, with `TMPDIR` set inside the scratch directory. The exact
  command lines are not recorded here.
- **Per-executable counts (both modes), wall time, peak RSS:** not recorded.
  The tables were in the board-rerun-arm report and only its notes reached this
  file; its full log and `results.tsv` lived in the task's `$TMPDIR` and are
  gone.
- **Verdict lines and totals:** not recorded (the report's verdict lines did
  not reach this file). Every one of the 93 executables ran; the report states
  that **no real failure was found** on the board.
- **Failures, environment:** all remaining failures. Missing checkout files and
  `CARGO_BIN_EXE` / `CARGO_MANIFEST_DIR` paths under the host build path. 28
  PermissionDenied panics come from compile-time paths (`CARGO_TARGET_TMPDIR`)
  that do not exist or are not writable on the board; a test that honoured a
  runtime `TMPDIR`, or skipped, would avoid them (optional, not a bug).
- **Failures, real:** none.
- **Fixes confirmed on rpi5:** `from_timeval` (32-bit), the gadget page size,
  all 24 led tests, and `camera_line_does_not_wait_for_a_capture` and
  `disconnect_mid_capture_leaves_nothing_holding_the_camera` in both thread
  modes.
- **Temp-dir leaks in TMPDIR:** `lichee_init`, `lichee_s95` and
  `pi_build_image` leak 0 (plan #519 had 216 leaked `/tmp` directories).
  Still leaking after an early panic: `image_lichee_build` 168,
  `record_backend_parity` 9, `http_surface` 8, `record_tool_schema` 1. All four
  fail here for environment reasons, so a normal host run may leave nothing.
  Candidate follow-up.
- **Cleanup proof:** the report's cleanup output is not recorded here.

### 3.2 First run (board-rpi5), commit not recorded

- **Commands:** the 91 hash-suffixed executables of the same `cargo test
  --no-run` build (the three plain bin artifacts were left out) ran in two
  passes, each with `--test-threads=1` and default threads, from
  `~/native-test-run2-20261222` with `TMPDIR` inside it. Peak RSS was measured
  with a wrapper that links `__wait4_time64` (musl's plain `wait4` returns
  zeroed rusage on this target). No sudo, no packages, no reboot.
- **Verdict lines:** 364 `test result:` lines. Pass 2 with
  `--test-threads=1`: 2806 passed, 274 failed, 22 ignored (unit tests are
  counted twice because `fuzz_regressions` includes the `src/` test tree).
  - `tailvision` (t1, pass 2): `test result: FAILED. 823 passed; 21 failed; 4
    ignored; 0 measured; 0 filtered out; finished in 154.95s`.
  - `fuzz_regressions` (t1, pass 2): 835 passed, 30 failed, 6 ignored.
- **Failures:** 268 environment entries (missing checkout files and host build
  paths); 3 `rpicam_vid` SIGINT tests failed only because `nohup ... &` left
  SIGINT ignored; real: the gadget page-size test and the 32-bit
  `from_timeval` test (each in two executables), both fixed and confirmed in
  3.1. `camera_line_...` and `disconnect_mid_capture_...` were flaky under load
  with default threads; confirmed fixed in 3.1.
- **Cleanup proof:** `~/native-test-run2-20261222` was removed; `ls -ld` on it
  gave "No such file or directory".

## 4. Track C: qemu single-hart check

- `qemu-riscv64` was **missing from the task image**. The qemu-proof item
  obtained a user-mode qemu 8.2.2 into `$CONNECTED_DEPS_DIR/qemu-user` (it also
  holds `qemu-arm-static`). How it was fetched is not recorded in the handoff
  that reached this file.
- Result: **20 of 20** runs of
  `web::tests::camera_line_does_not_wait_for_a_capture` passed under
  qemu-riscv64 8.2.2 user mode with `taskset -c 0`. This is a qemu CPU/ABI
  result, not a board result. The board result for the same test is 20 of 20 on
  the C906's single hart (section 2).
- The command lines are in the qemu-proof report and are not repeated here.

## 4b. ffprobe reclassification

`mp4_stream_cases::mp4_ffprobe_accepts_streamed_vfr_output` fails on every host
that has ffprobe. The synthetic NAL units make ffprobe print a decoder warning
and the test asserts that stderr is empty. This is a real test bug, not
specific to riscv64, and not ffprobe-version strictness as Track A first
guessed. The ffprobe-test-fix item fixes it in `tests/mp4_stream_cases.rs`;
until that merges, the failure is expected wherever ffprobe is installed.

## 4c. 128 MB memory survey

The oom-survey-2 item ran the tests under qemu-riscv64 with
`/usr/bin/time -f %M`. 33 tests peak more than 40 MB net, too much for a
128 MB board; 18 of them are in the glitch/flicker test files. These are a
qemu measurement, not a board one. The fix items:

- oom-glitch-scenarios (`tests/glitch_scenarios.rs`)
- oom-flicker-variants (`tests/am62p_flicker_variants.rs`)
- oom-flicker-sim (`tests/am62p_flicker_sim.rs`)
- oom-lens-test (`src/lens.rs`)
- oom-screen-plausibility (`src/screen/plausibility.rs`)
- oom-screen-region-edge (`src/screen/region_edge_tests.rs`)
- oom-screen-tests (`src/screen.rs`)

oom-residual-survey lists which of the 33 no running item covers. The per-test
list is not recorded here.

## 4d. arm qemu-user run

The arm-qemu-suite item ran every arm test executable under `qemu-arm-static`.
This is a **qemu result, not a board result**. Its class-1 tests (Pi record,
CLI and HTTP end-to-end) never reached their assertions under qemu, so they say
nothing either way. Counts per executable are not recorded here; the board
result for the arm target is section 3.

## 5. The earlier failures (1)-(5) of native-test-run.md section 7

| # | Failure | Fixed by | Commit | Status now |
|---|---|---|---|---|
| 1 | `led::tests::writes_trigger_files` reached real `/sys/class/leds` | led-tests: led tests never reach real `/sys/class/leds` | `daaea59` | passes on C906 (both modes) and rpi5 (all 24 led tests) |
| 2 | `led::tests::vanishing_directory_does_not_hang_soft_blink`, DirectoryNotEmpty | led-tests: tolerates the blink thread recreating `brightness` during `remove_dir_all` | `daaea59` | passes on C906 and rpi5 |
| 3 | `web::tests::camera_line_does_not_wait_for_a_capture` on a single hart | web-single-hart: no longer depends on the ticker running first; asserts max tick gap | `20ed100` | 20/20 on the C906, 20/20 under qemu `taskset -c 0`; still flaky under load with default threads on rpi5 (handoff) |
| 4 | screen tests wrote PNGs under `CARGO_MANIFEST_DIR` | screen-test-dir: `TAILVISION_SCREEN_TEST_DIR` override, skip when unwritable | `db4376f` | the two screen tests named in section 3 pass on rpi5 with no PermissionDenied; C906 result for them not recorded |
| 5 | tests leak `/tmp` dirs on an early panic | tmp-leak-lichee `0c117fc`, tmp-leak-pi `9182723` | | `tv-init-*`, `lichee_s95_*`, `tv-pi-image-*`: 0 leaked on both boards. Other tests still leak (handoff) |

## 6. Handoffs

Status refreshed at tip `2f30efc`. "Fixed on the host, not re-run on a
board" means the fix is merged and was checked on the host only; none of these
fixes has been re-run on tailvision-01 or rpi5 since the board runs above.
`qemu-arm` was missing from the task image, so the arm test executable was not
run on the host either.

- `v4l2::m2m::tests::from_timeval_clamps_each_field_on_its_own` (wrong on
  32-bit ARM): fixed on the host, not re-run on a board. Commit `f63ac1c`
  (v4l2-timeval-32).
- `gadget::sequence_tests::short_write_is_an_error_naming_both_lengths`
  (assumed 4 KiB pages): fixed on the host, not re-run on a board. Commit
  `bcc7661` (gadget-page-size).
- `web::tests::camera_line_does_not_wait_for_a_capture` and
  `web::tests::disconnect_mid_capture_leaves_nothing_holding_the_camera`
  (flaky under load with default threads on rpi5): fixed on the host, not
  re-run on a board. Commit `187985d` (web-load-flaky). Caveat: `CAMERA` is a
  process-wide unfair lock shared by many test modules, so another test that
  times a camera operation tightly could still be slowed under default threads.
- `tests/pi_record_contract.rs` (failed on hosts that are not a Pi): fixed on
  the host, not re-run on a board. Commit `9b59390`; it now skips with a reason
  when the server binary or sh/cat/awk is absent. Not seen in either board
  report.
- Temp-dir leaks on an early panic: the families are now guarded by a
  Drop-based temp-dir guard, each fixed on the host and not re-run on a board.
  - `tests/lichee_init.rs`, `tests/lichee_s95.rs` (`0c117fc`),
    `tests/pi_build_image.rs` (`9182723`): the only ones already shown at 0
    leaked on both boards (section 5).
  - `tests/lichee_boot.rs` (`e0ae18a`), `tests/lichee_wifi_log.rs`
    (`37fe122`), `tests/lichee_s25_patch.rs` (`4922287`),
    `tests/lichee_install.rs` (`d5b5156`), `tests/pi_install.rs` (`543a1dd`,
    and the relative-target dir `26d369f`), `tests/pi_record_modes.rs`
    (`bd8713b`), `tests/score_csv_cases.rs` (`ea2e34b`),
    `tests/mp4_probe_cases.rs` (`681ceea`), `tests/mp4_memory.rs`
    (`4b96ba0`), `tests/record_*` cleanup tests (`5e28fb6`).
  - In `src/`: `score_csv.rs` (`7b9af51`), `mp4.rs` (`7f3c3d8`),
    `mp4_probe.rs` (`3b99d6a`), `netmgr/wpa.rs` (`794dec3`), `file_serve.rs`
    (`2f30efc`), `board.rs` (`8a19c71`), `bin/glitch_scan.rs` (`4a0c20c`).
  - Not guarded: nothing is known to be open from the families listed in the
    earlier version of this section. No full re-measure of what the test
    executables leave in `TMPDIR` is recorded in this file, and
    `tests/record_check_script`, `record_backend_parity` and
    `record_headers_cases` were not looked at beyond a grep that found no
    temp-dir use.
- `mp4_stream_cases::mp4_ffprobe_accepts_streamed_vfr_output` on the C906:
  still open, unresolved, probably ffprobe 4.4.4 strictness.
- On a 128 MB board the OOM killer took tests in 5 executables; the tests need
  lighter variants or a skip, and a board harness that ships `deploy/`, the
  fixtures and the binary would remove the environment failures. Still open
  (item oom-survey is blocked).
