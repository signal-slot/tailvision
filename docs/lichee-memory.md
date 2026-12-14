# LicheeRV Nano memory layout and tailvision RSS under load (board, read-only)

Date: 2026-12-14, 08:13-08:20 UTC (board uptime 1:22-1:28). Unit: `tailvision-01`
(LicheeRV Nano W, SG2002, Camera Module 3 Wide), kernel
`5.10.4-tag-20261109 #19 PREEMPT Tue Nov 10 10:18:34 CST 2026 riscv64`, BusyBox init.
Access: shared ssh and the unit's MCP server only. Nothing was installed, copied, restarted,
mounted or written on the unit.

Binary: `/usr/bin/tailvision` (`/proc/409/exe -> /usr/bin/tailvision`), sha256
`2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25`, PID 409.

| | Start (08:13:59 UTC, up 1:22) | End (08:18:17 UTC, up 1:27) |
|---|---|---|
| sha256 `/usr/bin/tailvision` | `2b6632ee…3133cf25` | `2b6632ee…3133cf25` (identical) |
| PID | 409 | 409 |
| VmRSS / VmHWM / VmSize (kB) | 5372 / 33772 / 15476 | 2460 / 33772 / 15476 |

`/proc/cmdline`: `root=/dev/mmcblk0p2 rootwait rw console=ttyS0,115200 earlycon=sbi riscv.fwsz=0x80000 release loglevel=0`.

**Outcome:** of 256 MiB physical RAM, the kernel allocator manages **130868 kB (127.8 MiB,
50%)**. The rest is a fixed 105 MiB ION carveout, an 8000 kB framebuffer region, and
kernel/firmware overhead. There is no CMA (`CmaTotal: 0 kB`). tailvision idles at
**2.4-5.4 MB RSS** and peaks at **32.3 MB RSS (`capture_debug`)**. VmHWM stays at
**33772 kB** for the whole run (an earlier `capture_debug` on this process set it).
MemAvailable bottoms at **28976 kB (22% of MemTotal)** during the second `capture_debug`.
No OOM and no restart.

This answers these items in `docs/host-audit.md`:
- §5: "Did not run: RSS while capturing, encoding JPEG, serving MCP or the setup page; RSS on a
  board; the LicheeRV's reserved ION/camera memory (not found, so the free RAM for userland is
  **not recorded**)." The reservation and the RAM left for userland are in section 1. RSS on the
  board while capturing, encoding JPEG and serving MCP is in section 2. The setup page was not
  exercised.
- Open items, for the planner: "A real board check of everything above: ISA on a C906, LicheeRV
  detection, USB console, and RSS under load." This doc answers only the "RSS under load" part.

## 1. Reservations

| Item | Where / source | Value |
|---|---|---|
| Physical RAM | DT `/memory/reg` = base 0x80000000, size 0x0fe00000; `/proc/iomem` `80000000-8fdfffff : System RAM`; boot log `Memory: 128228K/260096K available (... 131868K reserved, 0K cma-reserved)` | 256 MiB part (vendor figure); kernel sees **260096 kB (254 MiB)**. Top 2 MiB (0x8fe00000..0x8fffffff) is not given to Linux |
| ION `carveout` heap | DT `reserved-memory/ion/size` = 0x06900000 (`compatible = "ion-region"`, no `reg`: placed dynamically); boot log `Ion memory setup at 0x0000000089500000 size 105 MiB` | **105 MiB (107520 kB)**, 0x89500000..0x8fdfffff |
| of which RTOS share | boot log `cvi_get_rtos_ion_size, rtos ion_size get:0x1600000`, `size(exclusion of rtos_ion_size)=0x5300000` | 22 MiB for the RTOS core; 83 MiB heap for Linux |
| ION heap as debugfs reports it | `/sys/kernel/debug/ion/cvi_carveout_heap_dump/summary` | `carveout heap size:110100480 bytes`; idle use 589824 B (two `ISP_SHARED_BUFFER_0` of 294912 B) |
| `cvifb` | DT `reserved-memory/cvifb`: `alloc-ranges` base 0x88d30000 size 0x7d0000, `size` 0x7d0000 | **8000 kB (7.8 MiB)**, 0x88d30000..0x894fffff |
| `mmode_resv0@80000000` | DT `reg` base 0x80000000, size 0x40000 | 256 kB M-mode/OpenSBI (cmdline `riscv.fwsz=0x80000` = 512 kB firmware window) |
| CMA | `/proc/meminfo` `CmaTotal: 0 kB`, `CmaFree: 0 kB`; boot log `0K cma-reserved`; `/sys/kernel/debug/cma` absent | **none** |
| ION system heaps | `/sys/kernel/debug/ion/{ion_system_heap,ion_system_contig_heap}` | exist; they draw from normal RAM; no use seen |
| `/dev/ion`, `/sys/class/ion` | `ls` | `/dev/ion` present; `/sys/class/ion` absent |
| debugfs | `mount`: `debugfs on /sys/kernel/debug type debugfs (rw,relatime)`, already mounted (not by this check) | read only |
| `/proc/iomem` | device registers plus one `System RAM` line | the reservations are not separate lines |
| `dmesg` | the 565-line ring buffer now starts at 6.9 s (Wi-Fi driver noise); no line matched | the boot lines above come from `/var/log/messages.0` |

RAM left for userland:

| | kB | MiB |
|---|---|---|
| Physical RAM (0x80000000..0x8fffffff) | 262144 | 256.0 |
| Visible to the kernel (System RAM, DT `/memory`) | 260096 | 254.0 |
| ION carveout (incl. the 22 MiB RTOS share) | 107520 | 105.0 |
| `cvifb` reserved region | 8000 | 7.8 |
| Kernel image, memmap, pools, M-mode, other (computed remainder) | 13708 | 13.4 |
| **MemTotal (what the allocator manages)** | **130868** | **127.8** |

The 13708 kB remainder is computed (260096 − 130868 − 107520 − 8000); no counter reports it.
It agrees with the boot log: 131868 kB reserved at boot, minus the 2468 kB initrd and 172 kB
init freed later, is 129228 kB. 260096 − 129228 = 130868 kB = MemTotal. ION, framebuffer and
firmware/kernel together are 131276 kB (50.1% of 262144 kB); ION alone is 41%. There is no swap
(`SwapTotal: 0`), and `CommitLimit` is 65432 kB. Idle MemAvailable is about 55-60 MB, because
most of the ~50 MB page cache can be reclaimed.

ION carveout use (`/sys/kernel/debug/ion/carveout/num_of_alloc_bytes`, sampled with the rest)
idles at 589824 B. It holds **26083328 B (24.9 MiB)** while each capture runs (`cvi-still`), then
drops back to idle. The watermark `alloc_bytes_wm` is 29069312 B (27.7 MiB) at the start and at
the end, so this run did not raise it. The capture path never used more than about 33% of the
83 MiB Linux-side heap. The carveout lies outside MemTotal, so ION use does not reduce
MemAvailable.

## 2. RSS under load

Sampler: one `sh` loop piped into a single ssh session
(`ssh root@tailvision-01 -- 'sh -s' < sampler.sh`; the output was kept on the task host, and
nothing was written on the unit). It took a sample about every 0.58 s: `/proc/409/status`
(VmRSS, VmHWM, VmSize), VmRSS of every live `cvi-still`, `/proc/meminfo` (MemFree,
MemAvailable, Cached, CmaFree) and the ION `num_of_alloc_bytes`. 520 samples cover board uptime
4981.95-5281.33 s (299 s).

The calls ran one at a time:
- `take_screenshot` ×5. Calls 1 and 5 ran full detection, and call 1 also used
  `output_width=800`. Calls 2-4 used `reuse_detection`. All five used `quality=40`.
- `capture_debug` ×2. Call 1 used `quality=40` (810137 B JPEG); call 2 used the default quality
  (1735135 B JPEG).
- `/shot.jpg` ×3.

Before and after each call, a board-uptime mark was read over ssh, so each window is accurate to
about ±1 s (ssh latency). The task host cannot reach the unit over http
(`curl http://tailvision-01/shot.jpg` fails in 1 ms), so `/shot.jpg` was fetched on the unit:
- `http://127.0.0.1/shot.jpg` first: three tries, each `401` with 53 B, because loopback is not
  an authorised peer. These appear as the "gap" row.
- Then the unit's own tailnet address, `http://100.92.89.19/shot.jpg`: `200` each time, with
  2030426, 1948701 and 1949820 B in 4.44, 3.97 and 4.22 s.

Values are in kB unless noted. "cvi-still RSS peak (n)" gives the largest VmRSS of a
`cvi-still` and the largest number alive at once.

| Phase | samples | tailvision RSS min | RSS peak | VmSize peak | VmHWM | cvi-still RSS peak (n) | MemAvailable min | MemFree min | Cached min | ION peak |
|---|---|---|---|---|---|---|---|---|---|---|
| idle before | 50 | 4632 | 5372 | 15476 | 33772 | - (0) | 55428 | 2896 | 51060 | 0.6 MiB |
| take_screenshot 1 (auto, 800 px) | 23 | 4524 | **24360** | 37480 | 33772 | 1884 (1) | 38820 | 2580 | 36336 | 24.9 MiB |
| take_screenshot 2 (cached) | 14 | 3796 | 20360 | 36136 | 33772 | 1928 (1) | 49464 | 2864 | 41372 | 24.9 MiB |
| take_screenshot 3 (cached) | 13 | 3680 | 14024 | 28716 | 33772 | 1912 (1) | 48748 | 5700 | 40584 | 24.9 MiB |
| take_screenshot 4 (cached) | 14 | 3328 | 13600 | 28712 | 33772 | 1912 (1) | 48524 | 3760 | 40416 | 24.9 MiB |
| take_screenshot 5 (auto) | 17 | 3368 | 16852 | 37108 | 33772 | 1912 (1) | 40904 | 5328 | 26116 | 24.9 MiB |
| capture_debug 1 (quality 40) | 31 | 3816 | 31816 | 45736 | 33772 | 1924 (1) | 31072 | 2196 | 29068 | 24.9 MiB |
| capture_debug 2 (default quality) | 39 | 4128 | **32284** | **48932** | 33772 | 1852 (1) | **28976** | 2188 | 25748 | 24.9 MiB |
| gap: loopback `/shot.jpg` tries (401) | 46 | 4272 | 4668 | 17548 | 33772 | - (0) | 54804 | 2720 | 49304 | 0.6 MiB |
| /shot.jpg 1 | 16 | 4368 | 6432 | 23776 | 33772 | 1900 (1) | 54064 | **1972** | 50124 | 24.9 MiB |
| /shot.jpg 2 | 14 | 4264 | 4444 | 21724 | 33772 | 1860 (1) | 52684 | 2424 | 50220 | 24.9 MiB |
| /shot.jpg 3 | 16 | 3956 | 5892 | 21724 | 33772 | 1900 (1) | 55396 | 5872 | 47332 | 24.9 MiB |
| idle after | 227 | 2420 | 3956 | 17544 | 33772 | - (0) | 52740 | 2536 | 47548 | 0.6 MiB |

| Summary | Value |
|---|---|
| tailvision VmRSS idle before / after | 4.6-5.4 MB / 2.4-4.0 MB |
| tailvision VmRSS peak | **32284 kB** at uptime 5091.4 s (`capture_debug` 2, after `cvi-still` had exited, i.e. during undistortion/drawing/JPEG encoding). At ~0.6 s sampling a slightly higher instant is possible |
| tailvision VmHWM start / end | 33772 kB / **33772 kB**. An earlier `capture_debug` on this process set it, and this run never went above it |
| tailvision VmSize peak | 48932 kB |
| cvi-still VmRSS | max 1928 kB. Each capture starts one short-lived process; the samples never show two at once |
| `take_screenshot` peak RSS | 13.6-24.4 MB; full detection is the highest |
| `/shot.jpg` peak RSS | 4.4-6.4 MB: the response is served from `cvi-still` output, and tailvision stays near idle |
| MemAvailable idle (max) before / after | 59684 kB / 58768 kB |
| MemAvailable minimum under load | **28976 kB** (`capture_debug` 2) |
| MemFree minimum | 1972 kB. The page cache is reclaimed on demand; MemAvailable is the figure that counts |
| Headroom at the peak | MemAvailable 29.0 MB = 22% of MemTotal, with tailvision at ~32 MB RSS |
| CmaFree | 0 in every sample (no CMA) |
| OOM / restarts | none: `grep -ciE "oom\|killed process" /var/log/messages` = 0, `logread` = 0, PID 409 throughout, same sha256 |

## Conclusion on headroom

Userland has 127.8 MiB. The worst case measured is `capture_debug`: a full 2304×1296 frame,
lens-corrected, sent as a JPEG of up to 1.7 MB. It took tailvision to ~32 MB RSS (VmHWM
33.8 MB), and the system still had ~29 MB MemAvailable, slightly less than tailvision's own
peak. Most of the idle ~59 MB comes back from the page cache on demand. RSS and MemAvailable
went back to idle values after every call, so this shows no sign of a leak; idle RSS after the
run is lower than before. The 24.9 MiB of ION used during a capture sits outside MemTotal and
far below the 83 MiB Linux-side heap. One sequential `capture_debug` fits. A second one running
at the same moment would need another ~28 MB on top of the ~29 MB left. That would come close to
exhausting MemAvailable with no swap, so it is the case to watch; it was not run here. The load
average was 3.0-3.4 with tailvision idle; this was not investigated.

The figures agree within a few MB with an earlier run of the same check on the same process
(task 01a2738c, uptime 3942-4158 s: peak 33028 kB, MemAvailable min 26800 kB). They also agree
with `docs/host-audit.md` §5's emulated idle figure (about 14.5 MB under qemu, which includes
qemu's own overhead).

## Commands run

```
ssh root@tailvision-01 -- 'date -u; uptime; uname -a; cat /proc/cmdline; P=$(pidof tailvision); ls -l /proc/$P/exe; sha256sum /usr/bin/tailvision; grep -E "Vm(RSS|HWM|Size)" /proc/$P/status; grep -E "MemTotal|MemFree|MemAvail|^Cached|Cma|Swap|CommitLimit" /proc/meminfo; mount | grep debugfs; ls -d /dev/ion /sys/class/ion /sys/kernel/debug/cma /sys/kernel/debug/ion; ls /sys/kernel/debug/ion /sys/kernel/debug/ion/carveout; cat /sys/kernel/debug/ion/carveout/{num_of_alloc_bytes,alloc_bytes_wm}'
ssh root@tailvision-01 -- 'dmesg | grep -iE "cma|ion |reserved|memory"; grep -hiE "ion memory|Memory: |cma-reserved|rtos_ion|heap" /var/log/messages*; cat /proc/iomem; od -An -tx1 /proc/device-tree/reserved-memory/*/{reg,size,alloc-ranges,compatible} /proc/device-tree/memory*/reg; cat /sys/kernel/debug/ion/cvi_carveout_heap_dump/*'
ssh root@tailvision-01 -- 'sh -s' < sampler.sh          # read-only loop, 520 samples
ssh root@tailvision-01 -- 'echo mark ... $(cut -d" " -f1 /proc/uptime)'   # between calls
MCP: take_screenshot x5, capture_debug x2
curl http://tailvision-01/shot.jpg                       # from the task host: not reachable
ssh root@tailvision-01 -- 'curl -s -o /dev/null http://127.0.0.1/shot.jpg'      # x3, 401
ssh root@tailvision-01 -- 'curl -s -o /dev/null http://100.92.89.19/shot.jpg'   # x3, 200, 4 s apart
ssh root@tailvision-01 -- 'P=$(pidof tailvision); sha256sum /usr/bin/tailvision; ls -l /proc/$P/exe; grep -E "Vm(RSS|HWM|Size)" /proc/$P/status; cat /sys/kernel/debug/ion/carveout/{num_of_alloc_bytes,alloc_bytes_wm}; grep -ciE "oom|killed process" /var/log/messages'
```

`sampler.sh` (run by `sh` on the unit and read from stdin; it has no file on the unit):

```
P=409; i=0
while [ $i -lt 520 ]; do
  u=$(cut -d' ' -f1 /proc/uptime)
  t=$(awk '/^Vm(RSS|HWM|Size)/{printf "%s=%s ",$1,$2}' /proc/$P/status)
  c=""; for q in $(pidof cvi-still); do c="$c$(awk '/^VmRSS/{print $2}' /proc/$q/status 2>/dev/null),"; done
  m=$(awk '/^(MemFree|MemAvailable|Cached|CmaFree):/{printf "%s=%s ",$1,$2}' /proc/meminfo)
  ion=$(cat /sys/kernel/debug/ion/carveout/num_of_alloc_bytes)
  echo "$u $t cvi=$c $m ion=$ion"; sleep 0.5; i=$((i+1))
done
```

## Run on the board

- sha256, PID, uptime, `uname -a`, `/proc/cmdline` and VmRSS/VmHWM at the start and the end
  (unchanged).
- Reservation survey: `/proc/meminfo`, `dmesg`, the boot log in `/var/log/messages.0`,
  `/proc/iomem`, `/proc/device-tree/memory` and `reserved-memory/*`, ION debugfs (carveout
  counters, `cvi_carveout_heap_dump`), `/dev/ion`, `/sys/class/ion`, `/sys/kernel/debug/cma`.
- Idle sampling; 5 `take_screenshot`, 2 `capture_debug` and 3 `/shot.jpg` (200), each one at a
  time; idle sampling again. Recorded: tailvision and `cvi-still` RSS,
  MemFree/MemAvailable/Cached/CmaFree, and ION carveout use.

## Not run

- `/shot.jpg` from another host: the unit is not reachable over http from the task host, so it
  was fetched on the unit through its tailnet address. `/debug.jpg` was not fetched.
- `tap`, `swipe`, `type_text`, `press_key`, `list_formats`, and `calibrate_camera` (which changes
  the camera state).
- The setup web page, Wi-Fi/Tailscale reconnects, a long soak, and concurrent requests (two
  `capture_debug` at once).
- `/proc/zoneinfo` and `/proc/<pid>/smaps` were not read. The MemTotal split uses meminfo, the
  device tree and the boot log.
- No install, restart, flash, mount, config change or write on the unit. The camera points at a
  desk and monitor and is not aimed at a device screen (fill 6-28%). That does not matter for a
  memory measurement, but the auto detection picked different quads between calls.
