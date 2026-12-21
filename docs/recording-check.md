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

## After recording (verify-02)

- Date: 2026-12-21, 06:53–07:09 UTC (unit clock, NTP).
- Commit built and installed: `aad3ccb` (tip of `main`), `cargo build --release --target riscv64gc-unknown-linux-musl` (finished in 4 min 18 s) and `lichee/fetch-sdk.sh && make -C lichee/cvi-still`, both exit 0.
- Unit: tailvision-02, same image and kernel as in the baseline. It was rebooted once at 06:55 UTC (see "Found on arrival").
- Camera not moved, FRDM-MCXA153 not touched, M5Stack not flashed, reset or written to: its serial adapter was unreachable for the whole session (see 6).
- HTTP went to the unit's tailnet address `http://100.64.0.2`, because the name `tailvision-02` does not resolve for HTTP from the task machine. Every request sent `Authorization: Bearer <mcp_key>`. The key was read over ssh and is not copied here.

### Verdict

| contract point | result |
|---|---|
| ffprobe: codec h264, duration within 1 s of 15 s, fps, for each recording | **met**: 4 recordings, h264, 14.994–15.002 s (table in 3) |
| deliberate glitch: trigger times against reported events, scores vs baseline | **not met**: no trigger was possible. The M5Stack's serial adapter `m5stack-core-basic-console:35930` timed out on every attempt (06:58, 07:02, 07:07, 07:08 and the end of the session), and its firmware has no other remote trigger (`docs/glitch-inducer.md` §3). Animation/noise baselines were recorded instead (4). |
| still timing after not worse than before (median of 5) | **met** on loopback (4.420 → 4.383 s). Over the tailnet 5.035 → 5.062 s (+0.5 %, within run-to-run spread). See 1. |
| take_screenshot, capture_debug, calibrate_camera work, calibration restored | **met** (2). `/var/lib/tailvision/config.json` is back to the backup (md5 `714bf50e…` before and after). |
| M5Stack shows its normal firmware screen at the end | **not met**: its LCD was dark through the camera from the first look (06:57) to the end (07:08), with no chart screen. With its console adapter unreachable, the M5Stack probably has no power or is held in reset by the adapter (it is powered through that USB-C). Nothing in this session could change that. Final screenshot in 6. |

### Found on arrival (before anything was installed)

1. **The camera was broken.** Every `/shot.jpg` returned HTTP 500 `cvi-still failed: ioctl SYS_ION_ALLOC failed`. Syslog showed a cvi-still segfault every 3 s from at least 06:50:15 UTC: `vb_ctrl:971(): vb has already inited`, `_SYS_IonAlloc(): alloc failed`, `sys_ctx_mem_put() overflow`, `cvi-still[…]: unhandled signal 11 … in ld-musl-riscv64v0p7_xthead.so.1`. `/proc/cvitek/vb` showed a common pool (`PoolId 0`, 3 × 4478976 B, `Owner -1`) with no cvi-still running: a process left the VB pool behind and the ION carveout stayed full. Logs had already rotated past the first failure, so the original cause is not known.
2. **Two tailvision loops.** `/etc/init.d/S96tailvision.orig` (an old init script left in init.d) ran next to `S96tailvision`, because BusyBox `rcS` runs every `S??*`. Its tailvision failed every 3 s with `Error: bind [::]:80 … Address in use` after re-binding the USB gadget. `deploy/install-lichee.sh` already moves such files to `/etc/init.d.orig/` (install-backup). The image on this unit predates that.
3. What I did about it: `reboot` at 06:55:26 UTC (VB pool gone: `vb_pool has not inited yet`), then `kill` of the duplicate loop's shell (PID 419; runtime only, no file changed) before taking the "before" timings. The install in step 3 moved the file to `/etc/init.d.orig/S96tailvision` for good.
4. The installed `/usr/bin/tailvision` on arrival was md5 `9fe761ca…` (6580024 B, Dec 15), from an earlier install, not the baseline's `8395e7be…`. `tailvision.orig` (`9c9afa0a…`) and `tailvision.maincheck02.orig` (`8395e7be…`) already existed, so by the keep-existing-`.orig` rule `9fe761ca…` was overwritten without a copy. `cvi-still.orig` already existed too. `imx708.regs.orig` was created by this install.
5. The scene is no longer the one in the resource description (2026-12-13). It is daylight (AE 32.7 ms, gain about 2–4, not 16), and the boards sit lower in the frame. Today's M5Stack face is at about x 900–1050, y 505–650 of the capture_debug frame: region `[870,480,1080,660]`. The FRDM TFT is at about x 868–1035, y 765–978: region `[850,740,1060,1000]`. The described regions `[860,170,1100,410]` and `[830,440,1225,785]` now miss both screens. The camera was not moved in this session (shots at 06:57 and 07:08 line up).

### Install

`/var/lib/tailvision/` was copied to `/root/tailvision-state.verify02-20261221.bak/` on the unit (`config.json` only, 67 B, md5 `714bf50e7b161355e64afc72cdc43b38`; no lens λ stored). An older copy from 2026-12-14, `/root/tailvision-state.verify02.bak/`, is identical. Then `sh deploy/install-lichee.sh root@tailvision-02` (the project's procedure) ran and printed `Stopping tailvision: OK` / `Starting tailvision: OK`.

| file on the unit | md5 now | backup |
|---|---|---|
| /usr/bin/tailvision | `2a75d1d3aaea72144962110f19916618` (6098344 B, this build) | `.orig` `9c9afa0a…` (kept), `.maincheck02.orig` `8395e7be…` |
| /usr/bin/cvi-still | `52d0632b69d7499a0d5088a150852dc4` (284720 B, this build) | `.orig` `cf46f057…` (kept) |
| /usr/share/cvi-still/imx708.regs | `af1ee26b99489d4f001b7d2626f53baa` | `.orig` `f6f19c77…` (new) |
| init scripts, S25wifimod | updated by the script | `/etc/init.d.orig/` (S05tailvision-boot, S25wifimod, S95tailscaled, S96tailvision = the old `.orig`) |

The new binaries stay installed. `--restore` of `install-lichee.sh` puts the `.orig` files back.

### 1. GET /shot.jpg wall time (5 runs, before and after)

Same commands as the baseline's section 2, with the Bearer header. Before: old binaries after the reboot (06:56:55). After: the new install (07:01:48).

| run | before, tailnet (s) | before, loopback (s) | after, tailnet (s) | after, loopback (s) |
|---|---|---|---|---|
| 1 | 4.740 | 4.381 | 5.327 | 4.380 |
| 2 | 5.111 | 4.380 | 5.033 | 4.421 |
| 3 | 5.035 | 4.571 | 4.972 | 4.383 |
| 4 | 5.018 | 4.523 | 5.062 | 4.380 |
| 5 | 5.125 | 4.420 | 5.095 | 4.380 |
| **median** | **5.035** | **4.420** | **5.062** | **4.383** |

All HTTP 200, JPEG 584–634 KB (daylight). The loopback time is the capture itself: it did not get slower (−37 ms) and is steadier. The tailnet time adds Wi-Fi and its spread (4.74–5.33 s) is larger than the 27 ms difference between the medians.

### 2. MCP tools (after install), with the before calls for comparison

JSON-RPC over `POST /mcp`, timed with curl `time_total` for the `tools/call`.

| tool | arguments | binary | time (s) | result text (abridged) |
|---|---|---|---|---|
| take_screenshot | `{"region":[860,170,1100,410]}` (described region) | old | 6.09 | `screen 156x180 … corners (Auto) TL=(940,181) … fills 1%` (a piece of the wall: that region no longer holds the M5Stack) |
| take_screenshot | same + `"reuse_detection":true` | old | 5.24 | `corners (Cached)` |
| capture_debug | `{"quality":50}` | old | 14.58 | `fills 7% … 2 screens in view, outlined in yellow` (neither outline was an LCD) |
| calibrate_camera | `{}` | old | 21.19 | `camera locked: lens 0.91 dpt, shutter 32.7 ms, gain 3.76, awb r2.40 b1.80; lens measured and applied: λ 0.1100 …` (wrote `"lens_lambda": 0.10999926` to config.json; restored right after) |
| take_screenshot | `{"region":[870,480,1080,660]}` (M5Stack today) | **new** | 5.65 | `screen 133x121 … corners (Auto) TL=(911.0,519.2) TR=(1041.7,517.4) BR=(1044.2,638.9) BL=(911.4,640.1); fills 1% …; 6141 bytes JPEG` (the M5Stack's whole front face; LCD dark) |
| take_screenshot | same + `"reuse_detection":true` | **new** | 5.35 | `corners (Cached) TL=(911.0,519.2) …; 5217 bytes JPEG` |
| capture_debug | `{"quality":50}` | **new** | 14.60 | `corners (Auto) TL=(340.8,52.8) TR=(1271.9,22.2) BR=(1334.4,1171.2) BL=(408.0,1224.0); fills 36% of the frame; 269412 bytes JPEG` (whole-frame detection picks a large wrong quad, as described for this rig; the debug image itself is fine) |
| calibrate_camera | `{}` | **new** | 12.72 | `camera locked: lens 0.98 dpt, shutter 32.7 ms, gain 3.74, awb r2.44 b1.82; lens not measured, keeping λ -0.0365: the screen is too small in the frame to measure the lens …` |
| calibrate_camera | `{"lock":false}` | **new** | 0.05 | `camera back to automatic focus, exposure and white balance` |
| tools/list | | **new** | – | 10 tools: calibrate_camera, capture_debug, list_formats, press_key, record (description 2667 chars; parameters analyse, crop, fps, full_exposure, manual_corners, min_area_ratio, mode, region, reuse_detection, screen, seconds), swipe, take_screenshot, tap, type_text |

All three tools work on the new binary. After each calibrate run, `/root/tailvision-state.verify02-20261221.bak/.` was copied back over `/var/lib/tailvision/` and `S96tailvision restart` followed. The final `config.json` md5 is `714bf50e…`, as before, with no `lens_lambda`. `/var/lib/tailvision/recordings/` (the four recordings below, 33.8 MB) was left in place.

### 3. Recordings and ffprobe

| # | how | arguments | wall time | reply / headers |
|---|---|---|---|---|
| rec1 | MCP `record` | `{"seconds":15,"region":[870,480,1080,660]}` (default fps) | 24.3 s (07:04:18–07:04:42) | id `20261221-070424-307` |
| rec2 | MCP `record` | `{"seconds":15,"region":[870,480,1080,660],"mode":"fast","fps":120,"crop":true}` | 24.2 s (07:05:09–07:05:33) | id `20261221-070515-454` |
| rec3 | `GET /record.mp4?seconds=15&region=870,480,1080,660` into `$TMPDIR/v2/r.mp4` | | 34.6 s (07:06:07–07:06:41) | id `20261221-070613-592` |
| rec4 | MCP `record`, FRDM TFT (observed only) | `{"seconds":15,"region":[850,740,1060,1000]}` | 24.8 s (07:07:04–07:07:29) | id `20261221-070711-098` |

`ffprobe -v error -show_entries stream=codec_name,width,height,avg_frame_rate,nb_frames:format=duration` (ffmpeg 7.0.2 static build, fetched into `$CONNECTED_DEPS_DIR`):

| # | codec | size | avg_frame_rate | = fps | nb_frames | duration (s) | bytes | profile, level, bit rate | `ffmpeg -v error -i … -f null -` |
|---|---|---|---|---|---|---|---|---|---|
| rec1 | h264 | 2304x1296 | 13500000/449833 | 30.01 | 450 | 14.994433 | 9004320 | High, 5.0, 4.80 Mbit/s | no output, exit 0 |
| rec2 | h264 | 160x144 | 152640000/1350137 | 113.06 | 1696 | 15.001522 | 7052865 | High, 3.0, 3.75 Mbit/s | exit 0, two warnings `Application provided invalid, non monotonically increasing dts to muxer in stream 0: 1503 >= 1503` (and `1507 >= 1507`) |
| rec3 | h264 | 2304x1296 | 6750000/224929 | 30.01 | 450 | 14.995267 | 9040317 | High, 5.0, 4.82 Mbit/s | no output, exit 0 |
| rec4 | h264 | 2304x1296 | 13500000/449863 | 30.01 | 450 | 14.995433 | 8974715 | High, 5.0, 4.78 Mbit/s | no output, exit 0 |

rec2's warnings come from ffmpeg's null muxer, not from the file. In the file's 90 kHz time base the packet DTS rise strictly (checked with `ffprobe -show_entries packet=pts,dts,duration`: sample durations 744–754 ticks, none ≤ 0). The muxer rounds this VFR stream (1696 frames over 15 s, with 106 camera drops) to a 1/120 grid, and two neighbouring frames land on the same tick. They decode fine.

rec3 response headers: `content-type: video/mp4`, `content-length: 9040317`, `content-disposition: attachment; filename="record-20261221-070613-592.mp4"`, `x-tailvision-fps: 30.009`, `x-tailvision-frames: 450`, `x-tailvision-dropped: 0`, `x-tailvision-duration: 14.995`, `x-tailvision-glitch-events: 1`, `x-tailvision-resolution: 2304x1296`, `x-tailvision-recording: 20261221-070613-592`, `x-tailvision-glitches: 1 events, worst score 2.5`, `link: </recordings/20261221-070613-592/report.json>; rel="describedby"`. They agree with ffprobe.

The cvi-still command lines seen in `top`:

- rec1: `cvi-still --codec h264 --output - --timeout 15000 --full-exposure --analysis 880,498,170,158 --analysis-max 320,240`
- rec2: `cvi-still --codec h264 --output - --timeout 15000 --mode fast --framerate 120.00 --roi 0.3229,0.3264,0.1107,0.1829 --full-exposure --analysis 496,282,170,158 --analysis-max 320,240`

Each recording first takes one still for detection (`cvi-still --encoding jpg …`, about 3 s), then detection (tailvision up to 85 % CPU), then the video. That makes about 9 s of overhead on a 15 s recording.

#### MCP reply text, rec1 (full text content; plus a `resource_link` to the MP4, 9004320 B, and one 17732 B JPEG)

```
recorded 15.0 s: 2304x1296 H.264, 450 frames, 30.0 fps average, 9.0 MB
camera: mode 2304x1296, 30.01 fps (frame period 33.3 ms); exposure 32.7 ms = 98% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 450 frames, 0 dropped by the camera, 0 encoder errors
glitch analysis of the box 880,498 170x158 (Auto screen corners):
frames 450 (dropped 0), 30.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 1.3, p95 1.4, max 5.8
events (score >= 8 = glitch; below = weak, likely animation or noise):
1. frame 37 t=0.134s jump score 2.6 d_prev 5.8 d_next 2.6 d_skip 7.2 brightness -31.4 rows 91% (weak)
   looks like: dip: whole-screen brightness dip of -22% from this frame on (lasting change) (100% of the screen changed alike) [area 100% bbox 0,0 170x158; scores brightness 1.00 blank 0.00 band 0.00 tear 0.00 shift 0.00 local 0.00 banding 0.00 animation 0.11]
hint: a glitch differs from both neighbours (d_prev, d_next high) while they agree (d_skip low); animation changes steadily (d_prev ~ d_next ~ d_skip, near the baseline). Flicker scores are brightness steps in % of the mean brightness. Banding drifts steadily every frame and is factored out; a real glitch shows in one or two frames only.
files: 20261221-070424-307/video.mp4, 20261221-070424-307/report.json, 20261221-070424-307/glitch-1.jpg (each glitch-N.jpg: before | glitch | after | difference, N as in the event list)
download (HTTP GET with the same Authorization: Bearer <key> as /mcp, off the tailnet): MP4 http://100.64.0.2/recordings/20261221-070424-307/video.mp4 , report http://100.64.0.2/recordings/20261221-070424-307/report.json
MP4: http://100.64.0.2/recordings/20261221-070424-307/video.mp4
event 1 (glitch-1.jpg): Jump at frame 37, 0.13 s, score 2.6: before | glitch | after | difference
```

Reply size 25902 B, most of it the base64 still.

#### MCP reply text, rec2 (fast mode, 120 fps, crop), first lines

```
recorded 15.0 s: 160x144 H.264, 1696 frames, 113.1 fps average, 7.1 MB
camera: mode 1536x864, 120.12 fps (frame period 8.3 ms); exposure 7.9 ms = 95% of the frame period: no gap between exposures that a one-frame event could fall into
mode fast 1536x864 (fast as asked): a crop of the sensor, up to 120.12 fps
recorder: 1696 frames, 106 dropped by the camera, 0 encoder errors
glitch analysis of the box 496,282 170x158 (Auto screen corners):
frames 1696 (dropped 107), 113.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 3.3, p95 4.4, max 19.2
events (score >= 8 = glitch; below = weak, likely animation or noise):
1. frame 26 t=0.017s transient score 8.0 d_prev 19.2 d_next 18.6 d_skip 17.9 brightness +0.8 rows 27% (weak)
   looks like: other: change over 54% of the screen (x 0-170, y 0-158) with no simple shape, lasting 1 frame [...]
2. frame 32 t=0.067s jump score 2.8 d_prev 12.4 d_next 8.4 d_skip 14.7 brightness -33.1 rows 100% (weak)
   looks like: other: change over 100% of the screen [...] from this frame on (lasting change) [...]
```

The rest follows the same layout as rec1, with two stills (26830 B and 25835 B). Reply size 73136 B. `report.json` info: `gain 29.641`, `exposure_us 7883`, `roi [496,282,160,144]`, `bitrate 4000000`, `intra 120`.

### 4. Glitch finder: what it reported (no deliberate trigger was possible)

| # | screen | fps | baseline median / p95 / max (% contrast) | events (all "weak", none ≥ 8 except at the threshold) |
|---|---|---|---|---|
| rec1 | M5Stack (LCD dark) | 30.01 | 1.3 / 1.4 / 5.8 | frame 37, t 0.134 s, jump/dip, score 2.6, brightness −31.4 |
| rec2 | M5Stack (LCD dark), fast, crop | 113 (120 asked, 106 drops) | 3.3 / 4.4 / 19.2 | frame 26, t 0.017 s, transient, score 8.0 (d_prev 19.2, d_next 18.6, d_skip 17.9); frame 32, t 0.067 s, jump, score 2.8, brightness −33.1 |
| rec3 | M5Stack (LCD dark), HTTP | 30.01 | 1.3 / 1.3 / 6.8 | frame 37, t 0.134 s, jump/dip, score 2.5, brightness −33.4 |
| rec4 | FRDM TFT (lit, static) | 30.01 | 0.7 / 0.7 / 6.3 | frame 37, t 0.134 s, jump/dip, score 3.5, brightness −28.2 |

- No deliberate trigger was fired, so there are no trigger times to put next to these events. The documented trigger is `serial_pulse_line {"line":"dtr","duration_ms":N}` (`docs/glitch-inducer.md`). It could not run: the MCP serial server answered `the serial console is not connected: connecting to m5stack-core-basic-console:35930 timed out` (status `connected:false`) at every attempt. The M5Stack's firmware takes no serial commands, and nothing else could make its screen change without touching it.
- **The event at frame 37 / 0.134 s in every 30 fps recording is the auto-exposure settle** that cvi-video predicted ("AE settles for about 15 frames"): a whole-screen brightness step of −28 to −33 %, which lasts, and comes at the same frame each time. In rec2 it is at frame 32, 0.067 s. The finder classifies it correctly as a *lasting* `jump`/`dip`, not a one-frame transient, and marks it weak (score 2.5–3.5 against the threshold of 8). It is still reported in every recording, so record-core does not skip or lock the settle yet (see Handoff).
- **rec2's frame-26 "transient" at score 8.0 is sensor noise:** gain 29.6 at the 7.9 ms exposure, on the dark M5Stack face. d_prev ≈ d_next ≈ d_skip ≈ 18–19 means the frames around it differ from each other as much as from it. A real one-frame glitch has d_skip low. Its difference panel in the stills is uniform speckle. It lands exactly on the threshold, so at 120 fps on a dark scene the noise floor (max 19.2) reaches the glitch threshold.
- Animation baseline: neither screen showed moving content (M5Stack dark, FRDM a static lit panel), so these numbers are the camera-noise floor, not UI animation: 0.7 % (FRDM, lit) and 1.3 % (M5Stack, dark) at 30 fps, and 3.3 % at 120 fps with high gain.
- **Banding:** `glitch.banding` is `null` in all four `report.json` files (no rolling-shutter / refresh beat found). The stills show no horizontal bands on either screen. The FRDM TFT is lit and static, and full exposure (32.7 ms = 98 % of the frame period) integrates over about two 60 Hz refreshes, which flattens the beat.

Stills (committed, each well under 60 KB):

- `docs/recording-check/rec1-event1-ae-dip.jpg` (17.7 KB): rec1 event 1, before | glitch | after | difference, of the M5Stack face. The LCD and bezel are dark, the three button caps light. The difference panel shows a uniform level change over the whole face: the AE step, not screen content.
- `docs/recording-check/rec4-event1-frdm-ae-dip.jpg` (19.2 KB): rec4 event 1 on the FRDM TFT. The lit panel and its bright bottom-edge glare get dimmer from "before" to "glitch" and stay dimmer in "after". The difference panel is dark except at the glare: AE again.
- The stored `glitch-N.jpg` files under `/recordings/<id>/` are much larger than the stills in the MCP reply: 191082 B (rec1) and 318860 / 319281 B (rec2), against 17.7–26.8 KB inline.

### 5. Memory and CPU while recording

`top -b -n1` and `MemAvailable` once a second over ssh during each recording (n = samples taken while the video cvi-still ran):

| # | n | cvi-still CPU mean / max | tailvision CPU mean / max | tailscaled during video, mean / max | idle mean / min | MemAvailable min during video | MemAvailable min over the whole call | tailvision VSZ max |
|---|---|---|---|---|---|---|---|---|
| rec1 (30 fps, full frame) | 14 | 12 / 23 % | 5 / 14 % | 1 / 9 % | 49 / 0 % | 54520 kB | 52316 kB (during detection) | 25.7 MB |
| rec2 (120 fps, 160x144 crop) | 9 | 53 / 60 % | 14 / 50 % | 16 / 69 % | **4 / 0 %** | 54448 kB | 41264 kB | 33.6 MB |
| rec3 (HTTP, 30 fps) | 13 | 10 / 15 % | 6 / 18 % | 25 / 76 % | 51 / 5 % | 53432 kB | 37896 kB (while the MP4 was sent) | 33.6 MB |
| rec4 (30 fps, FRDM) | 13 | 12 / 23 % | 12 / 85 % | 10 / 74 % | 55 / 18 % | 55804 kB | 39984 kB | 33.9 MB |

Idle before: MemAvailable about 57–59 MB. Memory stays flat during the video (the MP4 goes to the SD card, not RAM). The lowest points come during detection and while the 9 MB MP4 is sent over the tailnet, and none fell below 37.9 MB. At 30 fps the board is half idle. At 120 fps it is almost fully busy (idle 4 %), and the camera dropped 106 of 1802 frames (5.9 %) even with a 160x144 ROI.

### 6. M5Stack at the end

`take_screenshot {"region":[870,480,1080,660]}` at 07:08:15 UTC → `screen 145x133 … corners (Auto) TL=(910.4,516.6) TR=(1047.1,514.6) BR=(1045.7,647.7) BL=(901.1,649.7); fills 1% …; 6457 bytes JPEG`, saved as `docs/recording-check/m5stack-final-20261221.jpg` (6.5 KB). It shows the M5Stack's dark front face with the three light button caps and a **black LCD: not its normal chart screen**. The LCD was equally dark at 06:57, before anything was done. The serial console never connected (`connecting to m5stack-core-basic-console:35930 timed out`), so the firmware's state could not be read. No flash, reset or write happened in this session.

### 7. What failed or is off (for the planner; nothing was fixed here)

1. **M5Stack serial adapter unreachable / M5Stack screen dark** (environment): `m5stack-core-basic-console:35930` timed out all session. Without it there is no deliberate glitch and no normal M5Stack screen, so verify-02 needs a rerun once the adapter is back.
2. **Leaked VB pool kills every capture until reboot** (found on arrival, 1 above). Neither tailvision nor cvi-still recovers from `vb has already inited` + `SYS_ION_ALLOC failed`: cvi-still segfaults (null deref in libc) instead of failing cleanly, and each later capture fails the same way. A teardown at start (`CVI_VB_Exit`/`CVI_SYS_Exit` before init, or detecting the orphan pool) or a clear error would help. The cause of the original leak is unknown. Candidates are a cvi-still killed with SIGKILL mid-pipeline (e.g. by the duplicate loop's restarts, or an interrupted recording).
3. **Default fps is 30, not the mode's maximum.** The `record` description says "fps (omit for the highest the board's sensor mode allows …)", and the full mode advertises "up to 56 fps", but `record` without fps gave 30.01 fps (`fps_clamped:false`; cvi-still was started without `--framerate`). Either the description or the default is wrong.
4. **120 fps drops frames even with a tiny ROI**: 106 drops (5.9 %) with a 160x144 `--roi`, where imx708-fast-mode measured about 0.5 % for ROIs up to about 0.48 Mpixel. The CPU was at 0 % idle (cvi-still 53–60 %, tailvision up to 50 %, tailscaled up to 69 %), so the reader side may be CPU-bound on this unit.
5. **Bitrate not scaled to the cropped size**: 160x144 at 3.75 Mbit/s (`bitrate 4000000`), about 160 bits per pixel per frame.
6. **High gain in fast mode**: full exposure at 120 fps (7.9 ms) needs gain 29.6 in this light. The noise floor (max 19.2 %) reaches the glitch threshold (8 %), giving one false "transient" at exactly 8.0.
7. **AE settle reported as an event in every recording** (frame 37 / 0.134 s at 30 fps). It is classified weak and lasting, but it is noise in the event list. cvi-video suggested `--settle MS` or locked exposure.
8. **Stored glitch stills are 190–320 KB** each (the inline reply copies are 18–27 KB).
9. **Resource description out of date**: the described regions no longer contain the screens (Found on arrival, 5).
10. `/usr/bin/tailvision` `9fe761ca…` (the binary installed before this run) was overwritten with no copy, by the keep-existing-`.orig` rule.

### Commands used (in addition to the baseline's)

```sh
# build
cargo build --release --target riscv64gc-unknown-linux-musl
sh lichee/fetch-sdk.sh && make -C lichee/cvi-still
# state backup, install, restore after calibrate
ssh root@tailvision-02 -- 'cp -a /var/lib/tailvision /root/tailvision-state.verify02-20261221.bak'
sh deploy/install-lichee.sh root@tailvision-02
ssh root@tailvision-02 -- 'cp -a /root/tailvision-state.verify02-20261221.bak/. /var/lib/tailvision/ && /etc/init.d/S96tailvision restart'
# MCP record (after initialize / notifications/initialized as in the baseline)
curl -s -H "Authorization: Bearer $K" -H "$A" -H "$C" -H "Mcp-Session-Id: $S" $H/mcp \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"record","arguments":{"seconds":15,"region":[870,480,1080,660]}}}'
#   ... and {"seconds":15,"region":[870,480,1080,660],"mode":"fast","fps":120,"crop":true}
#   ... and {"seconds":15,"region":[850,740,1060,1000]}
curl -s -H "Authorization: Bearer $K" -o rec1/video.mp4 $H/recordings/20261221-070424-307/video.mp4
# HTTP record
curl -s -D hdr -o r.mp4 -H "Authorization: Bearer $K" "$H/record.mp4?seconds=15&region=870,480,1080,660"
# checks
ffprobe -v error -show_entries stream=codec_name,width,height,avg_frame_rate,nb_frames:format=duration r.mp4
ffmpeg -v error -i r.mp4 -f null -
ffprobe -v error -select_streams v -show_entries packet=pts,dts,duration -of csv=p=0 rec2/video.mp4
# memory / CPU during each recording
ssh root@tailvision-02 -- 'for i in $(seq 1 26); do date +%T; top -b -n1 | grep -E "^CPU|^Mem|cvi-still|/usr/bin/tailvision|tailscaled" | grep -v grep; grep MemAvailable /proc/meminfo; sleep 1; done'
```
