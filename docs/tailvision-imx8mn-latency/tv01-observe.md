# tailvision-01 timings (plan #635, item tv01-observe2)

Date: 2026-12-31, 13:13–13:23 UTC (task machine clock; the unit's clock agrees to the second). Unit:
tailvision-01 (LicheeRV Nano W, SG2002, riscv64, 128 MB RAM, no swap, up 5 days 4:47). Task machine: a
connected task machine, 8 CPUs, no `tailscaled` of its own; its traffic to the unit goes through a gateway
peer of the tailnet. The unit's tailnet address is written `<unit-ip>` and public addresses
`<public-addr>`, as in imx8mn-observe.md; farm host names, SSIDs and addresses are left out. Repository tip
while measuring: `242aaa4`.

**Shared observation only.** No install, restart, calibrate, `tap`, `swipe`, `type_text`, `press_key`,
`record`, `/debug.jpg`, `capture_debug` or region. The large region `[330,260,1410,1250]` was **not** sent
(item tv01-large-region does that). State I created: MCP sessions from `initialize` (`/mcp` needs one) and
`/tmp/tv01obs.*` files on the unit, which the script removed (checked: none left). `/mcp` and `/shot.jpg`
answered without the Bearer key from both sides, so the key was not read. connected granted this turn's
lease as `exclusive` (the item asked for shared); I used it only for the observation above, for about 10
minutes, and gave the unit back before the build.

## Summary

1. `GET /shot.jpg`: **5.1–7.1 s** from the task machine (5 calls, ttfb 4.0–5.3 s) and **4.6–7.1 s** on the
   unit (4 calls, ttfb 4.5–7.0 s). Not the 2.0–2.4 s of docs/lichee-pipeline-timing.md, but the same as the
   previous attempt of this item on 2026-12-30 (6.1–6.9 s / 4.5–5.3 s). The body is ~2.07 MB.
2. `take_screenshot` without a region: **12.2–13.2 s** from the task machine, **11.1–13.0 s** on the unit.
   The logged stage times add up to 10.7–12.3 s. So the network adds ~0.5–2 s here; the service time
   dominates.
3. The transfer is **not** slow on this unit: ~2 MB arrive ~0.7–2.3 s after the first byte (~300 KB/s per
   HTTP stream), a 4 MiB ssh `dd` takes 3.4–5.0 s (**0.85–1.23 MB/s**, ssh setup ~0.85 s included). Path
   to the gateway in front of the task machine: **direct** (not DERP), `tailscale ping` 11 ms. On
   tailvision-imx8mn the same `dd` gave 23–138 KB/s (imx8mn-observe.md). So the 30–69 s of imx8mn comes from
   that unit's tailnet/Wi-Fi path, not from main's code. Both units have the same order of service time.
4. Installed binary ≠ main's tip (sha256 differs, section 5). Today `/usr/bin/tailvision` is byte-identical
   to `/usr/bin/tailvision.orig` (someone put the old binary back after 2026-12-30).
5. No OOM kill in the kernel ring buffer (it covers the last ~13.7 h); tailvision pid 1142 has run since
   about 2026-12-30 15:57 UTC.

## 1. From the task machine

```
F='%{http_code} conn=%{time_connect} ttfb=%{time_starttransfer} total=%{time_total} size=%{size_download} speed=%{speed_download}\n'
timeout 170 curl -s -o /dev/null --max-time 150 -w "$F" http://<unit-ip>/shot.jpg
# MCP: initialize (Mcp-Session-Id from the reply headers), notifications/initialized, then per call
timeout 170 curl -s --max-time 150 -w "$F" -H 'Content-Type: application/json' \
  -H 'Accept: application/json, text/event-stream' -H "Mcp-Session-Id: $SID" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"take_screenshot","arguments":{}}}' \
  http://<unit-ip>/mcp
```

15 s sleep between calls. HTTP used the address because `tailvision-01` does not resolve for curl on the
task machine (only ssh is forwarded by name).

| UTC | Request | HTTP | connect s | ttfb s | total s | bytes | speed B/s |
|---|---|---|---|---|---|---|---|
| 13:13:26 | `/shot.jpg` 0 (first probe) | 200 | 0.092 | 5.34 | 7.11 | 2089841 | 293767 |
| 13:13:43 | `/shot.jpg` 1 | 200 | 0.022 | 4.30 | 6.59 | 2093234 | 317561 |
| 13:14:05 | `/shot.jpg` 2 | 200 | 0.013 | 4.39 | 5.11 | 733338 | 143619 |
| 13:14:25 | `/shot.jpg` 3 | 200 | 0.021 | 4.02 | 6.05 | 2069382 | 342148 |
| 13:14:46 | `/shot.jpg` 4 | 200 | 0.017 | 4.22 | 6.59 | 2070328 | 313931 |
| 13:15:08 | `take_screenshot {}` 1 | 200 | 0.012 | 0.045 | 12.22 | 1474099 | 120673 |
| 13:15:35 | `take_screenshot {}` 2 | 200 | 0.019 | 0.081 | 12.70 | 1473683 | 116035 |
| 13:16:03 | `take_screenshot {}` 3 | 200 | 0.024 | 0.215 | 13.19 | 1679975 | 127381 |

`/shot.jpg` 2 was a 0.73 MB frame (a darker or simpler scene at that moment; the JPEG size follows the
picture). The MCP reply is SSE: headers come at once (the small ttfb), the event with the base64 image
when the pipeline is done. Reply texts: `screen 1920x950 ... corners (Auto) ... fills 61%` (calls 1, 2),
`screen 1786x1201 ... fills 59%` (call 3).

## 2. On the unit (curl to its own tailnet address; loopback gives 401)

The same script, piped as `timeout 600 ssh -o ConnectTimeout=10 root@tailvision-01 -- 'sh -s http://<unit-ip>'`
(the unit has no `timeout`; curl's `--max-time 150` bounds each call there).

| UTC | Request | HTTP | connect s | ttfb s | total s | bytes | speed B/s |
|---|---|---|---|---|---|---|---|
| 13:18:26 | `/shot.jpg` 1 | 200 | 0.0016 | 7.03 | 7.14 | 2070554 | 290056 |
| 13:18:48 | `/shot.jpg` 2 | 200 | 0.0016 | 4.86 | 4.90 | 2071305 | 422831 |
| 13:19:08 | `/shot.jpg` 3 | 200 | 0.0015 | 4.54 | 4.58 | 2072681 | 452639 |
| 13:19:28 | `/shot.jpg` 4 | 200 | 0.0014 | 4.77 | 4.84 | 2072212 | 428443 |
| 13:19:49 | `take_screenshot {}` 1 | 200 | 0.0050 | 0.008 | 11.09 | 1642533 | 148051 |
| 13:20:16 | `take_screenshot {}` 2 | 200 | 0.0030 | 0.184 | 12.96 | 1742381 | 134454 |
| 13:20:45 | `take_screenshot {}` 3 | 200 | 0.0012 | 0.585 | 12.48 | 1268584 | 101635 |

Reply texts: fills 61 %, 64 %, 47 % with corners that change from call to call (e.g. `TL=(0,317)
TR=(1819,0) ...` then `TL=(0,562) TR=(1733,0) ...`): the detection is not stable on this scene. That is plan
#472's area and was not looked at further.

Task machine minus unit: `/shot.jpg` total about +0.5–2 s for ~2 MB (the first unit call had a slow 7.0 s
capture); `take_screenshot` roughly +0–1 s, within the spread of the service time.

### Pipeline stage lines (`/var/log/messages`, `tailvision::pipeline: screenshot`, ms)

| Log time (UTC) | Call | capture | decode | detect | warp_encode | sum s |
|---|---|---|---|---|---|---|
| 13:15:19 | task machine 1 | 3860 | 1010 | 2788 | 3186 | 10.8 |
| 13:15:47 | task machine 2 | 4183 | 1167 | 3416 | 2626 | 11.4 |
| 13:16:14 | task machine 3 | 4227 | 1018 | 2350 | 3093 | 10.7 |
| 13:19:59 | unit 1 | 4371 | 1049 | 2191 | 3040 | 10.7 |
| 13:20:29 | unit 2 | 4809 | 1110 | 2324 | 4106 | 12.3 |
| 13:20:57 | unit 3 | 4853 | 1219 | 2836 | 2715 | 11.6 |

All `source=Auto`. Lines from other callers before my session, every ~11 min (12:10, 12:21, 12:33, 12:44,
12:52, 13:03): capture 4.2–4.8 s, decode 1.0–1.1 s, detect 2.0–3.1 s, warp_encode 2.2–3.2 s, the same range.
So the unit is "idle" but polled by another observer about every 11 minutes. `/shot.jpg` writes no stage
line; it is capture plus JPEG only (4.5–7.0 s ttfb on the unit).

## 3. Path, throughput, link, load

**Tailnet path.** The task machine has no `tailscale`. From the unit: the peer that ssh and HTTP came from
(the gateway in front of the task machine) shows in `tailscale status` as `active; direct <public-addr>`,
and `tailscale ping -c 3` to it answered `pong ... via <public-addr> in 11ms` (direct, not DERP).
`tailscale version` 1.104.1 (commit 7f4efe814ff1), `tailscale0` MTU 1280. From the task machine,
`ping -c 20 <unit-ip>`: 19/20 received (5 % loss), rtt min/avg/max/mdev 11.2 / 29.1 / 70.3 / 15.4 ms.

**Throughput.** `timeout 120 ssh -o ConnectTimeout=10 root@tailvision-01 -- 'dd if=/dev/zero bs=64k count=64' | wc -c`,
timed on the task machine: 4194304 B in **4.96 s** and **3.40 s** (0.85 and 1.23 MB/s). An `ssh ... true`
alone took 0.85 s, so the stream itself is ~1.0–1.6 MB/s. This is tailscale ssh on the unit, the same
tailnet path as HTTP. (imx8mn: 23–138 KB/s.)

**Wi-Fi** (`iw dev wlan0 link`, 13:21): 5200 MHz, signal **−55 dBm**, rx 258.0 MBit/s, tx 258.0 MBit/s
(40 MHz HE-MCS 10, NSS 1). `ip -s link show wlan0`: RX/TX errors 0, **RX dropped 330133** of 7.41 M packets
since boot (239468 on 2026-12-30), TX dropped 0. Not investigated further.

**Load.** `uptime` 13:21:19: up 5 days 4:47, load average **3.79 3.55 3.31** (3.17 before my first call).
`top -bn1`: 10 % usr, 20 % sys, 60 % io, 10 % idle in that one sample (it was taken while my ssh session
and a `tailscale status --json` child of tailvision ran; the latter was in `D`). As on imx8mn, load ~3 on
an idle unit is kernel threads in `D`, not CPU use; only one `top` sample was taken here.

## 4. Memory and RSS

`/proc/meminfo` 13:21:19 (idle, after my calls): MemTotal 130868 kB, MemFree 4244 kB, **MemAvailable 47600
kB**, Cached 47616 kB, **AnonPages 38708 kB**, Shmem 3788 kB, Slab 20296 kB, SwapTotal 0.

`/proc/<pid>/status`:

| Process | VmRSS kB | RssAnon kB | RssFile kB | VmHWM kB | Threads |
|---|---|---|---|---|---|
| `tailscaled` (pid 403, daemon) | 47332 | 28364 | 18968 | 52584 | 13 |
| `tailscaled be-child ssh` (my ssh session) | 20568 | 1720 | 18848 | 20768 | 5 |
| `tailvision` (pid 1142), idle after the calls | 1968 | 748 | 1220 | 29156 | 4 |

`tailvision` VmRSS was 4556 kB before the unit-side run and 3912 kB after it; VmHWM stayed 29156 kB (its
peak since start, not necessarily from my calls). No OOM line in `dmesg` (ring from kernel time 399635 s,
i.e. the last ~13.7 h). Process: `/usr/bin/tailvision` pid 1142, state `S`, parent
`/bin/sh /etc/init.d/S96tailvision restart`, started at uptime 372210 s (≈ 2026-12-30 15:57 UTC).

## 5. Installed version vs main

| | Installed on tailvision-01 | Build of main at `242aaa4` (task machine) |
|---|---|---|
| Command | `ls -l`, `sha256sum /usr/bin/tailvision` | `cargo build --release --target riscv64gc-unknown-linux-musl` (12 m 26 s) |
| Size | 6482488 B, mtime Jan 1 1970 | 6166208 B |
| sha256 | `8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149` | `ddcd5b1f6da00457b3d2105c954da5cc6c415e378d459b0f3dd0daaf3408dc51` |

**The installed binary is not main's tip.** It is byte-identical to `/usr/bin/tailvision.orig` (same
sha256), the binary the 2026-12-30 attempt recorded as `.orig`; the one installed then
(`a6cbbff8...`, Dec 29) is gone. `--version` carries no commit, so which commit the installed binary was
built from is **not known**. Other `tailvision.pre-*` / `.prev*` copies exist in `/usr/bin` (13 files,
Dec 20–29); not hashed.

## 6. What did not run

- Large region, any region, `/debug.jpg`, `capture_debug`: other items / non-goals.
- Install, restart, bisect of older builds: non-goals.
- `tailscale ping` from the task machine (no tailscale there); DERP vs direct is from the unit's side only.
- Sampling of `tailscaled` CPU during a transfer, and a per-second RSS sampler during calls: not done.
- Reading the Bearer key: not needed.
- The 2.0–2.4 s baseline of lichee-pipeline-timing.md was not repeated with an older build, so "slower than
  that document" is a comparison with a document (other scene, other build), not a bisected regression.

## Gate (task machine)

Host results at `242aaa4` plus this note; every board statement above comes from the unit.

| Command | Result |
|---|---|
| `cargo fmt --check` | PASS (exit 0) |
| `cargo clippy --all-targets -- -D warnings` | PASS (exit 0) |
| `cargo test` | PASS: 5318 passed, 0 failed, 28 ignored |
| `cargo build --release --target arm-unknown-linux-musleabihf` | PASS (exit 0) |
| `cargo build --release --target riscv64gc-unknown-linux-musl` | PASS (section 5) |
