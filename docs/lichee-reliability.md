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
