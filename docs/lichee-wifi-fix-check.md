# LicheeRV Nano Wi-Fi fixes: hotspot round trip on tailvision-01

Date: 2026-12-20, 04:15–04:51 UTC. Unit: tailvision-01 (LicheeRV Nano W, SG2002, riscv64, wlan0
`14:0a:02:d3:7f:a6`), BusyBox init, hostapd v2.10, dnsmasq 2.89.
Console: tailvision-01-console (USB CDC ACM `ttyGS0` behind the serial-over-tailnet adapter, 115200 8N1,
RFC 2217).

Commit tested: `462f1316f9e8f52e8e121c564e0f15e9cdbf668a` (main; contains the wpa-fixes commits
`128a7d0` … `c8dce21` in `src/netmgr/wpa.rs` and the supervisor-finish commit `a79cec7` in
`src/supervisor.rs`). Built with `timeout 1800 cargo build --release --target riscv64gc-unknown-linux-musl`
(2 min 17 s, rc 0). No code was changed. The unit was not rebooted (uptime 1 h 15 min at the start).

Two hotspot round trips were run on the fixed build (see "Round 1" and "Round 2" below), because the
console checks of the first one were cut short by a console problem of the test setup (not of
tailvision; see the console note). Every check of the procedure was completed in at least one round.

Earlier run on the unfixed build, for comparison: `docs/lichee-wifi-board-check.md` (another plan's file).

## 0. Console and baseline (before any network change)

The console showed `tailvision-01 login:`; root's password is not in the farm. As in the earlier runs, a
root shell was put on the port over ssh before the network was touched: the `getty` on ttyGS0 (pid 450)
was paused with `kill -STOP` and `setsid nohup sh -c "exec /bin/sh -i </dev/ttyGS0 >/dev/ttyGS0 2>&1" &`
was started. Console check: `CONSOLE-OK tailvision-01 04:…`. A state sampler (`/run/wmon.sh`, every 2 s)
and a dead-man timer (reboot after 50 min unless cancelled) were started on tmpfs; the timer never fired.
All were removed at the end, getty resumed (`kill -CONT`); the console shows `tailvision-01 login:` again.

Baseline over ssh (04:15 UTC):

| Item | Value |
|---|---|
| `sha256sum /usr/bin/tailvision` (**baseline**) | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` (6 580 024 bytes, Dec 15 08:34) |
| `sha256sum /usr/bin/tailvision.orig` (already there, left untouched) | `8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149` (6 482 488 bytes, Jan 1 1970) |
| `/etc/wpa_supplicant.conf` | `-rw-r--r--` (0644), 161 bytes, mtime 2026-12-15 18:12:02, sha256 `619d7190…30fb488` |
| backups | `cp -p` to `/root/wpa_supplicant.conf.bak` and `/root/tailvision.baseline` (same sha256s) |
| processes | `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf` (S30wifi, 351), `udhcpc -i wlan0 … -p /run/udhcpc.wlan0.pid` (502), `udhcpc -i eth0` (538), `dnsmasq -C /run/tailvision/dnsmasq-usb.conf` (490); no hostapd |
| `ip addr` / `ip route` | wlan0 `192.168.1.132/24`; usb0 `10.42.1.1/24` (no carrier); tailscale0 `192.0.2.1`; `default via 192.168.1.1 dev wlan0` |
| hostname / MAC | `tailvision-01` / `14:0a:02:d3:7f:a6` → expected SSID `tailvision-01-setup` |
| `/boot/hotspot-password` | absent (default password; not pasted here) |
| `tailscale status` | `192.0.2.1 tailvision-01 … linux -` (online) |
| `/etc/init.d/S30wifi` | Sipeed stock: `/boot/wifi.sta` → `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf` and `udhcpc -i wlan0 -t 10 -T 1 -A 5 -b -p /run/udhcpc.wlan0.pid` |

As in the previous run, the existing `tailvision.orig` is **not** the running baseline (different sha256
and size), so restoring from it would not return the unit to its baseline. The restore used
`/root/tailvision.baseline` (a `cp -p` of the running binary); `tailvision.orig` was not modified and its
sha256 is unchanged at the end.

## 1. Install

```
scp target/riscv64gc-unknown-linux-musl/release/tailvision root@tailvision-01:/root/tailvision.fixed
cp /root/tailvision.fixed /usr/bin/tailvision.new && mv /usr/bin/tailvision.new /usr/bin/tailvision
/etc/init.d/S96tailvision restart        # rc=0
sha256sum /usr/bin/tailvision
d5a42835d6ceb94647e818a3559cefe527ab1b70411806c0554afd2f5383fbec  /usr/bin/tailvision   (6 774 464 bytes)
```

`/boot/tailvision-status.txt` after the restart: `wifi: connected ORBI47 192.168.1.132`, `online: true`.
The harness MCP `list_formats` on `http://tailvision-01/mcp` answered on the fixed build before the trigger:
`0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)`. (This image has no `logread`; tailvision's log
is in `/var/log/messages`.)

## Round 1

### 2. Trigger (console)

```
date -u +%T; wpa_cli -p /var/run/wpa_supplicant -i wlan0 disable_network all
04:26:46
OK
```

Log:

```
04:27:48.866359Z INFO tailvision::supervisor: no network for 64.939020469s; raising setup hotspot
04:27:53.841447Z INFO tailvision::supervisor: setup hotspot up ssid="tailvision-01-setup"
```

Trigger to hotspot: **67 s** (raise to up: 5.0 s). No `did not start` in the log.

Sampler:

```
04:27:51 sup=351 hostapd=     dnsmasq=2046      udhcpc=538 502 ip4=192.168.1.132/24 defroute=1 type=managed ssid=
04:27:54 sup=    hostapd=2787 dnsmasq=2791 2046 udhcpc=538     ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup
```

S30wifi's `udhcpc -i wlan0` (502) was stopped with the client.

### 3. Hotspot checks (console, 04:28 UTC)

- Processes: `hostapd -B -P /run/tailvision/hostapd.pid /run/tailvision/hostapd.conf` (2787),
  `dnsmasq -C /run/tailvision/dnsmasq-hotspot.conf` (2791), the USB dnsmasq (2046), `udhcpc -i eth0` (538);
  no wpa_supplicant; **no `udhcpc` on wlan0** (fault 4 check PASS).
- `/run/tailvision/dnsmasq-hotspot.conf`:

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
  address=/tailvision-01.local/10.42.0.1
  address=/connectivitycheck.gstatic.com/10.42.0.1
  address=/connectivitycheck.android.com/10.42.0.1
  address=/clients3.google.com/10.42.0.1
  address=/captive.apple.com/10.42.0.1
  address=/www.msftconnecttest.com/10.42.0.1
  address=/www.msftncsi.com/10.42.0.1
  address=/detectportal.firefox.com/10.42.0.1
  address=/connectivity-check.ubuntu.com/10.42.0.1
  address=/nmcheck.gnome.org/10.42.0.1
  address=/network-test.debian.org/10.42.0.1
  address=/networkcheck.kde.org/10.42.0.1
  ```

- `dnsmasq --test --conf-file=dnsmasq-hotspot.conf` (in `/run/tailvision`) → **`dnsmasq: syntax check OK.`**, rc=0.
- `iw dev wlan0 info`: `ssid tailvision-01-setup`, `type AP`, `channel 6 (2437 MHz), width: 20 MHz`.
- `ip -4 addr show wlan0`: `inet 10.42.0.1/24 scope global wlan0`; routes `10.42.0.0/24 dev wlan0`, no default.
- `hostapd_cli -p /var/run/hostapd -i wlan0 status`: `state=ENABLED`, `channel=6`, `ssid[0]=tailvision-01-setup`.
- `ls -l /etc/wpa_supplicant.conf`: `-rw-r--r--`, 161 bytes, mtime 2026-12-15 18:12:02 (unchanged).

**Console note.** After these checks the console started dropping characters and then stopped answering.
Cause (found later over ssh): the first attempt to put a shell on ttyGS0 had briefly stopped its own ssh
shell (the `grep login` it used to find getty matched itself) and, when that shell was resumed and killed,
it had already started a second `sh -i` on ttyGS0 (pid 1719). Two shells were then splitting the console
input, and a mangled line left a `grep` reading stdin. This was a fault of the test setup, not of
tailvision. The extra shell and the stuck `grep` were killed after round 1 and the console worked cleanly
for round 2. Because of this, the round 1 setup page / `/api/state` / DNS / status-file checks were not
completed; they were done in round 2.

### 4. Back to station mode – real path

Nothing was done by hand; the supervisor's own retry ran:

```
04:37:57.004284Z INFO tailvision::supervisor: hotspot: retrying saved networks
04:38:05.120029Z INFO tailvision::supervisor: saved network is back
```
```
04:37:56 sup=    hostapd=2787 dnsmasq=2791 2046 udhcpc=538     ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup
04:37:58 sup=352 hostapd=     dnsmasq=2046      udhcpc=538 354 ip4=                 defroute=0 type=managed ssid=
04:38:00 sup=352 hostapd=     dnsmasq=2046      udhcpc=538 354 ip4=                 defroute=0 type=managed ssid=ORBI47
04:38:02 sup=352 hostapd=     dnsmasq=2046      udhcpc=538 415 ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47
```

Hotspot age at the retry: 604 s; retry to address and default route: about 5 s. (Pids wrapped around,
hence 352.) The trigger's `disable_network all` was not saved, so the new wpa_supplicant enabled ORBI47.

### 5. Station checks (04:38 UTC)

- `ip -4 addr show wlan0`: `192.168.1.132/24`; `ip route`: `default via 192.168.1.1 dev wlan0`.
- `wpa_cli status`: `ssid=ORBI47`, `wpa_state=COMPLETED`.
- Processes: `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf -P /run/tailvision/wpa_supplicant.pid`
  (352), `udhcpc -i wlan0 -b -t 10 -T 1 -A 5 -p /run/udhcpc.wlan0.pid -x hostname:tailvision-01` (415);
  **no hostapd, no hotspot dnsmasq** (only the USB dnsmasq 2046).
- `/etc/wpa_supplicant.conf`: 0644, 161 bytes, mtime 2026-12-15 18:12:02, sha256 `619d7190…30fb488` (unchanged).
- `tailscale status`: right after the return (04:38:20) `offline` / `"Online": false`; at 04:38:43
  `192.0.2.1 tailvision-01 … linux -` (online). `/boot/tailvision-status.txt`:
  `wifi: connected ORBI47 192.168.1.132`, `online: true`, `last error: -`.
- Harness MCP on `http://tailvision-01/mcp` (fixed build): `list_formats` →
  `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a) Modes: 'SRGGB10' : 2304x1296 [30.00 fps …]`;
  `take_screenshot raw=true` → `raw 2304x1296 CSI? frame, 487898 bytes JPEG, 0 frames skipped`
  (dark bench with one lit panel; the camera is not aimed at a screen).

## Round 2

A checker script (`/run/r2.sh`, started over ssh before the trigger, output to `/run/r2.log`) waited for
hostapd, waited 8 s more and ran the hotspot checks; the log was read on the console.

### 2. Trigger (console)

```
date -u +%T; wpa_cli -i wlan0 disable_network all
04:38:45
OK
```
```
04:39:39.911546Z INFO tailvision::supervisor: no network for 61.606085482s; raising setup hotspot
04:39:43.674800Z INFO tailvision::supervisor: setup hotspot up ssid="tailvision-01-setup"
```

Trigger to hotspot: **58 s** (raise to up: 3.8 s). No `did not start` in the log.

### 3. Hotspot checks (04:39:50–04:39:51 UTC, `/run/r2.log`)

- Processes: `hostapd -B -P /run/tailvision/hostapd.pid /run/tailvision/hostapd.conf` (1527),
  `dnsmasq -C /run/tailvision/dnsmasq-hotspot.conf` (1531), USB dnsmasq (2046), `udhcpc -i eth0` (538);
  **no udhcpc on wlan0**, no wpa_supplicant.
- `dnsmasq --test --conf-file=/run/tailvision/dnsmasq-hotspot.conf` → **`dnsmasq: syntax check OK.`**, rc=0.
- `iw`: `ssid tailvision-01-setup`, `type AP`, `channel 6 (2437 MHz)`; wlan0 `10.42.0.1/24`, no default route.
- `/etc/wpa_supplicant.conf`: 0644, mtime 2026-12-15 18:12:02, sha256 `619d7190…30fb488` (unchanged).
- `/boot/tailvision-status.txt`: at 5921 s (just before the hotspot) `wifi: disconnected -`,
  `online: false`; at 5986 s `wifi: connected tailvision-hotspot 10.42.0.1`, `online: false`,
  `tailscale: Running …`, `last error: -`.
- DNS: `nslookup tailvision-01 10.42.0.1` → **`Address: 10.42.0.1`** (board fault F2 stays fixed).
  `nslookup captive.apple.com 10.42.0.1` → A `10.42.0.1`, then `server can't find captive.apple.com:
  SERVFAIL` for AAAA (board fault F3, still open, as in the previous run).

Setup page and API:

| Request (on the unit) | Result |
|---|---|
| `wget -qO- http://10.42.0.1/` (source 10.42.0.1) | `403 Forbidden` – by design, `.1` is not a hotspot client |
| `wget -qO- http://10.42.0.1/api/state` (source 10.42.0.1) | `403 Forbidden` – same |
| `ip addr add 10.42.0.2/24 dev wlan0; curl --interface 10.42.0.2 http://10.42.0.1/` | **`200 text/html; charset=utf-8`, 14 320 bytes, `<title>tailvision</title>`** |
| `curl --interface 10.42.0.2 http://10.42.0.1/api/state` | **`200 application/json`** (below) |

The 10.42.0.2 address was a stand-in for a hotspot client and was removed right after.

`/api/state` (it carries no key, `key_set` only):

```
{"hostname":"tailvision-01","client":"hotspot","wifi":{"hotspot":true,"state":"connected","ssid":null,"ip":"10.42.0.1"},
 "scan":[{"ssid":"ORBI47","signal":100,"open":false},{"ssid":"ASUS-98","signal":58,"open":false}, … 5 networks],
 "saved":["ORBI47"],"net_error":null,"provisioning":null,
 "tailscale":{"state":"Running","running":true,"dns_name":"tailvision-01.example-tailnet.example.invalid",…,"error":null},
 "camera":{"backend":"CSI module via libcamera (Modes: 'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop])"},
 "gadget":true,"key":null,"key_set":true,"urls":{"local":"http://tailvision-01.local","tailnet":"http://tailvision-01.example-tailnet.example.invalid"}}
```

### 4. Back to station mode – real path

```
04:49:47.163856Z INFO tailvision::supervisor: hotspot: retrying saved networks
04:49:54.096865Z INFO tailvision::supervisor: saved network is back
```
```
04:49:45 sup=     hostapd=1527 dnsmasq=2046 1531 udhcpc=538      ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup
04:49:48 sup=2903 hostapd=     dnsmasq=2046      udhcpc=2906 538 ip4=                 defroute=0 type=managed ssid=
04:49:50 sup=2903 hostapd=     dnsmasq=2046      udhcpc=2906 538 ip4=                 defroute=0 type=managed ssid=ORBI47
04:49:52 sup=2903 hostapd=     dnsmasq=2046      udhcpc=2956 538 ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47
```

Hotspot age at the retry: 604 s; retry to address and default route: about 5 s.

### 5. Station checks (04:50 UTC)

- wlan0 `192.168.1.132/24`, `default via 192.168.1.1 dev wlan0`.
- Processes: `wpa_supplicant … -P /run/tailvision/wpa_supplicant.pid` (2903),
  `udhcpc -i wlan0 … -x hostname:tailvision-01` (2956); no hostapd, no hotspot dnsmasq.
- `/etc/wpa_supplicant.conf`: 0644, mtime 2026-12-15 18:12:02; `cmp` with the backup: identical.
- `tailscale status`: online, `"Online": true`. `/boot/tailvision-status.txt`: `wifi: connected ORBI47
  192.168.1.132`, `online: true`, `last error: -`.
- Harness MCP (fixed build): `list_formats` → same text; `take_screenshot raw=true` →
  `raw 2304x1296 CSI? frame, 152456 bytes JPEG, 0 frames skipped`.

## 6. Restore

```
cp -p /root/tailvision.baseline /usr/bin/tailvision.new && mv /usr/bin/tailvision.new /usr/bin/tailvision
/etc/init.d/S96tailvision restart        # rc=0
sha256sum /usr/bin/tailvision /usr/bin/tailvision.orig
2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25  /usr/bin/tailvision        (= baseline)
8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149  /usr/bin/tailvision.orig   (= its baseline)
```

After the restore (04:50–04:51 UTC): harness MCP `list_formats` → `0 : imx708_wide [2304x1296 10-bit RGGB]
(cvi i2c-4 0x1a)`; `take_screenshot raw=true` → `raw 2304x1296 CSI? frame, 120427 bytes JPEG, 0 frames
skipped`; tailscale online; `default via 192.168.1.1 dev wlan0`. `/etc/wpa_supplicant.conf` was identical
to the backup, so it needed no restore. The backups, `/root/tailvision.fixed`, the sampler, the dead-man
timer, the checker script and the console shell were removed, and getty on ttyGS0 resumed: the console
shows `tailvision-01 login:`.

What differs from the baseline (runtime only, a reboot resets it): wpa_supplicant and `udhcpc -i wlan0`
are now tailvision's (with `-P /run/tailvision/wpa_supplicant.pid` and `-x hostname:tailvision-01`)
instead of S30wifi's; `/run/tailvision/` keeps tailvision's hostapd/dnsmasq configs;
`/boot/tailvision-status.txt` was rewritten (same content).

## What was and was not run on the board

| Check | Ran | Verdict |
|---|---|---|
| Console shell before any network change, kept open throughout | ran (temporary shell on ttyGS0, no login); input was split by a stray second shell during round 1, fixed before round 2 | PASS (with the round 1 note) |
| Baseline (sha256 of tailvision and tailvision.orig, conf, ps, ip, tailscale, S30wifi) | ran | PASS |
| Install fixed riscv64 build, `S96tailvision restart` | ran | PASS (`d5a42835…2f5383fbec`) |
| Trigger `wpa_cli … disable_network all` → hotspot | ran twice | PASS (67 s, 58 s) |
| SSID `tailvision-01-setup`, AP, channel 6, 10.42.0.1/24, hostapd_cli ENABLED | ran (both rounds; hostapd_cli in round 1) | PASS |
| No "hostapd did not start" / "dnsmasq did not start" (faults 3, 5, 6) | ran (log) | PASS |
| `dnsmasq --test` on `/run/tailvision/dnsmasq-hotspot.conf` | ran (both rounds) | PASS (`syntax check OK.`) |
| No udhcpc on wlan0 during the hotspot (fault 4) | ran (both rounds) | PASS |
| `/etc/wpa_supplicant.conf` not rewritten, mode kept (faults 1, 2, O2) | ran | PASS (0644 before and after, mtime and sha256 unchanged). The file was 0644, not 0600, at the start, so "0600 is kept" itself could not be observed; the fixed build never rewrote the file |
| `/boot/tailvision-status.txt` during the hotspot | ran (round 2) | PASS (`connected tailvision-hotspot 10.42.0.1`) |
| Bare hostname on the hotspot DNS (F2) | ran (round 2) | PASS (`10.42.0.1`) |
| AAAA for probe names (F3) | ran (round 2) | still SERVFAIL (known, left open by wpa-fixes) |
| Setup page `GET /` and `GET /api/state` on 10.42.0.1 | ran in round 2 from the unit as 10.42.0.2 (403 from .1 by design) | PASS |
| Return to station via the supervisor retry (real path) | ran (both rounds) | PASS (604 s + ~5 s each) |
| Station: route, no hostapd/dnsmasq, tailscale online | ran (both rounds) | PASS (tailscale online ~20–40 s after the route returned) |
| MCP `list_formats` / `take_screenshot` on the fixed build after the round trip | ran via the harness on `http://tailvision-01/mcp` (both rounds) | PASS |
| Restore baseline binary, sha256 match, MCP `list_formats` / `take_screenshot` | ran | PASS |
| **Outside Wi-Fi client joining the hotspot** (WPA2 association, DHCP lease, captive portal, page as a phone sees it) | **not run** – the farm's only Wi-Fi client tried, rpi5, is out of radio range of tailvision-01's AP (plan #609, [tailvision-01-check.md](tailvision-01-check.md)) | NOT RUN |
| **`killall wpa_supplicant` recovery without hotspot (F1 fix)** | **not run** – the round trip used `disable_network all` as the plan says | NOT RUN |
| **Join / Go-online round trip** (`supervisor::join`, fault 9 keep-saved-network, `wpa::connect` restore) | **not run** – needs a hotspot client and would rewrite the saved network | NOT RUN |
| dnsmasq failure surfacing in `/api/state` `last_error` | **not run** (dnsmasq did not fail) | NOT RUN |
| `/boot/hotspot-password`, open hotspot, `--no-hotspot`, restart of tailvision while the hotspot is up | **not run** | NOT RUN |
| Hand replay of `hotspot_down`, reboot recovery | not needed, not done | – |
| Pi Zero / NetworkManager path | not on this hardware | NOT RUN |

## Verdict

```
commit tested: 462f1316f9e8f52e8e121c564e0f15e9cdbf668a
baseline sha256 /usr/bin/tailvision: 2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25
baseline sha256 /usr/bin/tailvision.orig: 8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149
installed sha256: d5a42835d6ceb94647e818a3559cefe527ab1b70411806c0554afd2f5383fbec
hotspot-trigger (round 1: 04:26:46 -> 04:27:53, 67 s; round 2: 04:38:45 -> 04:39:43, 58 s): PASS
hotspot-ssid: tailvision-01-setup (AP, channel 6, 10.42.0.1/24): PASS
dnsmasq --test: dnsmasq: syntax check OK.: PASS
setup page GET / (as 10.42.0.2): 200 text/html <title>tailvision</title>: PASS
GET /api/state (as 10.42.0.2): 200 application/json, client=hotspot, wifi.hotspot=true: PASS
udhcpc on wlan0 during hotspot: none: PASS
wpa_supplicant.conf: 0644 before and after, mtime and sha256 unchanged: PASS
hotspot DNS bare hostname -> 10.42.0.1: PASS (F3 AAAA SERVFAIL remains)
return-to-station (supervisor retry, real path, 604 s + ~5 s, twice): PASS
tailscale after: Running, Online true: PASS
list_formats / take_screenshot (fixed build, after round trip, harness MCP): PASS
final sha256 /usr/bin/tailvision = baseline 2b6632ee…3133cf25: PASS
list_formats / take_screenshot on http://tailvision-01/mcp at the end: PASS
outside-client / join / killall-recovery: NOT RUN
```
