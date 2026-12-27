# tailvision-01 install of current main, board log line, ttyGS0 console

Date: 2026-12-26, 13:05–13:15 UTC. Unit: tailvision-01 (LicheeRV Nano W, SG2002).
Commit: `ff36125366b22241dcfee3f5237bf0db61918c77e` (main tip when the item started).
Build: `cargo build --release --target riscv64gc-unknown-linux-musl` (rust-lld, 2m56s).
Not rebooted or power-cycled. tailvision-02 untouched. No password typed on the console.

## Binary

| File | md5 |
|---|---|
| unit `/usr/bin/tailvision` before | `c3998036f12f11ec8f3f20c7742059ea` |
| built binary = unit `/usr/bin/tailvision` after | `c954e132fc7b241dcfb70080d6f8b5c9` (5883616 B) |
| `/usr/bin/tailvision.orig` (already present, kept, not overwritten; Jan 1 1970 mtime) | `9c9afa0a88e71cf17d54ac9cd89e4d4e` |

`.orig` already existed, so it was kept as it is. It is therefore **not** the binary that ran just before
this install (that was `c3998036…`, which was not saved under a new name; the unit also holds other older
`tailvision.pre-*` copies, e.g. `.pre-tip` from Dec 25). Rolling back to `.orig` goes back a long way.
Install: `scp` to `/usr/bin/tailvision.new`, `chmod 755`, `mv` over `/usr/bin/tailvision`, md5 checked,
`/etc/init.d/S96tailvision restart`.

## 1. Install and restart

**PASS.** tailvision came back as pid 3499 (+ `logger`), S96tailvision loop alive, USB gadget and
usb0 (10.42.1.1/24) up again in the log at 13:13:54. `/etc/init.d/S96tailvision` was not changed.
- MCP `http://tailvision-01/mcp`: `take_screenshot raw=true` through the unit's MCP server answered
  (`raw 2304x1296 CSI? frame, 2067991 bytes JPEG`) after the restart.
- `/shot.jpg`: **from the unit itself `wget http://127.0.0.1/shot.jpg` answers `401 Unauthorized`**
  (same as in lichee-main-check.md), and the host name does not resolve on the task machine, so a
  plain unauthenticated GET of /shot.jpg was not possible. The 401 shows the HTTP server is up;
  the JPEG frame came through the MCP take_screenshot (the same capture path). Verdict: PASS for
  the MCP path, `/shot.jpg` JPEG body **not fetched directly** (needs credentials).

## 2. Board log line

**PASS.** `/var/log/messages` after the restart:

```
Dec 26 13:13:53 tailvision-01 user.notice tailvision: 2026-12-26T13:13:53.516276Z  INFO tailvision::board: board = LicheeRvNano (model "LicheeRv Nano", from device tree)
```

(The two earlier starts, 10:34:21 and 1970-01-01 00:00:09, logged the same line.)

## 3. ttyGS0_handler.sh

**PASS (already in place).** `/etc/ttyGS0_handler.sh` on the unit was already byte-identical to
`deploy/lichee/ttyGS0_handler.sh` of this tree (md5 `006bf39c29dfde01618aa9d723af33ca`, mode 0755
root:root, mtime Dec 22 12:44), ending in `exec /bin/login -- "$1"`. So nothing was copied.
The old copy `/etc/ttyGS0_handler.sh.orig` (63 B, md5 `26833de1224f890463279d2d5df7ac94`) is
still there. `/etc/inittab` has the `acm::respawn:… getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh`
line, `/boot/usb-console` exists, and the log says
`tailvision::gadget: USB console on /dev/ttyGS0 (login from inittab)`.
The unit starts tailvision with no arguments on the command line (`/proc/<pid>/cmdline` is
`/usr/bin/tailvision`); the USB console is switched on by `/boot/usb-console`, as in the image.

## 4. Console login prompt, no shell

**PASS.** Through `tailvision-01-console` (adapter, 115200 8N1): one Enter, then the user name
`root` only (to see that the handler reaches login), then Ctrl-C. No password was typed.

```
> \r
\r\r\nWelcome to Linux\r\n\rtailvision-01 login: 
> root\r
root\r\nPassword: 
> ^C
\r\nLogin incorrect\r\ntailvision-01 login: 
```

No `#`/`$` prompt appeared at any point; after Ctrl-C a fresh `login:` came back. The gadget did not
need a re-spawn (getty pid 448 was already running on ttyGS0); `ps` showed `getty -L ttyGS0` and,
while at the password prompt, `/bin/login -- --`.

Observation (not acted on): `ps` showed `login -- --` after the aborted session, i.e. `$1` was `--` for
the second spawn. It still ended at login, not a shell.

## Not run

- Touch and keyboard (the adapter is the device on the USB port).
- A login with a password (root's password is not in the farm).
- An unauthenticated `/shot.jpg` JPEG download (401 from the unit; host name not resolvable here).
- Rolling back: not needed, nothing failed. The old running binary (`c3998036…`) was not saved as
  a separate file.

## Outside-client hotspot check

Date: 2026-12-27, 16:50–17:03 UTC. Units: tailvision-01 (hotspot) and rpi5 (Raspberry Pi 5, the would-be
outside client, reached over its wired interface). The hotspot was raised and it returned by itself;
**rpi5's radio never saw the AP, so every client-side sub-check is NOT RUN.** LAN addresses and the
names of saved or neighbouring networks are left out of this file on purpose.

### Before (tailvision-01)

- Saved network: one `network={}` block in `/etc/wpa_supplicant.conf` (161 B, md5
  `64d765cf5ccc85b50190101199616c96`, mtime Dec 15), `country=JP`; `wpa_state=COMPLETED`,
  `key_mgmt=WPA2-PSK`, 5200 MHz, wlan0 with an address and the default route, tailscale up.
- Backup: `/etc/wpa_supplicant.conf.orig-609` (same md5; it was already there from the first attempt at
  this item). There is no other tailvision config on the unit: no `/etc/default/tailvision`, no
  `/boot/hotspot-password` (so the hotspot password is `DEFAULT_HOTSPOT_PASSWORD`).
- S96tailvision arguments: none (`/proc/<pid>/cmdline` = `/usr/bin/tailvision`);
  `/etc/init.d/S96tailvision` is byte-identical to `deploy/lichee/S96tailvision`.
- Binary: `/usr/bin/tailvision` md5 `bdbe35176e59c55484d74092d18fa1cf` (6029056 B, mtime Dec 27 02:06).
  This is **not** the `c954e132…` build of the sections above: another install replaced it in between
  (the earlier one is kept on the unit as `tailvision.pre-final`). It has `--hotspot` and
  `--no-usb-setup`, i.e. it is at or after 422c918. It was left as found. `.orig` unchanged (`9c9afa0a…`).

### How the hotspot was raised

A script on the unit, started with `setsid nohup` (ssh is lost while the hotspot is up):

1. `/etc/default/tailvision`: `TAILVISION_ARGS="--hotspot --hotspot-after 1 --hotspot-retry 420"`, then
   `/etc/init.d/S96tailvision restart`. `--hotspot` is needed: since 422c918 the setup hotspot is opt-in.
2. After 25 s, `killall wpa_supplicant` every 2 s until `hostapd` runs (three kills landed: 16:53:03,
   16:53:11, 16:53:24). A single kill is no longer enough, the supervisor restarts the client (F1 fix).
3. A state line every 5 s; once hostapd is gone and wlan0 has its default route for three samples:
   remove `/etc/default/tailvision`, restart S96tailvision. Fallback (not reached): after 900 s remove the
   file and `reboot`.

```
16:52:38 restarted with /usr/bin/tailvision --hotspot --hotspot-after 1 --hotspot-retry 420
16:53:22.147 INFO tailvision::supervisor: no network for 22.625021342s; raising setup hotspot
16:53:50.854 INFO tailvision::supervisor: setup hotspot up ssid="tailvision-01-setup"
16:53:51 hostapd=2399 wpa= dnsmasq=2404,2231 ip4=10.42.0.1/24 defroute=0 type=AP ssid=tailvision-01-setup sta=0 leases=0
   … 82 samples, all type=AP, sta=0, leases=0 …
17:01:00 hostapd=2399 wpa= dnsmasq=2404,2231 ip4=10.42.0.1/24 defroute=0 type=AP ssid=tailvision-01-setup sta=0 leases=0
17:01:00.857 INFO tailvision::supervisor: hotspot: retrying saved networks
17:01:05 hostapd= wpa=1113 ip4= defroute=0 type=managed ssid=<saved>
17:01:09.227 INFO tailvision::supervisor: saved network is back
17:01:11 hostapd= wpa=1113 ip4=<lan>/24 defroute=1 type=managed ssid=<saved>
17:01:21 BACK ON SAVED NETWORK; /etc/default/tailvision removed, S96tailvision restarted
17:01:44 restored cmdline: /usr/bin/tailvision
```

`/run/tailvision/hostapd.conf`: `ssid2="tailvision-01-setup"`, `hw_mode=g`, `channel=6`,
`wpa_key_mgmt=WPA-PSK`. The hotspot was up for 7 min 10 s (16:53:51–17:01:00); the retry fired 430 s
after it came up and the default route was back 10 s later.

### rpi5 (the client side)

- GATE 1: `ip route show default` on rpi5 is `default via <gateway> dev eth0 proto dhcp … metric 100`;
  wlan0 is `disconnected`, tailscale0 up. The ssh session to rpi5 does not depend on wlan0.
- No `iw`, no `dig` on rpi5; scans with `sudo nmcli dev wifi list ifname wlan0 --rescan yes`. A DNS
  query script (python3) and the curl list for `/`, `/api/state` and the eleven
  `CAPTIVE_PROBE_HOSTS` were ready but never started.
- GATE 2: 50 rescans from 16:52:36 (3 s apart) and 12 more from 16:58:03 to 16:59:58, plus one at
  16:57:30. About 49 of the 63 fall inside the window in which the unit reported `type=AP` on channel 6
  (16:53:51–17:01:00); the first ones ran before it was up. Each listed 24–36
  networks, on 2.4 GHz (channels 1–10, **including one channel-6 AP of another network**) and 5 GHz.
  **No SSID containing `tailvision` in any of them.**
- Why: the two boards are not in radio range of each other. After the unit was back, its own
  `wpa_cli scan_results` listed 19 BSSIDs; the rpi5 scans held 36 distinct BSSIDs; **none in common**.
  rpi5 does not see the unit's saved network either.
- Nothing was associated, no NetworkManager connection was created on rpi5 (the list of profiles and
  `/etc/NetworkManager/system-connections/` have the same checksums before and after). The scratch
  directory on rpi5 was removed.

### After (tailvision-01, 17:02:45 UTC)

- `/etc/wpa_supplicant.conf` md5 `64d765cf…` = `.orig-609` (unchanged); `wpa_state=COMPLETED`.
- `/etc/default/tailvision` removed again, cmdline `/usr/bin/tailvision`, S96tailvision unchanged
  (`f00207a3…`), binary `bdbe3517…`, `.orig` `9c9afa0a…`.
- ssh answers on the tailnet; `curl http://tailvision-01/shot.jpg` from rpi5 over the tailnet:
  `code=200 type=image/jpeg size=2067740`. (From the unit itself, 127.0.0.1 still gets 401.)
- No reboot, no power-cycle. Left on the unit: `/root/hs609.log`, `/etc/wpa_supplicant.conf.orig-609`.

### Verdicts

```
route-not-wlan0 (rpi5 default route on eth0, wlan0 disconnected): PASS
hotspot raised on tailvision-01 (--hotspot --hotspot-after 1, killall wpa_supplicant x3; AP, channel 6, 10.42.0.1/24, 7 min 10 s): PASS
AP seen from rpi5: FAIL (63 scans 16:52:36–16:59:58, about 49 of them while the AP was up, never listed; 0 of 19 / 36 BSSIDs in common: out of radio range)
association: NOT RUN (AP not seen)
DHCP lease: NOT RUN (AP not seen)
setup page (http://10.42.0.1/, http://tailvision-01/): NOT RUN (AP not seen)
/api/state: NOT RUN (AP not seen)
probe connectivitycheck.gstatic.com: NOT RUN (AP not seen)
probe connectivitycheck.android.com: NOT RUN (AP not seen)
probe clients3.google.com: NOT RUN (AP not seen)
probe captive.apple.com: NOT RUN (AP not seen)
probe www.msftconnecttest.com: NOT RUN (AP not seen)
probe www.msftncsi.com: NOT RUN (AP not seen)
probe detectportal.firefox.com: NOT RUN (AP not seen)
probe connectivity-check.ubuntu.com: NOT RUN (AP not seen)
probe nmcheck.gnome.org: NOT RUN (AP not seen)
probe network-test.debian.org: NOT RUN (AP not seen)
probe networkcheck.kde.org: NOT RUN (AP not seen)
Join / forget / setup form: NOT RUN (by rule, never submitted)
saved network unchanged (wpa_supplicant.conf md5 = .orig-609): PASS
return via --hotspot-retry (retry at +430 s, default route back +10 s, no hand): PASS
power-cycle used: no
tailvision-01 at the end (ssh, /shot.jpg 200 over the tailnet, normal arguments): PASS
```

The outside-client check of lichee-wifi-board-check.md / lichee-wifi-f3-check.md therefore stays
**NOT RUN**: the farm has a Wi-Fi radio now, but not one within reach of tailvision-01.
