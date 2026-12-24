# Native test run 2

Plan: #567. Follows [native-test-run.md](native-test-run.md) (plan #519).

The current board results, 2.0 (tailvision-01) and 3.0 (rpi5), come from the
runs themselves. The first runs (2.3, 3.2) and Track C come from the handoff
reports of the board-lichee, board-rpi5 and qemu-proof items. Where a report did
not carry a number, this file says "not recorded" instead of filling it in.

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

Four runs are recorded. **The full-suite re-run at `dc4d8bd`
(board-rerun-full-a, 2.0, 2026-12-24) is the current result**: all 93 test
executables in both modes, nothing skipped, run with the fixed runner
(runner-fixes, runner-sigint). It replaces 2.1 (unit-test executable only,
at `616565d`) and 2.2 (all executables at `789643a`, with OOM re-runs outside
the runner) as the current result. Those two and the first run (board-lichee,
2.3) are kept below for comparison.

### 2.0 Full-suite re-run at `dc4d8bd` (board-rerun-full-a, 2026-12-24, current)

- **Commit:** `dc4d8bd21f86` (tip of `main` = the integration tip when the
  run started, "native-test-run: start tests in the foreground so SIGINT is
  not ignored"). It contains every merged fix of this plan, including
  oom-am62p-tests, busybox-argv0, the tmpdir-* items, runner-fixes (`044d14b`)
  and runner-sigint (`0a72bf7`, `dc4d8bd`). The `run.sh` used on the board is
  this commit's `tools/native-test-run/run.sh` (md5 `19637d04...` on the host
  and on the board).
- **Board:** tailvision-01, LicheeRV Nano W, SG2002 (C906, one hart), 128 MB
  RAM, `Linux tailvision-01 5.10.4-tag-20261109 #19 PREEMPT ... riscv64`,
  BusyBox. Before the run `free -m`: 128 total, 65 used, 56 available; load
  average about 3 (the service and tailscaled). The board is not aimed at a
  screen; the service kept running throughout.
- **Executables:** 93, every `compiler-artifact` with `profile.test` in the
  `--message-format json` output (the same set as 2.2). The plain bin
  artifacts (`tailvision`, `glitch_scan`, `fake_cvi_still`) are programs, not
  test harnesses, and were not copied. **Nothing was skipped**: no `-s`, no
  `-S`; `lichee_init` ran (see below).
- **Commands:**
  - Host build (rust-lld from `.cargo/config.toml`, no cross GCC; 6m58s with
    4 jobs on a 7 GB host):
    `CARGO_BUILD_JOBS=4 cargo test --no-run --release --target riscv64gc-unknown-linux-musl --message-format json`
  - Copy (README procedure): `ssh root@tailvision-01 mkdir -p $S/exes $S/out $S/scratch $S/screen`,
    `scp <93 executables> root@tailvision-01:$S/exes/`,
    `scp tools/native-test-run/run.sh root@tailvision-01:$S/` with
    `S=/root/tv-test-20261224` (99.5 MB on the SD card, `/` has 107.9 GB
    free; not the 64 MB `/tmp` tmpfs).
  - Run: one launcher started with
    `start-stop-daemon -S -b -m -p $S/go.pid -x /bin/sh -- $S/go.sh`, so the
    run survives the ssh session without a `&` job or `nohup`. `go.sh` writes
    1000 to its `oom_score_adj` (inherited by the tests, so the OOM killer
    would pick a test, not the service), exports
    `TAILVISION_SCREEN_TEST_DIR=$S/screen` (so the screen-test PNGs stay in the
    scratch dir) and runs
    `sh $S/run.sh -w $S/scratch $S/exes $S/out > $S/out/report.md 2> $S/out/progress.log`.
    One invocation runs both modes, `--test-threads=1` and default threads
    (one hart, so libtest uses one thread in both), each run with a fresh
    `TMPDIR` and working directory under `$S/scratch`. No `-t`, so the runner
    used `time -v`. Run from 07:23:49 to 08:38:31 UTC: **74m42s** for both
    modes (`/proc/uptime` 29098.70 to 33580.00).
  - SIGINT: the launcher's `SigIgn` was `0000000000000001` (SIGHUP only). A
    running test process (`am62p_flicker_sim --test-threads=1`, a child of
    BusyBox `time -v`) had `SigIgn: 0000000000001001`, that is SIGHUP and
    SIGPIPE (the Rust runtime ignores SIGPIPE itself). **SIGINT was at its
    default.**
- **Peak RSS method**, as printed: `/usr/bin/time -v (Maximum resident set size)
  / 4 (BusyBox time reports ru_maxrss times the page size in kB)`. That is
  runner-fixes' BusyBox correction, so the kB figures below need no manual
  division (2.2 divided them by hand). `time -v` also counts waited-for
  children (for example `ffprobe`).
- **Verdict lines printed by `run.sh`:**

  ```
  VERDICT threads=1 passed=2982 failed=270 ignored=22 leaks=0
  VERDICT threads=default passed=2982 failed=270 ignored=22 leaks=0
  ```

  The report header lines were `Executables: 93`, `Per-run timeout: none`,
  `Skipped: none`. No executable was `NORESULT` or `TIMEOUT` (186 of 186 runs
  have status `ok`), and `dmesg` logged no OOM kill.
- **Per mode:**

  | Mode | Passed | Failed | Ignored | Summed wall (s) | Peak RSS (max) | TMPDIR leaks |
  |---|---:|---:|---:|---:|---:|---:|
  | threads=1 | 2982 | 270 | 22 | 2237.91 | 41680 kB (40.7 MB, `fuzz_regressions`) | 0 |
  | default | 2982 | 270 | 22 | 2223.02 | 42492 kB (41.5 MB, `fuzz_regressions`) | 0 |

  The pass/fail/ignored counts and the failed-test names are the same in both
  modes for all 93 executables. 54 executables have no failure, 39 have
  failures. Longest runs: `tailvision` (383 s), `fuzz_regressions` (382 s),
  `glitch_scenarios` (338 s). Highest peaks after the two unit-test
  executables: `glitch_dark_scene` 26.5 MB, `glitch_stills_crop` 18.2 MB.
- **Compared with 2.2 (`789643a`):** 2982 passed/270 failed per mode, against
  2897/272 there after the OOM re-runs, which skipped the 4 `am62p_*` tests in
  each unit-test executable. Now there is no OOM, no `NORESULT` and no re-run
  outside the runner. The two unit-test executables run whole at about 41 MB
  (50 MB at the OOM kill in 2.2). `record_cleanup_cases` went from 12/3 to
  15/1 (busybox-argv0). The other changes come from tests added since.
- **Per-executable table.** Cells are passed/failed/ignored, exit code, wall
  seconds (`/proc/uptime`), peak RSS in MB (the runner's kB / 1024) and the
  entries left in `TMPDIR`. `t1` = `--test-threads=1`, `def` = default
  threads.

| executable | t1 p/f/i | t1 rc | t1 s | t1 MB | t1 left | def p/f/i | def rc | def s | def MB | def left |
|---|---|---|---|---|---|---|---|---|---|---|
| am62p_flicker_sim | 38/0/0 | 0 | 103.37 | 8.9 | 0 | 38/0/0 | 0 | 101.20 | 8.9 | 0 |
| am62p_flicker_variants | 46/0/0 | 0 | 242.40 | 8.8 | 0 | 46/0/0 | 0 | 242.77 | 8.9 | 0 |
| banding_measure_vs_model | 16/0/0 | 0 | 21.28 | 0.9 | 0 | 16/0/0 | 0 | 21.46 | 1.0 | 0 |
| banding_vs_glitch | 38/0/0 | 0 | 93.36 | 6.0 | 0 | 38/0/0 | 0 | 92.93 | 6.0 | 0 |
| camera_lock_cases | 24/0/0 | 0 | 2.81 | 1.1 | 0 | 24/0/0 | 0 | 2.70 | 1.2 | 0 |
| contact_sheet_cases | 19/0/0 | 0 | 8.78 | 8.2 | 0 | 19/0/0 | 0 | 8.44 | 8.2 | 0 |
| encode_params_cases | 14/0/0 | 0 | 0.10 | 0.8 | 0 | 14/0/0 | 0 | 0.02 | 0.8 | 0 |
| event_area_cases | 14/0/0 | 0 | 0.26 | 1.2 | 0 | 14/0/0 | 0 | 0.19 | 1.2 | 0 |
| event_sheet_cases | 42/0/0 | 0 | 12.93 | 6.4 | 0 | 42/0/0 | 0 | 12.83 | 6.4 | 0 |
| exposure_plan_cases | 25/0/0 | 0 | 0.11 | 0.8 | 0 | 25/0/0 | 0 | 0.03 | 0.8 | 0 |
| exposure_plan_modes | 23/0/0 | 0 | 0.10 | 0.8 | 0 | 23/0/0 | 0 | 0.03 | 0.8 | 0 |
| fake_cvi_still | 17/0/0 | 0 | 12.15 | 5.0 | 0 | 17/0/0 | 0 | 12.01 | 5.1 | 0 |
| fetch_recording_script | 1/5/0 | 101 | 0.21 | 0.9 | 0 | 1/5/0 | 101 | 0.13 | 0.9 | 0 |
| file_serve_range | 16/0/0 | 0 | 0.91 | 2.8 | 0 | 16/0/0 | 0 | 0.99 | 2.9 | 0 |
| frame_timing_cases | 28/0/0 | 0 | 0.41 | 0.9 | 0 | 28/0/0 | 0 | 0.04 | 0.9 | 0 |
| fuzz_regressions | 906/30/6 | 101 | 381.59 | 40.7 | 0 | 906/30/6 | 101 | 382.31 | 41.5 | 0 |
| glitch_c5_matrix | 32/0/0 | 0 | 83.06 | 10.7 | 0 | 32/0/0 | 0 | 82.84 | 10.9 | 0 |
| glitch_clip_fixture | 0/2/0 | 101 | 0.85 | 6.1 | 0 | 0/2/0 | 101 | 0.14 | 6.1 | 0 |
| glitch_dark_scene | 29/0/1 | 0 | 97.56 | 25.8 | 0 | 29/0/1 | 0 | 97.56 | 26.1 | 0 |
| glitch_period_robust | 22/0/0 | 0 | 1.80 | 0.9 | 0 | 22/0/0 | 0 | 1.71 | 0.9 | 0 |
| glitch_period_short | 12/0/0 | 0 | 0.09 | 0.7 | 0 | 12/0/0 | 0 | 0.02 | 0.7 | 0 |
| glitch_phase_frames | 31/0/0 | 0 | 205.00 | 6.0 | 0 | 31/0/0 | 0 | 203.26 | 6.0 | 0 |
| glitch_scan | 29/0/0 | 0 | 73.34 | 8.2 | 0 | 29/0/0 | 0 | 73.46 | 7.8 | 0 |
| glitch_scenarios | 33/0/0 | 0 | 337.58 | 11.1 | 0 | 33/0/0 | 0 | 336.89 | 11.1 | 0 |
| glitch_stills_crop | 19/0/0 | 0 | 2.90 | 18.2 | 0 | 19/0/0 | 0 | 2.85 | 18.2 | 0 |
| h264_sps_cases | 36/0/0 | 0 | 0.22 | 0.8 | 0 | 36/0/0 | 0 | 0.14 | 0.8 | 0 |
| http_surface | 0/9/0 | 101 | 0.13 | 1.0 | 0 | 0/9/0 | 101 | 0.04 | 1.0 | 0 |
| image_lichee_build | 0/14/0 | 101 | 0.50 | 1.3 | 0 | 0/14/0 | 101 | 0.33 | 1.3 | 0 |
| image_lichee_console | 0/1/1 | 101 | 0.09 | 1.3 | 0 | 0/1/1 | 101 | 0.02 | 1.3 | 0 |
| image_lichee_fetch | 1/4/1 | 101 | 0.24 | 0.9 | 0 | 1/4/1 | 101 | 0.14 | 0.9 | 0 |
| image_lichee_ttygs0 | 0/3/0 | 101 | 0.08 | 0.8 | 0 | 0/3/0 | 101 | 0.02 | 0.8 | 0 |
| install_lichee_script | 1/5/0 | 101 | 0.20 | 0.9 | 0 | 1/5/0 | 101 | 0.12 | 1.0 | 0 |
| licences | 11/0/0 | 0 | 0.09 | 0.8 | 0 | 11/0/0 | 0 | 0.02 | 0.8 | 0 |
| lichee_boot | 1/6/0 | 101 | 0.12 | 1.0 | 0 | 1/6/0 | 101 | 0.05 | 1.0 | 0 |
| lichee_init | 0/17/0 | 101 | 0.23 | 0.9 | 0 | 0/17/0 | 101 | 0.14 | 0.9 | 0 |
| lichee_install | 0/3/0 | 101 | 0.17 | 0.9 | 0 | 0/3/0 | 101 | 0.10 | 0.9 | 0 |
| lichee_s25_patch | 0/10/0 | 101 | 0.16 | 1.0 | 0 | 0/10/0 | 101 | 0.08 | 0.9 | 0 |
| lichee_s95 | 0/12/0 | 101 | 0.16 | 0.8 | 0 | 0/12/0 | 101 | 0.09 | 0.8 | 0 |
| lichee_wifi_log | 0/11/0 | 101 | 0.14 | 0.9 | 0 | 0/11/0 | 101 | 0.08 | 1.0 | 0 |
| luma_region_cases | 27/0/0 | 0 | 1.41 | 8.2 | 0 | 27/0/0 | 0 | 1.36 | 8.3 | 0 |
| mcp_content_cases | 21/0/0 | 0 | 0.19 | 5.2 | 0 | 21/0/0 | 0 | 0.11 | 5.2 | 0 |
| mp4_ffprobe | 9/0/0 | 0 | 30.75 | 11.5 | 0 | 9/0/0 | 0 | 29.46 | 10.7 | 0 |
| mp4_memory | 8/0/0 | 0 | 14.37 | 10.0 | 0 | 8/0/0 | 0 | 15.06 | 9.7 | 0 |
| mp4_probe_cases | 29/0/0 | 0 | 6.64 | 9.9 | 0 | 29/0/0 | 0 | 4.57 | 9.9 | 0 |
| mp4_probe_edge | 20/0/0 | 0 | 4.24 | 9.8 | 0 | 20/0/0 | 0 | 3.73 | 9.7 | 0 |
| mp4_roundtrip | 20/0/0 | 0 | 11.37 | 10.6 | 0 | 20/0/0 | 0 | 10.24 | 10.5 | 0 |
| mp4_stream_cases | 8/0/0 | 0 | 21.08 | 13.0 | 0 | 8/0/0 | 0 | 24.66 | 13.0 | 0 |
| occlusion_cases | 11/0/0 | 0 | 0.56 | 6.2 | 0 | 11/0/0 | 0 | 0.68 | 6.2 | 0 |
| pi_build_image | 2/24/0 | 101 | 0.49 | 1.0 | 0 | 2/24/0 | 101 | 0.28 | 1.0 | 0 |
| pi_cli | 0/5/0 | 101 | 0.09 | 0.8 | 0 | 0/5/0 | 101 | 0.01 | 0.8 | 0 |
| pi_firstboot_unit | 0/3/0 | 101 | 0.08 | 0.8 | 0 | 0/3/0 | 101 | 0.02 | 0.8 | 0 |
| pi_image_env | 1/2/0 | 101 | 0.08 | 0.8 | 0 | 1/2/0 | 101 | 0.01 | 0.8 | 0 |
| pi_install | 2/9/0 | 101 | 0.32 | 0.9 | 0 | 2/9/0 | 101 | 0.26 | 0.9 | 0 |
| pi_install_script | 0/3/0 | 101 | 0.17 | 0.9 | 0 | 0/3/0 | 101 | 0.09 | 0.9 | 0 |
| pi_record_contract | 12/0/0 | 0 | 4.05 | 9.4 | 0 | 12/0/0 | 0 | 3.20 | 9.9 | 0 |
| pi_record_modes | 0/4/0 | 101 | 0.14 | 0.9 | 0 | 0/4/0 | 101 | 0.04 | 0.9 | 0 |
| pi_service_unit | 0/3/0 | 101 | 0.15 | 0.8 | 0 | 0/3/0 | 101 | 0.02 | 0.8 | 0 |
| pi_touch_hid | 0/7/0 | 101 | 0.13 | 0.8 | 0 | 0/7/0 | 101 | 0.02 | 0.8 | 0 |
| pi_update_via_bridge | 0/11/0 | 101 | 0.84 | 1.6 | 0 | 0/11/0 | 101 | 0.55 | 1.6 | 0 |
| readme_record_parity | 0/13/1 | 101 | 0.18 | 0.8 | 0 | 0/13/1 | 101 | 0.03 | 0.8 | 0 |
| record_backend_parity | 9/2/0 | 101 | 4.70 | 9.8 | 0 | 9/2/0 | 101 | 3.14 | 9.8 | 0 |
| record_caps_messages | 30/0/0 | 0 | 0.13 | 0.8 | 0 | 30/0/0 | 0 | 0.05 | 0.8 | 0 |
| record_check_script | 3/3/0 | 101 | 0.41 | 9.4 | 0 | 3/3/0 | 101 | 0.32 | 9.4 | 0 |
| record_cleanup_cases | 15/1/0 | 101 | 0.94 | 0.9 | 0 | 15/1/0 | 101 | 0.85 | 0.9 | 0 |
| record_fake_e2e | 8/1/0 | 101 | 4.47 | 9.8 | 0 | 8/1/0 | 101 | 3.34 | 9.6 | 0 |
| record_headers_cases | 10/0/0 | 0 | 0.12 | 0.9 | 0 | 10/0/0 | 0 | 0.04 | 0.9 | 0 |
| record_headers_fps | 0/2/0 | 101 | 0.11 | 0.9 | 0 | 0/2/0 | 101 | 0.03 | 0.9 | 0 |
| record_meta_cases | 19/0/0 | 0 | 1.75 | 12.1 | 0 | 19/0/0 | 0 | 2.29 | 12.1 | 0 |
| record_params_cases | 20/0/0 | 0 | 0.12 | 0.9 | 0 | 20/0/0 | 0 | 0.03 | 1.0 | 0 |
| record_preflight_cases | 15/0/0 | 0 | 0.13 | 0.8 | 0 | 15/0/0 | 0 | 0.04 | 0.8 | 0 |
| record_progress_cases | 14/0/0 | 0 | 0.72 | 0.9 | 0 | 14/0/0 | 0 | 0.64 | 1.0 | 0 |
| record_query_cases | 21/0/3 | 0 | 0.17 | 0.9 | 0 | 21/0/3 | 0 | 0.03 | 1.0 | 0 |
| record_queue_stress | 12/0/0 | 0 | 6.49 | 0.8 | 0 | 12/0/0 | 0 | 6.40 | 0.8 | 0 |
| record_report_am62p | 8/0/1 | 0 | 0.11 | 0.9 | 0 | 8/0/1 | 0 | 0.02 | 0.9 | 0 |
| record_report_noise | 10/0/0 | 0 | 0.10 | 0.8 | 0 | 10/0/0 | 0 | 0.02 | 0.8 | 0 |
| record_report_size | 9/0/0 | 0 | 0.12 | 1.2 | 0 | 9/0/0 | 0 | 0.04 | 1.2 | 0 |
| record_report_wire | 0/3/0 | 101 | 0.15 | 1.1 | 0 | 0/3/0 | 101 | 0.04 | 1.1 | 0 |
| record_soak_script | 0/5/0 | 101 | 0.14 | 0.9 | 0 | 0/5/0 | 101 | 0.06 | 0.9 | 0 |
| record_tool_schema | 0/5/0 | 101 | 0.12 | 0.9 | 0 | 0/5/0 | 101 | 0.03 | 0.9 | 0 |
| record_unsupported_replies | 34/0/2 | 0 | 0.20 | 0.9 | 0 | 34/0/2 | 0 | 0.12 | 0.9 | 0 |
| record_until_event_script | 1/4/0 | 101 | 0.12 | 0.9 | 0 | 1/4/0 | 101 | 0.05 | 0.9 | 0 |
| record_wire_cases | 5/3/0 | 101 | 0.22 | 1.2 | 0 | 5/3/0 | 101 | 0.12 | 1.2 | 0 |
| recordings_retention | 25/0/0 | 0 | 0.38 | 0.8 | 0 | 25/0/0 | 0 | 0.30 | 0.8 | 0 |
| refresh_measure_cases | 21/0/0 | 0 | 19.85 | 7.4 | 0 | 21/0/0 | 0 | 19.52 | 7.4 | 0 |
| scene_motion_cases | 16/0/0 | 0 | 1.71 | 0.8 | 0 | 16/0/0 | 0 | 1.84 | 0.8 | 0 |
| score_csv_cases | 15/0/2 | 0 | 5.99 | 4.7 | 0 | 15/0/2 | 0 | 5.90 | 4.7 | 0 |
| score_plot_cases | 13/0/0 | 0 | 0.49 | 2.1 | 0 | 13/0/0 | 0 | 0.35 | 2.2 | 0 |
| sensor_modes_cases | 19/0/0 | 0 | 0.10 | 0.7 | 0 | 19/0/0 | 0 | 0.03 | 0.7 | 0 |
| setup_page | 8/0/0 | 0 | 0.09 | 0.6 | 0 | 8/0/0 | 0 | 0.01 | 0.7 | 0 |
| still_while_record | 0/2/0 | 101 | 0.13 | 0.9 | 0 | 0/2/0 | 101 | 0.03 | 0.9 | 0 |
| tailvision | 894/21/4 | 101 | 383.14 | 40.5 | 0 | 894/21/4 | 101 | 384.39 | 39.9 | 0 |
| tv02_fixture_limits | 0/2/0 | 101 | 0.12 | 1.1 | 0 | 0/2/0 | 101 | 0.01 | 1.1 | 0 |
| tvr1_robustness | 34/0/0 | 0 | 21.56 | 10.6 | 0 | 34/0/0 | 0 | 20.36 | 10.7 | 0 |

- **The tests named in this plan, all `ok` in both modes in both unit-test
  executables (`tailvision` and `fuzz_regressions`), read from the full logs:**
  - `led::tests::writes_trigger_files`: ok.
  - `led::tests::vanishing_directory_does_not_hang_soft_blink`: ok.
  - `web::tests::camera_line_does_not_wait_for_a_capture`: ok (single hart).
  - the 4 `screen::region_edge_tests::am62p_*` tests
    (`am62p_rectified_has_no_black_wedge`,
    `am62p_region_clamped_by_the_bottom_edge`,
    `am62p_region_corners_match_the_hand_checked_ones`,
    `am62p_truth_is_the_board_check_region`): 4 of 4 ok, inside the full run,
    with the service running.
  - `rpicam_vid::tests`: **13 of 13 ok**, including
    `stop_sends_sigint_and_keeps_the_flushed_tail`,
    `ignoring_sigint_gets_sigkill_after_the_grace` and
    `dropping_the_recorder_stops_the_program`, which failed in the full run of
    2.1. That fits runner-sigint's diagnosis (SIGINT ignored for the tests);
    here the test processes had SIGINT at its default.
- **Failures, all 270 per mode sorted. Real: 0. Environment: 270.** Every
  failure panics on a missing path or binary before it reaches what it tests.
  The 270 panic messages were grouped one by one from the `--test-threads=1`
  logs. The default-threads logs fail the same tests.
  - *Compile-time checkout paths, 232.* `env!("CARGO_MANIFEST_DIR")` is
    `/home/orion/connected-work/task`, which has no checkout on the board.
    Messages: `No such file or directory` on `deploy/*.sh`,
    `deploy/lichee/*`, `lichee/fetch-sdk.sh`, `README.md`,
    `lichee/README.md`, `src/gadget.rs`, unit files, `tests/fixtures`,
    `fuzz/seeds`. A missing script also shows as exit 2 (`sh: can't open`) or
    127 (`bash: ... No such file`) where the test expected 0 or 1. Affected:
    `fetch_recording_script` 5, `glitch_clip_fixture` 2, `image_lichee_build`
    14, `image_lichee_console` 1, `image_lichee_fetch` 4, `image_lichee_ttygs0` 3,
    `install_lichee_script` 5, `lichee_boot` 6, `lichee_init` 17,
    `lichee_install` 3, `lichee_s25_patch` 10, `lichee_s95` 12,
    `lichee_wifi_log` 11, `pi_build_image` 24, `pi_cli` 1, `pi_firstboot_unit`
    3, `pi_image_env` 2, `pi_install` 9, `pi_install_script` 3,
    `pi_record_modes` 4, `pi_service_unit` 3, `pi_touch_hid` 7,
    `pi_update_via_bridge` 11, `readme_record_parity` 13, `record_check_script`
    3, `record_soak_script` 5, `record_until_event_script` 4,
    `tv02_fixture_limits` 2, `fuzz_regressions` 5 `reg_*::seeds_pass`
    (`config_load`, `mcp_args`, `mjpeg_dht`, `screen_detect`, `wpa_parse`:
    `fuzz/seeds/` missing) plus 20
    `screen::` fixture tests, and the same 20 `screen::` fixture tests in
    `tailvision` (`low_peak_tests` 2, `multi::candidates` 2, `plausibility` 4,
    `rectify_orientation_tests` 1, `rig_tests` 6, `tests` 5).
  - *Spawn the server binary at its compile-time path, 35.*
    `target/riscv64gc-unknown-linux-musl/release/tailvision` does not exist on
    the board: `spawn tailvision: NotFound` (`http_surface` 8,
    `record_tool_schema` 5, `record_report_wire` 3, `record_wire_cases` 3,
    `record_headers_fps` 2, `still_while_record` 2, `record_fake_e2e` 1),
    `run: NotFound` (`http_surface` 1), `run tailvision: NotFound` (`pi_cli` 4),
    `tailvision binary ... not found` (`fuzz_regressions` 4:
    `reg_http_api::forged_headers_do_not_open_the_gate`,
    `reg_http_api::malformed_host_gets_421_not_403`, `reg_http_api::seeds_pass`,
    `reg_mcp_http::seeds_pass`), and `record_backend_parity` 2 (the inner run's
    `cmd.spawn()` of the server, then the outer test that reads its log).
  - *BusyBox `argv[0]` dispatch, 3.* `record_cleanup::tests::kills_a_real_process`
    in `tailvision`, in `fuzz_regressions` and in `record_cleanup_cases` (which
    includes `src/record_cleanup.rs`). It starts `sh` under the name
    `tvtest-recorder-<pid>` and BusyBox answers
    `tvtest-recorder-2430: applet not found`. busybox-argv0 fixed the 3
    integration cases of `record_cleanup_cases` (15 of 16 pass now). This unit
    test in `src/` was outside that item.
- **`lichee_init`:** run, not skipped. lichee-init-hermetic's stubs act only on
  processes that carry the rig's `STUB_DIR`, so they cannot signal the live
  service. On the board all 17 tests panic at `tests/lichee_init.rs:134`
  (`fs::read_to_string(SCRIPT)`, the `deploy/lichee/S96tailvision` of the
  checkout is missing) before any stub runs. So `-s lichee_init` is no longer
  needed. The service PID shows that nothing touched the service (below).
- **TMPDIR leak count: 0** for every executable in both modes (`leaks=0` in
  both VERDICT lines, the `left` columns above).
- **Writes outside `TMPDIR`:** `/home/orion` was already on the board before
  the run. It is left over from an earlier run (45 entries under
  `/home/orion/connected-work/task/target/screen-tests`, dated 00:30 UTC). Its
  file list was unchanged after the run (45 entries, the same `find | sort |
  md5sum`, `9eab42f9...`). With `TAILVISION_SCREEN_TEST_DIR` set, the screen
  tests wrote their PNGs (41 entries) to `$S/screen` inside the scratch dir.
  No test created a compile-time `CARGO_TARGET_TMPDIR` path this time (the
  tmpdir-* items). That leftover `/home/orion` was not created by this run
  and was not removed by it.
- **Service and system, before / after:**

  | check | before (07:19 UTC) | after (08:42 UTC) |
  |---|---|---|
  | `pidof tailvision` | **408** | **408** |
  | start time (`/proc/408/stat` field 22) | 904 | 904 |
  | `/usr/bin/tailvision` | 5789088 bytes, Dec 23 03:38, md5 `8b597df8b4e721f62a8a3a56a9f0ec32` | same md5 |
  | `md5sum` of every file and link under `/usr` and `/etc` (29055 entries) | list md5 `deb48152b9e142624f4a02163ba1cec8` | 29055 entries, same list md5, `diff` empty |

  Nothing was installed and nothing under `/usr` or `/etc` changed.
  `S96tailvision` was not touched, the service was not restarted, nothing was
  flashed. The `/usr`/`/etc` lists were kept inside the scratch dir.
- **Cleanup proof:** after copying `out/` back to the host,
  `rm -rf /root/tv-test-20261224`, then:

  ```
  $ ls -ld /root/tv-test-20261224
  ls: /root/tv-test-20261224: No such file or directory
  $ ls -d /root/tv-test*
  ls: /root/tv-test*: No such file or directory
  $ ls /tmp
  dbus  messages  messages.0  ssdpd.cache
  $ pidof tailvision
  408
  ```

  `ls -A /root` lists the same 27 entries as before the run.
- **Scope:** CPU/ABI result only. It is not a camera, Wi-Fi, gadget or LED
  board result.

### 2.1 Re-run of the unit-test executable at `616565d` (board-rerun-am62p, 2026-12-24)

- **Commit:** `616565d44bed` (tip of `main`, "mp4 tests stay inside TMPDIR ...";
  contains oom-am62p-tests, `aacfdf4`). Only the unit-test executable
  (`tailvision-8dc8c3fca5840c3f`, 10.1 MB) was built and run; no other
  executable and no Track B.
- **Build (host):** `CARGO_BUILD_JOBS=2 cargo test --no-run --release --target
  riscv64gc-unknown-linux-musl --message-format json` (rust-lld; the first
  attempt with all jobs was killed by the host's OOM killer). The executable
  was under `target/riscv64gc-unknown-linux-musl/release/build/tailvision/<hash>/out/`.
- **Board before:** `pidof tailvision` = **408**, `free -m` 128 total, 6 free,
  59 available (before the run, 62 used).
- **Run:** scratch `/root/tv-rerun-am62p` (`exes/`, `out/`, `scratch/`; `/` is
  the 115 GB card, not tmpfs), then
  `sh run.sh -t 900 -w /root/tv-rerun-am62p/scratch /root/tv-rerun-am62p/exes /root/tv-rerun-am62p/out`
  (`run.sh` from `tools/native-test-run/`, at this commit; it gives each run a
  fresh `TMPDIR` under the scratch directory). Both modes ran in that one
  invocation. The board has no `timeout`, so the runner polled
  `/proc/PID/status` VmHWM (0.1 s). The ssh session dropped once during the run;
  the run itself went on and was collected afterwards.
- **Verdict lines printed by `run.sh`:**

```
VERDICT threads=1 passed=854 failed=24 ignored=4 leaks=0
VERDICT threads=default passed=854 failed=24 ignored=4 leaks=0
```

| Executable | Mode | Passed/Failed/Ignored | rc | Wall (s) | Peak RSS (MB) | TMPDIR leaks |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| tailvision | threads=1 | 854/24/4 | 101 | 422.47 | 42.5 (43556 kB) | 0 |
| tailvision | default | 854/24/4 | 101 | 417.86 | 42.7 (43768 kB) | 0 |

  Compared with 2.2 (853 passed/21 failed with the `am62p` prefix skipped,
  28.4 MB peak): the executable now runs whole, with no OOM kill, no
  `NORESULT`, and the peak is 43.6 MB with the 4 `am62p_*` tests included.
- **The tests named in the task, all `ok` in both modes:**
  `screen::region_edge_tests::am62p_rectified_has_no_black_wedge`,
  `am62p_region_clamped_by_the_bottom_edge`,
  `am62p_region_corners_match_the_hand_checked_ones`,
  `am62p_truth_is_the_board_check_region`,
  `led::tests::writes_trigger_files`,
  `led::tests::vanishing_directory_does_not_hang_soft_blink` (and
  `directory_vanishing_does_not_panic`), and
  `web::tests::camera_line_does_not_wait_for_a_capture`. **The 4 `am62p_*`
  tests pass on the board; the OOM of 2.2 is gone** (verified on the board).
  The 128 MB board had a free-memory margin: the service stayed up.
- **Failures (24 in each mode, the same names), sorted:**
  - *Environment, 20 + 1, unchanged from 2.2:* 20 `screen::` fixture tests
    (`low_peak_tests` 2, `multi::candidates` 2, `plausibility` 4,
    `rectify_orientation_tests` 1, `rig_tests` 6, `tests` 5) fail with
    `No such file or directory` on compile-time fixture paths that do not exist
    on the board; and `record_cleanup::tests::kills_a_real_process` (BusyBox
    `argv[0]` dispatch, see 2.2). The runner's `-S` skip does not fix these; the
    handoff on a fixture-root override in section 6 stands.
  - *Not shown to be environment, 3 new vs 2.2:*
    `rpicam_vid::tests::dropping_the_recorder_stops_the_program` (`left == right`
    at src/rpicam_vid.rs:1432), `ignoring_sigint_gets_sigkill_after_the_grace`
    ("SIGINT came first", :1316) and `stop_sends_sigint_and_keeps_the_flushed_tail`
    ("SIGINT must end it: 805 ms", :1285). They are shell stand-ins that trap
    SIGINT. They failed in both modes of the full run, but **all 13
    `rpicam_vid::tests` passed 3 of 3 times when run alone** on the board
    (`--test-threads=1 rpicam_vid::tests`, 3 s each, TMPDIR leaks 0). So they
    depend on something earlier in the full run (order, a signal mask or
    disposition left by another test, or load: load average was about 4 on one
    hart). Cause not found; **recorded as a real failure and handoff** (section 6),
    not as an environment limit. No code was changed.
- **Service and cleanup:** `pidof tailvision` after the runs and after removing
  the scratch directories = **408**, unchanged; `S96tailvision` was not touched
  and nothing was installed or flashed. `/root/tv-rerun-am62p` and the small
  `/root/tv-rerun-am62p-b` used for the 3 isolated `rpicam_vid` runs are
  **removed** (`ls -d /root/tv-rerun*` finds nothing); `/tmp` holds only
  `dbus`, `messages`, `ssdpd.cache`.
- **Scope:** CPU/ABI result only. It is not a camera, Wi-Fi, gadget or LED board
  result.

### 2.2 Re-run at `789643a` (doc-run-2-boards)

- **Commit:** `789643a010d0` (tip of `main`, "record_backend_parity: remove the
  outer tv-parity dir when the test panics early"). It contains every merged
  fix of this plan, including led-tests, web-single-hart, web-load-flaky,
  ffprobe-test-fix, the leak items, the oom items, lichee-init-hermetic,
  fuzz-421-c906 and the board runner.
- **Board:** tailvision-01, LicheeRV Nano W, SG2002 (C906, one hart), 128 MB
  RAM (about 50 MB available while the service runs), Linux 5.10.4, BusyBox
  1.36.1. Run on 2026-12-23, 18:36 to 20:21 UTC.
- **Executables:** 93, which is every `compiler-artifact` with `profile.test` in the
  `--message-format json` output. The three plain bin artifacts
  (`tailvision`, `glitch_scan`, `fake_cvi_still`) were left out; they are
  programs, not test harnesses, and the real `tailvision` binary was not
  started on the board. Nothing was skipped: `lichee_init` ran (see below).
- **Commands:**
  - Host build (rust-lld from `.cargo/config.toml`, no cross GCC; 12m54s):
    `cargo test --no-run --release --target riscv64gc-unknown-linux-musl --message-format json`
  - Copy: `scp <93 executables> root@tailvision-01:/root/ntr2/exes/` and
    `scp tools/native-test-run/run.sh root@tailvision-01:/root/ntr2/`
    (scratch on the SD card, 107.9 GB free; not the 64 MB `/tmp` tmpfs).
  - Run: a launcher started with
    `start-stop-daemon -S -b -m -p /root/ntr2/go.pid -x /bin/sh -- /root/ntr2/go.sh`
    so the run survives the ssh session with SIGINT at its default (the
    launcher's `SigIgn` was `0000000000000001`, SIGHUP only; the first run lost
    3 `rpicam_vid` tests to an ignored SIGINT). The launcher writes 1000 to its
    `oom_score_adj` (inherited by the tests, so the OOM killer picks a test, not
    the service) and runs
    `sh run.sh -w /root/ntr2/scratch /root/ntr2/exes /root/ntr2/out > report.md`.
    The runner runs each executable with `--test-threads=1` and with default
    threads (one hart, so libtest uses one thread in both modes), each with a fresh
    `TMPDIR` and working directory under the scratch directory. No `-t`: the board
    has no `timeout`, and without `-t` the runner can use `time -v`.
  - OOM re-run: `tailvision` and `fuzz_regressions` were OOM-killed in both
    modes (below). They were re-run the same way (fresh `TMPDIR`,
    `/usr/bin/time -v`, `oom_score_adj` 1000), once per mode, with
    `--skip screen::region_edge_tests::am62p`. That filter skips the 4 `am62p_*`
    tests of `src/screen/region_edge_tests.rs` (libtest: "4 filtered out").
- **Peak RSS method:** the runner printed
  `Peak RSS method: /usr/bin/time -v (Maximum resident set size)`. BusyBox
  1.36.1's `time -v` reports **4 times** the real peak: it treats `ru_maxrss`
  (kB on Linux) as 4 KiB pages. Evidence: (a) the OOM killer logged
  `anon-rss:51620kB` for the `fuzz_regressions` process that `time -v` reported
  at 198656 kB (= 4 x 49664); (b) `glitch_stills_crop` re-run through the runner
  with `NATIVE_TEST_RUN_NO_TIME=1` (VmHWM polling) gave 18608 / 18620 kB,
  against 74448 kB from `time -v` (= 4 x 18612). The MB columns below are
  therefore the runner's kB divided by 4 and by 1024. `time -v` also covers
  waited-for children (for example `ffprobe` in `mp4_stream_cases`), so a row
  can show a child's peak.
- **Per-executable table.** Cells are passed/failed/ignored, exit code, wall
  seconds (from `/proc/uptime`), peak RSS in MB (corrected as above) and the
  entries left in `TMPDIR`. `t1` = `--test-threads=1`, `def` = default
  threads. The passed/failed/ignored counts were the same in both modes for all
  93 executables. A `NORESULT` row is an executable that printed no
  `test result:` line; the runner counts it as 1 failed. Its re-run row
  follows it.

| executable | t1 p/f/i | t1 rc | t1 s | t1 MB | t1 left | def p/f/i | def rc | def s | def MB | def left |
|---|---|---|---|---|---|---|---|---|---|---|
| am62p_flicker_sim | 38/0/0 | 0 | 103.96 | 8.6 | 0 | 38/0/0 | 0 | 102.56 | 8.9 | 0 |
| am62p_flicker_variants | 46/0/0 | 0 | 242.26 | 8.9 | 0 | 46/0/0 | 0 | 242.95 | 8.9 | 0 |
| banding_measure_vs_model | 16/0/0 | 0 | 20.27 | 0.9 | 0 | 16/0/0 | 0 | 20.52 | 1.0 | 0 |
| banding_vs_glitch | 38/0/0 | 0 | 94.35 | 6.0 | 0 | 38/0/0 | 0 | 94.79 | 6.0 | 0 |
| camera_lock_cases | 24/0/0 | 0 | 2.81 | 1.1 | 0 | 24/0/0 | 0 | 2.72 | 1.2 | 0 |
| contact_sheet_cases | 19/0/0 | 0 | 8.83 | 8.2 | 0 | 19/0/0 | 0 | 8.65 | 8.2 | 0 |
| encode_params_cases | 14/0/0 | 0 | 0.10 | 0.8 | 0 | 14/0/0 | 0 | 0.02 | 0.8 | 0 |
| event_area_cases | 14/0/0 | 0 | 0.25 | 1.2 | 0 | 14/0/0 | 0 | 0.18 | 1.2 | 0 |
| event_sheet_cases | 42/0/0 | 0 | 12.87 | 6.4 | 0 | 42/0/0 | 0 | 13.05 | 6.4 | 0 |
| exposure_plan_cases | 25/0/0 | 0 | 0.10 | 0.8 | 0 | 25/0/0 | 0 | 0.03 | 0.8 | 0 |
| exposure_plan_modes | 23/0/0 | 0 | 0.10 | 0.8 | 0 | 23/0/0 | 0 | 0.04 | 0.8 | 0 |
| fake_cvi_still | 17/0/0 | 0 | 12.10 | 5.0 | 0 | 17/0/0 | 0 | 12.61 | 5.1 | 0 |
| fetch_recording_script | 1/5/0 | 101 | 0.26 | 0.9 | 0 | 1/5/0 | 101 | 0.06 | 0.9 | 0 |
| file_serve_range | 16/0/0 | 0 | 0.63 | 2.9 | 0 | 16/0/0 | 0 | 0.49 | 2.9 | 0 |
| frame_timing_cases | 28/0/0 | 0 | 0.12 | 0.9 | 0 | 28/0/0 | 0 | 0.04 | 0.9 | 0 |
| fuzz_regressions | 0/1/0 NORESULT | 9 | 218.57 | 48.5 | 0 | 0/1/0 NORESULT | 9 | 216.07 | 50.5 | 0 |
| fuzz_regressions (re-run, `--skip screen::region_edge_tests::am62p`) | 865/30/6 | 101 | 376.21 | 28.4 | 0 | 865/30/6 | 101 | 378.82 | 28.4 | 0 |
| glitch_c5_matrix | 32/0/0 | 0 | 84.27 | 10.6 | 0 | 32/0/0 | 0 | 84.76 | 10.7 | 0 |
| glitch_clip_fixture | 0/2/0 | 101 | 1.01 | 6.1 | 0 | 0/2/0 | 101 | 0.15 | 6.1 | 0 |
| glitch_dark_scene | 29/0/1 | 0 | 97.13 | 25.9 | 0 | 29/0/1 | 0 | 99.27 | 25.8 | 0 |
| glitch_period_robust | 22/0/0 | 0 | 1.85 | 0.9 | 0 | 22/0/0 | 0 | 1.76 | 0.9 | 0 |
| glitch_period_short | 12/0/0 | 0 | 0.09 | 0.7 | 0 | 12/0/0 | 0 | 0.02 | 0.7 | 0 |
| glitch_phase_frames | 31/0/0 | 0 | 205.22 | 6.0 | 0 | 31/0/0 | 0 | 205.60 | 6.0 | 0 |
| glitch_scan | 29/0/0 | 0 | 73.34 | 8.1 | 0 | 29/0/0 | 0 | 73.97 | 8.0 | 0 |
| glitch_scenarios | 33/0/0 | 0 | 339.82 | 10.9 | 0 | 33/0/0 | 0 | 339.31 | 10.9 | 0 |
| glitch_stills_crop | 19/0/0 | 0 | 2.95 | 18.2 | 0 | 19/0/0 | 0 | 3.83 | 18.2 | 0 |
| h264_sps_cases | 36/0/0 | 0 | 0.24 | 0.8 | 0 | 36/0/0 | 0 | 0.15 | 0.8 | 0 |
| http_surface | 0/9/0 | 101 | 0.14 | 1.0 | 0 | 0/9/0 | 101 | 0.05 | 1.0 | 0 |
| image_lichee_build | 0/14/0 | 101 | 0.55 | 1.4 | 0 | 0/14/0 | 101 | 0.36 | 1.4 | 0 |
| image_lichee_console | 0/1/1 | 101 | 0.09 | 1.4 | 0 | 0/1/1 | 101 | 0.02 | 1.2 | 0 |
| image_lichee_fetch | 1/4/1 | 101 | 0.25 | 0.9 | 0 | 1/4/1 | 101 | 0.14 | 1.0 | 0 |
| image_lichee_ttygs0 | 0/3/0 | 101 | 0.08 | 0.8 | 0 | 0/3/0 | 101 | 0.02 | 0.8 | 0 |
| install_lichee_script | 1/5/0 | 101 | 0.15 | 0.9 | 0 | 1/5/0 | 101 | 0.12 | 1.0 | 0 |
| licences | 11/0/0 | 0 | 0.10 | 0.8 | 0 | 11/0/0 | 0 | 0.01 | 0.8 | 0 |
| lichee_boot | 1/6/0 | 101 | 0.12 | 0.9 | 0 | 1/6/0 | 101 | 0.04 | 0.9 | 0 |
| lichee_init | 0/17/0 | 101 | 0.25 | 0.9 | 0 | 0/17/0 | 101 | 0.14 | 0.9 | 0 |
| lichee_install | 0/3/0 | 101 | 0.18 | 0.9 | 0 | 0/3/0 | 101 | 0.11 | 0.9 | 0 |
| lichee_s25_patch | 0/10/0 | 101 | 0.15 | 1.0 | 0 | 0/10/0 | 101 | 0.08 | 1.0 | 0 |
| lichee_s95 | 0/12/0 | 101 | 0.17 | 0.8 | 0 | 0/12/0 | 101 | 0.10 | 0.8 | 0 |
| lichee_wifi_log | 0/11/0 | 101 | 0.15 | 0.9 | 0 | 0/11/0 | 101 | 0.07 | 1.0 | 0 |
| luma_region_cases | 27/0/0 | 0 | 1.27 | 8.2 | 0 | 27/0/0 | 0 | 1.20 | 8.3 | 0 |
| mcp_content_cases | 21/0/0 | 0 | 0.28 | 5.2 | 0 | 21/0/0 | 0 | 0.12 | 5.2 | 0 |
| mp4_ffprobe | 9/0/0 | 0 | 35.83 | 11.2 | 0 | 9/0/0 | 0 | 31.14 | 10.5 | 0 |
| mp4_memory | 8/0/0 | 0 | 14.70 | 9.4 | 0 | 8/0/0 | 0 | 16.99 | 10.4 | 0 |
| mp4_probe_cases | 29/0/0 | 0 | 6.67 | 9.8 | 0 | 29/0/0 | 0 | 4.98 | 9.9 | 0 |
| mp4_probe_edge | 20/0/0 | 0 | 6.38 | 9.7 | 0 | 20/0/0 | 0 | 4.50 | 9.6 | 0 |
| mp4_roundtrip | 20/0/0 | 0 | 12.00 | 11.2 | 0 | 20/0/0 | 0 | 11.31 | 10.2 | 0 |
| mp4_stream_cases | 8/0/0 | 0 | 21.05 | 12.6 | 0 | 8/0/0 | 0 | 25.82 | 13.4 | 0 |
| occlusion_cases | 11/0/0 | 0 | 0.67 | 6.2 | 0 | 11/0/0 | 0 | 0.63 | 6.2 | 0 |
| pi_build_image | 2/24/0 | 101 | 0.48 | 1.0 | 0 | 2/24/0 | 101 | 0.26 | 1.0 | 0 |
| pi_cli | 0/5/0 | 101 | 0.09 | 0.8 | 0 | 0/5/0 | 101 | 0.02 | 0.8 | 0 |
| pi_firstboot_unit | 0/3/0 | 101 | 0.08 | 0.8 | 0 | 0/3/0 | 101 | 0.02 | 0.8 | 0 |
| pi_image_env | 1/2/0 | 101 | 0.08 | 0.8 | 0 | 1/2/0 | 101 | 0.01 | 0.8 | 0 |
| pi_install | 2/9/0 | 101 | 0.33 | 1.0 | 0 | 2/9/0 | 101 | 0.24 | 1.0 | 0 |
| pi_install_script | 0/3/0 | 101 | 0.17 | 0.9 | 0 | 0/3/0 | 101 | 0.10 | 0.9 | 0 |
| pi_record_contract | 12/0/0 | 0 | 4.31 | 9.9 | 0 | 12/0/0 | 0 | 5.97 | 10.0 | 0 |
| pi_record_modes | 0/4/0 | 101 | 0.14 | 0.9 | 0 | 0/4/0 | 101 | 0.04 | 0.9 | 0 |
| pi_service_unit | 0/3/0 | 101 | 0.09 | 0.8 | 0 | 0/3/0 | 101 | 0.01 | 0.8 | 0 |
| pi_touch_hid | 0/7/0 | 101 | 0.09 | 0.8 | 0 | 0/7/0 | 101 | 0.02 | 0.8 | 0 |
| pi_update_via_bridge | 0/11/0 | 101 | 0.67 | 1.6 | 0 | 0/11/0 | 101 | 0.43 | 1.6 | 0 |
| readme_record_parity | 0/13/1 | 101 | 0.10 | 0.8 | 0 | 0/13/1 | 101 | 0.03 | 0.8 | 0 |
| record_backend_parity | 9/2/0 | 101 | 4.12 | 10.0 | 0 | 9/2/0 | 101 | 4.40 | 9.8 | 0 |
| record_caps_messages | 30/0/0 | 0 | 0.25 | 0.8 | 0 | 30/0/0 | 0 | 0.10 | 0.8 | 0 |
| record_check_script | 3/3/0 | 101 | 0.63 | 8.7 | 0 | 3/3/0 | 101 | 0.31 | 9.3 | 0 |
| record_cleanup_cases | 12/3/0 | 101 | 0.96 | 0.9 | 0 | 12/3/0 | 101 | 0.87 | 0.9 | 0 |
| record_fake_e2e | 8/1/0 | 101 | 3.49 | 9.1 | 0 | 8/1/0 | 101 | 3.26 | 9.2 | 0 |
| record_headers_cases | 10/0/0 | 0 | 0.13 | 0.9 | 0 | 10/0/0 | 0 | 0.05 | 0.9 | 0 |
| record_headers_fps | 0/2/0 | 101 | 0.16 | 0.9 | 0 | 0/2/0 | 101 | 0.03 | 0.9 | 0 |
| record_meta_cases | 19/0/0 | 0 | 3.19 | 12.1 | 0 | 19/0/0 | 0 | 1.67 | 12.1 | 0 |
| record_params_cases | 20/0/0 | 0 | 0.12 | 0.9 | 0 | 20/0/0 | 0 | 0.03 | 1.0 | 0 |
| record_preflight_cases | 15/0/0 | 0 | 0.12 | 0.8 | 0 | 15/0/0 | 0 | 0.05 | 0.8 | 0 |
| record_progress_cases | 14/0/0 | 0 | 0.72 | 0.9 | 0 | 14/0/0 | 0 | 0.64 | 1.0 | 0 |
| record_query_cases | 21/0/3 | 0 | 0.12 | 0.9 | 0 | 21/0/3 | 0 | 0.03 | 1.0 | 0 |
| record_queue_stress | 12/0/0 | 0 | 6.48 | 0.8 | 0 | 12/0/0 | 0 | 6.40 | 0.8 | 0 |
| record_report_am62p | 8/0/1 | 0 | 0.11 | 0.9 | 0 | 8/0/1 | 0 | 0.03 | 0.9 | 0 |
| record_report_noise | 10/0/0 | 0 | 0.10 | 0.8 | 0 | 10/0/0 | 0 | 0.02 | 0.8 | 0 |
| record_report_size | 9/0/0 | 0 | 0.12 | 1.2 | 0 | 9/0/0 | 0 | 0.04 | 1.2 | 0 |
| record_report_wire | 0/3/0 | 101 | 0.15 | 1.1 | 0 | 0/3/0 | 101 | 0.03 | 1.1 | 0 |
| record_soak_script | 0/5/0 | 101 | 0.14 | 0.9 | 0 | 0/5/0 | 101 | 0.07 | 0.9 | 0 |
| record_tool_schema | 0/5/0 | 101 | 0.11 | 0.9 | 0 | 0/5/0 | 101 | 0.02 | 0.9 | 0 |
| record_unsupported_replies | 34/0/2 | 0 | 0.24 | 0.9 | 0 | 34/0/2 | 0 | 0.12 | 0.9 | 0 |
| record_until_event_script | 1/4/0 | 101 | 0.12 | 0.9 | 0 | 1/4/0 | 101 | 0.04 | 0.9 | 0 |
| record_wire_cases | 5/3/0 | 101 | 0.24 | 1.2 | 0 | 5/3/0 | 101 | 0.12 | 1.2 | 0 |
| recordings_retention | 25/0/0 | 0 | 0.73 | 0.8 | 0 | 25/0/0 | 0 | 0.44 | 0.8 | 0 |
| refresh_measure_cases | 21/0/0 | 0 | 19.71 | 7.4 | 0 | 21/0/0 | 0 | 19.44 | 7.4 | 0 |
| scene_motion_cases | 16/0/0 | 0 | 1.73 | 0.8 | 0 | 16/0/0 | 0 | 1.84 | 0.8 | 0 |
| score_csv_cases | 15/0/2 | 0 | 5.49 | 4.6 | 0 | 15/0/2 | 0 | 5.41 | 4.7 | 0 |
| score_plot_cases | 13/0/0 | 0 | 0.47 | 2.1 | 0 | 13/0/0 | 0 | 0.35 | 2.2 | 0 |
| sensor_modes_cases | 19/0/0 | 0 | 0.10 | 0.7 | 0 | 19/0/0 | 0 | 0.02 | 0.7 | 0 |
| setup_page | 8/0/0 | 0 | 0.09 | 0.6 | 0 | 8/0/0 | 0 | 0.02 | 0.7 | 0 |
| still_while_record | 0/2/0 | 101 | 0.11 | 0.9 | 0 | 0/2/0 | 101 | 0.03 | 0.9 | 0 |
| tailvision | 0/1/0 NORESULT | 9 | 217.00 | 50.7 | 0 | 0/1/0 NORESULT | 9 | 218.92 | 50.7 | 0 |
| tailvision (re-run, `--skip screen::region_edge_tests::am62p`) | 853/21/4 | 101 | 370.47 | 28.0 | 0 | 853/21/4 | 101 | 382.83 | 28.2 | 0 |
| tv02_fixture_limits | 0/2/0 | 101 | 0.31 | 1.1 | 0 | 0/2/0 | 101 | 0.01 | 1.1 | 0 |
| tvr1_robustness | 34/0/0 | 0 | 20.89 | 10.6 | 0 | 34/0/0 | 0 | 20.65 | 10.7 | 0 |

- **Totals:** the runner's totals (before the OOM re-run): `--test-threads=1`
  1179 passed, 223 failed, 12 ignored, 1919.8 s of summed wall time; default
  threads 1179 / 223 / 12, 1914.2 s. With the two `NORESULT` rows replaced by
  their re-runs: **2897 passed, 272 failed, 22 ignored in each mode**, plus 4
  `am62p_*` tests per unit-test executable not run (8 per mode). Summed wall
  time with the re-runs is 2230.9 s (t1) and 2240.8 s (default). 54
  executables have no failure, 39 have failures. Highest corrected peak RSS:
  `tailvision` and `fuzz_regressions` at about 50 MB when they were
  OOM-killed, 28.4 MB in their re-runs, then `glitch_dark_scene` at 25.9 MB.
  Longest run: `fuzz_regressions` re-run (about 378 s), then `glitch_scenarios`
  with one thread (339.8 s).
- **Verdict lines**, exactly as the runner printed them (main run, all 93
  executables, the two OOM-killed ones counted as 1 failed each):

  ```
  VERDICT threads=1 passed=1179 failed=223 ignored=12 leaks=0
  VERDICT threads=default passed=1179 failed=223 ignored=12 leaks=0
  ```

  The OOM re-runs printed these libtest lines (the runner was not used for them,
  so it printed no VERDICT for them):

  ```
  tailvision        t1:  test result: FAILED. 853 passed; 21 failed; 4 ignored; 0 measured; 4 filtered out; finished in 370.34s
  tailvision        def: test result: FAILED. 853 passed; 21 failed; 4 ignored; 0 measured; 4 filtered out; finished in 382.82s
  fuzz_regressions  t1:  test result: FAILED. 865 passed; 30 failed; 6 ignored; 0 measured; 4 filtered out; finished in 375.94s
  fuzz_regressions  def: test result: FAILED. 865 passed; 30 failed; 6 ignored; 0 measured; 4 filtered out; finished in 378.81s
  ```

  The runner's polling cross-check on `glitch_stills_crop` and `mp4_stream_cases`
  printed `VERDICT threads=1 passed=27 failed=0 ignored=0 leaks=0` and
  `VERDICT threads=default passed=27 failed=0 ignored=0 leaks=0`.
- **The tests this plan fixed:**
  - `led::tests::writes_trigger_files`: **passed**, in both modes, in both
    `tailvision` and `fuzz_regressions` (main run and re-run).
  - `led::tests::vanishing_directory_does_not_hang_soft_blink`: **passed**,
    same runs.
  - `web::tests::camera_line_does_not_wait_for_a_capture`: **passed** on the
    single hart in all 4 re-runs (`tailvision` and `fuzz_regressions`, both
    modes). In the main run the executables were killed in `screen::` before
    reaching `web::`, so the re-runs are the only board result for it.
  - Also passed in all 4 re-runs: `web::tests::disconnect_mid_capture_leaves_nothing_holding_the_camera`,
    `v4l2::m2m::tests::from_timeval_clamps_each_field_on_its_own`,
    `gadget::sequence_tests::short_write_is_an_error_naming_both_lengths`,
    `v4l2::tests::xioctl_reports_the_os_error_of_a_closed_descriptor` and
    `libcamera::tests::capture_success_reads_and_removes_the_metadata`. All 15
    `rpicam_vid` tests passed in all 4 re-runs (SIGINT at its default, see
    Commands).
  - `mp4_stream_cases::mp4_ffprobe_accepts_streamed_vfr_output`: **passed** in
    both modes against the board's ffprobe 4.4.4 (`/usr/bin/ffprobe`), after
    ffprobe-test-fix (`10a5e2b`). See 4b.
- **Failures, environment (all 272 per mode):** each one traces to how the board
  run is staged, not to the CPU. The classes follow qemu-rehearsal's sorting
  (compile-time host paths; spawn-the-binary tests; BusyBox `argv[0]`
  dispatch). Its qemu-only classes did not show up on the board: the
  `xioctl` ENOTTY and `libcamera` timeout tests pass here, and its class C
  (collisions from concurrent modes) cannot occur because the modes ran one
  after the other.
  - *Compile-time host paths, missing checkout* (`env!("CARGO_MANIFEST_DIR")`
    points to `/home/orion/connected-work/task`, which has no checkout on the
    board): `No such file or directory` / `sh: can't open '.../deploy/*.sh'`
    for the deploy and init scripts (`fetch_recording_script`,
    `image_lichee_*`, `install_lichee_script`, `lichee_boot`, `lichee_init`,
    `lichee_install`, `lichee_s25_patch`, `lichee_s95`, `lichee_wifi_log`,
    `pi_build_image`, `pi_image_env`, `pi_install`, `pi_install_script`,
    `pi_update_via_bridge`, `pi_record_modes`, `record_check_script`,
    `record_soak_script`, `record_until_event_script`), the unit and service
    files and `src/gadget.rs` (`pi_firstboot_unit`, `pi_service_unit`,
    `pi_touch_hid`, `pi_cli`), README files (`readme_record_parity`), the
    fixtures (`glitch_clip_fixture`, `tv02_fixture_limits`, and the 21
    `screen::` fixture tests in each unit-test executable: `screen::tests`,
    `screen::rig_tests`, `screen::plausibility`, `screen::multi::candidates`,
    `screen::low_peak_tests`, `screen::rectify_orientation_tests`) and the
    fuzz seeds (`fuzz_regressions` `reg_*::seeds_pass`).
  - *Spawn-the-binary tests* (qemu-rehearsal's 44 tests that it could not
    rehearse without `binfmt_misc`): the `tailvision` server binary is not at
    its compile-time path `target/riscv64gc-unknown-linux-musl/release/tailvision`,
    so `spawn tailvision: NotFound` in `http_surface` (9), `record_tool_schema`
    (5), `pi_cli` (4), `record_report_wire` (3), `record_wire_cases` (3),
    `record_headers_fps` (2), `still_while_record` (2), `record_fake_e2e` (1),
    `record_backend_parity` (2, inner run) and 4 `reg_http_api` / `reg_mcp_http`
    tests in `fuzz_regressions`, including
    `reg_http_api::malformed_host_gets_421_not_403` (fuzz-421-c906). These tests
    never reached their assertions, so the board still has not proved them.
  - *BusyBox `argv[0]` dispatch*: `record_cleanup_cases` (3) and
    `record_cleanup::tests::kills_a_real_process` (in both unit-test
    executables) start `sh` under another `argv[0]` as stand-ins; BusyBox
    answers `tvcase-gone-<pid>: applet not found`, so no stand-in process exists.
  - *128 MB RAM (OOM)*: the OOM killer took the test process at about 50 MB
    anon RSS during `screen::region_edge_tests::am62p_rectified_has_no_black_wedge`
    in `tailvision` and `fuzz_regressions`, both modes. There were 6 kills in `dmesg`:
    4 in the main run and 2 in a first re-run attempt of `tailvision` (t1) that
    skipped one test at a time. That attempt was killed again in
    `am62p_rectified_has_no_black_wedge`, then, with it skipped, in
    `am62p_region_clamped_by_the_bottom_edge`. It was stopped and replaced by
    the prefix skip. The 4 `am62p_*` tests decode the 4608x2592 fixture embedded
    with `include_bytes!` (36 MB as RGB) and rectify it; with the service
    running the board has about 50 MB available. The service was not touched
    (`oom_score_adj` 0, PID unchanged). This is a limit of the 128 MB board, not
    of the CPU; it is a handoff (section 6).
- **Failures, real:** **none**. No failure was a wrong value, a timeout or a
  hang.
- **`lichee_init`:** run, not skipped. lichee-init-hermetic's `killall` /
  `pidof` stubs only touch processes whose environment carries the rig's
  `STUB_DIR` (`tests/lichee_init.rs`, the `grep -qxF "STUB_DIR=$STUB_DIR"`
  filter), so they cannot signal the live service. On this board all 17 tests
  panic at `fs::read_to_string(SCRIPT)` (`tests/lichee_init.rs:134`, the
  `deploy/lichee` init script is not on the board) after the rig directory and
  stubs are written and before any stub runs. So the guard's cleanup path was
  exercised, but the stubs themselves were not.
- **Temp-dir leak count (entries left in `TMPDIR`):** **0 for every executable
  in both modes**, including `lichee_init` 0, `lichee_s95` 0 and
  `pi_build_image` 0. All three fail early here, which is exactly the
  early-panic path the leak fixes guard. `image_lichee_build`, `http_surface`,
  `record_backend_parity` and `record_tool_schema`, which left 14 / 8 / 1 / 1
  on rpi5 (3.1), now leave 0 after leak-image-lichee-build, leak-http-surface,
  leak-record-parity and leak-record-schema, as measured on rpi5 at `1b99563` (3.0). The OOM re-runs also left 0.
- **Writes outside `TMPDIR`:** the runner only counts `TMPDIR`. Running as
  root, tests also created their compile-time paths under
  `/home/orion/connected-work/task/target/`: `CARGO_TARGET_TMPDIR`
  (`riscv64gc-unknown-linux-musl/tmp/`: `inst*`, `mp4_*`, `record-wire-*`,
  `record-report-wire-*`, `record-headers-fps-*`, `record-fake-e2e-*`,
  `still-while-record-*`, `refresh`, `restore*`) and the screen-test PNG dir
  `target/screen-tests/` (no `TAILVISION_SCREEN_TEST_DIR` was set). The tree
  already existed from earlier board runs (oldest entry 2026-12-22 20:21, 137
  entries); this run added or touched 316. It held only test output and was
  removed with the scratch directory (see cleanup).
- **Service and system, before / after:**

  | check | before (18:34 UTC) | after (20:21 UTC) |
  |---|---|---|
  | `pidof tailvision` | 1454 | 1454 |
  | start time (`/proc/1454/stat` field 22) | 2724151 | 2724151 |
  | `/usr/bin/tailvision` | 5789088 bytes, 2026-12-23 03:38:58, md5 `8b597df8...` | same |
  | `md5sum` of every file and link under `/usr` and `/etc` (29055 entries) | list md5 `deb48152b9e142624f4a02163ba1cec8` | identical (`diff` empty, same list md5) |

  `/etc/resolv.conf` was rewritten at 19:48 during the run (udhcpc lease
  renewal, expected) with the same content (md5 `1b7775f4...` before and
  after). Nothing was installed and the service was not restarted.
- **Cleanup proof:** after copying the logs back, `rm -rf /root/ntr2 /home/orion`, then:

  ```
  $ ls -ld /root/ntr2 /home/orion
  ls: /root/ntr2: No such file or directory
  ls: /home/orion: No such file or directory
  $ ls -A /root
  .ash_history .ssh S05tailvision-boot S24tailvision-aiclevel S25.baseline S26tailvision-wifilog S95tailscaled S95tailscaled.orig S96tailvision S96tailvision.orig cap.sh cvi-still.test initd-final initd-levels initd-new initd-orig mcp.err mcp.lat patch-s25wifimod pre506 restart.log rs.out rs.sh shot.lat syslogd.default tv-prev v01
  $ pidof tailvision
  1454
  ```

  `/root` lists the same entries as before the run.
- **Scope:** CPU/ABI result only. It is not a camera, Wi-Fi, gadget or LED board result.

### 2.3 First run (board-lichee), commit `884f929`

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
  - `mp4_stream_cases::mp4_ffprobe_accepts_streamed_vfr_output` failed against
    the board's ffprobe 4.4.4. At the time this run guessed tool-version
    strictness. That guess was wrong: it was a real test bug on every host with
    ffprobe (the test asserted an empty stderr while the synthetic NAL units
    make ffprobe warn; see 4b). ffprobe-test-fix (`10a5e2b`) fixed it, and the
    test passes on this board in 2.1.
- **Failures, real:** none seen at the time. The ffprobe failure above later
  turned out to be a real test bug, not a riscv64 one (4b).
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
  in the handoff; the report states the removal.) A
  `/home/orion/connected-work/task/target` tree of compile-time-path test output
  dated 2026-12-22 20:21 was still on the board when 2.2 started. It was
  removed in 2.1.

## 3. Track B: rpi5 (AArch32 on a Cortex-A76)

Three runs are recorded. The re-run at `1b99563` (board-rerun-rpi5, 3.0) is the current result; the
earlier re-run (3.1, board-doc-arm) and the first run (3.2, board-rpi5) are kept below it for comparison.

### 3.0 Re-run at `1b99563` (board-rerun-rpi5)

- **Commit:** `1b99563ff329` (tip of `main`, "record_fake_e2e and
  still_while_record stay inside TMPDIR ..."). It contains the four leak fixes
  (leak-image-lichee-build, leak-http-surface, leak-record-parity,
  leak-record-schema), lichee-init-hermetic, fuzz-421-c906, rectify-flip and
  the board runner as merged. This replaces 3.1 as the current rpi5 result.
- **Board:** rpi5, Raspberry Pi 5 (Cortex-A76, 4 cores, 8 GB), 16 KiB-page
  aarch64 kernel running the armv6 musl executables in AArch32. Run on
  2026-12-23/24. Logged in as `signal-slot` (not root: the key for this lease
  is that user, and `/root` is not readable), scratch
  `/home/signal-slot/ntr3`.
- **Executables:** 93 (every `compiler-artifact` with `profile.test` in the
  `--message-format json` output; the host build took 5m48s). All 93 ran in
  both modes and printed a `test result:` line. Nothing was skipped
  (`Skipped: none`; `lichee_init` ran).
- **Commands:**
  - Host build:
    `cargo test --no-run --release --target arm-unknown-linux-musleabihf --message-format json`
  - Copy: the 93 executables (103 MB, each lives in its own
    `target/.../build/tailvision/<hash>/out/` directory, so they were tarred
    with `tar ch` through a staging directory of symlinks) to
    `signal-slot@rpi5:ntr3/exes/` over ssh, and `tools/native-test-run/run.sh`
    to `ntr3/`. No repository checkout was staged (unlike 3.1), so tests with
    compile-time host paths fail as environment failures.
  - Run on the board: `sh run.sh -t 900 -w $S/scratch $S/exes $S/out > report.md`
    (`S=/home/signal-slot/ntr3`). The runner runs each executable with
    `--test-threads=1` and with default threads (4), each with a fresh `TMPDIR`
    and working directory under `scratch`. Started from a small python3
    launcher that resets SIGINT to default, detaches (`setsid`) and redirects
    stdio. Wall time of the run: 15m01s (00:47:48 to 00:02:49 UTC next day).
  - A first identical run (started with a plain `setsid nohup sh -c ... &`)
    gave the same counts and verdicts (19m33s, `leaks=0`); it was discarded
    and replaced by the run above. Both hit the runner artefact described
    under "Failures, environment".
- **Peak RSS method:** the board has no `/usr/bin/time`, so the runner printed
  `Peak RSS method: poll /proc/PID/status VmHWM` (every 0.1 s). A very short
  run can under-report. No BusyBox correction is needed (Raspberry Pi OS).
  `-t 900` forces the poll path.
- **Verdict lines** (exactly as the runner printed them):
  ```
  VERDICT threads=1 passed=2891 failed=286 ignored=22 leaks=0
  VERDICT threads=default passed=2891 failed=286 ignored=22 leaks=0
  ```
  Counts are identical in both modes for all 93 executables. Summed
  per-executable wall time: 593 s with `--test-threads=1`, 305 s with default
  threads. Highest peak RSS: `fuzz_regressions` (112 MB, one thread; 202 MB,
  default threads). 52 executables have no failure, 41 have failures.
- **Per-executable table** (passed/failed/ignored, exit code, wall seconds,
  peak RSS in MB, entries left in `TMPDIR`; `left` is `t1/def`):

| executable | t1 p/f/i | t1 rc | t1 s | t1 MB | def p/f/i | def rc | def s | def MB | leaks t1/def |
|---|---|---|---|---|---|---|---|---|---|
| am62p_flicker_sim | 38/0/0 | 0 | 13.04 | 9.2 | 38/0/0 | 0 | 6.21 | 16.7 | 0/0 |
| am62p_flicker_variants | 46/0/0 | 0 | 31.09 | 9.7 | 46/0/0 | 0 | 8.88 | 27.9 | 0/0 |
| banding_measure_vs_model | 16/0/0 | 0 | 2.45 | 1.1 | 16/0/0 | 0 | 0.95 | 1.6 | 0/0 |
| banding_vs_glitch | 38/0/0 | 0 | 11.18 | 6.9 | 38/0/0 | 0 | 5.60 | 10.8 | 0/0 |
| camera_lock_cases | 24/0/0 | 0 | 2.66 | 1.2 | 24/0/0 | 0 | 2.35 | 1.4 | 0/0 |
| contact_sheet_cases | 19/0/0 | 0 | 0.93 | 8.4 | 19/0/0 | 0 | 0.42 | 18.8 | 0/0 |
| encode_params_cases | 14/0/0 | 0 | 0.10 | 0.9 | 14/0/0 | 0 | 0.10 | 1.0 | 0/0 |
| event_area_cases | 14/0/0 | 0 | 0.10 | 0.9 | 14/0/0 | 0 | 0.10 | 1.1 | 0/0 |
| event_sheet_cases | 42/0/0 | 0 | 1.23 | 6.3 | 42/0/0 | 0 | 0.52 | 9.9 | 0/0 |
| exposure_plan_cases | 25/0/0 | 0 | 0.10 | 0.9 | 25/0/0 | 0 | 0.10 | 1.0 | 0/0 |
| exposure_plan_modes | 23/0/0 | 0 | 0.11 | 0.9 | 23/0/0 | 0 | 0.10 | 1.0 | 0/0 |
| fake_cvi_still | 17/0/0 | 0 | 0.82 | 4.5 | 17/0/0 | 0 | 0.82 | 4.5 | 0/0 |
| fetch_recording_script | 1/5/0 | 101 | 0.10 | 0.9 | 1/5/0 | 101 | 0.10 | 1.0 | 0/0 |
| file_serve_range | 16/0/0 | 0 | 0.10 | 1.5 | 16/0/0 | 0 | 0.11 | 1.9 | 0/0 |
| frame_timing_cases | 28/0/0 | 0 | 0.10 | 1.0 | 28/0/0 | 0 | 0.10 | 1.1 | 0/0 |
| fuzz_regressions | 867/32/6 | 101 | 150.69 | 112.4 | 867/32/6 | 101 | 59.30 | 202.5 | 0/0 |
| glitch_c5_matrix | 32/0/0 | 0 | 10.47 | 11.1 | 32/0/0 | 0 | 5.46 | 20.8 | 0/0 |
| glitch_clip_fixture | 2/0/0 | 0 | 0.10 | 0.0 | 2/0/0 | 0 | 0.10 | 0.0 | 0/0 |
| glitch_dark_scene | 29/0/1 | 0 | 12.41 | 26.6 | 29/0/1 | 0 | 5.71 | 31.3 | 0/0 |
| glitch_period_robust | 22/0/0 | 0 | 0.31 | 1.1 | 22/0/0 | 0 | 0.21 | 1.1 | 0/0 |
| glitch_period_short | 12/0/0 | 0 | 0.10 | 0.9 | 12/0/0 | 0 | 0.10 | 1.0 | 0/0 |
| glitch_phase_frames | 31/0/0 | 0 | 30.15 | 6.5 | 31/0/0 | 0 | 8.64 | 10.1 | 0/0 |
| glitch_scan | 29/0/0 | 0 | 9.54 | 6.9 | 29/0/0 | 0 | 5.53 | 11.0 | 0/0 |
| glitch_scenarios | 33/0/0 | 0 | 29.12 | 11.9 | 33/0/0 | 0 | 8.67 | 25.3 | 0/0 |
| glitch_stills_crop | 19/0/0 | 0 | 0.31 | 17.6 | 19/0/0 | 0 | 0.21 | 45.5 | 0/0 |
| h264_sps_cases | 36/0/0 | 0 | 0.10 | 1.0 | 36/0/0 | 0 | 0.10 | 1.1 | 0/0 |
| http_surface | 0/9/0 | 101 | 0.10 | 1.1 | 0/9/0 | 101 | 0.10 | 1.1 | 0/0 |
| image_lichee_build | 0/14/0 | 101 | 0.10 | 1.0 | 0/14/0 | 101 | 0.10 | 1.0 | 0/0 |
| image_lichee_console | 0/1/1 | 101 | 0.10 | 0.9 | 0/1/1 | 101 | 0.10 | 0.9 | 0/0 |
| image_lichee_fetch | 1/4/1 | 101 | 0.10 | 0.8 | 1/4/1 | 101 | 0.10 | 1.0 | 0/0 |
| image_lichee_ttygs0 | 0/3/0 | 101 | 0.10 | 0.0 | 0/3/0 | 101 | 0.10 | 0.0 | 0/0 |
| install_lichee_script | 1/5/0 | 101 | 0.10 | 0.9 | 1/5/0 | 101 | 0.10 | 0.9 | 0/0 |
| licences | 11/0/0 | 0 | 0.10 | 0.9 | 11/0/0 | 0 | 0.10 | 1.0 | 0/0 |
| lichee_boot | 1/6/0 | 101 | 0.10 | 0.9 | 1/6/0 | 101 | 0.10 | 1.0 | 0/0 |
| lichee_init | 0/17/0 | 101 | 0.10 | 1.0 | 0/17/0 | 101 | 0.10 | 1.0 | 0/0 |
| lichee_install | 0/3/0 | 101 | 0.11 | 0.9 | 0/3/0 | 101 | 0.11 | 0.9 | 0/0 |
| lichee_s25_patch | 0/10/0 | 101 | 0.10 | 1.0 | 0/10/0 | 101 | 0.10 | 1.0 | 0/0 |
| lichee_s95 | 0/12/0 | 101 | 0.10 | 1.0 | 0/12/0 | 101 | 0.10 | 1.0 | 0/0 |
| lichee_wifi_log | 0/11/0 | 101 | 0.10 | 0.9 | 0/11/0 | 101 | 0.11 | 1.0 | 0/0 |
| luma_region_cases | 27/0/0 | 0 | 0.20 | 8.0 | 27/0/0 | 0 | 0.11 | 3.5 | 0/0 |
| mcp_content_cases | 21/0/0 | 0 | 0.10 | 1.4 | 21/0/0 | 0 | 0.10 | 1.2 | 0/0 |
| mp4_ffprobe | 9/0/0 | 0 | 0.21 | 1.2 | 9/0/0 | 0 | 0.21 | 1.2 | 0/0 |
| mp4_memory | 8/0/0 | 0 | 0.31 | 1.1 | 8/0/0 | 0 | 0.21 | 1.5 | 0/0 |
| mp4_probe_cases | 29/0/0 | 0 | 16.76 | 1.0 | 29/0/0 | 0 | 14.49 | 1.1 | 0/0 |
| mp4_probe_edge | 20/0/0 | 0 | 16.37 | 1.0 | 20/0/0 | 0 | 14.23 | 1.0 | 0/0 |
| mp4_roundtrip | 13/7/0 | 101 | 16.34 | 1.2 | 13/7/0 | 101 | 16.03 | 1.2 | 0/0 |
| mp4_stream_cases | 6/2/0 | 101 | 0.20 | 1.1 | 6/2/0 | 101 | 0.21 | 1.2 | 0/0 |
| occlusion_cases | 11/0/0 | 0 | 0.10 | 1.2 | 11/0/0 | 0 | 0.10 | 1.7 | 0/0 |
| pi_build_image | 1/25/0 | 101 | 0.52 | 1.1 | 1/25/0 | 101 | 0.41 | 1.1 | 0/0 |
| pi_cli | 0/5/0 | 101 | 0.11 | 0.9 | 0/5/0 | 101 | 0.10 | 0.9 | 0/0 |
| pi_firstboot_unit | 0/3/0 | 101 | 0.10 | 0.0 | 0/3/0 | 101 | 0.10 | 0.0 | 0/0 |
| pi_image_env | 1/2/0 | 101 | 0.10 | 0.0 | 1/2/0 | 101 | 0.10 | 0.0 | 0/0 |
| pi_install | 2/9/0 | 101 | 0.10 | 1.0 | 2/9/0 | 101 | 0.10 | 1.0 | 0/0 |
| pi_install_script | 0/3/0 | 101 | 0.10 | 0.9 | 0/3/0 | 101 | 0.10 | 0.9 | 0/0 |
| pi_record_contract | 12/0/0 | 0 | 14.20 | 1.1 | 12/0/0 | 0 | 16.28 | 1.1 | 0/0 |
| pi_record_modes | 0/4/0 | 101 | 0.10 | 1.0 | 0/4/0 | 101 | 0.11 | 1.1 | 0/0 |
| pi_service_unit | 0/3/0 | 101 | 0.10 | 0.0 | 0/3/0 | 101 | 0.10 | 0.0 | 0/0 |
| pi_touch_hid | 0/7/0 | 101 | 0.10 | 0.9 | 0/7/0 | 101 | 0.10 | 1.0 | 0/0 |
| pi_update_via_bridge | 0/11/0 | 101 | 0.11 | 0.9 | 0/11/0 | 101 | 0.11 | 1.0 | 0/0 |
| readme_record_parity | 0/13/1 | 101 | 0.10 | 0.9 | 0/13/1 | 101 | 0.11 | 1.0 | 0/0 |
| record_backend_parity | 9/2/0 | 101 | 16.48 | 1.1 | 9/2/0 | 101 | 14.11 | 1.1 | 0/0 |
| record_caps_messages | 30/0/0 | 0 | 0.11 | 0.9 | 30/0/0 | 0 | 0.10 | 1.0 | 0/0 |
| record_check_script | 3/3/0 | 101 | 0.11 | 0.9 | 3/3/0 | 101 | 0.11 | 1.0 | 0/0 |
| record_cleanup_cases | 15/0/0 | 0 | 0.83 | 1.0 | 15/0/0 | 0 | 0.31 | 1.0 | 0/0 |
| record_fake_e2e | 8/1/0 | 101 | 16.28 | 1.1 | 8/1/0 | 101 | 16.59 | 1.1 | 0/0 |
| record_headers_cases | 10/0/0 | 0 | 0.10 | 1.0 | 10/0/0 | 0 | 0.10 | 1.0 | 0/0 |
| record_headers_fps | 0/2/0 | 101 | 0.11 | 0.0 | 0/2/0 | 101 | 0.11 | 0.0 | 0/0 |
| record_meta_cases | 19/0/0 | 0 | 5.75 | 9.2 | 19/0/0 | 0 | 5.14 | 9.0 | 0/0 |
| record_params_cases | 20/0/0 | 0 | 0.11 | 1.0 | 20/0/0 | 0 | 0.10 | 1.1 | 0/0 |
| record_preflight_cases | 10/5/0 | 101 | 0.10 | 1.0 | 10/5/0 | 101 | 0.11 | 1.0 | 0/0 |
| record_progress_cases | 14/0/0 | 0 | 0.61 | 1.1 | 14/0/0 | 0 | 0.42 | 1.3 | 0/0 |
| record_query_cases | 21/0/3 | 0 | 0.10 | 1.0 | 21/0/3 | 0 | 0.10 | 1.1 | 0/0 |
| record_queue_stress | 12/0/0 | 0 | 6.39 | 1.0 | 12/0/0 | 0 | 2.16 | 1.2 | 0/0 |
| record_report_am62p | 8/0/1 | 0 | 0.10 | 1.1 | 8/0/1 | 0 | 0.11 | 1.2 | 0/0 |
| record_report_noise | 10/0/0 | 0 | 0.10 | 0.9 | 10/0/0 | 0 | 0.10 | 1.1 | 0/0 |
| record_report_size | 9/0/0 | 0 | 0.11 | 1.0 | 9/0/0 | 0 | 0.10 | 1.1 | 0/0 |
| record_report_wire | 0/3/0 | 101 | 0.11 | 0.0 | 0/3/0 | 101 | 0.11 | 0.0 | 0/0 |
| record_soak_script | 0/5/0 | 101 | 0.10 | 0.9 | 0/5/0 | 101 | 0.10 | 0.9 | 0/0 |
| record_tool_schema | 0/5/0 | 101 | 0.11 | 1.0 | 0/5/0 | 101 | 0.11 | 1.0 | 0/0 |
| record_unsupported_replies | 34/0/2 | 0 | 0.10 | 1.0 | 34/0/2 | 0 | 0.10 | 1.1 | 0/0 |
| record_until_event_script | 1/4/0 | 101 | 0.11 | 1.0 | 1/4/0 | 101 | 0.10 | 1.0 | 0/0 |
| record_wire_cases | 5/3/0 | 101 | 0.72 | 1.3 | 5/3/0 | 101 | 0.51 | 1.3 | 0/0 |
| recordings_retention | 25/0/0 | 0 | 0.62 | 1.1 | 25/0/0 | 0 | 0.62 | 1.2 | 0/0 |
| refresh_measure_cases | 21/0/0 | 0 | 4.10 | 7.6 | 21/0/0 | 0 | 1.12 | 25.0 | 0/0 |
| scene_motion_cases | 16/0/0 | 0 | 0.21 | 1.0 | 16/0/0 | 0 | 0.10 | 1.1 | 0/0 |
| score_csv_cases | 15/0/2 | 0 | 15.90 | 3.0 | 15/0/2 | 0 | 15.51 | 3.5 | 0/0 |
| score_plot_cases | 13/0/0 | 0 | 0.11 | 1.3 | 13/0/0 | 0 | 0.11 | 1.8 | 0/0 |
| sensor_modes_cases | 19/0/0 | 0 | 0.10 | 0.8 | 19/0/0 | 0 | 0.10 | 0.9 | 0/0 |
| setup_page | 8/0/0 | 0 | 0.10 | 0.9 | 8/0/0 | 0 | 0.10 | 0.9 | 0/0 |
| still_while_record | 0/2/0 | 101 | 0.10 | 1.0 | 0/2/0 | 101 | 0.10 | 1.0 | 0/0 |
| tailvision | 855/23/4 | 101 | 146.29 | 112.1 | 855/23/4 | 101 | 60.21 | 202.2 | 0/0 |
| tv02_fixture_limits | 0/2/0 | 101 | 0.10 | 0.0 | 0/2/0 | 101 | 0.10 | 0.0 | 0/0 |
| tvr1_robustness | 34/0/0 | 0 | 1.63 | 10.0 | 34/0/0 | 0 | 1.13 | 10.2 | 0/0 |

- **Differences from 3.1 (`2688853`):** passed is 2891 in both runs; failed
  rises from 275 to 286. Changed rows: `tailvision` 855/23/4 (3.1: 856/17/4),
  `fuzz_regressions` 867/32/6 (868/26/6; it includes the `src/` tree),
  `lichee_init` 0/17/0 (0/16/0), `install_lichee_script` 1/5/0 (0/6/0),
  `licences` 11/0/0 (10/1/0). The extra failures in the unit-test
  executables are 3 `rpicam_vid` tests (runner artefact below) and 2
  `screen::low_peak_tests` (compile-time fixture path, `NotFound`), plus a
  fixture test that did not fail in 3.1; the test set also changed since
  2688853 (rectify-flip, debug-peak items). `licences` now passes.
- **Failures, environment (286, all of them):**
  - Compile-time host paths, as in 3.1: `CARGO_MANIFEST_DIR`,
    `CARGO_BIN_EXE_*` and `CARGO_TARGET_TMPDIR` point into the host build tree
    `/home/orion/connected-work/task/...`, which does not exist on the board
    (about 115 `NotFound` unwraps, 19 `PermissionDenied`, 16 `spawn tailvision:
    NotFound`, 12 `sh: 0: cannot open <host>/deploy/...`, 4 `tailvision binary
    ... not found`, and deploy-script and fixture reads). This covers
    `http_surface` 9, `image_lichee_build` 14, `install_lichee_script` 5,
    `lichee_init` 17, `lichee_s95` 12, `pi_build_image` 25,
    `record_tool_schema` 5, `record_backend_parity` 2, the `pi_*`, `record_*`
    script and `lichee_*` rows, and the screen fixture tests in `tailvision` /
    `fuzz_regressions` (`screen::tests`, `rig_tests`, `plausibility`,
    `multi::candidates`, `low_peak_tests`, `rectify_orientation_tests`).
    `reg_http_api::malformed_host_gets_421_not_403` fails with `spawn
    tailvision: NotFound` and never reaches its assertion, as on the C906.
  - Runner artefact, not product code: the 3 `rpicam_vid::tests`
    (`dropping_the_recorder_stops_the_program`,
    `ignoring_sigint_gets_sigkill_after_the_grace`,
    `stop_sends_sigint_and_keeps_the_flushed_tail`; also in `fuzz_regressions`,
    6 failures). `run.sh` starts the test with `&` on its poll path (line 138),
    and a non-interactive `sh` runs asynchronous commands with SIGINT ignored.
    The fake `rpicam-vid` scripts `trap ... INT`, which cannot work when SIGINT
    is ignored at entry. Proof on the board: the same executable with
    `rpicam_vid` run directly in the foreground passes 15 of 15; started as
    `sh -c 'exe rpicam_vid --test-threads=1 & wait'` it fails the same 3 of 15
    (`SIGINT came first`, `SIGINT must end it: 813ms`). The 3.1 run drove the
    executables from a python launcher with SIGINT at default and these tests
    passed there.
  - The remaining assertion failures (`st.success()`, `Some(127)`,
    `log.contains("kill ")`, `Option::unwrap` in `lichee_boot`) all follow a
    shell script that could not be opened or a command that was not found; none
    shows a wrong value from product code.
- **Failures, real:** none by the rule of this document (a wrong value, a
  timeout or a crash from the code under test). The runner artefact above is
  a defect of `tools/native-test-run/run.sh` (handoff in section 6), not of
  the product. `camera_line_does_not_wait_for_a_capture`,
  `disconnect_mid_capture_leaves_nothing_holding_the_camera`, the led tests,
  `from_timeval` and the gadget page-size test pass (not among the failed
  names).
- **Temp-dir leaks** (entries left in `TMPDIR`): **0** in every one of the 93
  executables, in both modes. Specifically `image_lichee_build` 0 (3.1: 14),
  `http_surface` 0 (8), `record_backend_parity` 0 (1), `record_tool_schema` 0
  (1), `lichee_init` 0, `lichee_s95` 0, `pi_build_image` 0. As in 3.1, those
  executables fail early here for environment reasons, which is the case the
  fixes target: an early panic no longer leaves a directory behind. The
  runner's `leaks=0` is the total.
- **Cleanup proof:** after copying `report.md`, `start.txt` and `end.txt` back,
  `rm -rf /home/signal-slot/ntr3` (executables, runner, scratch, logs, and the
  discarded first run):
  ```
  $ ls -ld /home/signal-slot/ntr3
  ls: cannot access '/home/signal-slot/ntr3': No such file or directory
  $ ls -A /home/signal-slot
  .bash_logout  .bashrc  .cache  .profile  .ssh  .sudo_as_admin_successful
  ```
  (the dotfiles were there before the run). No process of the run is left,
  nothing was installed under `/usr` or `/etc`, no service was touched.
- **Scope:** CPU/ABI result only. Not a camera, Wi-Fi, gadget or LED board
  result.

### 3.1 Earlier re-run at `2688853` (board-doc-arm)

- **Commit:** `2688853` (tip of `main`, "am62p_flicker_variants: generate
  frames on demand ..."). This run replaces the earlier `b54027b` figures.
- **Executables:** 93 = every `compiler-artifact` with `profile.test` in the
  `--message-format=json` output (the `tailvision` unit executable,
  `fuzz_regressions`, the `tests/*` targets, and the bin-target test
  executables). All 93 ran in both modes; every one printed a `test result:`
  line.
- **Commands:**
  - Host build:
    `cargo test --no-run --release --target arm-unknown-linux-musleabihf --message-format=json`
    (rust-lld from `.cargo/config.toml`, no cross GCC; 8m09s).
  - Staging: `git archive HEAD` unpacked to `<scratch>/repo` (fixtures at repo
    layout), the 93 executables in `<scratch>/bin`, one tarball piped over ssh
    to `signal-slot@rpi5`, scratch = `/home/signal-slot/tv-test-20261223`
    (`/root` is not readable for the board user). Nothing installed, `/usr` and
    `/etc` untouched, no service stopped.
  - Run (a small python3 driver on the board, cwd = `<scratch>/repo`,
    SIGINT reset to default): for each executable and each mode,
    `TMPDIR=<scratch>/tmp-<exe>-<mode> <scratch>/bin/<exe> [--test-threads=1]`
    with a fresh empty `TMPDIR`. Wall time is the driver's clock; peak RSS is
    `ru_maxrss` of the child (`/usr/bin/time` does not exist on the board, so
    `getrusage(RUSAGE_CHILDREN)` in a fresh process per run is used instead).
    The driver recorded what was left in `TMPDIR` and then removed it.
- **Per-executable table.** Cells are passed/failed/ignored, wall seconds, peak
  RSS in MB, entries left in `TMPDIR`. `t1` = `--test-threads=1`, `def` =
  default threads (4 on the Pi 5). The passed/failed/ignored counts were
  identical in both modes for all 93 executables.

| executable | t1 p/f/i | t1 s | t1 MB | t1 left | def p/f/i | def s | def MB | def left |
|---|---|---|---|---|---|---|---|---|
| am62p_flicker_sim | 38/0/0 | 12.7 | 197 | 0 | 38/0/0 | 6.1 | 267 | 0 |
| am62p_flicker_variants | 46/0/0 | 253.0 | 11 | 0 | 46/0/0 | 8.7 | 27 | 0 |
| banding_measure_vs_model | 16/0/0 | 2.5 | 11 | 0 | 16/0/0 | 0.9 | 11 | 0 |
| banding_vs_glitch | 38/0/0 | 11.1 | 11 | 0 | 38/0/0 | 5.5 | 11 | 0 |
| camera_lock_cases | 24/0/0 | 2.7 | 11 | 0 | 24/0/0 | 2.3 | 11 | 0 |
| contact_sheet_cases | 19/0/0 | 1.0 | 11 | 0 | 19/0/0 | 0.3 | 19 | 0 |
| encode_params_cases | 14/0/0 | 0.0 | 11 | 0 | 14/0/0 | 0.0 | 11 | 0 |
| event_area_cases | 14/0/0 | 0.0 | 11 | 0 | 14/0/0 | 0.0 | 11 | 0 |
| event_sheet_cases | 42/0/0 | 1.2 | 11 | 0 | 42/0/0 | 0.6 | 11 | 0 |
| exposure_plan_cases | 25/0/0 | 0.0 | 11 | 0 | 25/0/0 | 0.0 | 11 | 0 |
| exposure_plan_modes | 23/0/0 | 0.0 | 11 | 0 | 23/0/0 | 0.0 | 11 | 0 |
| fake_cvi_still | 17/0/0 | 0.8 | 11 | 0 | 17/0/0 | 0.8 | 11 | 0 |
| fetch_recording_script | 1/5/0 | 63.3 | 11 | 0 | 1/5/0 | 0.0 | 11 | 0 |
| file_serve_range | 16/0/0 | 0.1 | 11 | 0 | 16/0/0 | 0.0 | 11 | 0 |
| frame_timing_cases | 28/0/0 | 0.0 | 11 | 0 | 28/0/0 | 0.0 | 11 | 0 |
| fuzz_regressions | 868/26/6 | 144.5 | 112 | 0 | 868/26/6 | 59.4 | 111 | 0 |
| glitch_c5_matrix | 32/0/0 | 10.5 | 11 | 0 | 32/0/0 | 5.4 | 20 | 0 |
| glitch_clip_fixture | 2/0/0 | 0.0 | 11 | 0 | 2/0/0 | 0.0 | 11 | 0 |
| glitch_dark_scene | 29/0/1 | 12.2 | 26 | 0 | 29/0/1 | 5.7 | 31 | 0 |
| glitch_period_robust | 22/0/0 | 0.2 | 11 | 0 | 22/0/0 | 0.2 | 11 | 0 |
| glitch_period_short | 12/0/0 | 0.0 | 11 | 0 | 12/0/0 | 0.0 | 11 | 0 |
| glitch_phase_frames | 31/0/0 | 30.1 | 11 | 0 | 31/0/0 | 8.5 | 11 | 0 |
| glitch_scan | 29/0/0 | 9.4 | 11 | 0 | 29/0/0 | 5.4 | 11 | 0 |
| glitch_scenarios | 33/0/0 | 28.9 | 12 | 0 | 33/0/0 | 8.4 | 25 | 0 |
| glitch_stills_crop | 19/0/0 | 0.3 | 18 | 0 | 19/0/0 | 0.2 | 47 | 0 |
| h264_sps_cases | 36/0/0 | 0.0 | 11 | 0 | 36/0/0 | 0.0 | 11 | 0 |
| http_surface | 0/9/0 | 0.0 | 11 | 8 | 0/9/0 | 0.0 | 11 | 8 |
| image_lichee_build | 0/14/0 | 0.0 | 11 | 14 | 0/14/0 | 0.0 | 11 | 14 |
| image_lichee_console | 0/1/1 | 0.0 | 11 | 0 | 0/1/1 | 0.0 | 11 | 0 |
| image_lichee_fetch | 1/4/1 | 0.0 | 11 | 0 | 1/4/1 | 0.0 | 11 | 0 |
| image_lichee_ttygs0 | 0/3/0 | 0.0 | 11 | 0 | 0/3/0 | 0.0 | 11 | 0 |
| install_lichee_script | 0/6/0 | 0.0 | 11 | 0 | 0/6/0 | 0.0 | 11 | 0 |
| licences | 10/1/0 | 0.0 | 11 | 0 | 10/1/0 | 0.0 | 11 | 0 |
| lichee_boot | 1/6/0 | 0.0 | 11 | 0 | 1/6/0 | 0.0 | 11 | 0 |
| lichee_init | 0/16/0 | 0.0 | 11 | 0 | 0/16/0 | 0.0 | 11 | 0 |
| lichee_install | 0/3/0 | 0.0 | 11 | 0 | 0/3/0 | 0.0 | 11 | 0 |
| lichee_s25_patch | 0/10/0 | 0.0 | 11 | 0 | 0/10/0 | 0.0 | 11 | 0 |
| lichee_s95 | 0/12/0 | 0.0 | 11 | 0 | 0/12/0 | 0.0 | 11 | 0 |
| lichee_wifi_log | 0/11/0 | 0.0 | 11 | 0 | 0/11/0 | 0.0 | 11 | 0 |
| luma_region_cases | 27/0/0 | 0.2 | 11 | 0 | 27/0/0 | 0.1 | 19 | 0 |
| mcp_content_cases | 21/0/0 | 0.0 | 11 | 0 | 21/0/0 | 0.0 | 11 | 0 |
| mp4_ffprobe | 9/0/0 | 0.2 | 11 | 0 | 9/0/0 | 0.2 | 11 | 0 |
| mp4_memory | 8/0/0 | 0.3 | 11 | 0 | 8/0/0 | 0.2 | 11 | 0 |
| mp4_probe_cases | 29/0/0 | 16.5 | 11 | 0 | 29/0/0 | 14.1 | 11 | 0 |
| mp4_probe_edge | 20/0/0 | 16.9 | 11 | 0 | 20/0/0 | 16.4 | 11 | 0 |
| mp4_roundtrip | 13/7/0 | 14.0 | 11 | 0 | 13/7/0 | 16.3 | 11 | 0 |
| mp4_stream_cases | 6/2/0 | 0.2 | 11 | 0 | 6/2/0 | 0.2 | 11 | 0 |
| occlusion_cases | 11/0/0 | 0.1 | 11 | 0 | 11/0/0 | 0.0 | 11 | 0 |
| pi_build_image | 1/25/0 | 0.4 | 49 | 0 | 1/25/0 | 0.4 | 49 | 0 |
| pi_cli | 0/5/0 | 0.0 | 11 | 0 | 0/5/0 | 0.0 | 11 | 0 |
| pi_firstboot_unit | 0/3/0 | 0.0 | 11 | 0 | 0/3/0 | 0.0 | 11 | 0 |
| pi_image_env | 1/2/0 | 0.0 | 11 | 0 | 1/2/0 | 0.0 | 11 | 0 |
| pi_install | 2/9/0 | 0.1 | 11 | 0 | 2/9/0 | 0.0 | 11 | 0 |
| pi_install_script | 0/3/0 | 0.3 | 11 | 0 | 0/3/0 | 0.0 | 11 | 0 |
| pi_record_contract | 12/0/0 | 13.9 | 11 | 0 | 12/0/0 | 16.6 | 11 | 0 |
| pi_record_modes | 0/4/0 | 0.0 | 11 | 0 | 0/4/0 | 0.0 | 11 | 0 |
| pi_service_unit | 0/3/0 | 0.0 | 11 | 0 | 0/3/0 | 0.0 | 11 | 0 |
| pi_touch_hid | 0/7/0 | 0.0 | 11 | 0 | 0/7/0 | 0.0 | 11 | 0 |
| pi_update_via_bridge | 0/11/0 | 0.1 | 11 | 0 | 0/11/0 | 0.0 | 11 | 0 |
| readme_record_parity | 0/13/1 | 0.0 | 11 | 0 | 0/13/1 | 0.0 | 11 | 0 |
| record_backend_parity | 9/2/0 | 16.3 | 11 | 1 | 9/2/0 | 14.4 | 11 | 1 |
| record_caps_messages | 30/0/0 | 0.0 | 11 | 0 | 30/0/0 | 0.0 | 11 | 0 |
| record_check_script | 3/3/0 | 0.0 | 11 | 0 | 3/3/0 | 0.0 | 11 | 0 |
| record_cleanup_cases | 15/0/0 | 0.7 | 11 | 0 | 15/0/0 | 0.3 | 11 | 0 |
| record_fake_e2e | 8/1/0 | 16.4 | 11 | 0 | 8/1/0 | 16.7 | 11 | 0 |
| record_headers_cases | 10/0/0 | 0.0 | 11 | 0 | 10/0/0 | 0.0 | 11 | 0 |
| record_headers_fps | 0/2/0 | 0.0 | 11 | 0 | 0/2/0 | 0.0 | 11 | 0 |
| record_meta_cases | 19/0/0 | 5.7 | 11 | 0 | 19/0/0 | 5.4 | 11 | 0 |
| record_params_cases | 20/0/0 | 0.0 | 11 | 0 | 20/0/0 | 0.0 | 11 | 0 |
| record_preflight_cases | 10/5/0 | 0.0 | 11 | 0 | 10/5/0 | 0.3 | 11 | 0 |
| record_progress_cases | 14/0/0 | 0.6 | 11 | 0 | 14/0/0 | 0.4 | 11 | 0 |
| record_query_cases | 21/0/3 | 0.0 | 11 | 0 | 21/0/3 | 0.0 | 11 | 0 |
| record_queue_stress | 12/0/0 | 6.4 | 11 | 0 | 12/0/0 | 2.1 | 11 | 0 |
| record_report_am62p | 8/0/1 | 0.0 | 11 | 0 | 8/0/1 | 0.0 | 11 | 0 |
| record_report_noise | 10/0/0 | 0.0 | 11 | 0 | 10/0/0 | 0.0 | 11 | 0 |
| record_report_size | 9/0/0 | 0.0 | 11 | 0 | 9/0/0 | 0.0 | 11 | 0 |
| record_report_wire | 0/3/0 | 0.0 | 11 | 0 | 0/3/0 | 0.0 | 11 | 0 |
| record_soak_script | 0/5/0 | 0.0 | 11 | 0 | 0/5/0 | 0.0 | 11 | 0 |
| record_tool_schema | 0/5/0 | 0.0 | 11 | 1 | 0/5/0 | 0.0 | 11 | 1 |
| record_unsupported_replies | 34/0/2 | 0.0 | 11 | 0 | 34/0/2 | 0.0 | 11 | 0 |
| record_until_event_script | 1/4/0 | 0.0 | 11 | 0 | 1/4/0 | 0.0 | 11 | 0 |
| record_wire_cases | 5/3/0 | 0.7 | 11 | 0 | 5/3/0 | 0.5 | 11 | 0 |
| recordings_retention | 25/0/0 | 0.6 | 11 | 0 | 25/0/0 | 0.6 | 11 | 0 |
| refresh_measure_cases | 21/0/0 | 4.1 | 11 | 0 | 21/0/0 | 1.1 | 25 | 0 |
| scene_motion_cases | 16/0/0 | 0.2 | 11 | 0 | 16/0/0 | 0.1 | 11 | 0 |
| score_csv_cases | 15/0/2 | 14.3 | 11 | 0 | 15/0/2 | 15.4 | 11 | 0 |
| score_plot_cases | 13/0/0 | 0.1 | 11 | 0 | 13/0/0 | 0.0 | 11 | 0 |
| sensor_modes_cases | 19/0/0 | 0.0 | 11 | 0 | 19/0/0 | 0.0 | 11 | 0 |
| setup_page | 8/0/0 | 0.0 | 11 | 0 | 8/0/0 | 0.0 | 11 | 0 |
| still_while_record | 0/2/0 | 0.0 | 11 | 0 | 0/2/0 | 0.0 | 11 | 0 |
| tailvision | 856/17/4 | 140.7 | 111 | 0 | 856/17/4 | 57.3 | 202 | 0 |
| tv02_fixture_limits | 0/2/0 | 0.0 | 11 | 0 | 0/2/0 | 0.0 | 11 | 0 |
| tvr1_robustness | 34/0/0 | 1.6 | 11 | 0 | 34/0/0 | 1.2 | 11 | 0 |

- **Totals:** `--test-threads=1`: 2891 passed, 275 failed, 22 ignored, 856 s of
  summed wall time; default threads: 2891 passed, 275 failed, 22 ignored,
  299 s. 52 executables have no failure, 41 have failures. The unit tests are
  counted twice because `fuzz_regressions` includes the `src/` tree
  (`tailvision`: 856 passed, 17 failed, 4 ignored; `fuzz_regressions`: 868
  passed, 26 failed, 6 ignored). Peak RSS is highest in
  `am62p_flicker_sim` (197 MB with one thread, 267 MB with default threads);
  the longest run is `am62p_flicker_variants` with one thread (253 s).
  (These numbers are for the 8 GB Pi 5; they say nothing about a 128 MB board,
  see 4c.)
- **Verdict lines:**
  - `VERDICT unit-tests: 856 passed, 0 real failures (17 environment failures, 4 ignored; fuzz_regressions 868 passed, 26 environment failures, 6 ignored)`
  - `VERDICT all-executables: 93 of 93 ran in both modes; 2891 passed, 275 failed, 22 ignored per mode; 0 real failures, 275 environment failures`
  - `VERDICT thread-modes: counts identical for --test-threads=1 and default threads in all 93 executables`
  - `VERDICT temp-leaks: lichee_init 0, lichee_s95 0, pi_build_image 0 (tv-init-*, lichee_s95_*, tv-pi-image-*)`
- **Failures, environment (275):** every failure traces to the way the board
  run was staged, not to the CPU.
  - Compile-time host paths: `env!("CARGO_MANIFEST_DIR")` /
    `CARGO_BIN_EXE_*` / `CARGO_TARGET_TMPDIR` point into the host build tree
    (`/home/orion/connected-work/task/...`), which does not exist on the board.
    This gives `No such file or directory` (fixtures such as `fuzz/seeds/*`,
    `tests/fixtures/tv02_rig.json`, `THIRD-PARTY-NOTICES.md`, the `tailvision`
    binary), `sh: cannot open <host>/deploy/*.sh` or `<host>/lichee/fetch-sdk.sh`
    (no deploy script at that path: `lichee_install`, `pi_install*`,
    `pi_update_via_bridge`, `record_*_script`, `fetch_recording_script`,
    `lichee_s25_patch`, `lichee_wifi_log`, `image_lichee_*`, `lichee_boot`),
    and `PermissionDenied` where the host `target/` path cannot be created
    (`mp4_roundtrip`, `mp4_stream_cases`, `record_wire_cases`,
    `record_report_wire`, `record_headers_fps`, `still_while_record`,
    `record_fake_e2e`). The unit-test failures (17) are the screen fixture
    tests (`screen::tests`, `screen::rig_tests`, `screen::plausibility`,
    `screen::multi::candidates`), all `No such file or directory` on
    compile-time fixture paths.
  - `record_backend_parity` fails in its inner process on the same missing host
    path.
  - No missing tool, camera or gadget was the cause of a failure.
  - Not reproduced on the host here: the run of the same tests with the host
    paths present is the host `cargo test` gate, which is outside this item.
- **Failures, real:** none. No panic message was a wrong value, a timeout or
  a hang; all of them were file-not-found or permission errors on paths that
  were built into the executables on the host. `camera_line_does_not_wait_for_a_capture`,
  `disconnect_mid_capture_leaves_nothing_holding_the_camera`, the led tests,
  `from_timeval` and the gadget page-size test all pass (they are in the
  `tailvision` and `fuzz_regressions` rows, which fail only on the fixture
  tests listed above).
- **Temp-dir leaks (entries left in `TMPDIR` after the run):**
  `lichee_init` 0, `lichee_s95` 0, `pi_build_image` 0 (expected 0; plan #519
  had 216). Still leaving entries after an early panic, same count in both
  modes except where noted: `image_lichee_build` 14 (`tv-lichee-build-<pid>-N`),
  `http_surface` 8 (`tailvision-http-<pid>-*`), `record_backend_parity` 1
  (`tv-parity-outer-*`), `record_tool_schema` 1 (`tailvision-http-<pid>-schema`).
  The other 89 executables left nothing in both modes. All four fail here for
  environment reasons, so a host run may leave nothing; candidate follow-up
  for the planner.
- **Cleanup proof:** after copying the results back, `rm -rf` on the scratch
  directory, then:
  ```
  $ ls -ld /home/signal-slot/tv-test-20261223
  ls: cannot access '/home/signal-slot/tv-test-20261223': No such file or directory
  $ ls /home/signal-slot
  (empty)
  ```
- **Scope:** CPU/ABI result only. Not a camera, Wi-Fi, gadget or LED board
  result.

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
guessed. The ffprobe-test-fix item fixed it in `tests/mp4_stream_cases.rs`
(`10a5e2b`). The test now passes on the C906 against ffprobe 4.4.4 (2.2).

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
| 1 | `led::tests::writes_trigger_files` reached real `/sys/class/leds` | led-tests: led tests never reach real `/sys/class/leds` | `daaea59` | passes on C906 (both modes; full run at `dc4d8bd`, 2.0) and rpi5 (all 24 led tests) |
| 2 | `led::tests::vanishing_directory_does_not_hang_soft_blink`, DirectoryNotEmpty | led-tests: tolerates the blink thread recreating `brightness` during `remove_dir_all` | `daaea59` | passes on C906 (2.0, both modes) and rpi5 |
| 3 | `web::tests::camera_line_does_not_wait_for_a_capture` on a single hart | web-single-hart: no longer depends on the ticker running first; asserts max tick gap | `20ed100` | 20/20 on the C906 (2.3), 4/4 in the re-run (2.2), ok in both modes and both unit-test executables of the full run at `dc4d8bd` (2.0), 20/20 under qemu `taskset -c 0`; passes on rpi5 with default threads after web-load-flaky (3.1, still passes at `1b99563`, 3.0) |
| 4 | screen tests wrote PNGs under `CARGO_MANIFEST_DIR` | screen-test-dir: `TAILVISION_SCREEN_TEST_DIR` override, skip when unwritable | `db4376f` | the two screen tests named in section 3 pass on rpi5 with no PermissionDenied; on the C906 (2.2) the synthetic screen tests pass, and as root they write their PNGs to the compile-time path because no override was set; in 2.0 `TAILVISION_SCREEN_TEST_DIR` pointed into the scratch dir and the PNGs stayed there |
| 5 | tests leak `/tmp` dirs on an early panic | tmp-leak-lichee `0c117fc`, tmp-leak-pi `9182723` | | `tv-init-*`, `lichee_s95_*`, `tv-pi-image-*`: 0 leaked on both boards. On the C906 at `789643a` (2.2) and at `dc4d8bd` (2.0, full suite, `leaks=0` in both modes) and on rpi5 at `1b99563` (3.0) every executable leaves 0 in `TMPDIR`, in both modes, including `image_lichee_build`, `http_surface`, `record_backend_parity` and `record_tool_schema` |

## 6. Handoffs

Status refreshed at tip `dc4d8bd`, after the full-suite re-run 2.0 on
tailvision-01 (at `dc4d8bd`; 2.1 and 2.2 are the earlier ones) and 3.0 (rpi5, at `1b99563`; 3.1 at `2688853` is the earlier one). The host fixes of this plan **have
now been re-run on both boards**; nothing in this section still says "fixed on
the host, not re-run on a board" unless it names the board that is missing.

Closed by the board re-runs:

- `v4l2::m2m::tests::from_timeval_clamps_each_field_on_its_own` (`f63ac1c`,
  v4l2-timeval-32) and
  `gadget::sequence_tests::short_write_is_an_error_naming_both_lengths`
  (`bcc7661`, gadget-page-size): pass on rpi5 (3.1) and on the C906 (2.2, both
  modes, both unit-test executables).
- `web::tests::camera_line_does_not_wait_for_a_capture` and
  `web::tests::disconnect_mid_capture_leaves_nothing_holding_the_camera`
  (`187985d`, web-load-flaky): pass on rpi5 with 4 threads (3.1) and on the
  C906's single hart (2.2, 4 of 4 runs). Caveat that stays: `CAMERA` is a
  process-wide unfair lock shared by many test modules, so another test that
  times a camera operation tightly could still be slowed under default threads.
- The led tests (`daaea59`): pass on both boards.
- `tests/pi_record_contract.rs` (`9b59390`): 12 passed, 0 failed on rpi5 (3.1)
  and on the C906 (2.2, and again in both modes in 2.0).
- `mp4_stream_cases::mp4_ffprobe_accepts_streamed_vfr_output`: closed. It was a
  real test bug, not riscv64 and not ffprobe-version strictness (4b), and it
  was fixed by ffprobe-test-fix (`10a5e2b`). It passes on the C906 against
  ffprobe 4.4.4 in both modes (2.2).
- Temp-dir leaks on an early panic: every executable left **0** entries in
  `TMPDIR` on the C906 in both modes (2.2) **and on rpi5 in both modes (3.0,
  at `1b99563`)**. That includes `lichee_init`, `lichee_s95`, `pi_build_image`
  and the four that leaked on rpi5 in 3.1 (`image_lichee_build` 14,
  `http_surface` 8, `record_backend_parity` 1, `record_tool_schema` 1), which
  now leave 0 after leak-image-lichee-build, leak-http-surface,
  leak-record-parity and leak-record-schema. The rpi5 figure is measured.
  The C906 full run at `dc4d8bd` (2.0) again shows `leaks=0` in both modes.
- **`rpicam_vid::tests` stand-ins in the full C906 run (closed in 2.0).** The
  3 tests that failed in the full unit-test run of 2.1
  (`stop_sends_sigint_and_keeps_the_flushed_tail`,
  `ignoring_sigint_gets_sigkill_after_the_grace`,
  `dropping_the_recorder_stops_the_program`) pass in the full run at `dc4d8bd`:
  13 of 13 `rpicam_vid::tests` ok in both modes in both unit-test executables.
  The test processes had SIGINT at its default (`SigIgn 0x1001`, SIGHUP and
  SIGPIPE only). That fits runner-sigint's diagnosis: in 2.1 the tests
  inherited SIGINT ignored. sigint-prod-check judged production unaffected.
- **128 MB board, `am62p_*` region-edge tests (closed in 2.1, confirmed in
  2.0).** All 4 pass inside the full run with the service up. The peak is
  40.5 MB (`tailvision`) and 41.5 MB (`fuzz_regressions`, default threads),
  with no OOM kill in `dmesg`.
- **Board runner defects (a)-(e) below: fixed by runner-fixes (`044d14b`) and
  runner-sigint (`0a72bf7`, `dc4d8bd`), and seen working on the C906 in 2.0.**
  See the runner item below for each one.
- **`lichee_init` no longer needs `-s lichee_init`.** It ran unskipped in 2.0
  (and 2.2) without touching the live service (PID 408 before and after).

Still open:

- **Real failures on the C906 at `dc4d8bd`: none.** Of the 270 failures per
  mode in 2.0, none is real. Each one is one of the environment classes below
  (checkout paths, server binary path, BusyBox `argv[0]`).

- **128 MB board: the `am62p_*` region-edge tests (resolved, see 2.1 and 2.0: they
  pass at 43.6 MB peak after oom-am62p-tests; the text below is the 2.2 finding).** The 4 tests in
  `src/screen/region_edge_tests.rs` that decode the 4608x2592
  `am62p_region_01.jpg` fixture (`include_bytes!`, 36 MB as RGB) get the test
  process OOM-killed at about 50 MB anon RSS on tailvision-01, in both unit-test
  executables and both modes (2.2). With the live service there is about 50 MB
  available. They need a lighter variant (a cropped or downscaled fixture) or a
  skip below a memory threshold. oom-region-rectify covered only
  `rectify_fills_past_the_frame_with_edge_pixels`. Every other test fits:
  outside these 4, the highest corrected peak is 28.4 MB.
- **Spawn-the-binary and deploy-script tests are still unproven on both
  boards.** On the C906 they fail on compile-time host paths (2.2): the
  `tailvision` server binary is not at `target/<target>/release/tailvision`,
  and `deploy/`, README files, `tests/fixtures` and `fuzz/seeds` are not on the
  board. That includes `reg_http_api::malformed_host_gets_421_not_403`
  (fuzz-421-c906), which never reached its assertion. A board harness that
  ships a checkout subset and the binary at the baked path (or honours
  `TAILVISION_BIN` and a fixture-root override everywhere) would turn these
  into real results. **Still open at `dc4d8bd` (2.0):** 232 failures per mode
  on compile-time checkout paths and 35 on the server binary path, 267 of the
  270.
- **Writes outside `TMPDIR` when run as root.** Tests write to their
  compile-time `CARGO_TARGET_TMPDIR` and to
  `CARGO_MANIFEST_DIR/target/screen-tests` when `TAILVISION_SCREEN_TEST_DIR` is
  unset. As root on a board these host paths get created
  (`/home/orion/connected-work/task/target/...`, 316 entries in 2.2). This extends
  qemu-rehearsal's handoff for `tests/mp4_stream_cases.rs`. A board run should
  set `TAILVISION_SCREEN_TEST_DIR` inside the scratch dir, and the tests that use
  `CARGO_TARGET_TMPDIR` would need a per-process temp dir to stay inside
  `TMPDIR`. **Mostly resolved in 2.0:** with `TAILVISION_SCREEN_TEST_DIR` set
  inside the scratch dir and the tmpdir-* items merged, the run added nothing
  under `/home/orion` (same 45-entry list before and after). What stays open:
  a board run must set `TAILVISION_SCREEN_TEST_DIR` itself, and `run.sh` does
  not set it. tailvision-01 still has a leftover `/home/orion` tree (45 entries
  of screen-test PNGs dated 2026-12-24 00:30 UTC) from an earlier run, which
  2.0 did not create and did not remove.
- **BusyBox `argv[0]` dispatch.** `record_cleanup_cases` (3 tests) and
  `record_cleanup::tests::kills_a_real_process` start `sh` under a different
  `argv[0]`. BusyBox answers `applet not found`, so on BusyBox boards these
  tests cannot pass. This is environment, not a product bug. A stand-in that
  copies or symlinks a real binary under the wanted name would make them run.
  **Partly fixed:** busybox-argv0 made the 3 integration cases of
  `record_cleanup_cases` pass on BusyBox (15 of 16 in 2.0). The unit test
  `record_cleanup::tests::kills_a_real_process` in `src/record_cleanup.rs` is
  still open. It fails 3 times per mode (in `tailvision`, `fuzz_regressions` and
  `record_cleanup_cases`) with `tvtest-recorder-<pid>: applet not found`. The
  fix is the same stand-in approach, but in `src/`.
- **Board runner (`tools/native-test-run/run.sh`): all five defects fixed.**
  (a)-(d) by runner-fixes (`044d14b`), (e) by runner-sigint (`0a72bf7`, then
  `dc4d8bd`: the polled test runs in the foreground and only its monitor is a
  `&` job). On the C906 in 2.0: (a) the method line printed `/ 4 (BusyBox
  time ...)` and the kB figures need no manual division. (b) the failed-test
  column names `record_cleanup::tests::kills_a_real_process` for
  `record_cleanup_cases`, whose own output shares its `test ... ` line. (c)
  `-S` was not needed: no OOM, no re-run outside the runner. (d) not exercised
  (no `-t`). (e) the `time -v` path ran, not the poll path, and the tests had
  SIGINT at its default. One caveat stays, as the README says: `run.sh` must
  not itself be started with SIGINT ignored (2.0 used `start-stop-daemon -b`,
  not `&` or `nohup`). Original findings: (a) BusyBox 1.36.1
  `time -v` reports 4 times the real peak RSS (2.2). The runner should divide
  by 4 when `time` is BusyBox, or poll instead. (b) The failed-test column
  misses tests whose own output lands on the `test ... ` line before `FAILED`
  (for example `record_cleanup_cases` shows `-` with 3 failed). (c) There is no
  way to pass `--skip` filters to one executable, so the OOM re-runs in 2.2 were
  done outside the runner. (d) Without `timeout` on the board, `-t` forces
  polling. (e) **Real runner defect, found in 3.0:** the poll path starts the
  test with `&` (`run.sh` line 138). A non-interactive `sh` runs asynchronous
  commands with SIGINT ignored, so tests that `trap ... INT` in a fake program
  fail: the 3 `rpicam_vid::tests` (`stop_sends_sigint_and_keeps_the_flushed_tail`,
  `ignoring_sigint_gets_sigkill_after_the_grace`,
  `dropping_the_recorder_stops_the_program`; 6 failures counting
  `fuzz_regressions`) pass in the foreground and fail under `run.sh -t` on a
  board without `/usr/bin/time`. The runner should reset SIGINT for the child
  (for example `trap - INT` cannot undo an ignore at entry; use a `setsid`
  wrapper, `python3 -c signal.signal(...)` where present, or `timeout` as the
  launcher). Until then, treat those 3 failures as runner artefacts. This
  needs a change under `tools/`, which board-rerun-rpi5 was not allowed to make.
  **Fixed in `0a72bf7`** (`run.sh` starts the polled child through
  `env --default-signal=INT`, falling back to python3 or perl, and prints a
  WARNING in the method line when none exists). Shown on rpi5
  (`Linux rpi5 6.18.50+rpt-rpi-2712 #1 SMP PREEMPT Debian 1:6.18.50-1+rpt1
  (2026-09-11) aarch64`, armv6 musl executable in AArch32, 2026-12-24) with the
  lib unit-test executable alone (`tailvision`, 904 tests), the old runner
  (`git show 100365f:tools/native-test-run/run.sh`) and the new one, each as
  `NATIVE_TEST_RUN_NO_TIME=1 sh RUNNER -t 600 exes out`, in a scratch dir
  (nothing installed, removed afterwards):
  - old: `VERDICT threads=1 passed=879 failed=24 ignored=4 leaks=0` and
    `VERDICT threads=default passed=879 failed=24 ignored=4 leaks=0`; the 3
    `rpicam_vid::tests` above FAILED in both modes (panics at
    `src/rpicam_vid.rs:1285`, `:1316`, `:1432`).
  - new (method line `poll /proc/PID/status VmHWM (child launched with SIGINT
    reset via env)`): `VERDICT threads=1 passed=882 failed=21 ignored=4 leaks=0`
    and `VERDICT threads=default passed=882 failed=21 ignored=4 leaks=0`; the 3
    tests passed in both modes. The other 21 failures are unchanged (compile-time
    host paths, no checkout staged).
  - `grep SigIgn /proc/self/status` in a test script run by each runner: old
    `0000000000000006` (SIGINT and SIGQUIT ignored), new `0000000000000004`
    (SIGINT default).
- **rpi5 board run still lacks a repository checkout.** 3.0 followed the README
  (executables plus `run.sh` only), so every compile-time host path fails:
  286 environment failures per mode, none real. 3.1 had staged the repo and had
  275. A harness that ships a checkout subset at the baked path would turn them
  into results (same handoff as the C906 above).
- **qemu-only failures** (qemu-rehearsal):
  `v4l2::tests::xioctl_reports_the_os_error_of_a_closed_descriptor` (ENOTTY
  under qemu) and `libcamera::tests::capture_success_reads_and_removes_the_metadata`
  (timeouts under qemu) pass on the C906 in all 4 unit-test runs, so they are
  qemu artefacts. qemu-rehearsal's suggestion to tolerate or skip them under
  qemu stays a candidate.
