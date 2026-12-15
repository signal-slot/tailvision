# LicheeRV Nano C906: fixture pipeline timing against x86 (INCOMPLETE)

## Status, read this first

**The timings below come from `cargo test` harness runs on the repository's
fixtures (`tests/fixtures/`), not from the tailvision service looking at a
screen.** tailvision-01 is not aimed at a screen. Nothing here is a
service-on-a-screen figure.

This document is **incomplete**:

- On the unit, one run per test was made. The unit then stopped answering
  (ssh: "Connection timed out during banner exchange", MCP: connect timeout)
  during a second batch and had not come back after about 1.5 h of retrying.
  No reboot or other action was taken (not allowed by the item).
- The live `/shot.jpg` and `/debug.jpg` captures were **not measured**. The
  task machine cannot reach the unit's HTTP port directly (curl to
  `http://tailvision-01/` failed at once), and the unit was unreachable by ssh
  by the time they were due.
- **Cleanup is not done**: `/root/tv-timing-20261215` and the symlink
  `/home/orion -> /root/tv-timing-20261215/tree` are still on tailvision-01.
  See "Cleanup".

## Purpose

Plan #526 item lichee-timing: how long do the screen-detection, lens-correction,
warp and JPEG tests take on the real C906, compared with the x86 host.

## Setup

- Unit: tailvision-01, `ssh root@tailvision-01`, Buildroot 2023.11.2 image
  (`/etc/os-release` VERSION=20261109), `Linux 5.10.4-tag-20261109 #19 PREEMPT
  Tue Nov 10 10:18:34 CST 2026 riscv64`, `isa: rv64imafdvcsu`, `mmu: sv39`,
  131 MB RAM (130868 kB), no swap.
- State before the first run: `load average: 3.95 3.33 3.16` (the service is
  running), `free`: 73788 kB used, 4352 kB free, 52728 kB buff/cache, 50940 kB
  available.
- Host: Intel Core i7-1165G7 @ 2.80GHz, `nproc` 8, load about 0.
- Commit: `b1dd22d`.

## Method

Build (host, release, test binaries):

```
cargo test --release --target riscv64gc-unknown-linux-musl --no-run
cargo test --release --no-run
```

The `unittests src/main.rs` binary is the one with `screen::*` tests (9.2 MB for
riscv64, copied to the unit as `tailvision-test`). The tests/*.rs integration
tests were not used.

Fixture path problem: the tests use `env!("CARGO_MANIFEST_DIR")`, which is
`/home/orion/connected-work/task` in the build. On the unit I built the same
tree inside the scratch directory and made **one temporary symlink**
`/home/orion -> /root/tv-timing-20261215/tree` (so
`/home/orion/connected-work/task/tests/fixtures` and `.../target/screen-tests`
resolve into the scratch directory). `/home` had only `ftp` before. No file under
`src/` was changed. Fixtures (13 MB) were copied with scp.

Run command (per test, BusyBox ash, wall time from `/proc/uptime`):

```
cd /home/orion/connected-work/task
tailvision-test --exact <name> --include-ignored --test-threads=1 --nocapture
```

Host: same arguments, wall time from `/usr/bin/time -f %e`, plus `%M` peak RSS,
3 runs each.

## Results per test

| test | fixtures | C906 s | x86 s (3 runs) | x86 peak RSS | result |
|---|---|---|---|---|---|
| `screen::tests::detects_the_lcd_in_the_fixture_photos` | scene01-03 png | 18.41 until killed (**OOM**) | 0.92 / 0.91 / 0.92 | 135 MB | C906 killed (exit 137); x86 pass |
| `screen::tests::finds_every_screen_in_a_wide_frame` | scene04 | 6.00 until killed (**OOM**) | 0.97 / 0.95 / 1.06 | 181 MB | C906 killed; x86 pass |
| `screen::tests::finds_every_screen_in_a_lit_cluttered_frame` | scene05 | 5.65 until killed (**OOM**) | 0.34 / 0.33 / 0.33 | 76 MB | C906 killed; x86 pass |
| `screen::tests::finds_the_screen_in_a_rough_region` | scene05 | 5.75 until killed (**OOM**) | 1.32 / 1.34 / 1.30 | 165 MB | C906 killed; x86 pass |
| `screen::rig_tests::tv02_corners_within_2px` (ignored) | tv02_01-04, rig.json | 13.95 (1 run) | 0.30 / 0.31 / 0.32 | 36 MB | FAILED on both (known, ignored) |
| `screen::rig_tests::tv02_finds_exactly_the_two_panels` (ignored) | tv02_01-04, rig.json | 11.20, 14.71 (2 runs) | 0.33 / 0.29 / 0.33 | 36 MB | FAILED on both (m5stack missed) |
| `screen::rig_tests::tv02_matching_helpers` | rig.json | 0.18 (1 run) | 0.00 | 5.5 MB | pass |
| `screen::rig_tests::tv02_truth_parses_and_is_sane` | rig.json | 0.02 (1 run) | 0.00 | 5.5 MB | pass |
| `screen::timing_tests::tv02_timing` (ignored) | scene01-05, tv02_01-04, baseline_debug | 207.47 until killed (**OOM**) | 17.83 / 16.75 / 16.98 | 148 MB | C906 killed; x86 pass |
| `screen::tests::detects_synthetic_panels` (no fixture, extra) | synthetic | 31.99 (1 run) | 0.73 / 0.73 / 0.72 | 16 MB | pass both |
| `screen::tests::detects_and_rectifies_through_a_wide_lens` (no fixture, extra) | synthetic | 15.11 (1 run) | 0.41 / 0.44 / 0.41 | 16 MB | pass both |

Ratios (C906 / x86), only where the C906 run finished and used the same work:

- `tv02_matching_helpers`, `tv02_truth_parses_and_is_sane`: too short to rate.
- `tv02_corners_within_2px`: about 45x; `tv02_finds_exactly_the_two_panels`:
  about 34-50x (a failing test that stops at the first miss, so not a clean
  figure).
- `detects_synthetic_panels`: about 44x; `detects_and_rectifies_through_a_wide_lens`:
  about 36x.

The failures of the two ignored `tv02_*` detector tests are the same on both
machines (same panic, `tv02_01.jpg m5stack missed`), so they are not a C906
effect.

### Why the big fixtures did not run on the unit

The decoded fixtures need more RAM than the unit has free while the service
runs. The host peak RSS of these tests is 76-181 MB (table); the unit had about
40-50 MB available. The kernel's OOM killer ended the test process
(`Out of memory: Killed process ... (tailvision-test) ... anon-rss:44224kB`,
exit 137), not the service; `pgrep`/`ps` showed `/usr/bin/tailvision` still
running afterwards. I did not stop the service or add swap to make room
(outside the item's rules), so **no C906 timing exists for the scene01-05
detection tests**. The seconds listed for them are how long they ran before
being killed, not a duration.

### tv02_timing output

x86 (run 1; the unit run was killed after printing only the reference
workload):

```
reference workload: 908.64 ms (= 1.00 unit)
fixture                            call                      ms       norm   baseline   ratio
scene01_dark_ui_slint.png          detect_all_0.05        342.1      0.376      0.454    0.83
scene01_dark_ui_slint.png          detect_all_0.02        803.2      0.884      1.080    0.82
scene01_dark_ui_slint.png          detect_0.05            126.0      0.139      0.174    0.80
scene02_dashboard_dark.png         detect_all_0.05        298.1      0.328      0.386    0.85
scene02_dashboard_dark.png         detect_all_0.02        354.2      0.390      0.382    1.02
scene02_dashboard_dark.png         detect_0.05            134.1      0.148      0.175    0.84
scene03_bright_tablet_bezel.png    detect_all_0.05        263.4      0.290      0.359    0.81
scene03_bright_tablet_bezel.png    detect_all_0.02        273.9      0.301      0.386    0.78
scene03_bright_tablet_bezel.png    detect_0.05            131.9      0.145      0.163    0.89
scene04_three_screens_wide.jpg     detect_all_0.05        361.8      0.398      0.529    0.75
scene04_three_screens_wide.jpg     detect_all_0.02        383.1      0.422      0.590    0.71
scene05_three_screens_lit.jpg      detect_all_0.05         99.2      0.109      0.116    0.94
scene05_three_screens_lit.jpg      detect_all_0.02        144.0      0.158      0.120    1.32
tv02_01.jpg                        detect_all_0.05         64.5      0.071          -       -
tv02_01.jpg                        detect_all_0.02         80.7      0.089          -       -
tv02_02.jpg                        detect_all_0.05         67.2      0.074          -       -
tv02_02.jpg                        detect_all_0.02         79.2      0.087          -       -
tv02_03.jpg                        detect_all_0.05         54.8      0.060          -       -
tv02_03.jpg                        detect_all_0.02         52.3      0.058          -       -
tv02_04.jpg                        detect_all_0.05         46.8      0.052          -       -
tv02_04.jpg                        detect_all_0.02         47.7      0.052          -       -
tv02_baseline_debug.jpg            detect_all_0.05         36.1      0.040          -       -
tv02_baseline_debug.jpg            detect_all_0.02         46.6      0.051          -       -
```

C906 (killed, exit 137, after 207 s, in the first fixture):

```
reference workload: 40127.11 ms (= 1.00 unit)
```

The reference workload (the test's own fixed scene01 workload) took
40127 ms on the C906 against 908.6 ms on the host, **about 44x**, measured with
the service running at load about 3-4. That is the one like-for-like C906
figure from the real fixtures.

## Live /shot.jpg and /debug.jpg

**Not measured** (see Status). For context, `docs/pi-board-check.md` recorded
67 s for `/debug.jpg` and 39 s for `/screen.jpg` on a Pi.

## Cleanup

Not done, the unit was unreachable. `ls /root` on tailvision-01 before:
`initd-orig` (plus hidden `.ash_history`, `.ssh`). After creating the scratch:
`tv-timing-20261215` added. Still present on the unit and to be removed:

```
rm /home/orion              # the symlink only, not its target
rm -rf /root/tv-timing-20261215
rm -f /tmp/tvt.out.*        # run script temp file, only if a run was killed
```

## Not measured

- The service looking at a real screen (nothing is aimed at one).
- Live `/shot.jpg` / `/debug.jpg` time and size.
- The scene01-05 detection tests on the C906 (out of memory with the service
  running).
- The Pi Zero.
