<!-- SPDX-License-Identifier: MIT -->
# Native test run 3

Plan: #601, Track B. Follows [native-test-run-2.md](native-test-run-2.md)
(plan #567).

## 1. Purpose

Section 6 of native-test-run-2 left one large open handoff. Most board
failures came from compile-time checkout paths and the server binary path
(`CARGO_MANIFEST_DIR`, `CARGO_BIN_EXE_*`), and `run.sh` did not set
`TAILVISION_SCREEN_TEST_DIR`. Plan #601 fixed this in two parts:

- The tests now honour `TAILVISION_TEST_ROOT`, `TAILVISION_BIN` and
  `TAILVISION_FAKE_CVI_STILL` (`tests/support/paths.rs`).
- `tools/native-test-run/pack.sh` ships a checkout subset and the release
  binaries, and `run.sh -r PACK` unpacks it in the scratch dir and exports
  the variables.

This file measures that change on a real CPU. It gives the failure counts
before and after, in both modes.

This is a **CPU/ABI result from rpi5 only**. It is not a tailvision board
result:

- No camera, Wi-Fi, gadget or LED hardware was exercised.
- No tailvision board behaviour is claimed.
- The C906 run (tailvision-01) is still to do, as is the pi4-elegance run
  (item harness-pi4, recorded separately).

## 2. Commits

| | Commit | What it is |
|---|---|---|
| BEFORE | `c9a48af2f691` | base of plan #601 ("docs/host-audit.md: scope ..."). `run.sh` from this commit, no pack. |
| AFTER | `1e721a4bdb3a` (tip of `main`) + the `pack.sh` path-list fix of this item | test-paths-bin, test-paths-deploy, test-paths-misc and harness-ship merged ("native-test-run: pack.sh ships a checkout subset ..."). `run.sh` and `pack.sh` from this tree. |

The fix adds three entries to `PACK_PATHS` in `tools/native-test-run/pack.sh`:
`lichee/cvi-still/imx708.regs`, `src/web.rs` and `src/netmgr.rs`. It was found
by the first AFTER run (AFTER-1, section 5) and checked by a second AFTER run
(AFTER-2). AFTER-2 is the result.

## 3. Board

- rpi5: Raspberry Pi 5 Model B Rev 1.1 (Cortex-A76, 4 cores, 8 GB).
- Kernel `Linux rpi5 6.18.50+rpt-rpi-2712 #1 SMP PREEMPT Debian
  1:6.18.50-1+rpt1 (2026-09-11) aarch64`, a 16 KiB-page aarch64 kernel. It
  runs the armv6 musl executables (`arm-unknown-linux-musleabihf`) in AArch32.
- Logged in as `signal-slot` (not root). Run on 2026-12-24 (UTC).
- Tools on the board: `python3`, `timeout` and GNU `env` exist. There is no
  `/usr/bin/time`, so peak RSS is polled (method line below).
- No `tailvision` unit exists on rpi5: `systemctl is-active tailvision` gave
  `inactive` before and after, and `list-unit-files` lists no tailvision unit.
  The runs touched no service.

## 4. Procedure

On the host (task machine, rustc/cargo 1.100.1):

1. BEFORE was built in a git worktree at `c9a48af` in `$TMPDIR` with its own
   target dir. It ran `cargo build --release --target arm-unknown-linux-musleabihf`
   and then `cargo test --no-run --release --target arm-unknown-linux-musleabihf --message-format json`
   (16m22s in total).
2. AFTER was built in the workspace at the tip. It ran
   `cargo build --release --bins --target arm-unknown-linux-musleabihf` and the
   same `cargo test --no-run ...` (15m28s). Then
   `sh tools/native-test-run/pack.sh arm-unknown-linux-musleabihf` produced the
   pack. With the fixed list it holds 176 files in 28 293 648 bytes; the
   unfixed list, used by AFTER-1, held 173 files in 28 251 818 bytes.
3. The executables were listed as in 3.0: every `compiler-artifact` with
   `profile.test` and an `executable` in the JSON. That is 94 for BEFORE and 95
   for AFTER. The new one is `glitch_real_fixture`.
4. The executables were copied with `tar ch`, through a staging dir of
   symlinks, to `/tmp/ntr3/{before,after}/exes/` on the board, together with
   that commit's `run.sh` and, for AFTER, `pack.tar.gz`.

On the board:

- `/tmp` on rpi5 is tmpfs, so the executables go there and are not written to
  the SD card. The card sits behind the OTA bridge and writes at about 0.4 MB/s.
- The scratch dir (`-w`) is on the SD card under the home directory, as in 3.0.
  It cannot be on tmpfs (see 5.1).
- Each run was started from a small python3 launcher that resets SIGINT to its
  default, forks, calls `setsid` and redirects stdio, as in 3.0. It runs:
  - BEFORE: `sh run.sh -t 900 -w /home/signal-slot/ntr3/before-scratch /tmp/ntr3/before/exes /tmp/ntr3/before/out > report.md`
  - AFTER-2: `sh run.sh -r /tmp/ntr3/after2/pack.tar.gz -t 900 -w /home/signal-slot/ntr3/after2-scratch /tmp/ntr3/after2/exes /tmp/ntr3/after2/out > report.md`
- Each executable runs with `--test-threads=1` and with default threads (4).
  Each run gets a fresh `TMPDIR` and working directory under the scratch dir.
- Nothing was skipped (`Skipped: none`), and no `-S` filter was used.
- The AFTER report header shows the environment that `run.sh -r` set:
  ```
  - Pack (-r): /tmp/ntr3/after2/pack.tar.gz
  - Test environment:TAILVISION_TEST_ROOT=/home/signal-slot/ntr3/after2-scratch/checkout TAILVISION_BIN=/home/signal-slot/ntr3/after2-scratch/checkout/bin/tailvision TAILVISION_FAKE_CVI_STILL=/home/signal-slot/ntr3/after2-scratch/checkout/bin/fake_cvi_still TAILVISION_SCREEN_TEST_DIR=/home/signal-slot/ntr3/after2-scratch/screen
  ```
- Peak RSS method, the same for both runs:
  `poll /proc/PID/status VmHWM (child launched with SIGINT reset via env)`,
  polled every 0.1 s. Very short runs under-report and show 0.0 MB.

## 5. Results

### 5.1 Verdict lines

BEFORE (`c9a48af`, no pack), 18:57:44 to 19:13:02 UTC:

```
VERDICT threads=1 passed=3070 failed=272 ignored=22 leaks=0
VERDICT threads=default passed=3070 failed=272 ignored=22 leaks=0
```

AFTER-2 (tip + pack fix, `-r pack.tar.gz`), 19:37:47 to 19:58:33 UTC. **This
is the result:**

```
VERDICT threads=1 passed=3467 failed=45 ignored=24 leaks=0
VERDICT threads=default passed=3467 failed=45 ignored=24 leaks=0
```

AFTER-1 (tip, unfixed `PACK_PATHS`), 19:15:59 to 19:36:47 UTC. It was replaced
by AFTER-2 and is kept for the record:

```
VERDICT threads=1 passed=3443 failed=69 ignored=24 leaks=0
VERDICT threads=default passed=3443 failed=69 ignored=24 leaks=0
```

AFTER-1 has 24 more failures per mode than AFTER-2. All 24 come from the three
paths the pack lacked:

| executable | failed | missing path |
|---|---|---|
| `image_lichee_build` | 14 | `lichee/cvi-still/imx708.regs` |
| `install_lichee_script` | 5 | `lichee/cvi-still/imx708.regs` (`cp: cannot stat .../checkout/lichee/cvi-still/imx708.regs`) |
| `lichee_install` | 3 | `lichee/cvi-still/imx708.regs` (`cp: cannot stat .../checkout/lichee/cvi-still/imx708.regs`) |
| `pi_build_image` | 2 | `src/web.rs` and `src/netmgr.rs` (`dnsmasq_hotspot_conf_matches_the_probe_list`, `dnsmasq_conf_agrees_with_the_hotspot_address_and_web_port`) |

Counts are identical in both modes for every executable, in all three runs.

| | BEFORE t1 | BEFORE def | AFTER-2 t1 | AFTER-2 def |
|---|---|---|---|---|
| executables | 94 | 94 | 95 | 95 |
| passed | 3070 | 3070 | 3467 | 3467 |
| failed | 272 | 272 | **45** | **45** |
| ignored | 22 | 22 | 24 | 24 |
| executables without a failure | 55 | 55 | 89 | 89 |
| executables with failures | 39 | 39 | 6 | 6 |
| summed wall time | 610 s | 306 s | 827 s | 417 s |
| highest peak RSS | 46.8 MB (`fuzz_regressions`) | 58.7 MB (`tailvision`) | 46.7 MB (`fuzz_regressions`) | 50.5 MB (`fuzz_regressions`) |
| TMPDIR leaks | 0 | 0 | 0 | 0 |

The pass counts rise partly from new tests:

- Every integration test that includes `tests/support/paths.rs` also runs that
  file's 3 unit tests. That is why rows such as `pi_touch_hid` go from 7 tests
  to 10.
- `glitch_real_fixture` is a new executable, and plan #601's Track A and
  plan #600 added tests.

The comparison is therefore failed counts, not passed counts.

**Discarded first BEFORE attempt (scratch on tmpfs).** The first BEFORE run
put its scratch dir under `/tmp/ntr3`, which is tmpfs on rpi5. It gave
`passed=1180 failed=225 ignored=12 leaks=2`. Both unit-test executables
(`tailvision` and `fuzz_regressions`) hit the 900 s `TIMEOUT` in both modes,
for two reasons:

- The recorder refuses a recordings dir in RAM:
  `recordings dir .../tv-rec-fake-...-term/recordings is in RAM (tmpfs); use a directory on the SD card`.
  This was reproduced alone on the board with
  `record::tests::record_hang_is_stopped_with_sigterm_and_keeps_the_video`.
- `record::tests::record_holds_the_camera_while_recording` then spins forever.
  It waits for a `pid` file that the fake recorder never writes once
  `record_with` has failed.

This is product behaviour working as designed, plus a test that cannot fail
fast. It is not a CPU result. That run was killed and repeated with the
scratch dir on the SD card. The figures above are from that second BEFORE run.
See handoff (d).

### 5.2 Per-executable table

`p/f/i` is passed/failed/ignored. The peak RSS and leak columns are AFTER-2,
written `t1/def`. A dash means the executable does not exist at that commit.

| executable | before t1 p/f/i | before def p/f/i | after t1 p/f/i | after def p/f/i | after peak MB t1/def | leaks after t1/def |
|---|---|---|---|---|---|---|
| am62p_flicker_sim | 38/0/0 | 38/0/0 | 38/0/0 | 38/0/0 | 9.2/16.5 | 0/0 |
| am62p_flicker_variants | 46/0/0 | 46/0/0 | 46/0/0 | 46/0/0 | 9.2/26.8 | 0/0 |
| banding_measure_vs_model | 16/0/0 | 16/0/0 | 16/0/0 | 16/0/0 | 1.1/1.7 | 0/0 |
| banding_vs_glitch | 38/0/0 | 38/0/0 | 38/0/0 | 38/0/0 | 6.5/10.5 | 0/0 |
| camera_lock_cases | 24/0/0 | 24/0/0 | 24/0/0 | 24/0/0 | 1.2/1.4 | 0/0 |
| contact_sheet_cases | 19/0/0 | 19/0/0 | 19/0/0 | 19/0/0 | 8.3/20.1 | 0/0 |
| debug_peak_alloc | 0/1/0 NORESULT | 0/1/0 NORESULT | 0/1/0 NORESULT | 0/1/0 NORESULT | 0.0/0.0 | 0/0 |
| encode_params_cases | 14/0/0 | 14/0/0 | 14/0/0 | 14/0/0 | 0.0/0.0 | 0/0 |
| event_area_cases | 14/0/0 | 14/0/0 | 14/0/0 | 14/0/0 | 0.0/0.0 | 0/0 |
| event_sheet_cases | 42/0/0 | 42/0/0 | 42/0/0 | 42/0/0 | 6.4/9.5 | 0/0 |
| exposure_plan_cases | 25/0/0 | 25/0/0 | 25/0/0 | 25/0/0 | 0.0/0.0 | 0/0 |
| exposure_plan_modes | 23/0/0 | 23/0/0 | 23/0/0 | 23/0/0 | 0.0/0.0 | 0/0 |
| fake_cvi_still | 17/0/0 | 17/0/0 | 17/0/0 | 17/0/0 | 4.5/4.5 | 0/0 |
| fetch_recording_script | 1/5/0 | 1/5/0 | 9/0/0 | 9/0/0 | 0.0/0.0 | 0/0 |
| file_serve_range | 16/0/0 | 16/0/0 | 16/0/0 | 16/0/0 | 0.0/0.0 | 0/0 |
| frame_timing_cases | 28/0/0 | 28/0/0 | 28/0/0 | 28/0/0 | 0.0/0.0 | 0/0 |
| fuzz_regressions | 951/29/6 | 951/29/6 | 974/20/7 | 974/20/7 | 46.7/50.5 | 0/0 |
| glitch_c5_matrix | 32/0/0 | 32/0/0 | 32/0/0 | 32/0/0 | 10.9/23.0 | 0/0 |
| glitch_clip_fixture | 2/0/0 | 2/0/0 | 5/0/0 | 5/0/0 | 0.0/0.0 | 0/0 |
| glitch_dark_scene | 29/0/1 | 29/0/1 | 29/0/1 | 29/0/1 | 26.8/30.8 | 0/0 |
| glitch_period_robust | 22/0/0 | 22/0/0 | 22/0/0 | 22/0/0 | 1.1/1.5 | 0/0 |
| glitch_period_short | 12/0/0 | 12/0/0 | 12/0/0 | 12/0/0 | 0.0/0.0 | 0/0 |
| glitch_phase_frames | 31/0/0 | 31/0/0 | 31/0/0 | 31/0/0 | 6.5/10.4 | 0/0 |
| glitch_real_fixture | - | - | 27/1/0 | 27/1/0 | 6.5/10.5 | 0/0 |
| glitch_scan | 29/0/0 | 29/0/0 | 29/0/0 | 29/0/0 | 6.9/10.4 | 0/0 |
| glitch_scenarios | 33/0/0 | 33/0/0 | 33/0/0 | 33/0/0 | 11.7/25.4 | 0/0 |
| glitch_stills_crop | 19/0/0 | 19/0/0 | 19/0/0 | 19/0/0 | 17.6/44.4 | 0/0 |
| h264_sps_cases | 36/0/0 | 36/0/0 | 36/0/0 | 36/0/0 | 0.0/0.0 | 0/0 |
| http_surface | 0/9/0 | 0/9/0 | 12/0/0 | 12/0/0 | 1.1/1.2 | 0/0 |
| image_lichee_build | 0/14/0 | 0/14/0 | 17/0/0 | 17/0/0 | 1.0/1.1 | 0/0 |
| image_lichee_console | 0/1/1 | 0/1/1 | 4/0/1 | 4/0/1 | 0.0/0.0 | 0/0 |
| image_lichee_fetch | 1/4/1 | 1/4/1 | 8/0/1 | 8/0/1 | 0.0/0.0 | 0/0 |
| image_lichee_ttygs0 | 0/3/0 | 0/3/0 | 6/0/0 | 6/0/0 | 0.0/0.0 | 0/0 |
| install_lichee_script | 1/5/0 | 1/5/0 | 9/0/0 | 9/0/0 | 0.9/1.0 | 0/0 |
| licences | 11/0/0 | 11/0/0 | 14/0/0 | 14/0/0 | 0.0/0.0 | 0/0 |
| lichee_boot | 1/6/0 | 1/6/0 | 10/0/0 | 10/0/0 | 0.9/0.9 | 0/0 |
| lichee_init | 0/17/0 | 0/17/0 | 20/0/0 | 20/0/0 | 1.0/1.0 | 0/0 |
| lichee_install | 0/3/0 | 0/3/0 | 6/0/0 | 6/0/0 | 0.9/1.0 | 0/0 |
| lichee_s25_patch | 0/10/0 | 0/10/0 | 13/0/0 | 13/0/0 | 0.9/1.1 | 0/0 |
| lichee_s95 | 0/12/0 | 0/12/0 | 15/0/0 | 15/0/0 | 0.9/1.0 | 0/0 |
| lichee_wifi_log | 0/11/0 | 0/11/0 | 14/0/0 | 14/0/0 | 1.0/1.0 | 0/0 |
| luma_region_cases | 27/0/0 | 27/0/0 | 27/0/0 | 27/0/0 | 4.0/0.0 | 0/0 |
| mcp_content_cases | 21/0/0 | 21/0/0 | 21/0/0 | 21/0/0 | 0.0/0.0 | 0/0 |
| mp4_ffprobe | 9/0/0 | 9/0/0 | 9/0/0 | 9/0/0 | 1.1/1.1 | 0/0 |
| mp4_memory | 8/0/0 | 8/0/0 | 8/0/0 | 8/0/0 | 1.2/1.4 | 0/0 |
| mp4_probe_cases | 29/0/0 | 29/0/0 | 29/0/0 | 29/0/0 | 1.0/1.0 | 0/0 |
| mp4_probe_edge | 20/0/0 | 20/0/0 | 20/0/0 | 20/0/0 | 1.0/1.0 | 0/0 |
| mp4_roundtrip | 20/0/0 | 20/0/0 | 20/0/0 | 20/0/0 | 1.2/1.2 | 0/0 |
| mp4_stream_cases | 8/0/0 | 8/0/0 | 8/0/0 | 8/0/0 | 1.3/1.4 | 0/0 |
| occlusion_cases | 11/0/0 | 11/0/0 | 11/0/0 | 11/0/0 | 0.0/0.0 | 0/0 |
| pi_build_image | 1/25/0 | 1/25/0 | 29/0/0 | 29/0/0 | 1.1/1.3 | 0/0 |
| pi_cli | 0/5/0 | 0/5/0 | 8/0/0 | 8/0/0 | 0.0/0.0 | 0/0 |
| pi_firstboot_unit | 0/3/0 | 0/3/0 | 6/0/0 | 6/0/0 | 0.0/0.0 | 0/0 |
| pi_image_env | 1/2/0 | 1/2/0 | 6/0/0 | 6/0/0 | 0.0/0.0 | 0/0 |
| pi_install | 2/9/0 | 2/9/0 | 14/0/0 | 14/0/0 | 1.0/1.0 | 0/0 |
| pi_install_script | 0/3/0 | 0/3/0 | 6/0/0 | 6/0/0 | 0.9/0.9 | 0/0 |
| pi_record_contract | 12/0/0 | 12/0/0 | 15/0/0 | 15/0/0 | 1.1/1.2 | 0/0 |
| pi_record_modes | 0/4/0 | 0/4/0 | 7/0/0 | 7/0/0 | 1.0/1.1 | 0/0 |
| pi_service_unit | 0/3/0 | 0/3/0 | 6/0/0 | 6/0/0 | 0.0/0.0 | 0/0 |
| pi_touch_hid | 0/7/0 | 0/7/0 | 10/0/0 | 10/0/0 | 0.0/0.0 | 0/0 |
| pi_update_via_bridge | 0/11/0 | 0/11/0 | 14/0/0 | 14/0/0 | 0.9/1.0 | 0/0 |
| readme_record_parity | 0/13/1 | 0/13/1 | 16/0/1 | 16/0/1 | 0.0/0.0 | 0/0 |
| record_backend_parity | 9/2/0 | 9/2/0 | 13/0/0 | 13/0/0 | 1.1/1.1 | 0/0 |
| record_caps_messages | 30/0/0 | 30/0/0 | 30/0/0 | 30/0/0 | 0.0/0.0 | 0/0 |
| record_check_script | 3/3/0 | 3/3/0 | 9/0/0 | 9/0/0 | 0.9/1.0 | 0/0 |
| record_cleanup_cases | 17/0/0 | 17/0/0 | 18/0/0 | 18/0/0 | 1.0/1.0 | 0/0 |
| record_fake_e2e | 8/1/0 | 8/1/0 | 12/0/0 | 12/0/0 | 1.1/1.1 | 0/0 |
| record_headers_cases | 10/0/0 | 10/0/0 | 10/0/0 | 10/0/0 | 0.0/0.0 | 0/0 |
| record_headers_fps | 0/2/0 | 0/2/0 | 5/0/0 | 5/0/0 | 1.0/1.0 | 0/0 |
| record_meta_cases | 19/0/0 | 19/0/0 | 19/0/0 | 19/0/0 | 9.0/9.0 | 0/0 |
| record_params_cases | 20/0/0 | 20/0/0 | 20/0/0 | 20/0/0 | 0.0/0.0 | 0/0 |
| record_preflight_cases | 10/5/0 | 10/5/0 | 18/0/0 | 18/0/0 | 0.0/0.0 | 0/0 |
| record_progress_cases | 14/0/0 | 14/0/0 | 14/0/0 | 14/0/0 | 1.1/1.3 | 0/0 |
| record_query_cases | 21/0/3 | 21/0/3 | 24/0/3 | 24/0/3 | 0.0/0.0 | 0/0 |
| record_queue_stress | 12/0/0 | 12/0/0 | 12/0/0 | 12/0/0 | 1.0/1.2 | 0/0 |
| record_report_am62p | 8/0/1 | 8/0/1 | 8/0/1 | 8/0/1 | 0.0/0.0 | 0/0 |
| record_report_noise | 10/0/0 | 10/0/0 | 10/0/0 | 10/0/0 | 0.0/0.0 | 0/0 |
| record_report_size | 9/0/0 | 9/0/0 | 9/0/0 | 9/0/0 | 0.0/0.0 | 0/0 |
| record_report_wire | 0/3/0 | 0/3/0 | 6/0/0 | 6/0/0 | 1.4/1.3 | 0/0 |
| record_soak_script | 0/5/0 | 0/5/0 | 8/0/0 | 8/0/0 | 0.9/1.0 | 0/0 |
| record_tool_schema | 0/5/0 | 0/5/0 | 8/0/0 | 8/0/0 | 1.0/1.1 | 0/0 |
| record_unsupported_replies | 34/0/2 | 34/0/2 | 34/0/2 | 34/0/2 | 0.0/0.0 | 0/0 |
| record_until_event_script | 1/4/0 | 1/4/0 | 8/0/0 | 8/0/0 | 1.1/1.1 | 0/0 |
| record_wire_cases | 5/3/0 | 5/3/0 | 10/1/0 | 10/1/0 | 1.2/1.4 | 0/0 |
| recordings_retention | 25/0/0 | 25/0/0 | 25/0/0 | 25/0/0 | 1.1/1.2 | 0/0 |
| refresh_measure_cases | 21/0/0 | 21/0/0 | 21/0/0 | 21/0/0 | 7.5/25.5 | 0/0 |
| scene_motion_cases | 16/0/0 | 16/0/0 | 16/0/0 | 16/0/0 | 1.0/1.0 | 0/0 |
| score_csv_cases | 15/0/2 | 15/0/2 | 15/0/2 | 15/0/2 | 3.0/4.0 | 0/0 |
| score_plot_cases | 13/0/0 | 13/0/0 | 13/0/0 | 13/0/0 | 0.0/0.0 | 0/0 |
| sensor_modes_cases | 19/0/0 | 19/0/0 | 19/0/0 | 19/0/0 | 0.0/0.0 | 0/0 |
| setup_page | 8/0/0 | 8/0/0 | 8/0/0 | 8/0/0 | 0.0/0.0 | 0/0 |
| still_while_record | 0/2/0 | 0/2/0 | 5/0/0 | 5/0/0 | 1.1/1.1 | 0/0 |
| tailvision | 939/20/4 | 939/20/4 | 950/20/5 | 950/20/5 | 46.2/47.7 | 0/0 |
| tv02_fixture_limits | 0/2/0 | 0/2/0 | 0/2/0 | 0/2/0 | 0.0/0.0 | 0/0 |
| tvr1_robustness | 34/0/0 | 34/0/0 | 34/0/0 | 34/0/0 | 10.0/10.8 | 0/0 |

## 6. Remaining failures by class (AFTER-2, 45 per mode)

The same 45 fail in both modes.

| class | per mode | tests | cause |
|---|---|---|---|
| A. `src/screen*` fixture paths (expected, #472) | 40 | 20 in `tailvision` and the same 20 in `fuzz_regressions` (list below) | They read `tests/fixtures` through `env!("CARGO_MANIFEST_DIR")` (`src/screen.rs:1948`, `:2101`, `:2148`, `:2154`; `src/screen/rig_tests.rs:50`; `src/screen/plausibility.rs:358`), so they get `NotFound` on the board although the pack ships `tests/fixtures`. |
| B. compile-time fixture path in `tests/tv02_fixture_limits.rs` (#472) | 2 | `rig_json_lists_the_frames_with_both_panels`, `tv02_jpegs_are_real_jpegs_within_size_limits` | `cannot read /home/orion/connected-work/task/tests/fixtures/tv02_rig.json` (and `.../tests/fixtures`). |
| C. compile-time fixture path in #597's files | 2 | `debug_peak_alloc` (NORESULT: a panic at `tests/debug_peak_alloc.rs:414`, `fixture()` uses `CARGO_MANIFEST_DIR`, before libtest prints a result), `glitch_real_fixture::rt1170_quiet_has_no_glitch` | `fixture missing: /home/orion/connected-work/task/tests/fixtures/glitch-real/rt1170/quiet.mp4`. The file is in the pack, but the test reads its compile-time `FIXTURE_DIR`. |
| D. environment: rpi5 is a real Raspberry Pi | 1 | `record_wire_cases::caps_refusals_are_plain_in_the_tool_reply_and_the_http_error` | Explained after this table. |
| E. missing pack path | **0** | - | The 24 per mode in AFTER-1 were fixed by the `PACK_PATHS` change (5.1). |
| F. BusyBox `argv[0]` | 0 | - | Not BusyBox (Raspberry Pi OS). `record_cleanup_cases` 18/0/0. |
| real failures | **0** | - | No wrong value, crash or timeout from the code under test. |

Class D, `caps_refusals_are_plain_in_the_tool_reply_and_the_http_error`:

- The "host that is no known board" leg of the test (`tests/record_wire_cases.rs:564`)
  starts the server with `model: None`. It also removes `TAILVISION_DT_MODEL`
  from the environment.
- `board::current()` therefore reads the real `/proc/device-tree/model`. On
  rpi5 that is a Raspberry Pi.
- The reply is the Pi's "no hardware H.264 encoder here" message instead of
  "could not tell which board it is running on" (assertion at line 572).
- Any Raspberry Pi board will fail this leg. It passes on a non-Pi host.

Class A, the 20 `src/screen*` tests (in both unit-test executables):
`screen::low_peak_tests::in_place_flips_match_the_copying_ones`,
`screen::low_peak_tests::row_resize_matches_the_image_crate`,
`screen::multi::candidates::tests::candidates_cost_little_next_to_detect_all`,
`screen::multi::candidates::tests::candidates_hold_both_tv02_panels`,
`screen::plausibility::tests::plausibility_scene_screens_pass`,
`screen::plausibility::tests::plausibility_tv02_false_outlines_fail`,
`screen::plausibility::tests::plausibility_tv02_m5stack_face_fails`,
`screen::plausibility::tests::plausibility_tv02_truth_panels_pass`,
`screen::rectify_orientation_tests::the_scene_fixture_matches_too`,
`screen::rig_tests::tv02_corners_within_2px`,
`screen::rig_tests::tv02_finds_exactly_the_two_panels`,
`screen::rig_tests::tv02_matching_helpers`,
`screen::rig_tests::tv02_region_corners_within_2px`,
`screen::rig_tests::tv02_region_tight_box_within_2px`,
`screen::rig_tests::tv02_truth_parses_and_is_sane`,
`screen::tests::decode_jpeg_matches_the_copying_conversion`,
`screen::tests::detects_the_lcd_in_the_fixture_photos`,
`screen::tests::finds_every_screen_in_a_lit_cluttered_frame`,
`screen::tests::finds_every_screen_in_a_wide_frame`,
`screen::tests::finds_the_screen_in_a_rough_region`.
They are the same 20 in BEFORE.

**BEFORE's 272 per mode, by class:** all of them are environment failures, and
none is real.

- 40 are class A, 2 are class B, 1 is class C (`debug_peak_alloc`; `glitch_real_fixture`
  did not exist yet) and 1 is class D.
- The other 228 are compile-time checkout and binary paths. The panic
  messages in the BEFORE `threads=1` logs are listed below. These counts cover
  all failed tests, classes A to D included, so they do not add up to 228:
  - 116 `NotFound` unwraps
  - 24 `spawn tailvision: NotFound`
  - 4 `run tailvision` and 4 `tailvision binary ... not found`
  - 12 + 6 + 3 + 2 `sh: 0: cannot open <host>/deploy/...`
  - 7 `read src/gadget.rs`
  - 6 `read unit`
  - 5 `record_preflight_cases` `cannot check <host manifest dir>`
  - 2 `PermissionDenied`
  - the 9 `fuzz_regressions` `reg_*` seed and `spawn` tests (`seeds_pass` × 7,
    `reg_http_api::malformed_host_gets_421_not_403`,
    `reg_http_api::forged_headers_do_not_open_the_gate`)
  - assertion failures that follow a script that could not be opened
- All 228 pass in AFTER-2. That includes
  `reg_http_api::malformed_host_gets_421_not_403`, which now reaches its
  assertion and passes on a board for the first time.

**Peak memory:**

- BEFORE's 58.7 MB peak (`tailvision`, default threads) and AFTER-2's 50.5 MB
  peak (`fuzz_regressions`, default threads) are well inside the 8 GB.
- On rpi5 a process sees about 7.7 GB available, so this says nothing about
  128 MB boards.

**Writes outside the scratch dir:** none seen.

- `/home/orion` does not exist on rpi5 before or after, and no run created it.
- In BEFORE, `run.sh` did not set `TAILVISION_SCREEN_TEST_DIR`. The screen
  tests could not create `<host manifest>/target/screen-tests` as a non-root
  user and skipped their PNGs.
- In AFTER-2 the PNGs went to `after2-scratch/screen/`: 5 entries,
  `region-crop.png`, `synthetic-dark-ui`, `synthetic-keystone`,
  `synthetic-light-desk` and `wide-lens`, 3.9 MB.
- `after2-scratch/checkout/` was the unpacked pack (33 MB).
- `before-scratch/` was empty at the end.

## 7. Cleanup evidence

Before the runs (2026-12-24):

```
$ ls -A ~
.bash_logout  .bashrc  .cache  .profile  .ssh  .sudo_as_admin_successful
$ ls -ld /tmp/ntr* ~/ntr*
ls: cannot access '/tmp/ntr*': No such file or directory
ls: cannot access '/home/signal-slot/ntr*': No such file or directory
$ systemctl is-active tailvision
inactive
```

After the runs, before removal, the board held two trees:

- `/tmp/ntr3`, 277 MB: `before/`, `after/`, `after2/` and `launch.py`.
- `~/ntr3`, 73 MB: `before-scratch/`, `after-scratch/` and `after2-scratch/`.

No process of the runs was left. The reports and logs were copied back with
`tar` over ssh. Then:

```
$ rm -rf /tmp/ntr3 /home/signal-slot/ntr3
$ ls -ld /tmp/ntr3 /home/signal-slot/ntr3
ls: cannot access '/tmp/ntr3': No such file or directory
ls: cannot access '/home/signal-slot/ntr3': No such file or directory
$ ls -A /home/signal-slot
.bash_logout  .bashrc  .cache  .profile  .ssh  .sudo_as_admin_successful
$ systemctl is-active tailvision
inactive
```

- Nothing was installed, nothing was written under `/usr` or `/etc`, and `sudo`
  was not used.
- `/tmp` still holds only the systemd and X11 entries it had before. A
  `systemd-private-...-polkit.service-*` dir appeared, which belongs to the
  system's polkit and not to the run.

## 8. Handoffs

(a) **To plan #472 (`src/screen*`, `tests/tv02_*`):**

- The 20 `src/screen*` tests in class A still read `tests/fixtures` through
  `env!("CARGO_MANIFEST_DIR")`:
  - `src/screen.rs` lines 1948, 2101, 2148 and 2154 (the `fixture`/decode
    helpers of `low_peak_tests`, `rectify_orientation_tests` and `tests`)
  - `src/screen/rig_tests.rs:50`
  - `src/screen/plausibility.rs:358`
  - `src/screen/multi/candidates.rs`
  - `src/screen/timing_tests.rs`
- They need a `TAILVISION_TEST_ROOT` fallback: the env var when it is set and
  non-empty, else `CARGO_MANIFEST_DIR`, as in `tests/support/paths.rs`. They
  fail 40 times per mode on a board (20 in each unit-test executable) even
  though the pack already ships `tests/fixtures`.
- The same applies to `tests/tv02_fixture_limits.rs` (2 per mode).
- After that change these tests can be judged on a board for the first time.
  The pack needs no change for them.

(b) **`pack.sh` path list:**

- `lichee/cvi-still/imx708.regs`, `src/web.rs` and `src/netmgr.rs` were
  missing. They are added in this item and re-run (AFTER-2: 0 missing-path
  failures). No other path is missing for the rpi5 run.
- `tools/native-test-run/README.md` still lists the old `PACK_PATHS` in its
  prose (deploy/, README*.md, ... Cargo.toml). Whoever owns the README
  (board-stage-runner, plan #567) should add the three paths there.
  **Done 2026-12-27:** the README prose lists the three paths (plan #615 item
  c-runsh).

(c) **To plan #597 (`tests/debug_peak_alloc.rs`, `tests/glitch_real_fixture.rs`):**

- These files read their fixtures through `CARGO_MANIFEST_DIR`:
  - `debug_peak_alloc`: `fixture()` at line 409, which panics outside a test
    and gives NORESULT
  - `glitch_real_fixture`: `FIXTURE_DIR`
- With `paths::repo(...)` or a `TAILVISION_TEST_ROOT` fallback they would run
  on a board. Their fixtures (`tests/fixtures/...`) are in the pack already.
- **2026-12-27: the `debug_peak_alloc` half is done.** `fixture()` now reads
  `paths::repo("tests/fixtures/...")` (tests/support/paths.rs), so a board pack
  with `TAILVISION_TEST_ROOT` set no longer panics. The `glitch_real_fixture`
  half stays open with plan #597 (that file was not touched).

(d) **Test robustness, owner to be chosen by the planner:**

1. `tests/record_wire_cases.rs` `caps_refusals_are_plain_in_the_tool_reply_and_the_http_error`
   assumes the host is no known board. To be independent of
   `/proc/device-tree/model`, its "no known board" leg should set
   `TAILVISION_DT_MODEL` to a non-board model instead of leaving it unset.
   Class D, 1 per mode on any Raspberry Pi.
   **Closed in the code** (`99cdb0d`, guard `3a56fc2`). The leg passes
   `model: Some(NO_BOARD)` (`tests/record_wire_cases.rs:42, 566`). Guarded by
   `no_known_board_step_does_not_depend_on_the_host_device_tree`
   (`tests/record_wire_cases.rs:609`).
2. `src/record/tests.rs` `record_holds_the_camera_while_recording` loops
   without a deadline on `f.read("pid")`. When `record_with` fails early (for
   example a recordings dir on tmpfs), the test hangs the whole executable
   until the runner's timeout instead of failing.
   **Closed in the code** (`e70a51f`). The loop has a 60 s deadline and fails
   with "the recorder did not start within 60 s" (`src/record/tests.rs:613-623`).
3. For board runs: the scratch dir (`-w`) must not be on tmpfs, because the
   recorder refuses a recordings dir in RAM by design. The runner README could
   say so; the README is plan #567's file.

(e) **Still to do:**

- The C906 run on tailvision-01 with `run.sh -r`. Expect BusyBox `argv[0]`
  (class F) on top, plus `licences` behaviour per the test-paths-misc note.
- The pi4-elegance run (harness-pi4).
- Neither is claimed here.

## 9. pi4-elegance — after

Plan #601, item harness-pi4-after. The same harness and pack as the rpi5 AFTER
run, on a second board. Only the 'after' mode was run (no 'before' here; that
is item harness-pi4-before).

This is a **CPU/ABI result from pi4-elegance only**. It is not a tailvision
board result, and no tailvision board behaviour is claimed.

### 9.1 Board and procedure

- `uname -a`: `Linux elegance 6.12.62+rpt-rpi-v8 #1 SMP PREEMPT Debian 1:6.12.62-1+rpt1 (2025-12-18) aarch64 GNU/Linux`.
  It runs the armv6 musl executables in AArch32. Logged in as `signal-slot`
  (not root). Run on 2026-12-26 (UTC), 07:38:17 to about 08:21.
- This board is a development machine: it has `cargo`, `python3` and GNU
  `timeout`, and its home holds other projects. The scratch dir was
  `~/ntr3a` on `/dev/mmcblk0p2` (ext4 root, 27 GB free), not tmpfs.
- Built on the host at tip `f78707a`:
  `cargo build --release --bins --target arm-unknown-linux-musleabihf`,
  `cargo test --no-run --release --target arm-unknown-linux-musleabihf --message-format json`
  (95 test executables, those with `profile.test`), then
  `sh tools/native-test-run/pack.sh arm-unknown-linux-musleabihf`
  (176 files, 28 308 544 bytes).
- Executables went over `tar ch` (symlink staging dir) into `~/ntr3a/exes`,
  the pack to `~/ntr3a/pack.tar.gz`, `run.sh` to `~/ntr3a/`.
- Started from a python3 launcher that resets SIGINT to its default, forks,
  calls `setsid` and redirects stdio, as for rpi5:
  `sh run.sh -r ~/ntr3a/pack.tar.gz -t 300 -w ~/ntr3a/scratch ~/ntr3a/exes ~/ntr3a/out > report.md`.
- **Time-box:** the per-executable limit is `run.sh`'s own `-t 300` (it wraps
  each run in `timeout -s KILL`, status `TIMEOUT`, counted as 1 failed), so
  `run.sh` was not edited and not wrapped. The session limit was 90 minutes.
  The run took about 43 minutes, so neither limit was reached.
- Peak RSS method: `poll /proc/PID/status VmHWM (child launched with SIGINT reset via env)`.
- `Skipped: none`; no `-S` filter. The report header shows the environment:
  ```
  - Pack (-r): /home/signal-slot/ntr3a/pack.tar.gz
  - Test environment:TAILVISION_TEST_ROOT=/home/signal-slot/ntr3a/scratch/checkout TAILVISION_BIN=/home/signal-slot/ntr3a/scratch/checkout/bin/tailvision TAILVISION_FAKE_CVI_STILL=/home/signal-slot/ntr3a/scratch/checkout/bin/fake_cvi_still TAILVISION_SCREEN_TEST_DIR=/home/signal-slot/ntr3a/scratch/screen
  ```

### 9.2 Verdict lines

```
VERDICT threads=1 passed=4803 failed=47 ignored=24 leaks=15
VERDICT threads=default passed=4803 failed=47 ignored=24 leaks=15
```

**Timeouts: none.** No executable ended as `TIMEOUT`. One ended as `NORESULT`
(`debug_peak_alloc`, a panic before libtest prints a result). The two earlier
hangs on this board did not recur in this run.

| | after t1 | after def |
|---|---|---|
| executables | 95 | 95 |
| passed | 4803 | 4803 |
| failed | 47 | 47 |
| ignored | 24 | 24 |
| TIMEOUT | 0 | 0 |
| NORESULT | 1 | 1 |
| executables without a failure | 87 | 87 |
| executables with failures | 8 | 8 |
| summed wall time | 1008.8 s | 447.7 s |
| highest peak RSS | 71.6 MB (`tailvision`) | 96.9 MB (`tailvision`) |
| TMPDIR leaks | 15 | 15 |

The failing tests are the same in both modes. The passed count is higher than
the rpi5 AFTER-2 count (3467) because the tip has more tests (`tailvision`
and `fuzz_regressions` went from about 950/974 to 1391/1415 passed); it is not
comparable with section 5.

### 9.3 Failures by binary (47 per mode)

| binary | failed | tests | class |
|---|---|---|---|
| `tailvision` | 20 | the 20 `src/screen*` tests listed in section 6 (class A) | A, #472 |
| `fuzz_regressions` | 20 | the same 20 (it includes `src/screen*`) | A, #472 |
| `tv02_fixture_limits` | 2 | `rig_json_lists_the_frames_with_both_panels`, `tv02_jpegs_are_real_jpegs_within_size_limits` | B, #472 |
| `debug_peak_alloc` | 1 | NORESULT: panic in `fixture()` | C, #597 |
| `glitch_real_fixture` | 1 | `rt1170_quiet_has_no_glitch` | C, #597 |
| `record_wire_cases` | 1 | `no_known_board_step_does_not_depend_on_the_host_device_tree` | G, see below |
| `licences` | 1 | `dependency_licences_match_notices` | G, see below |
| `lichee_init` | 1 | `busybox_second_start_is_a_no_op_and_restarts_keep_one_loop` | H, see below |

No test timed out. 42 of the 47 are the fixture-path classes of section 6
(A, B, C). The #472 handoff in section 8 (a) therefore covers 42 per mode
here: the 40 class A `src/screen*` tests (20 in `tailvision`, the same 20 in
`fuzz_regressions`, named in section 6) and the 2 `tv02_fixture_limits` tests.
They fail on `env!("CARGO_MANIFEST_DIR")` fixture reads that `src/screen*` and
`tests/tv02_fixture_limits.rs` still use; the pack ships `tests/fixtures`.
`debug_peak_alloc` and `glitch_real_fixture` (2) are the #597 handoff 8 (c).

The class D test of section 6
(`caps_refusals_are_plain_in_the_tool_reply_and_the_http_error`) passes here:
the tip changed that test (see the `no_known_board_step_...` test, below).

New failures that rpi5 AFTER-2 did not have (3 per mode), seen from the logs
of the `threads=1` run:

- **G1. `record_wire_cases::no_known_board_step_does_not_depend_on_the_host_device_tree`.**
  It reads its own source `tests/record_wire_cases.rs` through
  `paths::repo(...)`, `expect("read this test file")` gives `NotFound`. The
  pack does not contain `tests/record_wire_cases.rs`. A `PACK_PATHS` entry
  would fix it. (A new test since rpi5 was run.)
- **G2. `licences::dependency_licences_match_notices`.** The test runs
  `cargo tree --target arm-unknown-linux-musleabihf --locked` in the unpacked
  checkout and fails with `the lock file .../checkout/Cargo.lock needs to be
  updated but --locked was passed` (it tried to update the crates.io index).
  It ran because pi4-elegance has `cargo` (the rpi5 AFTER-2 run did not fail it;
  whether rpi5 has `cargo` was not checked here). `Cargo.lock` is not in the pack. This is an effect of the
  board having cargo, not a code failure. Side effect, see 9.5.
- **H. `lichee_init::busybox_second_start_is_a_no_op_and_restarts_keep_one_loop`.**
  `tests/lichee_init.rs:699`: `assert_eq!(r.loops() + r.tailvisions() +
  r.cvis(), 0)` after `init stop` gave `left: 1, right: 0`. Not investigated
  here; it passed on rpi5. This board is a busy development machine, so a
  process counted by the test may not be the test's own. Whoever takes it
  should re-run it alone on this board.

### 9.4 Per-executable table

`p/f/i` is passed/failed/ignored. Peak RSS in MB, leaks are TMPDIR entries
left behind.

| executable | after t1 p/f/i | after def p/f/i | wall s t1/def | peak MB t1/def | leaks t1/def |
|---|---|---|---|---|---|
| am62p_flicker_sim | 38/0/0 | 38/0/0 | 26.76/13.11 | 9.2/17.5 | 0/0 |
| am62p_flicker_variants | 46/0/0 | 46/0/0 | 61.24/19.50 | 9.3/28.0 | 0/0 |
| banding_measure_vs_model | 32/0/0 | 32/0/0 | 6.51/2.78 | 1.1/1.5 | 0/0 |
| banding_vs_glitch | 38/0/0 | 38/0/0 | 22.90/11.70 | 6.2/10.4 | 0/0 |
| camera_lock_cases | 24/0/0 | 24/0/0 | 2.75/2.32 | 1.1/1.2 | 0/0 |
| contact_sheet_cases | 38/0/0 | 38/0/0 | 2.24/0.78 | 8.3/20.3 | 0/0 |
| debug_peak_alloc | 0/1/0 | 0/1/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| encode_params_cases | 16/0/0 | 16/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| event_area_cases | 24/0/0 | 24/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| event_sheet_cases | 65/0/0 | 65/0/0 | 7.29/4.90 | 6.7/10.4 | 0/0 |
| exposure_plan_cases | 29/0/0 | 29/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| exposure_plan_modes | 30/0/0 | 30/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| fake_cvi_still | 20/0/0 | 20/0/0 | 1.68/1.89 | 5.1/5.1 | 0/0 |
| fetch_recording_script | 9/0/0 | 9/0/0 | 0.27/0.18 | 0.8/0.9 | 0/0 |
| file_serve_range | 22/0/0 | 22/0/0 | 0.17/0.18 | 2.6/3.1 | 0/0 |
| frame_timing_cases | 40/0/0 | 40/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| fuzz_regressions | 1415/20/7 | 1415/20/7 | 210.84/68.56 | 66.9/85.2 | 7/7 |
| glitch_c5_matrix | 32/0/0 | 32/0/0 | 21.46/12.03 | 11.0/20.2 | 0/0 |
| glitch_clip_fixture | 5/0/0 | 5/0/0 | 5.44/4.02 | 18.9/18.7 | 0/0 |
| glitch_dark_scene | 29/0/1 | 29/0/1 | 27.12/13.62 | 26.8/37.5 | 0/0 |
| glitch_period_robust | 22/0/0 | 22/0/0 | 0.71/0.61 | 1.0/1.2 | 0/0 |
| glitch_period_short | 12/0/0 | 12/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| glitch_phase_frames | 31/0/0 | 31/0/0 | 60.35/24.13 | 6.3/10.3 | 0/0 |
| glitch_real_fixture | 27/1/0 | 27/1/0 | 20.38/12.73 | 6.3/10.5 | 0/0 |
| glitch_scan | 29/0/0 | 29/0/0 | 21.50/12.71 | 6.5/10.6 | 0/0 |
| glitch_scenarios | 33/0/0 | 33/0/0 | 60.79/26.29 | 11.4/24.9 | 0/0 |
| glitch_stills_crop | 19/0/0 | 19/0/0 | 0.82/0.42 | 18.5/48.3 | 0/0 |
| h264_sps_cases | 63/0/0 | 63/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| http_surface | 18/0/0 | 18/0/0 | 6.92/4.36 | 1.1/1.1 | 0/0 |
| image_lichee_build | 19/0/0 | 19/0/0 | 6.53/3.67 | 0.9/1.0 | 0/0 |
| image_lichee_console | 4/0/1 | 4/0/1 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| image_lichee_fetch | 10/0/1 | 10/0/1 | 0.29/0.17 | 0.8/0.8 | 0/0 |
| image_lichee_ttygs0 | 6/0/0 | 6/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| install_lichee_script | 9/0/0 | 9/0/0 | 0.72/0.40 | 0.8/0.9 | 0/0 |
| licences | 13/1/0 | 13/1/0 | 4.64/1.15 | 0.9/1.0 | 0/0 |
| lichee_boot | 10/0/0 | 10/0/0 | 3.75/3.40 | 0.8/0.8 | 0/0 |
| lichee_init | 23/1/0 | 23/1/0 | 33.00/32.97 | 0.9/0.9 | 0/0 |
| lichee_install | 6/0/0 | 6/0/0 | 0.49/0.29 | 0.8/0.9 | 0/0 |
| lichee_s25_patch | 13/0/0 | 13/0/0 | 0.27/0.17 | 0.8/1.0 | 0/0 |
| lichee_s95 | 18/0/0 | 18/0/0 | 25.04/9.19 | 0.9/0.9 | 0/0 |
| lichee_wifi_log | 14/0/0 | 14/0/0 | 1.35/1.19 | 0.9/0.9 | 0/0 |
| luma_region_cases | 38/0/0 | 38/0/0 | 0.39/0.19 | 8.3/20.3 | 0/0 |
| mcp_content_cases | 23/0/0 | 23/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| mp4_ffprobe | 24/0/0 | 24/0/0 | 9.39/6.31 | 1.4/1.3 | 0/0 |
| mp4_memory | 23/0/0 | 23/0/0 | 1.36/0.73 | 1.5/1.7 | 0/0 |
| mp4_probe_cases | 40/0/0 | 40/0/0 | 3.68/2.01 | 1.0/1.1 | 0/0 |
| mp4_probe_edge | 31/0/0 | 31/0/0 | 2.28/1.49 | 0.9/1.0 | 0/0 |
| mp4_roundtrip | 46/0/0 | 46/0/0 | 5.52/2.62 | 1.4/1.4 | 0/0 |
| mp4_stream_cases | 23/0/0 | 23/0/0 | 2.13/0.91 | 1.3/1.4 | 0/0 |
| occlusion_cases | 17/0/0 | 17/0/0 | 0.17/0.06 | 6.5/0.0 | 0/0 |
| pi_build_image | 31/0/0 | 31/0/0 | 24.87/12.45 | 1.1/1.1 | 0/0 |
| pi_cli | 8/0/0 | 8/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| pi_firstboot_unit | 6/0/0 | 6/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| pi_image_env | 6/0/0 | 6/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| pi_install | 14/0/0 | 14/0/0 | 9.17/3.42 | 0.9/0.9 | 0/0 |
| pi_install_script | 6/0/0 | 6/0/0 | 8.00/3.30 | 0.8/0.8 | 0/0 |
| pi_record_contract | 29/0/0 | 29/0/0 | 23.20/11.49 | 1.2/1.2 | 1/1 |
| pi_record_modes | 7/0/0 | 7/0/0 | 12.98/13.00 | 1.0/1.0 | 0/0 |
| pi_service_unit | 6/0/0 | 6/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| pi_touch_hid | 10/0/0 | 10/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| pi_update_via_bridge | 15/0/0 | 15/0/0 | 1.38/0.64 | 0.8/0.9 | 0/0 |
| readme_record_parity | 16/0/1 | 16/0/1 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| record_backend_parity | 24/0/0 | 24/0/0 | 8.31/6.34 | 1.1/1.2 | 0/0 |
| record_caps_messages | 40/0/0 | 40/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| record_check_script | 9/0/0 | 9/0/0 | 4.32/2.24 | 0.8/0.9 | 0/0 |
| record_cleanup_cases | 25/0/0 | 25/0/0 | 2.53/0.71 | 0.9/1.0 | 0/0 |
| record_fake_e2e | 23/0/0 | 23/0/0 | 3.02/1.65 | 1.2/1.2 | 0/0 |
| record_headers_cases | 14/0/0 | 14/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| record_headers_fps | 5/0/0 | 5/0/0 | 0.72/0.52 | 0.9/1.0 | 0/0 |
| record_meta_cases | 23/0/0 | 23/0/0 | 0.71/0.50 | 10.1/10.1 | 0/0 |
| record_params_cases | 26/0/0 | 26/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| record_preflight_cases | 26/0/0 | 26/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| record_progress_cases | 16/0/0 | 16/0/0 | 0.71/0.38 | 1.0/1.2 | 0/0 |
| record_query_cases | 30/0/3 | 30/0/3 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| record_queue_stress | 15/0/0 | 15/0/0 | 6.41/2.14 | 0.9/1.0 | 0/0 |
| record_report_am62p | 12/0/1 | 12/0/1 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| record_report_noise | 14/0/0 | 14/0/0 | 0.07/0.07 | 0.0/0.0 | 0/0 |
| record_report_size | 13/0/0 | 13/0/0 | 0.07/0.07 | 0.0/0.0 | 0/0 |
| record_report_wire | 6/0/0 | 6/0/0 | 1.19/0.87 | 1.9/1.2 | 0/0 |
| record_soak_script | 8/0/0 | 8/0/0 | 0.50/0.29 | 0.8/0.8 | 0/0 |
| record_tool_schema | 8/0/0 | 8/0/0 | 0.18/0.18 | 1.0/1.0 | 0/0 |
| record_unsupported_replies | 48/0/2 | 48/0/2 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| record_until_event_script | 8/0/0 | 8/0/0 | 2.03/1.20 | 1.0/1.0 | 0/0 |
| record_wire_cases | 15/1/0 | 15/1/0 | 0.83/0.41 | 1.1/1.3 | 0/0 |
| recordings_retention | 45/0/0 | 45/0/0 | 0.71/0.71 | 1.1/1.1 | 0/0 |
| refresh_measure_cases | 37/0/0 | 37/0/0 | 9.33/3.02 | 7.5/26.1 | 0/0 |
| scene_motion_cases | 25/0/0 | 25/0/0 | 0.38/0.18 | 0.9/1.1 | 0/0 |
| score_csv_cases | 20/0/2 | 20/0/2 | 1.24/0.94 | 3.5/3.4 | 0/0 |
| score_plot_cases | 30/0/0 | 30/0/0 | 0.17/0.17 | 1.5/2.2 | 0/0 |
| sensor_modes_cases | 22/0/0 | 22/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| setup_page | 13/0/0 | 13/0/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| still_while_record | 5/0/0 | 5/0/0 | 3.14/2.11 | 1.0/1.0 | 0/0 |
| tailvision | 1391/20/5 | 1391/20/5 | 208.01/70.52 | 71.6/96.9 | 7/7 |
| tv02_fixture_limits | 0/2/0 | 0/2/0 | 0.06/0.06 | 0.0/0.0 | 0/0 |
| tvr1_robustness | 37/0/0 | 37/0/0 | 3.85/2.80 | 10.9/11.0 | 0/0 |

TMPDIR leaks (15 per mode): `tailvision` 7, `fuzz_regressions` 7,
`pi_record_contract` 1 (rpi5 AFTER-2 had 0). They are the entries left in the
test's own `TMPDIR` under the scratch dir, removed with it.

### 9.5 Cleanup and what was installed

- Nothing was installed on the board and no setting was changed. `sudo` was
  not used. Everything the harness wrote is under `~/ntr3a`.
- The `licences` test (G2) ran `cargo tree` on the board, which wrote to the
  board's existing `~/.cargo` (registry index cache and `.global-cache`,
  `Updating crates.io index`). That is the test's own doing and the only write
  outside the scratch dir; it was not removed, to avoid deleting a cache the
  board's owner may use.
- `~/ntr3` (from the earlier hung attempts of this plan, not created by this
  run) is still on the board. This run did not touch it.

The scratch dir (the executables, pack, scratch checkout, outputs and logs) was
removed with `rm -rf`, after the report was copied back:

```
$ ssh signal-slot@elegance-1 -- 'rm -rf ~/ntr3a; ls -ld ~/ntr3a'
ls: cannot access '/home/signal-slot/ntr3a': No such file or directory
```

No process of the run was left (`pgrep` found none).

## 10. pi4-elegance — before

Plan #601, item harness-pi4-before. The same board, the same 95 executables
and the same `run.sh` as section 9, but run **without the checkout pack**
(no `-r`). It is a CPU/ABI result from pi4-elegance only; no tailvision board
behaviour is claimed.

### 10.1 Board and procedure

- Board and kernel as in 9.1 (`elegance`, aarch64, `signal-slot`, GNU
  `timeout`, ext4 root). Run on 2026-12-26 (UTC), 13:08:41 to about 13:35,
  about 27 minutes (the 90-minute cap and the 300 s limit were not reached).
- Executables: rebuilt on the host from `f78707a`, the same commit as section 9
  (`cargo build --release --bins ...` and `cargo test --no-run --release
  --target arm-unknown-linux-musleabihf --message-format json`; 95 test
  executables). The binaries are a rebuild, not the same files as section 9.
- `run.sh` from `f78707a`, unedited. Invocation, from the same python3
  launcher (SIGINT reset, fork, `setsid`):
  `sh run.sh -t 300 -w ~/ntr3b/scratch ~/ntr3b/exes ~/ntr3b/out > report.md`.
  `-t 300` is run.sh's own per-run limit (`timeout -s KILL`, status
  `TIMEOUT`, counted as 1 failed).
- Scratch dir: `~/ntr3b` on the ext4 root, not tmpfs. The task named
  `/root/ntr`, but `/root` is not readable as `signal-slot`, so the home
  directory was used, as in section 9. Nothing was installed.
- The report header shows that run.sh set only the screen dir:
  `Pack (-r): none`,
  `Test environment: TAILVISION_SCREEN_TEST_DIR=/home/signal-slot/ntr3b/scratch/screen`.
  `TAILVISION_TEST_ROOT`, `TAILVISION_BIN` and `TAILVISION_FAKE_CVI_STILL`
  were not set. `Skipped: none`.

### 10.2 Verdict lines

```
VERDICT threads=1 passed=4546 failed=306 ignored=24 leaks=15
VERDICT threads=default passed=4549 failed=303 ignored=24 leaks=15
```

**Timeouts: none.** One executable ended as `NORESULT` in both modes
(`debug_peak_alloc`, counted as 1 failed, the same as in section 9).

| | before t1 | before def |
|---|---|---|
| executables | 95 | 95 |
| passed | 4546 | 4549 |
| failed | 306 | 303 |
| ignored | 24 | 24 |
| TIMEOUT | 0 | 0 |
| NORESULT | 1 | 1 |
| executables with failures | 43 | 43 |
| summed wall time | 826.7 s | 331.1 s |
| highest peak RSS | 73.5 MB | 98.9 MB |
| TMPDIR leaks | 15 | 15 |

Largest failing executables (same in both modes): `fuzz_regressions` 35,
`tailvision` 26, `pi_build_image` 26, `lichee_init` 21, `http_surface` 15,
`lichee_s95` 15, `image_lichee_build` 14, `readme_record_parity` 13,
`pi_update_via_bridge` 12, `lichee_wifi_log` 11, `lichee_s25_patch` 10.

The two modes differ by 3 tests, both from order/timing in two executables:
`image_lichee_fetch` failed 4 (t1) vs 2 (default) and `record_check_script`
5 vs 4. They are tests that pass or fail depending on the other tests that
ran earlier in the same process or on shared scratch state; not investigated.

### 10.3 Before / after (section 9, same board, same commit)

- threads=1: failed 306 before -> 47 after (-259); passed 4546 -> 4803.
- threads=default: failed 303 before -> 47 after (-256); passed 4549 -> 4803.
- Timeouts 0 -> 0, NORESULT 1 -> 1 (`debug_peak_alloc`), leaks 15 -> 15,
  ignored 24 -> 24.

### 10.4 Cleanup evidence

After the run, `rm -rf ~/ntr3b` and then:

```
$ ls -d ~/ntr3b
ls: cannot access '/home/signal-slot/ntr3b': No such file or directory
$ ls ~ | grep ntr
ntr3
```

`~/ntr3` belongs to someone else and was not touched. The `~/ntr3a` dir of
section 9 was already gone before this run.
