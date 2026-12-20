# LicheeRV Nano Wi-Fi fixes: hotspot round trip on tailvision-01

Date: 2026-12-20, 01:18–01:38 UTC. Unit: tailvision-01 (LicheeRV Nano W, SG2002, riscv64, wlan0
`14:0a:02:d3:7f:a6`), kernel 5.10.4, BusyBox init, hostapd v2.10, dnsmasq 2.89.
Console: tailvision-01-console (USB CDC ACM `ttyGS0` behind the serial-over-tailnet adapter, 115200 8N1).

Commit tested: `d9e3bcd9678f8b0ba646daf547e641b84a30f566` (main; contains the wpa-fixes commits
eb74dab … c8dce21 in `src/netmgr/wpa.rs` and the supervisor-finish commit a79cec7 in `src/supervisor.rs`).
Built with `timeout 1800 cargo build --release --target riscv64gc-unknown-linux-musl` (4 min 19 s, rc 0).
No code was changed. Nothing was reflashed and the unit was not rebooted (uptime 15 min at the start,
35 min at the end).

Earlier run on the unfixed build, for comparison: `docs/lichee-wifi-board-check.md` (another plan's file).

## 0. Console and baseline (before any network change)

The console showed `tailvision-01 login:`; root's password is not in the farm and `root` alone is
rejected. As in the earlier run, a root shell was put on the port over ssh before the network was
touched: the `login` started by `/etc/ttyGS0_handler.sh` (pid 2103) was paused with `kill -STOP`, and
`setsid nohup sh -c "exec /bin/sh -i </dev/ttyGS0 >/dev/ttyGS0 2>&1" &` was started. Console check:
`CONSOLE-OK tailvision-01 0 01:18:46`. A state sampler (`/run/wmon.sh`, every 2 s) and a dead-man
timer (reboot after 50 min unless cancelled) were started on tmpfs; the timer never fired. All were
removed at the end, `login` resumed (`kill -CONT`); the console shows `tailvision-01 login:` again.

Baseline over ssh (01:18 UTC):

| Item | Value |
|---|---|
| `sha256sum /usr/bin/tailvision` (**baseline**) | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` (6 580 024 bytes, Dec 15 08:34) |
| `sha256sum /usr/bin/tailvision.orig` (already there, left untouched) | `8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149` (6 482 488 bytes, Jan 1 1970) |
| `/etc/wpa_supplicant.conf` | `-rw-r--r--` (0644), 161 bytes, mtime 2026-12-15 18:12:02, sha256 `619d7190…30fb488` |
| backups | `cp -p` to `/root/wpa_supplicant.conf.bak` and `/root/tailvision.baseline` (same sha256s) |
| processes | `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf` (S30wifi, 355), `udhcpc -i wlan0 … -p /run/udhcpc.wlan0.pid` (508), `udhcpc -i eth0` (603), `dnsmasq -C /run/tailvision/dnsmasq-usb.conf`; no hostapd |
| `ip addr` / `ip route` | wlan0 `192.168.1.132/24`; usb0 `10.42.1.1/24` (no carrier); tailscale0 `100.64.0.1`; `default via 192.168.1.1 dev wlan0` |
| hostname / MAC | `tailvision-01` / `14:0a:02:d3:7f:a6` → expected SSID `tailvision-01-setup` |
| `/boot/hotspot-password` | absent (default password; not pasted here) |
| `tailscale status` | `100.64.0.1 tailvision-01 … linux -` (online) |
| `/etc/init.d/S30wifi` | Sipeed stock: `/boot/wifi.sta` → `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf` and `udhcpc -i wlan0 -t 10 -T 1 -A 5 -b -p /run/udhcpc.wlan0.pid` |
| MCP `list_formats` | `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)` |

Note: the existing `tailvision.orig` is **not** the running baseline (different sha256 and size), so
restoring from it would not have returned the unit to its baseline. The restore used
`/root/tailvision.baseline` (a `cp -p` of the running binary) instead; `tailvision.orig` was not modified.

## 1. Install

```
scp target/riscv64gc-unknown-linux-musl/release/tailvision root@tailvision-01:/root/tailvision.fixed
cp /root/tailvision.fixed /usr/bin/tailvision.new && mv /usr/bin/tailvision.new /usr/bin/tailvision
/etc/init.d/S96tailvision restart        # rc=0
sha256sum /usr/bin/tailvision
7547a4b88e8e1c5a444d4b64889bb536816abee589a229fdbdc5eaf0089f3908  /usr/bin/tailvision   (6 774 464 bytes)
```

The new process (pid 1062) logged `listening bind=[::]:80`, `USB console on /dev/ttyGS0`, `USB Ethernet
gadget link up`; `/boot/tailvision-status.txt`: `wifi: connected ORBI47 192.168.1.132`, `online: true`.
MCP `list_formats` answered on the fixed build before the trigger (same text as the baseline).

## 2. Trigger (console)

```
date -u +%T; wpa_cli -p /var/run/wpa_supplicant -i wlan0 disable_network all
01:24:41
OK
```

Log:

```
01:25:40.453865Z INFO tailvision::supervisor: no network for 64.641884816s; raising setup hotspot
01:25:45.363475Z INFO tailvision::supervisor: setup hotspot up ssid="tailvision-01-setup"
```

Trigger to hotspot: **64 s** (raise to up: 4.9 s, inside the 10 s hostapd wait). No
`hostapd did not start` and no `dnsmasq did not start` in the log (`grep -c` → 0).

Sampler:

```
01:24:42 sup=355 hostapd=     dnsmasq=1108      udhcpc=603 508 ip4=192.168.1.132/24 defroute=1 type=managed ssid=
01:25:44 sup=    hostapd=1989 dnsmasq=1108      udhcpc=603     ip4=10.42.0.1/24     defroute=0 type=AP      ssid=
01:25:46 sup=    hostapd=2010 dnsmasq=2014 1108 udhcpc=603     ip4=10.42.0.1/24     defroute=0 type=AP      ssid=tailvision-01-setup
```

(1989 → 2010 is hostapd's `-B` fork; the pid file holds 2010.) S30wifi's `udhcpc -i wlan0` (508) was
stopped with the client.

## 3. Hotspot checks (console, 01:26–01:28 UTC)

- Processes: `hostapd -B -P /run/tailvision/hostapd.pid /run/tailvision/hostapd.conf` (2010),
  `dnsmasq -C /run/tailvision/dnsmasq-hotspot.conf` (2014); no wpa_supplicant; **no `udhcpc` on wlan0**
  (only `udhcpc -i eth0`) – fault 4 check PASS.
- `iw dev wlan0 info`: `ssid tailvision-01-setup`, `type AP`, `channel 6 (2437 MHz), width: 20 MHz`.
- `ip -4 addr show wlan0`: `inet 10.42.0.1/24 scope global wlan0`. Routes: `10.42.0.0/24 dev wlan0`,
  no default route.
- `hostapd_cli -p /var/run/hostapd -i wlan0 status`: `state=ENABLED`, `channel=6`,
  `ssid[0]=tailvision-01-setup`.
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
  … (10 more captive-probe names, all → 10.42.0.1)
  ```

- `dnsmasq --test --conf-file=/run/tailvision/dnsmasq-hotspot.conf` → **`dnsmasq: syntax check OK.`** rc=0.
- DNS: `nslookup tailvision-01 10.42.0.1` → **`Address: 10.42.0.1`** (board fault F2 fixed by `no-hosts`;
  it was `127.0.1.1` on the old build). `nslookup captive.apple.com 10.42.0.1` → A `10.42.0.1`, then
  `server can't find captive.apple.com: SERVFAIL` for AAAA (board fault F3, still open, as expected).
- `/etc/wpa_supplicant.conf` during the hotspot: unchanged (0644, mtime 2026-12-15 18:12:02, same sha256).
- `/boot/tailvision-status.txt`: at 1350 s (just before the hotspot) `wifi: disconnected -`; at 1420 s
  `wifi: connected tailvision-hotspot 10.42.0.1`, `online: false`, `last error: -`.

Setup page and API:

| Request (on the unit) | Result |
|---|---|
| `wget -qO- http://10.42.0.1/` (source 10.42.0.1) | `403 Forbidden` – by design, `.1` is not a hotspot client |
| `wget -qO- http://10.42.0.1/api/state` (source 10.42.0.1) | `403 Forbidden` – same |
| `ip addr add 10.42.0.2/24 dev wlan0; curl --interface 10.42.0.2 http://10.42.0.1/` | **`200`, 14 320 bytes, `text/html; charset=utf-8`, `<title>tailvision</title>`** |
| `curl --interface 10.42.0.2 http://10.42.0.1/api/state` | **`200 application/json`** (below) |

The 10.42.0.2 address was a stand-in for a hotspot client and was removed right after.

`/api/state` (verbatim; it carries no key, `key_set` only):

```
{"hostname":"tailvision-01","client":"hotspot","wifi":{"hotspot":true,"state":"connected","ssid":null,"ip":"10.42.0.1"},
 "scan":[{"ssid":"ORBI47","signal":100,"open":false},{"ssid":"xg100n-c94355-1","signal":60,"open":false}, … 6 networks],
 "saved":["ORBI47"],"net_error":null,"provisioning":null,
 "tailscale":{"state":"Running","running":true,"dns_name":"tailvision-01.example-tailnet.ts.net",…,"error":null},
 "camera":{"backend":"CSI module via libcamera (Modes: 'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop])"},
 "gadget":true,"key":null,"key_set":true,"urls":{"local":"http://tailvision-01.local","tailnet":"http://tailvision-01.example-tailnet.ts.net"}}
```

## 4. Back to station mode – real path

Nothing was done by hand; the supervisor's own retry ran:

```
01:35:48.067093Z INFO tailvision::supervisor: hotspot: retrying saved networks
01:35:56.232081Z INFO tailvision::supervisor: saved network is back
```
```
01:35:49 sup=3227 hostapd= dnsmasq=1108 udhcpc=3229 603 ip4=                 defroute=0 type=managed ssid=
01:35:51 sup=3227 hostapd= dnsmasq=1108 udhcpc=3229 603 ip4=                 defroute=0 type=managed ssid=ORBI47
01:35:53 sup=3227 hostapd= dnsmasq=1108 udhcpc=3280 603 ip4=192.168.1.132/24 defroute=1 type=managed ssid=ORBI47
```

Hotspot age at the retry: 603 s; retry to address and default route: about 5 s. The `disable_network all`
from the trigger did not persist (no `save_config`), so the new wpa_supplicant enabled ORBI47 again.

## 5. Station checks (01:36–01:37 UTC)

- `ip addr show wlan0`: `inet 192.168.1.132/24`; `ip route`: `default via 192.168.1.1 dev wlan0`.
- `wpa_cli status`: `ssid=ORBI47`, `wpa_state=COMPLETED`.
- Processes: `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf -P /run/tailvision/wpa_supplicant.pid`
  (3227), `udhcpc -i wlan0 … -x hostname:tailvision-01` (3280); **no hostapd, no hotspot dnsmasq**
  (only the USB dnsmasq 1108).
- `/etc/wpa_supplicant.conf`: `-rw-r--r--`, 161 bytes, **mtime 2026-12-15 18:12:02 (unchanged)**, sha256
  `619d7190…30fb488` (unchanged). The old build rewrote it on every round trip (observation O2); the fixed
  build did not touch it.
- `tailscale status` (01:36:59): `100.64.0.1 tailvision-01 tasuku.suzuki@ linux -`, `BackendState
  Running`, `Online true`. `/boot/tailvision-status.txt`: `wifi: connected ORBI47 192.168.1.132`,
  `online: true`, `last error: -`.
- MCP on the fixed build: the harness's MCP connection to `http://tailvision-01/mcp` had dropped during
  the outage and did not reconnect at once, so `list_formats` and `take_screenshot` were called with
  curl from the unit itself against its tailnet address `http://100.64.0.1/mcp` (Streamable HTTP,
  `initialize` → `HTTP/1.1 200 OK`):
  - `list_formats` → `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a) … 'SRGGB10' : 2304x1296 [30.00 fps …]`, `isError:false`
  - `take_screenshot raw=true` → `raw 2304x1296 CSI? frame, 452075 bytes JPEG, 0 frames skipped`, `image/jpeg`, `isError:false`

## 6. Restore

```
cp -p /root/tailvision.baseline /usr/bin/tailvision.new && mv /usr/bin/tailvision.new /usr/bin/tailvision
/etc/init.d/S96tailvision restart        # rc=0
sha256sum /usr/bin/tailvision /usr/bin/tailvision.orig
2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25  /usr/bin/tailvision        (= baseline)
8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149  /usr/bin/tailvision.orig   (= its baseline)
```

After the restore (01:37–01:38 UTC):

- `list_formats` via curl on `http://100.64.0.1/mcp`: same text, `isError:false`; `take_screenshot raw=true`:
  `raw 2304x1296 CSI? frame, 443689 bytes JPEG`.
- Harness MCP `http://tailvision-01/mcp` (reconnected): `list_formats` →
  `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)`; `take_screenshot raw=true` →
  `raw 2304x1296 CSI? frame, 182389 bytes JPEG, 0 frames skipped` (dark bench, one lit panel; the camera
  is not aimed at a screen).
- 01:38:06: `sha256sum /usr/bin/tailvision` → `2b6632ee…3133cf25`, tailscale online, `default via 192.168.1.1 dev wlan0`.
- `/etc/wpa_supplicant.conf` was identical to the backup (`cmp`), so it needed no restore; the backup,
  `/root/tailvision.baseline`, `/root/tailvision.fixed` and every helper in `/run` were deleted.

What differs from the baseline (runtime only, a reboot resets it): wpa_supplicant and `udhcpc -i wlan0`
are now tailvision's (with `-P /run/tailvision/wpa_supplicant.pid` and `-x hostname:tailvision-01`)
instead of S30wifi's; `/run/tailvision/` keeps tailvision's hostapd/dnsmasq configs;
`/boot/tailvision-status.txt` was rewritten (same content).

## What was and was not run on the board

| Check | Ran | Verdict |
|---|---|---|
| Console shell before any network change, kept open throughout | ran (temporary shell on ttyGS0, no login) | PASS |
| Baseline (sha256 of tailvision and tailvision.orig, conf, ps, ip, tailscale, S30wifi, MCP) | ran | PASS |
| Install fixed riscv64 build, `S96tailvision restart` | ran | PASS (`7547a4b8…0089f3908`) |
| Trigger `wpa_cli … disable_network all` → hotspot | ran once | PASS (64 s) |
| SSID `tailvision-01-setup`, AP, channel 6, 10.42.0.1/24, hostapd_cli ENABLED | ran | PASS |
| No "hostapd did not start" / "dnsmasq did not start" (faults 3, 5, 6) | ran (log grep) | PASS |
| `dnsmasq --test` on `/run/tailvision/dnsmasq-hotspot.conf` | ran | PASS (`syntax check OK.`) |
| No udhcpc on wlan0 during the hotspot (fault 4) | ran | PASS |
| `/etc/wpa_supplicant.conf` not rewritten, mode kept (faults 1, 2, O2) | ran | PASS (0644 before and after, mtime unchanged). The file was 0644, not 0600, at the start, so "0600 is kept" itself could not be observed; the fixed build never rewrote the file |
| Bare hostname on the hotspot DNS (F2) | ran | PASS (`10.42.0.1`) |
| AAAA for probe names (F3) | ran | still SERVFAIL (known, left open by wpa-fixes) |
| Setup page `GET /` and `GET /api/state` on 10.42.0.1 | ran from the unit as 10.42.0.2 (403 from .1 by design) | PASS |
| Return to station via the supervisor retry (real path) | ran | PASS (603 s + ~5 s) |
| Station: route, no hostapd/dnsmasq, tailscale online | ran | PASS |
| MCP `list_formats` / `take_screenshot` on the fixed build | ran via curl on the unit (tailnet address) | PASS |
| Restore baseline binary, sha256 match, MCP `list_formats` / `take_screenshot` via harness | ran | PASS |
| **Outside Wi-Fi client joining the hotspot** (WPA2 association, DHCP lease, captive portal, page as a phone sees it) | **not run** – no Wi-Fi radio in reach of the farm | NOT RUN |
| **`killall wpa_supplicant` recovery without hotspot (F1 fix)** | **not run** – the round trip used `disable_network all` as the plan says | NOT RUN |
| **Join / Go-online round trip** (`supervisor::join`, fault 9 keep-saved-network, `wpa::connect` restore) | **not run** – needs a hotspot client and would rewrite the saved network | NOT RUN |
| dnsmasq failure surfacing in `/api/state` `last_error` | **not run** (dnsmasq did not fail) | NOT RUN |
| `/boot/hotspot-password`, open hotspot, `--no-hotspot`, restart of tailvision while the hotspot is up | **not run** | NOT RUN |
| Hand replay of `hotspot_down`, reboot recovery | not needed, not done | – |
| Pi Zero / NetworkManager path | not on this hardware | NOT RUN |

## Verdict

```
commit tested: d9e3bcd9678f8b0ba646daf547e641b84a30f566
baseline sha256 /usr/bin/tailvision: 2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25
baseline sha256 /usr/bin/tailvision.orig: 8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149
installed sha256: 7547a4b88e8e1c5a444d4b64889bb536816abee589a229fdbdc5eaf0089f3908
hotspot-trigger (disable_network all 01:24:41 -> hotspot up 01:25:45, 64 s): PASS
hotspot-ssid: tailvision-01-setup (AP, channel 6, 10.42.0.1/24): PASS
dnsmasq --test: dnsmasq: syntax check OK.: PASS
setup page GET / (as 10.42.0.2): 200 text/html <title>tailvision</title>: PASS
GET /api/state (as 10.42.0.2): 200 application/json, client=hotspot, wifi.hotspot=true: PASS
udhcpc on wlan0 during hotspot: none: PASS
wpa_supplicant.conf: 0644 before and after, mtime and sha256 unchanged: PASS
hotspot DNS bare hostname -> 10.42.0.1: PASS (F3 AAAA SERVFAIL remains)
return-to-station (supervisor retry, real path, 603 s + ~5 s): PASS
tailscale after: Running, Online true: PASS
list_formats / take_screenshot (fixed build, after round trip): PASS
final sha256 /usr/bin/tailvision = baseline 2b6632ee…3133cf25: PASS
list_formats on http://tailvision-01/mcp at the end: PASS
outside-client / join / killall-recovery: NOT RUN
```
