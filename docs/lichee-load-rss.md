# Memory and CPU under load on the LicheeRV Nano (tailvision-01)

Date: 2026-12-15 (board clock, UTC 07:37-07:53). Observation only: nothing was
installed, copied, flashed, restarted or reconfigured. Fills the gap left by
`docs/host-audit.md` section 5 (qemu startup RSS only).

**The camera was not aimed at a screen.** Every frame (`/shot.jpg`,
`/debug.jpg`, MCP) shows whatever is a few cm in front of the lens, out of
focus; detection had nothing to find. The load (capture, JPEG encode, warp and
detection attempt, HTTP, MCP) is what was measured, not the quality of any
result. A real screen may change the `capture_debug` / `take_screenshot` figures
(detection and warp cost depend on the content).

Legend: **[B]** = measured on tailvision-01. **[N]** = not measured (reason
given). Memory is in kB (as `/proc` reports it).

## Binary and board

| Item | Value |
|---|---|
| `tailvision --version` | `tailvision 0.1.0` [B] |
| `/usr/bin/tailvision` sha256 | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` (6 580 024 bytes, mtime 2026-12-14 01:37 UTC) [B] |
| `/usr/bin/cvi-still` sha256 | `9894165d71fed1b10e9bb682f87e8e68bf53d8a3e37a5961b43b14c9c0e0819e` (204 848 bytes, mtime 2026-12-14 15:23 UTC) [B] |
| Git commit of that binary | [N] the binary does not report one; only the version string above |
| Kernel | `Linux tailvision-01 5.10.4-tag-20261109 #19 PREEMPT riscv64`, 1 CPU (`nproc` = 1) [B] |
| Uptime at start | 18 h 30 min; service pid 1947 (`/usr/bin/tailvision`, no arguments, no `/etc/default/tailvision`) [B] |
| Service pid at the end of the run | 1947 again; every phase log ends with `pid_now=1947`: no restart, no crash-restart [B] |

## Memory reservation (measured on tailvision-01)

| Quantity | Value | Source |
|---|---|---|
| System RAM in the memory map | `80000000-8fdfffff` = 254 MiB (260 096 kB) | `/proc/iomem` [B] |
| `mmode_resv0@80000000` (M-mode / OpenSBI) | 256 kB at 0x80000000 | device tree `reg` [B] |
| `ion` reserved-memory (camera/ISP/VPSS/JPEG buffers) | size 0x06900000 = 103 424 kB (101 MiB) | `/proc/device-tree/reserved-memory/ion/size` [B] |
| `cvifb` reserved-memory (framebuffer) | size 0x007d0000 = 8 000 kB | device tree [B] |
| Kernel `MemTotal` | 130 868 kB (127.8 MiB) | `/proc/meminfo` [B] |
| Implied kernel image + static | 260 096 - 256 - 103 424 - 8 000 - 130 868 = about 17 550 kB | derived, assumes ion, cvifb and mmode_resv are all taken out of System RAM [B inputs] |
| `MemAvailable` at idle | 52 400 - 55 700 kB (about 53 MB) | `/proc/meminfo` [B] |
| `MemFree` at idle | 3 900 - 8 500 kB (low because 48-52 MB is page cache) | [B] |
| Swap | none (`SwapTotal 0`) | [B] |

So of 256 MB of RAM, about 101 MiB is carved out for ION and 8 MB for the
framebuffer, the kernel sees 127.8 MiB, and **about 53 MB is available to
userland at idle** (mostly reclaimable page cache; anon pages 35 MB, of which
tailscaled is the largest, RSS about 46 MB mapped and about 21 MB in its
SSH child at the time of the snapshot; tailvision itself is about 2.6-4 MB).

Could not be read [N]: boot-time `dmesg` memory lines (the ring buffer had
already wrapped; the oldest line was at +11 086 s), and
`/sys/kernel/debug/ion/cvi_carveout_heap_dump` (I/O error). `/proc/cvitek/vb`
says `vb_pool has not inited yet` between captures. So how much of the 101 MiB
ION heap is in use at a given moment is not measured; ION buffers are not part
of any process's VmRSS and do not appear in `MemAvailable`.

## Method

All commands ran as shared ssh; nothing was written to the board's disk. The
worker could not resolve `tailvision-01` over HTTP (ssh port forwarding is not
allowed), so the load generators ran **on the board against `127.0.0.1`** with
the board's `curl`, driven by a shell script piped to `ssh root@tailvision-01 -- sh -s`
(nothing stored on the board; the bearer key header file in `/tmp` was created
mode 600 from `/var/lib/tailvision/config.json`, read only, and deleted on exit; the
key is not in this document). Consequences: request latencies include loopback
only, not the network; the load clients (`curl`, awk) share the single core
with tailvision, so total CPU is slightly higher than a remote client would
cause (tailvision's own %CPU below is read from its own `/proc/<pid>/stat` and
excludes them).

Per phase, once a second:

```
awk '/^VmRSS/{r=$2}/^VmHWM/{h=$2}/^VmSize/{v=$2}/^Threads/{t=$2}...' /proc/$PID/status
awk '{print $14, $15}' /proc/$PID/stat        # utime stime, in ticks
awk '/^MemAvailable/{print $2}' /proc/meminfo
```

%CPU = (delta utime+stime) per second, assuming CLK_TCK = 100 (`getconf` is
not on the board; the maximum observed per-second delta is about 100-116 on a
1-core machine, consistent with 100). Requests: `curl -w '%{http_code} %{time_total}'`;
MCP: `initialize` once per client, `notifications/initialized`, then
`tools/call` `take_screenshot` / `capture_debug` with no arguments in a loop. A
request counts as an error if the HTTP status is not 200 or the MCP result
contained `"isError":true`. cvi-still: a tight loop in the board's shell scanning
`/proc/[0-9]*/comm`, then re-reading `VmHWM`/`VmRSS` of each `cvi-still`
until it exits.

Before the phases I ran two short probes (5 s of `/shot.jpg` and 15 s of MCP)
to test the scripts. VmHWM is cumulative since the service started, so the
32 084 kB in the first row already contains those probes (and whatever happened
in the preceding 18 h); the per-phase "VmHWM start/end" shows only whether a
phase pushed the peak higher.

## Per-phase results (measured on tailvision-01 [B])

VmRSS in kB. Samples = one per second.

| Phase | Duration / samples | VmRSS min / median / max | VmHWM start -> end | %CPU median / max / mean | MemAvailable min | Threads max | Requests (errors) |
|---|---|---|---|---|---|---|---|
| a idle | 60 s / 58 | 2 712 / 3 620 / 4 464 | 32 084 -> 32 084 | 0 / 3 / 0.3 | 52 380 | 5 | 0 |
| b `/shot.jpg` loop | 90 s / 86 | 2 216 / 4 190 / 6 496 | 32 084 -> 32 084 | 0 / 6 / 1.2 | 45 580 | 7 | 21 (0) |
| b2 `/shot.jpg` + cvi-still poller | 60 s / 55 | 2 204 / 3 868 / 6 080 | 32 084 -> 32 084 | 0 / 7 / 1.2 | 45 848 | 7 | 12 (0) |
| c `/debug.jpg` loop | 90 s / 85 | 2 196 / 14 980 / 33 552 | 32 084 -> 33 908 | 88.5 / 102 / 56.3 | 19 456 | 7 | 6 (0) |
| d MCP take_screenshot + capture_debug | 240 s / 226 | 3 552 / 12 318 / 33 340 | 33 908 -> 34 244 | 59 / 104 / 50.0 | 18 236 | 7 | 20 (0) |
| e 4 concurrent clients (shot, debug, MCP take_screenshot, MCP capture_debug) | 150 s / 140 | 4 376 / 14 496 / 33 040 | 34 244 -> 34 244 | 59 / 116 / 50.1 | 19 616 | 7 | 17 (0) |
| f idle again | 60 s / 58 | 2 592 / 3 432 / 4 188 | 34 244 -> 34 244 | 0 / 3 / 0.2 | 52 764 | 5 | 0 |

(The median and mean of the busy phases mix busy and idle seconds, because the
capture-heavy requests take 4-15 s each and tailvision is idle between them; the
max is the figure to read.)

VmSize: 15.5-17.7 MB idle, up to 24 MB while serving `/shot.jpg`, 47-49 MB while
rendering `/debug.jpg` or MCP. (VmSize is not RSS; it includes thread stacks and
mapped files.)

Latencies (`time_total`, seconds):

| Request | n | median | max |
|---|---|---|---|
| `GET /shot.jpg` (single client, about 2.0-2.1 MB) | 33 | 4.3-4.5 | 5.1 |
| `GET /debug.jpg` (single client) | 6 | 14.4 | 15.1 |
| MCP `take_screenshot` (single client) | 10 | 9.6 | 10.6 |
| MCP `capture_debug` (single client) | 10 | 14.3 | 16.0 |
| any of the above, 4 concurrent clients | 17 | 43.5 | 45.6 |

Error counts: 0 of 76 phase requests across all phases [B]. (All 20 MCP
calls returned a normal result; the tools returned images even though no screen
was in view.)

### What the numbers say

- At idle tailvision uses 2.2-4.5 MB RSS. Serving the raw `/shot.jpg` adds only
  about 2-3 MB (6.5 MB max): the raw frame path is cheap on memory and CPU (median
  0 %, max 7 %); the 4.3 s per request is spent outside tailvision's own CPU
  (waiting for cvi-still / the sensor and sending 2 MB over loopback).
- `/debug.jpg`, `capture_debug` and `take_screenshot` run at about 100 % of the
  single core for the whole 9-15 s of each call, and RSS rises by about 30 MB
  (peak 33.0-33.6 MB; VmHWM 34.2 MB). That is 13 % of the
  127.8 MiB the kernel sees and about 63 % of the 53 MB that was available.
  `MemAvailable` fell to 18.2 MB at the worst moment: still positive (no OOM,
  no swap), but only about 18 MB of headroom, and the drop (about 35 MB) matches
  the RSS rise.
- Concurrent clients do not add memory: the peak with 4 clients (33.0 MB RSS,
  HWM unchanged at 34 244 kB) equals the single-client peak. The captures are
  serialised, so the 4th client waits for 3 others: each request took about 43 s
  against 4-15 s alone. Clients with a 30-60 s timeout would fail when four
  agents share a unit.
- **No leak found.** Idle RSS before the loads (median 3 620, last sample 2 712)
  and after about 11 minutes of mixed load (median 3 432, last sample 2 592) are the
  same, and MemAvailable returns to 52.8-54.6 MB (first idle 52.4-53.5). VmHWM rose
  from 32 084 to 34 244 kB (+2.2 MB) only in the first `/debug.jpg` and MCP phases and
  stayed flat in the concurrent phase: a one-time peak, not growth.
  Not measured [N]: runs longer than 4 minutes per phase and hours-long soak; the
  trend over thousands of captures is unknown.

## cvi-still peak (measured on tailvision-01 [B])

Phase b2 (60 s of `/shot.jpg`, 12 requests = 12 captures): the poller caught 13
`cvi-still` processes (one extra at the end of the phase). Last-read values
before each exited:

| | VmHWM | VmRSS |
|---|---|---|
| min | 1 876 kB | 1 608 kB |
| max | 1 936 kB | 1 668 kB |

So a capture helper peaks at about 1.9 MB of process memory. This does **not**
include the ION/DMA buffers it uses for the sensor frame (kernel-side, not
counted in VmRSS) [N: could not be read, see above]. The poller itself loads the
single core, which is why that phase is listed separately. cvi-still memory
during `/debug.jpg`, MCP and concurrent phases was not polled [N]: it is the same
program and the same capture call, so there is no reason to expect a
different peak, but that was not verified.

## Not measured [N]

- RSS or CPU with a real screen in view (detection and warp on real content).
- ION/CMA heap occupancy during a capture (debugfs I/O error; boot dmesg gone).
- Network-side latency (clients ran on the board); concurrency above 4; runs
  longer than 4 minutes per phase; the memory of the other processes
  (tailscaled, 46 MB RSS in one snapshot) under load.
- Why the 1-minute load average reads about 3 at 0 % CPU while idle (several
  tasks in uninterruptible sleep, probably the Wi-Fi / camera drivers). It is
  not tailvision's own CPU time; the cause was not investigated.

## Handoffs

No leak and no monotonic growth were found, so there is no defect to fix. Two
observations are handed to the owning code for the planner to prioritise.

1. **Peak memory and 100 % CPU in the debug/warp path** (`src/pipeline.rs`,
   `src/screen*`, `src/web.rs` `/debug.jpg`, `main.rs` MCP `capture_debug` and
   `take_screenshot`). Symptom: every call holds the core for 9-15 s and RSS goes
   from about 3 MB to about 33 MB, `MemAvailable` from about 53 MB to 18 MB.
   If another process (a second tailscaled child, an update download) takes the
   headroom at the same moment, the OOM killer is the next step. Reproduction:
   `while :; do curl -s -H "Authorization: Bearer $KEY" -o /dev/null
   http://tailvision-01/debug.jpg; done` while sampling `/proc/$(pidof tailvision)/status`
   once a second. Suggested investigation: lower the working resolution or
   free the full-size buffers (frame, corrected frame, warp output, RGB copy)
   before JPEG encoding.
2. **Captures are serialised, with no queue limit** (`src/capture.rs`,
   `src/web.rs`, MCP in `main.rs`). Symptom: with 4 clients each request takes
   about 43 s (14.5 s min), because each waits for the others' captures. Memory does
   not grow (RSS peak is the same as with one client), so it is a latency/timeout
   problem, not a memory one. Reproduction: start 4 loops (shot, debug, MCP
   take_screenshot, MCP capture_debug) as in phase e. Suggested: document the
   expected latency, or make the second and later callers reuse the newest
   frame.
   **Status (tip 4178e43 + 1472f3b): partly fixed.** Captures are still
   serialised (one job holds the camera), but commit `1472f3b` coalesces identical
   concurrent still requests into one batch (N identical requests cost at most
   two captures) and caps waiting distinct requests at `MAX_WAITING = 4`, failing
   the rest at once with "camera busy" (`CaptureQueue` in `src/main.rs`). Tests:
   `capture_queue::tests::concurrent_identical_requests_share_at_most_two_captures`
   and `capture_queue::tests::busy_beyond_max_waiting_distinct_requests` (both
   pass under `cargo test`). Mapping of a busy capture to HTTP 503
   (`HttpError::into_response`, `src/main.rs`): **checked on the host**, commit
   `7672991`, tests `busy_is_http_503`, `busy_with_context_is_http_503`,
   `busy_from_a_real_full_queue_is_http_503` and `non_busy_errors_stay_http_500`
   (in `src/main.rs`). A live request through the router on a board was not run. Different requests (the 4-way mix in phase e) still wait for each other.
   The 43 s / 14.5 s figures above predate the queue and were not re-measured.
   Plan #596: the BusyBox argv[0] stand-in (B) ran on tailvision-01 as a CPU/BusyBox test run, not a recording ([busybox-argv0-check.md](busybox-argv0-check.md)); the TMPDIR test fixes (C, `d37529b`, `0fb8b05`) are host only.

Raw per-second sample logs (about 35 kB) are not included; the figures above
are computed from them (`S` lines: time, VmRSS, VmHWM, VmSize, Threads,
utime, stime, MemAvailable).

To reproduce on a unit with a screen in view, use the commands in "Method"
unchanged and compare phases c-e; these numbers are expected to rise with
real content.
