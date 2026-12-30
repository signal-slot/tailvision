# tailvision-imx8mn latency: observation and first diagnosis (plan #635, item imx8mn-observe)

Date: 2026-12-30, 03:45–04:05 UTC. Unit: tailvision-imx8mn (LicheeRV Nano W, SG2002, riscv64, 128 MB RAM,
no swap), SD image built from main on 2026-12-27. Task machine: the connected task machine (8 CPUs, no
tailscaled of its own; its route to the unit's tailnet address goes through a gateway on the local
network, which is `ms-a2-win-02` in the unit's tailscale logs). Repository tip while writing: `0d6556451eb7`.

**Read-only, with one unavoidable side effect.** Nothing was installed, configured, calibrated or
restarted by hand: no `calibrate_camera`, `manual_corners`, `tap`, `swipe`, `type_text`, `press_key`,
`record`, no `/api/*`, and the access key was never read or printed (the tailnet `/mcp`, `/shot.jpg`
and `/debug.jpg` answered without it, as in check.md). ssh as `root` to the unit worked (tailscale ssh).
**But the large-region request twice made the kernel OOM-kill `tailvision`** (section 3); the supervisor
`S96tailvision` started it again each time, so the unit's tailvision process is a new one (pid 1743, up
since 03:52:49) and its in-memory state (cached corners) was reset. Nothing else changed. Tailnet name and
address are written `<unit>` / `<unit-ip>`, as check.md does. Tailvision-01 and other boards were not
touched; those are other items of the plan.

## Summary (first diagnosis)

1. **The service time is not the problem.** `GET /shot.jpg` is 4.7–7.1 s from the unit to itself; the
   pipeline stages in syslog add up to 11–13 s for a screenshot. Today's `/shot.jpg` from the task
   machine took 10.2–10.9 s (3 of 3) and 39.8 s (1 more): the 30–69 s of check.md **reproduced once**.
2. **The extra seconds are transfer through the tailnet.** The time to first byte from the task machine
   is the service time (4.7–5.9 s). The rest is the 1.2 MB body at **31–122 KB/s**. The same unit pulls
   3 MB from the internet over `wlan0` (outside the tailnet) at **1.6 MB/s**, and the Wi-Fi is strong
   (−40 dBm, 258/229 MBit/s, 0 errors, 0 drops, 2 ms to the router). The raw tailnet path (ssh `dd`, no
   tailvision) gave 31–138 KB/s, and 23–36 KB/s on a later try. So the cause is **tailscaled on the unit
   plus the tailnet path (direct, but 23–260 ms RTT jitter)**, not the Wi-Fi link and not the pipeline.
   Why exactly is open (see "Not decided").
3. **The large region is lost because the unit runs out of memory.** `region=[330,260,1410,1250]` got
   the process OOM-killed 2 of 2 times, ~8 s after the call, with an empty reply (the connection is closed
   without a JSON-RPC answer). The unit has 128 MB, ~48 MB RSS is `tailscaled`, and `tailvision` peaks
   near 55 MB anon when it dies. "MemAvailable ≈ 50 MB" in `/proc/meminfo` is not real headroom (see 3).
   The 124 s cut of check.md is therefore most likely a death plus the client waiting on a closed or
   restarted service, not a long computation. That is a hypothesis for the 124 s number; the 8 s
   death is measured.
4. The installed binary is **not** the main tip: sha256 differs, build dates differ (see 6). Nothing
   suggests a regression: the stage times (capture 4.4 s, decode 0.9 s, detect 2.8–5.4 s, warp+encode
   0.3–4.7 s) are the same on every call of the day, including calls from before this session.

## 1. Timings from the task machine

`curl -s -w '%{http_code} %{time_connect} %{time_starttransfer} %{time_total} %{size_download} %{speed_download}'`,
20–30 s idle gap between calls, `--max-time` 200–300 s (nothing was cut). `ttfb` = time to first byte.

| UTC | Request | HTTP | connect s | ttfb s | total s | bytes | speed B/s |
|---|---|---|---|---|---|---|---|
| 03:46:15 | `/shot.jpg` 1 | 200 | 0.033 | 5.25 | 10.91 | 1257863 | 115346 |
| 03:46:47 | `/shot.jpg` 2 | 200 | 0.034 | 4.93 | 10.34 | 1261503 | 122050 |
| 03:47:17 | `/shot.jpg` 3 | 200 | 0.033 | 4.68 | 10.17 | 1237698 | 121645 |
| 03:47:54 | `/debug.jpg` 1 | 200 | 0.034 | 16.82 | 21.67 | 1061211 | 48980 |
| 03:48:41 | `/debug.jpg` 2 | 200 | 0.036 | 15.51 | 20.80 | 859052 | 41305 |
| ~04:00 | `/shot.jpg` 4 (after the build on this host ended) | 200 | – | 5.86 | **39.78** | 1235588 | 31058 |

MCP `tools/call take_screenshot`, posted by curl as JSON-RPC to `/mcp` (streamable HTTP, SSE reply), with
the whole call timed; the client timeout was 250–300 s. The reply is one SSE event with the base64 image.

| UTC start | Arguments | Wall s | Reply bytes | Result |
|---|---|---|---|---|
| 03:49:42 | `{}` | 22.4 | 1230605 | image |
| 03:50:38 | `{}` | 18.8 | 1147284 | image |
| 03:51:28 | `region=[470,350,1310,1120]` | 13.1 | 244905 | image |
| 03:52:12 | `region=[330,260,1410,1250]` | **8.1** | **28** (headers+empty event only) | **no answer; tailvision OOM-killed 03:52:18** |
| 03:52:43 | `region=[330,260,1410,1250]` (repeat) | **8.0** | **28** | **no answer; OOM-killed again 03:52:49** |

The calls after the kills were not slowed by an abandoned call: the process (and its camera lock) was
gone and `S96tailvision` restarted it within 4 s (log: new `listening bind=[::]:80` at 03:52:22 and
again after 03:52:49). No call was cut by the client at ~124 s in this session, so the 124 s number was
not reproduced as a cut; the early death was.

Service stages logged by `tailvision::pipeline` (syslog), same calls as the table, sum vs the wall time:

| Log time | Call | capture / decode / detect / warp_encode ms | Sum s | Wall s (table) |
|---|---|---|---|---|
| 03:49:55 | plain 1 | 4546 / 861 / 2791 / 4681 | 12.9 | 22.4 |
| 03:50:52 | plain 2 | 4589 / 865 / 2993 / 4347 | 12.8 | 18.8 |
| 03:51:40 | region small | 4365 / 883 / 5406 / 695 | 11.3 | 13.1 |

Older calls on this unit before the session (not mine): 02:53 4426/884/5344/3792, 03:04 4526/874/3753/360,
03:15 4479/874/2802/3797, 03:24 4475/858/4152/347, 03:36 4369/880/2919/2880 (all `source=Auto`). The large
region logs nothing (killed before the line). The difference wall − sum (3–9 s for 0.9–1.2 MB bodies, 1.7 s
for 0.18 MB) is the transfer.

## 2. Timings on the unit (ssh, curl to the unit's own tailnet address)

Run over `ssh root@<unit>` with a script piped in, `curl ... http://<unit-ip>/shot.jpg`. Loopback was not
used (401 without key, as in lichee-pipeline-timing.md); the tailnet address answers locally.

| UTC | Request | HTTP | connect s | ttfb s | total s | bytes | speed B/s |
|---|---|---|---|---|---|---|---|
| 03:53:11 | `/shot.jpg` | 200 | 0.0015 | 7.06 | 7.08 | 1245107 | 175765 |
| 03:53:38 | `/shot.jpg` | 200 | 0.0025 | 4.71 | 4.74 | 1252743 | 264357 |
| 03:54:03 | `/debug.jpg` | 200 | 0.0015 | 15.79 | 15.84 | 1034169 | 65278 |

So the service time of `/shot.jpg` is **4.7–7.1 s** (docs/lichee-pipeline-timing.md: 2.0–2.4 s on
tailvision-01, which I did not measure here) and of `/debug.jpg` 15.8 s, with the body costing nothing on
the unit itself. Task machine minus unit: `/shot.jpg` +5.4 s, `/debug.jpg` +5.0 s at ~+0.2–0.6 s ttfb,
which is the network. An MCP `take_screenshot` from the unit to its own `/mcp` with the large region was
**not run**: it would have repeated the OOM kill, which was already shown twice from the task machine.

Throughput without tailvision (separately, to find who is slow):

| What | Result |
|---|---|
| unit `curl https://speed.cloudflare.com/__down?bytes=3000000` over `wlan0` (no tailnet) | 3000000 B in 1.87 s, **1.60 MB/s**, ttfb 0.61 s |
| unit to task machine, `ssh root@<unit> dd if=/dev/zero bs=64k count=64` (4 MiB over the tailnet) | 30.4 s = **138 KB/s** |
| same, 2 MiB, with `top` sampling on the unit | 67.9 s = **31 KB/s**; `tailscaled` 58% 15% 25% 36% 18% CPU in the samples, system idle 25–90% |
| same, 1 MiB twice, after the host build ended | 44.9 s and 29.4 s = **23 and 36 KB/s** |
| task machine `ping` to the unit's tailnet address, 20 × 56 B | 0% loss, rtt min/avg/max 22.7 / 50.9 / 263.6 ms |
| same, 20 × 1200 B | 0% loss, rtt 40.7 / 82.5 / 204.9 ms |
| unit `ping -s 1200` to its router 192.168.0.1 | 0% loss, 1.39 / 1.99 / 2.53 ms |
| `curl -w %{time_connect}` over the tailnet | 0.033 s |

The ssh dd numbers are throughput through `tailscale ssh` on top of the tailnet and include its own
cost, so they are a lower bound for the path, not the same stream as HTTP. They do show the same
order of magnitude and the same variation (23–138 KB/s) as `/shot.jpg`'s 31–122 KB/s.

## 3. State on the unit

### Wi-Fi link (`iw dev wlan0 link`, `station dump`)

```
Connected to 5c:ff:a9:4e:12:f6 (on wlan0)   SSID: SPWH_L14_4E12F6   freq: 2442
RX: 643614305 bytes (4230413 packets)  TX: 2328662000 bytes (5011710 packets)
signal: -40 dBm
rx bitrate: 258.0 MBit/s 40MHz HE-MCS 10 HE-NSS 1 HE-GI 0 HE-DCM 0
tx bitrate: 229.4 MBit/s 40MHz HE-MCS 9 HE-NSS 1 HE-GI 0 HE-DCM 0
```

`ip -s link show wlan0` at 04:03: RX/TX errors 0, dropped 0, missed 0, carrier 0. `/proc/net/wireless`
does not exist on this kernel. dmesg shows the unit reconnected to the AP once at kernel time 294329 s
(`rwnx_send_sm_connect_req ... connect to SPWH_L14_4E12F6`, twice, ~10 s apart), about 20 minutes before
the session; nothing during it. Route: `default via 192.168.0.1 dev wlan0`; `eth0` is DOWN.

### Tailnet path

`tailscale ping -c 3` from the unit: `lepton` direct via a public address, 37 ms; `xps139340` direct, 31 ms;
`hx90` direct, 1.545 s (first packet, hole punching); `ms-a2-win-02` (the gateway that fronts the task
machine) **direct** via `133.165.181.243:57197`, 47 ms and 170 ms on two runs; `tailvision-01` **via
DERP(tok)**, 35–83 ms, "direct connection not established". So the path between the unit and the task
machine is **direct (not relayed)**, RTT 23–260 ms with jitter, TCP connect 33 ms.
`tailscale netcheck`: UDP true, IPv4 and IPv6 yes, PortMapping UPnP, nearest DERP Tokyo 45.9 ms.
`tailscale status` health: `open /etc/resolv.pre-tailscale-backup.conf: no such file` (DNS config),
"some peers advertise routes but --accept-routes is false". `tailscale0` MTU 1280. `tcp_rmem` 4096 131072
1008672, `tcp_wmem` 4096 16384 1008672, `rmem_max`/`wmem_max` 212992, congestion control cubic.
A UPnP gateway reply from another host (`192.168.0.92`, same ssdpd UUID as this unit) shows a second unit
with the same image on the same Wi-Fi; it was not touched.

### CPU, load, memory (idle and during requests)

* `uptime`: up 3 days 10:02; load average 3.1–3.8 **while idle**. `top`: 83–90% idle. The load is three
  kernel threads in uninterruptible sleep (`ps` state `DW`): `cvitask_isp_pre`, `cvitask_isp_bla`,
  `cvitask_isp_err` (ISP driver), counted into the load average; plus `aicwf_busrx_thr` (Wi-Fi bus RX
  thread) at ~8% CPU constantly. So load 3+ is not CPU saturation.
* `MemTotal 130868 kB`; idle: MemFree 4–10 MB, **MemAvailable ~50 MB**, Cached ~47 MB, AnonPages 39 MB,
  Buffers ~1 MB, Slab 19.7 MB, no swap (`/proc/swaps` empty), `overcommit_memory=0`, `Committed_AS`
  216800 kB vs `CommitLimit` 65432 kB. No `/proc/pressure`.
* At the OOM (first kill, 03:52:18): `active_file:8 inactive_file:7` pages, `inactive_anon:22899` pages
  (91 MB), `free:356`, `min_free_kbytes` 1432. The "Cached" of `/proc/meminfo` (47 MB) is **not** file
  cache that the kernel can drop (only ~60 KB of file pages were left): "MemAvailable ≈ 50 MB" overstates
  the headroom by about that amount. 65024 pages RAM, 32307 reserved.
* Process memory (`/proc/<pid>/status`): `tailscaled` **VmRSS 48.8 MB (VmHWM 53.6 MB)**, 16 threads;
  `tailvision` idle RSS 2.9–3.8 MB, VmHWM 31 MB; at the kills `tailvision` was `anon-rss:55628kB` and
  `anon-rss:55216kB` (total-vm ~78 MB). One sampled `/debug.jpg` took the whole system to `AnonPages` 67 MB
  with `tailvision` RSS 29 MB and MemAvailable down to 23 MB (still alive).
* Per second sampler during `/shot.jpg`: `cvi-still` (the camera helper) RSS ~2 MB, runs ~3 s; `tailvision`
  RSS 2–4 MB between calls; MemAvailable stayed 45–52 MB.
* Kill lines (dmesg and syslog):
  ```
  [295748.317369] tokio-rt-worker invoked oom-killer: gfp_mask=0x100cca(GFP_HIGHUSER_MOVABLE), order=0
  [295748.318396] Out of memory: Killed process 1505 (tailvision) total-vm:78772kB, anon-rss:55628kB
  [295779.961461] tokio-rt-worker invoked oom-killer: ...
  [295779.962492] Out of memory: Killed process 1619 (tailvision) total-vm:78112kB, anon-rss:55216kB
  ```
* Camera errors seen in syslog on some requests, each followed by a good frame (`/shot.jpg` 1 and 3:
  1–4 s of the capture): `[VI-ERR] cvi_vi.c:1640:CVI_VI_GetChnFrame(): vi_sdk_get_chn_frame ioctl failed`
  and `base_get_chn_buffer:262(): Mod(VI) Grp(0) Chn(0), jobs wait(0) work(2) done(0)`.
* Every ~11 min a `vpss_open … vpss_release` cycle without a request of mine (03:45:47 and earlier,
  with the same ~11 min spacing from 02:53): other observers of the unit use it (the plain-call lines at
  02:53, 03:04, 03:15, 03:24, 03:36 are theirs). The "idle" unit is therefore shared with other callers.

### Process state during a request

`ps` at the time: `/usr/bin/tailvision` (pid 1743, `S`), `logger -t tailvision`, and for the 3 s of capture
`cvi-still --nopreview --encoding jpg --output - --timeout 1500 --quality 85 --autofocus-on-capture --metadata
/tmp/tailvision-meta-…` (`R`, then `S`). `tailscaled` pid 403 (VSZ 1255 MB, RSS 48 MB) and its ssh child.

## 4. Versions

| | Installed on the unit | Local build of main |
|---|---|---|
| Command | `ls -l`, `sha256sum`, `/usr/bin/tailvision --version` | `cargo build --release --target riscv64gc-unknown-linux-musl` (3 m 17 s) at `0d6556451eb7` |
| `tailvision` | 5921384 B, mtime Dec 26 16:58, sha256 `ec3a7adca59cff98dd329ed5c6712f88b5ccf4d039c6a3bb69567abf71001670`, `--version`: `tailvision 0.1.0` | 6113064 B, sha256 `b0474715db1ec26407c00b4384a53b44c8d771cc50162ed90d5facc40426edd0` |
| `cvi-still` | 284744 B, `e949de5e50b72e1893661f424cb2a908ca3c6880e0158e1ce5d6ea7b2628d80c` | not built here |
| `S96tailvision` | sha256 `8ba919b1ff26f5fc727d138f86d77f8e0d056a2a153575182c17dbb43a27d79b` | not compared |

`--version` carries no commit. The binary's mtime (Dec 26 16:58, in the image's clock) places it between
`f59eaa1` (Dec 26 16:18 UTC) and `003229f` (17:47 UTC); the first USB-console commit `422c918` (Dec 27
03:21 JST = Dec 26 18:21 UTC) is later, yet the unit's log has `USB setup console ready`, so the mtime and
the commit order do not line up exactly and **the exact commit of the installed binary is not known**. The
local build differs by 191 KB (more code in main since then). Which commits between the image and the tip
touch `pipeline.rs`, `camera_lock.rs` or the screen code: not checked, because the timings do not point to
a regression (all stage times are the same as in lichee-pipeline-timing.md's ranges for detection and
as in the unit's own logs of the day). No bisect and no installation was done (non-goal).

## 5. What ran on the board, and what did not

Ran on the unit (ssh, read-only): `uname`, `uptime`, `top`, `ps`, `/proc/meminfo`, `/proc/<pid>/status`,
`/proc/swaps`, `iw dev wlan0 link`, `iw ... station dump`, `ip`, `tailscale status/ping/netcheck`,
`dmesg`, `/var/log/messages`, `sysctl`, `sha256sum`, `strings`, a 1 s sampler during three curl runs
(`/shot.jpg` ×2, `/debug.jpg` ×1), `curl` to its own tailnet address, a 3 MB internet download, and `dd`
streams over ssh. Ran against the unit from the task machine: curl `/shot.jpg` ×4, `/debug.jpg` ×2,
MCP `take_screenshot` ×5 (2 plain, 1 small region, 2 large region), `/mcp` initialize ×5, pings.
Host only: the riscv64 build and its sha256. **Did not run:** anything on tailvision-01 (other item), the
`take_screenshot` large region from the unit itself, any tailvision change or install, `calibrate_camera`,
input tools, `record`, a bisect, `iw ... get power_save` (not read). The ping and throughput numbers depend on the moment (the task machine was compiling during
one of the ssh `dd` runs; the later 1 MiB runs were after it ended and were as slow).

## 6. Not decided / for the next items

* **Why the tailnet path is 25–250 KB/s.** Candidates, none proven: `tailscaled` userspace WireGuard on a
  C906 core with 48 MB RSS competing with the rest for 128 MB (it used up to 58% CPU while idle was still
  25–60%); the 23–260 ms jitter of the direct path through the internet from a Wi-Fi hotspot router
  (a `SPWH` portable router) to a gateway behind a NAT; memory pressure (almost no file cache). The same
  fetch on tailvision-01 (item tv01-observe) tells whether it is this unit's path or all units.
* **Large region = OOM.** Fixing needs lower peak memory in the region path (tailvision reached 55 MB
  anon; the whole unit has ~39 MB baseline anon with `tailscaled` 48 MB RSS) or a smaller output/working
  size for large regions; the region-to-quad choice is #472's, the memory is not. A progress heartbeat
  (item shot-progress) would not have helped here: the process died with no answer at 8 s, so the client
  needs the closed connection reported as an error and not waited on. Whether the check.md 124 s cut was
  the same death with a client that kept waiting is not shown.
* **Transfer size.** `/shot.jpg` is 1.2 MB and the plain `take_screenshot` is 0.9 MB of JPEG (1.2 MB of
  base64): at ~120 KB/s the body alone takes about 5–10 s of the 10–22 s the client sees. A smaller `output_width`
  for the plain call (800–1280 allowed by the tool) was not timed here.
* Load average 3+ on an idle unit is the ISP kernel threads in `D` state; no action.
