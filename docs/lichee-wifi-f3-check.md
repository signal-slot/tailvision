# LicheeRV Nano Wi-Fi: hotspot DNS (F3) and conf rewrite (O2) fix on tailvision-01

Date: 2026-12-22, 22:39–22:55 UTC. Unit: tailvision-01 (LicheeRV Nano W, SG2002, riscv64, wlan0
`14:0a:02:d3:7f:a6`), BusyBox v1.36.1 init and `nslookup`. Saved network: ORBI47, in range throughout.
Console: tailvision-01-console (USB CDC ACM `ttyGS0` behind the serial-over-tailnet adapter, 115200 8N1,
RFC 2217).

Commit tested: `3ade68bedb6bed1e56098e00e9bda00b0aecad83` (main). It contains the wpa-f3-o2 commits
`a2007bd` "netmgr/wpa: hotspot dnsmasq never forwards the names it answers (board fault F3)" and `09a047c`
"netmgr/wpa: do not rewrite an unchanged wpa_supplicant.conf (board observation O2)". Built with
`timeout 1800 cargo build --release --target riscv64gc-unknown-linux-musl` (1 min 42 s, rc 0). No code was
changed. The unit was not rebooted by this check (uptime 8 min at the start: it had been rebooted shortly
before this turn by someone else).

Faults: F3 and O2 in `docs/lichee-wifi-board-check.md`. In `docs/lichee-wifi-fix-check.md` round 2, AAAA
for `captive.apple.com` against 10.42.0.1 was still `SERVFAIL`.

Short result: one hotspot round trip was run. While the hotspot was up, A for `captive.apple.com` and
`tailvision-01` against 10.42.0.1 answered `10.42.0.1`. AAAA for both answered NOERROR with no records
(about 1 ms, no SERVFAIL). A control name the hotspot does not answer (`example.com`) still gets SERVFAIL,
so the `local=` lines make the difference. `/etc/wpa_supplicant.conf` kept its mtime and sha256 across the
round trip. The unit came back on ORBI47 by the supervisor's retry, and tailscale came back online.

## 0. Console and baseline (before any network change)

The console showed `tailvision-01 login:`. Root's password is not in the farm, so a root shell was put on
the port over ssh before the network was touched. The getty on ttyGS0 (pid 455, found with `pidof getty`
and `ps | grep '[g]etty'`) was paused with `kill -STOP`. Then exactly one
`setsid nohup sh -c "exec /bin/sh -i </dev/ttyGS0 >/dev/ttyGS0 2>&1" &` was started (pid 1441). A
`/proc/*/fd` scan showed only two processes with ttyGS0 open: that shell and the stopped getty. Console
check: `CONSOLE-OK tailvision-01 2…`.

Helpers on tmpfs. Their pids were recorded at start and later stopped by pid, not by `ps | grep`:

- a state sampler, `/run/wmon.sh` (every 2 s: wpa_supplicant/hostapd/dnsmasq/udhcpc pids, wlan0 IPv4,
  default route, `iw` type/ssid, tailscale `"Online"` → `/run/wmon.log`), pid 1659;
- a dead-man timer, `/run/deadman.sh` (`sleep 3000; reboot`), started 22:39:41, pid 1660. It never fired;
- a checker, `/run/r3.sh`, started before the trigger. It waits for hostapd, waits 8 s more, then runs the
  hotspot checks into `/run/r.log`.

Baseline over ssh (22:39 UTC):

| Item | Value |
|---|---|
| `sha256sum /usr/bin/tailvision` (**baseline**) | `847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf` (5 777 840 bytes, Dec 22 22:29) |
| `sha256sum /usr/bin/tailvision.orig` (already there, left untouched) | `8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149` (6 482 488 bytes, Jan 1 1970) |
| other binaries already there (left untouched) | `tailvision.prev` `360812e1…`, `tailvision.pre506` `ef3d9311…`, `tailvision.pre-level1` `6f77b0ec…` |
| `/etc/wpa_supplicant.conf` | `-rw-r--r--` (0644), 161 bytes, mtime 2026-12-15 18:12:02, sha256 `619d7190160637c1d325b916fd2c3200ed37dbaf09788f72b9c70fbf030fb488` |
| backups | `cp -p` to `/root/tailvision.baseline` and `/root/wpa_supplicant.conf.bak` (same sha256s) |
| processes | `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf` (S30wifi's, 360), `udhcpc -i wlan0 -t 10 -T 1 -A 5 -b -p /run/udhcpc.wlan0.pid` (S30wifi's, 526), `udhcpc -i eth0` (598), `dnsmasq -C /run/tailvision/dnsmasq-usb.conf`, `/usr/bin/tailvision` (415); no hostapd |
| `ip addr` / `ip route` | wlan0 `192.168.1.132/24`; usb0 `10.42.1.1/24` (no carrier); tailscale0 up; `default via 192.168.1.1 dev wlan0` |
| `tailscale status` | self line `tailvision-01 … linux -` (online), `"Online": true` |
| `/boot/tailvision-status.txt` | `wifi: connected ORBI47 192.168.1.132`, `online: true`, `last error: -` |
| harness MCP `list_formats` | `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)` |

The running baseline binary was already byte-identical to this commit's build (see step 1). Someone had
installed it at 22:29, before this turn. It is not `tailvision.orig`.

## 1. Install

```
sha256sum target/riscv64gc-unknown-linux-musl/release/tailvision
847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf   (5 777 840 bytes; = the running baseline)
scp target/riscv64gc-unknown-linux-musl/release/tailvision root@tailvision-01:/root/tailvision.fixed
cp -p /usr/bin/tailvision /usr/bin/tailvision.prev.orig
cp /root/tailvision.fixed /usr/bin/tailvision.new && mv /usr/bin/tailvision.new /usr/bin/tailvision
/etc/init.d/S96tailvision restart        # 22:40:58, rc=0
sha256sum /usr/bin/tailvision /usr/bin/tailvision.prev.orig /usr/bin/tailvision.orig
847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf  /usr/bin/tailvision
847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf  /usr/bin/tailvision.prev.orig
8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149  /usr/bin/tailvision.orig
```

The release build is reproducible: it matches the binary that was already running byte for byte. So
`tailvision.prev.orig` equals the installed binary. The install step still restarted tailvision (new pid
2571), and this fresh process ran the round trip. After the restart, `/boot/tailvision-status.txt` showed
`wifi: connected ORBI47 192.168.1.132` and `online: true`. Harness MCP `list_formats` gave the same text as
above. As in the earlier runs, the restart left S30wifi's wpa_supplicant (360) and udhcpc (526) running.

## 2. Trigger (console)

```
date -u +%T; wpa_cli -p /var/run/wpa_supplicant -i wlan0 disable_network all
22:41:25
OK
```

Log (`/var/log/messages`; this image has no `logread`):

```
22:42:28.197688Z INFO tailvision::supervisor: no network for 64.970321752s; raising setup hotspot
22:42:33.088004Z INFO tailvision::supervisor: setup hotspot up ssid="tailvision-01-setup"
```

Sampler:

```
22:41:23 sup=360 hostapd=     dnsmasq=2618      udhcpc=598 526 ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47              ts"Online":true
22:41:25 sup=360 hostapd=     dnsmasq=2618      udhcpc=598 526 ip4=192.168.1.132/24 defroute=1 type=managed ssid=                    ts"Online":true
… the same every 2 s …
22:42:30 sup=360 hostapd=     dnsmasq=2618      udhcpc=598 526 ip4=192.168.1.132/24 defroute=1 type=managed ssid=                    ts"Online":true
22:42:32 sup=    hostapd=3721 dnsmasq=2618      udhcpc=598     ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup ts"Online":false
22:42:35 sup=    hostapd=3736 dnsmasq=3755 2618 udhcpc=598     ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup ts"Online":false
```

Trigger to hotspot: **68 s** (22:41:25 → 22:42:33; raise to up: 4.9 s). No `did not start` in the log.
S30wifi's `udhcpc -i wlan0` (526) was stopped together with the client.

## 3. Hotspot checks

Checker `/run/r3.sh`: hostapd seen at 22:42:31, checks 22:42:39–22:42:40, log read on the console.

Processes: `hostapd -B -P /run/tailvision/hostapd.pid /run/tailvision/hostapd.conf` (3736),
`dnsmasq -C /run/tailvision/dnsmasq-hotspot.conf` (3755), the USB dnsmasq (2618), `udhcpc -i eth0` (598).
No wpa_supplicant, and **no udhcpc on wlan0**. `iw`: `ssid tailvision-01-setup`, `type AP`,
`channel 6 (2437 MHz), width: 20 MHz`. wlan0 `10.42.0.1/24`, no default route. `/boot/tailvision-status.txt`
at 663 s: `wifi: disconnected -`, `online: false`, `last error: -` (written just before the hotspot came up).

`/run/tailvision/dnsmasq-hotspot.conf` (verbatim):

```
interface=wlan0
bind-interfaces
except-interface=lo
dhcp-range=10.42.0.10,10.42.0.100,255.255.255.0,1h
dhcp-option=option:router,10.42.0.1
dhcp-option=option:dns-server,10.42.0.1
dhcp-authoritative
dhcp-leasefile=/run/tailvision/dnsmasq-hotspot.leases
pid-file=/run/tailvision/dnsmasq-hotspot.pid
no-hosts
address=/tailvision-01/10.42.0.1
local=/tailvision-01/
address=/tailvision-01.local/10.42.0.1
local=/tailvision-01.local/
address=/connectivitycheck.gstatic.com/10.42.0.1
local=/connectivitycheck.gstatic.com/
address=/connectivitycheck.android.com/10.42.0.1
local=/connectivitycheck.android.com/
address=/clients3.google.com/10.42.0.1
local=/clients3.google.com/
address=/captive.apple.com/10.42.0.1
local=/captive.apple.com/
address=/www.msftconnecttest.com/10.42.0.1
local=/www.msftconnecttest.com/
address=/www.msftncsi.com/10.42.0.1
local=/www.msftncsi.com/
address=/detectportal.firefox.com/10.42.0.1
local=/detectportal.firefox.com/
address=/connectivity-check.ubuntu.com/10.42.0.1
local=/connectivity-check.ubuntu.com/
address=/nmcheck.gnome.org/10.42.0.1
local=/nmcheck.gnome.org/
address=/network-test.debian.org/10.42.0.1
local=/network-test.debian.org/
address=/networkcheck.kde.org/10.42.0.1
local=/networkcheck.kde.org/
```

```
dnsmasq --test --conf-file=/run/tailvision/dnsmasq-hotspot.conf
dnsmasq: syntax check OK.
rc=0
```

`/etc/wpa_supplicant.conf` during the hotspot:

```
-rw-r--r--    1 root     root           161 2026-12-15 18:12:02 +0000 /etc/wpa_supplicant.conf
619d7190160637c1d325b916fd2c3200ed37dbaf09788f72b9c70fbf030fb488  /etc/wpa_supplicant.conf
```

### DNS on 10.42.0.1 (from the unit, verbatim)

BusyBox `nslookup` supports `-type=`, so A and AAAA were asked separately. The time is measured with
`/proc/uptime` around each call (10 ms resolution).

```
== nslookup -type=a captive.apple.com 10.42.0.1 start 22:42:39.
Server:		10.42.0.1
Address:	10.42.0.1:53

Name:	captive.apple.com
Address: 10.42.0.1

rc=0
elapsed 0.02 s
== nslookup -type=a tailvision-01 10.42.0.1 start 22:42:40.
Server:		10.42.0.1
Address:	10.42.0.1:53

Name:	tailvision-01
Address: 10.42.0.1

rc=0
elapsed 0.02 s
== nslookup -type=aaaa captive.apple.com 10.42.0.1 start 22:42:40.
Server:		10.42.0.1
Address:	10.42.0.1:53

Non-authoritative answer:

rc=0
elapsed 0.02 s
== nslookup -type=aaaa tailvision-01 10.42.0.1 start 22:42:40.
Server:		10.42.0.1
Address:	10.42.0.1:53

Non-authoritative answer:

rc=0
elapsed 0.01 s
```

BusyBox's default query (no `-type`) asks both A and AAAA:

```
== nslookup default captive.apple.com
Server:		10.42.0.1
Address:	10.42.0.1:53

Name:	captive.apple.com
Address: 10.42.0.1

Non-authoritative answer:

rc=0
== nslookup default tailvision-01
Server:		10.42.0.1
Address:	10.42.0.1:53

Name:	tailvision-01
Address: 10.42.0.1

Non-authoritative answer:

rc=0
```

The AAAA lines are an empty answer section with rc 0, that is NOERROR with no records (NODATA), and not
SERVFAIL. With the unfixed conf, the same default query printed
`server can't find captive.apple.com: SERVFAIL` (fix-check round 2). Timing and a control, on the console
at 22:43:23:

```
nslookup -debug -type=aaaa captive.apple.com 10.42.0.1; echo rc=$?
Server:		10.42.0.1
Address:	10.42.0.1:53

Query #0 completed in 0ms:
Non-authoritative answer:

rc=0
nslookup -debug -type=aaaa tailvision-01 10.42.0.1; echo rc=$?
Server:		10.42.0.1
Address:	10.42.0.1:53

Query #0 completed in 1ms:
Non-authoritative answer:

rc=0
time nslookup -type=aaaa example.com 10.42.0.1; echo rc=$?
Server:		10.42.0.1
Address:	10.42.0.1:53

** server can't find example.com: SERVFAIL

Command exited with non-zero status 1
real	0m 0.03s
user	0m 0.00s
sys	0m 0.00s
rc=1
```

The control shows that dnsmasq still forwards names it does not answer, and with no upstream on the
hotspot those get SERVFAIL. Only the names with `local=` lines are answered locally. That is the intended
scope of the fix, not a fault. `ps | grep '[u]dhcpc'` at the same time showed only `udhcpc -i eth0` (598).

## 4. Back to station mode – real path

Nothing was done by hand. The trigger's `disable_network all` was not saved, so the new wpa_supplicant
enabled ORBI47:

```
22:52:36.403571Z INFO tailvision::supervisor: hotspot: retrying saved networks
22:52:43.802617Z INFO tailvision::supervisor: saved network is back
```
```
22:52:35 sup=     hostapd=3736 dnsmasq=3755 2618 udhcpc=598      ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup ts"Online":false
22:52:37 sup=3017 hostapd=     dnsmasq=2618      udhcpc=3019 598 ip4=                 defroute=0 type=managed ssid=                    ts"Online":false
22:52:40 sup=3017 hostapd=     dnsmasq=2618      udhcpc=3019 598 ip4=                 defroute=0 type=managed ssid=ORBI47              ts"Online":false
22:52:42 sup=3017 hostapd=     dnsmasq=2618      udhcpc=3085 598 ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47              ts"Online":false
… 
22:52:59 sup=3017 … defroute=1 type=managed ssid=ORBI47 ts"Online":false
22:53:01 sup=3017 … defroute=1 type=managed ssid=ORBI47 ts"Online":true
```

Hotspot age at the retry: 603 s (22:42:33 → 22:52:36). Retry to address and default route: about 6 s.
Route to tailscale `"Online": true`: about 19 s (22:53:01).

Station checks (22:53:58 UTC, ssh over the tailnet):

- `ip -4 addr show wlan0`: `inet 192.168.1.132/24`; `ip route`: `default via 192.168.1.1 dev wlan0`.
- `wpa_cli -p /var/run/wpa_supplicant -i wlan0 status`: `ssid=ORBI47`, `wpa_state=COMPLETED`.
- Processes: `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf -P /run/tailvision/wpa_supplicant.pid`
  (3017), `udhcpc -i wlan0 -b -t 10 -T 1 -A 5 -p /run/udhcpc.wlan0.pid -x hostname:tailvision-01` (3085),
  `udhcpc -i eth0` (598), and the USB dnsmasq (2618). **No hostapd, no hotspot dnsmasq.**
- `/etc/wpa_supplicant.conf` (O2): `-rw-r--r--`, 161 bytes, mtime `2026-12-15 18:12:02`, sha256
  `619d7190…030fb488`. `cmp` with `/root/wpa_supplicant.conf.bak`: identical. tailvision started a new
  wpa_supplicant for the return, and the file was not rewritten.
- `tailscale status`: self line `tailvision-01 … linux -` (online), `"Online": true`.
  `/boot/tailvision-status.txt`: `wifi: connected ORBI47 192.168.1.132`, `online: true`, `last error: -`.
- Harness MCP on `http://tailvision-01/mcp`: `list_formats` →
  `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a) Modes: 'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]`;
  `take_screenshot raw=true` → `raw 2304x1296 CSI? frame, 1039865 bytes JPEG, 0 frames skipped` (a dim,
  noisy bench with one lit panel; the camera is not aimed at a screen).

## 5. End state

The fix is merged to main, so the fixed build stays installed, as the plan says. The previous binary is
kept as `/usr/bin/tailvision.prev.orig`. Here it is the same file, because the unit was already running
this build:

```
sha256sum /usr/bin/tailvision /usr/bin/tailvision.prev.orig /usr/bin/tailvision.orig      # 22:54:29
847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf  /usr/bin/tailvision            (installed, commit 3ade68b)
847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf  /usr/bin/tailvision.prev.orig  (the pre-install binary)
8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149  /usr/bin/tailvision.orig       (unchanged)
```

Cleanup:

- The sampler (1659) and the dead-man timer (1660) were stopped by their recorded pids, after their
  `/proc/<pid>/cmdline` was checked. The checker had already exited. No `sleep 3000`, `wmon`, `deadman` or
  `r3.sh` process was left (`/proc/*/cmdline` scan).
- Removed: `/run/wmon.*`, `/run/deadman.*`, `/run/r3.*`, `/run/r.log`, `/root/tailvision.baseline`,
  `/root/wpa_supplicant.conf.bak`, `/root/tailvision.fixed`.
- The console shell (1441) was ended, and getty resumed (`kill -CONT 455`, state `S`). The console shows
  `tailvision-01 login:` again.

What differs from the baseline (runtime only, a reboot resets it): wpa_supplicant and `udhcpc -i wlan0` are
now tailvision's (with `-P /run/tailvision/wpa_supplicant.pid` and `-x hostname:tailvision-01`), not
S30wifi's. `/run/tailvision/` keeps tailvision's hostapd/dnsmasq configs. `/boot/tailvision-status.txt` was
rewritten (same content). On disk, `/usr/bin/tailvision.prev.orig` is new.

## What was and was not run on the board

| Check | Ran | Verdict |
|---|---|---|
| Console shell before any network change, exactly one `sh -i` on ttyGS0, `CONSOLE-OK` | ran | PASS |
| Baseline (sha256 of tailvision and tailvision.orig, conf, ps, ip, tailscale) and `cp -p` backups | ran | PASS |
| Install main riscv64 build (`*.prev.orig` kept), `S96tailvision restart`, status online, MCP `list_formats` | ran | PASS (`847cc682…bb118166cf`, identical to the running binary) |
| Trigger `wpa_cli … disable_network all` → hotspot | ran once | PASS (68 s) |
| SSID `tailvision-01-setup`, AP, channel 6, 10.42.0.1/24, no `did not start` | ran | PASS |
| `local=/name/` next to every `address=/name/` line in the hotspot conf | ran | PASS (all 13 names) |
| `dnsmasq --test` on `/run/tailvision/dnsmasq-hotspot.conf` | ran | PASS (`syntax check OK.`) |
| A `captive.apple.com` / `tailvision-01` on 10.42.0.1 | ran | PASS (`10.42.0.1`, `10.42.0.1`) |
| AAAA `captive.apple.com` / `tailvision-01` on 10.42.0.1 (F3) | ran (`-type=aaaa`, `-debug`, and the default query) | PASS (NOERROR, no records, 0–1 ms; no SERVFAIL) |
| Control: AAAA of a name without `local=` (`example.com`) | ran | SERVFAIL, as expected (no upstream on the hotspot) |
| No udhcpc on wlan0 during the hotspot | ran | PASS |
| `/etc/wpa_supplicant.conf` mtime and sha256 unchanged during the hotspot and after the return (O2) | ran (`ls --full-time`, `sha256sum`, `cmp` with the backup) | PASS |
| Return to station by the supervisor's retry (real path) | ran | PASS (603 s + ~6 s) |
| After: route, `wpa_state=COMPLETED`, no hostapd/hotspot dnsmasq, ssh, tailscale online, status file | ran | PASS (tailscale online 19 s after the route) |
| MCP `list_formats` / `take_screenshot raw=true` after the round trip | ran via the harness | PASS |
| End state: fixed build installed, `*.prev.orig` kept, `tailvision.orig` unchanged, helpers removed, getty resumed, login prompt | ran | PASS |
| O2 for `forget` of an unsaved SSID / `connect` with the same PSK | **not run**, needs the setup page from a hotspot client | NOT RUN |
| **Outside Wi-Fi client joining the hotspot** (AAAA as a phone's resolver sees it, captive portal) | **not run**, the farm's only Wi-Fi client tried, rpi5, is out of radio range of tailvision-01's AP (plan #609, [tailvision-01-check.md](tailvision-01-check.md)) | NOT RUN |
| **Join / Go-online round trip** (`supervisor::join`, `wpa::connect`) | **not run**, needs a hotspot client and would rewrite the saved network | NOT RUN |
| `killall wpa_supplicant` recovery (F1) | not part of this check; see `docs/lichee-wifi-f1-check.md` | NOT RUN |
| Reboot, reflash, recovery by the dead-man timer | not needed, not done | – |
| Pi Zero / NetworkManager path | not on this hardware | NOT RUN |

## Verdict

```
commit tested: 3ade68bedb6bed1e56098e00e9bda00b0aecad83
baseline sha256 /usr/bin/tailvision: 847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf
baseline sha256 /usr/bin/tailvision.orig: 8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149
installed sha256: 847cc682ca4e699ac76593e9f50fd95344cc8e76006f69700de376b0118166cf (identical to the baseline)
hotspot-trigger (22:41:25 -> 22:42:33, 68 s): PASS
hotspot-ssid: tailvision-01-setup (AP, channel 6, 10.42.0.1/24): PASS
hotspot conf: local=/name/ for all 13 answered names: PASS
dnsmasq --test: dnsmasq: syntax check OK.: PASS
hotspot-dns captive.apple.com A: 10.42.0.1: PASS
hotspot-dns captive.apple.com AAAA: NOERROR, no records (0 ms), no SERVFAIL: PASS
hotspot-dns tailvision-01 A: 10.42.0.1: PASS
hotspot-dns tailvision-01 AAAA: NOERROR, no records (1 ms), no SERVFAIL: PASS
hotspot-dns control example.com AAAA: SERVFAIL (not a local name; expected)
F3 (AAAA SERVFAIL for answered names): FIXED on the board
udhcpc on wlan0 during hotspot: none: PASS
O2 wpa_supplicant.conf: mtime 2026-12-15 18:12:02 and sha256 619d7190…030fb488 unchanged through the round trip: PASS
return-to-station (supervisor retry, 603 s + ~6 s, wpa_state=COMPLETED, default route): PASS
tailscale after: Online true (22:53:01, 19 s after the route): PASS
list_formats / take_screenshot raw=true after the round trip (harness MCP): PASS
end state: fixed build installed 847cc682…bb118166cf, previous kept as tailvision.prev.orig (same sha256), tailvision.orig unchanged: PASS
console login prompt restored, dead-man timer and helpers removed: PASS
outside-client / join / O2 via forget-or-connect / killall-recovery: NOT RUN
```
