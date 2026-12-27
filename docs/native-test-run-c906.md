<!-- SPDX-License-Identifier: MIT -->
# Native test run on the C906 (tailvision-01)

Plan: #603, item board-c906. Follows [native-test-run-2.md](native-test-run-2.md)
section 2.0 (plan #567) and [native-test-run-3.md](native-test-run-3.md)
(plan #601, the rpi5 run with the same harness).

## 1. Purpose and scope

Plan #601 made the tests honour `TAILVISION_TEST_ROOT`, `TAILVISION_BIN` and
`TAILVISION_FAKE_CVI_STILL` (`tests/support/paths.rs`). It also added
`tools/native-test-run/pack.sh` and `run.sh -r`. The C906 run of that harness
was still open. This file is that run: the full libtest suite on tailvision-01,
twice at one commit.

- **BEFORE:** plain `run.sh`, no pack, as in run 2.0.
- **AFTER:** `run.sh -r` with the checkout pack.

Each invocation runs both thread modes.

This is a **CPU/ABI and BusyBox-userland result**. It is not a camera, Wi-Fi,
USB gadget or LED result: no behaviour of those is claimed. Nothing was
installed on the board, nothing under `/usr` or `/etc` changed, and the service
was not restarted (section 8). Section 7.3 records that test-spawned servers
reached the board's real camera pipeline during AFTER.

## 2. Commit, board, method

- **Commit (both runs):** `91315018b590f2c53c6c5af701ab6da2957ef6ce`, the tip of
  `main` ("lens-lambda.md: sub-pixel edge trial ..."). It contains plan #601's
  harness and fix 3a4b538. `run.sh` is this commit's copy, md5
  `bdedf13ca0ed3a23b502b23209ffe723` on the host and on the board.
- **Board:** tailvision-01, LicheeRV Nano W, SG2002 (one T-Head C906 hart),
  128 MB RAM, no swap. Kernel: `Linux tailvision-01 5.10.4-tag-20261109 #19
  PREEMPT Tue Nov 10 10:18:34 CST 2026 riscv64 GNU/Linux`. Userland: BusyBox
  v1.36.1, with `/bin/sh`, `tar`, `cp`, `sleep` and `find` all links to
  busybox. `/proc/device-tree/model` is `LicheeRv Nano`.
- **Board state before the runs (2026-12-24 23:02 UTC):** `free -m` showed 128
  total, 66 used, 55 available. The load average was 3.07: the service and
  tailscaled. `/` (SD card) had 107.9 GB free, and `/tmp` is a 64 MB tmpfs.
  The camera is not aimed at a screen, and the service ran throughout.
  tailvision-01 was leased exclusively for the whole session.
- **Host build** (task machine, rust-lld from `.cargo/config.toml`, no cross
  GCC, `jobs = 2`):
  - `cargo build --release --bins --target riscv64gc-unknown-linux-musl`
    took 3m27s.
  - `cargo test --no-run --release --target riscv64gc-unknown-linux-musl --message-format json`
    took 11m35s.
  - The executables are every `compiler-artifact` with `profile.test` and an
    `executable`: **95** (93 at dc4d8bd; new are `debug_peak_alloc` and
    `glitch_real_fixture`), 100 MB. The plain bins are not test harnesses
    and were not copied.
  - `sh tools/native-test-run/pack.sh riscv64gc-unknown-linux-musl` printed
    `176 files, 28308912 bytes`
    (`target/native-test-pack-riscv64gc-unknown-linux-musl.tar.gz`, md5
    `0a02d7b3...`, 199 tar members).
- **Copy:** one `tar ch | ssh root@tailvision-01 tar x` to `S=/root/ntr-c906` on
  the SD card (126.9 MB). It held `exes/` (95), `run.sh` outside `exes/`,
  `pack.tar.gz` and the two launchers.
- **Launch:** `start-stop-daemon -S -b -m -p $S/go.pid -x /bin/sh -- $S/go-<run>.sh`.
  No `&` and no `nohup`.
  - `go-*.sh` writes 1000 to `/proc/self/oom_score_adj`, then runs:
    - BEFORE: `sh $S/run.sh -w $S/before-scratch $S/exes $S/before > $S/before/report.md 2> $S/before/progress.log`
    - AFTER: `sh $S/run.sh -r $S/pack.tar -w $S/after-scratch $S/exes $S/after > $S/after/report.md 2> $S/after/progress.log`
      (see the note below)
  - The launcher's `SigIgn` was `0000000000000001` (SIGHUP) in both runs.
  - A running test (`am62p_flicker_sim --test-threads=1`, a child of BusyBox
    `time -v`) had `SigIgn: 0000000000001001`, that is SIGHUP and SIGPIPE.
    **SIGINT was at its default**, as in run 2.0.
- **AFTER needed an uncompressed pack.** The first AFTER start (00:48:50 UTC)
  stopped at once with `tar: invalid tar magic` and
  `run.sh: unpacking /root/ntr-c906/pack.tar.gz failed`:
  - This BusyBox `tar` has no `-z` (`tar: unrecognized option: z`).
  - `run.sh` falls back only to `tar -xf`, which cannot read gzip.
  - Fix used: on the board, `gzip -dc pack.tar.gz > pack.tar` (33 167 360 bytes,
    md5 `1182a667...`, the same md5 as `gzip -dc` of the host's pack). AFTER
    was started again with `-r $S/pack.tar` at 00:49:39 UTC. `run.sh` and the
    tests are unchanged, and the content is byte-identical.
  - This is a harness gap; see handoff (c).
- **Options:** no `-s`, no `-S`, no `-t` (`Per-run timeout: none`, `Skipped: none`).
  No test hung.
- **Peak RSS method** as printed: `/usr/bin/time -v (Maximum resident set size) / 4
  (BusyBox time reports ru_maxrss times the page size in kB)`. `time -v` also
  counts waited-for children.
- **AFTER report header:**
  ```
  - Pack (-r): /root/ntr-c906/pack.tar
  - Test environment:TAILVISION_TEST_ROOT=/root/ntr-c906/after-scratch/checkout TAILVISION_BIN=/root/ntr-c906/after-scratch/checkout/bin/tailvision TAILVISION_FAKE_CVI_STILL=/root/ntr-c906/after-scratch/checkout/bin/fake_cvi_still TAILVISION_SCREEN_TEST_DIR=/root/ntr-c906/after-scratch/screen
  ```
  BEFORE's header listed only
  `TAILVISION_SCREEN_TEST_DIR=/root/ntr-c906/before-scratch/screen`.
- **Times:**
  - BEFORE: 23:23:12 to 00:47:13 UTC, **84m01s** for both modes
    (`/proc/uptime` 31687.31 to 36728.44).
  - AFTER: 00:49:39 to 02:23:49 UTC, **94m10s** (`/proc/uptime` 36874.17 to
    42524.43).
  - Run 2.0 took 74m42s. The load average during these runs was about 4.3
    instead of 3.

## 3. VERDICT lines

As printed by `run.sh` on tailvision-01, in this order: BEFORE threads=1,
BEFORE default, AFTER threads=1, AFTER default.

```
VERDICT threads=1 passed=3282 failed=281 ignored=24 leaks=0
VERDICT threads=default passed=3282 failed=281 ignored=24 leaks=0
VERDICT threads=1 passed=3468 failed=94 ignored=24 leaks=0
VERDICT threads=default passed=3469 failed=93 ignored=24 leaks=0
```

Both invocations exited with rc 0. The threads=1 and default AFTER lines differ
by one test, `lichee_init::stop_leaves_no_capture_child`, which fails only in
threads=1 (class F, section 5). There is one hart, so libtest uses one thread
in both modes.

## 4. Summary per mode

| | BEFORE t1 | BEFORE def | AFTER t1 | AFTER def |
|---|---:|---:|---:|---:|
| executables | 95 | 95 | 95 | 95 |
| passed | 3282 | 3282 | 3468 | 3469 |
| failed | 281 | 281 | **94** | **93** |
| ignored | 24 | 24 | 24 | 24 |
| executables without a failure | 55 | 55 | 82 | 82 |
| executables with failures | 40 | 40 | 13 | 13 |
| `NORESULT`/`TIMEOUT` | 1 (`debug_peak_alloc`) | 1 | 1 (`debug_peak_alloc`) | 1 |
| summed wall time | 2518 s | 2502 s | 2827 s | 2793 s |
| highest peak RSS | 42.3 MB (`tailvision`) | 43.1 MB (`fuzz_regressions`) | 40.5 MB (`tailvision`) | 42.3 MB (`tailvision`) |
| TMPDIR leaks | 0 | 0 | 0 | 0 |

- **Longest runs:** `fuzz_regressions` about 500 s and `tailvision` about
  490 s in AFTER; `glitch_scenarios` about 337 s in both runs.
- **Highest peaks after the two unit-test executables:**
  - `glitch_dark_scene` 26.0 MB.
  - `record_report_wire` 19.9 MB in AFTER, because it now spawns the real
    server.
  - `glitch_stills_crop` 18.2 MB.

### 4.1 Per-executable table

`p/f/i` is passed/failed/ignored. A status other than `ok` follows the cell.
`rc`, wall time, peak RSS (the runner's kB / 1024) and TMPDIR leaks are given
as `t1/def`.

| executable | before t1 p/f/i | before def p/f/i | after t1 p/f/i | after def p/f/i | after rc t1/def | after wall s t1/def | before peak MB t1/def | after peak MB t1/def | leaks after t1/def |
|---|---|---|---|---|---|---|---|---|---|
| am62p_flicker_sim | 38/0/0 | 38/0/0 | 38/0/0 | 38/0/0 | 0/0 | 103.01/101.24 | 8.9/8.9 | 8.9/8.9 | 0/0 |
| am62p_flicker_variants | 46/0/0 | 46/0/0 | 46/0/0 | 46/0/0 | 0/0 | 240.10/239.38 | 9.0/9.1 | 9.0/9.1 | 0/0 |
| banding_measure_vs_model | 16/0/0 | 16/0/0 | 16/0/0 | 16/0/0 | 0/0 | 20.21/20.33 | 0.9/1.0 | 0.9/1.0 | 0/0 |
| banding_vs_glitch | 38/0/0 | 38/0/0 | 38/0/0 | 38/0/0 | 0/0 | 92.95/93.51 | 6.0/6.0 | 6.0/6.0 | 0/0 |
| camera_lock_cases | 24/0/0 | 24/0/0 | 24/0/0 | 24/0/0 | 0/0 | 2.82/2.73 | 1.1/1.2 | 1.1/1.2 | 0/0 |
| contact_sheet_cases | 19/0/0 | 19/0/0 | 19/0/0 | 19/0/0 | 0/0 | 8.98/8.63 | 8.2/8.2 | 8.2/8.2 | 0/0 |
| debug_peak_alloc | 0/1/0 NORESULT | 0/1/0 NORESULT | 0/1/0 NORESULT | 0/1/0 NORESULT | 101/101 | 0.12/0.01 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| encode_params_cases | 14/0/0 | 14/0/0 | 14/0/0 | 14/0/0 | 0/0 | 0.10/0.02 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| event_area_cases | 14/0/0 | 14/0/0 | 14/0/0 | 14/0/0 | 0/0 | 0.26/0.20 | 1.2/1.2 | 1.2/1.2 | 0/0 |
| event_sheet_cases | 42/0/0 | 42/0/0 | 42/0/0 | 42/0/0 | 0/0 | 12.72/12.77 | 6.4/6.4 | 6.4/6.4 | 0/0 |
| exposure_plan_cases | 25/0/0 | 25/0/0 | 25/0/0 | 25/0/0 | 0/0 | 0.11/0.03 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| exposure_plan_modes | 23/0/0 | 23/0/0 | 23/0/0 | 23/0/0 | 0/0 | 0.11/0.03 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| fake_cvi_still | 17/0/0 | 17/0/0 | 17/0/0 | 17/0/0 | 0/0 | 11.94/11.75 | 5.0/5.1 | 5.0/5.1 | 0/0 |
| fetch_recording_script | 4/5/0 | 4/5/0 | 9/0/0 | 9/0/0 | 0/0 | 0.50/0.42 | 0.9/0.9 | 1.0/1.0 | 0/0 |
| file_serve_range | 16/0/0 | 16/0/0 | 16/0/0 | 16/0/0 | 0/0 | 0.64/0.49 | 2.9/2.9 | 2.9/2.9 | 0/0 |
| frame_timing_cases | 28/0/0 | 28/0/0 | 28/0/0 | 28/0/0 | 0/0 | 0.12/0.05 | 0.9/0.9 | 0.9/0.9 | 0/0 |
| fuzz_regressions | 984/35/7 | 984/35/7 | 999/20/7 | 999/20/7 | 101/101 | 504.21/500.63 | 40.9/43.1 | 39.8/41.8 | 0/0 |
| glitch_c5_matrix | 32/0/0 | 32/0/0 | 32/0/0 | 32/0/0 | 0/0 | 83.02/82.90 | 10.9/10.8 | 10.9/10.8 | 0/0 |
| glitch_clip_fixture | 3/2/0 | 3/2/0 | 5/0/0 | 5/0/0 | 0/0 | 23.98/24.34 | 6.1/6.1 | 18.3/18.1 | 0/0 |
| glitch_dark_scene | 29/0/1 | 29/0/1 | 29/0/1 | 29/0/1 | 0/0 | 97.74/98.05 | 25.9/26.1 | 26.0/26.0 | 0/0 |
| glitch_period_robust | 22/0/0 | 22/0/0 | 22/0/0 | 22/0/0 | 0/0 | 1.77/2.02 | 0.9/0.9 | 0.9/0.9 | 0/0 |
| glitch_period_short | 12/0/0 | 12/0/0 | 12/0/0 | 12/0/0 | 0/0 | 0.09/0.02 | 0.7/0.7 | 0.7/0.7 | 0/0 |
| glitch_phase_frames | 31/0/0 | 31/0/0 | 31/0/0 | 31/0/0 | 0/0 | 201.96/202.46 | 6.0/6.0 | 6.0/6.1 | 0/0 |
| glitch_real_fixture | 27/1/0 | 27/1/0 | 27/1/0 | 27/1/0 | 101/101 | 71.98/72.37 | 6.1/6.1 | 6.1/6.1 | 0/0 |
| glitch_scan | 29/0/0 | 29/0/0 | 29/0/0 | 29/0/0 | 0/0 | 73.09/72.72 | 8.2/8.0 | 8.1/7.8 | 0/0 |
| glitch_scenarios | 33/0/0 | 33/0/0 | 33/0/0 | 33/0/0 | 0/0 | 336.09/337.02 | 10.9/11.1 | 11.0/11.1 | 0/0 |
| glitch_stills_crop | 19/0/0 | 19/0/0 | 19/0/0 | 19/0/0 | 0/0 | 2.88/2.74 | 18.2/18.2 | 18.2/18.2 | 0/0 |
| h264_sps_cases | 36/0/0 | 36/0/0 | 36/0/0 | 36/0/0 | 0/0 | 0.22/0.16 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| http_surface | 3/9/0 | 3/9/0 | 11/1/0 | 11/1/0 | 101/101 | 17.58/16.50 | 1.0/1.0 | 19.7/19.0 | 0/0 |
| image_lichee_build | 3/14/0 | 3/14/0 | 8/9/0 | 8/9/0 | 101/101 | 3.80/3.37 | 1.4/1.3 | 1.6/1.6 | 0/0 |
| image_lichee_console | 3/1/1 | 3/1/1 | 4/0/1 | 4/0/1 | 0/0 | 0.10/0.04 | 1.3/1.3 | 1.5/1.6 | 0/0 |
| image_lichee_fetch | 4/4/1 | 4/4/1 | 5/3/1 | 5/3/1 | 101/101 | 0.30/0.20 | 0.9/0.9 | 1.0/1.0 | 0/0 |
| image_lichee_ttygs0 | 3/3/0 | 3/3/0 | 6/0/0 | 6/0/0 | 0/0 | 0.09/0.02 | 0.8/0.8 | 0.7/0.7 | 0/0 |
| install_lichee_script | 4/5/0 | 4/5/0 | 9/0/0 | 9/0/0 | 0/0 | 1.47/1.61 | 0.9/0.9 | 1.1/1.0 | 0/0 |
| licences | 14/0/0 | 14/0/0 | 14/0/0 | 14/0/0 | 0/0 | 0.09/0.02 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| lichee_boot | 4/6/0 | 4/6/0 | 10/0/0 | 10/0/0 | 0/0 | 3.78/3.71 | 0.9/0.9 | 1.0/1.0 | 0/0 |
| lichee_init | 3/17/0 | 3/17/0 | 14/6/0 | 15/5/0 | 101/101 | 106.20/89.97 | 0.8/0.9 | 1.1/1.2 | 0/0 |
| lichee_install | 3/3/0 | 3/3/0 | 6/0/0 | 6/0/0 | 0/0 | 1.32/1.10 | 0.9/0.9 | 1.1/1.0 | 0/0 |
| lichee_s25_patch | 3/10/0 | 3/10/0 | 13/0/0 | 13/0/0 | 0/0 | 0.55/0.42 | 0.9/1.0 | 1.0/1.0 | 0/0 |
| lichee_s95 | 3/12/0 | 3/12/0 | 13/2/0 | 13/2/0 | 101/101 | 61.39/63.34 | 0.8/0.8 | 1.2/1.2 | 0/0 |
| lichee_wifi_log | 3/11/0 | 3/11/0 | 14/0/0 | 14/0/0 | 0/0 | 1.40/1.31 | 0.9/1.0 | 1.1/1.1 | 0/0 |
| luma_region_cases | 27/0/0 | 27/0/0 | 27/0/0 | 27/0/0 | 0/0 | 1.33/1.26 | 8.2/8.3 | 8.2/8.3 | 0/0 |
| mcp_content_cases | 21/0/0 | 21/0/0 | 21/0/0 | 21/0/0 | 0/0 | 0.19/0.10 | 5.2/5.2 | 5.2/5.2 | 0/0 |
| mp4_ffprobe | 9/0/0 | 9/0/0 | 9/0/0 | 9/0/0 | 0/0 | 30.51/30.12 | 11.4/10.7 | 11.5/10.7 | 0/0 |
| mp4_memory | 8/0/0 | 8/0/0 | 8/0/0 | 8/0/0 | 0/0 | 14.35/17.25 | 9.8/10.1 | 9.9/10.9 | 0/0 |
| mp4_probe_cases | 29/0/0 | 29/0/0 | 29/0/0 | 29/0/0 | 0/0 | 6.94/4.54 | 9.8/9.9 | 9.9/9.9 | 0/0 |
| mp4_probe_edge | 20/0/0 | 20/0/0 | 20/0/0 | 20/0/0 | 0/0 | 5.42/3.78 | 9.8/9.8 | 9.9/9.6 | 0/0 |
| mp4_roundtrip | 20/0/0 | 20/0/0 | 20/0/0 | 20/0/0 | 0/0 | 13.91/12.88 | 11.0/10.1 | 10.7/10.8 | 0/0 |
| mp4_stream_cases | 8/0/0 | 8/0/0 | 8/0/0 | 8/0/0 | 0/0 | 22.13/26.44 | 12.9/12.6 | 13.4/13.2 | 0/0 |
| occlusion_cases | 11/0/0 | 11/0/0 | 11/0/0 | 11/0/0 | 0/0 | 0.65/0.45 | 6.2/6.2 | 6.2/6.2 | 0/0 |
| pi_build_image | 5/24/0 | 5/24/0 | 7/22/0 | 7/22/0 | 101/101 | 1.54/1.18 | 1.0/1.0 | 1.2/1.2 | 0/0 |
| pi_cli | 3/5/0 | 3/5/0 | 8/0/0 | 8/0/0 | 0/0 | 0.53/0.08 | 0.8/0.8 | 2.5/2.5 | 0/0 |
| pi_firstboot_unit | 3/3/0 | 3/3/0 | 6/0/0 | 6/0/0 | 0/0 | 0.09/0.01 | 0.8/0.8 | 0.7/0.7 | 0/0 |
| pi_image_env | 4/2/0 | 4/2/0 | 6/0/0 | 6/0/0 | 0/0 | 0.09/0.02 | 0.8/0.8 | 0.7/0.7 | 0/0 |
| pi_install | 5/9/0 | 5/9/0 | 14/0/0 | 14/0/0 | 0/0 | 9.97/9.81 | 1.0/1.0 | 1.1/1.1 | 0/0 |
| pi_install_script | 3/3/0 | 3/3/0 | 6/0/0 | 6/0/0 | 0/0 | 8.38/8.31 | 0.9/1.0 | 1.0/1.0 | 0/0 |
| pi_record_contract | 15/0/0 | 15/0/0 | 15/0/0 | 15/0/0 | 0/0 | 6.94/6.11 | 9.8/9.9 | 9.7/9.7 | 0/0 |
| pi_record_modes | 3/4/0 | 3/4/0 | 7/0/0 | 7/0/0 | 0/0 | 3.27/2.47 | 0.9/0.9 | 4.4/4.4 | 0/0 |
| pi_service_unit | 3/3/0 | 3/3/0 | 6/0/0 | 6/0/0 | 0/0 | 0.09/0.02 | 0.8/0.8 | 0.7/0.7 | 0/0 |
| pi_touch_hid | 3/7/0 | 3/7/0 | 10/0/0 | 10/0/0 | 0/0 | 0.16/0.06 | 0.8/0.8 | 0.9/0.9 | 0/0 |
| pi_update_via_bridge | 3/11/0 | 3/11/0 | 8/6/0 | 8/6/0 | 101/101 | 2.92/2.74 | 1.6/1.6 | 1.7/1.7 | 0/0 |
| readme_record_parity | 3/13/1 | 3/13/1 | 16/0/1 | 16/0/1 | 0/0 | 0.17/0.08 | 0.9/0.9 | 0.9/0.9 | 0/0 |
| record_backend_parity | 12/2/0 | 12/2/0 | 13/0/0 | 13/0/0 | 0/0 | 7.11/6.01 | 9.8/9.8 | 9.8/9.7 | 0/0 |
| record_caps_messages | 30/0/0 | 30/0/0 | 30/0/0 | 30/0/0 | 0/0 | 0.13/0.05 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| record_check_script | 6/3/0 | 6/3/0 | 9/0/0 | 9/0/0 | 0/0 | 7.06/5.39 | 8.4/8.5 | 9.4/9.5 | 0/0 |
| record_cleanup_cases | 18/0/0 | 18/0/0 | 18/0/0 | 18/0/0 | 0/0 | 1.01/0.87 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| record_fake_e2e | 11/1/0 | 11/1/0 | 12/0/0 | 12/0/0 | 0/0 | 10.63/7.96 | 8.8/8.7 | 10.8/10.4 | 0/0 |
| record_headers_cases | 10/0/0 | 10/0/0 | 10/0/0 | 10/0/0 | 0/0 | 0.12/0.04 | 0.9/0.9 | 0.9/0.9 | 0/0 |
| record_headers_fps | 3/2/0 | 3/2/0 | 5/0/0 | 5/0/0 | 0/0 | 3.68/3.68 | 0.9/0.9 | 7.5/7.5 | 0/0 |
| record_meta_cases | 19/0/0 | 19/0/0 | 19/0/0 | 19/0/0 | 0/0 | 2.16/2.54 | 12.1/12.1 | 12.1/12.1 | 0/0 |
| record_params_cases | 20/0/0 | 20/0/0 | 20/0/0 | 20/0/0 | 0/0 | 0.12/0.02 | 0.9/1.0 | 0.9/1.0 | 0/0 |
| record_preflight_cases | 18/0/0 | 18/0/0 | 18/0/0 | 18/0/0 | 0/0 | 0.12/0.05 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| record_progress_cases | 14/0/0 | 14/0/0 | 14/0/0 | 14/0/0 | 0/0 | 0.73/0.64 | 0.9/1.0 | 0.9/1.0 | 0/0 |
| record_query_cases | 24/0/3 | 24/0/3 | 24/0/3 | 24/0/3 | 0/0 | 0.12/0.03 | 1.0/1.0 | 1.0/1.0 | 0/0 |
| record_queue_stress | 12/0/0 | 12/0/0 | 12/0/0 | 12/0/0 | 0/0 | 6.48/6.40 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| record_report_am62p | 8/0/1 | 8/0/1 | 8/0/1 | 8/0/1 | 0/0 | 0.12/0.03 | 0.9/0.9 | 0.9/0.9 | 0/0 |
| record_report_noise | 10/0/0 | 10/0/0 | 10/0/0 | 10/0/0 | 0/0 | 0.10/0.02 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| record_report_size | 9/0/0 | 9/0/0 | 9/0/0 | 9/0/0 | 0/0 | 0.12/0.03 | 1.2/1.2 | 1.2/1.2 | 0/0 |
| record_report_wire | 3/3/0 | 3/3/0 | 6/0/0 | 6/0/0 | 0/0 | 14.13/14.47 | 1.1/1.1 | 19.9/19.3 | 0/0 |
| record_soak_script | 3/5/0 | 3/5/0 | 8/0/0 | 8/0/0 | 0/0 | 1.37/1.14 | 1.0/0.9 | 1.0/1.0 | 0/0 |
| record_tool_schema | 3/5/0 | 3/5/0 | 8/0/0 | 8/0/0 | 0/0 | 0.68/0.41 | 0.9/0.9 | 5.0/5.0 | 0/0 |
| record_unsupported_replies | 34/0/2 | 34/0/2 | 34/0/2 | 34/0/2 | 0/0 | 0.19/0.12 | 0.9/0.9 | 0.9/0.9 | 0/0 |
| record_until_event_script | 4/4/0 | 4/4/0 | 8/0/0 | 8/0/0 | 0/0 | 2.10/1.03 | 0.9/1.0 | 7.8/7.7 | 0/0 |
| record_wire_cases | 8/3/0 | 8/3/0 | 10/1/0 | 10/1/0 | 101/101 | 3.90/3.16 | 1.2/1.2 | 8.8/8.8 | 0/0 |
| recordings_retention | 25/0/0 | 25/0/0 | 25/0/0 | 25/0/0 | 0/0 | 0.39/0.32 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| refresh_measure_cases | 21/0/0 | 21/0/0 | 21/0/0 | 21/0/0 | 0/0 | 19.76/19.59 | 7.4/7.4 | 7.4/7.4 | 0/0 |
| scene_motion_cases | 16/0/0 | 16/0/0 | 16/0/0 | 16/0/0 | 0/0 | 1.69/1.84 | 0.8/0.8 | 0.8/0.8 | 0/0 |
| score_csv_cases | 15/0/2 | 15/0/2 | 15/0/2 | 15/0/2 | 0/0 | 5.73/5.71 | 4.7/4.7 | 4.7/4.7 | 0/0 |
| score_plot_cases | 13/0/0 | 13/0/0 | 13/0/0 | 13/0/0 | 0/0 | 0.45/0.37 | 2.1/2.2 | 2.1/2.2 | 0/0 |
| sensor_modes_cases | 19/0/0 | 19/0/0 | 19/0/0 | 19/0/0 | 0/0 | 0.09/0.03 | 0.7/0.7 | 0.7/0.7 | 0/0 |
| setup_page | 8/0/0 | 8/0/0 | 8/0/0 | 8/0/0 | 0/0 | 0.09/0.02 | 0.6/0.7 | 0.6/0.7 | 0/0 |
| still_while_record | 3/2/0 | 3/2/0 | 5/0/0 | 5/0/0 | 0/0 | 5.56/4.88 | 0.9/1.0 | 7.7/7.7 | 0/0 |
| tailvision | 969/26/5 | 969/26/5 | 975/20/5 | 975/20/5 | 101/101 | 491.40/489.70 | 42.3/41.5 | 40.5/42.3 | 0/0 |
| tv02_fixture_limits | 0/2/0 | 0/2/0 | 0/2/0 | 0/2/0 | 101/101 | 0.12/0.02 | 1.1/1.1 | 1.1/1.1 | 0/0 |
| tvr1_robustness | 34/0/0 | 34/0/0 | 34/0/0 | 34/0/0 | 0/0 | 20.39/20.58 | 10.6/10.7 | 10.6/10.7 | 0/0 |

## 5. Remaining failures by class (AFTER)

The classes follow native-test-run-3.md section 6. Class G is new on this
board. The failed-test sets of the two modes are the same, except for the one
F test that fails only in t1.

| class | t1 | def | executables | deciding file:line |
|---|---:|---:|---|---|
| A. `src/screen*` fixture paths (#472) | 40 | 40 | `tailvision` 20, `fuzz_regressions` 20 | `src/screen.rs:1945` (panic `:1948`), `:2098` (`:2101`), `:2147` (`:2148`), `:2153` (`:2154`); `src/screen/rig_tests.rs:26` (`:50`); `src/screen/plausibility.rs:355` (`:358`). All use `env!("CARGO_MANIFEST_DIR")`. |
| B. `tests/tv02_fixture_limits.rs` (#472) | 2 | 2 | `tv02_fixture_limits` | `tests/tv02_fixture_limits.rs:29` (`CARGO_MANIFEST_DIR`). Panics at `:37` and `:84`: `cannot read /home/orion/connected-work/task/tests/fixtures...` |
| C. #597's files | 2 | 2 | `debug_peak_alloc` (NORESULT), `glitch_real_fixture` 1 | `tests/debug_peak_alloc.rs:412` (`CARGO_MANIFEST_DIR`, panic at `:414` before libtest prints a result). `tests/glitch_real_fixture.rs:22` `FIXTURE_DIR`, panic at `:150`: `fixture missing: .../glitch-real/rt1170/quiet.mp4`. |
| D. board-model dependence | 2 | 2 | `record_wire_cases` 1, `http_surface` 1 | `tests/record_wire_cases.rs:561-571` and `tests/http_surface.rs:163-181` (details below) |
| E. missing pack path | **0** | **0** | - | `PACK_PATHS` covers every path the tests read on this board. |
| F. BusyBox `argv[0]` / ash applets | 8 | 7 | `lichee_init` 6 (5 in def), `lichee_s95` 2 | `tests/lichee_init.rs`, `tests/lichee_s95.rs:41` (details below) |
| G. BusyBox userland lacks GNU options (new) | 40 | 40 | `pi_build_image` 22, `image_lichee_build` 9, `pi_update_via_bridge` 6, `image_lichee_fetch` 3 | `tar czf`/`cJf`, `cp --reflink=auto`, `find -delete` (details below) |
| real product failures | **0** | **0** | - | No wrong value, crash or timeout from tailvision's own code on the C906. |
| **total** | **94** | **93** | | |

**Class A, the 20 tests.** They are the same 20 as in rpi5 run 3 section 6, in
each unit-test executable:

- `screen::low_peak_tests::`: `in_place_flips_match_the_copying_ones`,
  `row_resize_matches_the_image_crate`
- `screen::multi::candidates::tests::`: `candidates_cost_little_next_to_detect_all`,
  `candidates_hold_both_tv02_panels`
- `screen::plausibility::tests::plausibility_`: `scene_screens_pass`,
  `tv02_false_outlines_fail`, `tv02_m5stack_face_fails`, `tv02_truth_panels_pass`
- `screen::rectify_orientation_tests::the_scene_fixture_matches_too`
- `screen::rig_tests::tv02_`: `corners_within_2px`, `finds_exactly_the_two_panels`,
  `matching_helpers`, `region_corners_within_2px`, `region_tight_box_within_2px`,
  `truth_parses_and_is_sane`
- `screen::tests::`: `decode_jpeg_matches_the_copying_conversion`,
  `detects_the_lcd_in_the_fixture_photos`,
  `finds_every_screen_in_a_lit_cluttered_frame`, `finds_every_screen_in_a_wide_frame`,
  `finds_the_screen_in_a_rough_region`

The panic in each is a `NotFound` unwrap on `/home/orion/connected-work/task/tests/fixtures/...`.

### Class D, board-model dependence

1. **`record_wire_cases::caps_refusals_are_plain_in_the_tool_reply_and_the_http_error`**,
   panic `tests/record_wire_cases.rs:571:5` with message `200`.
   - The "host that is no known board" leg (`:561`, `model: None`) leaves
     `TAILVISION_DT_MODEL` unset.
   - The server therefore reads the real `/proc/device-tree/model`
     (`src/board.rs:79-80`), which is `LicheeRv Nano`.
   - So the board is known, and `/record.mp4?seconds=1` answers 200 instead of
     >= 400 with "could not tell which board it is running on".
   - This is the case the parallel item record-wire-noboard fixes.
2. **`http_surface::tool_failures_are_is_error_results`**, panic
   `tests/http_surface.rs:479:9`:
   ```
   list_formats: {"id":9,"jsonrpc":"2.0","result":{"content":[{"text":"Available cameras\n-----------------\n0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)\n    Modes: 'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]","type":"text"}],"isError":false}}
     left: Bool(false)
    right: true
   ```
   - `Server::start_with` (`tests/http_surface.rs:163-181`) passes
     `--device <missing>`, `--no-gadget` etc., but sets no `TAILVISION_DT_MODEL`
     and no still program.
   - On the LicheeRV the server picks the CSI backend from the real model.
   - `list_formats` then calls `libcamera::describe()` (`src/main.rs:887-891`),
     which runs the still program chosen by `--still auto`: the first of
     `rpicam-still`/`cvi-still` on PATH (`src/libcamera.rs:54-60`). Here that
     is the board's real `/usr/bin/cvi-still`, which listed the real IMX708.
   - The test expects "no camera" and fails at the first tool, so
     `take_screenshot` and the later tools were never called.
   - On a host that is no board, `list_formats` fails and the test passes.

### Class F, BusyBox `argv[0]` and ash applets

On this BusyBox, `sleep` is an ash builtin (`type sleep` printed
`sleep is a shell builtin`), and `/bin/sleep` is a link to `busybox`. Three
effects follow, each checked on the board with a hand-built copy of the
`tests/lichee_init.rs` rig (stubs only) in the scratch dir:

1. **A `sleep 1 &` child of a stub script never execs.** It keeps the parent's
   cmdline and `comm`. While the fake tailvision (`/bin/sh .../stub/tailvision`,
   pid 3710) ran, its child 3827 also had `comm=tailvision` and the same
   cmdline. The rig's `procs()` (`tests/lichee_init.rs:199-222`) counts by
   cmdline, so it sees two loops, tailvisions, dnsmasqs or cvi-stills where
   there is one:
   - `second_start_is_a_no_op` (`:289`, left 2, right 1)
   - `five_restarts_leave_one_loop_and_one_tailvision` (`:310`, 2 vs 1)
   - `restart_leaves_exactly_one_usb_dnsmasq` (`:405`, 2 vs 1)
   - `stop_leaves_no_capture_child` (`:239`, `timeout: cvi-still up`, because
     `cvis() == 1` is rarely true; t1 only, it passed in def)
2. **The fake's TERM trap `sleep "${FAKE_TERM_DELAY}"` (`tests/lichee_init.rs:68`)
   returns early.** With `FAKE_TERM_DELAY=2`, the fake tailvision was gone
   within 0.2 s of `killall tailvision`, `clean` was still written, and `stop`
   returned at once. So `stop_gives_tailvision_its_grace_time_without_usleep`
   fails at `:264` (`stop took 230.457163ms`, expects >= 1.9 s). The likely
   cause is the SIGCHLD of the killed `sleep 1 &` child interrupting the
   in-process sleep; that was not traced further. It is the fake's behaviour,
   not S96's: S96 waits on `pidof` (`deploy/lichee/S96tailvision` `stop()`).
3. **`stubs_ignore_a_foreign_tailvision` fails at `:534` with "foreign
   tailvision was killed".** The test copies `/bin/sleep` to
   `foreign/tailvision` (`:509-512`). `fs::copy` follows the link and copies
   `busybox`. Started as `tailvision`, BusyBox finds no applet of that name and
   exits at once, so `try_wait()` reports it gone. Nothing killed it. This is
   class F proper (BusyBox dispatches on `argv[0]`).

`lichee_s95`: `start_twice_runs_one_daemon_and_one_key_loop` (`tests/lichee_s95.rs:199`,
"second start stacked another key loop", left 0, right 1) and
`twenty_restarts_leave_one_daemon_and_one_loop` (`:275`, 0 vs 1).

- The rig's PATH `sleep` stub (`tests/lichee_s95.rs:41`, `exec /bin/sleep 0.1`)
  is never used because the builtin wins.
- So the key loop sleeps the script's real 15 s (`deploy/lichee/S95tailscaled:66`).
- No `tailscale up` call falls into the 1.2 s window of `up_callers()`
  (`:149-157`).

The service was not touched by any of this. The stubs only act on processes
carrying the rig's `STUB_DIR`, and the PID was the same before and after
(section 8).

**Fix 3a4b538 (BusyBox `argv[0]` in `record_cleanup`) works on a BusyBox board.**
`record_cleanup::tests::kills_a_real_process` was `ok` in both runs and both
modes, in `tailvision`, `fuzz_regressions` and `record_cleanup_cases`.
`record_cleanup_cases` was 18/0/0 everywhere (15/1/0 in run 2.0). This is the
first BusyBox run of that fix.

### Class G, BusyBox userland lacks GNU options

These tests drive host-side build and update scripts, or build their fixtures
with GNU-only options:

- **`tar czf` / `tar cJf` in the test itself.** BusyBox tar printed
  `tar: unrecognized option: z`.
  - `pi_build_image` 22: `tests/pi_build_image.rs:278`, assertion
    `st.success()` at `:285`.
  - `image_lichee_build::tailscale_is_downloaded_when_missing`:
    `tests/image_lichee_build.rs:737`, assertion at `:744`.
  - `image_lichee_fetch` 3 (`archive_without_an_img_fails`,
    `empty_cache_fetches_everything_then_second_run_is_a_no_op`,
    `release_and_image_overrides_change_url_and_file`):
    `tests/image_lichee_fetch.rs:128` (`cJf`), assertion at `:135`.
- **`cp --reflink=auto` in the script under test.**
  `deploy/build-image-lichee.sh:226` gives `cp: unrecognized option: reflink=auto`.
  - Affected in `image_lichee_build`: `a_second_run_succeeds_and_replaces_the_image`,
    `boot_remove_follows_the_switches`, `installs_files_with_modes`,
    `no_password_locks_root_and_empty_settings_write_nothing`,
    `open_network_and_special_ssid`, `ssh_key_decides_sshd_and_authorized_keys`,
    `values_from_image_env_reach_the_staged_files` (all panic at
    `tests/image_lichee_build.rs:283`, `ok()`).
  - Also `a_debugfs_error_message_fails_the_build_too` (`:690`, the expected
    `write: boom` never comes because `cp` fails first).
  - `deploy/` is read-only and the script is meant for a GNU host.
- **`find -delete` in the test's own `umount` stub.**
  `tests/pi_update_via_bridge.rs:36` gives `find: unrecognized: -delete`.
  - Affected (`pi_update_via_bridge`):
    `card_with_existing_directories_and_old_files_is_overwritten` (`:295`),
    `card_without_config_directories_works` (`:258`),
    `commented_overlay_does_not_count_as_present` (`:331`),
    `existing_overlay_is_not_appended_again` (`:314`),
    `installs_files_with_install_sh_paths_and_modes` (`:161`),
    `relative_target_dir_is_relative_to_repo_root` (`:349`).

None of these are C906 or tailvision runtime results. They say that the
host-image tests need GNU tar/cp/find. rpi5 (Raspberry Pi OS, GNU userland) had
no class G.

### BEFORE's 281 per mode, by class

All 281 are environment failures; none is real.

- 40 class A, 2 class B, 2 class C.
- 12 `netmgr::tests::*` (6 in `tailvision`, 6 in `fuzz_regressions`:
  `any_online_cases`, `dev_status_fixture`, `has_connection_cases`,
  `ip4_address_cases`, `saved_networks_cases`, `wifi_list_fixture`). Each
  panics at `src/netmgr.rs:680`:
  `/home/orion/connected-work/task/tests/fixtures/nmcli/*.txt: No such file or directory`.
  Since da530e1 these read their fixtures through `TAILVISION_TEST_ROOT`; all
  12 pass in AFTER.
- 225 compile-time checkout and binary paths. By panic message (t1 logs):
  - 114 `NotFound` unwraps
  - 24 `spawn tailvision: NotFound`, plus 4 `run tailvision`, 4
    `tailvision binary ... not found`, 1 `run:` and 1 `the cvi backend run failed`
  - 10 `IoError(NotFound)`
  - 12 `<host>/README.md`
  - `sh: can't open <host>/deploy/...` in 9 + 9 + 5 + 3 + 2 + 1 cases
  - 7 `read src/gadget.rs`, 6 `read unit`
  - 5 `fuzz/seeds/*`
  - assertions that follow a script that could not be opened
- Class D is masked in BEFORE because the server cannot be spawned. Class G is
  masked because the scripts are missing.
- Class F: 0. `kills_a_real_process` passes (above).

## 6. Comparison

| | run 2.0 (`dc4d8bd`, tailvision-01) | this BEFORE (`9131501`) | this AFTER (`9131501`, `-r`) | rpi5 run 3 AFTER-2 (`1e721a4`+fix) |
|---|---:|---:|---:|---:|
| executables | 93 | 95 | 95 | 95 |
| passed per mode | 2982 | 3282 | 3468 / 3469 | 3467 |
| failed per mode | 270 | 281 | **94 / 93** | 45 |
| ignored | 22 | 24 | 24 | 24 |
| leaks | 0 | 0 | 0 | 0 |

**Run 2.0 to BEFORE (270 to 281).** The per-executable failed counts are equal
except:

- `record_cleanup_cases` 1 to 0, and `kills_a_real_process` gone from
  `tailvision` and `fuzz_regressions`: -3 (fix 3a4b538).
- `netmgr::tests` +6 in each unit-test executable: +12. These tests read
  fixture files since da530e1.
- The new executables `debug_peak_alloc` (NORESULT) and `glitch_real_fixture`: +2.

270 - 3 + 12 + 2 = 281.

**BEFORE to AFTER (281 to 94/93).** The pack removes 225 path failures and the
12 `netmgr` ones. Behind them it exposes class D (2), class F (8/7) and class G
(40), which could not be reached before.

**AFTER against rpi5 AFTER-2 (45).**

- Classes A + B + C are 44 on both boards. They are the same tests, plus
  `glitch_real_fixture` and `debug_peak_alloc`.
- Class D is 2 here against 1 on rpi5. The extra one is `http_surface`, which
  fails only where the auto-chosen still program exists and lists a real
  camera. It passed on rpi5 (12/0/0).
- Class F (8/7) and class G (40) are BusyBox-only. rpi5 runs Raspberry Pi OS.
- 45 - 1 (rpi5 D) + 2 (D) + 8 (F) + 40 (G) = 94.

## 7. Memory, OOM, leaks, writes outside the scratch dir

### 7.1 Peak RSS against 128 MB

- The highest peak was 43.1 MB (`fuzz_regressions`, BEFORE default). In AFTER
  it was 42.3 MB (`tailvision`, default). That is about a third of the 128 MB,
  with about 55 MB available to user space next to the service.
- Run 2.0 had 41.5 MB. No executable came near the limit.

### 7.2 OOM and TMPDIR

- **OOM kills: none.** After the runs, `dmesg | grep -ciE "oom|killed process"`
  gave 0. So did `/var/log/messages`, `/var/log/messages.0` and
  `/tmp/messages*`.
- The dmesg ring buffer turns over, so its line count (629 before, 625 after
  BEFORE) does not mark new lines. The full buffer and the syslog files were
  searched instead.
- **TMPDIR leaks: 0** for every executable in both runs and both modes
  (`leaks=0` in all four VERDICT lines).

### 7.3 Writes and side effects outside the scratch dir

- **BEFORE wrote under the compile-time checkout path.** The mtime of
  `/home/orion/connected-work/task/target/` changed to 2026-12-25 00:28:34 UTC,
  while `pi_update_via_bridge` ran.
  - `relative_target_dir_is_relative_to_repo_root`
    (`tests/pi_update_via_bridge.rs:341-348`) creates
    `paths::repo_root()/target/pi_bridge_rel_<pid>` and removes it.
  - Without `TAILVISION_TEST_ROOT`, `repo_root()` is the compile-time path,
    which existed on this board as the old leftover.
  - The tree's file list was unchanged: 45 entries, the same
    `find | sort | md5sum`, `9eab42f9...`. No file in it was newer than the run.
  - In AFTER the same test writes under `after-scratch/checkout`.
- The screen-test PNGs went to `$S/{before,after}-scratch/screen`: 41 entries
  and 3.9 MB each, through `TAILVISION_SCREEN_TEST_DIR`.
- `find / -xdev -newer $S/stamp` (excluding `/proc`, `/sys`, `/dev` and `$S`)
  listed only:
  - that `target/` directory
  - `/var/lib/tailscale/tailscaled.log{1,2}.txt`
  - `/etc/resolv.conf` with `/etc`, at 00:35:19, which tailscaled logged as
    `resolv-conf-overwritten`. That is the system's DHCP/DNS; its content is
    unchanged (see the `/usr`/`/etc` md5 list in section 8).
  - `/tmp`, where syslog rotated to `messages.1`.
- **AFTER reached the board's real camera pipeline.** dmesg logged bursts of
  `vpss_open`/`open channel no. 0`/`vpss_release` at:

  | uptime (s) | UTC | executables running then |
  |---|---|---|
  | 38165-38176 | 01:11:10-01:11:21 | `fuzz_regressions` t1 |
  | 38669-38676 | 01:19:34-01:19:41 | `fuzz_regressions` def |
  | 40671-40704 | 01:52:56-01:53:29 | `http_surface` t1 and def |
  | 41294-41323 | 02:03:19-02:03:48 | `pi_record_contract` def, `pi_record_modes`, `record_backend_parity` |
  | 41398-41435 | 02:05:03-02:05:40 | `record_report_wire`, `record_tool_schema`, `record_wire_cases` |

  - BEFORE has no such burst. Its server spawns failed, and the service's own
    periodic camera opens stop at uptime 29853, before the runs.
  - The attribution is proven only for `http_surface`, whose reply carries the
    real sensor list (class D). The others are time correlation only.
  - Mechanism: a test-spawned server on a LicheeRV picks the CSI backend from
    the real device-tree model. Where the test does not pin the still program,
    `--still auto` finds the real `/usr/bin/cvi-still` on PATH.
  - The service kept its PID and kept running. The camera's effect on the
    service was not examined beyond that.

## 8. Board state and cleanup evidence

| check | before (2026-12-24 23:02 UTC) | after (2026-12-25 02:26 and 02:34 UTC) |
|---|---|---|
| `pidof tailvision` | **4026** | **4026** |
| start time (`/proc/4026/stat` field 22) | 2472932 | 2472932 |
| `ls -l /etc/init.d/S96tailvision` | `-rwxr-xr-x 1 root root 4337 Dec 22 12:44` | same |
| `md5sum /etc/init.d/S96tailvision` | **`f00207a384eaa4beb546dae5aa1be55d`** | **`f00207a384eaa4beb546dae5aa1be55d`** |
| `md5sum /usr/bin/tailvision` | `40fd4f6d0c4eb8f571e60e753c7458e4` | same |
| md5 of every file and link under `/usr` and `/etc` | 29057 entries, list md5 `ce5148be14a705d57695f9ebf3e1f662` | 29057 entries, same list md5, `diff` empty |
| `free -m` (used / available) | 66 / 55 | 66 / 54 |
| `ls -A /root` | 27 entries, md5 `7467f208...` | 27 entries, md5 `7467f208...` (after `rm -rf $S`) |
| `/tmp` | `dbus messages messages.0 ssdpd.cache` | the same plus `messages.1` (syslog rotation) |

- Nothing was installed. S96tailvision was not touched, the service was not
  restarted, and nothing was flashed.
- The `/usr`/`/etc` lists were kept inside `$S`.
- No process of the runs was left: no cmdline with `ntr-c906`, `tv-init` or
  `tvtest` before the removal.

Scratch dir, after copying `before/` and `after/` back with `tar` over ssh
(206.7 MB at removal):

```
$ rm -rf /root/ntr-c906; ls -ld /root/ntr-c906; ls -d /root/ntr*
ls: /root/ntr-c906: No such file or directory
ls: /root/ntr*: No such file or directory
```

The leftover screen-test tree from an earlier run (docs/native-test-run-2.md
section 2.0):

- `/home/orion` was dated Dec 24 00:30. No `orion` user exists in `/etc/passwd`.
  It held only the screen-test PNGs under the compile-time checkout path.
- It has 45 entries in total: 36 PNG files in 9 directories, 3992 kB
  (`du -sk`), and `find | sort | md5sum` `9eab42f9bf13b21832a038568c41e842`.
  This is the same set that run 2.0 recorded; "45" counts the entries, not the
  PNGs.
- Its listing before removal:

```
/home/orion
/home/orion/connected-work
/home/orion/connected-work/task
/home/orion/connected-work/task/target
/home/orion/connected-work/task/target/screen-tests
/home/orion/connected-work/task/target/screen-tests/region-crop.png
/home/orion/connected-work/task/target/screen-tests/synthetic-dark-ui
/home/orion/connected-work/task/target/screen-tests/synthetic-dark-ui/{bezel_hole,bright,content,edges,glow0,glow1,glow2,gray,lines,scene}.png
/home/orion/connected-work/task/target/screen-tests/synthetic-keystone
/home/orion/connected-work/task/target/screen-tests/synthetic-keystone/{bezel_hole,bright,content,edges,glow0,gray,lines,scene}.png
/home/orion/connected-work/task/target/screen-tests/synthetic-light-desk
/home/orion/connected-work/task/target/screen-tests/synthetic-light-desk/{bezel_hole,bright,content,edges,glow0,gray,lines,scene}.png
/home/orion/connected-work/task/target/screen-tests/wide-lens
/home/orion/connected-work/task/target/screen-tests/wide-lens/{bezel_hole,bright,content,edges,glow0,gray,lines,rectified,scene}.png
```

Brace groups condense the 36 file lines. The board printed one path per line.
Then:

```
$ rm -rf /home/orion; ls -ld /home/orion; ls -la /home
ls: /home/orion: No such file or directory
total 12
drwxr-xr-x    3 root     root          4096 Dec 25 02:34 .
drwxr-xr-x   17 root     root          4096 Dec 24 14:35 ..
dr-xr-xr-x    2 ftp      ftp           4096 Nov  9 05:45 ftp
$ pidof tailvision
4026
```

The whole `/home/orion` tree was removed because it contained nothing but this
test leftover. Nothing else was removed.

## 9. What was and was not run on the board

- **Run:** all 95 test executables of `9131501`, in both thread modes, without
  and with the checkout pack. The tests start `sh`, BusyBox applets and the
  release `tailvision`/`fake_cvi_still` from the pack. The init-script tests
  (`lichee_init`, `lichee_s95`) ran S96tailvision/S95tailscaled copies against
  stubs. Nothing was skipped.
- **Not run:** nothing was installed or flashed. The service was not restarted,
  and no deploy script ran against the real system.
- **Not claimed:** no camera, Wi-Fi, USB gadget, touch, keyboard or LED
  behaviour is claimed. The camera opens of section 7.3 were side effects of
  test servers, not judged results.
- After the runs, about 3 minutes of hand diagnosis ran in the scratch dir (the
  class F rig copy). It used stub programs only, and `type sleep`.

## 10. Handoffs

(a) **To plan #472 (`src/screen*`, `tests/fixtures/tv02_*`, `tests/tv02_fixture_limits.rs`):**

- Class A, 40 per mode, the same 20 tests as rpi5 run 3. Their fixture paths
  use `env!("CARGO_MANIFEST_DIR")`:
  - `src/screen.rs:1945`, `:2098`, `:2147`, `:2153`
  - `src/screen/rig_tests.rs:26`
  - `src/screen/plausibility.rs:355`
  - `src/screen/multi/candidates.rs:803`
  - `src/screen/timing_tests.rs:86`
  - `src/screen.rs:2128` is the PNG output fallback
- Class B, 2 per mode: `tests/tv02_fixture_limits.rs:29`.
- They need the `TAILVISION_TEST_ROOT` fallback of `tests/support/paths.rs`.
  The pack already ships `tests/fixtures`.

(b) **To plan #602 (`src/lens.rs`):** no `lens::` test failed in either run.
Nothing to hand over.

(c) **To plan #567 (board-stage-runner) and plan #601 (harness-rpi5), `tools/native-test-run/`:**

1. `run.sh -r PACK.tar.gz` fails on BusyBox builds without `tar -z`, as on
   tailvision-01: `tar: invalid tar magic`, `unpacking ... failed`. The
   fallback after `tar -xzf` should be `gzip -dc "$PACK" | tar -xf - -C ...`
   rather than `tar -xf "$PACK"`. Workaround used here: `gzip -dc` on the
   board and `-r pack.tar`.
   **Done 2026-12-27:** `run.sh` now falls back to `gzip -dc "$PACK" | tar -xf -`,
   and a plain `.tar` still works (plan #615 item c-runsh). No test covers
   `run.sh`; checked by hand on the host with GNU tar, dash and BusyBox 1.36.1
   `sh`/`tar`, with a `.tar.gz`, a plain `.tar` and a bad pack (exit 2), and
   with a fake `tar` early on PATH that rejects `-z` and gzip input: the old
   script failed with `invalid tar magic`, the new one unpacks both packs and
   leaves no debris from the failed attempt.
2. `PACK_PATHS` has no gap on this board: class E is 0.
3. Tests that spawn the server run the board's real `cvi-still` (section 7.3).
   `run.sh` could export a non-board `TAILVISION_DT_MODEL`, or the tests could
   pin it (item (e)).
4. The README could say that board runs on BusyBox meet class F and G
   failures, and that the scratch dir must be on the SD card (as run 3 noted).
   **Done 2026-12-27:** in `tools/native-test-run/README.md` (plan #615 item
   c-runsh). Item 3 is still open.

(d) **To plan #597 (`tests/debug_peak_alloc.rs`, `tests/glitch_real_fixture.rs`):**
class C, 2 per mode. The paths are `tests/debug_peak_alloc.rs:412` (NORESULT)
and `tests/glitch_real_fixture.rs:22` `FIXTURE_DIR`; both fixtures are in the
pack.

**2026-12-27: the `debug_peak_alloc` half is done.** `fixture()` reads
`paths::repo("tests/fixtures/...")` (tests/support/paths.rs), which takes
`$TAILVISION_TEST_ROOT` when set. The `glitch_real_fixture` half stays open
with plan #597 (that file was not touched).

(e) **Unowned test files:** see section 11.

## 11. Real failures in unowned files

**Real product failures: none.** No test failed because tailvision's code gave
a wrong value, crashed or hung on the C906.

The failures below are **test defects** in files no open plan holds. They fail
on this board for environment reasons that the tests could handle. Each needs
a planner decision: a fix item, or skipping the tests on BusyBox boards.

| # | test | file:line | panic message | diagnosis |
|---|---|---|---|---|
| 1 | `record_wire_cases::caps_refusals_are_plain_in_the_tool_reply_and_the_http_error` | `tests/record_wire_cases.rs:571` (leg at `:561`) | `200` | The "no known board" leg leaves `TAILVISION_DT_MODEL` unset and reads the real model (`LicheeRv Nano`). Already covered by item record-wire-noboard. |
| 2 | `http_surface::tool_failures_are_is_error_results` | `tests/http_surface.rs:479` (server at `:163-181`) | `list_formats: {..."Available cameras ... imx708_wide ..."..."isError":false}` | The test server leaves the board model and the still program unpinned. On a LicheeRV `--still auto` runs the real `/usr/bin/cvi-still` and touches the real camera. Pin `TAILVISION_DT_MODEL` to a non-board model, and/or pass a still program that fails. |
| 3 | `lichee_init::{second_start_is_a_no_op, five_restarts_leave_one_loop_and_one_tailvision, restart_leaves_exactly_one_usb_dnsmasq, stop_leaves_no_capture_child}` | `tests/lichee_init.rs:289`, `:310`, `:405`, `:239` (counting in `procs()` `:199-222`) | `left: 2 right: 1`; `timeout: cvi-still up` | BusyBox ash runs `sleep 1 &` in a forked child without exec, so the child keeps the stub's cmdline. `procs()` counts by cmdline and sees two. Exclude children whose parent is also counted, or match on `/proc/PID/exe`. |
| 4 | `lichee_init::stop_gives_tailvision_its_grace_time_without_usleep` | `tests/lichee_init.rs:264` (fake trap `:68`) | `stop took 230.457163ms` | The fake tailvision's TERM trap `sleep "$FAKE_TERM_DELAY"` returns early under BusyBox ash (the builtin sleep is interrupted). The fake should loop until the delay has passed. |
| 5 | `lichee_init::stubs_ignore_a_foreign_tailvision` | `tests/lichee_init.rs:534` (copy at `:509-512`) | `foreign tailvision was killed` | It copies `/bin/sleep`, a link to `busybox`. Run as `tailvision`, BusyBox exits (applet not found), so it was never killed. Use a script, or the test executable itself, as the foreign process. |
| 6 | `lichee_s95::{start_twice_runs_one_daemon_and_one_key_loop, twenty_restarts_leave_one_daemon_and_one_loop}` | `tests/lichee_s95.rs:199`, `:275` (stub `:41`) | `second start stacked another key loop` / `key loops stacked up across restarts`, `left: 0 right: 1` | The PATH `sleep` stub is shadowed by the ash builtin. The loop sleeps 15 s (`deploy/lichee/S95tailscaled:66`), so no `tailscale up` call falls in the 1.2 s window. |
| 7 | `pi_build_image::*` (22) | `tests/pi_build_image.rs:278` (assert `:285`) | `assertion failed: st.success()` | `tar czf` builds the fixture; BusyBox tar has no `-z`. |
| 8 | `image_lichee_fetch::*` (3) | `tests/image_lichee_fetch.rs:128` (assert `:135`) | `assertion failed: st.success()` | `tar cJf`; BusyBox tar has no `-J`. |
| 9 | `image_lichee_build::tailscale_is_downloaded_when_missing` | `tests/image_lichee_build.rs:737` (assert `:744`) | `assertion failed: st.success()` | `tar czf`, as in 7. |
| 10 | `image_lichee_build::*` (8 more) | `tests/image_lichee_build.rs:283`, `:690`; cause in `deploy/build-image-lichee.sh:226` | `cp: unrecognized option: reflink=auto` | The script under test needs GNU `cp`. `deploy/` is read-only, and the script targets a GNU host. These tests are host-only by nature, so the choice is a skip on BusyBox or nothing. |
| 11 | `pi_update_via_bridge::*` (6) | `tests/pi_update_via_bridge.rs:36` (`umount` stub) | `find: unrecognized: -delete` | The test's own stub uses GNU `find -delete`. `rm -rf "$1"/* "$1"/.[!.]*` or `find ... -exec rm -rf {} +` works on BusyBox. |

Items 3-11 are the board's BusyBox userland (classes F and G). Items 1-2 are
board-model dependence (class D).

## 12. Host fixes: re-run of the eight fixed test executables

The defects of section 11 have been fixed on the host in the test files. This
section re-runs the eight affected executables on tailvision-01. It is a
partial run, **not** the whole suite.

### 12.1 Fix commits, regression tests, failing-first evidence

One row per fix. "Failing first" is quoted from the test commit's message
(host, scratch worktree with the pre-fix file plus the new test).

| file | section 11 item | test commit | fix commit | regression test | failing first (host) |
|---|---|---|---|---|---|
| `tests/record_wire_cases.rs` | 1 | `3a56fc2` | `99cdb0d` the no-known-board step sets `TAILVISION_DT_MODEL` to a model no board matches | `no_known_board_step_does_not_depend_on_the_host_device_tree` (reads the test file's source; spawns nothing) | pre-fix `99cdb0d^` + test: "Setup leaves the model to the host's /proc/device-tree/model ... at line(s) [564]"; passes at the tip |
| `tests/http_surface.rs` | 2 | `6935dac` failing test that the spawned server is pinned off the real camera | `0927833` pin board model and fake cvi-still for every spawned server (an earlier pin, `ddeee2d`, was not enough on the board) | the pin test of `6935dac` | the test commit's message gives no output; it is a failing test by its subject |
| `tests/lichee_init.rs` | 3, 4, 5 | `730a675` | `5ee3b0d` process counting, TERM delay and foreign process correct under BusyBox ash | four `busybox_*` tests | with only the `5ee3b0d` corrections reverted: `busybox_stop_gives_tailvision_its_grace_time` FAILED ("stop took 30.456885ms"); `busybox_second_start_is_a_no_op_and_restarts_keep_one_loop` FAILED (left: 2 right: 1); `busybox_restart_and_stop_leave_the_right_usb_dnsmasq_count` FAILED (timeout: dnsmasq up); `busybox_stubs_ignore_a_foreign_tailvision` ok (guards the stub only) |
| `tests/lichee_s95.rs` | 6 | `cc52817` | `a395f9b` sleep stub that works when `sleep` is an ash builtin | `key_loop_retries_at_stub_speed_under_busybox_ash` | `a395f9b^` file + test: "only 1 `tailscale up` calls in 4 s: the sleep stub was bypassed", 15 passed, 1 failed; tip 18 passed |
| `tests/pi_build_image.rs` | 7 | `e309b2d` | `d93601a` fixture built with `tar cf - \| gzip`; skip where the script's tar has no `-z` | `fixture_builds_without_gnu_tar_z` (helper `tar_no_z_child`) | `d93601a^` file + test: "tar: invalid option -- z", `assertion failed: st.success()` at the old `tar czf`; tip green |
| `tests/image_lichee_fetch.rs` | 8 | `9b2e5fc` | `ef6c1d1` fixture built with `tar cf - \| xz`; skip when tar lacks `-J` | `fixture_builds_and_reads_back`, `fixture_builds_when_tar_rejects_j` | on `ef6c1d1^`, `fixture_builds_when_tar_rejects_j` FAILED ("tar: invalid option -- 'J'", `assert!(st.success())` in `Env::archive`); tip passes |
| `tests/image_lichee_build.rs` | 9, 10 | `fc9d06d` | `c62a439` portable tar fixture; skip where the script needs GNU `cp --reflink` | `tar_fixture_builds_with_a_tar_that_rejects_compression_flags`, `reflink_probe_reports_unsupported_when_cp_rejects_it` | the tests appended to `c62a439^` do not compile (4 x E0425: `TGZ_FIXTURE`, `probe_with`, `have_gnu_cp_with`); tip 19 passed |
| `tests/pi_update_via_bridge.rs` | 11 | `41bfa94` | `14ec3b5` umount stub clears the mount with POSIX `rm`; tests honour the caller's PATH | `flow_succeeds_with_a_find_that_rejects_delete` | `14ec3b5^` + test: FAILED, "find: unrecognized: -delete"; tip 15 passed |

### 12.2 Method

- **Tip:** `0927833c17ad6df09bf7baa7e929c3e247b7df04` (tip of `main`).
  `run.sh` is unchanged, md5 `bdedf13ca0ed3a23b502b23209ffe723` on the host
  and on the board.
- **Host build:** `cargo build --release --bins --target riscv64gc-unknown-linux-musl`
  (3m50s) and `cargo test --no-run --release --target riscv64gc-unknown-linux-musl --message-format json`
  (10m46s) found 98 test executables; the eight of the table were copied.
  `sh tools/native-test-run/pack.sh riscv64gc-unknown-linux-musl` printed
  `176 files, 28312506 bytes` (gzip md5 `ca1b6267eb44eb45407a7eebd4b6b0bf`).
- **Board session** (tailvision-01 exclusive lease, nothing installed): the
  eight executables, `run.sh` and the pack went into the scratch dir
  `/root/ntr-fixes`. `run.sh` takes no executable list, so the executable
  directory held only these eight. As in section 2, the pack was unpacked on
  the board with `gzip -dc` to `pack.tar` (BusyBox `tar` has no `-z`), then:
  `start-stop-daemon -S -b -m -p $S/go.pid -x /bin/sh -- $S/go.sh`, where
  `go.sh` writes 1000 to `/proc/self/oom_score_adj` and runs
  `sh $S/run.sh -r $S/pack.tar -w $S/scratch $S/exes $S/out`. No `&`, no
  `nohup`. One `run.sh` run covers both thread modes (threads=1, then
  default). 09:26:08 to 09:29:00 UTC, 2m52s.
- **Skip evidence:** `run.sh` captures test output, so the skip lines do not
  show in its logs. After the run, the three files that skip were started
  directly with `--test-threads=1 --nocapture` and the same four
  `TAILVISION_*` variables, `TMPDIR` in the scratch dir. This was a second
  execution of those three, only to count the skip lines.

### 12.3 Result on tailvision-01

```
VERDICT threads=1 passed=134 failed=0 ignored=1 leaks=0
VERDICT threads=default passed=134 failed=0 ignored=1 leaks=0
```

| executable | passed (both modes) | failed | ignored | peak RSS t1/def (kB) | wall t1/def (s) | TMPDIR leaks | AFTER (section 4.1) failed t1/def |
|---|---:|---:|---:|---|---|---:|---|
| `http_surface` | 18 | 0 | 0 | 18528 / 18876 | 11.11 / 13.01 | 0 | 1 / 1 |
| `image_lichee_build` | 17 | 0 | 0 | 1752 / 1752 | 2.97 / 2.19 | 0 | 9 / 9 |
| `image_lichee_fetch` | 8 | 0 | 1 | 1168 / 1168 | 0.44 / 0.23 | 0 | 3 / 3 |
| `lichee_init` | 20 | 0 | 0 | 1168 / 1192 | 31.97 / 31.79 | 0 | 6 / 5 |
| `lichee_s95` | 17 | 0 | 0 | 1200 / 1184 | 27.99 / 27.40 | 0 | 2 / 2 |
| `pi_build_image` | 29 | 0 | 0 | 1208 / 1216 | 0.18 / 0.06 | 0 | 22 / 22 |
| `pi_update_via_bridge` | 14 | 0 | 0 | 1724 / 1716 | 4.41 / 2.94 | 0 | 6 / 6 |
| `record_wire_cases` | 11 | 0 | 0 | 9104 / 9288 | 3.22 / 2.26 | 0 | 1 / 1 |
| **total** | 134 | 0 | 1 | 18528 / 18876 (max) | 82.29 / 79.88 | 0 | 50 / 49 |

Against the AFTER numbers of section 3 (94 failures at threads=1, 93 at
default): these eight files held 50 (threads=1) and 49 (default) of them, now
0. The other 44 failures of the full run are in files not touched here and were
not re-run. The full suite would be 44 failed per mode if nothing else changed;
this was not measured.

**No failure remains in these eight files, so there is nothing to hand to
#472, #597, #567 or #601 from this re-run.** The `run.sh` tar-z fallback gap
(section 10(c)1) is unchanged and was worked around the same way.

### 12.4 What the passes mean (not all are real runs)

Counted with `--nocapture` on the board:

- `pi_build_image`: 29 passed, of which **23 print `tar -z missing: skipped
  (deploy/build-image.sh runs tar xzf)`** and 6 really ran. The script itself
  cannot run on BusyBox `tar`; making the 23 run on the board needs a change
  in `deploy/build-image.sh` (e.g. `gzip -dc | tar x`), which is read-only
  here. Planner decision.
- `image_lichee_fetch`: 8 passed and 1 ignored (as before). **3 print `xz or
  tar -J missing: skipped`**: `archive_without_an_img_fails`,
  `empty_cache_fetches_everything_then_second_run_is_a_no_op`,
  `release_and_image_overrides_change_url_and_file`. The fix would be in
  `lichee/fetch-sdk.sh` (`tar xJf`), also read-only.
- `image_lichee_build`: 17 passed, of which **8 print `cp --reflink=auto
  unsupported: skipped`** and **1 prints `tar xzf unsupported: skipped`**
  (`tailscale_is_downloaded_when_missing`); 8 really ran.
  `deploy/build-image-lichee.sh:226` needs GNU `cp`.
- `lichee_init` (20), `lichee_s95` (17, including the two new BusyBox
  variants `start_twice_runs_one_daemon_and_one_key_loop_under_busybox` and
  `twenty_restarts_leave_one_daemon_and_one_loop_under_busybox`),
  `pi_update_via_bridge` (14), `record_wire_cases` (11) and `http_surface`
  (18) ran their real tests with no skip.
- `http_surface` and `record_wire_cases` no longer reach the real board
  model or `cvi-still` (no failure, so the pins hold on the board). Whether
  the camera was still opened was not checked in this session, only the test
  results.

So of 134 passes per mode, 23 + 3 + 9 = **35** are skips that count as
passes, and 99 really ran.

### 12.5 Board state, OOM, leaks, cleanup

| check | before | after |
|---|---|---|
| `pidof tailvision` | 4026 | 4026 |
| `md5sum /etc/init.d/S96tailvision` | `f00207a384eaa4beb546dae5aa1be55d` | `f00207a384eaa4beb546dae5aa1be55d` |
| `dmesg` matches for `out of memory`, `oom`, `killed process` | 0 | 0 |
| entries in `/tmp` | 6 | 6 |
| `free -m` | 128 total, 66 used, 52 available | 128 total, 69 used, 50 available |
| `/home/orion` | absent | absent |

- Highest peak RSS: `http_surface`, 18.9 MB, far below 128 MB. No OOM kill.
- TMPDIR leaks: 0 in every executable and mode; the direct `--nocapture`
  runs left `$S/tmpx` empty.
- The scratch dir `/root/ntr-fixes` was removed with `rm -rf` and `ls`
  afterwards says `No such file or directory`. Nothing was written outside it
  (the other files in `/root` are older and were not touched).
- The service was not restarted, nothing was installed, and no other device
  was used. The camera, Wi-Fi, USB gadget, touch and LED behaviour are not
  claimed.

### 12.6 Not run

- The other 90 of the 98 built test executables were not run; section 3
  stays the record for them.
- No BusyBox-free GNU reference run of these eight on the board exists (the
  board has no GNU userland), so the skips in 12.4 are the board's actual
  coverage for those three files.

### 12.7 Re-run of the regression tests on tailvision-01

Run after the regression tests merged. Tip `e309b2d` (`git log -1`), host
build as in 12.2 (`cargo build --release --bins` 13m, `cargo test --no-run
--release` 13m14s, `pack.sh`: `176 files, 28312746 bytes`). Only the eight
executables and the unpacked pack went into `/root/ntr-regtests` on the board
(exclusive lease, nothing installed). `run.sh` was not used: each executable
was started with `--nocapture` (default threads, then `RUST_TEST_THREADS=1`)
by a `go.sh` launched with `start-stop-daemon -S -b -m -p`, with
`TAILVISION_BIN`, `TAILVISION_FAKE_CVI_STILL`, `TAILVISION_TEST_ROOT` (the
unpacked pack) and `TMPDIR` set inside the scratch dir.

Per-executable result lines (identical counts in both thread modes; times are
default / threads=1):

```
http_surface          test result: ok. 18 passed; 0 failed; 0 ignored   (8.95s / 8.38s)
image_lichee_build    test result: ok. 19 passed; 0 failed; 0 ignored (2.38s / 2.62s; re-run 12.8, was FAILED 18/1)
image_lichee_fetch    test result: ok. 10 passed; 0 failed; 1 ignored   (0.39s / 0.30s)
lichee_init           test result: ok. 24 passed; 0 failed; 0 ignored   (43.04s / 42.77s)
lichee_s95            test result: ok. 18 passed; 0 failed; 0 ignored   (27.80s / 28.39s)
pi_build_image        test result: ok. 31 passed; 0 failed; 0 ignored   (0.35s / 0.32s)
pi_update_via_bridge  test result: ok. 15 passed; 0 failed; 0 ignored   (3.57s / 3.60s)
record_wire_cases     test result: ok. 16 passed; 0 failed; 0 ignored (2.50s / 2.25s; re-run 12.8, was FAILED 11/1)
```

| fix (test commit / fix commit) | regression test(s) on the board | default threads | threads=1 |
|---|---|---|---|
| record_wire_cases (`3a56fc2` / `99cdb0d`) | `no_known_board_step_does_not_depend_on_the_host_device_tree` | passed after `fb4c76d`, only when `tests/record_wire_cases.rs` is in the pack (12.8; the pack lacks it) | same |
| http_surface (`6935dac` / `0927833`) | 18 tests | passed (18) | passed (18) |
| lichee_init (`730a675` / `5ee3b0d`) | 4 `busybox_*` tests | passed (24 in file) | passed (24) |
| lichee_s95 (`cc52817` / `a395f9b`) | `key_loop_retries_at_stub_speed_under_busybox_ash` | passed (18) | passed (18) |
| pi_build_image (`e309b2d` / `d93601a`) | `fixture_builds_without_gnu_tar_z` / `tar_no_z_child` | passed (31), with 23 skips | passed (31), 23 skips |
| image_lichee_fetch (`9b2e5fc` / `ef6c1d1`) | `fixture_builds_and_reads_back`, `fixture_builds_when_tar_rejects_j` | passed (10 + 1 ignored), 3 skips | same |
| image_lichee_build (`fc9d06d` / `c62a439`) | `tar_fixture_builds_with_a_tar_that_rejects_compression_flags`: passed; `reflink_probe_reports_unsupported_when_cp_rejects_it`: passed (skip line) after `f6d59a9` (12.8) | 19 passed, 0 failed; 10 skip lines (12.8) | same |
| pi_update_via_bridge (`41bfa94` / `14ec3b5`) | `flow_succeeds_with_a_find_that_rejects_delete` | passed (15) | passed (15) |

Skip messages (identical in both modes; they count as skips, not passes):

- `pi_build_image`: 23 x `tar -z missing: skipped (deploy/build-image.sh runs tar xzf)`.
- `image_lichee_fetch`: 3 x `xz or tar -J missing: skipped`
  (`archive_without_an_img_fails`,
  `empty_cache_fetches_everything_then_second_run_is_a_no_op`,
  `release_and_image_overrides_change_url_and_file`).
- `image_lichee_build`: 8 x `cp --reflink=auto unsupported: skipped` and 1 x
  `tar xzf unsupported: skipped` (`tailscale_is_downloaded_when_missing`).
- No `busybox missing: skipped` line in any file; `/usr/bin/busybox` exists.

The remaining skips come from `deploy/build-image.sh` (`tar xzf`),
`deploy/build-image-lichee.sh:226` (`cp --reflink`) and `lichee/fetch-sdk.sh`
(`tar xJf`). Those files are read-only for this plan, so the skips are
handoffs, not real failures in unowned files, and they are not counted as
passes.

**Two regression tests failed on the board in this run** (test files not changed here; both fixed since, see 12.8, which supersedes the counts above for these two files):

1. `record_wire_cases::no_known_board_step_does_not_depend_on_the_host_device_tree`
   reads its own source through the compile-time `CARGO_MANIFEST_DIR`
   (`Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")...`), a host path
   that does not exist on the board. It should use `paths::repo("tests/record_wire_cases.rs")`
   (`TAILVISION_TEST_ROOT`; the pack already contains `tests/`).
   The fix `99cdb0d` itself is not shown to fail; the test is the problem.
2. `image_lichee_build::reflink_probe_reports_unsupported_when_cp_rejects_it`
   passes its "rejects" half, then fails its "accepts" half: the wrapper that
   is meant to accept `--reflink` falls through to `/usr/bin/busybox cp`,
   which rejects `--reflink` on this board, so the probe correctly reports
   unsupported. The test assumes a cp that takes `--reflink=auto`, which this
   board does not have. The assertion should be skipped when the underlying
   cp has no `--reflink`.

Both are defects of tests in files outside the read-only list; they were not
fixed in this item (contract: no test or source changes).

Board state: `pidof tailvision` 2730 before and after;
`md5sum /etc/init.d/S96tailvision` `f00207a384eaa4beb546dae5aa1be55d` before
and after (the script has no `status` action: it prints its usage); `/tmp`
6 entries before and after; `dmesg` OOM / killed-process matches 0; scratch
TMPDIR empty after the run; `/root/ntr-regtests` removed (`ls`: No such file
or directory). Service not restarted.

### 12.8 Re-run of `record_wire_cases` and `image_lichee_build` after their fixes

Tip `c27c76c`, which contains both fixes: `fb4c76d` ("record_wire_cases:
regression test for 99cdb0d reads its file via paths::repo") and `f6d59a9`
("image_lichee_build: skip the cp acceptance assertion where BusyBox cp lacks
--reflink"). Host: `cargo build --release --bins` and `cargo test --no-run
--release --message-format json` for `riscv64gc-unknown-linux-musl` (98
executables), `pack.sh`: `176 files, 28320825 bytes`. On tailvision-01
(exclusive lease, nothing installed) only the two executables and the pack
went into `/root/ntr-final`. `run.sh` was not used (it has no `--nocapture`):
a `go.sh` started with `start-stop-daemon -S -b -m -p` ran each executable
with `--nocapture`, default threads and then `--test-threads=1`, with
`TAILVISION_TEST_ROOT`, `TAILVISION_BIN`, `TAILVISION_FAKE_CVI_STILL`
(unpacked pack) and `TMPDIR` inside the scratch dir, as `run.sh -r` sets them.
The BusyBox `tar` has no `-z`, so the pack was unpacked with `gunzip -c | tar x`.

| executable | fix | default threads | `--test-threads=1` |
|---|---|---|---|
| `image_lichee_build` | `f6d59a9` | `test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.38s` | `test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.62s` |
| `record_wire_cases`, pack as built | `fb4c76d` | `test result: FAILED. 15 passed; 1 failed; ... finished in 2.63s` | `test result: FAILED. 15 passed; 1 failed; ... finished in 2.78s` |
| `record_wire_cases`, pack + `tests/record_wire_cases.rs` | `fb4c76d` | `test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.50s` | `test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.25s` |

`image_lichee_build`: the 19 passes include 10 tests that printed a skip line
and ran nothing of the script: 9 x `cp --reflink=auto unsupported: skipped`
(`a_debugfs_error_message_fails_the_build_too`,
`a_second_run_succeeds_and_replaces_the_image`, `boot_remove_follows_the_switches`,
`installs_files_with_modes`, `no_password_locks_root_and_empty_settings_write_nothing`,
`open_network_and_special_ssid`, `reflink_probe_reports_unsupported_when_cp_rejects_it`,
`ssh_key_decides_sshd_and_authorized_keys`, `values_from_image_env_reach_the_staged_files`)
and 1 x `tar xzf unsupported: skipped` (`tailscale_is_downloaded_when_missing`).
So 9 tests really passed; the reflink probe test now skips instead of failing,
and `deploy/build-image-lichee.sh:226` still needs GNU cp (read-only here).
Identical in both modes.

`record_wire_cases`: `no_known_board_step_does_not_depend_on_the_host_device_tree`
reads `tests/record_wire_cases.rs` through `paths::repo`, and **`pack.sh` does
not pack that file** (`PACK_PATHS` has `tests/fixtures` but no `tests/*.rs`;
the unpacked checkout has an empty `tests/` apart from `fixtures`). With the
pack as built, the test fails in both modes: `thread
'no_known_board_step_does_not_depend_on_the_host_device_tree' panicked at
tests/record_wire_cases.rs:611:10: read this test file: Os { code: 2, kind:
NotFound, message: "No such file or directory" }`, 15 passed, 1 failed. This
is a pack gap, not a defect of the test or of `99cdb0d`. Copying the one file
into `checkout/tests/` on the board gives 16 passed, 0 failed in both modes. No
skip line in `record_wire_cases`. Handoff to #601: add
`tests/record_wire_cases.rs` to `PACK_PATHS` in `tools/native-test-run/pack.sh`
(not changed here; that directory is held by #567/#601). Until then `run.sh -r`
reports this test as failed.

Board state: `pidof tailvision` 408 before and after;
`md5sum /etc/init.d/S96tailvision` `f00207a384eaa4beb546dae5aa1be55d` before and
after (`S96tailvision status` prints its usage: the script has only
start|stop|restart, so it was not restarted); scratch `TMPDIR` empty after the
runs; `/tmp` 3 entries; `dmesg` OOM / killed-process matches 0;
`/root/ntr-final` removed (`ls`: No such file or directory). Nothing was
installed and no other device was used. (The tailvision PID differs from the
2730 in 12.7 because the board was restarted between the two sessions; it was
the same 408 throughout this one.)
