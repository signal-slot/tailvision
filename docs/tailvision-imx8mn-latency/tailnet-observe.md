# tailvision-imx8mn: why the tailnet transfer is slow (plan #635, item tailnet-observe2)

Date: 2026-12-31, 18:45-18:55 UTC, about 10 minutes of measuring. Unit: tailvision-imx8mn (LicheeRV Nano W,
SG2002, riscv64, 128 MB RAM). Read-only: no install, restart, config change, region request or `/debug.jpg`.
Addresses and tailnet names are left out on purpose (`<unit-tailnet-ip>`, `<peer>`).

Where each command ran:

- **On the task machine** (no tailscaled of its own, its route to `<unit-tailnet-ip>` goes through a LAN
  gateway): `curl` of `/shot.jpg`, ssh `dd` both ways, `ip route get`.
- **On the unit** (over ssh): `tailscale version/status/netcheck`, `ip link`, `iw dev wlan0 link`, `ps`,
  /proc samples, `curl` to localhost.
- **Not run:** `tailscale ping` from the task machine (no `tailscale` binary there); `/proc/net/wireless`
  (file absent on the unit's kernel, `iw` was used); the localhost timing of `/shot.jpg` (see 3).

## 1. Path: direct or relayed

- On the unit, `tailscale status` lists every active peer as `direct <ip>:<port>` (8 of 8 active lines
  inspected, one of them an IPv6 direct path). No active peer used a DERP relay. Nearest DERP by
  `tailscale netcheck`: Mumbai; UDP works; `MappingVariesByDestIP: false`.
- The task machine is not a tailnet node. `ip route get <unit-tailnet-ip>` shows it reaches the unit through
  a LAN gateway. The unit's status does not say which peer that gateway is, so **the exact peer on the task
  machine's path is not identified**; the claim is only that the unit's active peers are direct, not relayed.
- Unit `tailscaled` logs show portmap/UPnP discovery chatter repeating at 18:46:06 (router answers
  with a different gateway IP than expected). Noise, not a cause shown by this data.

## 2. tailscaled: version, mode, MTU

- Version 1.104.1 (go1.27.1), riscv64 build.
- Command line: `/usr/sbin/tailscaled --state=/var/lib/tailscale/tailscaled.state --socket=... --port=41641`.
  No `--tun=userspace-networking`, `/dev/net/tun` exists and `tailscale0` is UP: **kernel tun mode**, not
  userspace networking.
- `tailscale0` MTU 1280; `wlan0` MTU 1500.

## 3. Throughput

`/shot.jpg` from the task machine, `curl -w '%{http_code} %{time_starttransfer} %{time_total} %{size_download}'`:

| Run | HTTP | ttfb s | total s | bytes | body KB/s |
|---|---|---|---|---|---|
| 1 | 200 | 4.48 | 15.34 | 1942144 | 179 |
| 2 | 200 | 6.31 | 17.22 | 1950404 | 178 |
| 3 | 200 | 6.17 | 18.08 | 1950326 | 163 |
| 4 (during the sampling in 4) | 200 | 7.50 | 20.81 | 1944613 | 146 |

The body is 1.9 MB today (the earlier docs saw 1.2 MB), and moving it took 10.9-13.3 s after the first byte.
That is 12-15 s of the 15-21 s total. ttfb (service time incl. capture) is 4.5-7.5 s.

ssh `dd if=/dev/zero bs=1M count=4`, raw tailnet path with no tailvision involved (ssh adds its own
overhead):

| Direction | Wall s | KB/s |
|---|---|---|
| unit to task machine, try 1 | 27.7 | 148 |
| unit to task machine, try 2 | 40.2 | 102 |
| task machine to unit | 16.1 | 261 |

So the tailnet path moves 0.1-0.26 MB/s in both directions, with no tailvision work in flight.

Localhost `curl` on the unit to `/shot.jpg` answered `401` (3 of 3, 0.003 s after the first, 53 bytes):
requests from the tailnet are accepted without a key but localhost is not. The access key was not read or
sent, so **the on-unit service time was not measured here**; earlier docs (imx8mn-observe.md) have 4.7-7.1 s.
The ttfb above from the task machine (4.5-7.5 s) is consistent with that.

## 4. Per-second samples on the unit during one transfer (run 4 above)

One `ssh` sampler on the unit, 1 Hz, 22 samples; the `/shot.jpg` request started at about t=3 and finished at
about t=17 (client total 20.8 s, includes the request being sent). Ticks are CLK_TCK (assumed 100 Hz).
Excerpt (full run summarised):

| t | CPU busy / idle ticks (system) | load1 | MemAvailable kB | tailscaled utime/stime | tailscaled RSS kB | tailvision RSS kB |
|---|---|---|---|---|---|---|
| 1 | 321627 / 4986996 | 3.47 | 44056 | 78097 / 43893 | 53060 | 1524 |
| 3 | 321776 / 4987079 | 3.47 | 43604 | 78099 / 43897 | 48100 | 3464 |
| 6 | 322029 / 4987200 | 3.52 | 42028 | 78108 / 43912 | 48840 | 5556 |
| 9 | 322137 / 4987437 | 3.47 | 41572 | 78126 / 43942 | 49204 | 5488 |
| 12 | 322239 / 4987682 | 3.44 | 41248 | 78157 / 43964 | 49644 | 5488 |
| 15 | 322394 / 4987881 | 3.44 | 42272 | 78190 / 43996 | 48972 | 3268 |
| 17 | 322518 / 4988004 | 3.40 | 43752 | 78220 / 44018 | 49336 | (pid gone from list) |
| 22 | 322622 / 4988475 | 3.53 | 44044 | 78233 / 44028 | 49828 | 3120 |

(In the raw sampler the extra `tailscaled` line with 4/5 ticks and 5-19 MB RSS is the `logger -t tailscaled`
helper; it matched the process name and is not the daemon.)

- Over t=1-17 (16 s): tailscaled spent 123 + 125 = 248 ticks = 2.5 s of CPU, **about 15% of one second per second**.
  The whole system was busy 891 ticks and idle 1008 ticks: **about 47% busy, 53% idle**. The CPU was not
  saturated, and tailscaled was not close to being CPU-bound during the transfer.
- tailscaled RSS 47-53 MB, flat. tailvision RSS 1.5-5.6 MB (a plain `/shot.jpg` after the earlier fixes, not a region).
- MemAvailable 41-44 MB, flat: no growth, no OOM seen. Load average 3.4-3.5 before, during and after the
  request. A load of 3.0-3.5 on the idle unit (see 5) came from a restart of `S96tailvision` in flight.
  I did not start it, and its cause was not looked for.

## 5. Wi-Fi link, load, memory

`iw dev wlan0 link` (18:45): connected to the Wi-Fi access point on 2422 MHz (2.4 GHz, 40 MHz),
signal -40 dBm, rx 51.6 MBit/s (HE-MCS 4), tx 206.5 MBit/s (HE-MCS 8). RX 131 MB / TX 169 MB counters.
Idle at start: load 3.03-3.11, MemAvailable 54.8 MB of 130.9 MB, kernel 5.10.4 PREEMPT.
At the start, `S96tailvision restart` was running with a fresh `tailvision` (pid 2158); that is another
item's work on the unit (imx8mn-verify), not mine.

## Conclusion

- **Not the Wi-Fi link**: -40 dBm, 52/206 MBit/s. (imx8mn-observe.md measured 1.6 MB/s from the
  internet over the same `wlan0`, outside the tailnet.)
- **Not the service**: ttfb 4.5-7.5 s; the body then takes 11-13 s.
- **Not a relay, as far as the unit's own peers show**: active peers are direct. This does not prove the
  task machine's own gateway path is direct.
- **Not a tailscaled CPU limit**: it used ~15% of one core's time and the system was 53% idle.
- **Not memory pressure at this moment**: 41-44 MB available, flat.
- What remains: the tun-mode path itself (MTU 1280 over a 1500 Wi-Fi link, kernel tun on a 5.10
  riscv64 SoC with a 100 Hz-class tick), or the task machine's LAN gateway, or loss/RTT on the direct path.
  The data here shows ~0.1-0.26 MB/s in both directions with low CPU on the unit, which looks like a
  latency/loss-limited TCP stream rather than a compute limit. **The bottleneck is therefore "the tailnet
  path to this unit", not yet pinned to one hop.** Not measured, and what would pin it: a tailnet transfer
  to the unit from a peer that is itself a tailnet node (e.g. a second node on the same LAN) against the
  task machine's number; `tailscale ping` RTT and loss to the unit's peer; `ss -ti` retransmits on
  the unit during a transfer; and comparison with tailvision-01 (item tv01-observe2).
- Practical consequence for the client's 124 s cut: a 2 MB body at 0.1-0.2 MB/s is 10-20 s, so transfer
  alone does not reach 124 s; that cut still points at the large-region path (OOM) from imx8mn-observe.md.
