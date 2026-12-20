# Reliability on the LicheeRV Nano (2026-12)

What plan #714 measured on **tailvision-01** (LicheeRV Nano W + Camera Module 3
Wide, idle, not aimed at a screen), what broke, what was fixed, and what was
never run. All numbers come from two board reports: *measure* (binary of
`e469f9d`, 2026-12-13) and *board-trial* (merged fixes, main `c24c4d2`,
2026-12-14). Where a report gave no number this document says "not measured".

## How it was measured

Port 80 is not reachable from the lab host, so `curl` ran **on the board**
against its own tailnet address (`http://100.92.89.19`). Latencies therefore
exclude the Wi-Fi/tailnet hop to a remote client. ssh is Tailscale SSH.

- **Capture soak:** repeated `GET /shot.jpg` and MCP `tools/call take_screenshot`
  (`initialize` once, then `tools/call`), one after another; plus overlapping
  bursts. A board-side loop flagged any `cvi-still` older than 15 s; the log was
  searched for SIGTERM/SIGKILL/hung/killed/OOM; `VmRSS` and `/proc/meminfo`
  were sampled about every 33 s.
- **Restarts:** `/etc/init.d/S96tailvision restart`, then LED trigger and
  brightness (`/sys/class/leds/led-user`), USB gadget (UDC bound, functions,
  `/dev/ttyGS0`, getty), a newline on `tailvision-01-console` (TCP 35934) to see
  `tailvision-01 login:`, `wpa_cli status`, `tailscale status`, and absence of
  hostapd, a second dnsmasq or an AP interface. Some restarts were done while a
  `/shot.jpg` was in flight.
- **Reboots:** `reboot` over ssh. The console adapter carries tailvision's USB
  ACM port, not the SoC UART, so it shows no kernel or init output; S05/S95/S96
  order comes from process start times in `/proc/PID/stat`.
- **Logs:** size of `/var/log/messages` (a symlink to tmpfs `/tmp`, BusyBox
  syslogd, rotation at about 200 KiB) over idle, soak and restart windows;
  `/sys/module/aic8800_fdrv/parameters/aicwf_dbg_level` read repeatedly.

## Numbers, before and after

| Measurement | Before (e469f9d) | After (main c24c4d2) |
|---|---|---|
| `/shot.jpg` latency min / median / max | 3.89 / 4.24 / 7.12 s (n=150) | 3.89 / 4.27 / 4.95 s (n=156) |
| MCP `take_screenshot` latency min / median / max | 7.88 / 8.90 / 13.03 s (n=50) | 4.34 / 4.96 / 8.02 s (n=52) |
| Capture failures | 0 of 200 (+ 2 through the forwarded MCP server, 15 burst requests, all fine) | 0 of 208 (+ 2 end-to-end MCP calls) |
| Hung / SIGTERMed / SIGKILLed cvi-still | 0 | 0 |
| tailvision RSS during soak | 2.8 / 4.9 / 24.1 MB min/median/max (peaks 15–24 MB during MCP image decode); no trend; flat 4.6 MB 15 min idle | 2.6–3.9 MB, flat, same process throughout |
| Lowest MemAvailable | 33.1 MB | not measured |
| Restarts | 21, all checks passed (R2–R21 with console prompt; R1 not prompted) | 20, all passed except LED trigger (see D6) |
| Stop time, idle | 0.11–0.68 s | 0.17–1.20 s, median 1.19 (stop now polls once a second) |
| Stop time, mid-capture | 2.39–3.10 s | 4.39–5.51 s, median 4.44 (three at about 5.4–5.5 s; the 5 s `killall -9` may have fired, no cvi-still was left) |
| MCP answering after `start` | 0.85–2.94 s | 0.76–3.25 s, median about 1.6 |
| Hotspot raised by mistake | 0 in 21 restarts, 2 reboots | 0 in 20 restarts (each watched 75 s), 2 reboots |
| Gadget / ACM login prompt after restart | all present | all present (also after a `kill -9` and both reboots) |
| LED trigger after clean stop | `activity` (restored) | **`none` (not restored, 20 of 20)** |
| Boot: wpa_supplicant / S95 / S96 start | 8.15 / 9.06 / 9.07 s after kernel start | 8.11 / 9.00 / 9.01 s |
| Boot: server listening on :80 | about 11.5 s after kernel start | about 12.9 s |
| Boot: Tailscale SSH reachable | 24.6–33.0 s uptime | about 31 s uptime |
| Boot: first remote MCP/`/shot.jpg` answer | 37.7–46.8 s after `reboot` | 36 s after `reboot` (uptime 31 s) |
| S05tailvision-boot at boot | no-op after first boot | no-op after first boot |
| syslog growth, idle | 40–89 B/min | 1,129 B per 300 s (about 13.5 kB/h) |
| syslog growth, capture soak | 4.4 kB/min (about 370 B per capture) | about 77 B/s (about 4.6 kB/min) |
| syslog per restart | about 4.6 kB | not measured |
| syslog per boot | 170–171 kB (about 120 kB AIC8800) | 172 kB, 803 AIC lines at 40 s uptime |
| `aicwf_dbg_level` at runtime | 3 in every sample | 3 in every sample |

Boot order (both runs): syslogd about 2.2 s, wpa_supplicant about 8.1 s,
S95 tailscaled about 9.0 s, S96 tailvision and its loop about 9.0 s, getty on
`ttyGS0` about 10.3 s, USB dnsmasq about 11.0 s, server listening
about 11.5–12.9 s. Requests queue one at a time: overlapping captures finish
about 4.3 s apart.

Stop times and MCP-ready times differ between the runs partly because the
fixed S96 now waits for a real grace period instead of a fixed sleep. Capture
latencies cannot be compared exactly: the before numbers were summarised in
measure's report, the after numbers in board-trial's, and the two sample sets
differ in size.

## Defects

Final status after *board-trial-2* (the D1-D6 fixes on tailvision-01, left on
the merged build). The "main `c24c4d2`" numbers above are from the first trial.

| # | Defect | Final status |
|---|---|---|
| D1 | AIC8800 debug flood at every boot (about 790 `AICWFDBG` lines, 120 kB, 70% of the boot log). The driver loads at about 5.4 s (Sipeed's S25wifimod); S96 lowers the level only at about 9 s. | **Partly fixed**, `b0aebc4` (S24tailvision-aiclevel, host test `tests/lichee_boot.rs`): 402 lines, down from about 800, in the first second of boot. The rest is emitted inside the driver's `insmod`, and 354 of the 402 are `LOGINFO`, which level 3 does not hide. Not fixable from a script alone: it needs the level passed on the `insmod` line in S25wifimod (Sipeed's file), or a quieter driver default. |
| D2 | Syslog is in tmpfs, rotates at about 200 KiB with one backup (about 45 min under capture) and is lost on reboot. | **Fixed**, `b0aebc4` (`/etc/default/syslogd`): the log stays in RAM, now 1 MiB × 4. It is still lost on reboot, by design. |
| D3 | `S96tailvision stop` leaves tailvision's USB dnsmasq running and usb0 up. | **Fixed on board**, `9fb6a8e` (stop ends the USB dnsmasq through its pid file; host test in `tests/lichee_init.rs`). |
| D4 | `take_screenshot` text prints `CSI?` for the FourCC `"CSI "`. | **Partly fixed**, `cdc0ee9` (`fourcc_label` trims the padding). Capture's own log text now reads `CSI`. The `take_screenshot` text and the setup page still show `CSI?` until the `Display` impl of `FourCC` in `src/v4l2.rs` is changed; that file is outside this plan's fixes. |
| D5 | Every MCP session logs about 6 rmcp INFO lines (about 1 kB). | **Fixed on board**, `9fb6a8e` (`RUST_LOG` defaults to `info,rmcp=warn` in S96). |
| D6 | LED trigger not restored on a clean stop: the kernel drops the trigger to `none` when brightness `0` is written after it. | **Fixed on board**, `a13bfb7` (brightness written before the trigger, and only when the original trigger was `none`); write order pinned by host tests `030c749`, `81c6f69`, `db25aee`. The order that works on the board is restore, then `trigger activity`; brightness is then driven by the trigger. A fake-sysfs host test cannot see the kernel side effect, only pin the write order. |
| — | Restart/hang/orphan problems found by the host audits and fixed | See below. |

Fixes merged and trialled on tailvision-01:

| Commit | Fix | Board verdict |
|---|---|---|
| `0745005` | S96tailvision: real grace wait, one loop only, kill leftover cvi-still, AIC level retry | PASS (one loop and tailvision after 20 restarts, AIC 3 each time) |
| `fed7b02` | S95tailscaled: wait for tailscaled to exit, kill it if it ignores TERM, one key loop | PASS (restart 1.07 s, tailnet back after 15 s) |
| `83b70f3` | LED: real original trigger across unclean exits, restore brightness, log failures once | **FAIL** (see D6) |
| `0cddbae` | Gadget: rebuild a half-built gadget, remove a failed fresh build | PASS for the unchanged path; the repair path itself was never triggered |
| `c24c4d2` | libcamera: cached non-blocking `describe()`, meta-file cleanup, PDEATHSIG for cvi-still | PASS (208 of 208 captures, no `tailvision-meta-*` leftovers, orphaned cvi-still exits by itself in about 2 s after `kill -9`, no `--list-cameras` during 90 setup-page polls) |
| `27a036b` | Supervisor: no instant setup hotspot after an unwatched stretch | PASS |

The measurements found nothing else: no capture failure, no hang, no memory
growth, no stray hotspot, no missing ACM prompt. Observations that are not
defects: the SDK's `cvitask_isp_*` kernel threads sit in D state (idle load
average about 3, 81% CPU idle); a request in flight during a restart gets no
HTTP status; with no screen in view detection still reports a 14–16% region
in sensor noise.

**Caveat found in the trials:** BusyBox `rcS` runs every `S??*` file in
`/etc/init.d`, so a `S96tailvision.orig` backup there starts a second
tailvision (`bind [::]:80: Address in use` every 3 s). In board-trial-2
`S95tailscaled.orig` and `S96tailvision.orig` ran `start` at boot; that was
harmless there because everything came up exactly once. Backups must live
elsewhere (the trials used `/etc/tailvision-orig/`), and `install-lichee.sh`
and its `--restore` must never leave `S??*.orig` files.

**Not done:** `deploy/build-image-lichee.sh` does not yet install S24 and
`/etc/default/syslogd` for fresh images. Board-trial-2's reboot-time
`/var/log/messages` figures include its own ssh audit lines.

## Run on board / not run on board

This item (the document) ran nothing on a board.

**Run on tailvision-01 by measure and board-trial:** the capture soaks, burst
tests, RSS and memory sampling, 21 + 20 restarts (some mid-capture) with
console login checks, a `kill -9` of tailvision mid-capture, one S95 double
`start` and a detached watchdog `restart`, 90 setup-page polls, 2 + 2
reboots, idle and soak log-growth windows, `aicwf_dbg_level` readings.

**Not run on a board:**

- Touch and keyboard: the console adapter holds the USB port.
- Wi-Fi loss, hotspot fallback, joining or leaving networks: forbidden, the
  board is reachable only over Wi-Fi/tailnet.
- The gadget repair path and `rmdir` on real configfs.
- `/shot.jpg` from outside the board over the network (port 80 not reachable
  from the lab host); the literal `http://tailvision-01/shot.jpg` on the board
  gives 401 without the access key, by design.
- Kernel and init-script console output (the console is the USB ACM port).
- The project gate and the arm build (measure ran only the riscv64 release
  build, board-trial the same).
- Latency numbers from measure and board-trial were summarised in their
  reports; raw logs are not kept in the repository.
- Any check of cvi-still's own behaviour under SIGKILL or a stalled sensor on
  a board.

Final state left on the board: `/usr/bin/tailvision` is the build of `c24c4d2`,
`/usr/bin/tailvision.orig` is the e469f9d binary, `/usr/bin/cvi-still.orig` is
unchanged, script backups are in `/etc/tailvision-orig/`.

## Commits touching plan #712 paths since e469f9d

Acceptance criterion c4 of plan #473 (this plan) says no commit of this plan
changes a file plan #712 (small-panel detection on tailvision-02) changes. Its
check is

    git log --format=%H e469f9d..HEAD -- src/screen.rs src/screen src/lens.rs \
        src/pipeline.rs src/main.rs 'tests/fixtures/tv02_*'

Run on this document's tip (`f0b8b6e`, 2026-12-20) it lists **54 commits**, not
the 47 counted earlier: `main` moved on while this plan was running, and the
recording/glitch tooling work landed after the earlier count. Each row below is
one of those commits, newest first, with the #712 paths it touches and whose
work it is. Attribution came from the commit subject and body, the files it
touches and the work lines the repository's own documents name
(`docs/host-audit.md`, `docs/audit-followup.md`, `docs/fuzzing.md`); connected
branch containment was not discriminating, because every merged branch still
contains all of them.

- **plan #712** — the small-panel / tailvision-02 detection line: tv02 rig
  fixtures and scoring tests, `src/screen/multi` candidates, plausibility rules,
  full-resolution refine, `detect_all`, the tv02 lens precision tests and the
  tv02 timing test.
- **other plan** — work that only happens to touch a #712 path. Most of them
  add a `mod` or `#[allow(dead_code)]` line to `src/main.rs` for the record and
  glitch tooling; a few are the screen region-edge, lens, fuzz and web-hardening
  follow-ups named in the audit documents. None of them is this plan's.
- **this plan #473** — the LicheeRV reliability fixes.

| Commit | Subject | #712 paths touched | Attribution |
|---|---|---|---|
| `9995607` | src/recordings.rs: on-disk recording storage, retention and safe lookup (turn 1) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `65b5ee7` | main.rs: sort mod list after merge | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `eca99b8` | glitch_stills: before/glitch/after cropped stills as small JPEGs | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `3bc9dee` | main: drop duplicate allow(dead_code) on mp4_probe | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `11c7c0e` | tests: mp4_probe_edge, bounded edge cases for the MP4 box reader (adds src/mp4_probe.rs) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `5d5567c` | src/refresh_measure.rs: measure rolling-shutter / refresh banding from r… (turn 1) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `2af5b47` | record_preflight: disk, tmpfs and memory checks before a recording | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `92dd841` | tests/h264_sps_cases.rs: SPS parser on real encoder headers and edge cas… (turn 2) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `239be0c` | mcp_content: still budget, MP4 resource link, safe absolute URL helpers | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `f66789d` | record_cleanup: kill orphaned recorder processes and remove partial recordings | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `48ee051` | record_caps: per-board IMX708 mode tables, mode selection, plain cannot-record messages | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `1ee3fa0` | record_progress: throttled MCP progress reporter over a sink trait (plan #495) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `976191f` | src/record_report.rs: compact reply text for the `record` tool (turn 1) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `b647852` | region_edge_tests: am62p fixture through detect_in + rectify (handoff 2); no src fault found | `src/screen/region_edge_tests.rs` | other plan: screen region-edge tests from the board audits (am62p fixture) |
| `462f131` | main.rs: order mod exposure_plan for rustfmt | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `b03d7ca` | exposure_plan: full-frame exposure settings for cvi-still and rpicam-vid | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `46a4409` | main.rs: order mod lines (fmt) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `95a1989` | scene_motion: detect camera/scene movement from a downscaled reference outside the screen region | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `9fa5d31` | record_queue: bounded frame queue with drop counting and analyse_every_nth | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `24ac25a` | score_plot: small PNG timeline of glitch scores, max-pooled per column | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `6ab60b6` | event_area: which part of the screen a glitch event affects | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `c9d9552` | tests/event_area_cases.rs: which part of the screen a glitch affects (c1… (turn 1) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `e2e814d` | glitch_period: drop duplicate allow(dead_code) in main.rs after rebase | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `e79cee1` | glitch_period: periodicity summary for glitch events (period, jitter, missing occurrences) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `70bcde2` | record_headers: response headers for GET /record.mp4 (pure, injection-safe) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `d8458a9` | detect_all: find small 4:3 panels (tv02's M5Stack LCD and FRDM TFT), drop false outlines | `src/screen.rs`, `src/screen/multi.rs`, `src/screen/multi/candidates.rs`, `src/screen/plausibility.rs`, `src/screen/refine.rs`, `src/screen/rig_tests.rs` | plan #712 |
| `6806bb2` | lens: rustfmt the tv02 round-trip precision tests | `src/lens.rs` | plan #712 |
| `a7a2651` | lens: round-trip, centre and scaling precision tests for the tv02 frame | `src/lens.rs` | plan #712 |
| `acb010f` | tvr1: incremental parser for cvi-still's TVR1 video stream | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `54d725f` | src/occlusion.rs: tell an object in front of the screen from a screen gl… (turn 1) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `707d67b` | sensor_modes: per-board IMX708 mode table with pick() and markdown_table() | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `fe84562` | camera_lock: one camera user at a time (recording vs stills) with plain busy messages | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `24ef4e0` | luma_region: screen-region luma extraction for the glitch finder | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `c2c4afb` | pipeline: describe() prints corners to 0.1 px and lists every numbered screen for capture_debug | `src/pipeline.rs` | other plan: capture_debug output detail (pipeline.rs) |
| `86da432` | file_serve: stream files with Range/HEAD without loading them into RAM | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `18088ac` | banding: rolling-shutter/refresh banding prediction and steady-band estimator | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `0071dd9` | screen: off-frame screens in detect_in and rectify; region_edge_tests (host only) | `src/screen.rs`, `src/screen/region_edge_tests.rs` | other plan: screen region-edge work from the board audits (off-frame screens) |
| `3d8d152` | pipeline: reject or clamp detected corners outside the frame (host-only) | `src/pipeline.rs` | other plan: pipeline corner clamping from the board audits (am62p) |
| `a719c17` | rpicam_vid: rpicam-vid launcher for recording on the Pi, with stand-in tests | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `f064b81` | glitch: streaming glitch finder on screen-region luma frames (src/glitch.rs) | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `5124a96` | mp4: streaming H.264 MP4 writer (Mp4Writer) with sample tables only in RAM | `src/main.rs` | other plan (record/glitch tooling: `src/main.rs` mod or `#[allow(dead_code)]` line only) |
| `7c7088a` | screen/plausibility: false-candidate rules for full-resolution screen quads | `src/screen.rs`, `src/screen/plausibility.rs` | plan #712 |
| `d78884c` | detect_in: refine the outline at full resolution (src/screen/refine.rs) | `src/screen.rs`, `src/screen/refine.rs`, `src/screen/rig_tests.rs` | plan #712 |
| `6ae4c60` | fuzz: cargo-fuzz crate with seven host-only targets, regression test skeleton, docs/fuzzing.md | `src/main.rs` | other plan: fuzz crate (docs/fuzzing.md) |
| `a443c7c` | web: harden layer (POST guard, anti-framing/referrer headers), redact ?key= in logs | `src/main.rs` | other plan: web hardening from docs/host-audit.md (F3) |
| `b8aba97` | screen: small-panel candidate generator (src/screen/multi/candidates.rs), not wired in yet | `src/screen/multi.rs`, `src/screen/multi/candidates.rs` | plan #712 |
| `f4191f2` | lens: reject non-finite/degenerate λ and scale factors in Lens | `src/lens.rs` | other plan: lens audit follow-up (docs/audit-followup.md) |
| `299fc68` | fixtures: re-measure FRDM corners in tv02 truth at the inner edge of the dark line | `tests/fixtures/tv02_rig.json`, `tests/fixtures/tv02_rig.md` | plan #712 |
| `562ba83` | Order mod lines per rustfmt after merging rig_tests with timing_tests | `src/screen.rs` | plan #712 |
| `456f7c6` | tv02 rig scoring tests: per-panel corner error and false candidates on the tailvision-02 fixtures | `src/screen.rs`, `src/screen/rig_tests.rs`, `tests/fixtures/tv02_rig.md` | plan #712 |
| `fd716fb` | pipeline: unit tests; CornerCache::clear also drops the geometry | `src/pipeline.rs` | other plan: pipeline unit tests and CornerCache::clear fix |
| `7b98abc` | lens: edge-case tests; guard zero-size crops/frames and blank frames in measure | `src/lens.rs` | other plan: lens edge-case hardening |
| `bcb2e1a` | tailvision-02 rig fixtures: four frames, baseline debug image, hand-checked panel corners | `tests/fixtures/tv02_01.jpg`, `tests/fixtures/tv02_02.jpg`, `tests/fixtures/tv02_03.jpg`, `tests/fixtures/tv02_04.jpg`, `tests/fixtures/tv02_baseline_debug.jpg`, `tests/fixtures/tv02_rig.json`, `tests/fixtures/tv02_rig.md` | plan #712 |
| `670ef22` | Machine-independent detection timing test (tv02_timing) in its own modul… (turn 1) | `src/screen.rs`, `src/screen/timing_tests.rs` | plan #712 |

Plan #473's own commits (`0745005`, `fed7b02`, `83b70f3`, `0cddbae`, `c24c4d2`,
`27a036b`, `b0aebc4`, `9fb6a8e`, `a13bfb7`, `cdc0ee9`, `030c749`, `81c6f69`,
`db25aee`, `4a57be1`) touch, together and nothing else:
`deploy/build-image-lichee.sh`, `deploy/install-lichee.sh`,
`deploy/lichee/{S24tailvision-aiclevel,S95tailscaled,S96tailvision,syslogd.default}`,
`src/capture.rs`, `src/gadget.rs`, `src/led.rs`, `src/libcamera.rs`,
`src/supervisor.rs`, `src/web.rs`, `tests/image_lichee_build.rs` and
`tests/lichee_{boot,init,s95}.rs`; the plan's remaining items added tests and
documentation only. None of them appears in the list above, and none of those
files is a plan #712 path.

**Verdict: no commit of plan #473 touches `src/screen.rs`, `src/screen/*`,
`src/lens.rs`, `src/pipeline.rs`, `src/main.rs` or `tests/fixtures/tv02_*` since
`e469f9d` — 0 of the 54 listed commits are this plan's.** Note for whoever runs
c4: the check as written lists commits from other plans too (11 from plan
#712's own detection line, 43 from other work, 34 of those being a single `mod`
line in `src/main.rs`), so "lists only plan #712's commits" is not satisfied by
the repository's history; the part c4 is about — this plan changing no #712
path — holds. No code was changed or reverted for this section.
