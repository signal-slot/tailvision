# LicheeRV Nano: boot timeline of tailvision-01 with tailscaled logging to syslog

Plan #523, item boot-timeline. Board session 2026-12-20 00:57–01:03 UTC.
The plan had two board sessions before this one:

- **boot-baseline (2026-12-15)** timed three reboots with the old
  `S95tailscaled` (`start-stop-daemon -b`, so tailscaled's output was
  discarded).
- **An earlier run of this item (2026-12-19)** produced a version of this
  document whose pull request was closed. It was closed because unrelated
  host tests failed, not because of its board results. Its figures are kept
  below as a second reference.

This session installs the merged `deploy/lichee/S95tailscaled` (commit
1c85923: tailscaled → FIFO → `logger -t tailscaled`) again and times three
new reboots. All the per-run figures below come from this session.

**"Power-on" here means a soft `reboot` over ssh.** No power-cycle device
exists for this unit, so a cold power-on was not measured. Every "from
reboot" figure is measured from the moment this task machine sent the
`reboot` command.

## Summary

- **The new script works on the unit.**
  - In every boot the pidfile names tailscaled itself
    (`/var/run/tailscaled.pid` = 407, 407, 405). `pidof tailscaled` lists
    that PID plus only Tailscale SSH `be-child` helpers.
  - `logger -t tailscaled` runs as its own process (PID 406, 406, 404).
  - syslog held 278, 237 and 250 `tailscaled:` lines per boot by collection
    time, about 50 s after the reboot command.
  - The `restart` before the runs stopped the running daemon (PID 407 → 921)
    and came back in 2 s. Each `reboot`'s shutdown also stopped it, and the
    old boot's last answer came 2.6–3.7 s after the reboot command.
- **Everything up to "tailvision listening" repeats the earlier sessions
  within about 0.1 s.** The unit is listening at 11.40–11.45 s from kernel
  start (k0).
- **tailscaled's first log line comes 3.4 s after its process starts.** The
  process starts at 9.01–9.05 s from k0 and the first line is at
  [12.45, 13.45) s. That is Go start-up on the SG2002. After that:
  - **with a cached netmap (run 2):** `Running` and home DERP 2 s after the
    first line (14.45 s from k0);
  - **without one (runs 1 and 3):** `Running` 5–8 s after it (17.45 and
    20.45 s), because the netmap must first come from control
    (Login → control key → RegisterReq → netmap).
- **Tailnet reachable from this machine** (first successful probe):
  - MCP `initialize`: 31.5–38.4 s from reboot. On the unit's clock the
    first MCP session was opened 21.3–28.0 s from k0.
  - Tailscale SSH: 35.8–40.3 s from reboot, running at unit uptime
    25.0–29.4 s.
- **First good `take_screenshot`:** 44.1–47.8 s from reboot. The unit
  finished it 33.1–37.3 s from k0.
- **First good `/shot.jpg`** (only tried after the screenshot, over ssh on
  the unit's loopback; see Method): 47.5–50.7 s from reboot, at unit uptime
  36.9–39.9 s. This is an upper bound.

## What was run on the board, and what was not

Run on tailvision-01 as `root`, over Tailscale SSH through connected's
forward:

1. `md5sum` showed that the unit already had the merged script installed
   (md5 `cc356e5a6920d832539d75a0f8b42070`, the same as the repository's
   `deploy/lichee/S95tailscaled`). It also had
   `/etc/init.d/S95tailscaled.orig` (md5
   `16fd70ad297a049039c96de560f9393d`, the old script), both left by the
   2026-12-19 run of this item.
   - The `.orig` was **kept, not overwritten**.
   - The repository's script was copied again with `scp` to
     `S95tailscaled.new`, then `chmod 755` and `mv` over
     `/etc/init.d/S95tailscaled`.
2. `/etc/init.d/S95tailscaled restart` once, at 00:58:00 UTC. It ran
   detached under `setsid`, because the ssh session itself goes through
   tailscaled, and it returned rc=0 at 00:58:02.
   - 25 s later: the pidfile held 921, `pidof tailscaled` printed
     `1033 921` (1033 = the ssh session's `be-child`), and
     `logger -t tailscaled` ran as PID 920.
   - The FIFO `/var/run/tailscale/tailscaled.log.fifo` existed.
   - `/var/log/messages` had `tailscaled: … Program starting` at 00:58:02
     and `Switching ipn state Starting -> Running` at 00:58:07.
3. Three reboots, each with `logger -t bootprobe 'reboot N'; sync` and then
   `reboot`, at 01:00:09.45, 01:01:08.91 and 01:02:04.90 UTC (this machine's
   clock).
   - One earlier reboot, at 00:58:50, was discarded. Its `/shot.jpg` probe
     was refused with 401 because it had no access key. The probe was fixed
     and all three runs were done again.
   - The unit therefore rebooted 4 times in this session.
4. Read-only collection after each boot:
   - `cat /proc/uptime`, `date`, `dmesg`, `/var/log/messages.0` and
     `/var/log/messages`;
   - `/proc/<pid>/stat` (start ticks) and `cmdline` of syslogd, klogd,
     wpa_supplicant, ntpd, tailscaled, both `logger -t` processes, sshd, the
     S96 shell and tailvision;
   - the pidfile and `pidof tailscaled`, `md5sum /etc/init.d/S95tailscaled*`,
     `tailscale status`, a listing of the netmap-cache directory, and a
     busy-loop on `date +%s` that reads `/proc/uptime` at a unit-clock second
     boundary.
5. From this machine, through connected's forwards:
   - 1 s overlapping ssh probes (`cut -d' ' -f1 /proc/uptime`) and MCP
     `initialize` probes;
   - one MCP `take_screenshot` per boot, as soon as MCP answered;
   - then one `/shot.jpg` per boot, fetched over ssh **on the unit**:
     `wget http://127.0.0.1/shot.jpg?key=…`. The access key was read from
     `/var/lib/tailvision/config.json` inside that same shell command. It
     never left the unit and was not printed.

Not run:

- No cold power-on (there is no power-cycle device).
- No `/shot.jpg` fetched directly from this machine. connected's forward of
  the unit offers only `/mcp`, and `GET …/turn-devices/tailvision-01/shot.jpg`
  returns 404. Because of that, `/shot.jpg` was timed only on the unit's
  loopback and only after the MCP screenshot. That time is an upper bound
  for "first good `/shot.jpg`", not when it first became possible.
- The serial console `tailvision-01-console` was not leased or used.
- Nothing else was changed on the unit: no tailvision binary, cvi-still or
  other init script, and no SD card reflash. tailvision-02 and
  tailvision-am62p were not used.
- The `bootprobe` markers do not survive a reboot. `/var/log` is a link to
  `/tmp`, which is RAM, as in the earlier sessions.

**State left on the unit** (checked at 01:03:09 UTC, up 0 min after run 3):

- `/etc/init.d/S95tailscaled` is the new script (md5 `cc356e5a…`).
- `/etc/init.d/S95tailscaled.orig` is the old one (md5 `16fd70ad…`).
- The pidfile holds 405, which is tailscaled (`pidof`: `1196 405`; 1196 is
  the ssh `be-child`).
- `tailscale status` shows `100.92.89.19 tailvision-01 … linux`.

The new script stays installed because its change (s95-syslog, commit
1c85923) has been merged. It did not misbehave, so the `.orig` was not
restored.

## Method

**Milestones.** These are the seven the plan asks for, with the same
definitions as boot-baseline:

| milestone | taken from |
|---|---|
| kernel up | kernel line `Freeing unused kernel memory` (userspace starts) |
| AIC8800 module load | first (`aicbsp_init`) and last AIC/rwnx kernel line (S25wifimod) |
| wpa_supplicant association | kernel `rwnx_rx_sm_connect_ind cfg80211_connect_result pass`. wpa_supplicant runs `-B` without `-s`, so it logs nothing itself. Also shown: its process start, the connect request, and `wlan0: link becomes ready`. |
| tailscaled's first log line | first `tailscaled:` line in syslog (`TPM: error opening …`, then `Program starting`, in the same second) |
| tailnet reachable | first successful probe from this machine: MCP `initialize`, and Tailscale SSH. The unit's view: tailvision's first `create new session`, ntpd `Listen normally on … tailscale0 100.x`, and tailscaled `Switching ipn state … -> Running`. |
| S96tailvision started | start time of the S96 supervisor shell and of tailvision. Also `listening bind=[::]:80`. |
| first good screenshot | end of the first MCP `take_screenshot` whose image decodes (PIL), plus the unit's `pipeline: screenshot` line. Also the `/shot.jpg` described above. |

**Unit log times to kernel time (k0 = kernel t=0).** This follows
[docs/lichee-unit-compare.md](lichee-unit-compare.md) section 3: anchor the
unit's wall clock to a line that carries both a kernel stamp and a wall
time. As in the 2026-12-19 run, the anchor is the RTC line, not the gadget
line.

The unit has no network time at boot. The `cvi_rtc` driver sets the system
clock to a whole RTC second at about 2.45 s of kernel time, for example
`[2.445403] cvi_rtc 5026000.rtc: time read as 1797728422` in run 1. From
then on the unit clock is that second plus elapsed uptime. So
**unit-clock k0 = RTC second − kernel time of that line**, exact to a few
ms:

| run | RTC line | unit-clock k0 (UTC) |
|---|---|---|
| run 1 | `[2.445403] … time read as 1797728422` | 01:00:19.555 |
| run 2 | `[2.451469] … time read as 1797728482` | 01:01:19.549 |
| run 3 | `[2.445553] … time read as 1797728538` | 01:02:15.554 |

With that anchor:

- Kernel lines carry their own `[k]` time. dmesg's ring buffer had already
  lost the early lines to the AIC8800 flood, so the early kernel lines come
  from syslog, which keeps the `[k]` stamp.
- Process starts come from `/proc/<pid>/stat` field 22 / 100. `getconf` is
  missing on the unit, so 100 ticks/s is assumed, as in the earlier
  sessions.
- Userspace syslog lines have 1 s resolution: time = syslog second −
  unit-clock k0, with the true value in [x, x+1). tailscaled's own stamps
  are also whole seconds.
- tailvision's lines carry µs stamps.

Cross-check: tailvision's `USB gadget bound` stamp again came 0.507 s, 0.505
s and 0.506 s after the RTC-anchored kernel time of
`dwc2 … bound driver configfs-gadget`. That is the same fixed delay found on
2026-12-19, so the anchor is consistent. The baseline's anchor was this
gadget stamp, which makes its syslog-derived times about 0.5 s early. The
comparison table corrects for this.

The `date +%s` tick check after collection disagreed with the RTC anchor by
+0.33, −0.29 and −0.17 s. Each step of that busy loop forks `date` on a
still-loaded unit (load average 2–3), so it is too coarse to tell. The RTC
anchor was kept.

**k0 on this machine's clock ("from reboot").** The unit clock is truncated
to a whole RTC second at every boot, so its offset from this machine's clock
changes by up to 1 s from boot to boot. It cannot be assumed to be zero.
Three bounds pin it per run:

- Every new-boot ssh probe gives the unit's uptime between that probe's
  start and its end on this machine's clock.
- tailvision's first `create new session` stamp cannot be later than this
  machine's first MCP reply, and its `pipeline: screenshot` stamp cannot be
  later than the screenshot reply.
- The screenshot request reached the unit no later than its own
  `capture+decode+detect+warp` time before that stamp.

The resulting k0 offsets from the reboot command are:

| run | k0 offset from the reboot command |
|---|---|
| run 1 | 9.99 ± 0.47 s |
| run 2 | 10.01 ± 0.37 s |
| run 3 | 9.0 ± 1.2 s |

This is looser than the ±0.3 s of the earlier sessions, which used the
midpoint of one quick ssh call. Because of that, **"from k0" is the exact
axis** for the unit's own events. The "from reboot" column is exact only for
events seen by this machine (MCP, ssh, screenshot replies). For the unit's
events it is the k0 offset plus the from-k0 time, and it carries that
offset's ±.

**Probes** (this task machine is not on the tailnet; it reaches the unit
through connected's forwards of ssh and `/mcp`):

- From the reboot command on, a new ssh probe (`ConnectTimeout=6`,
  `timeout 7`) and a new MCP `initialize` probe (5 s timeout) were started
  every 1 s, overlapping.
- A success counts only if its probe started more than 15 s after the
  reboot command. The old boot's last answers came 3.7, 2.6 and 2.6 s after
  the command.
- When MCP first answered, one `take_screenshot` (default arguments) was
  started and its image was decoded with PIL. All three were JPEGs (1575×562,
  1570×552, 1574×557). The camera is not aimed at a screen, so "good" means
  a valid image.
- Next came the loopback `/shot.jpg`, a 2304×1296 JPEG of about 450 KB each
  time. It was timed by the unit's uptime before and after the `wget`.
- Logs were collected right after, about 50 s after the reboot command. Even
  so, every boot's syslog had already rotated once (`messages.0` plus
  `messages`, 215–223 KB together), so both files were read.

## Per-run tables

"From reboot" is the k0 offset plus the from-k0 time, except where it is
marked "host", which was measured directly on this machine. Rows marked
"syslog, 1 s" lie in [x, x+1).

### run 1

Reboot command 01:00:09.45 UTC. k0 at +9.99 s (±0.47). No netmap cache
(`load netmap from cache: netmap cache is not available`).

| milestone | from k0 (s) | from reboot (s) | evidence |
|---|---|---|---|
| **kernel up** | 0.85 | 10.8 | `[0.850278] Freeing unused kernel memory` |
| syslogd start (S01) | 2.21 | 12.2 | /proc |
| **AIC8800 module load**: first / last line | 5.29 / 12.34 | 15.3 / 22.3 | kernel |
| wpa_supplicant start (S30wifi) | 8.13 | 18.1 | /proc |
| wifi connect request | 9.71 | 19.7 | kernel |
| **wpa_supplicant association** (connect_result pass) | 10.23 | 20.2 | kernel |
| wlan0 link ready | 10.36 | 20.4 | kernel |
| tailscaled + `logger -t tailscaled` start (S95) | 9.05 | 19.0 | /proc (PIDs 407, 406) |
| **tailscaled's first log line** | 12.45 | 22.4 | syslog, 1 s |
| tailscaled: no cache, client.Login | 13.45 | 23.4 | syslog, 1 s |
| tailscaled: control key, RegisterReq answered | 15.45 | 25.4 | syslog, 1 s |
| tailscaled: netmap from control, NoState → Starting | 16.45 | 26.4 | syslog, 1 s |
| tailscaled: peerapi on 100.92.89.19 | 17.45 | 27.4 | syslog, 1 s |
| tailscaled: Starting → Running, home DERP; ntpd: tailscale0 100.92.89.19 | 20.45 | 30.4 | syslog, 1 s |
| **tailnet reachable**: first MCP session on the unit / MCP initialize OK | 27.97 | 38.44 (host) | µs stamp / probe |
| tailnet reachable: Tailscale SSH command runs | 29.16 | 39.80 (host) | unit uptime / probe |
| **S96tailvision started**: S96 shell / tailvision | 9.09 / 9.09 | 19.1 / 19.1 | /proc |
| tailvision listening [::]:80 | 11.45 | 21.4 | µs stamp |
| **first good take_screenshot** (call 39.02 → 47.80 host) | 37.25 | 47.80 (host) | unit `pipeline: screenshot` / probe, JPEG 1575×562 |
| `/shot.jpg` on loopback (after the screenshot) | 39.93 | 50.66 (host) | unit uptime / probe, JPEG 2304×1296 |

The unit logged `capture_ms=2227 decode_ms=1029 detect_ms=3233 warp_encode_ms=1265`.

### run 2

Reboot command 01:01:08.91 UTC. k0 at +10.01 s (±0.37). The netmap disk
cache was loaded (`Start: loaded netmap from disk cache; 0 peers`).

| milestone | from k0 (s) | from reboot (s) | evidence |
|---|---|---|---|
| **kernel up** | 0.85 | 10.9 | `[0.850313] Freeing unused kernel memory` |
| syslogd start (S01) | 2.21 | 12.2 | /proc |
| **AIC8800 module load**: first / last line | 5.29 / 12.02 | 15.3 / 22.0 | kernel |
| wpa_supplicant start | 8.14 | 18.2 | /proc |
| wifi connect request | 9.71 | 19.7 | kernel |
| **wpa_supplicant association** | 10.23 | 20.2 | kernel |
| wlan0 link ready | 10.37 | 20.4 | kernel |
| tailscaled + logger start (S95) | 9.05 | 19.1 | /proc (407, 406) |
| **tailscaled's first log line** | 12.45 | 22.5 | syslog, 1 s |
| tailscaled: netmap from disk cache, NoState → Starting | 13.45 | 23.5 | syslog, 1 s |
| tailscaled: home DERP, peerapi, client.Login, Starting → Running | 14.45 | 24.5 | syslog, 1 s |
| tailscaled: control key, RegisterReq answered | 16.45 | 26.5 | syslog, 1 s |
| tailscaled: netmap from control; ntpd: tailscale0 100.92.89.19 | 17.45 | 27.5 | syslog, 1 s |
| **tailnet reachable**: first MCP session on the unit / MCP initialize OK | 23.55 | 34.18 (host) | µs stamp / probe |
| tailnet reachable: Tailscale SSH command runs | 25.04 | 35.75 (host) | unit uptime / probe |
| **S96tailvision started**: S96 shell / tailvision | 9.08 / 9.08 | 19.1 / 19.1 | /proc |
| tailvision listening | 11.41 | 21.4 | µs stamp |
| **first good take_screenshot** (call 35.01 → 44.05 host) | 33.05 | 44.05 (host) | unit `pipeline: screenshot` / probe, JPEG 1570×552 |
| `/shot.jpg` on loopback (after the screenshot) | 36.85 | 47.53 (host) | unit uptime / probe |

The unit logged `capture_ms=2429 decode_ms=704 detect_ms=3224 warp_encode_ms=1320`.

### run 3

Reboot command 01:02:04.90 UTC, 56 s after run 2's, once run 2's boot and
collection had finished. k0 at +9.0 s (±1.2). No netmap cache.

| milestone | from k0 (s) | from reboot (s) | evidence |
|---|---|---|---|
| **kernel up** | 0.84 | 9.9 | `[0.840542] Freeing unused kernel memory` |
| syslogd start (S01) | 2.21 | 11.2 | /proc |
| **AIC8800 module load**: first / last line | 5.27 / 11.62 | 14.3 / 20.6 | kernel |
| wpa_supplicant start | 8.11 | 17.1 | /proc |
| wifi connect request | 9.70 | 18.7 | kernel |
| **wpa_supplicant association** | 10.22 | 19.2 | kernel |
| wlan0 link ready | 10.36 | 19.4 | kernel |
| tailscaled + logger start (S95) | 9.01 | 18.0 | /proc (405, 404) |
| **tailscaled's first log line** | 12.45 | 21.5 | syslog, 1 s |
| tailscaled: no cache, client.Login | 13.45 | 22.5 | syslog, 1 s |
| tailscaled: control key, RegisterReq sent | 14.45 | 23.5 | syslog, 1 s |
| tailscaled: RegisterReq answered | 15.45 | 24.5 | syslog, 1 s |
| tailscaled: netmap from control, NoState → Starting | 16.45 | 25.5 | syslog, 1 s |
| tailscaled: peerapi, Starting → Running, home DERP | 17.45 | 26.5 | syslog, 1 s |
| ntpd: tailscale0 100.92.89.19 | 19.45 | 28.5 | syslog, 1 s |
| **tailnet reachable**: first MCP session on the unit / MCP initialize OK | 21.28 | 31.47 (host) | µs stamp / probe |
| tailnet reachable: Tailscale SSH command runs | 29.43 | 40.28 (host) | unit uptime / probe |
| **S96tailvision started**: S96 shell / tailvision | 9.05 / 9.05 | 18.1 / 18.1 | /proc |
| tailvision listening | 11.40 | 20.4 | µs stamp |
| **first good take_screenshot** (call 32.01 → 46.04 host) | 34.94 | 46.04 (host) | unit `pipeline: screenshot` / probe, JPEG 1574×557 |
| `/shot.jpg` on loopback (after the screenshot) | 37.99 | 48.85 (host) | unit uptime / probe |

The unit logged `capture_ms=2076 decode_ms=1444 detect_ms=5434 warp_encode_ms=1475`.

### Min / median / max over runs 1–3

| milestone | from k0 (s) | from reboot (s) |
|---|---|---|
| k0 after the reboot command | – | 9.0 / 10.0 / 10.0 (±0.4–1.2) |
| kernel up | 0.84 / 0.85 / 0.85 | 9.9 / 10.8 / 10.9 |
| AIC8800 first line | 5.27 / 5.29 / 5.29 | 14.3 / 15.3 / 15.3 |
| AIC8800 last line | 11.62 / 12.02 / 12.34 | 20.6 / 22.0 / 22.3 |
| wpa_supplicant start | 8.11 / 8.13 / 8.14 | 17.1 / 18.1 / 18.2 |
| wifi associated | 10.22 / 10.23 / 10.23 | 19.2 / 20.2 / 20.2 |
| tailscaled start | 9.01 / 9.05 / 9.05 | 18.0 / 19.0 / 19.1 |
| S96 / tailvision start | 9.05 / 9.08 / 9.09 | 18.1 / 19.1 / 19.1 |
| tailvision listening | 11.40 / 11.41 / 11.45 | 20.4 / 21.4 / 21.4 |
| tailscaled first log line (+0–1 s) | 12.45 / 12.45 / 12.45 | 21.5 / 22.4 / 22.5 |
| tailscaled → Running (+0–1 s) | 14.45 / 17.45 / 20.45 | 24.5 / 26.5 / 30.4 |
| ntpd: tailscale0 100.x (+0–1 s) | 17.45 / 19.45 / 20.45 | 27.5 / 28.5 / 30.4 |
| tailnet: first MCP (unit session / host reply) | 21.28 / 23.55 / 27.97 | 31.47 / 34.18 / 38.44 |
| tailnet: first Tailscale SSH (unit uptime / host) | 25.04 / 29.16 / 29.43 | 35.75 / 39.80 / 40.28 |
| first good take_screenshot (unit stamp / host reply) | 33.05 / 34.94 / 37.25 | 44.05 / 46.04 / 47.80 |
| `/shot.jpg` on loopback, upper bound | 36.85 / 37.99 / 39.93 | 47.53 / 48.85 / 50.66 |

## Comparison with the earlier sessions

The boot-baseline figures (old `S95tailscaled`, 2026-12-15) were copied
from boot-baseline's handoff report; that report was never committed to
the repository. Its run 1 used a coarser poller, so its reachability times
are upper bounds. Its syslog-derived times are shown on this document's
RTC anchor (+0.5 s, see Method). The 2026-12-19 figures are from the closed
pull request's version of this document (commit 2189cf4), which used the
same script.

From k0, min / median / max:

| milestone | baseline, old script (12-15) | new script (12-19) | new script (this session) |
|---|---|---|---|
| kernel up | 0.84 / 0.85 / 0.85 | 0.85 / 0.85 / 0.85 | 0.84 / 0.85 / 0.85 |
| AIC8800 first line | 5.27 / 5.31 / 5.33 | 5.28 / 5.29 / 5.30 | 5.27 / 5.29 / 5.29 |
| AIC8800 last line | 11.49 / 12.19 / 12.34 | 11.31 / 11.35 / 11.81 | 11.62 / 12.02 / 12.34 |
| wpa_supplicant start | 8.13 / 8.15 / 8.19 | 8.12 / 8.14 / 8.14 | 8.11 / 8.13 / 8.14 |
| wifi associated | 10.24 / 10.24 / 10.29 | 10.21 / 10.24 / 10.32 | 10.22 / 10.23 / 10.23 |
| tailscaled start | 9.03 / 9.04 / 9.08 | 9.03 / 9.04 / 9.04 | 9.01 / 9.05 / 9.05 |
| tailvision listening | ≈11.4 (10.92 / 10.92 / 10.94 on the gadget anchor) | 11.39 / 11.40 / 11.40 | 11.40 / 11.41 / 11.45 |
| tailscaled first log line | not in syslog (`-b`) | 12.45 / 12.45 / 12.46 | 12.45 / 12.45 / 12.45 |
| tailscaled → Running | not in syslog | 14.45 / 14.46 / 20.45 | 14.45 / 17.45 / 20.45 |
| ntpd: tailscale0 100.x | ≈16.4 / 30.4 / 30.4 | 19.45 / 20.45 / 20.46 | 17.45 / 19.45 / 20.45 |
| tailnet: first ssh | 20.91 / 32.11 / 40.47 | 28.85 / 29.92 / 30.02 | 25.04 / 29.16 / 29.43 |
| first good take_screenshot | 34.58 / 44.77 / 53.90 | 37.30 / 37.44 / 37.59 | 33.05 / 34.94 / 37.25 |

From the reboot command, min / median / max:

| milestone | baseline (12-15) | 12-19 | this session |
|---|---|---|---|
| k0 after the reboot command | 9.1 / 9.4 / 10.2 | 8.9 / 9.6 / 9.7 | 9.0 / 10.0 / 10.0 (±0.4–1.2) |
| tailnet: first MCP | 33.3 / 41.9 / 47.0 | 33.6 / 33.8 / 37.4 | 31.5 / 34.2 / 38.4 |
| tailnet: first ssh | 30.0 / 42.3 / 49.9 | 38.6 / 38.8 / 39.6 | 35.8 / 39.8 / 40.3 |
| first good take_screenshot | 43.7 / 55.0 / 63.3 | 46.5 / 46.9 / 47.2 | 44.1 / 46.0 / 47.8 |

Reading:

- **Up to tailvision listening, nothing changed.** Kernel, Wi-Fi driver,
  association, S95/S96 start and tailvision listening agree across all
  three sessions within about 0.1 s, once the anchor difference is removed.
  The FIFO and the extra `logger` process do not delay S96, which starts
  0.03–0.04 s after S95, as before.
- **Shutdown is not slower.** The reboot-to-k0 time (9.0–10.0 s) is within
  the baseline's 9.1–10.2 s. The new `stop` waits for `logger` to exit, and
  that wait did not show.
- **The Tailscale part is now visible, and it is the variable part.**
  - Go start-up takes 3.4 s to the first log line.
  - With a netmap cache, tailscaled reaches `Running` within 2 s of that
    line.
  - Without a cache it takes 5–8 s, for a full control round trip.
  - ntpd's `Listen normally on tailscale0` lags tailscaled's `Running` by
    0–3 s here and 5–6 s on 12-19, so the baseline's ntpd-based times are a
    poor stand-in.
- **Reachability and the screenshot stay close to the 12-19 figures.** The
  12-19 runs were tighter than the baseline (screenshot 44–48 s from reboot,
  against 44–63 s), and this session's runs are tight in the same way. With
  three runs per session this is not evidence that the script made boots
  faster. The script only changes where tailscaled's output goes. The
  baseline's slow tail cannot be explained after the fact, because it has no
  tailscaled lines.

## Raw evidence (abridged)

Install and restart (00:58 UTC):

```
orig-exists-kept
cc356e5a6920d832539d75a0f8b42070  /etc/init.d/S95tailscaled
16fd70ad297a049039c96de560f9393d  /etc/init.d/S95tailscaled.orig
-rwxr-xr-x    1 root     root          3745 Dec 20 00:58 /etc/init.d/S95tailscaled
/root/restart.log: rc=0 / 00:58:02
pidfile=921
pidof=1033 921
  920 root     logger -t tailscaled
  921 root     /usr/sbin/tailscaled --state=/var/lib/tailscale/tailscaled.state --socket=/var/run/tailscale/tailscaled.sock --port=41641
prw-r--r--    1 root     root             0 Dec 20 00:58 tailscaled.log.fifo
Dec 20 00:58:02 tailvision-01 user.notice tailscaled: 2026/12/20 00:58:02 Program starting: v1.104.1-t7f4efe814-g8da26756c, Go 1.27.1: …
Dec 20 00:58:07 tailvision-01 user.notice tailscaled: 2026/12/20 00:58:07 Switching ipn state Starting -> Running (WantRunning=true, nm=true)
```

Run 1 (a boot without a netmap cache), `/var/log/messages*` with the host
name removed:

```
Jan  1 00:00:02 kern.info kernel: [    0.850278] Freeing unused kernel memory: 172K
Dec 20 01:00:22 kern.notice kernel: [    2.445403] cvi_rtc 5026000.rtc: time read as 1797728422. 12/20/2026 1:00:22
Dec 20 01:00:25 kern.warn kernel: [    5.287259] aicbsp_init
Dec 20 01:00:29 kern.warn kernel: [    9.714343] rwnx_send_sm_connect_req drv_vif_index:0 connect to ORBI47(6) channel:5200 auth_type:0
Dec 20 01:00:30 kern.warn kernel: [   10.227331] AICWFDBG(LOGINFO) rwnx_rx_sm_connect_ind cfg80211_connect_result pass, …
Dec 20 01:00:30 kern.info kernel: [   10.362672] IPv6: ADDRCONF(NETDEV_CHANGE): wlan0: link becomes ready
Dec 20 01:00:30 kern.info kernel: [   10.924026] dwc2 4340000.usb: bound driver configfs-gadget
Dec 20 01:00:30 user.notice tailvision: 2026-12-20T01:00:30.986179Z  INFO tailvision::gadget: USB gadget bound …
Dec 20 01:00:31 user.notice tailvision: 2026-12-20T01:00:31.003488Z  INFO tailvision: listening bind=[::]:80 device=/dev/video0 state=/var/lib/tailvision
Dec 20 01:00:32 tailscaled: TPM: error opening: stat /dev/tpmrm0: no such file or directory
Dec 20 01:00:32 tailscaled: 2026/12/20 01:00:32 Program starting: v1.104.1-t7f4efe814-g8da26756c, Go 1.27.1: …
Dec 20 01:00:33 tailscaled: 2026/12/20 01:00:33 load netmap from cache: netmap cache is not available
Dec 20 01:00:33 tailscaled: 2026/12/20 01:00:33 control: client.Login(0)
Dec 20 01:00:35 tailscaled: 2026/12/20 01:00:35 control: control server key from https://controlplane.tailscale.com: …
Dec 20 01:00:35 tailscaled: 2026/12/20 01:00:35 control: RegisterReq: got response; nodeKeyExpired=false, machineAuthorized=true; authURL=false
Dec 20 01:00:36 tailscaled: 2026/12/20 01:00:36 control: netmap: got new dial plan from control
Dec 20 01:00:36 tailscaled: 2026/12/20 01:00:36 Switching ipn state NoState -> Starting (WantRunning=true, nm=true)
Dec 20 01:00:37 tailscaled: 2026/12/20 01:00:37 peerapi: serving on http://100.92.89.19:43269
Dec 20 01:00:40 tailscaled: 2026/12/20 01:00:40 updating netmap in disk cache
Dec 20 01:00:40 tailscaled: 2026/12/20 01:00:40 Switching ipn state Starting -> Running (WantRunning=true, nm=true)
Dec 20 01:00:40 tailscaled: 2026/12/20 01:00:40 magicsock: derp-7 connected; connGen=1
Dec 20 01:00:40 daemon.info ntpd[382]: Listen normally on 8 tailscale0 100.92.89.19:123
Dec 20 01:00:47 user.notice tailvision: 2026-12-20T01:00:47.528422Z  INFO rmcp::…::session::local: create new session …
Dec 20 01:00:56 user.notice tailvision: 2026-12-20T01:00:56.807963Z  INFO tailvision::pipeline: screenshot capture_ms=2227 decode_ms=1029 detect_ms=3233 warp_encode_ms=1265 source=Auto
```

Run 2 (the boot with a cached netmap):

```
Dec 20 01:01:32 tailscaled: 2026/12/20 01:01:32 Program starting: …
Dec 20 01:01:33 tailscaled: 2026/12/20 01:01:33 Start: loaded netmap from disk cache; 0 peers
Dec 20 01:01:33 tailscaled: 2026/12/20 01:01:33 Switching ipn state NoState -> Starting (WantRunning=true, nm=true)
Dec 20 01:01:34 tailscaled: 2026/12/20 01:01:34 magicsock: derp-7 connected; connGen=1
Dec 20 01:01:34 tailscaled: 2026/12/20 01:01:34 control: client.Login(0)
Dec 20 01:01:34 tailscaled: 2026/12/20 01:01:34 Switching ipn state Starting -> Running (WantRunning=true, nm=true)
Dec 20 01:01:36 tailscaled: 2026/12/20 01:01:36 control: RegisterReq: got response; nodeKeyExpired=false, machineAuthorized=true; authURL=false
Dec 20 01:01:37 tailscaled: 2026/12/20 01:01:37 control: netmap: got new dial plan from control
Dec 20 01:01:37 daemon.info ntpd[382]: Listen normally on 5 tailscale0 100.92.89.19:123
(no "updating netmap in disk cache" in this boot)
```

Process start times (`name pid start_ticks`) and the pidfile check:

```
run 1: syslogd 198 221 | wpa_supplicant 357 813 | logger -t tailscaled 406 905 | tailscaled 407 905 | S96 shell 413 909 | tailvision 415 909 | PIDFILE 407 PIDOF 794 407
run 2: syslogd 198 221 | wpa_supplicant 357 814 | logger -t tailscaled 406 905 | tailscaled 407 905 | S96 shell 413 908 | tailvision 415 908 | PIDFILE 407 PIDOF 804 407
run 3: syslogd 198 221 | wpa_supplicant 355 811 | logger -t tailscaled 404 901 | tailscaled 405 901 | S96 shell 411 905 | tailvision 413 905 | PIDFILE 405 PIDOF 807 405
(the extra PIDOF entry is the Tailscale SSH be-child of the collecting session)
```

Probe results (seconds from the reboot command, this machine's clock):

```
run 1: old boot last answer 3.70; MCP OK 38.44 (probe started 37.02); ssh OK 39.80 (unit uptime 29.16); screenshot 39.02 -> 47.80 OK JPEG (1575, 562); /shot.jpg 50.66 OK JPEG (2304, 1296), unit uptime 37.93 -> 39.93
run 2: 2.61; MCP OK 34.18 (31.01); ssh OK 35.75 (25.04); screenshot 35.01 -> 44.05 OK JPEG (1570, 552); /shot.jpg 47.53 OK, uptime 34.54 -> 36.85
run 3: 2.58; MCP OK 31.47 (29.01); ssh OK 40.28 (29.43); screenshot 32.01 -> 46.04 OK JPEG (1574, 557); /shot.jpg 48.85 OK, uptime 36.02 -> 37.99
```

## Notes for the planner

- **Tailscale SSH command lines now land in syslog.**
  - With tailscaled's output in syslog, every Tailscale SSH session logs
    `starting non-pty command: [… --remote-user=<tailnet login> … --cmd=<the
    whole command>]`.
  - A multi-line command is split by `logger` into one `tailscaled:` line per
    line of the command.
  - Before the change, this output went nowhere. Now the tailnet login and
    any secret passed on an ssh command line are written to
    `/var/log/messages` (RAM only, but readable on the unit). Tools that ssh
    into the unit should keep secrets off the command line, as this
    session's `/shot.jpg` probe did.
  - Cutting this (for example `--verbose=-1`, or filtering the SSH session
    lines) is not this item's to change.
- **The netmap disk cache alternates between boots**, as on 2026-12-19.
  - A boot that loads the cache does not log `updating netmap in disk cache`
    and leaves the cache directory empty. A boot that finds no cache writes
    it again. This session: run 1 none (wrote), run 2 loaded (did not write;
    directory empty at collection), run 3 none (wrote).
  - The cache gives `Running` 3–6 s earlier. This is upstream Tailscale
    behaviour; not investigated.
- **The syslog rotates within a minute of boot.** Each boot's AIC8800 flood
  (about 1000 lines) plus 240–280 `tailscaled:` lines plus SSH session lines
  passed BusyBox's 200 KB rotation before collection at about 50 s. dmesg's
  ring buffer had already lost the early kernel lines. Later boot timings
  must read `messages.0` too, or collect sooner. The AIC part belongs to
  #488.
- **The unit's wall clock is off by up to 1 s per boot.** It is set to a
  whole RTC second at 2.45 s of kernel time. In run 3, tailvision's first
  MCP session stamp was 0.47 s *later* than this machine's reply to that
  request. Timings across machines should anchor on `/proc/uptime` and the
  `cvi_rtc … time read as` line, not on `date`.
- **The baseline's clock anchor is 0.5 s late**, confirmed again: the
  `USB gadget bound` stamp comes a fixed 0.505–0.507 s after the kernel's
  `dwc2 … bound driver` line. docs/lichee-unit-compare.md section 3 could
  note this; that document is not this item's.
- **`/shot.jpg` cannot be timed directly from a task machine.** connected's
  forward exposes only `/mcp`. Without the access key, `/shot.jpg` on the
  unit's loopback returns 401. A tailnet host, or a forward of that path, is
  needed to time it from outside.
