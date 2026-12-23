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

Two runs are recorded. The re-run (board-doc-arm, replacing board-rerun-arm) is the current result; the
first run (board-rpi5) is kept below it for comparison.

### 3.1 Re-run at `2688853` (board-doc-arm)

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
