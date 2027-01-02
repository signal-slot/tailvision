# Pi Zero W: tailvision memory and CPU under load (old Oct 18 binary)

- Date: 2026-12-15, 17:59-18:10 JST unit time (08:59-09:10 UTC).
- Task machine: connected worker (Linux 6.8, x86-64), reaching the unit over the tailnet.
- Unit: tailvision-am62p, Raspberry Pi Zero W Rev 1.1 (ARMv6, 512 MB, 437124 kB
  MemTotal as the kernel sees it), Raspbian 13, kernel 6.18.50. It watches the
  AM62P LCD. Surveyed in `docs/pi-board-check.md`.

**Outcome:** under 1 to 3 clients the service stays small and stable. Sampled
peak VmRSS was 112612 kB (about 110 MB), against 5056 kB at idle. MemAvailable
never fell below 184212 kB. Nothing was OOM-killed, throttled or restarted.
Screenshots are slow (about 32 s each) and are serialized: a 3rd concurrent
client waited 103 s.

**This is the OLD Oct 18 binary (sha256 `fdc5edf6…`), NOT main.** `pi` has no
NOPASSWD sudo, so main's binary cannot be installed (`docs/pi-board-check.md`
section 6, up to a person). Figures here must not be read as main's. Everything
was read-only: nothing was installed, stopped, restarted or changed on the
unit, and no file was left on it.

**State check: PID and sha256 are the same before and after** (table below).

## Commands used

Before/after state (over `ssh pi@tailvision-am62p --`):

```
systemctl show -p MainPID,NRestarts,ActiveEnterTimestamp tailvision
sha256sum /usr/local/bin/tailvision; uptime; date; getconf CLK_TCK
grep -E "VmRSS|VmHWM|VmSize|Threads" /proc/704/status; cut -d" " -f14,15 /proc/704/stat
free -m; grep -E "MemTotal|MemAvailable|CmaTotal|CmaFree|Swap" /proc/meminfo
cat /proc/loadavg /sys/class/thermal/thermal_zone0/temp; vcgencmd measure_temp; vcgencmd get_throttled
journalctl -u tailvision --since 17:59:40 --no-pager; journalctl -k; dmesg
```

Sampler (one inline ssh from the task machine, output to a local file, killed
afterwards; nothing written on the unit). Fields: epoch, VmHWM, VmRSS,
Threads, utime, stime, MemAvailable:

```
ssh pi@tailvision-am62p -- 'while :; do echo "$(date +%s) $(grep -E "VmRSS|VmHWM|Threads" /proc/704/status|tr -s " \t\n" " ") $(cut -d" " -f14,15 /proc/704/stat) $(grep MemAvailable /proc/meminfo|tr -s " ")"; sleep 1; done'
```

Load: a small curl script speaks MCP streamable HTTP to
`http://tailvision-am62p.example-tailnet.example.invalid/mcp` (initialize, `initialized`,
then `tools/call`), timed with curl `%{time_total}`; `/shot.jpg` with plain
curl. The short host name did not resolve from curl on the task machine, the
tailnet FQDN did. Region for `take_screenshot`: `[1300,950,4050,2592]`. The
sequence: 2 rounds of region screenshot, default screenshot, `capture_debug`,
`list_formats`, `/shot.jpg`; then 2 concurrent clients (2 region screenshots +
`/shot.jpg` at once); then 3 concurrent clients (3 region screenshots +
`/shot.jpg`). Sampler window 517 s (8.6 min), never more than 3 MCP clients.

## Before and after the session

| | Before (17:59:43) | After (18:09:23) |
|---|---|---|
| MainPID | 704 | 704 |
| NRestarts | 0 | 0 |
| ActiveEnterTimestamp | Thu 2026-10-29 09:58:10 JST | same |
| sha256 `/usr/local/bin/tailvision` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | same |
| uptime | 47 days 8:01 | 47 days 8:10 |

## Memory and CPU

CLK_TCK = 100. "Peak" is the highest value of the 1 s sampler (a short spike
between samples can be missed). VmSize was not sampled during load.

| | Baseline (idle) | Peak (sampled) | After load (+~60 s idle) |
|---|---|---|---|
| VmRSS | 5056 kB | 112612 kB (t=324 s) | 5268 kB |
| VmHWM | 167544 kB | 167544 kB (unchanged) | 167544 kB |
| VmSize | 17052 kB | not sampled | 17336 kB |
| Threads | 3 | 7 | 3 |
| CPU ticks (utime+stime) | 6403727 + 481741 | | 6429717 + 482478 |
| CPU over load window | | 26710 ticks in 517 s = 267 s CPU = **51.7 % of one core** | |
| MemAvailable | 260488 kB | min 184212 kB (t=498 s) | 275788 kB |
| `free -m` used / free / avail | 172 / 144 / 254 | | 157 / 171 / 269 |
| Swap used | 26 MB of 425 | | 26 MB |
| CmaFree (of 256 MB) | 114536 kB | | 136156 kB |
| loadavg 1/5/15 | 0.73 0.62 0.67 | | 1.32 1.71 1.28 |
| CPU temp | 47.6 C | not sampled | 49.8 C |
| `get_throttled` | 0x0 | not sampled | 0x0 |

VmHWM was already 167544 kB before the test (an earlier peak in the 47 days);
this load did not exceed it, so it says the lifetime peak is about 164 MB, not
that this load reached it. RSS returned to about baseline each time a
screenshot finished (idle gaps in the trace).

RSS trace, `seconds into sampler: VmRSS kB / threads` (every ~20th sample):
0:5056/3, 23:5108/6, 47:49156/4, 70:41936/4, 94:43096/4, 118:42324/4,
141:66860/4, 165:5224/6, 189:110588/4, 213:47308/4, 236:42648/4, 260:5340/6,
284:44184/4, 307:62304/4, 331:5364/6, 355:38544/4, 378:5332/6, 402:45288/4,
426:23024/5, 449:53596/4, 473:45568/4, 497:105504/4. A single screenshot sits
at about 40-50 MB; the 100+ MB peaks (t=189, 324, 497) coincided with
`capture_debug` / default-size captures and the concurrent runs.

## Headroom on 512 MB

- MemTotal as seen by Linux: 437124 kB (426 MiB; the rest is reserved by the
  firmware/GPU; 256 MB of it is the CMA pool).
- At the sampled peak: 437124 - 112612 = 324512 kB (about 317 MB) not used by
  tailvision. Lowest MemAvailable during load: 184212 kB (about 180 MB), with
  other tenants and the page cache counted.
- At the all-time VmHWM of 167544 kB: still about 265 MB of MemTotal left.
- Swap in use was 26 MB before and after; no growth.

## Latency per call type

Wall-clock at the task machine, over the tailnet. All HTTP 200; every MCP
reply had `isError:false`. Two samples per type in the sequential run, so
"min/median/max" is min / (mean of two) / max.

| Call | n | min | median | max | response size | errors |
|---|---|---|---|---|---|---|
| take_screenshot region [1300,950,4050,2592] | 2 | 32.6 s | 32.7 s | 32.9 s | 355196, 363452 B | none |
| take_screenshot (no args) | 2 | 31.4 s | 43.8 s | 56.1 s | 505176, 477455 B | none |
| capture_debug | 2 | 66.4 s | 71.7 s | 77.0 s | 1324798, 1403155 B | none |
| list_formats | 2 | 0.92 s | 1.29 s | 1.66 s | 478 B | none |
| GET /shot.jpg | 2 | 7.76 s | 7.79 s | 7.81 s | 987367, 1092712 B | none |
| 2 clients: region screenshot | 2 | 39.9 s | 55.6 s | 71.3 s | 409734, 462284 B | none |
| 2 clients: /shot.jpg alongside | 1 | | 8.7 s | | 1067659 B | none |
| 3 clients: region screenshot | 3 | 40.2 s | 72.7 s | 103.4 s | 440118-472900 B | none |
| 3 clients: /shot.jpg alongside | 1 | | 9.8 s | | 928419 B | none |

Concurrent screenshots are processed one after another (40 s, 71 s, 103 s:
about +32 s per extra client), not in parallel. `/shot.jpg` and `list_formats`
were not blocked by them. Sizes are the MCP JSON bodies (base64 image).
The second default screenshot (56 s) had a `detect_ms=33900` outlier in the
journal (the others 9-12 s).

## Journal and dmesg

- `journalctl -u tailvision` is readable by `pi`. No WARN or ERROR lines, no
  restart (NRestarts 0, same PID). Nine `tailvision::pipeline: screenshot`
  timing lines in the window (8 MCP screenshots incl. concurrent ones; 17:56:12
  is someone else's earlier call): capture_ms 6296-8358, decode_ms 2685-4457,
  detect_ms 8869-12359 (one 33900), warp_encode_ms 8100-12225. Detect plus
  warp/encode is the bulk of the 30 s. `capture_debug` logs no timing line.
- `dmesg` is readable. Tail shows only dwc2 USB enumerations ("new device is
  high-speed", "new address 11"). No OOM, panic, killed-process or
  under-voltage message; `get_throttled` 0x0 before and after.
  `journalctl -k` returned "No entries" for `pi`.

## Compare with the LicheeRV Nano

`docs/lichee-unit-compare.md` has about 3.6-5.4 MB RSS on the Lichee. Idle RSS
here is 5.1-5.4 MB, the same order. The builds differ: the Lichee runs a
riscv64 build of a recent workspace commit with its own capture path (cvi-still),
while this is the Oct 18 ARMv6 V4L2 build with the in-process
decode/detect/warp pipeline. The Pi Zero rises to 40-110 MB while capturing,
which the Lichee figures do not show. Not a like-for-like comparison.

## Not run

- Main's binary on the Pi Zero W (no root or NOPASSWD; `docs/pi-board-check.md`
  section 6). The old-vs-new comparison waits for that.
- The setup page.
- USB touch / keyboard under load (`tap`, `swipe`, `type_text`, `press_key`).
- Long-run leak test; this was 8.6 min on a process up for 47 days.
- VmSize and CPU temperature peaks (sampled only before and after).
- `take_screenshot` with `screen=N`, `corners` and `calibrate_camera`.
- sudo, writing anything on the unit, `journalctl -k` (empty for `pi`).
- More than 3 concurrent clients or more than about 9 minutes of load.

## Handoffs

Owning file only; nothing was fixed.

- `src/pipeline.rs`: screenshots are serialized, so N clients wait N x 32 s
  (3 clients: 103 s for the last). A client timeout under 2 min would fail
  with 3 users. Evidence: 40/71/103 s. `detect_ms` once 33900 against about
  10000 normally.
  **Status: partly fixed** at `1472f3b`. Identical concurrent requests now share
  one capture and at most 4 distinct waiting requests are accepted, the rest
  fail at once as "camera busy"; distinct requests are still serialised, so a
  single capture still takes the measured time. Tests:
  `capture_queue::tests::concurrent_identical_requests_share_at_most_two_captures`,
  `capture_queue::tests::busy_beyond_max_waiting_distinct_requests` (pass). HTTP
  503 mapping of busy: **checked on the host** by `7672991` (`busy_is_http_503`,
  `busy_from_a_real_full_queue_is_http_503`, in `src/main.rs`); no live request on a
  board or Pi. BusyBox argv[0] (B): CPU/BusyBox test run on tailvision-01, not a
  recording, see [busybox-argv0-check.md](busybox-argv0-check.md); TMPDIR test fixes (C): host only. The 40/71/103 s figures predate
  the queue and were not re-measured.
- `src/pipeline.rs` (decode/detect/warp): transient RSS of 40-110 MB per
  capture and up to about 164 MB lifetime (VmHWM 167544 kB), against 5 MB
  idle. Fine on 437 MB now, but a second parallel capture or a larger frame
  would add up. Evidence: sampler trace.
  **Status:** the parallel-capture part is partly fixed at `1472f3b` (the
  camera still runs one job at a time, and identical requests share one capture;
  tests as above). The 40-110 MB per-capture transient is **open**; figures not
  re-measured.
- `src/main.rs` (`capture_debug`): the slowest call, 66-77 s and a 1.3-1.4 MB
  reply, with no timing log line.
  **Status: fixed** at `6ef2b38` (logs total ms and reply bytes like the
  screenshot line); no test, it is a log line only. The 66-77 s figure predates
  it and was not re-measured.
- `src/capture.rs`: capture_ms is 6.3-8.4 s per screenshot on this unit.
- `docs/pi-board-check.md` / `deploy/`: short host name `tailvision-am62p`
  did not resolve for curl on the task machine; the tailnet FQDN did.
  (Docs only; not edited.)
