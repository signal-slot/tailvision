# LicheeRV Nano Wi-Fi: `killall wpa_supplicant` recovery (F1 fix) on tailvision-01

> **Current verdict:** the last section, "F1b re-check (2026-12-23, 18ae662)", with the F1b fix merged:
> `killall wpa_supplicant recovery without hotspot (overall, F1b fix): PASS`. Everything above it is the
> history of the 2026-12-22 run on the build before the F1b fix, whose overall verdict was FAIL (rounds 2
> and 3 raised the hotspot). It is kept as it was.

Date: 2026-12-22, 17:57–18:34 UTC. Unit: tailvision-01 (LicheeRV Nano W, SG2002, riscv64, wlan0
`14:0a:02:d3:7f:a6`), BusyBox init. Saved network: ORBI47, in range throughout.
Console: tailvision-01-console (USB CDC ACM `ttyGS0` behind the serial-over-tailnet adapter, 115200 8N1,
RFC 2217).

Commit tested: `91827231b9f2705527ff62599cbb342c7a61646d` (main; contains the F1 fix `ef2a1c6`
"netmgr/wpa: a newly started wpa_supplicant gets a fresh udhcpc"). Built with
`timeout 1800 cargo build --release --target riscv64gc-unknown-linux-musl` (2 min 46 s, rc 0).
No code was changed. The unit was not rebooted (uptime 8 h 36 min at the start).

This is the check `docs/lichee-wifi-fix-check.md` left as "killall wpa_supplicant recovery without hotspot
(F1 fix): NOT RUN". The fault is F1 in `docs/lichee-wifi-board-check.md`.

Short result: three rounds were run. In round 1 the unit recovered without the hotspot (route back 14 s
after the kill). In rounds 2 and 3 the setup hotspot replaced the link both times, 54 s and 53 s after
the kill. The F1 fix itself works: whenever `start_client` ran, a fresh udhcpc got the lease and the
default route within about 3 s. But on a unit that has already scanned once, nothing calls
`start_client` after the supplicant dies. See "F1b" below.

## 0. Console and baseline (before any network change)

The console showed `tailvision-01 login:`. Root's password is not in the farm, so a root shell was put on
the port over ssh before the network was touched. The getty on ttyGS0 (pid 455, found with `pidof getty`
and `ps | grep '[g]etty'`) was paused with `kill -STOP`. Then exactly one
`setsid nohup sh -c "exec /bin/sh -i </dev/ttyGS0 >/dev/ttyGS0 2>&1" &` was started (pid 2537). No
second shell was on ttyGS0: the only other process with ttyGS0 open was the stopped getty. Console
check: `CONSOLE-OK tailvision-01 1…`.

Two scripts were started on tmpfs:

- a state sampler, `/run/wmon.sh` (every 2 s: wpa_supplicant/hostapd/dnsmasq/udhcpc pids, wlan0 IPv4,
  default route present, `iw` type/ssid → `/run/wmon.log`);
- a dead-man timer, `/run/deadman.sh` (`sleep 3000; reboot`). It was started at 17:58:14 and re-armed at
  18:18:43 before round 3. It never fired.

From round 2 on, a tailscale poller (`/run/tsmon.sh`, every 2 s: `"Online"` from
`tailscale status --json`) also ran. All of these were removed at the end.

Baseline over ssh (17:57 UTC):

| Item | Value |
|---|---|
| `sha256sum /usr/bin/tailvision` (**baseline**) | `9245aaeba9aa180f0b4b4cc5fbaa878114d858813609461be5ab6884993ea93c` (6 208 200 bytes, Dec 22 12:44) |
| `sha256sum /usr/bin/tailvision.orig` (already there, left untouched) | `8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149` (6 482 488 bytes, Jan 1 1970) |
| `/etc/wpa_supplicant.conf` | `-rw-r--r--` (0644), 161 bytes, mtime 2026-12-15 18:12:02, sha256 `619d7190…30fb488` |
| backups | `cp -p` to `/root/tailvision.baseline` and `/root/wpa_supplicant.conf.bak` (same sha256s) |
| processes | `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf` (S30wifi's, 361, no `-P`), `udhcpc -i wlan0 -t 10 -T 1 -A 5 -b -p /run/udhcpc.wlan0.pid` (S30wifi's, 540), `udhcpc -i eth0` (584), `dnsmasq -C /run/tailvision/dnsmasq-usb.conf`; no hostapd |
| `ip addr` / `ip route` | wlan0 `192.168.1.132/24`; usb0 `10.42.1.1/24` (no carrier); tailscale0 up; `default via 192.168.1.1 dev wlan0` |
| `tailscale status` | self line `tailvision-01 … linux -` (online), `"Online": true` |
| `/boot/tailvision-status.txt` | `wifi: connected ORBI47 192.168.1.132`, `online: true`, `last error: -` |

The baseline binary is not the one recorded in `docs/lichee-wifi-fix-check.md` (`2b6632ee…`), and it is
not `tailvision.orig`, so `/root/tailvision.baseline` was used for the restore.

## 1. Install

```
scp target/riscv64gc-unknown-linux-musl/release/tailvision root@tailvision-01:/root/tailvision.main
cp -p /usr/bin/tailvision /usr/bin/tailvision.prev.orig
cp /root/tailvision.main /usr/bin/tailvision.new && mv /usr/bin/tailvision.new /usr/bin/tailvision
/etc/init.d/S96tailvision restart        # 18:00:44, rc=0
sha256sum /usr/bin/tailvision
1cbec7611220b5dfa8a627caa709ab20f82e291a3800ead8335dca8902ce7486  /usr/bin/tailvision   (5 718 720 bytes)
```

After the restart, `/boot/tailvision-status.txt` showed `wifi: connected ORBI47 192.168.1.132` and
`online: true`. The harness MCP `list_formats` on `http://tailvision-01/mcp` answered
`0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)`. The restart left S30wifi's wpa_supplicant (361)
and udhcpc (540) running. That is the same state as in the original F1 run. (This image has no `logread`;
the log is in `/var/log/messages`.)

## Round 1 (fresh tailvision, S30wifi's supplicant killed)

Trigger (console):

```
date -u +%T; killall wpa_supplicant; echo KILLED rc=$?
18:01:13
KILLED rc=0
```

Sampler:

```
18:01:13 sup=361 hostapd= dnsmasq=3982 udhcpc=584 540 ip4=192.168.1.132/24  defroute=1 type=managed ssid=ORBI47
18:01:16 sup=    hostapd= dnsmasq=3982 udhcpc=584 540 ip4=192.168.1.132/24  defroute=0 type=managed ssid=
18:01:20 sup=    hostapd= dnsmasq=3982 udhcpc=584 540 ip4=192.168.1.132/24  defroute=0 type=managed ssid=
18:01:22 sup=543 hostapd= dnsmasq=3982 udhcpc=584 540 ip4=192.168.1.132/24  defroute=0 type=managed ssid=
18:01:25 sup=566 hostapd= dnsmasq=3982 udhcpc=584 568 ip4=                  defroute=0 type=managed ssid=ORBI47
18:01:27 sup=566 hostapd= dnsmasq=3982 udhcpc=603 584 ip4=192.168.1.132/24  defroute=1 type=managed ssid=ORBI47
… unchanged every 2 s until 18:05:32 (198 samples in all); no hostapd at any time
```

Kernel: `18:01:14 aicwf_sdio … wlan0: CLOSE` (the S30wifi supplicant's exit took wlan0 down, and the
default route went with it, as in F1). Then `18:01:22 P2P interface started` (new supplicant),
`18:01:24 rwnx_send_sm_connect_req … connect to ORBI47`, and `18:01:25 wlan0: link becomes ready`.

Processes afterwards:
`wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf -P /run/tailvision/wpa_supplicant.pid` (566) and
`udhcpc -i wlan0 -b -t 10 -T 1 -A 5 -p /run/udhcpc.wlan0.pid -x hostname:tailvision-01` (603). 543 and
568 are the pre-fork pids of `wpa_supplicant -B` and `udhcpc -b`. S30wifi's udhcpc 540 was stopped by
the F1 change at 18:01:25.

tailscaled: `18:01:28 control: netmap: got new dial plan from control`,
`18:01:30 post-rebind ping of DERP region 7 okay`. At 18:02:03 an ssh login over the tailnet worked,
`tailscale status --json` showed `"Online": true`, and the status file showed `online: true`.

Log at 18:05:32, 4 min 19 s after the kill: no `raising setup hotspot`, no `hostapd` line
(`grep -cE "hotspot|hostapd" /var/log/messages` → 0).

| Step | Time | After killall |
|---|---|---|
| killall | 18:01:13 | 0 s |
| supplicant gone, default route gone (sampler) | 18:01:16 | ≤ 3 s |
| new wpa_supplicant (tailvision's, `-P /run/tailvision/wpa_supplicant.pid`) | 18:01:22 (pre-fork 543) → 566 | 9 s |
| associated with ORBI47 | 18:01:24–25 | 11–12 s |
| old udhcpc 540 replaced by a fresh one (568 → 603, `-x hostname:tailvision-01`) | 18:01:25 | 12 s |
| wlan0 IPv4 and default route back | 18:01:27 | **14 s** |
| tailnet back (control netmap / DERP ok) | 18:01:28 / 18:01:30 | 15–17 s |
| hotspot | never (watched until 18:05:32) | – |

## Round 2 (same tailvision process, its own supplicant killed)

Trigger (console):

```
date -u +%T; killall wpa_supplicant; echo KILLED2 rc=$?
18:05:42
KILLED2 rc=0
```

Sampler:

```
18:05:41 sup=566  hostapd=     dnsmasq=3982      udhcpc=603 584  ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47
18:05:43 sup=     hostapd=     dnsmasq=3982      udhcpc=603 584  ip4=192.168.1.132/24 defroute=1 type=managed ssid=
… the same every 2 s (no wpa_supplicant, route still in the table, not associated) …
18:06:36 sup=     hostapd=     dnsmasq=3982      udhcpc=603 584  ip4=192.168.1.132/24 defroute=1 type=managed ssid=
18:06:38 sup=3616 hostapd=     dnsmasq=3982      udhcpc=3618 584 ip4=                 defroute=0 type=managed ssid=
18:06:41 sup=3616 hostapd=     dnsmasq=3982      udhcpc=3660 584 ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47
18:06:43 sup=     hostapd=3700 dnsmasq=3982 3710 udhcpc=584      ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup
```

Log:

```
18:06:36.278881Z INFO tailvision::supervisor: no network for 61.73976231s; raising setup hotspot
18:06:43.536855Z INFO tailvision::supervisor: setup hotspot up ssid="tailvision-01-setup"
```

Kill to hotspot: **54 s** (the offline grace counts from the last online tick, 18:05:34). This time the
kernel logged no `wlan0: CLOSE`. wlan0 stayed administratively up, because tailvision runs
`ip link set wlan0 up` before it starts wpa_supplicant, so the supplicant's exit does not take the link
down. The default route stayed in the table, but the link lost its carrier, so `any_online()` was false.
For 54 s no new wpa_supplicant was started.

The only supplicant start came from `raise_hotspot` → `rescan` → `start_client` at 18:06:38. Through the
F1 change it got a fresh udhcpc (3618 → 3660), and the lease and default route were back by 18:06:41.
`raise_hotspot` then went on to `hotspot_up` regardless, and the working link was replaced by the
hotspot at 18:06:43.

Back to station (the supervisor's own retry; nothing was done by hand):

```
18:16:47.464525Z INFO tailvision::supervisor: hotspot: retrying saved networks
18:16:55.806273Z INFO tailvision::supervisor: saved network is back
```
```
18:16:47 sup=     hostapd=3700 dnsmasq=3982 udhcpc=584      ip4=10.42.0.1/24     defroute=0 type=AP      ssid=
18:16:49 sup=3735 hostapd=     dnsmasq=3982 udhcpc=3737 584 ip4=                 defroute=0 type=managed ssid=
18:16:52 sup=3735 hostapd=     dnsmasq=3982 udhcpc=3737 584 ip4=                 defroute=0 type=managed ssid=ORBI47
18:16:54 sup=3735 hostapd=     dnsmasq=3982 udhcpc=3804 584 ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47
```

Hotspot age at the retry: 604 s. Retry to route: about 7 s. tailscale `"Online"` (poller): `true` until
18:06:36, `false` 18:06:38–18:06:43, `true` again 18:06:45–18:08:41 although the hotspot was up (the
flag lags by about 2 min), `false` from 18:08:43, and `true` again from **18:17:50** (56 s after the
route came back).

## Round 3 (repeat of round 2)

Trigger (console): `18:18:47`, `KILLED3 rc=0`.

```
18:18:47 sup=3735 hostapd=     dnsmasq=3982      udhcpc=3804 584 ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47
18:18:49 sup=     hostapd=     dnsmasq=3982      udhcpc=3804 584 ip4=192.168.1.132/24 defroute=1 type=managed ssid=
… the same every 2 s …
18:19:40 sup=     hostapd=     dnsmasq=3982      udhcpc=3804 584 ip4=192.168.1.132/24 defroute=1 type=managed ssid=
18:19:42 sup=2230 hostapd=     dnsmasq=3982      udhcpc=2232 584 ip4=                 defroute=0 type=managed ssid=
18:19:44 sup=2230 hostapd=     dnsmasq=3982      udhcpc=2232 584 ip4=                 defroute=0 type=managed ssid=ORBI47
18:19:47 sup=     hostapd=2311 dnsmasq=3982      udhcpc=584  ip4=10.42.0.1/24     defroute=0 type=AP      ssid=
18:19:49 sup=     hostapd=2331 dnsmasq=3982 2344 udhcpc=584  ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup
```
```
18:19:40.574487Z INFO tailvision::supervisor: no network for 61.796809538s; raising setup hotspot
18:19:48.069401Z INFO tailvision::supervisor: setup hotspot up ssid="tailvision-01-setup"
18:29:53.242657Z INFO tailvision::supervisor: hotspot: retrying saved networks
18:30:00.780586Z INFO tailvision::supervisor: saved network is back
```
```
18:29:52 sup=     hostapd=2331 dnsmasq=3982 2344 udhcpc=584  ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup
18:29:54 sup=2332 hostapd=     dnsmasq=3982      udhcpc=2334 584 ip4=                 defroute=0 type=managed ssid=
18:29:56 sup=2332 hostapd=     dnsmasq=3982      udhcpc=2334 584 ip4=                 defroute=0 type=managed ssid=ORBI47
18:29:59 sup=2332 hostapd=     dnsmasq=3982      udhcpc=2394 584 ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47
```

Kill to hotspot: **53 s**. As in round 2, nothing started a supplicant before `raise_hotspot`'s own
rescan (18:19:42). That supplicant re-associated with ORBI47 by 18:19:44 and was then stopped for the
hotspot. Return by the retry: 605 s hotspot age, route at 18:29:59 (about 6 s after the retry).
tailscale `"Online"` stayed `true` until 18:20:36, was `false` 18:20:38–18:31:39, and came back at
**18:31:41**, 102 s after the route.

| Step | Round 1 | Round 2 | Round 3 |
|---|---|---|---|
| killall (console) | 18:01:13 | 18:05:42 | 18:18:47 |
| killed supplicant | S30wifi's (361, no `-P`) | tailvision's (566) | tailvision's (3735) |
| wlan0 taken down / route dropped | yes / yes (18:01:16) | no / no (carrier lost) | no / no (carrier lost) |
| new wpa_supplicant | 18:01:22 (+9 s, `start_client` via the tick's rescan) | 18:06:38 (+56 s, only from `raise_hotspot`) | 18:19:42 (+55 s, only from `raise_hotspot`) |
| old udhcpc replaced by a fresh one | 540 → 568/603 at +12 s | 603 → 3618/3660 at +56 s | 3804 → 2232 at +55 s |
| IPv4 + default route back | 18:01:27 (**+14 s**) | 18:06:41, then dropped for the hotspot | not seen before the hotspot |
| `raising setup hotspot` | **never** (watched 4 min 19 s) | **18:06:36 (+54 s)** | **18:19:40 (+53 s)** |
| tailnet online | 18:01:28–30 (netmap/DERP), checked at 18:02:03 | 18:17:50 (after the 604 s retry) | 18:31:41 (after the 605 s retry) |

## Why rounds 1 and 2/3 differ (handoff F1b, not fixed here)

In `src/supervisor.rs`, the tick calls `rescan` (→ `netmgr::scan` → `wpa::start_client`) only under
`!online && !hotspot_up && app.net.scan_cache.lock().await.is_empty()`. The comment there says this is
"to keep the scan list warm". `scan_cache` is only ever filled and never cleared. In round 1 tailvision had
just been restarted, so the cache was empty, the tick rescanned, and `start_client` restarted the
supplicant with the F1 fix. That is the situation of the original F1 run. By round 2, the cache had been
filled by round 1's scan, so no tick called `start_client`. Nothing restarts a dead wpa_supplicant in
station mode until `raise_hotspot` scans, and by then the hotspot is already on its way. On a unit that
has been up for a while (every unit after its first scan), any wpa_supplicant crash or kill therefore
still ends in the setup hotspot and costs `--hotspot-retry` (10 min) of reachability, although the saved
network is in range.

Two separate points for the planner:

1. The station-mode supervisor should bring the client back when the supplicant is gone. For example,
   call `start_client` (or a cheap `netmgr` "ensure client" without the scan) on an offline tick whenever
   `wifi_state` says the supplicant is missing, not only when the scan cache is empty. A host test
   sketch for `src/supervisor.rs` or `wpa.rs` would assert that an offline tick with a non-empty scan
   cache and no running supplicant still leads to a client start.
2. `raise_hotspot` scans (which restarts the client) and then raises the hotspot without looking again.
   In round 2 the link was back (route at 18:06:41) 2 s before `hotspot_up` replaced it. A re-check of
   `any_online()` after the rescan would have kept the unit online.

`src/` was not changed by this item.

## 3. After the rounds (main still installed, 18:31–18:32 UTC)

- ssh over the tailnet: works. `tailscale status --json`: `"Online": true` (from 18:31:41).
- `ip route`: `default via 192.168.1.1 dev wlan0`. Processes:
  `wpa_supplicant … -P /run/tailvision/wpa_supplicant.pid` (2332) and
  `udhcpc -i wlan0 … -x hostname:tailvision-01` (2394). No hostapd, no hotspot dnsmasq.
- `/boot/tailvision-status.txt`: `wifi: connected ORBI47 192.168.1.132`, `online: true`, `last error: -`.
- `/etc/wpa_supplicant.conf`: `cmp` with the backup: identical. Still 0644, 161 bytes, mtime 2026-12-15 18:12:02.
- Harness MCP on `http://tailvision-01/mcp`: `list_formats` → `0 : imx708_wide [2304x1296 10-bit RGGB]
  (cvi i2c-4 0x1a)`; `take_screenshot raw=true` → `raw 2304x1296 CSI? frame, 2064512 bytes JPEG, 0 frames
  skipped` (a dark, noisy bench; the camera is not aimed at a screen).

## 4. Restore

```
cp -p /root/tailvision.baseline /usr/bin/tailvision.new && mv /usr/bin/tailvision.new /usr/bin/tailvision
/etc/init.d/S96tailvision restart        # 18:32:07, rc=0
sha256sum /usr/bin/tailvision /usr/bin/tailvision.orig
9245aaeba9aa180f0b4b4cc5fbaa878114d858813609461be5ab6884993ea93c  /usr/bin/tailvision        (= baseline)
8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149  /usr/bin/tailvision.orig   (= its baseline)
```

After the restore: status file `online: true`, `default via 192.168.1.1 dev wlan0`, tailscale
`"Online": true`. Harness MCP `list_formats` gave the same text, and `take_screenshot raw=true` →
`raw 2304x1296 CSI? frame, 1097744 bytes JPEG, 0 frames skipped`.

Cleanup:

- `/usr/bin/tailvision.prev.orig` was removed after `cmp` with the baseline (identical).
- Removed: `/root/tailvision.baseline`, `/root/wpa_supplicant.conf.bak`, `/root/tailvision.main`, the
  sampler, the tailscale poller, the dead-man timer and their logs in `/run`.
- The console shell (2537) was ended and getty resumed (`kill -CONT 455`). The console shows
  `tailvision-01 login:` again.

One slip during cleanup: a `ps | grep -E "[w]mon.sh|…" | kill` line also matched the ssh session's own
command line (tailscale SSH shows it in `ps`) and ended that session. That was harmless: the scripts were
then stopped by pid from `/proc/*/cmdline`. Next time, find helpers by `/proc/<pid>/cmdline` or record
their pids at start.

What differs from the baseline (runtime only, a reboot resets it): wpa_supplicant and `udhcpc -i wlan0`
are now tailvision's (with `-P /run/tailvision/wpa_supplicant.pid` and `-x hostname:tailvision-01`)
instead of S30wifi's; `/run/tailvision/` keeps tailvision's hostapd/dnsmasq configs;
`/boot/tailvision-status.txt` was rewritten (same content).

## What was and was not run on the board

| Check | Ran | Verdict |
|---|---|---|
| Console shell before any network change, exactly one `sh -i` on ttyGS0, `CONSOLE-OK` | ran | PASS |
| Baseline (sha256 of tailvision and tailvision.orig, conf, ps, ip, tailscale) and `cp -p` backups | ran | PASS |
| Install main riscv64 build (`*.prev.orig` kept), `S96tailvision restart`, status online, MCP `list_formats` | ran | PASS (`1cbec761…902ce7486`) |
| `killall wpa_supplicant` on a freshly started tailvision (S30wifi's supplicant): new supplicant, fresh udhcpc, route back, no hotspot | ran (round 1) | PASS (route +14 s, no hotspot in 4 min 19 s) |
| `killall wpa_supplicant` on a tailvision that has already scanned (its own supplicant) | ran twice (rounds 2, 3) | FAIL (hotspot +54 s, +53 s; F1b) |
| F1 change itself: a newly started supplicant replaces the old udhcpc, fresh udhcpc gets lease and route | ran (every start in rounds 1–3 and both retries) | PASS |
| Return to station by the supervisor's retry (real path) | ran (rounds 2, 3) | PASS (604 s + ~7 s, 605 s + ~6 s) |
| After: ssh, tailscale online, route, no hostapd, status file | ran | PASS |
| `/etc/wpa_supplicant.conf` unchanged (`cmp` with the backup) | ran | PASS |
| MCP `list_formats` / `take_screenshot raw=true` after the rounds and after the restore | ran via the harness | PASS |
| Restore baseline binary, sha256 match, `tailvision.orig` unchanged, helpers removed, getty resumed, login prompt | ran | PASS |
| Hotspot DNS (F3) | **not run**, another item's check | NOT RUN |
| **Outside Wi-Fi client joining the hotspot** | **not run**, the farm's only Wi-Fi client tried, rpi5, is out of radio range of tailvision-01's AP (plan #609, [tailvision-01-check.md](tailvision-01-check.md)) | NOT RUN |
| **Join / Go-online round trip** (`supervisor::join`, `wpa::connect`) | **not run**, needs a hotspot client and would rewrite the saved network | NOT RUN |
| Loss of the access point (AP off / out of range), wrong password | **not run** | NOT RUN |
| Reboot, reflash, recovery by the dead-man timer | not needed, not done | – |
| Pi Zero / NetworkManager path | not on this hardware | NOT RUN |

## Verdict

```
commit tested: 91827231b9f2705527ff62599cbb342c7a61646d
baseline sha256 /usr/bin/tailvision: 9245aaeba9aa180f0b4b4cc5fbaa878114d858813609461be5ab6884993ea93c
baseline sha256 /usr/bin/tailvision.orig: 8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149
installed sha256: 1cbec7611220b5dfa8a627caa709ab20f82e291a3800ead8335dca8902ce7486
F1 fix (new supplicant -> fresh udhcpc -> lease and default route, every start seen): PASS
round 1 killall, fresh tailvision (18:01:13 -> supplicant +9 s -> udhcpc +12 s -> route +14 s -> tailnet +15..17 s, no hotspot in 4 min 19 s): PASS
round 2 killall, tailvision after a scan (18:05:42 -> no supplicant restart -> hotspot raised +54 s): FAIL (F1b)
round 3 killall, repeat of round 2 (18:18:47 -> no supplicant restart -> hotspot raised +53 s): FAIL (F1b)
killall wpa_supplicant recovery without hotspot (overall): FAIL (1 of 3 rounds; F1b handoff)
return-to-station after the hotspot (supervisor retry, 604 s + ~7 s, 605 s + ~6 s): PASS
tailscale online after (18:17:50, 18:31:41): PASS
wpa_supplicant.conf unchanged (cmp with the backup): PASS
list_formats / take_screenshot raw=true after the rounds (main, harness MCP): PASS
final sha256 /usr/bin/tailvision = baseline 9245aaeb…993ea93c: PASS
/usr/bin/tailvision.orig unchanged: PASS
console login prompt restored, dead-man timer and helpers removed: PASS
hotspot DNS (F3) / outside-client / join / AP loss: NOT RUN
```

# F1b re-check (2026-12-23, 18ae662)

Date: 2026-12-23, 03:36–03:53 UTC. Unit: tailvision-01 (LicheeRV Nano W, wlan0 `14:0a:02:d3:7f:a6`),
BusyBox init, saved network ORBI47 in range throughout. Console: tailvision-01-console (ttyGS0).
Commit tested: `18ae66235664…` (main with the F1b fix `4c05868` "supervisor: restart a dead wpa_supplicant on
an offline tick, re-check online before raising the hotspot"). Built with
`cargo build --release --target riscv64gc-unknown-linux-musl` (1 min 48 s, rc 0). No code was changed.
The unit was not rebooted (uptime 1 h 13 min at the start).

## Setup and baseline

- Console shell as in section 0 above and `lichee-wifi-fix-check.md` section 0: getty on ttyGS0 (448) paused
  with `kill -STOP`, exactly one `sh -i` (1202) on ttyGS0, `CONSOLE-OK tailvision-01 03:37:09`.
- Helpers on tmpfs: `/run/wmon.sh` (2 s state sampler), `/run/tsmon.sh` (2 s tailscale `"Online"` poller),
  `/run/deadman.sh` (`sleep 3000; reboot`).
- Baseline sha256: `/usr/bin/tailvision` `847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf`
  (5 777 840 bytes, the build the F3 round trip left installed; it was already identical to the existing
  `tailvision.prev.orig`); `/usr/bin/tailvision.orig` `8086f4f3…932149` (not touched).
  `cp -p` backups: `/root/tailvision.baseline`, `/usr/bin/tailvision.prev.orig`, `/root/wpa_supplicant.conf.bak`.
  `/etc/wpa_supplicant.conf`: 161 bytes, 0644, mtime 2026-12-15 18:12:02, sha256 `619d7190…30fb488`.
- Install: `scp` to `/root/tailvision.f1b`, `cp` to `/usr/bin/tailvision.new`, `mv` over `/usr/bin/tailvision`,
  `/etc/init.d/S96tailvision restart` at 03:38:58 (rc 0). Installed sha256
  `cf304ff6d881f214b4d61fc036b8fe2f41335ee1f974191a4376e8140386baec` (host build identical). After the
  restart: status file `wifi: connected ORBI47 192.168.1.132`, `online: true`; tailscale `"Online": true`;
  MCP `list_formats` → `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)`.

## Rounds

Trigger each time on the console: `date -u +%T; killall wpa_supplicant; echo KILLEDn rc=$?` (rc 0).
Times are from the 2 s sampler (so ±2 s) and the console `date`.

| Step | Round 1 (fresh tailvision, S30wifi's supplicant 353) | Round 2 (after a scan, supplicant 3345) | Round 3 (after a scan, supplicant 3784) |
|---|---|---|---|
| killall (console) | 03:39:22 | 03:43:59 | 03:48:09 |
| supplicant gone (sampler) | 03:39:23 (+1 s) | 03:44:02 (+3 s) | 03:48:10 (+1 s) |
| new wpa_supplicant (pid) | 03:39:26 (+4 s) 3345 | 03:44:08 (+9 s) 3784 | 03:48:19 (+10 s) 3526 |
| associated with ORBI47 | by 03:39:28 | 03:44:11 | 03:48:21 |
| fresh udhcpc (pid) | 03:39:26 (+4 s) 3347→3391 | 03:44:08 (+9 s) 3786→3848 | 03:48:19 (+10 s) 3528→3598 |
| wlan0 IPv4 + default route back | 03:39:28 (**+6 s**) | 03:44:13 (**+14 s**) | 03:48:23 (**+14 s**) |
| tailscale `"Online"` | false 03:39:23–03:39:34, true again 03:39:37 (+15 s) | stayed true (no false sample) | stayed true (no false sample) |
| hostapd / setup hotspot in the next 4 min | none (watched to 03:43:31) | none (to 03:48:03) | none (to 03:52:18) |
| `/etc/wpa_supplicant.conf` sha256, mtime | `619d7190…30fb488`, 2026-12-15 18:12:02 | same | same |

The sampler showed `hostapd=` empty in every sample of the whole session; `grep -E "hotspot|hostapd"
/var/log/messages` matched only the helper script's own text echoed by tailscaled's ssh audit. The supervisor
logged nothing for these rounds (no "restarting the Wi-Fi client failed", no "link came back after the
rescan"): the restart on the first offline tick succeeded, `raise_hotspot` was never reached. One
single-sample `"Online": false` at 03:41:07 in round 1's watch window (true again at 03:41:09, route and
supplicant unchanged) is a poller blip, not a link loss.

In round 1 the supervisor's first offline tick restarted the supplicant 4 s after the kill, against 9 s in
the 2026-12-22 run. In rounds 2 and 3, the rounds that ended in the hotspot at +54 s and +53 s before the
fix, the new supplicant came +9 s and +10 s after the kill, and the route +14 s.

**Scan cache.** The station-mode web server has no `/api/state` or `/api/wifi/rescan` (only `/`,
`/shot.jpg`, `/debug.jpg`, `/mcp` are routed there), so the cache could not be read or filled by hand. It was
warmed by round 1: after the restart `scan_cache` was empty, and the offline tick of round 1 takes the
`Rescan` branch for an empty cache, which fills it (`supervisor::rescan`). The code path is inferred from
`src/supervisor.rs`; the log has no line for a scan, so this is not directly observed. Rounds 2 and 3 are
therefore "after at least one scan" by that reasoning.

## After the rounds (03:52–03:53 UTC)

- ssh over the tailnet works; `tailscale status --json` `"Online": true`; `default via 192.168.1.1 dev wlan0`;
  status file `online: true`, `wifi: connected ORBI47 192.168.1.132`; no hostapd.
- `cmp /etc/wpa_supplicant.conf /root/wpa_supplicant.conf.bak`: identical.
- Harness MCP: `list_formats` → same text as above; `take_screenshot raw=true` → `raw 2304x1296 CSI? frame,
  2111332 bytes JPEG, 0 frames skipped` (dark noisy bench, the camera is not aimed at a screen).
- Final `sha256sum /usr/bin/tailvision`: `cf304ff6d881f214b4d61fc036b8fe2f41335ee1f974191a4376e8140386baec`
  (the F1b build stays installed). `/usr/bin/tailvision.prev.orig` = `847cc682…8166cf` (previous binary).
  `/usr/bin/tailvision.orig` still `8086f4f3…932149`.

## Cleanup

Helpers, their logs, `/root/tailvision.f1b`, `/root/tailvision.baseline` and `/root/wpa_supplicant.conf.bak`
removed (the baseline is the same file as `tailvision.prev.orig`). Console shell 1202 ended (`kill` was ignored
by the interactive shell, `kill -9` ended it) and getty resumed (`kill -CONT`, then `kill -HUP`, so init
respawned one fresh getty, 3788). The console shows `tailvision-01 login:`.

Two slips, both harmless:

1. The first dead-man re-arm used `for p in /proc/*; grep -q deadman` and killed its own ssh session (its
   command line contains "deadman"). The timer was therefore **not armed for round 1** (it was re-armed
   at 03:39:51, 29 s after the kill, before the unit was back from the round). Rounds 2 and 3 were armed
   (03:43:59, 03:48:09) with an exact `/bin/sh /run/deadman.sh` match. The timer never fired.
2. Round 1 therefore ran with the console shell as the only fallback.

## What was and was not run

| Check | Ran | Verdict |
|---|---|---|
| Console shell, exactly one `sh -i` on ttyGS0, `CONSOLE-OK` | ran | PASS |
| Baseline sha256s, `cp -p` backups | ran | PASS |
| Install of the F1b build, `*.prev.orig` kept, status online, tailscale, MCP `list_formats` | ran | PASS |
| `killall wpa_supplicant`, fresh tailvision (round 1) | ran | PASS |
| `killall wpa_supplicant`, after a scan (rounds 2, 3) | ran twice | PASS |
| After: ssh, route, tailscale, status file, conf `cmp`, MCP `list_formats`, `take_screenshot raw=true` | ran | PASS |
| Dead-man timer armed before the round | rounds 2, 3 only (slip above) | – |
| Failed supplicant restart path ("restarting the Wi-Fi client failed"), `raise_hotspot` re-check ("link came back after the rescan") | **not run**, not reached (the first restart succeeded) | NOT RUN |
| Return from the hotspot by the supervisor's retry | not needed | NOT RUN |
| Outside Wi-Fi client, join/connect round trip, loss of the AP, wrong password | **not run** | NOT RUN |
| Pi Zero / NetworkManager path | not on this hardware | NOT RUN |
| Reboot, reflash | not done | – |

## Verdict (F1b re-check)

```
commit tested: 18ae66235664 (contains the F1b fix 4c05868)
baseline sha256 /usr/bin/tailvision: 847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf
baseline sha256 /usr/bin/tailvision.orig: 8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149
installed sha256 /usr/bin/tailvision: cf304ff6d881f214b4d61fc036b8fe2f41335ee1f974191a4376e8140386baec
round 1 killall, fresh tailvision (03:39:22 -> supplicant +4 s -> udhcpc +4 s -> route +6 s -> tailnet +15 s, no hotspot in 4 min): PASS
round 2 killall, after a scan (03:43:59 -> supplicant +9 s -> udhcpc +9 s -> route +14 s, tailnet stayed online, no hotspot in 4 min): PASS
round 3 killall, after a scan (03:48:09 -> supplicant +10 s -> udhcpc +10 s -> route +14 s, tailnet stayed online, no hotspot in 4 min): PASS
killall wpa_supplicant recovery without hotspot (overall, F1b fix): PASS
wpa_supplicant.conf unchanged (cmp with the backup, mtime 2026-12-15 18:12:02): PASS
ssh / route / tailscale Online / status file / list_formats / take_screenshot raw=true after the rounds: PASS
/usr/bin/tailvision.orig unchanged: PASS
console login prompt restored, dead-man timer and helpers removed: PASS
scan_cache warm before rounds 2-3: inferred from the code path (round 1's empty-cache rescan), not observed
failed-restart path / raise_hotspot re-check / outside client / join / AP loss / Pi: NOT RUN
```
