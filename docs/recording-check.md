# Recording check — tailvision-02

## Baseline (before recording)

- Date: 2026-12-14, 20:56–20:59 UTC (unit clock).
- Unit: tailvision-02, LicheeRV Nano W (SG2002, riscv64), Raspberry Pi Camera Module 3 Wide (`imx708_wide`), SD image 20261109 (`/etc/os-release`: Buildroot 2023.11.2, VERSION 20261109), kernel `5.10.4-tag-20261109 #19 PREEMPT Tue Nov 10 10:18:34 CST 2026` riscv64, 130868 kB RAM, no swap, up 7 h 50 min.
- Nothing was installed, replaced or restarted, and the M5Stack, FRDM-MCXA153 and camera were not touched. The md5s of the three binaries below were the same at 20:56 and at 20:59 UTC. The only runtime change was `calibrate_camera`, which was returned to automatic with `lock=false` straight away (see 3). `/var/lib/tailvision/config.json` (67 bytes, only `mcp_key`) was rewritten by tailvision at that moment. Its size did not change.
- Scene at the time: the room was dim. Frames are grainy (auto exposure at shutter 32.7 ms, gain 16). Both LCDs show as bright blobs in the middle of the frame (see 3).
- Network path: from the task machine the name `tailvision-02` does not resolve for HTTP, so HTTP went to the unit's tailnet address `http://100.64.0.2` (no Bearer needed on the tailnet). ssh used the name. On the unit, `127.0.0.1` needs `Authorization: Bearer <mcp_key>` from `/var/lib/tailvision/config.json`. The key was read on the unit only and is not copied here.

### 1. Binaries

| file | md5 | size | mtime |
|---|---|---|---|
| /usr/bin/tailvision | 8395e7be8cb5153da2f24ec7b941485a | 6484920 | Dec 13 13:48 |
| /usr/bin/cvi-still | f3c6495937d9bf99f6cb4bc3056b20c9 | 204848 | Dec 13 03:46 |
| /usr/bin/cvi-still.orig | cf46f057f72db016e7493096b309ca43 | 197464 | Jan 1 1970 |

- `tailvision --version` → `tailvision 0.1.0`. cvi-still has no version flag.
- Started by `/etc/init.d/S96tailvision` (PID 407, `logger -t tailvision`). `/etc/default/tailvision` is absent, so no extra arguments are passed.
- The still command line seen in `top` during a capture: `cvi-still --nopreview --encoding jpg --output - --timeout 1500 --quality 85 --autofocus-on-capture --metadata /tmp/tailvision-meta-407-<n>.json --metadata-format json`. The pipeline is built for each still: `/proc/cvitek/vb` shows no pool between captures.
- Sensor mode (`list_formats`): `imx708_wide [2304x1296 10-bit RGGB]`, one mode `SRGGB10 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]`.

### 2. GET /shot.jpg wall time (5 runs)

| run | over tailnet (s) | bytes | on the unit, loopback (s) | bytes |
|---|---|---|---|---|
| 1 | 5.997 | 1862208 | 4.102 | 1853831 |
| 2 | 5.882 | 1874266 | 4.260 | 1875316 |
| 3 | 5.561 | 1878805 | 3.852 | 1882980 |
| 4 | 5.985 | 1869632 | 3.859 | 1865966 |
| 5 | 5.872 | 1878015 | 4.150 | 1871379 |
| **median** | **5.882** | | **4.102** | |

The frame is 2304x1296, a JPEG of about 1.87 MB at q85. Loopback time is still capture plus JPEG: cvi-still's 1.5 s `--timeout`, autofocus on capture, and the pipeline set up for each still. The tailnet run adds about 1.8 s to send 1.9 MB over Wi-Fi with tailscaled, which uses 70 % CPU while it sends (see 4). A sixth tailnet fetch, taken during the CPU sampling in 4, took 5.598 s.

### 3. MCP tools

Each call was a JSON-RPC `tools/call` POST to `http://100.64.0.2/mcp` after `initialize` and `notifications/initialized`. The time is curl's `time_total` for the `tools/call` only, and the text is the reply's text content.

| tool | arguments | time (s) | reply size | result text |
|---|---|---|---|---|
| take_screenshot | `{"region":[860,170,1100,410]}` (M5Stack) | 6.927 | 5230 B | `screen 184x38 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(915,371) TR=(1099,371) BR=(1099,409) BL=(915,409); fills 0% of the frame (the screen is small in the frame: move the camera closer or zoom); 3588 bytes JPEG` |
| take_screenshot | same, run 2 | 6.309 | 5494 B | `screen 191x37 ... corners (Auto) TL=(904,372) TR=(1095,372) BR=(1095,409) BL=(904,409); fills 0% of the frame (...); 3786 bytes JPEG` |
| take_screenshot | `{"region":[860,170,1100,410],"reuse_detection":true}` | 5.347 | 5232 B | `screen 191x37 ... corners (Cached) TL=(904,372) TR=(1095,372) BR=(1095,409) BL=(904,409); fills 0% of the frame (...); 3587 bytes JPEG` |
| take_screenshot | `{"region":[830,440,1225,785]}` (FRDM TFT) | 7.725 | 12411 B | `screen 248x144 ... corners (Auto) TL=(886,440) TR=(1134,440) BR=(1134,584) BL=(886,584); fills 1% of the frame (...); 8972 bytes JPEG` |
| capture_debug | `{}` | 16.337 | 2146218 B | `screen 2304x1296 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(821,398) TR=(1910,0) BR=(2227,562) BL=(1507,1056); fills 26% of the frame; 1609374 bytes JPEG` |
| capture_debug | `{"quality":50}` (through the MCP client, not timed) | – | – | `screen 2304x1296 ... corners (Auto) TL=(775,213) TR=(1231,233) BR=(1226,523) BL=(759,599); fills 5% of the frame (the screen is small in the frame: move the camera closer or zoom); 897144 bytes JPEG` |
| calibrate_camera | `{}` | 14.866 | 2512182 B | `camera locked: lens -2.80 dpt, shutter 32.7 ms, gain 16.00, awb r2.60 b1.39; lens not measured, keeping λ -0.0365: found clear edge points on only 1 of the screen's sides; show something bright on the device and keep the whole screen in view` |
| calibrate_camera | `{"lock":false}` | 0.037 | 191 B | `camera back to automatic focus, exposure and white balance` |
| list_formats | `{}` | 0.401 | 297 B | `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a) Modes: 'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]` |

Notes for the recording work:

- With the M5Stack region, detection in the current dark scene does not find the screen. It finds a thin strip, 37–38 px high, at the bottom of the box (y 371–409). The FRDM region gives a 248x144 box, which is only the top part of the 395x345 region. Whole-frame `capture_debug` outlines a different quad on each run (26 % and 5 % of the frame). In the 5 % run the outline was a box around both lit LCDs. With this lighting, the glitch finder should not rely on fresh auto-detection; pass `region`, `manual_corners` or `reuse_detection`.
- `reuse_detection` saves about 1.0–1.6 s per screenshot (5.35 s against 6.31–6.93 s).
- Auto exposure in this light is **32.7 ms, gain 16**. That is about two 60 Hz frames (16.7 ms). The only sensor mode is 2304x1296 at 30 fps (a 33.3 ms frame), so the current setup already integrates over about one 30 fps frame interval.

### 4. Memory, load and CPU

Idle, with no capture running:

| measure | value |
|---|---|
| `free` (kB) | total 130868, used 73652, free 3404, shared 524, buff/cache 53812, available 50972 |
| `/proc/meminfo` | MemFree 3376 kB, **MemAvailable 50944 kB**, Cached 49136 kB, SwapTotal 0, **CmaTotal 0 / CmaFree 0** (no CMA) |
| loadavg | 4.32 3.67 3.31 (Wi-Fi and kernel threads in D state keep it at about 3–4 even when the CPU is about 90 % idle) |
| CPU (`top -b -n1`) | 0–10 % usr, 9–16 % sys, 76–90 % idle |
| tailvision (PID 407) | 0 % CPU, VSZ 16–18 MB, VmRSS 5848 kB, VmHWM 38624 kB, 5 threads |
| ION | `/sys/kernel/debug/ion/` has `carveout`, `cvi_carveout_heap_dump`, `cvi_ion_system_contig_heap_heap_dump`, `cvi_ion_system_heap_heap_dump`, `ion_system_contig_heap`, `ion_system_heap`. The multimedia memory is an ION carveout outside the kernel's 128 MB, not CMA. |

During one still (`top -b -n1` and MemAvailable every 0.5 s on the unit, while the task machine fetched `/shot.jpg`, 5.598 s):

| phase | CPU | processes | MemAvailable |
|---|---|---|---|
| before | 10 usr / 10 sys / 80 idle | – | 51008 kB |
| cvi-still running (about 2.5 s) | 7–45 usr, 14–23 sys, 15–76 idle, up to 38 % io | cvi-still 8–23 % CPU, VSZ 3972→6888 kB. tailvision VSZ 22.5 MB, 18 % CPU while it reads the JPEG | 50288 → **46208 kB (min)** |
| sending the JPEG (about 1 s) | 33–46 usr, 53–66 sys, **0 idle** | tailscaled 69–71 % CPU | 48492 → 50164 kB |
| after | 0–8 usr, 8–16 sys, 76–90 idle | – | 50796–50816 kB |

A still therefore costs about 5 MB of MemAvailable for a short time and leaves about 46 MB free. A tailnet download takes the whole CPU while it lasts, so streaming an MP4 out while recording would compete with the encoder feed.

### 5. VENC device nodes and kernel modules

- `/dev`: `cvi_vc_enc0` … `cvi_vc_enc8` (the hardware encoder; no node is named `*venc*`), `cvi_vc_dec0` … `cvi_vc_dec8`, `ion`, `cvi-vi`, `cvi-vpss`, `cvi-vo`, `cvi-mipi-rx`, `cvi-base`, `cvi-sys`, `cvi-rgn`, `cvi-dwa`, `cvi-ive`, `cvi-tpu0`, `cvi-mon0`, `cvi-fast-image`, `cvi-rtos-cmdqu`, `cvi-saradc0`, `cvitekaadc`, `cvitekadac`.
- `lsmod` (camera and codec modules): `soph_vc_driver` 715600, `soph_vcodec` 31026 (used by soph_vc_driver, soph_jpeg), `soph_jpeg` 11827, `soph_vi` 348929, `soph_vpss` 388495, `soph_vo` 100694, `soph_mipi_rx` 60525, `soph_snsr_i2c` 9341, `soph_base` 106641, `soph_sys` 61270, `soph_rgn` 101624, `soph_dwa` 48605, `soph_ive` 205753, `soph_tpu` 31977, `soph_fast_image` 32955, `soph_rtos_cmdqu` 25701, and `soph_mon`, `soph_rtc`, `soph_clock_cooling`, `soph_wdt`, `soph_saradc`, `soph_pwm`.
- `/proc/cvitek/`: `codec gdc h264e h265e isp jpege log mon power rc rgn sys vb vdec venc vi vi_dbg vo vo_disp vpss`. `/proc/cvitek/venc` reports `Module: [VENC] System Build Time [#1 PREEMPT Sun Dec 17 22:49:31 CST 2023]`.
- Conclusion: the H.264/H.265 encoder driver is loaded and its nodes exist. Nothing needs to be added to the image for VENC.

### 6. Free space (where an MP4 can be written)

| path | filesystem | size | available |
|---|---|---|---|
| `/` and `/root` (same fs, `/root` holds 2 entries) | ext4 on /dev/mmcblk0p2 (SD card) | 115.2 GB | 108.0 GB |
| `/tmp` | tmpfs (RAM) | 63.9 MB | 63.6 MB |
| `/run` | tmpfs (RAM) | 63.9 MB | 63.7 MB |

`/tmp` is RAM. Anything written there comes out of the ~50 MB MemAvailable, so a long recording should not go to `/tmp`. A 60 s H.264 file at 2 Mbit/s is about 15 MB. The SD card (`/root` or another directory on `/`) has 108 GB free and is the place for an MP4 written while it is encoded.

### Commands used

```sh
# 1. binaries and system (ssh by name)
ssh root@tailvision-02 -- 'date -u; md5sum /usr/bin/tailvision /usr/bin/cvi-still /usr/bin/cvi-still.orig; ls -l /usr/bin/tailvision /usr/bin/cvi-still*; /usr/bin/tailvision --version; cat /etc/os-release; uname -a; ls /etc/default/tailvision; ps | grep -E "tailvision|cvi"; uptime'

# 2. /shot.jpg, 5 runs over the tailnet ...
H=http://100.64.0.2
for i in 1 2 3 4 5; do curl -s -m30 -o /dev/null -w '%{http_code} %{time_total} %{size_download}\n' $H/shot.jpg; done
# ... and on the unit via loopback (the key stays on the unit)
ssh root@tailvision-02 -- 'K=$(sed -n "s/.*\"mcp_key\" *: *\"\([^\"]*\)\".*/\1/p" /var/lib/tailvision/config.json); for i in 1 2 3 4 5; do curl -s -m30 -o /dev/null -H "Authorization: Bearer $K" -w "%{http_code} %{time_total} %{size_download}\n" http://127.0.0.1/shot.jpg; done'

# 3. MCP tools: initialize, notifications/initialized, then a timed tools/call
A='Accept: application/json, text/event-stream'; C='Content-Type: application/json'
curl -s -D hdr -o /dev/null -H "$A" -H "$C" $H/mcp -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"baseline","version":"1"}}}'
S=$(grep -i '^mcp-session-id' hdr | cut -d' ' -f2 | tr -d '\r')
curl -s -o /dev/null -H "$A" -H "$C" -H "Mcp-Session-Id: $S" $H/mcp -d '{"jsonrpc":"2.0","method":"notifications/initialized"}'
curl -s -o out -w '%{time_total} %{size_download}\n' -H "$A" -H "$C" -H "Mcp-Session-Id: $S" $H/mcp \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"take_screenshot","arguments":{"region":[860,170,1100,410]}}}'
#   then the same for: take_screenshot {"region":[860,170,1100,410],"reuse_detection":true},
#   take_screenshot {"region":[830,440,1225,785]}, capture_debug {}, list_formats {},
#   calibrate_camera {}, calibrate_camera {"lock":false}

# 4. memory, load, CPU (idle)
ssh root@tailvision-02 -- 'free; grep -E "^(MemTotal|MemFree|MemAvailable|Cached|Cma|Swap)" /proc/meminfo; cat /proc/loadavg; top -b -n1 | head -14; grep -E "VmRSS|VmHWM|Threads" /proc/$(pidof tailvision)/status; ls /sys/kernel/debug/ion/; head -3 /proc/cvitek/vb'
# ... and during one still: sample on the unit while the host fetches /shot.jpg
ssh root@tailvision-02 -- 'for i in $(seq 1 16); do top -b -n1 | grep -E "^CPU|cvi-still|tailvision$|tailscaled" | grep -v grep | tr -s " " | tr "\n" "|"; grep MemAvail /proc/meminfo; sleep 0.5; done' > still.log &
sleep 1; curl -s -m30 -o /dev/null -w '%{time_total}\n' $H/shot.jpg; wait

# 5. and 6. VENC, modules, free space, md5 re-check
ssh root@tailvision-02 -- 'ls /dev | grep -i -E "venc|cvi|vc_|ion"; lsmod | grep -E "soph|cvi|vc"; ls /proc/cvitek; head -3 /proc/cvitek/venc; df -h / /tmp /root /run; ls -A /root | wc -l; md5sum /usr/bin/tailvision /usr/bin/cvi-still /usr/bin/cvi-still.orig; date -u'
```

<!-- verify-02: add the "After recording" measurements below this line, with the same commands. -->

## After recording (verify-02, 2026-12-22)

- Date: 2026-12-22, 09:08–09:33 UTC (unit clock). Base commit `f6e0bfb` (main).
- Built on the task machine: `cargo build --release --target riscv64gc-unknown-linux-musl` (tailvision, 6100056 B, md5 `646f2e7b6de8abd20fda580228375cea`), then `lichee/fetch-sdk.sh && make -C lichee/cvi-still` (cvi-still, 284864 B, md5 `9df3379f3196089cb42195781c8aa267`; `imx708.regs`, 5134 B, md5 `af1ee26b99489d4f001b7d2626f53baa`).
- Nothing was flashed, reset or touched: not the M5Stack, not the FRDM-MCXA153, not the camera. The only actions were ssh to tailvision-02, its MCP tools and its HTTP port.
- **What this run could not do.** The M5Stack was not recorded and no deliberate glitch was made on it, for two reasons that were outside this task's control:
  1. Its serial adapter `m5stack-core-basic-console:35930` did not answer during the whole run. `serial_status` said `unavailable: connecting to m5stack-core-basic-console:35930 timed out` at each of six checks between 09:08 and 09:32, and the name does not resolve from the task machine. So no serial command and no DTR/RTS pulse ([glitch-inducer.md](glitch-inducer.md)) could be sent.
  2. **The camera no longer looks at the registered scene, and it was moving during the run.** The regions from 2026-12-13 (M5Stack `[860,170,1100,410]`, FRDM `[830,440,1225,785]`) contain no screen. Between 09:17 and 09:23 the view changed completely, and in a 40 s recording at 09:30 the picture drifts steadily (about 85 px in 36 s, see 6). At 09:32 it had moved again. Nobody on this task moved it. Neither the M5Stack nor the FRDM TFT could be identified in any frame.
- So the recordings below are of the screens that were in view: two small lit panels of an unknown device, and later a tablet's lock screen. The finder's behaviour on a real change is shown by an **unplanned** blanking of those panels that happened during a recording (5), and on a one-frame glitch by injecting known frames into a real recording (7). Both are stated as such; neither is a deliberate glitch on the M5Stack.
- Scene: a dark room. Auto exposure sits at shutter 32.7 ms with total gain 512 (analogue 16 x digital 32), so automatic frames are noise-dominated, and autofocus on capture lands anywhere (10.22 dpt at 09:14, 2.45 dpt at 09:23).

### 1. Install

Before installing, the unit already ran a recording build from an earlier task (installed 2026-12-21 11:50): `/usr/bin/tailvision` md5 `a992480b6d713761b3757ea48a811e14` (6099680 B), and `/usr/bin/cvi-still` and `imx708.regs` with the same md5s as this build. `/usr/bin/tailvision.orig` (md5 `9c9afa0a…`, 6482488 B), `/usr/bin/cvi-still.orig` (`cf46f057…`) and `/usr/share/cvi-still/imx708.regs.orig` (`f6f19c77…`) already existed and were left as they were. `/var/lib/tailvision/` held `config.json` (67 B, `mcp_key` only: no camera lock, no λ) and `recordings/`. `config.json` and the replaced tailvision binary were copied to `/root/verify02c-backup/` on the unit.

Install: scp to `*.new`, `/etc/init.d/S96tailvision stop`, `mv` into place, `S96tailvision start`. The md5s on the unit match the build. `config.json` was restored from the backup (stop, copy, start) three times: after the tool checks (09:14), after the locked recordings (09:26) and after the last recording (09:31). At 09:32:58 it was byte-identical to the backup, so the unit is in automatic mode with its default λ, as before.

### 2. Stills and MCP tools

GET `/shot.jpg` on the unit over loopback (Bearer key read on the unit and not copied). "Before" is the build that was installed on 2026-12-21, not the pre-recording original. The original's numbers are in the baseline above (median 4.102 s, another scene).

| run | before install (s) | after install (s) |
|---|---|---|
| 1 | 4.887 | 4.664 |
| 2 | 4.746 | 4.213 |
| 3 | 4.442 | 4.606 |
| 4 | 4.702 | 4.654 |
| 5 | 4.742 | 4.461 |
| mean | 4.704 | 4.519 |
| median | 4.742 | 4.606 |

All ten were 200 with a 2.06–2.07 MB JPEG. A sixth, after the restart at 09:26, took 4.141 s. The still path is no slower.

MCP tools after the install (all through the connected MCP server `tailvision-02`):

| tool | arguments | result |
|---|---|---|
| capture_debug (before install) | `{"quality":60}` | 2304x1296; Auto outline over 33 % of the frame (not a screen); `screen 1` = a lit panel at TL=(636,955) TR=(810,866) BR=(910,950) BL=(770,1041) |
| take_screenshot | `{"region":[600,830,950,1080]}` | 110x116, corners (Auto) inside that panel's box: a noise patch, the panel's outline was not found |
| take_screenshot | same + `"reuse_detection":true` | 110x116, corners (Cached), the same four corners |
| take_screenshot | `{"region":[860,170,1100,410]}` (the registered M5Stack region) | 62x121 (Auto) patch of a green reflection: no screen is there any more |
| take_screenshot | `{"screen":1}` | 192x156 (Auto), `screen 1 of 1 in view`: the lit panel, saturated white |
| take_screenshot | `{"raw":true,"quality":40}` | raw 2304x1296 frame |
| list_formats | `{}` | `imx708_wide [2304x1296 10-bit RGGB]`, one mode `SRGGB10 2304x1296 [30.00 fps]` |
| calibrate_camera | `{}` at 09:14 | `camera locked: lens 10.22 dpt, shutter 32.7 ms, gain 16.00, awb r2.08 b1.62; lens not measured, keeping λ -0.0365: found clear edge points on only 1 of the screen's sides` |
| calibrate_camera | `{}` at 09:23 | `camera locked: lens 2.45 dpt, shutter 32.7 ms, gain 16.00, awb r1.88 b1.74; lens not measured, keeping λ -0.0365` |
| calibrate_camera | `{}` at 09:29 | `camera locked: lens 2.17 dpt, …; lens measured and applied: λ 0.1100: screen edges straight to 13.01 px RMS (6.93 px before, 18.63 px uncorrected; 1107 edge points)` |

Every tool answers. Each `calibrate_camera` wrote `camera_lock` (the third one also `lens_lambda`) into `config.json`; restoring the backup removed them.

### 3. Recordings and ffprobe

rec1–rec5 use the automatic camera (gain 512). rec6–rec9 were made after `calibrate_camera`, with `full_exposure:false`, which keeps the locked gain 16 (see 4).

| # | start (UTC) | how | arguments | got |
|---|---|---|---|---|
| rec1 | 09:15:26 | MCP `record` | `seconds:15, region:[600,830,950,1080]` (lit panel), fps omitted | 2304x1296, 30.01 fps, exposure 32.7 ms = 98 % of 33.3 ms, 0 dropped |
| rec2 | 09:16:00 | MCP `record` | same region, `mode:"fast", fps:120, crop:true` | **fast refused**: the box (566,856 390x248) reaches below the fast view (384,216)–(1920,1080); full mode, 120 clamped to 56.02 fps, exposure 17.2 ms = 96 %, 0 dropped; 384x240 crop |
| rec3 | 09:16:28 | MCP `record` | `manual_corners:[[640,958],[802,862],[906,950],[770,1040]], mode:"fast", fps:120, crop:true` | fast mode 1536x864 at 120.12 fps, exposure 7.9 ms = 95 %; 288x192 crop; **468 of 1797 frames dropped by the camera**, 88.6 fps delivered |
| rec4 | 09:17:09 | `GET /record.mp4?seconds=15&region=600,830,950,1080` on the unit, 36.6 s wall time | – | 200, 2304x1296, 30.01 fps, 0 dropped |
| rec5 | 09:24:24 | MCP `record`, camera locked | `seconds:15, region:[1250,730,1530,950]` (lit panel, new position) | 2304x1296, 30.01 fps, gain still 512, 0 dropped |
| rec6 | 09:24:54 | MCP `record`, camera locked | same + `full_exposure:false, reuse_detection:true` | 2304x1296, 30.01 fps, exposure 32.7 ms = 98 %, **gain 16**, 0 dropped |
| rec7 | 09:25:18 | MCP `record`, camera locked | `seconds:30`, same + `crop:true, fps:56` | 56.02 fps, exposure 17.2 ms = 96 %, gain 16, 0 dropped; 208x144 crop |
| rec8 | 09:26:00 | MCP `record`, camera locked | `seconds:30, region:[880,410,1230,720]` (tablet), `full_exposure:false, mode:"fast", fps:120, crop:true` | fast mode at 120.12 fps, exposure 7.9 ms = 95 %, gain 16; 304x240 crop; **1265 of 3603 frames dropped**, 77.9 fps delivered |
| rec9 | 09:30:43 | MCP `record`, camera locked | `seconds:40, region:[900,500,1260,780]` (tablet), `full_exposure:false, crop:true, fps:56` | 56.02 fps, gain 16, 0 dropped; 320x304 crop |

`ffprobe -v error -show_entries stream=codec_name,profile,width,height,r_frame_rate,avg_frame_rate,nb_frames:format=duration` and `ffmpeg -v error -i recN.mp4 -f null -` (static ffmpeg 7.0.2), on the files copied from the unit:

| # | codec | profile | size | r_frame_rate | avg_frame_rate | nb_frames | duration (s) | bytes | `ffmpeg -f null` |
|---|---|---|---|---|---|---|---|---|---|
| rec1 | h264 | High | 2304x1296 | 30/1 | 1125000/37487 (30.01) | 450 | 14.995 | 52786404 | clean |
| rec2 | h264 | High | 384x240 | 56/1 | 4725000/84341 (56.02) | 840 | 14.994 | 7409887 | clean |
| rec3 | h264 | High | 288x192 | 120/1 | 119610000/1349401 (88.64) | 1329 | 14.993 | 5490752 | exit 0, 4 lines `non monotonically increasing dts to muxer` (see below) |
| rec4 | h264 | High | 2304x1296 | 30/1 | 5062500/168691 (30.01) | 450 | 14.995 | 53819204 | clean |
| rec5 | h264 | High | 2304x1296 | 30/1 | 20250000/674759 (30.01) | 450 | 14.995 | 47412972 | clean |
| rec6 | h264 | High | 2304x1296 | 30/1 | 40500000/1349531 (30.01) | 450 | 14.995 | 8659003 | clean |
| rec7 | h264 | High | 208x144 | 56/1 | 50430000/900173 (56.02) | 1681 | 30.006 | 15295006 | exit 0, 3 such lines |
| rec8 | h264 | High | 304x240 | 120/1 | 30060000/385651 (77.95) | 2338 | 29.995 | 9861794 | exit 0, 4 such lines |
| rec9 | h264 | High | 320x304 | 56/1 | 201690000/3600161 (56.02) | 2241 | 40.002 | 20567702 | exit 0, 2 such lines |

About the `dts` lines: the packet timestamps in the MP4s strictly increase (rec3: 1329 packets, steps 692–8996 ticks of 1/90000 s; rec7: 1577–1636; rec8: 727–4501; none repeated). ffmpeg's null muxer uses a 1/`r_frame_rate` time base, and the camera's real frame period is slightly shorter than nominal (56.02 against 56, 120.12 against 120), so now and then two frames round to the same tick. With `-enc_time_base 1/90000 -fps_mode passthrough` rec3, rec7, rec8 and rec9 decode with no message. The files are valid.

rec4's HTTP headers: `content-type: video/mp4`, `content-length: 53819204`, `content-disposition: attachment; filename="record-20261222-091709-988.mp4"`, `x-tailvision-fps: 30.010`, `x-tailvision-frames: 450`, `x-tailvision-dropped: 0`, `x-tailvision-duration: 14.995`, `x-tailvision-glitch-events: 0`, `x-tailvision-resolution: 2304x1296`, `link: </recordings/20261222-091709-988/report.json>; rel="describedby"`. The downloaded file has the same md5 as `recordings/20261222-091709-988/video.mp4` on the unit.

The unit keeps the newest five recordings (`KEEP` in `src/record/mod.rs`): after rec9, rec5–rec9 were left and rec1–rec4 had been pruned.

### 4. Glitch finder output and noise

Straight from the `record` replies and `report.json` (score and baseline in % of the screen's contrast, glitch threshold 8). `banding` was `null` in all nine reports and every event's banding score was 0.00: no refresh banding was seen, on the saturated lit panels or on the tablet.

| rec | gain | baseline median / p95 / max | events |
|---|---|---|---|
| rec1 (30 fps) | 512 | 13.9 / 26.3 / 30.1 | none, **although the panels blanked for 3.2 s during it** (see 5) |
| rec2 (56 fps, crop) | 512 | 15.3 / 15.5 / 16.3 | none |
| rec3 (120 fps fast, 468 dropped) | 512 | 21.4 / 31.9 / 34.8 | 5 weak transients, scores 3.4, 3.2, 3.1, 2.9, 2.7 (frames 279, 285, 417, 435, 456; t = 2.056–3.530 s), all classed `animation … baseline, not a glitch` |
| rec4 (HTTP, 30 fps) | 512 | 13.8 / 14.1 / 15.5 | none |
| rec5 (30 fps, locked) | 512 | 13.2 / 13.5 / 13.8 | **frame 161, t = 4.265 s, transient, score 9.9 (over the threshold)**, d_prev 13.4, d_next 13.2, d_skip 15.5, `other: change over 1% of the screen (x 216-222, y 62-150)`; then weak 7.1, 5.5, 5.3, 5.1 |
| rec6 (30 fps, locked, `full_exposure:false`) | 16 | 3.0 / 3.1 / 3.7 | none |
| rec7 (56 fps, crop, same) | 16 | 4.5 / 4.6 / 5.1 | none |
| rec8 (120 fps fast, tablet, 1265 dropped) | 16 | 1.1 / 1.9 / 3.8 | none |
| rec9 (56 fps, tablet, 40 s) | 16 | 1.4 / 1.7 / 4.6 | none |

What this shows:

- **In a dark room the default recording is mostly sensor noise.** With `full_exposure` on (the default) the shutter is fixed to the frame period and auto exposure raises the gain to 512, also when the camera is locked (rec5). The baseline is then 13–21 % of contrast, above the glitch threshold of 8.
- **rec5's event 1 is a false positive.** Nothing happened on the panel: the [still](recording-check/verify02-rec5-noise-event1.jpg) shows a saturated white panel in all three frames and noise around it, and the event covers a 6 px strip at the box's right edge. Noise alone crossed the threshold.
- **`calibrate_camera` plus `full_exposure:false` fixes it here.** The locked shutter (32.7 ms) is still 98 % of the 30 fps frame period (96 % at 56 fps, 95 % at 120 fps, because the shutter is cut to the period), the gain stays 16, the baseline falls from 13.2 to 3.0 on the same box (rec5 against rec6) and the 15 s file from 47.4 MB to 8.7 MB. The reply still says "no gap between exposures".
- rec8 and rec9 are the nearest thing to a "normal content" baseline in this run: a static lock screen, 1.1–1.4 % median, nothing reported. A UI-animation baseline of the M5Stack could not be measured.

### 5. A real screen change the finder missed (rec1)

During rec1 the two lit panels in the analysed area went dark and came back by themselves ([frame at 5 s and at 8 s](recording-check/verify02-rec1-blanking.jpg): both panels are lit on the left and gone on the right, and an LED next to them changes from red to blue). Mean brightness of the analysed box (596,860 316x214), measured on the MP4 with ffmpeg:

| frames | time in the recording | wall clock (rec1 started 09:15:26.7, ±1 s) | box brightness (0–255) |
|---|---|---|---|
| 0–191 | 0–6.37 s | 09:15:27–09:15:33 | 181–183 |
| 192, 193 | 6.40 s, 6.43 s | 09:15:33 | 134, 107 (the step down, two frames) |
| 194–288 | 6.46–9.60 s | 09:15:33–09:15:36 | 97–103 (dark for 3.2 s) |
| 289, 290 | 9.63 s, 9.66 s | 09:15:36 | 161, 187 (the step up, two frames) |
| 291–449 | 9.70–14.99 s | 09:15:36–09:15:42 | 181–187 |

That is a 46 % drop of the box's brightness within two frames, a 3.2 s blank and an equally abrupt return: the kind of event the tool calls a Jump (blanking). **The on-board finder reported `events: none`.** The host-side `glitch_scan` on the same file and box also misses both steps; its five events are weak jumps (scores 3.4–4.6) at whole seconds (frames 90, 210, 240, 270, 420), which are the encoder's I-frames redrawing the noise. The baseline explains it: at gain 512 the dark box's frame-to-frame noise is 26–30 % (p95 26.3, max 30.1), as large as the step itself.

The same panels were dark in the first of four test stills at 09:11:46 and lit from 09:11:49 on, and dark again for about 6 s in rec3, so the blanking recurs. It did not happen again during rec6 and rec7, the low-noise recordings of the same panels, so this run has no real event recorded at gain 16.

### 6. The camera moved during rec9

rec9 (40 s, tablet lock screen, gain 16) shows the tablet about 85 px further right and 30 px lower at 38 s than at 2 s ([first frame, last frame, difference](recording-check/verify02-rec9-drift.jpg)). Sampled twice a second, the difference to the first frame grows steadily over the whole 40 s (5, 8, 11 … 74 grey levels) and the difference between consecutive samples stays at 4–14: a continuous slow drift, not one bump. The finder reported `events: none`, baseline max 4.6, and no word about movement. A slow drift is rightly not a glitch, but the tool description says a moving camera "is reported as scene movement", and here it was not. The cached corners are wrong after a few seconds of such drift.

### 7. One-frame glitch: injected into a real recording

Because nothing on the screens could be triggered, two known glitches were injected into the real rec2 (56 fps crop of the lit panel, gain 512) with ffmpeg (`lutyuv`): frame 300 with inverted luma (one frame) and frames 600–601 brightened by 60 (two frames). The file was re-encoded with libx264 keeping the timestamps, and `target/release/glitch_scan` (the same finder, host side) was run on both files. This tests the finder, not the camera.

| file | baseline median / p95 / max | events |
|---|---|---|
| rec2.mp4 (as recorded) | 11.48 / 12.28 / 15.04 | frame 56, 1.000 s, jump, 2.5 (weak, an I-frame) |
| rec2-injected.mp4 | 11.38 / 12.28 / 51.45 | **frame 300, 5.355 s, transient, 66.1 GLITCH** (prev 51.2, next 51.4, skip 14.5, dBright -20.2, rows 65 %); **frame 600, 10.710 s, flicker, 37.5 GLITCH** (prev 37.9, next 38.3, skip 0.4, dBright +51.5, rows 100 %); then frame 56, jump, 2.5 (weak) |

The injected frames have pts 5.354944 s (frame 300) and 10.709944 s (frame 600). Both are found at exactly those frames and times, ranked first, 4.7–8.3 times over the threshold, while the untouched file has nothing above 2.5. Stills, before / glitch / after: [frame 300](recording-check/verify02-injected-frame300.jpg), [frame 600](recording-check/verify02-injected-frame600.jpg). So a full-screen one-frame inversion or flash stands out even from this noisy recording; the 3.2 s blanking of section 5 did not, because its steps are smaller than the noise.

### 8. Memory and CPU while recording (rec1)

Sampled on the unit every 1.5–2 s with `free`, `top -b -n1` and `/proc/<pid>/status`, 09:15:16–09:15:52:

| phase | used kB | available kB | CPU idle | tailvision | cvi-still |
|---|---|---|---|---|---|
| detection still (09:15:16–19) | 69964–70468 | 53064–53568 | 0–63 % | RSS 5.3 MB | still mode, 17–20 % |
| detecting the screen (09:15:21–25) | 79880–91072 | 32456–43652 | 0 % | RSS 16.7–25.3 MB (VmHWM 26.5 MB), 57–92 % | – |
| recording (09:15:27–41) | 69764–74032 | 49496–53760 | 0–30 % | RSS 3.0–4.8 MB, VSZ 21.5–22.2 MB, 31–40 % | VSZ 4.1 MB, 13–15 %, often in state D |
| after (09:15:45–52) | 67912–68436 | 55084–55612 | 83–90 % in three of five samples (0 % and 50 % in the others) | RSS 4.3–5.2 MB | – |

The recording itself adds 2–6 MB of used memory and leaves about 50 MB available; the MP4 goes to the SD card, not to RAM. The peak is the screen detection before the recording (about 21 MB more, for 4 s), the same as for a screenshot.

### 9. Verdict

| item | result |
|---|---|
| build (Rust riscv64 musl, cvi-still) | ok |
| install, `.orig` kept, service restart | ok |
| `/shot.jpg` no slower | ok (mean 4.70 → 4.52 s, median 4.74 → 4.61 s) |
| take_screenshot (region, screen, reuse_detection, raw), capture_debug, calibrate_camera, list_formats | all answer; detection is poor in the dark, defocused automatic frames |
| lock/λ state restored | ok (`config.json` identical to the backup at 09:32:58) |
| MCP `record` 15 s, default fps | ok: 450 frames, 30.01 fps, exposure 98 % of the period, MP4 decodes |
| MCP `record`, fastest mode + crop | ok: fast mode refused with a clear reason when the box leaves its view (56 fps used); 120.12 fps when it fits, but the camera drops 26 % (rec3) and 35 % (rec8) of the frames |
| HTTP `/record.mp4?seconds=15` | ok (200, `video/mp4`, 450 frames, headers with fps, frames, dropped, glitch count, report link) |
| memory/CPU while recording | +2–6 MB used, tailvision 31–40 % CPU |
| recording of the M5Stack, deliberate glitch on it, its animation baseline | **not done**: serial adapter unreachable, and the M5Stack is not in the camera's (moving) view |
| glitch finder on a real change | **missed** a real 3.2 s blanking at gain 512 (5); one noise false positive over the threshold (4) |
| glitch finder on a one-frame glitch | found both injected glitches at the exact frame and time (7); injected, not on-screen |
| banding | none seen or reported |

Findings for follow-up (no code was changed here):

1. In a dark scene `record`'s default (`full_exposure:true`) runs at gain 512, where the finder both misses a real blanking (rec1) and reports noise as a glitch (rec5, score 9.9). `calibrate_camera` followed by `record` with `full_exposure:false` kept gain 16 and still exposed 95–98 % of the frame period. The tool description does not say so, and the reply gives no warning when the baseline is above the glitch threshold.
2. With `fps` omitted, `record` uses 30 fps (`requested_fps: 30.0` in report.json). The tool description says "omit for the highest the board's sensor mode allows" (56 fps in the full mode).
3. At 120 fps in the fast mode the camera drops 26–35 % of the frames (89 and 78 fps delivered) and `warnings` is empty; only the "dropped by the camera" line says so. Dropped frames are gaps a one-frame glitch can fall into.
4. A camera drifting slowly during a recording (rec9) is not reported as scene movement.
5. `list_formats` lists only the 2304x1296 30 fps mode, not the 56 fps maximum or the 1536x864 / 120 fps fast mode that `record` uses.
6. The third `calibrate_camera` applied λ 0.1100 although its own message gives a worse fit than before (13.01 px RMS against 6.93 px before).
7. For the owner of the rig: tailvision-02's camera is not fixed at the moment (the view changed several times within 25 minutes), the registered regions are stale, and the M5Stack's serial adapter is offline. `/root/r4.mp4` (56 MB) and `/root/r4.hdr` from an earlier task are still on the unit.

### Commands used (verify-02)

```sh
cargo build --release --target riscv64gc-unknown-linux-musl
LICHEE_CACHE=$CONNECTED_DEPS_DIR/tailvision-lichee sh lichee/fetch-sdk.sh
LICHEE_CACHE=$CONNECTED_DEPS_DIR/tailvision-lichee make -C lichee/cvi-still
# stills, before and after the install (key read on the unit only)
ssh root@tailvision-02 -- 'K=$(sed -n "s/.*\"mcp_key\" *: *\"\([^\"]*\)\".*/\1/p" /var/lib/tailvision/config.json); for i in 1 2 3 4 5; do curl -s -o /dev/null -w "%{http_code} %{time_total}s %{size_download}B\n" -H "Authorization: Bearer $K" http://127.0.0.1/shot.jpg; done'
# backup, install, restore
ssh root@tailvision-02 -- 'mkdir -p /root/verify02c-backup; cp -a /var/lib/tailvision/config.json /root/verify02c-backup/; cp -p /usr/bin/tailvision /root/verify02c-backup/tailvision.before'
ssh root@tailvision-02 -- 'for f in /usr/bin/tailvision /usr/bin/cvi-still /usr/share/cvi-still/imx708.regs; do [ -e $f.orig ] || cp -p $f $f.orig; done; /etc/init.d/S96tailvision stop; mv /usr/bin/tailvision.new /usr/bin/tailvision; mv /usr/bin/cvi-still.new /usr/bin/cvi-still; mv /usr/share/cvi-still/imx708.regs.new /usr/share/cvi-still/imx708.regs; /etc/init.d/S96tailvision start'
ssh root@tailvision-02 -- '/etc/init.d/S96tailvision stop; cp -a /root/verify02c-backup/config.json /var/lib/tailvision/config.json; /etc/init.d/S96tailvision start'
# HTTP recording (on the unit), then copied with scp
ssh root@tailvision-02 -- 'K=…; curl -s -D r4.hdr -o r4.mp4 -H "Authorization: Bearer $K" "http://127.0.0.1/record.mp4?seconds=15&region=600,830,950,1080"'
# monitoring during rec1
ssh root@tailvision-02 -- 'for i in $(seq 1 22); do date -u +%T; free | sed -n 2p; top -b -n1 | sed -n "2p;/tailvision$\|cvi-still/p"; grep -E "VmRSS|VmHWM" /proc/$(pidof tailvision)/status; sleep 1.5; done'
# checks
ffprobe -v error -show_entries stream=codec_name,profile,width,height,r_frame_rate,avg_frame_rate,nb_frames:format=duration -of compact recN.mp4
ffmpeg -v error -i recN.mp4 -f null -
ffmpeg -v error -i recN.mp4 -enc_time_base 1/90000 -fps_mode passthrough -f null -
# brightness of the analysed box per frame (rec1)
ffmpeg -v error -i rec1.mp4 -vf "crop=316:214:596:860,scale=1:1:flags=area,format=gray" -f rawvideo - | od -An -tu1
# injected glitches and host-side scan
ffmpeg -i rec2.mp4 -vf "lutyuv=y=negval:enable='eq(n\,300)',lutyuv=y='clip(val+60,0,255)':enable='between(n\,600\,601)'" -fps_mode passthrough -enc_time_base 1/90000 -c:v libx264 -crf 18 -pix_fmt yuv420p rec2-injected.mp4
cargo build --release --bin glitch_scan
target/release/glitch_scan rec1.mp4 --region 596,860,912,1074 --ffmpeg $(which ffmpeg) --out scan-rec1
target/release/glitch_scan rec2.mp4 --ffmpeg $(which ffmpeg) --out scan-orig
target/release/glitch_scan rec2-injected.mp4 --ffmpeg $(which ffmpeg) --out scan-inj
```

# Recording check — tailvision-01 AM62P

**Verdict: the AM62P flicker was not observed, because the AM62P's screen was not in the camera's view.** Between 07:12 and 08:02 UTC on 2026-12-21 (unit clock), tailvision-01's camera saw a shelf, a wall and the cables behind a desk. The only LCD in view was a small, unlit TFT on a dev board, cut off by the bottom edge of the frame. The camera was not moved for this check (hard rule). So a different scene from the one in earlier checks (am62p-recon, am62p-early, am62p-flicker-now) is not a change I made. The recording pipeline was still exercised end to end on that TFT: 15 recordings, 4 min 30 s of video between 07:37 and 07:52 UTC. Nothing in them is AM62P data. **No AM62P events, period, duration, affected area or appearance can be given from this run.**

## Install

- Built from `main` at 313b211 (the task clone had no `connected/integration` ref): `cargo build --release --target riscv64gc-unknown-linux-musl` (5 min 25 s), `lichee/fetch-sdk.sh` into a cache directory, then `make -C lichee/cvi-still`.
- Installed with `deploy/install-lichee.sh root@tailvision-01`. That script restarted `/etc/init.d/S96tailvision`. The `.orig` files it found were kept unchanged: `/usr/bin/tailvision.orig` (6482488 B) and `/usr/bin/cvi-still.orig` (197464 B).

| file | before | after (installed) |
|---|---|---|
| /usr/bin/tailvision | 9fe761ca88ce792c5abda8fa484022c8, 6580024 B | 2a75d1d3aaea72144962110f19916618, 6098344 B |
| /usr/bin/cvi-still | f3c6495937d9bf99f6cb4bc3056b20c9, 204848 B | 9df3379f3196089cb42195781c8aa267, 284864 B |

- Recordings go to the default `--record-dir`, `/var/lib/tailvision/recordings`. It is on the SD card root (`/dev/mmcblk0p2`, 108 GB free), not on tmpfs. Nothing was written to `/tmp` or `/var/log`. Retention keeps the last 5 recordings, so older ones (including tries 1–8 below) were deleted by the unit itself.
- MemAvailable on the unit: 62.7 MB before install, 56.5 MB before the first recording, 59.7 MB after 15 recordings. Peak memory during a recording was not sampled.

## Tools after install

| tool | arguments | time | result |
|---|---|---|---|
| take_screenshot | `region=[1280,960,1740,1296]` | 3.61 s | OK, 391x193. The auto corners are skewed because the TFT is cut off by the frame edge |
| take_screenshot | same + `reuse_detection` | 2.94 s | OK (Cached) |
| capture_debug | `quality=50` (bright scene, 07:35) | 11.07 s | OK. It outlines a 6 % quad over the desk, not a screen |
| calibrate_camera | `{}`, then `lock=false` | 16.78 s / 0.04 s | OK: `shutter 32.7 ms, gain 4.72`. **Side effect:** it measured λ 0.12 from the wrong "screen" and stored `lens_lambda` in config.json. I removed that key (the startup log before and after install shows the default λ −0.0365) and restarted tailvision |
| take_screenshot | `manual_corners` (dark scene, 08:01) | 5.96 s | OK, 405x306 |
| capture_debug | `quality=50` (dark scene, 08:01) | 8.65 s | **error** `no screen-like quadrilateral found ...`. This is detection failing in the near-black, high-noise scene, not a crash |
| capture_debug | same + `manual_corners` | 12.28 s | OK |
| list_formats | – | 0.02 s | `imx708_wide [2304x1296 10-bit RGGB]`, `2304x1296 [30.00 fps ...]` |

Verdicts: take_screenshot **works**, capture_debug **works** (it needs `manual_corners` once the room is dark), calibrate_camera **works** but should not be run on this framing (see above). The new binaries were left installed.

### Still timing (`GET /shot.jpg` over the tailnet, 5 runs each)

| when | scene | runs (s) | median | vs tv01-baseline median ≈ 5.0 s |
|---|---|---|---|---|
| 07:13, old binaries | bright room | 2.555, 2.316, 2.462 | 2.46 | faster |
| 07:35, new binaries | bright room | 2.539, 2.470, 2.474, 2.466, 2.470 | **2.47** | faster |
| 08:01, new binaries | dark room | 6.491, 6.612, 6.667, 7.190, 6.512 | **6.61** | slower |

With the scene unchanged, the new binaries match the old ones (2.47 s against 2.46 s). The time depends on the scene. In the bright room the JPEG is about 0.61 MB and stills take about 2.5 s. In the dark room the noisy JPEG is about 2.08 MB and stills take about 6.6 s. Most of that difference is the larger JPEG and auto exposure, not the recording code. The tv01-baseline 5.0 s was measured in the dark AM62P scene at gain 304. No timing with the old binaries in the dark room was taken, so the 6.6 s is not compared like for like.

## Region used and why

- The region from the request, `[1080,280,1600,790]`, and the am62p-flicker-now framing (screen at about x 276–2185, y 391–1198) are both stale. A `/shot.jpg` at 07:12 (below) shows a ceiling or shelf board over most of the frame, a wall on the left and cables at the bottom. A lit Slint demo is nowhere in the frame.
- Whole-frame `capture_debug` (07:12) outlined two quads: number 1 is a dark box with buttons, and number 2 is a 9 % quad over the desk and cables. Neither is a screen. The only LCD, at about x 1285–1700, y 985–1296 of the raw 2304x1296 frame, is an **unlit** TFT showing reflections only.
- `region=[1280,960,1740,1296]` was used for the first recording. Detection there put the BR corner at y 1363, below the frame, so the tool analysed the whole frame and said so in its warning. All later recordings used `manual_corners=[[1315,985],[1690,1070],[1690,1290],[1285,1290]]` on the TFT glass, which gave an analysis box of `1268,984 460x312`.
- Scene brightness: mean luma of the shot was 180 for the whole frame and 161 in the TFT box at 07:12. At 07:51 it was 121 and 96. The room light went off at about **07:48:01 UTC**, which is frame 279 of try 8. calibrate_camera at 07:35, in the bright scene, read shutter 32.7 ms and gain 4.72. The gain in the dark was not read, because reading it means another calibrate_camera.

![framing 07:12](recording-check/tv01-am62p-framing-0712.jpg)

*Raw frame at 07:12 UTC, scaled to 768x432. No AM62P screen is in view. The unlit TFT is at the bottom, right of centre.*

![dark 07:51](recording-check/tv01-am62p-dark-0751.jpg)

*Raw frame at 07:51 UTC, after the room light went off. Gain noise dominates.*

## Recordings

The mode giving the most frames per second on this framing was `mode=full` at `fps=56`. `fast` (120 fps) cannot see the TFT: the reply says so and falls back to full (try F below). Each try was a `record` call over MCP (`POST http://100.64.0.1/mcp`). Wall-clock times are the UTC start of the tools/call.

| try | start (UTC) | args | frames / fps / dropped | baseline median / p95 / max | events (worst first) | recording id |
|---|---|---|---|---|---|---|
| A | 07:37:27 | 15 s, `region`, no fps | 450 / 30.0 / 0, 2304x1296 | 0.2 / 0.2 / 7.4 | f37 jump 7.4 (weak), AE start dip | 20261221-073734-468 |
| B | 07:37:55 | 15 s, `fps=56, mode=full`, manual corners | 839 / 56.0 / 1, 1920x1072 | 1.4 / 1.5 / 16.4 | f37 jump 6.4 (weak), AE start dip | 20261221-073800-876 |
| 1 | 07:42:50 | 20 s, as B | 1117 / 55.9 / 1 | 1.4 / 1.5 / 29.5 | **f343 t=5.571 s transient 9.8**, class other, 51 % area; f37 jump 7.9 (weak) | 20261221-074256-008 |
| 2 | 07:43:34 | as 1 | 1120 / 56.0 / 0 | 1.4 / 1.4 / 17.5 | f37 jump 7.6 (weak) | 20261221-074339-789 |
| 3 | 07:44:17 | as 1 | 1120 / 56.0 / 0 | 1.4 / 1.4 / 17.8 | f37 jump 7.9 (weak); f41 flicker 2.0 (weak) | 20261221-074422-246 |
| 4 | 07:45:00 | as 1 | 1120 / 56.0 / 0 | 1.4 / 1.4 / 17.7 | f37 jump 8.1 | 20261221-074506-151 |
| 5 | 07:45:43 | as 1 | 1120 / 56.0 / 0 | 1.4 / 1.4 / 17.6 | f37 jump 7.9 (weak) | 20261221-074548-880 |
| 6 | 07:46:26 | as 1 | 1120 / 56.0 / 0 | 1.4 / 1.4 / 17.2 | f37 jump 7.0 (weak) | 20261221-074631-690 |
| 7 | 07:47:08 | as 1 | 1120 / 56.0 / 0 | 1.4 / 1.4 / 17.9 | f37 jump 8.0 (weak) | 20261221-074714-226 |
| 8 | 07:47:51 | as 1 | 1120 / 56.0 / 0 | 26.1 / 26.5 / 27.0 | **f279 t=4.391 s jump 10.8**, dip −61 % lasting (room light off); f37 jump 7.2 (weak); f286 transient 3.4 (animation, weak) | 20261221-074757-345 |
| 9 | 07:48:37 | as 1 | 1120 / 56.0 / 0 | 26.1 / 26.4 / 26.9 | none | 20261221-074842-282 |
| 10 | 07:49:18 | as 1 | 1120 / 56.0 / 0 | 26.1 / 26.4 / 26.8 | none | 20261221-074924-408 |
| 11 | 07:50:01 | as 1 | 1120 / 56.0 / 0 | 26.1 / 26.5 / 27.0 | none | 20261221-075006-310 |
| 12 | 07:50:42 | as 1 | 1120 / 56.0 / 0 | 26.1 / 26.4 / 27.1 | none | 20261221-075047-809 |
| F | 07:52:02 | 5 s, `fps=120, mode=fast` | 280 / 56.0 / 0 | 27.0 / 27.3 / 27.9 | none (full mode used, see reply) | 20261221-075208-321 |

What the events are. None of them is AM62P flicker, and no AM62P is in view:

- **Frame 37, t ≈ 0.07 s, in every recording while the room was lit:** a brightness drop of −57 to −59 % that lasts (class `dip`, "from this frame on"). This is the camera settling at the start of the recording: it shows at 30 fps with 32.7 ms exposure (try A) as well as at 56 fps with the full-frame 17.2 ms (try B onwards), so it is the start-up auto exposure, not one particular exposure value. It is reported, usually as `weak`, and in try 4 it reached 8.1, just over the glitch threshold of 8. It is an artefact of the recording start, not a screen event. It is listed here and not hidden; later items may want to skip the first ~40 frames (see Handoff).
- **Try 1, frame 343, t = 5.571 s, transient 9.8:** the one frame scored "glitch" on the unlit TFT. d_prev 29.5, d_next 17.8, d_skip 17.7, brightness −12.8 %, rows 34 %, class `other` over 51 % of the box. This is also the only 20 s recording with a frame dropped by the camera (1 of 1117). The still shows the middle frame as noise-like texture. The MP4 had already been deleted by retention when I went to look at frames 340–346, so whether it is in the encoded video or only in the analysis stream was not checked. It could be a camera or ISP frame artefact next to the dropped frame. It is **not** screen content: the TFT is off.
- **Try 8, frame 279, t = 4.391 s, jump 10.8, dip −61 % lasting:** the room light going off. The class is `dip` (lasting), not a one-frame glitch, so the finder told it apart correctly. After it, the baseline frame-to-frame difference is 26 % of contrast (gain noise). Tries 9–12 and F, in that dark scene, report **no events**.

Stills, each `before | event frame | after | difference`, from the reply:

![try B start dip](recording-check/tv01-am62p-rec2-start-dip.jpg)

*Try B, frame 37: the exposure change at the start of the recording (lasting dip).*

![try 1 frame 343](recording-check/tv01-am62p-try1-frame343.jpg)

*Try 1, frame 343: a one-frame noise-like frame (transient 9.8), next to the run's one dropped camera frame.*

![try 8 lights off](recording-check/tv01-am62p-try8-lights-off.jpg)

*Try 8, frame 279: the room light going off (lasting dip, −61 %).*

### Watch time

From 07:37:27 to 07:52:14 UTC (about 15 min), 15 recordings held 4 min 30 s of 30–56 fps video, of which 4 min 15 s was at 56 fps. There were pauses of about 15 s between tries, with the earlier timings and stills before. The flicker the owner reports (every ~2 s) would have given about 135 events in that time. None could be seen, because the AM62P's screen is not in the frame. The flicker was **not observed**, and that says nothing about whether it still happens.

### Full MCP replies

Try B (15 s, 56 fps, bright room; the stills content is omitted):

```
recorded 15.0 s: 1920x1072 H.264, 839 frames, 56.0 fps average, 8.8 MB
camera: mode 2304x1296, 56.02 fps (frame period 17.9 ms); exposure 17.2 ms = 96% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 839 frames, 1 dropped by the camera, 0 encoder errors
glitch analysis of the box 1268,984 460x312 (Manual screen corners):
frames 839 (dropped 1), 56.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 1.4, p95 1.5, max 16.4
events (score >= 8 = glitch; below = weak, likely animation or noise):
1. frame 37 t=0.071s jump score 6.4 d_prev 16.4 d_next 4.4 d_skip 18.2 brightness -57.2 rows 100% (weak)
   looks like: dip: whole-screen brightness dip of -33% from this frame on (lasting change) (95% of the screen changed alike) [area 95% bbox 0,0 320x218; scores brightness 0.69 blank 0.00 band 0.00 tear 0.00 shift 0.00 local 0.00 banding 0.00 animation 0.00]
hint: a glitch differs from both neighbours (d_prev, d_next high) while they agree (d_skip low); animation changes steadily (d_prev ~ d_next ~ d_skip, near the baseline). Flicker scores are brightness steps in % of the mean brightness. Banding drifts steadily every frame and is factored out; a real glitch shows in one or two frames only.
files: 20261221-073800-876/video.mp4, 20261221-073800-876/report.json, 20261221-073800-876/glitch-1.jpg (each glitch-N.jpg: before | glitch | after | difference, N as in the event list)
download (HTTP GET with the same Authorization: Bearer <key> as /mcp, off the tailnet): MP4 http://100.64.0.1/recordings/20261221-073800-876/video.mp4 , report http://100.64.0.1/recordings/20261221-073800-876/report.json
[resource_link video.mp4 video/mp4 8767332 B]
MP4: http://100.64.0.1/recordings/20261221-073800-876/video.mp4
event 1 (glitch-1.jpg): Jump at frame 37, 0.07 s, score 6.4: before | glitch | after | difference
[image/jpeg]
```

Try 1 (20 s, 56 fps, the run with the transient), event lines:

```
recorded 20.0 s: 1920x1072 H.264, 1117 frames, 55.9 fps average, 11.4 MB
camera: mode 2304x1296, 56.02 fps (frame period 17.9 ms); exposure 17.2 ms = 96% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 1117 frames, 1 dropped by the camera, 0 encoder errors
glitch analysis of the box 1268,984 460x312 (Manual screen corners):
frames 1117 (dropped 1), 55.9 fps measured
baseline frame-to-frame difference (% of screen contrast): median 1.4, p95 1.5, max 29.5
events (score >= 8 = glitch; below = weak, likely animation or noise):
1. frame 343 t=5.571s transient score 9.8 d_prev 29.5 d_next 17.8 d_skip 17.7 brightness -12.8 rows 34%
   looks like: other: change over 51% of the screen (x 0-320, y 0-218) with no simple shape, lasting 1 frame [area 51% bbox 0,0 320x218; scores brightness 0.00 blank 0.00 band 0.00 tear 0.00 shift 0.00 local 0.00 banding 0.00 animation 0.00]
2. frame 37 t=0.071s jump score 7.9 d_prev 17.8 d_next 4.4 d_skip 19.5 brightness -59.1 rows 100% (weak)
   looks like: dip: whole-screen brightness dip of -34% from this frame on (lasting change) (92% of the screen changed alike) [area 92% bbox 0,0 320x218; scores brightness 0.62 blank 0.00 band 0.00 tear 0.00 shift 0.00 local 0.00 banding 0.00 animation 0.00]
```

Try 9 (20 s, 56 fps, dark room): the baseline with no events, the whole reply (1576 B):

```
recorded 20.0 s: 1920x1072 H.264, 1120 frames, 56.0 fps average, 29.2 MB
camera: mode 2304x1296, 56.02 fps (frame period 17.9 ms); exposure 17.2 ms = 96% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 1120 frames, 0 dropped by the camera, 0 encoder errors
glitch analysis of the box 1268,984 460x312 (Manual screen corners):
frames 1120 (dropped 0), 56.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 26.1, p95 26.4, max 26.9
events: none (no frame stood out from its neighbours by 2 or more)
hint: a glitch differs from both neighbours (d_prev, d_next high) while they agree (d_skip low); animation changes steadily (d_prev ~ d_next ~ d_skip, near the baseline). Flicker scores are brightness steps in % of the mean brightness. Banding drifts steadily every frame and is factored out; a real glitch shows in one or two frames only.
files: 20261221-074842-282/video.mp4, 20261221-074842-282/report.json
download (HTTP GET with the same Authorization: Bearer <key> as /mcp, off the tailnet): MP4 http://100.64.0.1/recordings/20261221-074842-282/video.mp4 , report http://100.64.0.1/recordings/20261221-074842-282/report.json
[resource_link video.mp4 video/mp4]
MP4: http://100.64.0.1/recordings/20261221-074842-282/video.mp4
```

Try F (`mode=fast`, `fps=120`): the fallback lines:

```
camera: mode 2304x1296, 56.02 fps (frame period 17.9 ms), the requested 120.0 fps clamped to the mode's maximum 56.02; exposure 17.2 ms = 96% of the frame period: no gap between exposures that a one-frame event could fall into
mode fast (fast as asked) is not used: the screen (box 1268,984 460x312 of the full frame) reaches outside the fast mode's field of view (384,216 to 1920,1080); the full mode was used, fps is limited to 56.02
```

### ffprobe / ffmpeg

The task machine's image has **no ffprobe or ffmpeg**. The unit has ffprobe and ffmpeg 4.4.4, so these ran on the unit on the stored files. Each MP4 was also downloaded over the tailnet with `GET /recordings/<id>/video.mp4`: HTTP 200, the same byte count, and for A and B the same md5 as on the unit. It starts with an `ftyp isom` box.

```
$ ffprobe -v error -show_entries stream=codec_name,width,height,avg_frame_rate,nb_frames:format=duration <file>
# try A 20261221-073734-468 (no fps given)
codec_name=h264 width=2304 height=1296 avg_frame_rate=13500000/449857 (30.01) nb_frames=450 duration=14.995233
# try B 20261221-073800-876 (fps=56)
codec_name=h264 width=1920 height=1072 avg_frame_rate=4719375/84341 (55.96) nb_frames=839 duration=14.993956
# try 9 20261221-074842-282 (fps=56, dark)
codec_name=h264 width=1920 height=1072 avg_frame_rate=6720000/119953 (56.02) nb_frames=1120 duration=19.992167
  profile=High level=42 pix_fmt=yuv420p
$ ffmpeg -v error -i <file> -f null -      # A, B and 9: no output, exit 0
```

On the unit's C906, the full software decode of try 9 (29 MB) took several minutes.

# Recording check — tailvision-01 AM62P, wired record path (verify-01b, 2026-12-22)

**Verdict: no ~2 s AM62P flicker was found. No lit AM62P screen is visible in the camera's view, so the flicker could not be characterised.** The check ran between 12:44 and 12:49 UTC on 2026-12-22 (unit clock), in a lit room. The requested region `[1080,280,1600,790]` shows a frosted, translucent white shelf panel and the shelf rail below it. The scene matches the 2026-12-21 framing above. Behind the panel there is a faint, steady pink patch (raw frame about x 1150–1240, y 400–520) and faint vertical stripes. Whether that is the AM62P's LCD seen through the panel cannot be told from the camera. The camera was not moved. The AM62P was not touched, logged into, flashed or rebooted.

The wired record path worked end to end, over MCP and over HTTP, in fast mode (120 fps asked) and in full mode (56 and 10 fps). Every MP4 is valid H.264 and is within 0.02 s of the requested length. In five recordings (85 s of video, 4,569 frames), the glitch finder reported 4 events, all `weak` (scores 2.6–5.1, threshold 8). All four fall in the first 0.45 s of their recording, during the camera's start-up exposure settling. None recurs. **Since nothing recurs, there is no period, no duration in frames, no affected area and no flicker appearance to report for the AM62P.** An offline per-frame brightness trace of the box and of the pink patch shows no ~2 s modulation either (see below).

![overview](recording-check/am62p/overview-56fps-frame100.jpg)

*Frame 100 of recording 2 (full mode, 56 fps; MP4 1920x1072 scaled to 640x358). The yellow box is the requested region, drawn approximately, because the region is in lens-corrected coordinates. The pink patch is inside the box, left of centre.*

## Binaries and commit

- Source: `main` at 1774ec2. The task clone has no `connected/integration` ref, and this tip contains the record-wire item. Build: `cargo build --release --target riscv64gc-unknown-linux-musl` (5 min 24 s). Then `lichee/fetch-sdk.sh` with `LICHEE_CACHE` in the machine's dependency cache (Sipeed image 20261109), and `make -C lichee/cvi-still`.
- Installed with `deploy/install-lichee.sh root@tailvision-01` at 12:44 UTC ("Stopping tailvision: OK / Starting tailvision: OK"). The existing `.orig` files were kept. The binaries built from 1774ec2 are byte-identical to the ones the unit already ran: the same md5 as the build of 92fa2a9 that an earlier, closed run of this item had installed at 10:16. Between those commits nothing that goes into the unit's binaries changed.

| file | md5 | size |
|---|---|---|
| /usr/bin/tailvision (installed) | 87058db81caee016fc0abd551d9c6a27 | 6208200 |
| /usr/bin/cvi-still (installed) | 9df3379f3196089cb42195781c8aa267 | 284864 |
| /usr/bin/tailvision.orig (kept) | 9c9afa0a88e71cf17d54ac9cd89e4d4e | 6482488 |
| /usr/bin/cvi-still.orig (kept) | cf46f057f72db016e7493096b309ca43 | 197464 |

- The unit has `/dev/cvi_vc_enc0`, and `/proc/device-tree/model` reads `LicheeRv Nano`. Recordings go to `/var/lib/tailvision/recordings` on the SD root. MemAvailable was 55.6 MB before install, 53.4 MB after the HTTP recordings and 43.7 MB at 12:49, after the last one. tailvision (pid 2937 after the restart) was still running at 12:49, with the new binaries in place.

## take_screenshot after install

- `region=[1080,280,1600,790]`, 12:45: OK, `screen 800x244 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(1081.1,603.9) TR=(1598.9,664.6) BR=(1594.6,789.2) BL=(1080.0,763.2); fills 2% of the frame`. Detection inside the region picks the white shelf rail at the bottom of the box. It is the most screen-like quad there, but it is not a screen.
- capture_debug with the same region: OK, with the same corners.
- `manual_corners=[[1080,280],[1600,280],[1600,790],[1080,790]]`, 12:49, after all recordings: OK, `screen 800x785 ... corners (Manual) ...; fills 9% of the frame`. The image shows the frosted panel with the pink patch and the rail.

## Recordings

| # | start (UTC) | route | args | mode / video | frames / dropped / fps | analysed box | baseline median / p95 / max | events | id |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 12:45:33 | MCP `record` | 15 s, `region`, `mode=fast`, `fps=120` | fast 1536x864 @120.12, MP4 912x512, exposure 7.9 ms (95 %), gain 42.8x asked, capped at 16x | 1237 / 564 / 82.5 | 664,378 598x210 (Auto: the rail) | 1.2 / 1.8 / 10.6 | 1 weak (jump 4.9) | 20261222-124533-557 |
| 2 | 12:45:59 | MCP `record` | 20 s, `manual_corners` = region, `mode=full`, `fps=56` | full 2304x1296 @56.02, MP4 1920x1072, exposure 17.2 ms (96 %), gain 4.8x | 1120 / 0 / 56.0 | 1048,234 598x590 (Manual) | 0.6 / 0.6 / 6.8 | **none** | 20261222-124559-289 |
| 3 | 12:46:35 | GET `/record.mp4?seconds=15&region=1080,280,1600,790&fps=120` | auto → fast | fast, MP4 912x512, gain 39.7x asked | 1172 / 628 / 78.2 | 664,374 598x214 (Auto: the rail) | 1.2 / 1.9 / 10.2 | 1 weak (jump 5.1) | 20261222-124635-299 |
| 4 | 12:47:03 | GET `/record.mp4?seconds=15&region=1080,280,1600,790&fps=56` | auto → full | full, MP4 1920x1072, gain 4.6x | 840 / 0 / 56.0 | 1048,592 598x212 (Auto: the rail) | 0.7 / 0.8 / 9.7 | 1 weak (flicker 2.6) | 20261222-124703-552 |
| 5 | 12:47:38 | MCP `record` (second try, longer exposure) | 20 s, `manual_corners`, `mode=full`, `fps=10` | full, MP4 2304x1296, exposure 99.3 ms (99 %), gain 1.1x | 200 / 0 / 10.0 | 1048,234 598x590 (Manual) | 0.3 / 0.3 / 2.7 | 1 weak (flicker 3.5) | 20261222-124738-715 |

The fastest mode is fast at 120 fps nominal. Only 78–83 fps were delivered: the camera dropped 31–35 % of the sensor frames. The full-frame exposure plan asks for about 40x gain at 7.9 ms, above the 16x cap ("gain capped at 16x, add light or use a lower fps"). Full mode delivered a steady 56.0 fps with no drops.

The HTTP route was called with curl on the unit's loopback, with the unit's own key, so the key never left the unit. Both calls returned `200 OK`. Each body was byte-identical (md5) to the stored `recordings/<id>/video.mp4`: `2347a7b5…` for #3 and `13c26486…` for #4. Headers of #3:

```
HTTP/1.1 200 OK
content-type: video/mp4
accept-ranges: bytes
content-length: 5128793
content-disposition: attachment; filename="record-20261222-124635-299.mp4"
x-tailvision-fps: 78.211
x-tailvision-frames: 1172
x-tailvision-dropped: 628
x-tailvision-duration: 14.985
x-tailvision-glitch-events: 1
x-tailvision-size: 5128793
x-tailvision-resolution: 912x512
link: </recordings/20261222-124635-299/report.json>; rel="describedby"
x-tailvision-recording: 20261222-124635-299
x-tailvision-glitches: 1 events, worst score 5.1
```

#4 had the same headers with `content-length: 8733091`, `x-tailvision-fps: 56.022`, `frames: 840`, `dropped: 0`, `duration: 14.994`, `resolution: 1920x1072` and `glitches: 1 events, worst score 2.6`.

## Event list (every event reported; none is AM62P flicker)

`frame` is cvi-still's sensor sequence number. The MP4 index is `frame` minus the first sequence number in `video.scores.csv`: 24 in fast mode, 33 in full mode. In fast mode the sequence also counts dropped frames.

| rec | frame (MP4 index) | t (s) | kind | score | d_prev / d_next / d_skip | brightness % | baseline p95 | duration | class / area |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 29 (5) | 0.042 | jump | 4.9 | 10.6 / 6.0 / 11.4 | −27.5 | 1.8 | lasting | other, 90 %, bbox 0,0 320x112 |
| 2 | – | – | – | – | – | – | 0.6 | – | no events |
| 3 | 29 (5) | 0.042 | jump | 5.1 | 10.2 / 6.0 / 10.8 | −26.3 | 1.9 | lasting | other, 88 %, bbox 0,0 320x116 |
| 4 | 41 (8) | 0.143 | flicker | 2.6 | 3.1 / 2.9 / 0.3 | −4.3 | 0.8 | 2 frames | other, 6 %, bbox 32,45 288x69, rows 100 % |
| 5 | 37 (4) | 0.401 | flicker | 3.5 | 16.3 / 9.9 / 6.4 | −29.8 | 0.3 | 2 frames | dip: whole-box brightness dip of −15 %, 100 % |

- **Period:** none. Each recording has at most one event, and it comes in its first 0.45 s.
- **Duration in frames:** 2 frames (#4, #5) or lasting (#1, #3). These are exposure settling, not a screen event.
- **Affected area:** the whole analysed box (88–100 %), or for #4 a 6 % sliver of the rail. No band, tear or shift: those scores are 0.00 in every event.
- **What it looks like:** in the stills, the before, event and after frames show the same static scene, the panel and the rail. Only the overall brightness changes as auto exposure and gain settle at the start of the recording, and the difference panel is uniform noise. There is no screen content, no black frame, no band and no tearing. After the first second, the finder's per-frame difference (`mean_abs_diff` in `video.scores.csv`, in that file's own units) stays flat for the rest of every recording. The eight largest values after 1 s are 2.26–2.28 in #2 and #4, 1.07–1.23 in #5 and 6.4–6.8 in #1 (gain noise at 16x). They are spread over the recording, with no outlier and no 2 s spacing.

### Beyond the finder: per-frame brightness of the box and of the pink patch

Measured offline with `ffmpeg ... crop,signalstats` (YAVG and VAVG) on the decoded MP4s, skipping the first second. A 1 s moving average was subtracted. No code was changed. Crops in the 1920x1072 video: box `900,233 433x425`, pink patch `970,330 70x100`. In the 2304x1296 video (#5): box `1080,280 520x510`, patch `1164,396 84x120`.

| rec | area | mean Y | detrended sd | max frame-to-frame | frames beyond 4 sd | best autocorrelation 0.5–3 s |
|---|---|---|---|---|---|---|
| 2 | box Y | 196.1 | 0.041 | 0.38 | 9, at t = 2.0, 3.0, 16.0 s | 1.00 s, r = 0.30 |
| 2 | patch Y / V | 204.2 / 129.5 | 0.052 / 0.077 | 0.31 / 0.33 | 1 / 0 | 1.75 s r = 0.08 / 2.77 s r = 0.16 |
| 4 | box Y | 196.0 | 0.033 | 0.29 | 9, at t = 1.9–2.0, 3.0 s | 1.00 s, r = 0.44 |
| 4 | patch Y / V | 204.0 / 129.4 | 0.047 / 0.084 | 0.25 / 0.37 | 0 / 0 | 1.00 s r = 0.13 / 2.98 s r = 0.26 |
| 5 | box Y | 196.7 | 0.137 | 0.61 | 3, at t = 1.0–1.2 s (AE tail) | 2.60 s, r = 0.04 |
| 5 | patch Y / V | 205.4 / 128.9 | 0.159 / 0.039 | 0.86 / 0.18 | 2 (AE tail) / 0 | 2.50 s r = 0.06 / 1.70 s r = 0.14 |

The only structure is a step of 0.1–0.2 luma levels (about 0.1 %) exactly at whole seconds. That matches the encoder's I-frame interval (`intra` 56 at 56 fps, one I-frame per second), so it is a coding artefact, not the screen. The pink patch neither pulses in brightness (Y) nor in colour (V). Its frame-to-frame changes stay below 0.4 levels at 56 fps, and no autocorrelation peak near 2 s stands out. **If a 2 s flicker reaches this panel at all, it is below about 0.2 % of the brightness, and the finder (baseline p95 0.6–0.8 %) could not see it.**

### Stills

Each reply still is `before | event frame | after | difference`, re-encoded (JPEG q 6):

![rec 1 frame 29](recording-check/am62p/fast120-mcp-ev1-f29.jpg)

*#1 (fast, MCP), frame 29, jump 4.9: start-up exposure on the shelf rail.*

![rec 3 frame 29](recording-check/am62p/fast120-http-ev1-f29.jpg)

*#3 (fast, HTTP), frame 29, jump 5.1: the same.*

![rec 4 frame 41](recording-check/am62p/full56-http-ev1-f41.jpg)

*#4 (full 56 fps, HTTP), frame 41, flicker 2.6: a −4 % step on the rail during settling.*

![rec 5 frame 37](recording-check/am62p/full10-mcp-ev1-f37.jpg)

*#5 (full 10 fps, 99 ms exposure, MCP), frame 37, flicker 3.5: a 2-frame −15 % dip of the whole box at 0.4 s (AE settling). The panel, rail and pink patch are unchanged.*

#2 had no event. This is `before | frame | after` at its largest box brightness step (MP4 frames 895–897, t ≈ 16.0 s, an I-frame), cropped to the region, 240 px each:

![rec 2 frames 895-897](recording-check/am62p/full56-mcp-iframe-n896.jpg)

*#2 (full 56 fps, MCP), MP4 frames 895 | 896 | 897: no visible change. The pink patch stays steady.*

### MCP replies (exact text; images shown as `[image/jpeg]`)

#2, full mode 56 fps:

```
recorded 20.0 s: 1920x1072 H.264, 1120 frames, 56.0 fps average, 11.5 MB
camera: mode 2304x1296, 56.02 fps (frame period 17.9 ms); full-frame plan: exposure 17.2 ms of 17.9 ms frame (96% coverage, 0.6 ms gap); exposure 17.2 ms = 96% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 1120 frames, 0 dropped by the camera, 0 encoder errors
glitch analysis of the box 1048,234 598x590 (Manual screen corners):
frames 1120 (dropped 0), 56.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 0.6, p95 0.6, max 6.8
events: none (no frame stood out from its neighbours by 2 or more)
hint: a glitch differs from both neighbours (d_prev, d_next high) while they agree (d_skip low); animation changes steadily (d_prev ~ d_next ~ d_skip, near the baseline). Flicker scores are brightness steps in % of the mean brightness. Banding drifts steadily every frame and is factored out; a real glitch shows in one or two frames only.
files: 20261222-124559-289/video.mp4, 20261222-124559-289/report.json, 20261222-124559-289/video.json, 20261222-124559-289/video.scores.csv
download (HTTP GET with the same Authorization: Bearer <key> as /mcp, off the tailnet): MP4 http://tailvision-01/recordings/20261222-124559-289/video.mp4 , report http://tailvision-01/recordings/20261222-124559-289/report.json
[resource_link video.mp4] http://tailvision-01/recordings/20261222-124559-289/video.mp4
MP4: http://tailvision-01/recordings/20261222-124559-289/video.mp4
```

#1, fast mode 120 fps:

```
recorded 15.0 s: 912x512 H.264, 1237 frames, 82.5 fps average, 5.4 MB
camera: mode 1536x864, 120.12 fps (frame period 8.3 ms); full-frame plan: exposure 7.9 ms of 8.3 ms frame (95% coverage, 0.4 ms gap); gain capped at 16x; exposure 7.9 ms = 95% of the frame period: no gap between exposures that a one-frame event could fall into
mode fast 1536x864 (fast as asked): a crop of the sensor, up to 120.12 fps
recorder: 1237 frames, 564 dropped by the camera, 0 encoder errors
glitch analysis of the box 664,378 598x210 (Auto screen corners):
frames 1237 (dropped 564), 82.5 fps measured
baseline frame-to-frame difference (% of screen contrast): median 1.2, p95 1.8, max 10.6
events (score >= 8 = glitch; below = weak, likely animation or noise):
1. frame 29 t=0.042s jump score 4.9 d_prev 10.6 d_next 6.0 d_skip 11.4 brightness -27.5 rows 40% (weak)
   looks like: other: change over 90% of the screen (x 0-320, y 0-112) with no simple shape, from this frame on (lasting change) [area 90% bbox 0,0 320x112; scores brightness 0.06 blank 0.00 band 0.00 tear 0.00 shift 0.00 local 0.00 banding 0.00 animation 0.00]
hint: a glitch differs from both neighbours (d_prev, d_next high) while they agree (d_skip low); animation changes steadily (d_prev ~ d_next ~ d_skip, near the baseline). Flicker scores are brightness steps in % of the mean brightness. Banding drifts steadily every frame and is factored out; a real glitch shows in one or two frames only.
warning: exposure: the image will be darker: matching the current brightness needs gain 42.8x, above the cap 16x (gain units: 1.0 = 1x, as cvi-still/rpicam-vid take them; a register value such as ~304 is not 1x-based); gain capped at 16x, add light or use a lower fps
files: 20261222-124533-557/video.mp4, 20261222-124533-557/report.json, 20261222-124533-557/video.json, 20261222-124533-557/video.scores.csv, 20261222-124533-557/glitch-1.jpg (each glitch-N.jpg: before | glitch | after | difference, N as in the event list)
download (HTTP GET with the same Authorization: Bearer <key> as /mcp, off the tailnet): MP4 http://tailvision-01/recordings/20261222-124533-557/video.mp4 , report http://tailvision-01/recordings/20261222-124533-557/report.json
[resource_link video.mp4] http://tailvision-01/recordings/20261222-124533-557/video.mp4
MP4: http://tailvision-01/recordings/20261222-124533-557/video.mp4
event 1 (glitch-1.jpg): Jump at frame 29, 0.04 s, score 4.9: before | glitch | after | difference
[image/jpeg]
```

#5, full mode 10 fps:

```
recorded 20.0 s: 2304x1296 H.264, 200 frames, 10.0 fps average, 14.0 MB
camera: mode 2304x1296, 10.00 fps (frame period 100.0 ms); full-frame plan: exposure 99.3 ms of 100.0 ms frame (99% coverage, 0.6 ms gap); exposure shortened from 99350 us to 99349 us; gain raised from 1.12x to 1.12x to keep the brightness; exposure 99.3 ms = 99% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 200 frames, 0 dropped by the camera, 0 encoder errors
glitch analysis of the box 1048,234 598x590 (Manual screen corners):
frames 200 (dropped 0), 10.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 0.3, p95 0.3, max 2.7
events (score >= 8 = glitch; below = weak, likely animation or noise):
1. frame 37 t=0.401s flicker score 3.5 d_prev 16.3 d_next 9.9 d_skip 6.4 brightness -29.8 rows 99% (weak)
   looks like: dip: whole-screen brightness dip of -15% lasting 2 frames (100% of the screen changed alike) [area 100% bbox 0,0 244x240; scores brightness 1.00 blank 0.00 band 0.00 tear 0.00 shift 0.00 local 0.00 banding 0.00 animation 0.00]
hint: a glitch differs from both neighbours (d_prev, d_next high) while they agree (d_skip low); animation changes steadily (d_prev ~ d_next ~ d_skip, near the baseline). Flicker scores are brightness steps in % of the mean brightness. Banding drifts steadily every frame and is factored out; a real glitch shows in one or two frames only.
files: 20261222-124738-715/video.mp4, 20261222-124738-715/report.json, 20261222-124738-715/video.json, 20261222-124738-715/video.scores.csv, 20261222-124738-715/glitch-1.jpg (each glitch-N.jpg: before | glitch | after | difference, N as in the event list)
download (HTTP GET with the same Authorization: Bearer <key> as /mcp, off the tailnet): MP4 http://tailvision-01/recordings/20261222-124738-715/video.mp4 , report http://tailvision-01/recordings/20261222-124738-715/report.json
[resource_link video.mp4] http://tailvision-01/recordings/20261222-124738-715/video.mp4
MP4: http://tailvision-01/recordings/20261222-124738-715/video.mp4
event 1 (glitch-1.jpg): Flicker at frame 37, 0.40 s, score 3.5: before | glitch | after | difference
[image/jpeg]
```

### ffprobe / ffmpeg (verify-01b)

The task machine had no ffmpeg, and apt needed root. A static ffmpeg 7.0.2 build (johnvansickle.com, md5 checked against the published one) went into the dependency cache. The MP4s were copied off the unit with scp. They are not committed.

```
$ ffprobe -v error -show_entries stream=codec_name,width,height,avg_frame_rate,nb_frames:format=duration -of compact=p=0 video.mp4
# 1  20261222-124533-557 (MCP, fast 120, 15 s)
codec_name=h264|width=912|height=512|avg_frame_rate=13916250/168769|nb_frames=1237
duration=15.001689
# 2  20261222-124559-289 (MCP, full 56, 20 s)
codec_name=h264|width=1920|height=1072|avg_frame_rate=16800000/299879|nb_frames=1120
duration=19.991933
# 3  20261222-124635-299 (HTTP, fps=120, 15 s)
codec_name=h264|width=912|height=512|avg_frame_rate=35160000/449551|nb_frames=1172
duration=14.985033
# 4  20261222-124703-552 (HTTP, fps=56, 15 s)
codec_name=h264|width=1920|height=1072|avg_frame_rate=75600000/1349459|nb_frames=840
duration=14.993989
# 5  20261222-124738-715 (MCP, full 10, 20 s)
codec_name=h264|width=2304|height=1296|avg_frame_rate=9000000/899959|nb_frames=200
duration=19.999089

$ ffmpeg -v error -i video.mp4 -f null -
# 2, 4, 5: no output, exit 0
# 1: [null @ ...] Application provided invalid, non monotonically increasing dts to muxer in stream 0: 504 >= 504 ; ... 1505 >= 1505   (exit 0)
# 3: [null @ ...] ... 500 >= 500 ; ... 1506 >= 1506 ; ... 1510 >= 1510   (exit 0)
```

The average frame rates are 82.46, 56.02, 78.21, 56.02 and 10.00 fps. All five are h264, and every duration is within 0.02 s of the requested 15 or 20 s. The fast-mode warnings come from the null muxer's output time base: about 1/78–1/83 s after the camera's drops, so two 8.3 ms frames can round onto one tick. They are not a broken MP4. Every frame decodes, and the frame counts match the recorder's.

### What would be needed to see the flicker

Point the camera (or move the AM62P) so its lit LCD is directly in view, without the frosted panel in between. Then repeat #2, full mode at 56 fps, with `region` around the visible panel. No camera or board change was made in this item.
