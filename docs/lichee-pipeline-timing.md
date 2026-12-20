# Pipeline timing on fixtures: LicheeRV Nano (C906) and x86 host

**All test timings here come from test-harness runs on the repository's fixtures (tests/fixtures), not from the tailvision service looking at a screen.** tailvision-01 was not aimed at a screen. The harness numbers are whole test processes: process start, fixture decode (JPEG/PNG), the detector calls and the test's own assertions. They are not per-request service times. Only the last section (`/shot.jpg`, `/debug.jpg`) is the running service, and its camera looked at nothing in particular.

For context only: `docs/pi-board-check.md` recorded 67 s for `/debug.jpg` and 39 s for `/screen.jpg` on a Raspberry Pi. Those were live service requests on a Pi and are not comparable to the test-harness numbers below.

- Commit: `ccade303acda` (main), for both machines. Measured 2026-12-20.
- Board: tailvision-01, LicheeRV Nano W (SG2002). `uname -a`: `Linux tailvision-01 5.10.4-tag-20261109 #19 PREEMPT Tue Nov 10 10:18:34 CST 2026 riscv64 GNU/Linux`. `/proc/cpuinfo` has no model line: `processor 0, hart 0, isa rv64imafdvcsu, mmu sv39` (one C906 hart). `MemTotal` 130 868 kB, no swap, 49-57 MB `MemAvailable` between tests.
- Host: AMD Ryzen 7 PRO 4750GE with Radeon Graphics, 8 CPUs visible to the task machine. (The earlier x86 table in this file came from a different host, a Threadripper PRO 5975WX at commit `ea0bd76a686e`; it is replaced by the run below.)
- `rustc 1.100.1 (20ddd0171 2026-11-25)`, `--release` profile of the repository, both targets.

## Summary

- Tests on the 2304x1296 tv02 frames (the size the live service delivered too) run on the C906 and pass. They take **23x to 32x** the x86 wall time for detection and **42x to 53x** for the plausibility (rectify) tests.
- `tv02_finds_exactly_the_two_panels` decodes 4 JPEGs and runs `detect_all` with lens correction on each: 13.74 s min on the C906, so about **3.4 s per frame for decode + lens-corrected multi-screen detection** (0.12 s on x86). CPU (user) time was 11.69 s, 2.9 s per frame.
- The fixed reference workload of `tv02_timing` (resize scene01 to 480 px 20 times + one Canny, median of 5) took **35 246 ms on the C906 against 1 137 ms on x86: 31x**.
- **Nine of the 21 tests cannot run on the unit**: every test that opens a 4608x2592 or 3264x2448 fixture runs out of memory (128 MB board, about 50 MB available next to the service). They have no C906 time. This is a limit of the test harness on this board, not a measurement of the service.
- Live service, camera not on a screen: `/shot.jpg` 2.0-2.4 s (487 kB), `/debug.jpg` 19.7-22.2 s (451 kB), both 2304x1296.

## Commands

Host (build, then one process per test, 3 rounds):

```sh
cargo test --release --no-run          # prints the test binary paths
M=target/release/build/tailvision/b6af1a70c8ff0d63/out/tailvision-b6af1a70c8ff0d63   # unittests src/main.rs
/usr/bin/time -f "%e %U %M" $M --exact <test path> --include-ignored --test-threads=1   # wall s, user s, max RSS KiB
$M --exact screen::timing_tests::tv02_timing --include-ignored --test-threads=1 --nocapture   # reference workload line
```

Board binary and copy. The tests find fixtures through `CARGO_MANIFEST_DIR`, fixed at compile time to `/home/orion/connected-work/task`. The binary is static, so it ran under `chroot` inside the scratch directory, where that path exists. Nothing outside `/root/tv-timing-20261220` was created.

```sh
cargo test --release --target riscv64gc-unknown-linux-musl --no-run
B=target/riscv64gc-unknown-linux-musl/release/build/tailvision/b69a5515b3378753/out/tailvision-b69a5515b3378753
S=/root/tv-timing-20261220
ssh root@tailvision-01 -- "mkdir -p $S/chroot/home/orion/connected-work/task/tests"
scp $B root@tailvision-01:$S/chroot/tvtimingtest
scp -r tests/fixtures root@tailvision-01:$S/chroot/home/orion/connected-work/task/tests/
```

On the board, per test (a script looped over the tests; `--include-ignored` is needed only for `tv02_timing`):

```sh
echo 1000 > /proc/self/oom_score_adj     # the test goes first if memory runs out, not the service
ulimit -v 72000                          # address-space cap in kB: fail by allocation error, not by thrashing
a=$(cut -d' ' -f1 /proc/uptime)
/usr/bin/time -v chroot $S/chroot /tvtimingtest --exact <test path> --include-ignored --test-threads=1 > log 2>&1
b=$(cut -d' ' -f1 /proc/uptime)          # wall = b - a; user time and max RSS from time -v
```

`/usr/bin/time` on the unit is BusyBox 1.36.1. Its "Maximum resident set size" is 4 times too large (pages counted as kB: it reported 197 632 for a process capped at 72 000 kB of address space), so the board RSS below is that value divided by 4. A watchdog (`sleep N; killall -9 tvtimingtest`) bounded each run. Binary sizes: riscv64 12 677 200 bytes (static, stripped), x86 15 070 632 bytes.

## Fixture-based tests

Which stage each one exercises. The suite has **no test that encodes a JPEG from a fixture**: fixtures are JPEG/PNG *decoded* by `image::open`, and that cost is inside every number below. JPEG encoding on the service path shows only in the live `/shot.jpg` and `/debug.jpg` numbers at the end.

| Test (in the `tailvision` unittests binary) | Stage exercised |
|---|---|
| `screen::tests::detects_the_lcd_in_the_fixture_photos` | decode + single-screen detection on the am62p/lens_tv01 photos |
| `screen::tests::finds_every_screen_in_a_wide_frame` | decode + multi-screen detection, scene04 (wide) |
| `screen::tests::finds_every_screen_in_a_lit_cluttered_frame` | decode + multi-screen detection, scene05 |
| `screen::tests::finds_the_screen_in_a_rough_region` | decode + region-guided detection and refine (crop, rectify) |
| `screen::rig_tests::tv02_truth_parses_and_is_sane` | tv02_rig.json parsing only (no image) |
| `screen::rig_tests::tv02_matching_helpers` | truth JSON + matching helpers only (no image) |
| `screen::rig_tests::tv02_finds_exactly_the_two_panels` | decode + detect_all on tv02 frames, lens-corrected |
| `screen::rig_tests::tv02_corners_within_2px` | same, plus corner accuracy |
| `screen::rig_tests::tv02_region_corners_within_2px` | decode + region detection (several grow factors), refine |
| `screen::rig_tests::tv02_region_tight_box_within_2px` | same, tight region box |
| `screen::multi::candidates::tests::candidates_hold_both_tv02_panels` | decode + candidate generator |
| `screen::multi::candidates::tests::candidates_cost_little_next_to_detect_all` | candidate generator vs `detect_all`, repeated timing loops inside the test |
| `screen::plausibility::tests::plausibility_scene_screens_pass` | decode + plausibility check (rectify/warp of candidate quads) on scene fixtures |
| `screen::plausibility::tests::plausibility_tv02_truth_panels_pass` | decode + plausibility on tv02 panels |
| `screen::plausibility::tests::plausibility_tv02_false_outlines_fail` | same, false outlines |
| `screen::plausibility::tests::plausibility_tv02_m5stack_face_fails` | same, M5Stack face |
| `screen::timing_tests::tv02_timing` (`#[ignore]`, `--ignored`) | decode + full detect over every png/jpg in tests/fixtures, repeated; the closest thing to a whole-pipeline benchmark |
| `screen::region_edge_tests::am62p_truth_is_the_board_check_region` | hand-checked truth values only (no image) |
| `screen::region_edge_tests::am62p_region_corners_match_the_hand_checked_ones` | decode of am62p_region_01.jpg (4608x2592, embedded in the binary) + `detect_in` and `rectify` through the lens |
| `screen::region_edge_tests::am62p_region_clamped_by_the_bottom_edge` | same frame, region clamped at the bottom edge, `detect_in` + `rectify` |
| `screen::region_edge_tests::am62p_rectified_has_no_black_wedge` | same run as the corners test, checks the rectified (warped) output |

`tests/tv02_fixture_limits.rs` and `tests/glitch_clip_fixture.rs` also read fixtures but not the image pipeline (under 10 ms on x86); they were not run on the board. `screen::tests::dump_region` and `dump_scene` are `#[ignore]` debug dumps that need `TV_SCENE`; not timed.

## C906 vs x86: tests that run on the unit

Wall seconds, one process per test, `--test-threads=1`. x86: 3 runs each. C906: n passing runs out of 5 rounds (11:49-12:19 UTC); one round ran under memory pressure, which is where the max values come from and why two tests have n=4 (see below). "user" is the lowest CPU user time on the C906. Ratio = C906 / x86, for min and for median. Tests under 10 ms on x86 show 0.00 and get no ratio.

| Test | C906 n | C906 min s | C906 median s | C906 max s | C906 user s | C906 RSS MiB | x86 min s | x86 median s | x86 RSS MiB | ratio min | ratio median |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `screen::rig_tests::tv02_truth_parses_and_is_sane` | 5 | 0.12 | 0.58 | 1.07 | 0.00 | 3 | 0.00 | 0.00 | 6 | - | - |
| `screen::rig_tests::tv02_matching_helpers` | 5 | 0.03 | 0.04 | 0.05 | 0.00 | 3 | 0.00 | 0.00 | 6 | - | - |
| `screen::region_edge_tests::am62p_truth_is_the_board_check_region` | 5 | 0.02 | 0.11 | 0.84 | 0.00 | 3 | 0.00 | 0.00 | 6 | - | - |
| `screen::rig_tests::tv02_finds_exactly_the_two_panels` | 5 | 13.74 | 14.48 | 18.53 | 11.69 | 24 | 0.49 | 0.53 | 37 | 28x | 27x |
| `screen::rig_tests::tv02_corners_within_2px` | 5 | 13.80 | 14.92 | 16.72 | 11.78 | 23 | 0.49 | 0.54 | 38 | 28x | 28x |
| `screen::rig_tests::tv02_region_corners_within_2px` | 5 | 12.73 | 13.70 | 22.92 | 10.71 | 25 | 0.50 | 0.56 | 30 | 25x | 24x |
| `screen::rig_tests::tv02_region_tight_box_within_2px` | 5 | 9.87 | 11.53 | 18.30 | 8.53 | 24 | 0.43 | 0.43 | 28 | 23x | 27x |
| `screen::multi::candidates::tests::candidates_hold_both_tv02_panels` | 5 | 9.98 | 10.91 | 16.04 | 8.60 | 23 | 0.33 | 0.34 | 37 | 30x | 32x |
| `screen::multi::candidates::tests::candidates_cost_little_next_to_detect_all` | 5 | 53.09 | 56.44 | 69.40 | 47.74 | 23 | 2.02 | 2.30 | 38 | 26x | 25x |
| `screen::plausibility::tests::plausibility_tv02_truth_panels_pass` | 4 | 4.68 | 5.48 | 6.48 | 3.44 | 46 | 0.11 | 0.13 | 51 | 43x | 42x |
| `screen::plausibility::tests::plausibility_tv02_false_outlines_fail` | 4 | 4.50 | 5.57 | 6.05 | 3.12 | 45 | 0.10 | 0.11 | 51 | 45x | 51x |
| `screen::plausibility::tests::plausibility_tv02_m5stack_face_fails` | 5 | 4.40 | 5.35 | 6.59 | 3.07 | 45 | 0.09 | 0.10 | 50 | 49x | 53x |

Reading the numbers:

- All twelve passed on riscv64 in every run that was not killed for memory, so the detector gives the same verdicts on the C906 as on x86 for these fixtures.
- The tv02 tests load the four 2304x1296 frames one after another; dividing by 4 gives a rough per-frame figure (decode included): 3.4 s for `detect_all` with lens correction, 2.5-3.2 s for region detection of both panels, 2.5 s for the candidate generator. `candidates_cost_little_next_to_detect_all` loops internally and is not a per-frame number.
- The unit is not quiet: the service, tailscaled and the camera kernel threads keep running. The tests got 80-90 % of the CPU in a calm round (`time -v`), and the load average was 3.4-6.4 while they ran, up to 11.7 in the round under memory pressure (3.0 before any test started, with 83 % idle). Wall time is therefore above user time by 15-40 %. The three plausibility tests sit near the memory limit (45 MiB of about 50 available), page in and out, and got only 60-79 % of the CPU; their higher ratio is partly that.
- The tests under 0.1 s are process start and JSON parsing; their board times vary with the page cache (0.02-1.07 s).

## Tests that do not fit in the unit's memory

Each of these opens at least one 4608x2592 or 3264x2448 fixture (one such RGB frame is 24-36 MB) and needs 75-205 MiB on x86. The unit has 128 MB in total and about 50 MB available while the service runs. With the 72 000 kB cap they stop with `memory allocation of N bytes failed` (SIGABRT; for example `memory allocation of 35831808 bytes failed` = one 4608x2592 RGB frame, in `finds_every_screen_in_a_wide_frame` and `tv02_timing`). In the third round less memory was free and the kernel OOM killer took the test process instead (`Out of memory: Killed process ... (tvtimingtest) ... anon-rss:34340kB ... oom_score_adj:1000`); `plausibility_tv02_truth_panels_pass` and `plausibility_tv02_false_outlines_fail` were killed in that round too, which is why they have n=4, and `plausibility_tv02_m5stack_face_fails` lost one run the same way. The service (`/usr/bin/tailvision`, pid 1970) kept running throughout. **There is no C906 time for these nine tests**; the seconds below are only how long each ran before it stopped.

| Test | C906, 3 runs | C906 RSS MiB at stop | x86 min s | x86 median s | x86 RSS MiB |
|---|---|---|---|---|---|
| `screen::tests::detects_the_lcd_in_the_fixture_photos` | abort after 11.8 s, 11.8 s, 33.9 s | 48 | 1.10 | 1.15 | 133 |
| `screen::tests::finds_every_screen_in_a_wide_frame` | abort after 4.4 s, 4.1 s, 5.1 s | 38 | 1.19 | 1.20 | 179 |
| `screen::tests::finds_every_screen_in_a_lit_cluttered_frame` | abort after 4.1 s, 2.8 s, 6.5 s | 39 | 0.38 | 0.45 | 75 |
| `screen::tests::finds_the_screen_in_a_rough_region` | abort after 2.7 s, 4.0 s, 5.1 s | 39 | 2.50 | 2.81 | 162 |
| `screen::plausibility::tests::plausibility_scene_screens_pass` | abort after 1.1 s, 1.9 s; SIGKILL after 3.9 s | 48 | 0.50 | 0.52 | 205 |
| `screen::region_edge_tests::am62p_region_corners_match_the_hand_checked_ones` | abort after 3.2 s, 3.7 s; SIGKILL after 4.2 s | 40 | 0.62 | 0.63 | 109 |
| `screen::region_edge_tests::am62p_region_clamped_by_the_bottom_edge` | abort after 3.8 s, 3.3 s; SIGKILL after 9.9 s | 39 | 0.44 | 0.47 | 97 |
| `screen::region_edge_tests::am62p_rectified_has_no_black_wedge` | abort after 4.6 s, 3.3 s; SIGKILL after 64.9 s | 39 | 0.71 | 0.72 | 109 |
| `screen::timing_tests::tv02_timing` | abort after 187.3 s, 185.4 s; SIGKILL after 4.6 s | 47 | 41.25 | 42.01 | 122 |

`tv02_timing` first measures its reference workload (that is the 185 s: 5 runs of 35.2 s) and then keeps scene01 (24 MB) in memory while it opens every fixture; it stops at the first one, `am62p_01.jpg`. One run with `--nocapture` printed `reference workload: 35245.65 ms (= 1.00 unit)`; the same line on x86 reads `1137.06 ms`. No per-fixture row was printed on the board. On x86 the per-fixture rows for the 2304x1296 frames were 109-150 ms per `detect_all` on `tv02_0*.jpg` and 91-119 ms on `lens_tv01_0*.jpg` (detection only, decode excluded); there is no board counterpart.

The 64.9 s and 33.9 s entries are the process waiting for pages (5 % and 17 % CPU), not computing.

## Live /shot.jpg and /debug.jpg

From the running service (`/usr/bin/tailvision`, started by S96tailvision, not restarted), camera not aimed at a screen. The task machine reaches the unit only by ssh and MCP (`curl: Could not resolve host: tailvision-01`), and loopback is not an authorised client (`401`), so the requests were made on the unit itself to its own tailnet address, right after the test rounds (12:20 UTC, load average 4.4):

```sh
curl -s -o live-shot.jpg  -w '%{http_code} %{time_total} %{size_download}\n' http://100.92.89.19/shot.jpg
curl -s -o live-debug.jpg -w '%{http_code} %{time_total} %{size_download}\n' http://100.92.89.19/debug.jpg
```

| Endpoint | HTTP | time_total | size | image |
|---|---|---|---|---|
| `/shot.jpg` | 200 | 2.43 s | 486 982 bytes | JPEG 2304x1296 |
| `/debug.jpg` | 200 | 19.73 s | 451 655 bytes | JPEG 2304x1296 |
| `/shot.jpg`, second request | 200 | 2.00 s | 487 208 bytes | |
| `/debug.jpg`, second request | 200 | 22.16 s | 450 917 bytes | |

Almost all of the time is before the first byte (2.41 s and 19.66 s of the first pair). `curl` ran on the same single core as the service, so these include the client's own small cost and no network. `/debug.jpg` is a capture plus detection, drawing and a JPEG encode of the full frame; it took about 17-20 s more than the bare capture. That is several times the 3.4 s per frame the harness needs for decode + `detect_all` on a tv02 fixture of the same size. This run does not show where the difference goes (what the detector does on a frame without a screen, the JPEG encode, memory pressure); it was not profiled.

## Cleanup check

The scratch directory was removed after the run. A scratch directory and a helper symlink left by an earlier, interrupted attempt of this same work (`/root/tv-timing-20261215`, and `/home/orion -> /root/tv-timing-20261215/tree`) were removed as well. Nothing was installed into `/usr/bin`, S96tailvision was not restarted (pid 1970 before and after), no reboot.

```
# ssh root@tailvision-01 -- "ls -d /root/tv-timing-20261220 /root/tv-timing-20261215 /home/orion; ls /root; ps | grep '[/]usr/bin/tailvision'"
ls: /root/tv-timing-20261220: No such file or directory
ls: /root/tv-timing-20261215: No such file or directory
ls: /home/orion: No such file or directory
S05tailvision-boot  S24tailvision-aiclevel  S26tailvision-wifilog  S95tailscaled  S96tailvision
cap.sh  cvi-still.test  initd-orig  mcp.err  mcp.lat  restart.log  rs.out  rs.sh  shot.lat
syslogd.default  tv-prev
 1970 root     /usr/bin/tailvision
```

(`ls /root` printed one name per line; joined here. The remaining files are not from this work.)
