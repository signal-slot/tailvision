# Recording check — tailvision-02

## Baseline (before recording)

- Date: 2026-12-14 (unit clock 18:40 UTC; /shot.jpg timing and md5 re-run at 19:22 UTC, idle MemAvailable then 57260 kB, loadavg 3.27 3.11 3.09)
- Unit: tailvision-02, LicheeRV Nano W (SG2002 riscv64), Camera Module 3 Wide, SD image 20261109 (`/etc/os-release`: Buildroot VERSION_ID 2023.11.2, VERSION 20261109, i.e. image build 20261109 on a Buildroot 2023.11.2 base), kernel `5.10.4-tag-20261109 #19 PREEMPT` (riscv64), 131 MB RAM, no swap.
- Nothing was installed, replaced or restarted. md5 of all three binaries was identical before and after the measurements (re-checked again at 20:15 UTC). Only the runtime camera lock was toggled by `calibrate_camera` (see 3).
- Measured from the task machine over the tailnet at `http://100.118.151.87` (the host name `tailvision-02` does not resolve for curl from the task machine; ssh works by name). The tailnet is trusted without a Bearer key. The same URLs on 127.0.0.1 answer `unauthorized: set Authorization: Bearer <access key>` (53 bytes), so on-device timing of /shot.jpg needs the key from `/var/lib/tailvision/config.json`. The key is not copied here.

### 1. Binaries

Command: `ssh root@tailvision-02 -- 'md5sum /usr/bin/tailvision /usr/bin/cvi-still /usr/bin/cvi-still.orig; ls -l ...; /usr/bin/tailvision --version'`

| file | md5 | size | mtime |
|---|---|---|---|
| /usr/bin/tailvision | 8395e7be8cb5153da2f24ec7b941485a | 6484920 | Dec 13 13:48 |
| /usr/bin/cvi-still | f3c6495937d9bf99f6cb4bc3056b20c9 | 204848 | Dec 13 03:46 |
| /usr/bin/cvi-still.orig | cf46f057f72db016e7493096b309ca43 | 197464 | Jan 1 1970 |

`tailvision --version` prints `tailvision 0.1.0`. cvi-still has no version flag (`--help` prints usage). Started by `/etc/init.d/S96tailvision` with no extra args (`/etc/default/tailvision` absent). Still command seen in `ps`:
`cvi-still --nopreview --encoding jpg --output - --timeout 1500 --quality 85 --autofocus-on-capture --metadata /tmp/tailvision-meta-<pid>-<n>.json --metadata-format json`.

### 2. GET /shot.jpg wall time (5 runs)

Command: `for i in 1 2 3 4 5; do curl -s -m30 -o /dev/null -w '%{time_total} %{size_download}\n' http://100.118.151.87/shot.jpg; done`

| run | seconds | bytes |
|---|---|---|
| 1 | 5.495 | 1861773 |
| 2 | 5.706 | 1874699 |
| 3 | 6.180 | 1877764 |
| 4 | 5.779 | 1869243 |
| 5 | 5.871 | 1876861 |

**Median 5.779 s** (min 5.495, max 6.180; two other runs of the same 5 at 18:40 and 20:15 UTC gave medians 5.836 s and 6.072 s, so the spread across runs is about ±0.3 s). Frame is 2304x1296, ~1.88 MB JPEG q85. This includes a ~1.5 s `--timeout`, autofocus-on-capture, and the transfer of ~1.9 MB over Wi-Fi + tailnet (tailscaled shows up in CPU during the transfer), so it is not pure capture time.

### 3. MCP tools (JSON-RPC `tools/call` on `http://100.118.151.87/mcp` with curl, `time_total`)

| tool | args | time | result text (one line) |
|---|---|---|---|
| take_screenshot | `region=[860,170,1100,410]` | 6.34 / 6.46 / 6.56 s (3 runs) | `screen 185x42 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(914,367) TR=(1099,367) BR=(1099,409) BL=(914,409); fills 0% of the frame (...); 4011 bytes JPEG` (runs 2 and 3: 195x39 and 190x35, so detection on the dark M5Stack UI is unstable and picks a sliver, not the screen) |
| capture_debug | none | 16.98 s | `screen 2304x1296 from a 2304x1296 CSI? frame corrected ...; corners (Auto) TL=(777,229) TR=(1232,217) BR=(1225,527) BL=(761,591); fills 5% of the frame ...; 1584261 bytes JPEG` (reply ~2.1 MB: whole raw frame as image) |
| calibrate_camera | none | 13.60 s | `camera locked: lens -1.68 dpt, shutter 32.7 ms, gain 16.00, awb r2.46 b1.37; lens not measured, keeping λ -0.0365: found clear edge points on only 1 of the screen's sides; show something bright on the device and keep the whole screen in view` |
| calibrate_camera | `lock=false` | 0.25 s | `camera back to automatic focus, exposure and white balance` |

Notes: locked auto-exposure shutter is 32.7 ms (gain 16) in the current light, which is longer than one 60 Hz frame (16.7 ms), relevant for the one-frame-glitch goal. `calibrate_camera` locks state at runtime only; I returned it to automatic with `lock=false` (no earlier calibration is visible in the log, so automatic was presumably the previous state). take_screenshot with a region looks like one still capture plus detection (~6.4 s, ≈ /shot.jpg time).

### 4. Memory, load, CPU

Commands: `free`, `grep ... /proc/meminfo`, `cat /proc/loadavg`, `top -b -n1`, a loop of `top -b -n1; grep MemAvail /proc/meminfo` every 0.5 s while a /shot.jpg was fetched from the host.

- Idle: MemTotal 130868 kB, MemFree 4792 kB, Cached 49164 kB, **MemAvailable 52552 kB**, used 70848 kB, swap 0, CmaTotal 0 (no CMA). loadavg 3.86 / 3.30 / 3.16 (this is a baseline on this board; the background load is mostly tailscaled and Wi-Fi driver threads, not the camera). CPU idle snapshot: 9% usr 9% sys 81% idle (the top and tailscaled itself were the largest). `tailvision` itself: 0% CPU, VSZ 17560 kB (13%).
- During a still (one /shot.jpg): `cvi-still` runs ~1.5 s at 15–33% CPU per sample, VSZ 3972–6888 kB; whole-system CPU about 35–45% usr, 7–16% sys, 42–58% idle. MemAvailable dips from ~50.8 MB to ~49.0 MB (min seen 49020 kB), MemFree to ~4.3 MB. Then while the 1.9 MB response is sent, tailscaled takes 67–75% CPU and the CPU is 0% idle for ~1.5 s; MemAvailable ~49.3–51.0 MB. Afterwards: idle again at ~83–90%, MemAvailable 53.2–53.8 MB.
- ION (`/sys/kernel/debug/ion/` has `carveout`, `cvi_carveout_heap_dump`, `cvi_ion_system_contig_heap_heap_dump`, `cvi_ion_system_heap_heap_dump`, `ion_system_contig_heap`, `ion_system_heap`: they are directories here, `cat` fails with "Is a directory", not read further). `/proc/cvitek/vb` says `vb_pool has not inited yet` when no capture is running (the pipeline is built per still). `/proc/iomem`: System RAM 80000000–8fdfffff only (the last ~2 MB above 0x8fe00000 and the multimedia carveout are not listed as System RAM).

### 5. VENC and kernel modules

- Device nodes present: `/dev/cvi_vc_enc0` … `/dev/cvi_vc_enc8`, `/dev/cvi_vc_dec0` … `/dev/cvi_vc_dec8`, `/dev/cvi-vi`, `cvi-vpss`, `cvi-vo`, `cvi-mipi-rx`, `cvi-base`, `cvi-sys`, `cvi-rgn`, `cvi-dwa`, `cvi-ive`, `cvi-tpu0`, `cvi-mon0`, `cvi-fast-image`, `/dev/ion`. No device named *venc* (the encoder is `cvi_vc_enc*`).
- `/proc/cvitek/` has `h264e h265e jpege venc vdec codec vb vi vpss isp sys rgn gdc vo vo_disp rc mon log power vi_dbg`. `/proc/cvitek/venc`: `Module: [VENC] System Build Time [#1 PREEMPT Sun Dec 17 22:49:31 CST 2023]`, VencDebugMask 0x1.
- `lsmod` (relevant): `soph_vc_driver` 715600 (used by `soph_jpeg`, `soph_vcodec`), `soph_jpeg`, `soph_vcodec`, `soph_vi`, `soph_vpss`, `soph_vo`, `soph_mipi_rx`, `soph_snsr_i2c`, `soph_base`, `soph_sys`, `soph_rgn`, `soph_dwa`, `soph_fast_image`, `soph_rtos_cmdqu`, `soph_ive`, `soph_tpu`, plus Wi-Fi `8733bs`, `aic8800_fdrv`, `aic8800_bsp`, `cfg80211`. The vcodec driver is loaded (h264e/h265e/jpege are visible in /proc).

### 6. Free space (where an MP4 can be written)

Command: `df -h / /tmp /root /run /var/log; mount | grep -E 'tmpfs|mmcblk'`

| path | fs | size | available |
|---|---|---|---|
| / and /root (the `/root` directory is empty, on the root fs) | ext4 on /dev/mmcblk0p2 | 115.2 GB | 108.0 GB |
| /tmp | tmpfs (RAM) | 63.9 MB | 63.6 MB |
| /run | tmpfs (RAM) | 63.9 MB | 63.7 MB |

`/tmp` is RAM-backed and 64 MB of the 131 MB total, so a 60 s recording must not be written there in full (a 60 s ~2 Mbit/s MP4 is ~15 MB, but it also takes real RAM from the ~50 MB available). `/root` (SD card, ext4, 108 GB free) is the safe place for an MP4 that is written while it is encoded.

### Commands

```
export H=http://100.118.151.87
ssh root@tailvision-02 -- 'md5sum /usr/bin/tailvision /usr/bin/cvi-still /usr/bin/cvi-still.orig'
for i in 1 2 3 4 5; do curl -s -m30 -o /dev/null -w '%{time_total} %{size_download}\n' $H/shot.jpg; done
# MCP: initialize (Accept: application/json,text/event-stream; keep Mcp-Session-Id), notifications/initialized, then tools/call
#   take_screenshot {"region":[860,170,1100,410]}, capture_debug {}, calibrate_camera {}, calibrate_camera {"lock":false}
ssh root@tailvision-02 -- 'free; grep -E "MemTotal|MemFree|MemAvailable|Cached|Cma" /proc/meminfo; cat /proc/loadavg; top -b -n1'
ssh root@tailvision-02 -- 'ls /dev | grep -i -E "venc|cvi|vc"; lsmod; ls /proc/cvitek; df -h / /tmp /root /run'
```

<!-- verify-02: add the "After recording" measurements below this line. -->
