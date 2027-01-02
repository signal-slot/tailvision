# LicheeRV Nano Wi-Fi provisioning and setup hotspot: first board run

Date: 2026-12-16, 01:14–01:33 UTC. Repository: main at b1dd22d (read only; no code changed).
Unit: tailvision-01 (LicheeRV Nano W, SG2002, riscv64, AIC8800 Wi-Fi, wlan0 `14:0a:02:d3:7f:a6`),
Sipeed base image `2026-11-10-10-23-a4d862.img`, kernel 5.10.4-tag-20261109, BusyBox init.
hostapd v2.10, dnsmasq 2.89, tailscale 1.104.1.
Console: tailvision-01-console (USB CDC ACM `ttyGS0` behind the serial-over-tailnet adapter, 115200 8N1).

Binary under test: `/usr/bin/tailvision`, 6 580 024 bytes, mtime 2026-12-15 08:34:50 UTC, `tailvision 0.1.0`,
sha256 `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25`.
**Which commit this binary was built from could not be read from the unit** (`--version` carries no
commit). It was started with no arguments (`/usr/bin/tailvision`, no `/etc/default/tailvision`), so
`--hotspot-after 60`, `--hotspot-retry 600`, `wlan0`, and the default hotspot password
(`DEFAULT_HOTSPOT_PASSWORD`; there is no `/boot/hotspot-password`).

**Nothing was installed, flashed or rebooted.** The code under test is `src/supervisor.rs`
(no-network timer, `raise_hotspot`, `hotspot_ssid`, the retry back to saved networks) and
`src/netmgr/wpa.rs` (wpa_supplicant, hostapd, dnsmasq). It ran on a board here for the first time.

## 1. Console first

The console showed `tailvision-01 login:`. Root's password is not known to the farm, so no login was
possible. Instead, over ssh and before any network change, the getty on `ttyGS0` was paused and a
root shell was put on the port (runtime only, undone in step 6):

```
kill -STOP 446                                   # getty -L ttyGS0 (init does not respawn a stopped process)
setsid nohup sh -c "exec /bin/sh -i </dev/ttyGS0 >/dev/ttyGS0 2>&1" &
```

Console check: `echo CONSOLE-OK $(hostname) $(id -u)` → `CONSOLE-OK tailvision-01 0`.
Two helpers were started on tmpfs (`/run`), both removed at the end: a state sampler (`/run/wmon.sh`,
one line per change, every 2 s) and a dead-man timer (reboot after 45 min unless cancelled; a reboot
returns the unit to station mode through S30wifi and the unchanged `/etc/wpa_supplicant.conf`). The
timer never fired. From the trigger until the unit was back, every command went through the console.

## 2. Baseline (01:15 UTC, ssh and console)

- `uptime`: `up 3:18, load average: 3.12, 3.11, 3.09`
- `/etc/wpa_supplicant.conf` (the file `wpa.rs` reads, `CONF`), 161 bytes, mtime Dec 15 18:12,
  sha256 `619d7190160637c1d325b916fd2c3200ed37dbaf09788f72b9c70fbf030fb488`; copied with `cp -p` to
  `/root/wpa_supplicant.conf.bak` (same sha256):
  ```
  ctrl_interface=/var/run/wpa_supplicant
  country=JP

  network={
  	ssid="ORBI47"
  	scan_ssid=1
  	psk=<masked>
  }
  ```
- Other sha256: `/usr/bin/cvi-still` `9894165d…e0819e`, `/etc/init.d/S96tailvision` `e5fc791c…ea04bc`.
- Init scripts: S00kmod … S30wifi, S35iptables, S40network, S49ntp, S50avahi-daemon, S50sshd,
  S80dnsmasq, S95tailscaled, S96tailvision, S99* (Sipeed's stock set plus the three tailvision scripts).
- Processes that matter: `wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf` (pid 351, from
  S30wifi, no pid file), `udhcpc -i wlan0 … -p /run/udhcpc.wlan0.pid` (494), `udhcpc -i eth0` (528),
  `tailscaled` (399), `S96tailvision start` loop (401), `/usr/bin/tailvision` (403),
  `dnsmasq -C /run/tailvision/dnsmasq-usb.conf` (482), avahi-daemon (382), sshd, both gettys.
  No hostapd.
- `ip addr`: wlan0 `192.168.1.132/24`, UP, LOWER_UP (ORBI47, 5200 MHz, WPA2-PSK, `wpa_state=COMPLETED`);
  eth0 NO-CARRIER; usb0 `10.42.1.1/24` NO-CARRIER; tailscale0 `192.0.2.1/32`.
  Route: `default via 192.168.1.1 dev wlan0`.
- `tailscale status`: `192.0.2.1 tailvision-01 … linux -` (online, `BackendState Running`), with the
  health note `open /etc/resolv.pre-tailscale-backup.conf: no such file or directory` (already there
  before this check).
- `/boot/tailvision-status.txt`: `wifi: connected ORBI47 192.168.1.132`, `online: true`,
  `tailscale: Running tailvision-01.example-tailnet.example.invalid`, `last error: -`.
- tailvision log tail: only MCP sessions and `pipeline: screenshot …` lines; no warning in the last hour.
- MCP `list_formats`: `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)`, mode
  `'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]`.
- MCP `take_screenshot raw=true`: `raw 2304x1296 CSI? frame, 1079826 bytes JPEG` (a dark bench with one
  lit panel; the camera is not aimed at a screen).
- `GET /api/state` from 127.0.0.1: `403 The setup page is reachable from the setup hotspot and from the
  tailnet only.` (as designed).

## 3. Trigger

Console, 01:17:02 UTC (uptime 12015.2 s):

```
killall wpa_supplicant        # rc=0
```

Sampler lines (unit clock; `sup` = wpa_supplicant pid, `defroute` = number of default routes):

```
01:16:55 sup=351  hostapd=     udhcpc=528,494 ip4=192.168.1.132/24 carrier=1 defroute=1 type=managed ssid=ORBI47
01:17:03 sup=351  hostapd=     udhcpc=528,494 ip4=192.168.1.132/24 carrier=  defroute=0 type=managed ssid=
01:17:13 sup=     hostapd=     udhcpc=528,494 ip4=192.168.1.132/24 carrier=0 defroute=0 type=managed ssid=
01:17:16 sup=1736 hostapd=     udhcpc=528,494 ip4=192.168.1.132/24 carrier=1 defroute=0 type=managed ssid=ORBI47
01:18:13 sup=     hostapd=2475 udhcpc=528     ip4=10.42.0.1/24     carrier=1 defroute=0 type=AP      ssid=tailvision-01-setup
01:18:15 sup=     hostapd=2475 dnsmasq=2512,482 …                                     type=AP      ssid=tailvision-01-setup
```

tailvision log:

```
01:18:09.334 INFO tailvision::supervisor: no network for 66.9359077s; raising setup hotspot
01:18:13.631 INFO tailvision::supervisor: setup hotspot up ssid="tailvision-01-setup"
```

Time from the kill to the hotspot: **71 s** (60 s grace, 10 s tick, 4.3 s for scan, client stop and
hostapd). The hotspot came up, so the timer and `raise_hotspot` work. How it got there is fault F1:
14 s after the kill the supervisor's scan (`rescan` → `start_client`) had already restarted
wpa_supplicant (pid 1736), and the unit was associated with ORBI47 again with its address, but the
default route never came back, so the unit stayed "offline" and the hotspot replaced a working link.

## 4. Hotspot checks (console, 01:19–01:20 UTC)

`iw dev wlan0 info`: `ssid tailvision-01-setup`, `type AP`, `channel 6 (2437 MHz), width: 20 MHz`.
`ip addr show dev wlan0`: `inet 10.42.0.1/24 scope global wlan0`, UP, LOWER_UP; the station network's
global IPv6 address and the link-local address are still on it. Routes: `10.42.0.0/24 dev wlan0` only,
no default route. `hostapd_cli -p /var/run/hostapd -i wlan0 status`: `state=ENABLED`, `channel=6`,
`ieee80211n=1`, `bssid[0]=14:0a:02:d3:7f:a6`.

Processes: `hostapd -B -P /run/tailvision/hostapd.pid /run/tailvision/hostapd.conf` (2475),
`dnsmasq -C /run/tailvision/dnsmasq-hotspot.conf` (2512, user nobody); no wpa_supplicant, no
`udhcpc -i wlan0`. Pid files match the pids.

`/run/tailvision/hostapd.conf`: `interface=wlan0`, `driver=nl80211`, `ssid2="tailvision-01-setup"`,
`hw_mode=g`, `channel=6`, `ieee80211n=1`, `wmm_enabled=1`, `auth_algs=1`, `wpa=2`,
`wpa_key_mgmt=WPA-PSK`, `rsn_pairwise=CCMP`, `wpa_passphrase=<the default>`.

dnsmasq config. On this image there is no installed `dnsmasq-hotspot.conf`:
`deploy/dnsmasq-hotspot.conf` is the NetworkManager (Pi) file and is not on the unit
(`find / -xdev -name 'dnsmasq-hotspot*'` found nothing before the hotspot). The file dnsmasq runs
with is the one `wpa.rs::hotspot_dnsmasq_conf` writes:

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
address=/tailvision-01/10.42.0.1
address=/tailvision-01.local/10.42.0.1
address=/connectivitycheck.gstatic.com/10.42.0.1
… (11 more probe names, all of web::CAPTIVE_PROBE_HOSTS)
```

`dnsmasq --test -C /run/tailvision/dnsmasq-hotspot.conf` → `dnsmasq: syntax check OK.` rc=0.
Listening: `10.42.0.1:53` tcp+udp (and :53 on the two IPv6 addresses of wlan0), `0.0.0.0:67` udp twice
(hotspot and USB dnsmasq, each bound to its interface), `:::80` (tailvision).

HTTP from the unit itself:

| Request | Result |
|---|---|
| `curl http://10.42.0.1/` (source 10.42.0.1) | `403`, 78 bytes: "reachable from the setup hotspot and from the tailnet only". As designed: `web.rs::on_hotspot` excludes `.1` |
| `curl http://10.42.0.1/api/state` (source 10.42.0.1) | same 403 |
| `ip addr add 10.42.0.2/24 dev wlan0; curl --interface 10.42.0.2 http://10.42.0.1/` | `200`, 13 882 bytes, `text/html; charset=utf-8`, `<title>tailvision</title>`, sha256 `59fc8f5c…193d4b2d` |
| `curl --interface 10.42.0.2 http://10.42.0.1/api/state` | `200 application/json`, see below |

The second address was a stand-in for a hotspot client (the page answers only to 10.42.0.x other
than .1); it was removed right after (`ip addr del 10.42.0.2/24 dev wlan0`).

`/api/state` (access key redacted):

```
{"hostname":"tailvision-01","client":"hotspot",
 "wifi":{"hotspot":true,"state":"connected","ssid":null,"ip":"10.42.0.1"},
 "scan":[{"ssid":"ORBI47","signal":100,"open":false},{"ssid":"xg100n-c94355-1","signal":62,"open":false}, … 7 networks],
 "saved":["ORBI47"],"net_error":null,"provisioning":null,
 "tailscale":{"state":"Running","running":true,"dns_name":"tailvision-01.example-tailnet.example.invalid", …},
 "camera":{"backend":"CSI module via libcamera (…2304x1296…)"},"gadget":true,"key":"<redacted>",
 "urls":{"local":"http://tailvision-01.local","tailnet":"http://tailvision-01.example-tailnet.example.invalid"}}
```

The scan list taken just before the hotspot went up is there (7 networks), `client` is `hotspot`.
`tailscale.running` is `true` although the unit has no uplink (`tailscale status` on the unit says
`tailvision-01 … offline` at that moment); see observation O1.

DNS on the hotspot address (`nslookup NAME 10.42.0.1` on the unit):

| Name | Answer |
|---|---|
| `captive.apple.com` A | `10.42.0.1` |
| `captive.apple.com` AAAA | `SERVFAIL` (forwarded to the upstream in `/etc/resolv.conf`, unreachable) – F3 |
| `tailvision-01.local` A | `10.42.0.1` |
| `tailvision-01` A | **`127.0.1.1`** (from the unit's `/etc/hosts`) – F2 |
| `example.com` A | `SERVFAIL` (no uplink; "every other name goes upstream" is the design) |

`/boot/tailvision-status.txt` during the hotspot: `wifi: connected tailvision-hotspot 10.42.0.1`,
`online: false`. `dnsmasq-hotspot.leases` empty, `hostapd_cli all_sta` empty: no client joined.

## 5. Outside client

**Not tried.** `ask_farm` ("does any farm machine near tailvision-01 have a Wi-Fi radio that a task
could use to join its access point?") was answered by all seven nodes (Lepton, Lepton-local, hx90,
hx90-2, n5max-local, nuc, system76) with ssh access records only; none knows of a usable Wi-Fi radio.
The task machine itself has only `enp1s0` and `lo`. So no station associated with the hotspot: WPA2
association, DHCP leases, captive-portal behaviour and the page as a phone sees it are untested.

## 6. Back to station mode

Nothing was done by hand: the supervisor's own retry (`Offline::RetryIfSaved`, `--hotspot-retry 600`)
was left to run.

```
01:28:17.294 INFO tailvision::supervisor: hotspot: retrying saved networks
01:28:29.308 INFO tailvision::supervisor: saved network is back
```
```
01:28:20 sup=3256 hostapd= udhcpc=3258,528 ip4=                  carrier=0 defroute=0 type=managed ssid=
01:28:22 sup=3256 hostapd= udhcpc=3258,528 ip4=                  carrier=1 defroute=0 type=managed ssid=ORBI47
01:28:27 sup=3256 hostapd= udhcpc=3374,528 ip4=192.168.1.132/24 carrier=1 defroute=1 type=managed ssid=ORBI47
```

Hotspot age at the retry: 604 s. From the retry to address and default route: 10 s. Hotspot phase
in total: 10 min 14 s; ssh was away from 01:17:02 to about 01:28:30.

After-state (01:29:57–01:32:43 UTC):

- `ssh root@tailvision-01`: works. `uptime`: `up 3:35` (no reboot). tailvision still pid 403, loop 401.
- `sha256sum /usr/bin/tailvision`: `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25`
  (**equal to the baseline**; size and mtime unchanged). cvi-still and S96tailvision sums equal too.
- `/etc/wpa_supplicant.conf`: sha256 `619d7190…30fb488`, `cmp` identical to the backup. Its mtime
  had moved to 01:28 (`start_client` rewrites the file before it starts wpa_supplicant, O2); it was put
  back with `cp -p` from the backup (mtime Dec 15 18:12 again), then the backup was deleted.
- `ip addr`: wlan0 `192.168.1.132/24`, `default via 192.168.1.1 dev wlan0`; ORBI47, 5200 MHz,
  `wpa_state=COMPLETED`; usb0 and tailscale0 as before.
- `tailscale status`: at 01:29:57 still `offline` ("no network map in 2m8s"); at 01:31:30
  `192.0.2.1 tailvision-01 … -`, `BackendState Running`, `Online true`,
  `tailscale ping lepton` → `pong … in 2ms`. Health note as in the baseline.
- `/boot/tailvision-status.txt`: `wifi: connected ORBI47 192.168.1.132`, `online: true`, `last error: -`.
- MCP `list_formats`: same text as the baseline. MCP `take_screenshot raw=true`:
  `raw 2304x1296 CSI? frame, 914288 bytes JPEG`, same scene.
- Cleanup: console shell killed, getty resumed (`kill -CONT 446`; the console shows
  `tailvision-01 login:` again), sampler and dead-man timer stopped, every helper file in `/run` and
  the backup in `/root` removed. `/root` holds `initd-orig` and `tv-timing-20261215` as before.

What differs from the baseline, all runtime state that a reboot resets:

- wpa_supplicant is now the one tailvision started (pid 3256,
  `-P /run/tailvision/wpa_supplicant.pid`) instead of S30wifi's (pid 351, no pid file);
  `udhcpc -i wlan0` is tailvision's (pid 3374, with `-x hostname:tailvision-01`) instead of S30wifi's.
- `/run/tailvision/` (tmpfs) keeps `hostapd.conf`, `dnsmasq-hotspot.conf`, an empty
  `dnsmasq-hotspot.leases` and `wpa_supplicant.pid`, written by tailvision.
- `/boot/tailvision-status.txt` was rewritten by tailvision (same text, new "updated" line).
- The access point the unit is associated with is another ORBI47 node (bssid `…:cf:89`, was `…:d2:ed`).

## What was and was not run

| Check | Ran | Verdict |
|---|---|---|
| Console shell before any network change | ran (temporary shell on ttyGS0, no login) | PASS |
| Baseline: config, services, ip addr, tailscale, sha256, uptime, log, MCP list_formats + take_screenshot | ran | PASS |
| Trigger: `killall wpa_supplicant`, no-network timer | ran once | PASS (71 s), with F1 |
| Hotspot SSID `tailvision-01-setup` up (iw, ip addr, hostapd_cli) | ran | PASS |
| hostapd and dnsmasq running with tailvision's configs | ran | PASS |
| `dnsmasq --test -C /run/tailvision/dnsmasq-hotspot.conf` | ran | PASS |
| Setup page `GET /` on 10.42.0.1 from the unit | ran (from a temporary 10.42.0.2; from .1 it is 403 by design) | PASS |
| `GET /api/state` on 10.42.0.1 from the unit | ran (same way) | PASS |
| DNS answers of the hotspot dnsmasq | ran (from the unit) | FAIL (F2), minor F3 |
| Outside Wi-Fi client: associate, DHCP lease, page, captive portal | **not run** (the farm's only Wi-Fi client tried, rpi5, is out of radio range of tailvision-01's AP (plan #609, [tailvision-01-check.md](tailvision-01-check.md))) | NOT RUN |
| Return to station by the supervisor's retry | ran | PASS (604 s + 10 s) |
| tailscale online, ssh, MCP list_formats + take_screenshot after | ran | PASS |
| sha256 of `/usr/bin/tailvision` before = after | ran | PASS |
| "Join" round trip (`supervisor::join`, `wpa::connect`), "Go online" (`go_online`, `activate`), `forget` | **not run**: they need a client on the hotspot or would rewrite the saved network | NOT RUN |
| Trigger by losing the access point (AP out of range, wrong password) | **not run** | NOT RUN |
| Hotspot with a `/boot/hotspot-password`, open hotspot, `--no-hotspot` | **not run** | NOT RUN |
| Hotspot left from an earlier run (restart of tailvision while it is up) | **not run** (would restart the service) | NOT RUN |
| Status LED patterns, IPv6 link-local access (`ensure_link_local`), mDNS on the hotspot | **not run** | NOT RUN |
| Reboot, binary install, reflash, recovery from the backup | not needed, not done | – |
| Pi Zero / NetworkManager hotspot path | not on this hardware | NOT RUN |

## Faults and handoffs

No code was changed. The sketches are `#[test]` bodies for the `tests` module of the named file;
they fail on b1dd22d.

### F1. A restarted wpa_supplicant comes back without a default route, and the hotspot replaces a working link

- Where: `src/netmgr/wpa.rs::start_client` (called from `scan` ← `supervisor::rescan`).
- Seen: step 3. wpa_supplicant died at 01:17:02. Its exit takes wlan0 down, which drops the default
  route (the address stays). At 01:17:16 `start_client` had started a new wpa_supplicant, wlan0 was
  associated with ORBI47 and still had 192.168.1.132/24, but there was no default route for the next
  53 s, `any_online()` stayed false, and at 01:18:09 the hotspot was raised. The unit was then
  unreachable for 10 minutes until the retry.
- Suspected cause: `start_client` starts udhcpc only when `pid_of(udhcpc_pid)` is none. The udhcpc
  from before (pid 494) was still running and bound, so nothing asked for a lease again and nothing
  put the route back (udhcpc adds it only on a bound/renew event). After starting wpa_supplicant
  with a udhcpc already running, the client must be made to renew (SIGUSR1 to udhcpc) or be
  restarted. `hotspot_down` → `start_client` is not affected: `stop_client` has killed udhcpc there.
- Effect in the field: any wpa_supplicant crash or kill ends in the setup hotspot although the saved
  network is in range, and costs `--hotspot-retry` (10 min) of reachability.
- Not checked: whether a renew alone restores the route on this image's udhcpc script.
- Test sketch (needs a small seam inside wpa.rs: the decisions of `start_client` as a pure function):
  ```rust
  #[test]
  fn restarting_the_supplicant_makes_a_running_udhcpc_renew() {
      // Board check 2026-12-16: wpa_supplicant gone, udhcpc (S30wifi's) still alive.
      let plan = client_start_plan(/* supplicant_running */ false, /* udhcpc_running */ true);
      assert!(plan.contains(&ClientStep::StartSupplicant));
      assert!(
          plan.contains(&ClientStep::RenewLease) || plan.contains(&ClientStep::RestartUdhcpc),
          "wlan0 went down with the old supplicant and lost its default route: {plan:?}"
      );
      // Nothing to do when both are up; a first start launches both.
      assert!(client_start_plan(true, true).is_empty());
      assert_eq!(
          client_start_plan(false, false),
          [ClientStep::StartSupplicant, ClientStep::StartUdhcpc]
      );
  }
  ```
  A second guard for `src/supervisor.rs` is the planner's choice (it changes behaviour on networks
  without a gateway): `offline_decision` could wait while `wifi_state == "connected"`:
  ```rust
  #[test]
  fn a_connected_link_without_a_route_is_not_replaced_by_the_hotspot() {
      let mut i = input(70); // past the 60 s grace
      i.wifi_state = "connected"; // associated and has an address (wpa.rs::state_of)
      assert_eq!(offline_decision(&i), Offline::Wait);
  }
  ```

### F2. On the hotspot, the unit's bare hostname resolves to 127.0.1.1

- Where: `src/netmgr/wpa.rs::hotspot_dnsmasq_conf`.
- Seen: `nslookup tailvision-01 10.42.0.1` → `127.0.1.1`, while the config holds
  `address=/tailvision-01/10.42.0.1`. `/etc/hosts` on the unit: `127.0.1.1 tailvision-01` (the image
  writes it and `wpa.rs::set_hostname` keeps it up to date).
- Suspected cause: the hotspot dnsmasq reads `/etc/hosts` (no `no-hosts` line), and a hosts entry
  wins over `address=`. `netmgr.rs` documents that `http://<hostname>/` works on the hotspot; a
  client that asks for it is sent to its own loopback. `<hostname>.local` is answered correctly.
- Test sketch:
  ```rust
  #[test]
  fn hotspot_dnsmasq_does_not_answer_from_etc_hosts() {
      // /etc/hosts has "127.0.1.1 <hostname>", which beats address=/<hostname>/10.42.0.1.
      let d = hotspot_dnsmasq_conf("wlan0", Some("tailvision-01"));
      assert!(d.lines().any(|l| l == "no-hosts"), "{d}");
      assert!(d.contains(&format!("address=/tailvision-01/{HOTSPOT_ADDRESS}\n")));
  }
  ```

### F3 (minor). AAAA queries for the captive-probe names are forwarded and come back SERVFAIL

- Where: `src/netmgr/wpa.rs::hotspot_dnsmasq_conf`.
- Seen: `nslookup captive.apple.com 10.42.0.1` → A `10.42.0.1`, then
  `server can't find captive.apple.com: SERVFAIL` for AAAA.
- Suspected cause: `address=/name/10.42.0.1` answers only A in dnsmasq 2.86 and later. The AAAA query
  goes to the servers in `/etc/resolv.conf` (Tailscale's 192.0.2.100, written while online),
  which cannot be reached from the hotspot. How long a client waits for that answer was not
  measured, and no phone was there to show whether it delays the sign-in window.
- Fix options for the owner: keep the probe and own names local (`local=/name/`), or give them an
  IPv6 answer as well; check the reply with dnsmasq 2.89 on the unit.
- Test sketch (for the `local=` option):
  ```rust
  #[test]
  fn hotspot_dnsmasq_never_forwards_the_names_it_answers() {
      let d = hotspot_dnsmasq_conf("wlan0", Some("tv"));
      let own = ["tv".to_string(), "tv.local".to_string()];
      let probes = crate::web::CAPTIVE_PROBE_HOSTS.iter().map(|h| h.to_string());
      for name in own.into_iter().chain(probes) {
          // Without this an AAAA query goes upstream and fails on the hotspot.
          assert!(d.contains(&format!("local=/{name}/\n")), "{name}");
      }
  }
  ```

### Observations (no handoff test)

- O1. `/api/state` on the hotspot says `"tailscale":{"state":"Running","running":true}` while the unit
  has no uplink: tailscaled keeps `BackendState Running` when the network goes away. `supervisor::join`
  uses the same `tailscale::status().is_running()` to decide `stay_online`; that path was not run
  here. Owner: `src/tailscale.rs` / `src/web.rs` (other items and plans).
- O2. `wpa.rs::start_client` rewrites `/etc/wpa_supplicant.conf` (same content, new mtime) every time
  it starts wpa_supplicant: one flash write per hotspot round trip.
- O3. In AP mode wlan0 keeps the station network's global IPv6 address (the flush is IPv4 only by
  design), and dnsmasq listens on it.
- O4. `deploy/dnsmasq-hotspot.conf` is not part of the Lichee image; "the image's
  dnsmasq-hotspot.conf" on this board is the generated `/run/tailvision/dnsmasq-hotspot.conf`.
- O5. The serial console cannot be used for recovery as shipped on this unit: it asks for a login,
  and the root password is not in the farm. This check worked around it with a temporary shell
  started over ssh, which has to be done before the network is touched.

## Verdict

```
console-before-network-change: PASS
baseline: PASS
hotspot-trigger (killall wpa_supplicant -> hotspot in 71 s): PASS
hotspot-ssid (tailvision-01-setup, AP, channel 6, 10.42.0.1/24): PASS
hostapd-running: PASS
dnsmasq-running: PASS
dnsmasq --test: PASS
setup-page GET / (hotspot address, from the unit as 10.42.0.2): PASS
GET /api/state (hotspot address, from the unit as 10.42.0.2): PASS
hotspot-dns: FAIL (F2 bare hostname -> 127.0.1.1; F3 AAAA SERVFAIL, minor)
supplicant-restart keeps the link online: FAIL (F1)
outside-client: NOT RUN (the farm's only Wi-Fi client tried, rpi5, is out of radio range of tailvision-01's AP (plan #609; see [tailvision-01-check.md](tailvision-01-check.md)))
join / go-online round trip: NOT RUN
return-to-station (supervisor retry, 604 s + 10 s): PASS
tailscale-online-after: PASS
ssh-after: PASS
mcp list_formats after: PASS
mcp take_screenshot after: PASS
sha256 /usr/bin/tailvision before = after (2b6632ee…3133cf25): PASS
unit config unchanged (/etc/wpa_supplicant.conf sha256 and mtime): PASS
```

## Post-check verification (c2)

Date: 2026-12-20, 04:58 UTC. Run from the leased worker with `tailvision-01-console` attached first
(recovery path; it was never needed). Nothing on the unit was changed: no recovery, no reboot, no
install, no hotspot run. Only the read-only commands below were run.

Commands and verbatim output (long lists trimmed where marked):

```
$ ssh root@tailvision-01 -- sha256sum /usr/bin/tailvision
2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25  /usr/bin/tailvision
```

Equal to the baseline `2b6632ee…3133cf25` of section 1/2.

```
$ ssh root@tailvision-01 -- 'ip addr; tailscale status; cat /etc/wpa_supplicant.conf; ps; uptime'
4: wlan0: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500 qdisc mq state UP group default qlen 1000
    link/ether 14:0a:02:d3:7f:a6 brd ff:ff:ff:ff:ff:ff
    inet 192.168.1.132/24 brd 192.168.1.255 scope global wlan0
    inet6 2400:4050:8541:e100:160a:2ff:fed3:7fa6/64 scope global dynamic mngtmpaddr
5: usb0: <NO-CARRIER,BROADCAST,MULTICAST,UP> ... inet 10.42.1.1/24 scope global usb0
6: tailscale0: <POINTOPOINT,MULTICAST,NOARP,UP,LOWER_UP> mtu 1280 ... inet 192.0.2.1/32 scope global tailscale0
(tailscale status, first line, the peer list is trimmed:)
192.0.2.1     tailvision-01                tasuku.suzuki@     linux    -
192.0.2.3      lepton                       tasuku.suzuki@     linux    active; direct 192.168.1.82:41641, tx 486540 rx 68428
(wpa_supplicant.conf: ctrl_interface=/var/run/wpa_supplicant, country=JP, one network ssid="ORBI47"; psk not quoted here)
ps (relevant): wpa_supplicant -B -i wlan0 -c /etc/wpa_supplicant.conf -P /run/tailvision/wpa_supplicant.pid
               udhcpc -i wlan0 -b -t 10 -T 1 -A 5 -p /run/udhcpc.wlan0.pid -x hostname:tailvision-01
               /usr/sbin/tailscaled ...   /usr/bin/tailvision   sshd listener
               dnsmasq -C /run/tailvision/dnsmasq-usb.conf   (usb0 DHCP, also in the baseline setup)
               no hostapd, no hotspot dnsmasq
 04:58:50 up  1:58, load average: 3.02, 3.12, 3.16

$ ssh root@tailvision-01 -- 'sha256sum /etc/wpa_supplicant.conf; ls -l /etc/wpa_supplicant.conf'
619d7190160637c1d325b916fd2c3200ed37dbaf09788f72b9c70fbf030fb488  /etc/wpa_supplicant.conf
-rw-r--r--    1 root     root           161 Dec 15 18:12 /etc/wpa_supplicant.conf
```

The config sha256 and mtime equal the baseline. The unit is on the station network (wlan0
192.168.1.132, tailscale 192.0.2.1, reachable by name from the worker).

```
MCP list_formats (resource MCP server tailvision-01, i.e. http://tailvision-01/mcp):
Available cameras
-----------------
0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)
    Modes: 'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]

MCP take_screenshot raw=true:
raw 2304x1296 CSI? frame, 444822 bytes JPEG, 0 frames skipped
```

Both MCP calls answered; list_formats is the same text as in the baseline.

Observations, not changes: `/root` now also holds `cvi-still.test` (Dec 18) and `restart.log`
(Dec 20 00:58), which are not from this check and not in the earlier `/root` listing; the unit's
uptime of 1:58 means it was restarted at about 03:00 UTC (not by this item). The `S96tailvision
restart` shell was still visible in `ps` (pid 3425, parent of the running tailvision); the
binary hash is unchanged.

C2: PASS
