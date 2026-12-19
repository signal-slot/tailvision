# LicheeRV Nano: boot timeline of tailvision-01 with tailscaled logging to syslog

Plan #523, item boot-timeline, 2026-12-19 18:22–18:31 UTC. This is the
second board session of the plan. The first one, boot-baseline (2026-12-15),
timed three reboots with the old `S95tailscaled` (`start-stop-daemon -b`,
tailscaled's output discarded). This session installs the merged
`deploy/lichee/S95tailscaled` (commit 1c85923: tailscaled → FIFO →
`logger -t tailscaled`) and times three more reboots. With the new script,
the Tailscale part of the boot can now be read from tailscaled's own lines.

**"Power-on" here means a soft `reboot` over ssh.** No power-cycle device
exists for this unit, so a cold power-on was not measured. Every "from
reboot" figure is measured from the moment this task machine sent the
`reboot` command.

## Summary

- **The new script works on the unit.** In each boot, the pidfile names
  tailscaled itself (`/var/run/tailscaled.pid` = 407, and `pidof tailscaled`
  lists 407 plus only Tailscale SSH `be-child` helpers). `logger -t tailscaled`
  is its own process (PID 406). syslog had 220–234 `tailscaled:` lines in
  each boot by the time the logs were collected (about 55 s after the reboot
  command). The `restart` before the runs and the shutdown inside each
  `reboot` both stopped the old daemon cleanly. The reboot-to-kernel time was
  8.9–9.7 s, against 9.1–10.2 s in the baseline, so the logger wait in `stop`
  added no visible time.
- **Everything up to "tailvision listening" is the same as the baseline**
  within 0.1 s, at about 11.4 s from kernel start (k0). The baseline's figure
  is 10.9 s only because it used a different way to match the clocks; see
  Method.
- **tailscaled's first log line arrives 3.4 s after its process starts:**
  process at 9.04 s from k0, first line in [12.45, 13.45) s. That is Go
  start-up on the SG2002. After that it takes:
  - **with a cached netmap (runs 1 and 3):** `Running` and home DERP 2 s
    after the first line (14.5 s from k0);
  - **without one (run 2):** 8 s (20.5 s from k0). The netmap had to come
    from control first: Login at 13.5, RegisterReq answered at 15.5, netmap
    at 16.5, `Running` at 20.5.

  Whether the cache exists depends on whether the *previous* boot wrote it.
  It alternated in these runs (see Notes for the planner).
- **Tailnet reachable from this machine:**
  - MCP `initialize`: 24.2–27.6 s from k0 (33.6–37.4 s from reboot).
  - Tailscale SSH: 28.9–30.0 s from k0 (38.6–39.6 s from reboot).
- **First good `take_screenshot`:** 37.3–37.6 s from k0 (46.5–47.2 s from
  reboot).
- **The spread is much smaller than in the baseline.** Baseline:
  tailnet ssh at 30–50 s and screenshot at 44–63 s from reboot. Here:
  38.6–39.6 s and 46.5–47.2 s. Three runs per side are too few to credit the
  script for this. The script changes only where tailscaled's output goes,
  and the Tailscale timings follow the netmap cache and control-plane
  latency, not the script.

## What was run on the board, and what was not

Run on tailvision-01 (over Tailscale SSH through connected's forward, as
`root`):

1. `scp` of the repository's `deploy/lichee/S95tailscaled` (md5
   `cc356e5a6920d832539d75a0f8b42070`) to `/etc/init.d/S95tailscaled.new`.
   No `.orig` existed, so the old script (md5
   `16fd70ad297a049039c96de560f9393d`) was copied to
   `/etc/init.d/S95tailscaled.orig` with `cp -p`. Then `chmod 755` and `mv`
   put the new script in place.
2. `/etc/init.d/S95tailscaled restart` once, at 18:22:44 UTC. It ran
   detached under `setsid`, because the ssh session itself runs through
   tailscaled. The restart returned rc=0 within 1 s. Afterwards the pidfile
   held 1718 (tailscaled), the logger pidfile held 1717
   (`logger -t tailscaled`), the FIFO existed under `/var/run/tailscale/`,
   and `/var/log/messages` had 135 `tailscaled:` lines. The unit was back on
   the tailnet when checked 25 s later.
3. Three reboots with
   `logger -t bootprobe 'reboot N'; sync; reboot`, at 18:24:12.43,
   18:27:06.70 and 18:28:10.26 UTC (this machine's clock). `sync` was kept
   as in the baseline.
4. Read-only collection after each boot: `cat /proc/uptime`, `date`,
   `dmesg`, `/var/log/messages.0` and `/var/log/messages`, `ps`,
   `/proc/<pid>/stat` and `cmdline` of syslogd, klogd, wpa_supplicant,
   sshd, ntpd, tailscaled, both `logger -t` processes, the S96 shell and
   tailvision, `tailscale status`, `md5sum /etc/init.d/S95tailscaled*`.
   Also a busy-loop on `date +%s` to read `/proc/uptime` at a
   unit-clock second boundary, and `ls`/`cat` of `/var/lib/tailscale` and
   `/sys/class/rtc/rtc0/since_epoch`.
5. Over the tailnet, from this machine: 1 s overlapping ssh probes
   (`cut -d' ' -f1 /proc/uptime`) and MCP `initialize` probes. Then one MCP
   `take_screenshot` per boot. The unit logged that screenshot
   (`tailvision::pipeline: screenshot`).

Not run:

- No cold power-on (there is no power-cycle device).
- No `/shot.jpg` timing. connected's forward of the unit offers only `/mcp`:
  `GET …/turn-devices/tailvision-01/shot.jpg` returns 404, and this machine
  is not a tailnet node. "First good screenshot" therefore means MCP
  `take_screenshot`, as in the baseline.
- The serial console `tailvision-01-console` was not leased or used.
- Nothing else was changed on the unit: no tailvision binary, cvi-still or
  other init script, and no SD card reflash. tailvision-02 and
  tailvision-am62p were not used.
- The `bootprobe` markers do not survive a reboot (`/var/log` is a link to
  `/tmp`, which is RAM), as in the baseline.

**State left on the unit** (checked at 18:31:11 UTC, up 2 min):

- `/etc/init.d/S95tailscaled` is the new script (md5 `cc356e5a…`).
- `/etc/init.d/S95tailscaled.orig` is the old one (md5 `16fd70ad…`).
- The pidfile holds 407, which is tailscaled.
- `tailscale status` shows `100.92.89.19 tailvision-01 … linux`.

The new script stays installed because its change has been merged (s95-syslog).

## Method

**Milestones.** These are the seven the plan asks for, with the same
definitions as the baseline:

| milestone | taken from |
|---|---|
| kernel up | kernel line `Freeing unused kernel memory` (userspace starts) |
| AIC8800 module load | first (`aicbsp_init`) and last AIC/rwnx kernel line (S25wifimod) |
| wpa_supplicant association | kernel `rwnx_rx_sm_connect_ind cfg80211_connect_result pass`. wpa_supplicant runs `-B` without `-s`, so it logs nothing itself. Also shown: its process start, the connect request, and `wlan0: link becomes ready`. |
| tailscaled's first log line | first `tailscaled:` line in syslog (`TPM: error opening …`, then `Program starting`, in the same second) |
| tailnet reachable | first successful probe from this machine: MCP `initialize`, and Tailscale SSH. The unit's view: `create new session`, ntpd `Listen normally on … tailscale0 100.x`, and tailscaled `Switching ipn state … -> Running`. |
| S96tailvision started | start time of the S96 supervisor shell and of tailvision. Also `listening bind=[::]:80`. |
| first good screenshot | end of the first MCP `take_screenshot` whose image decodes (PIL), plus the unit's `pipeline: screenshot` line |

**Kernel t=0 (k0) on this machine's clock.** After each boot, `/proc/uptime`
was read over ssh. k0 = (midpoint of the ssh call) − uptime. The
uncertainty is half the call time, ±0.26 to ±0.34 s. This is the same as
the baseline (method item 2).

**Unit log times to kernel time.** This follows the idea in
[docs/lichee-unit-compare.md](lichee-unit-compare.md) section 3 (anchor
the unit's wall clock to a line that has both a kernel stamp and a wall
time), but with a better anchor.

The unit has no network time at boot. The `cvi_rtc` driver sets the system
clock to a whole RTC second at kernel time about 2.45 s:
`[2.448831] cvi_rtc 5026000.rtc: time read as 1797704839`. From then on, the
unit clock is that second plus elapsed uptime. So **unit-clock k0 =
RTC second − kernel time of that line**, exact to a few ms.

- Kernel lines carry their own `[k]` time.
- Process starts come from `/proc/<pid>/stat` field 22 / 100. `getconf` is
  missing on the unit; 100 ticks/s is assumed, as in the baseline.
- Userspace syslog lines have 1 s resolution: time = (syslog second −
  unit-clock k0), true value in [x, x+1). tailscaled's own stamps are also
  whole seconds.
- tailvision's lines carry µs stamps.

Cross-checks:

- *Tick check.* After collection, a busy loop on the unit read
  `/proc/uptime` at a unit-clock second boundary. It agreed with the RTC
  anchor within +0.04 s (run 1) and +0.08 s (run 2).
- In run 3, it disagreed by −0.47 s at about 48 s. Nothing in syslog logs a
  clock step, but causality places the step after about 38 s of uptime, so
  the RTC anchor holds for every milestone. On the RTC anchor, the unit's
  `create new session` (24.04 s) comes before this machine's MCP reply
  (24.16 s), and `pipeline: screenshot` (37.38 s) matches the host's
  screenshot reply (37.30 s, ±0.31). On the tick anchor, the unit would have
  answered before it opened the session.
- Every kernel line's syslog second agrees with the RTC anchor (k0 < syslog
  second + 1 − k).

**Difference from the baseline's anchor.** The baseline took unit-clock k0
from tailvision's µs stamp on `USB gadget bound` minus the kernel time of
`dwc2 … bound driver configfs-gadget`. In all three runs here, that stamp
came 0.506 s after the RTC-anchored kernel time of the bind (internal to
the unit clock, so a fixed delay in tailvision, not clock noise). The
baseline's syslog-derived times (tailvision listening, ntpd) are therefore
about 0.5 s earlier than they would be on this document's anchor. Kernel
lines and `/proc` start times are not affected. The comparison table below
corrects for this.

**Probes** (from this task machine, which is not on the tailnet; it reaches
the unit through connected's forwards of ssh and `/mcp`):

- From the reboot command on, every 1 s, a new ssh probe (`timeout 7`) and a
  new MCP `initialize` probe (5 s timeout) were started, overlapping, as in
  the baseline's runs 2 and 3.
- A success counts only if its probe started more than 15 s after the
  reboot command. Before that, the old boot answered; the last answer from
  the old boot came 1.8–2.6 s after the command.
- ssh reachability is the unit's own `/proc/uptime` printed by the first
  successful ssh command, so it is a kernel time with no clock matching.
- MCP reachability is the end of the first successful `initialize` on this
  machine's clock.
- As soon as MCP answered, one `take_screenshot` was started. Its image was
  decoded with PIL. All three were JPEGs (658×343, 587×340, 522×328); the
  camera is not aimed at a screen, so "good" means a valid image.
- Logs were collected right after, about 55 s after the reboot command,
  before syslog rotated the boot away.

## Per-run tables

"k0" means kernel t=0. "From reboot" means from the reboot command
(= k0 offset + time from k0). Syslog-derived rows have 1 s resolution:
the true value is in [x, x+1).

### run 1

Reboot command 18:24:12.43 UTC. k0 at +8.87 s (±0.34). The netmap disk
cache was loaded (0 peers).

| milestone | from k0 (s) | from reboot (s) | evidence |
|---|---|---|---|
| **kernel up** | 0.85 | 9.7 | `[0.852898] Freeing unused kernel memory` |
| syslogd start (S01) | 2.22 | 11.1 | /proc |
| **AIC8800 module load**: first / last line (991 lines) | 5.30 / 11.31 | 14.2 / 20.2 | kernel |
| wpa_supplicant start (S30wifi) | 8.14 | 17.0 | /proc |
| wifi connect request | 9.73 | 18.6 | kernel |
| **wpa_supplicant association** (connect_result pass) | 10.24 | 19.1 | kernel |
| wlan0 link ready | 10.37 | 19.2 | kernel |
| tailscaled + `logger -t tailscaled` start (S95) | 9.04 | 17.9 | /proc (PIDs 407, 406) |
| **tailscaled's first log line** | 12.46 | 21.3 | syslog, 1 s |
| tailscaled: netmap from disk cache, ipn NoState → Starting | 13.46 | 22.3 | syslog, 1 s |
| tailscaled: home DERP connected, client.Login, Starting → Running | 14.46 | 23.3 | syslog, 1 s |
| tailscaled: RegisterReq answered | 16.46 | 25.3 | syslog, 1 s |
| tailscaled: first netmap from control, first peer contact | 17.46 | 26.3 | syslog, 1 s |
| ntpd: tailscale0 100.92.89.19 | 20.46 | 29.3 | syslog, 1 s |
| **tailnet reachable**: MCP initialize OK (unit: session 24.09) | 24.74 | 33.6 | probe |
| tailnet reachable: Tailscale SSH command runs | 29.92 | 38.8 | probe (unit uptime) |
| **S96tailvision started**: S96 shell / tailvision | 9.08 / 9.09 | 17.9 / 18.0 | /proc (S96 read later, same boot) |
| tailvision listening [::]:80 | 11.40 | 20.3 | µs stamp |
| **first good take_screenshot** (call 12.1 s; unit done 37.58) | 37.59 | 46.5 | probe, JPEG 658×343 |

The unit logged `capture_ms=2122 decode_ms=1109 detect_ms=4187 warp_encode_ms=341`.

### run 2

Reboot command 18:27:06.70 UTC. k0 at +9.74 s (±0.26). No netmap cache
(`load netmap from cache: netmap cache is not available`).

| milestone | from k0 (s) | from reboot (s) | evidence |
|---|---|---|---|
| **kernel up** | 0.85 | 10.6 | `[0.848917] Freeing unused kernel memory` |
| syslogd start (S01) | 2.21 | 11.9 | /proc |
| **AIC8800 module load**: first / last line (996 lines) | 5.29 / 11.35 | 15.0 / 21.1 | kernel |
| wpa_supplicant start | 8.12 | 17.9 | /proc |
| wifi connect request | 9.70 | 19.4 | kernel |
| **wpa_supplicant association** | 10.21 | 19.9 | kernel |
| wlan0 link ready | 10.34 | 20.1 | kernel |
| tailscaled + logger start (S95) | 9.03 | 18.8 | /proc (407, 406) |
| **tailscaled's first log line** | 12.45 | 22.2 | syslog, 1 s |
| tailscaled: no cache, client.Login | 13.45 | 23.2 | syslog, 1 s |
| tailscaled: control key fetched | 14.45 | 24.2 | syslog, 1 s |
| tailscaled: RegisterReq answered | 15.45 | 25.2 | syslog, 1 s |
| tailscaled: netmap from control, NoState → Starting | 16.45 | 26.2 | syslog, 1 s |
| tailscaled: peerapi on 100.92.89.19 | 17.45 | 27.2 | syslog, 1 s |
| ntpd: tailscale0 100.92.89.19 | 19.45 | 29.2 | syslog, 1 s |
| tailscaled: Starting → Running, home DERP, first peer contact | 20.45 | 30.2 | syslog, 1 s |
| **tailnet reachable**: MCP initialize OK (unit: session 27.28) | 27.62 | 37.4 | probe |
| tailnet reachable: Tailscale SSH command runs | 28.85 | 38.6 | probe (unit uptime) |
| **S96tailvision started**: S96 shell / tailvision | 9.07 / 9.07 | 18.8 / 18.8 | /proc |
| tailvision listening | 11.39 | 21.1 | µs stamp |
| **first good take_screenshot** (call 9.0 s; unit done 37.17) | 37.44 | 47.2 | probe, JPEG 587×340 |

The unit logged `capture_ms=2032 decode_ms=753 detect_ms=4675 warp_encode_ms=284`.

### run 3

Reboot command 18:28:10.26 UTC, 64 s after run 2's, with run 2's boot
finished, including its screenshot. k0 at +9.59 s (±0.31). The netmap disk
cache was loaded (0 peers).

| milestone | from k0 (s) | from reboot (s) | evidence |
|---|---|---|---|
| **kernel up** | 0.85 | 10.4 | kernel |
| syslogd start (S01) | 2.21 | 11.8 | /proc |
| **AIC8800 module load**: first / last line (995 lines) | 5.28 / 11.81 | 14.9 / 21.4 | kernel |
| wpa_supplicant start | 8.14 | 17.7 | /proc |
| wifi connect request | 9.72 | 19.3 | kernel |
| **wpa_supplicant association** | 10.32 | 19.9 | kernel |
| wlan0 link ready | 10.48 | 20.1 | kernel |
| tailscaled + logger start (S95) | 9.04 | 18.6 | /proc (407, 406) |
| **tailscaled's first log line** | 12.45 | 22.0 | syslog, 1 s |
| tailscaled: netmap from disk cache, NoState → Starting | 13.45 | 23.0 | syslog, 1 s |
| tailscaled: home DERP, client.Login, Starting → Running | 14.45 | 24.0 | syslog, 1 s |
| tailscaled: control key fetched | 15.45 | 25.0 | syslog, 1 s |
| tailscaled: RegisterReq answered | 16.45 | 26.0 | syslog, 1 s |
| tailscaled: netmap from control, first peer contact | 17.45 | 27.0 | syslog, 1 s |
| ntpd: tailscale0 100.92.89.19 | 20.45 | 30.0 | syslog, 1 s |
| **tailnet reachable**: MCP initialize OK (unit: session 24.04) | 24.16 | 33.8 | probe |
| tailnet reachable: Tailscale SSH command runs | 30.02 | 39.6 | probe (unit uptime) |
| **S96tailvision started**: S96 shell / tailvision | 9.08 / 9.09 | 18.7 / 18.7 | /proc |
| tailvision listening | 11.40 | 21.0 | µs stamp |
| **first good take_screenshot** (call 12.8 s; unit done 37.38) | 37.30 | 46.9 | probe, JPEG 522×328 |

The unit logged `capture_ms=2076 decode_ms=815 detect_ms=4593 warp_encode_ms=264`.

### Min / median / max over runs 1–3

| milestone | from reboot (s) | from k0 (s) |
|---|---|---|
| k0 after the reboot command | 8.9 / 9.6 / 9.7 | – |
| kernel up | 9.7 / 10.4 / 10.6 | 0.85 / 0.85 / 0.85 |
| AIC8800 first line | 14.2 / 14.9 / 15.0 | 5.28 / 5.29 / 5.30 |
| AIC8800 last line | 20.2 / 21.1 / 21.4 | 11.31 / 11.35 / 11.81 |
| wpa_supplicant start | 17.0 / 17.7 / 17.9 | 8.12 / 8.14 / 8.14 |
| wifi associated | 19.1 / 19.9 / 19.9 | 10.21 / 10.24 / 10.32 |
| tailscaled start | 17.9 / 18.6 / 18.8 | 9.03 / 9.04 / 9.04 |
| S96 / tailvision start | 17.9 / 18.7 / 18.8 | 9.07 / 9.08 / 9.09 |
| tailvision listening | 20.3 / 21.0 / 21.1 | 11.39 / 11.40 / 11.40 |
| tailscaled first log line (+0–1 s) | 21.3 / 22.0 / 22.2 | 12.45 / 12.45 / 12.46 |
| tailscaled RegisterReq answered (+0–1 s) | 25.2 / 25.3 / 26.0 | 15.45 / 16.45 / 16.46 |
| tailscaled → Running (+0–1 s) | 23.3 / 24.0 / 30.2 | 14.45 / 14.46 / 20.45 |
| ntpd: tailscale0 100.x (+0–1 s) | 29.2 / 29.3 / 30.0 | 19.45 / 20.45 / 20.46 |
| tailnet: first MCP initialize OK | 33.6 / 33.8 / 37.4 | 24.16 / 24.74 / 27.62 |
| tailnet: first Tailscale SSH | 38.6 / 38.8 / 39.6 | 28.85 / 29.92 / 30.02 |
| first good take_screenshot | 46.5 / 46.9 / 47.2 | 37.30 / 37.44 / 37.59 |

## Comparison with boot-baseline (old S95tailscaled, 2026-12-15)

The baseline figures are copied from boot-baseline's handoff report. It was
not committed to the repository. Its runs 2 and 3 used the same 1 s
overlapping probes as here; its run 1 used a coarser poller, so run 1's
reachability times are upper bounds. The baseline's syslog-derived
times are shown "+0.5" on this document's RTC anchor (see Method).

| milestone (min / median / max) | baseline, from k0 | this run, from k0 | baseline, from reboot | this run, from reboot |
|---|---|---|---|---|
| k0 after the reboot command | – | – | 9.1 / 9.4 / 10.2 | 8.9 / 9.6 / 9.7 |
| kernel up | 0.84 / 0.85 / 0.85 | 0.85 / 0.85 / 0.85 | 9.9 / 10.2 / 11.0 | 9.7 / 10.4 / 10.6 |
| AIC8800 first line | 5.27 / 5.31 / 5.33 | 5.28 / 5.29 / 5.30 | 14.4 / 14.7 / 15.5 | 14.2 / 14.9 / 15.0 |
| AIC8800 last line | 11.49 / 12.19 / 12.34 | 11.31 / 11.35 / 11.81 | 20.6 / 21.7 / 22.4 | 20.2 / 21.1 / 21.4 |
| wpa_supplicant start | 8.13 / 8.15 / 8.19 | 8.12 / 8.14 / 8.14 | 17.2 / 17.5 / 18.4 | 17.0 / 17.7 / 17.9 |
| wifi associated | 10.24 / 10.24 / 10.29 | 10.21 / 10.24 / 10.32 | 19.3 / 19.6 / 20.5 | 19.1 / 19.9 / 19.9 |
| tailscaled start | 9.03 / 9.04 / 9.08 | 9.03 / 9.04 / 9.04 | 18.1 / 18.4 / 19.3 | 17.9 / 18.6 / 18.8 |
| tailvision listening | 10.92 / 10.92 / 10.94 (≈11.4 on this anchor) | 11.39 / 11.40 / 11.40 | 20.0 / 20.3 / 21.1 | 20.3 / 21.0 / 21.1 |
| tailscaled first log line | not in syslog (`-b`) | 12.45 / 12.45 / 12.46 | – | 21.3 / 22.0 / 22.2 |
| ntpd: tailscale0 100.x | 15.94 / 29.94 / 29.95 (≈16.4 / 30.4 / 30.4) | 19.45 / 20.45 / 20.46 | 25.0 / 39.3 / 40.1 | 29.2 / 29.3 / 30.0 |
| tailnet: first ssh | 20.91 / 32.11 / 40.47 | 28.85 / 29.92 / 30.02 | 30.0 / 42.3 / 49.9 | 38.6 / 38.8 / 39.6 |
| tailnet: first MCP | 24.19 / 31.69 / 37.59 | 24.16 / 24.74 / 27.62 | 33.3 / 41.9 / 47.0 | 33.6 / 33.8 / 37.4 |
| first good take_screenshot | 34.58 / 44.77 / 53.90 | 37.30 / 37.44 / 37.59 | 43.7 / 55.0 / 63.3 | 46.5 / 46.9 / 47.2 |
| take_screenshot call | 9.8–15.6 s, capture_ms ≈ 4400 | 9.0–12.8 s, capture_ms ≈ 2030–2120 | | |

Reading:

- **Up to tailvision listening, nothing changed.** Kernel, Wi-Fi driver,
  association, S95/S96 start and tailvision listening match the baseline
  within 0.1 s once the anchor difference is removed. Neither the FIFO nor
  the extra `logger` process delays S96: S96 starts 40 ms after S95, as
  before.
- **The shutdown is not slower.** The `reboot`-to-k0 time is 8.9–9.7 s
  against 9.1–10.2 s. The new `stop` waits up to 20 s for `logger` to exit;
  that wait did not show.
- **The Tailscale part.**
  - Baseline: tailscale0 got its 100.x address at 16.4 or 30.4 s.
  - This run: 19.5–20.5 s.
  - tailscaled's own lines now show the path. Go start-up takes 3.4 s. Then
    either a cached netmap gives `Running` within 2 s, or a full control
    round (Login → key → RegisterReq → netmap) gives it after about 8 s.
  - ntpd's "Listen normally on tailscale0" is a lagging indicator (it
    rescans interfaces periodically). In runs 1 and 3 it came 6 s after
    `Running`, so the baseline's ntpd times overstate when Tailscale was up.
- **Reachability and the screenshot were tighter here** (MCP 24–28 s from
  k0, screenshot 37.3–37.6 s) than in the baseline (24–38 s and 35–54 s).
  With three runs per side this does not show an effect of the script.
  - The baseline's slow tail (tailscale0 at 30 s in two runs) cannot be
    explained after the fact: it has no tailscaled lines.
  - The take_screenshot call is shorter here, mainly because capture_ms
    halved (about 2.0 s against about 4.4 s). The capture helper on the unit
    is not part of this plan.

## Raw evidence (abridged)

Install and restart (18:22:44 UTC):

```
cc356e5a6920d832539d75a0f8b42070  S95tailscaled
16fd70ad297a049039c96de560f9393d  S95tailscaled.orig
/root/restart.log: 18:22:44. / rc=0 / 18:22:45.
pidfile=1718 loggerpid=1717
 1717 root     logger -t tailscaled
 1718 root     /usr/sbin/tailscaled --state=/var/lib/tailscale/tailscaled.state --socket=/var/run/tailscale/tailscaled.sock --port=41641
prw-r--r--    1 root     root     0 Dec 19 18:23 tailscaled.log.fifo
grep -c tailscaled /var/log/messages -> 135
Dec 19 18:22:45 tailvision-01 user.notice tailscaled: TPM: error opening: stat /dev/tpmrm0: no such file or directory
Dec 19 18:22:45 tailvision-01 user.notice tailscaled: 2026/12/19 18:22:45 Program starting: v1.104.1-t7f4efe814-g8da26756c, Go 1.27.1: …
Dec 19 18:22:52 tailvision-01 user.notice tailscaled: 2026/12/19 18:22:52 Switching ipn state Starting -> Running (WantRunning=true, nm=true)
```

Run 2 (the boot without a netmap cache), `/var/log/messages`, host name
removed:

```
Jan  1 00:00:02 kern.info kernel: [    0.848917] Freeing unused kernel memory: 172K
Dec 19 18:27:19 kern.notice kernel: [    2.448831] cvi_rtc 5026000.rtc: time read as 1797704839. 12/19/2026 18:27:19
Dec 19 18:27:22 kern.warn kernel: [    5.287223] aicbsp_init
Dec 19 18:27:26 kern.warn kernel: [    9.696406] rwnx_send_sm_connect_req drv_vif_index:0 connect to ORBI47(6) channel:5200 auth_type:0
Dec 19 18:27:27 kern.warn kernel: [   10.208658] AICWFDBG(LOGINFO) rwnx_rx_sm_connect_ind cfg80211_connect_result pass, rwnx_vif->drv_conn_state:3
Dec 19 18:27:27 kern.info kernel: [   10.343043] IPv6: ADDRCONF(NETDEV_CHANGE): wlan0: link becomes ready
Dec 19 18:27:27 kern.info kernel: [   10.865625] dwc2 4340000.usb: bound driver configfs-gadget
Dec 19 18:27:27 user.notice tailvision: 2026-12-19T18:27:27.942328Z  INFO tailvision: listening bind=[::]:80 device=/dev/video0 state=/var/lib/tailvision
Dec 19 18:27:28 kern.warn kernel: [   11.347289] AICWFDBG(LOGINFO) paired=fac04, should=fac04      (last AIC line)
Dec 19 18:27:29 tailscaled: TPM: error opening: stat /dev/tpmrm0: no such file or directory
Dec 19 18:27:29 tailscaled: 2026/12/19 18:27:29 Program starting: v1.104.1-t7f4efe814-g8da26756c, Go 1.27.1: …
Dec 19 18:27:30 tailscaled: 2026/12/19 18:27:30 load netmap from cache: netmap cache is not available
Dec 19 18:27:30 tailscaled: 2026/12/19 18:27:30 control: client.Login(0)
Dec 19 18:27:31 tailscaled: 2026/12/19 18:27:31 control: control server key from https://controlplane.tailscale.com: ts2021=[fSeS+], legacy=[nlFWp]
Dec 19 18:27:32 tailscaled: 2026/12/19 18:27:32 control: RegisterReq: got response; nodeKeyExpired=false, machineAuthorized=true; authURL=false
Dec 19 18:27:33 tailscaled: 2026/12/19 18:27:33 control: netmap: got new dial plan from control
Dec 19 18:27:33 tailscaled: 2026/12/19 18:27:33 Switching ipn state NoState -> Starting (WantRunning=true, nm=true)
Dec 19 18:27:33 daemon.info ntpd[382]: Listen normally on 4 wlan0 192.168.1.132:123
Dec 19 18:27:34 tailscaled: 2026/12/19 18:27:34 peerapi: serving on http://100.92.89.19:43269
Dec 19 18:27:36 daemon.info ntpd[382]: Listen normally on 8 tailscale0 100.92.89.19:123
Dec 19 18:27:37 tailscaled: 2026/12/19 18:27:37 updating netmap in disk cache
Dec 19 18:27:37 tailscaled: 2026/12/19 18:27:37 Switching ipn state Starting -> Running (WantRunning=true, nm=true)
Dec 19 18:27:37 tailscaled: 2026/12/19 18:27:37 magicsock: derp-7 connected; connGen=1
Dec 19 18:27:43 user.notice tailvision: 2026-12-19T18:27:43.829499Z  INFO rmcp::…::session::local: create new session …
Dec 19 18:27:53 user.notice tailvision: 2026-12-19T18:27:53.722255Z  INFO tailvision::pipeline: screenshot capture_ms=2032 decode_ms=753 detect_ms=4675 warp_encode_ms=284 source=Auto
```

Run 1 and run 3 (the boots with a cached netmap); run 3 shown:

```
Dec 19 18:28:34 tailscaled: 2026/12/19 18:28:34 Start: loaded netmap from disk cache; 0 peers
Dec 19 18:28:34 tailscaled: 2026/12/19 18:28:34 Switching ipn state NoState -> Starting (WantRunning=true, nm=true)
Dec 19 18:28:35 tailscaled: 2026/12/19 18:28:35 magicsock: derp-7 connected; connGen=1
Dec 19 18:28:35 tailscaled: 2026/12/19 18:28:35 Switching ipn state Starting -> Running (WantRunning=true, nm=true)
Dec 19 18:28:38 tailscaled: 2026/12/19 18:28:38 control: netmap: got new dial plan from control
Dec 19 18:28:39 tailscaled: 2026/12/19 18:28:39 updating netmap in disk cache
```

Process start times (`pid start_ticks`), the same in every run within 1–2
ticks:

```
run 1: syslogd 198 222 | wpa_supplicant 357 814 | logger -t tailscaled 406 904 | tailscaled 407 904 | S96 shell 413 908 | tailvision 415 909
run 2: syslogd 198 221 | wpa_supplicant 812 | logger 406 903 | tailscaled 407 903 | S96 413 907 | tailvision 907
run 3: syslogd 198 221 | wpa_supplicant 814 | logger 406 904 | tailscaled 407 904 | S96 413 908 | tailvision 909
---PIDFILE 407 <be-child pid> 407     (pidfile, then `pidof tailscaled`, in every run)
```

Probe results (seconds from the reboot command):

```
run 1: last answer of the old boot 1.8; first new-boot MCP OK 33.6 (started 30.3); first ssh command at unit uptime 29.92; screenshot 34.4 -> 46.5 OK JPEG(658, 343)
run 2: 2.6; MCP OK 37.4; ssh at uptime 28.85; screenshot 38.2 -> 47.2 OK
run 3: 2.5; MCP OK 33.8; ssh at uptime 30.02; screenshot 34.1 -> 46.9 OK
```

Clock anchors (unit-clock k0, epoch seconds):

```
run 1: RTC 1797704661.54  tick 1797704661.58 (+0.04)  gadget stamp 1797704662.05 (+0.51)
run 2: RTC 1797704836.55  tick 1797704836.63 (+0.08)  gadget stamp 1797704837.06 (+0.51)
run 3: RTC 1797704900.55  tick 1797704900.08 (-0.47)  gadget stamp 1797704901.06 (+0.51)
```

## Notes for the planner

- **The netmap disk cache alternates between boots.**
  - A boot loads `netmap from disk cache; 0 peers` only if the previous
    boot logged `updating netmap in disk cache`. Run 1 loaded it (written by
    the restart) and wrote nothing; run 2 found none and wrote it; run 3
    loaded it and wrote it again.
  - The cache gives `Running` and DERP 6 s earlier (14.5 s from k0 against
    20.5 s) and MCP reachable about 3 s earlier. Even so, the real netmap
    still comes from control at 16.5–17.5 s.
  - `/var/lib/tailscale/profile-data/79ba/netmap-cache/` was empty after
    run 1's boot. Why tailscaled empties or does not rewrite it is upstream
    Tailscale behaviour; not investigated.
- **The tailscaled lines add to the syslog pressure.**
  - By collection time (about 55 s), each boot had 220–234 `tailscaled:`
    lines, 35–38 KB.
  - Together with the AIC8800 flood (about 122 KB), the boot's syslog was
    already 214 KB, past BusyBox's 200 KB rotation, so part of each boot was
    in `messages.0` within a minute.
  - Every Tailscale SSH session also logs about 5 lines (`handling new SSH
    connection`, `access granted`, `starting non-pty command`,
    `Session complete`).
  - A later boot timeline must read `messages.0` too, or collect sooner. The
    AIC part is #488's; the tailscaled part could be cut with
    `--verbose=-1` or a logger priority filter, if wanted (not this item's
    to change).
- **The baseline's clock anchor is 0.5 s late.** tailvision's
  `USB gadget bound` stamp comes a fixed 0.506 s after the kernel's
  `dwc2 … bound driver` line. The RTC line (`cvi_rtc … time read as N`) is
  the better anchor for userspace syslog times on this image. A future
  revision of docs/lichee-unit-compare.md section 3 could note this. That
  document is not this item's.
- **The unit clock moved −0.47 s mid-boot in run 3** (after about 38 s, before
  about 48 s), with no ntpd line. Unexplained. It does not affect the figures
  here, but `date`-based measurements on this unit can jump by half a second
  in the first minute.
- **ntpd only notices tailscale0 late** (5–6 s after `Running`), so ntpd
  lines are a poor stand-in for "Tailscale up". tailscaled's own
  `Switching ipn state … -> Running` is better.
- **`/shot.jpg` still cannot be timed from a task machine.** connected's
  forward exposes only `/mcp`, and `…/shot.jpg` gives 404. Timing it needs a
  tailnet host, or a forward of that path.
- **Tailscale SSH answered 1–6 s after MCP**, at 28.9–30.0 s from k0 in all
  runs, whether or not the netmap was cached. The connected-side path or
  Tailscale SSH policy may come later than plain TCP; not investigated.
