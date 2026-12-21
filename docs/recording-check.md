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

## After recording (verify-02, 2026-12-21)

- Date: 2026-12-21, 08:43–08:54 (unit clock). Base commit `5114cd2` (main).
- Built on the task machine: `cargo build --release --target riscv64gc-unknown-linux-musl` (tailvision, 6098672 B, md5 `2b03a9b65fa94ca050cc42619da98282`), then `lichee/fetch-sdk.sh && make -C lichee/cvi-still` (cvi-still, 284864 B, md5 `9df3379f3196089cb42195781c8aa267`; `imx708.regs` md5 `af1ee26b99489d4f001b7d2626f53baa`).
- The camera, the FRDM-MCXA153 and the M5Stack were not moved or touched, and nothing was flashed. The M5Stack's serial console could not be reached during this task (see 6), so it was not reset either.
- Scene: the room was dark and **neither LCD was lit**. The raw frame is sensor noise at auto exposure 32.7 ms, gain 16, with a few small LEDs near the bottom. No screen outline can be detected in it (see 2). So every recording below shows noise where the screens are, and the glitch finder's baseline is a noise baseline, not a UI-animation baseline.

### 1. Install

Before installing, `/usr/bin/tailvision` (md5 `2a75d1d3…`, 6098344 B) and `/usr/bin/cvi-still` (md5 `52d0632b…`, 284720 B) were builds that an earlier task had installed at 07:01 the same day. `/usr/bin/tailvision.orig`, `/usr/bin/cvi-still.orig` and `/usr/share/cvi-still/imx708.regs.orig` already existed, so they were kept as they were, not overwritten. `/var/lib/tailvision/` contained only `config.json` (67 B, `mcp_key` only, no camera lock) and `recordings/`. It was backed up to `/root/verify02-backup/config.json` on the unit.

Install: scp to `*.new`, `/etc/init.d/S96tailvision stop`, `mv` into place (`/usr/bin/tailvision`, `/usr/bin/cvi-still`, `/usr/share/cvi-still/imx708.regs`), then `S96tailvision start`. The md5s on the unit match the build. After the checks, `config.json` was restored from the backup (stop, copy, start), and at 08:54 it was still byte-identical to the backup.

### 2. Stills and MCP tools, before and after the install

GET `/shot.jpg` on the unit over loopback (Bearer key read on the unit):

| run | before install (s) | after install (s) |
|---|---|---|
| 1 | 4.520 | 3.878 |
| 2 | 4.117 | 4.661 |
| 3 | 4.131 | 4.678 |
| 4 | 4.417 | 4.757 |
| 5 | 4.625 | 4.604 |
| mean | 4.362 | 4.516 |

Every response was 200 with a 2.09–2.10 MB JPEG. The difference, +0.15 s on the mean, is within the run-to-run spread (0.5–0.9 s). The still path is not measurably slower. `[VI-ERR] CVI_VI_GetChnFrame(): vi_sdk_get_chn_frame ioctl failed` lines appear in `/var/log/messages` around stills with both the old and the new build (08:43:32–45 is the "before" series), so they predate this change.

MCP tools after the install:

| tool | arguments | result |
|---|---|---|
| capture_debug | `{"output_width":1280}` | 2304x1296 frame; Auto outline TL=(307,384) TR=(1752,149) BR=(1891,989) BL=(446,1224), 42 % of the frame. The outline is of nothing (noise), as expected in the dark |
| take_screenshot | `{"region":[860,170,1100,410]}` (M5Stack) | error `no screen found in the region; make it a little larger than the screen, or pass manual_corners`: correct, since the LCD is dark |
| take_screenshot | `{"screen":2}` | error `no screen-like quadrilateral found; add light, …` |
| take_screenshot | `{"manual_corners":[[860,170],[1100,170],[1100,410],[860,410]]}` | 240x240, corners (Manual), 2 % of the frame |
| take_screenshot | `{"reuse_detection":true}` | 240x240, corners (Cached), the same box |
| take_screenshot | `{"raw":true}` | raw 2304x1296 frame |
| list_formats | `{}` | `imx708_wide [2304x1296 10-bit RGGB]`, one mode `SRGGB10 2304x1296 [30.00 fps]`. It does not list the 1536x864 fast mode that `record` uses |
| calibrate_camera | `{}` | `camera locked: lens 18.48 dpt, shutter 32.7 ms, gain 16.00, awb r1.79 b1.64; lens not measured, keeping λ -0.0365: found clear edge points on only 0 of the screen's sides` |

`calibrate_camera` wrote a `camera_lock` into `config.json`. That lock was removed by restoring the backup and restarting, so the unit is in automatic mode with λ -0.0365, as before.

### 3. Recordings and ffprobe

| # | how | screen | mode / fps asked | got |
|---|---|---|---|---|
| rec1 | MCP `record` | `seconds:15`, M5Stack `manual_corners` (860,170)-(1100,410) | default | 2304x1296, 30.01 fps, exposure 32.7 ms = 98 % of 33.3 ms, 0 dropped |
| rec2 | MCP `record` | same, `crop:true` | `mode:"fast"`, `fps:120` | **fast refused**: the M5Stack box (832,136 278x276) reaches above the fast view (384,216)-(1920,1080), so the full mode was used, clamped to 56.02 fps, exposure 17.2 ms = 96 %, 0 dropped; 272x272 crop |
| rec3 | MCP `record` | FRDM box `manual_corners` (830,440)-(1225,785), `crop:true` | `mode:"fast"`, `fps:120` | fast mode 1536x864 at 120.12 fps, exposure 7.9 ms = 95 %; 448x400 crop; **688 of 1801 frames dropped by the camera**, 74.2 fps delivered |
| rec4 | `GET /record.mp4?seconds=15&region=860,170,1100,410` on the unit, 38.7 s wall time | Auto inside the region (box 882,174 194x102, detected in noise) | default | 2304x1296, 30.01 fps, 0 dropped |

rec3 was made because the M5Stack lies outside the fast mode's view; it is the only way to show 120 fps on this rig. It films the FRDM's position through the camera only; the FRDM board itself was not touched.

`ffprobe -v error -show_entries stream=codec_name,profile,width,height,r_frame_rate,avg_frame_rate,nb_frames:format=duration,size` and `ffmpeg -v error -i recN.mp4 -f null -` (static ffmpeg 7.0.2):

| # | codec | profile | size | r_frame_rate | avg_frame_rate | nb_frames | duration (s) | bytes | `ffmpeg -f null` |
|---|---|---|---|---|---|---|---|---|---|
| rec1 | h264 | High | 2304x1296 | 30/1 | 6750000/224917 (30.01) | 450 | 14.994 | 55049971 | clean |
| rec2 | h264 | High | 272x272 | 56/1 | 75600000/1349437 (56.02) | 840 | 14.994 | 7543140 | clean |
| rec3 | h264 | High | 448x400 | 120/1 | 12521250/168767 (74.19) | 1113 | 15.002 | 7759251 | one line: `[null] non monotonically increasing dts to muxer: 494 >= 494`; clean with `-enc_time_base 1/90000` (see below) |
| rec4 | h264 | High | 2304x1296 | 30/1 | 40500000/1349513 (30.01) | 450 | 14.995 | 56326890 | clean |

rec4's HTTP headers: `content-type: video/mp4`, `x-tailvision-fps: 30.011`, `x-tailvision-frames: 450`, `x-tailvision-dropped: 0`, `x-tailvision-duration: 14.995`, `x-tailvision-glitch-events: 0`, `x-tailvision-resolution: 2304x1296`, `link: </recordings/20261221-084847-216/report.json>; rel="describedby"`.

About the rec3 line: the packets' timestamps in the MP4 strictly increase (1113 packets, time base 1/90000, none repeated). The shortest step is 728 ticks = 8.09 ms, slightly shorter than the nominal 8.33 ms frame period. ffmpeg's null muxer defaults to a 1/120 s time base from `r_frame_rate`, so two frames land on the same tick. With `-enc_time_base 1/90000 -fps_mode passthrough` the decode completes with no message. The file is valid. The warning only means the camera's frame times jitter a little below the nominal period.

### 4. Glitch finder output (noise baseline; no deliberate glitch on the screen)

These come straight from the `record` replies (score in % of the screen's contrast, glitch threshold 8). With dark screens, the baseline is sensor noise: frame-to-frame difference median 26.7–27.2 %. No event reached the threshold; every listed event is `(weak)` and classed `animation: … baseline, not a glitch`. Banding was not reported (`banding: null`; the banding score was 0.00 in every event): an unlit panel cannot show refresh banding.

| rec | baseline median / p95 / max | events (frame, t, kind, score, d_prev / d_next / d_skip, brightness) |
|---|---|---|
| rec1 (30 fps) | 26.7 / 27.0 / 27.4 | 187, 5.132 s, transient, 2.3, 26.6/26.9/31.6, -0.2; 458, 14.161 s, transient, 2.0, 26.9/26.6/31.9, -0.3 |
| rec2 (56 fps, crop) | 26.9 / 27.3 / 27.5 | 502, 8.372 s, transient, 4.1, 26.7/27.3/32.3, -0.3; 53, 0.357 s, 3.2; 530, 8.871 s, 2.6; 616, 10.406 s, 2.6; 552, 9.264 s, 2.0 (all transient, weak) |
| rec3 (120 fps fast, 688 dropped) | 27.1 / 33.2 / 34.0 | 929, 7.459 s, transient, 3.1, 33.8/31.6/34.0, -0.5; 1064, 8.583 s, 2.9; 264, 1.923 s, 2.8; 916, 7.351 s, 2.8; 1102, 8.899 s, 2.7 (all transient, weak, rows 8–11 %) |
| rec4 (HTTP, 30 fps) | 27.2 / 27.7 / 27.9 | none ("no frame stood out from its neighbours by 2 or more") |

Stills the tool returned for the top weak event: [rec1 event 1](recording-check/rec1-weak-event1.jpg) and [rec3 event 1](recording-check/rec3-weak-event1.jpg) (before | "glitch" | after | difference). All four panels are noise.

Frame numbers are the camera's sequence numbers, not indexes into the MP4. rec1 has 450 frames, but its event 2 is "frame 458". Use `t=` to seek in the MP4.

### 5. Memory and CPU while recording (rec1)

Sampled on the unit every ~2.3 s with `free` and `top -b -n1` from 08:47:05 to 08:47:35:

| phase | used kB | available kB | CPU (usr / sys / idle) | tailvision | cvi-still |
|---|---|---|---|---|---|
| idle before | 67428 | 57248 | 25 / 25 / 50 % | VSZ 17 MB | – |
| detection still before the recording (08:47:10) | 74100 | 50576 | 91 / 8 / 0 % | VSZ 30 MB, 83 % | – |
| recording (08:47:12–26) | 69288–71132 | 52456–55388 | 20–33 / 18–57 / 0–30 % (io 5–22 %) | VSZ 21.5–22.3 MB, 25–50 % | VSZ 4 MB, 8–17 %, often in state D |
| after | 68096–68124 | 54072–56552 | 0–8 / 8–9 / 83–90 % | VSZ 15 MB | – |

The recording costs about 3–4 MB more RAM than idle, and the MP4 goes to disk, not RAM. The CPU is busy but not saturated at 30 fps. At 120 fps (rec3) the camera dropped 38 % of the frames; the reply states it (`688 dropped by the camera`, `74.2 fps measured`), but `warnings` is empty.

### 6. Deliberate glitch: what was possible

- The documented trigger ([glitch-inducer.md](glitch-inducer.md): `serial_pulse_line dtr`, or a firmware serial command) needs the M5Stack's serial adapter `m5stack-core-basic-console:35930`. During the whole task, `serial_status` said `unavailable: connecting to m5stack-core-basic-console:35930 timed out` (checked at about 08:45, 08:48 and 08:52), and `serial_read` failed the same way. From the task machine, the name did not resolve. So no serial command, DTR/RTS pulse or reset could be sent. The M5Stack was not touched in any way.
- The adapter also powers the M5Stack over USB. With the adapter offline, the M5Stack is probably unpowered, which would explain its dark LCD. The final screenshot of its box (manual corners, 08:54) shows noise only: [m5stack-final-20261221.jpg](recording-check/m5stack-final-20261221.jpg). Nobody was present to wave something in front of the camera.
- **Synthetic check instead (clearly not an on-screen glitch):** two known glitches were injected into the real rec2 MP4 from the unit with ffmpeg (`lutyuv`): frame 300 luma inverted (one frame), and frames 600–601 brightened by +60 (two frames). The file was re-encoded with libx264 keeping the original timestamps, and `target/release/glitch_scan` (the same finder, host-side, decoding through ffmpeg) was run on the original and on the injected file:

| file | baseline median / p95 / max | events |
|---|---|---|
| rec2.mp4 (as recorded) | 23.58 / 24.38 / 28.18 | 56, 1.000 s, jump, 2.4; 224, 3.998 s, jump, 2.1; 112, 1.999 s, jump, 2.1 (all weak) |
| rec2-injected.mp4 | 23.52 / 24.48 / 44.09 | **600, 10.710 s, flicker, 60.0 GLITCH** (prev 61.5, next 61.2, skip 0.7, dBright +63.1, rows 100 %); **300, 5.355 s, transient, 15.9 GLITCH** (prev 44.1, next 43.9, skip 30.2, dBright +48.9, rows 98 %); then the same weak jumps as the original (2.5, 2.0) |

Injected frame 300 has pts 5.3549 s, and frames 600–601 start at pts 10.7098 s. Both are found at exactly those frames and times, ranked above everything else, 2–7.5x over the threshold. The untouched file has nothing above 2.4. Stills: [frame 300](recording-check/injected-frame300.jpg) and [frame 600](recording-check/injected-frame600.jpg) (before | glitch | after).

The weak `jump` events in the host-side scan fall on whole seconds (frames 56, 112, 224 at 56 fps). That is the encoder's GOP: `intra` = fps, so one I-frame per second, and the I-frame redraws the noise differently. The on-board finder analyses the camera frames before encoding and does not see this. Score 2 against a threshold of 8 is harmless, but on a noisy scene, expect weak events at 1 s multiples in host-side scans.

### 7. Verdict

| item | result |
|---|---|
| build (Rust riscv64 musl, cvi-still) | ok |
| install, .orig kept, service restart | ok |
| /shot.jpg no slower | ok (mean 4.36 → 4.52 s, within the spread) |
| take_screenshot / capture_debug / calibrate_camera / list_formats | work; detection fails only because both LCDs are dark |
| lock/λ state restored | ok (`config.json` identical to the backup) |
| MCP `record` 15 s, default and fastest mode with crop | ok; MP4s decode; fast mode refused for the M5Stack with a clear reason; 120 fps works on the FRDM box but drops 38 % of frames |
| HTTP `/record.mp4?seconds=15` | ok (200, video/mp4, 450 frames, headers with fps/frames/glitches) |
| memory/CPU while recording | +3–4 MB used, tailvision 25–50 % CPU |
| deliberate on-screen glitch | **not done**: M5Stack serial adapter unreachable, LCD dark. Shown instead with glitches injected into a real recording (found at exact frame/time) |
| animation baseline / banding | only a noise baseline (26.7–27.2 %) and no banding could be measured, because the screens are unlit |

Findings for follow-up (no code was changed here):

1. With `fps` omitted, `record` records at 30 fps (cvi-still's default `g_fps = 30`; `requested_fps: 30.0` in report.json). The tool description says "omit for the highest the board's mode allows" (56 fps in the full mode). Either the description or the default should change.
2. At 120 fps in the fast mode, 38 % of frames are dropped (74 fps delivered), and `warnings` stays empty. The reply's "recorder: … 688 dropped" line is the only hint.
3. `list_formats` lists only the 2304x1296 30 fps mode, not the 56 fps maximum or the 1536x864/120 fps fast mode that `record` can use.
4. On the same dark scene, `/record.mp4?region=…` auto-detected a 194x102 box in noise, while MCP `take_screenshot` with the same region reported "no screen found". The finder then analysed a non-screen box without a warning.

### Commands used (verify-02)

```sh
cargo build --release --target riscv64gc-unknown-linux-musl
LICHEE_CACHE=$CONNECTED_DEPS_DIR/tailvision-lichee sh lichee/fetch-sdk.sh
LICHEE_CACHE=$CONNECTED_DEPS_DIR/tailvision-lichee make -C lichee/cvi-still
# stills, before and after the install (key read on the unit only)
ssh root@tailvision-02 -- 'K=$(sed -n "s/.*\"mcp_key\" *: *\"\([^\"]*\)\".*/\1/p" /var/lib/tailvision/config.json); for i in 1 2 3 4 5; do curl -s -o /dev/null -w "%{http_code} %{time_total}s %{size_download}B\n" -H "Authorization: Bearer $K" http://127.0.0.1/shot.jpg; done'
# backup / restore
ssh root@tailvision-02 -- 'mkdir -p /root/verify02-backup && cp -a /var/lib/tailvision/config.json /root/verify02-backup/'
ssh root@tailvision-02 -- '/etc/init.d/S96tailvision stop; cp -a /root/verify02-backup/config.json /var/lib/tailvision/config.json; /etc/init.d/S96tailvision start'
# HTTP recording
ssh root@tailvision-02 -- 'K=…; curl -s -D /root/r4.hdr -o /root/r4.mp4 -H "Authorization: Bearer $K" "http://127.0.0.1/record.mp4?seconds=15&region=860,170,1100,410"'
# monitoring during rec1
ssh root@tailvision-02 -- 'for i in $(seq 1 40); do date +%T; free | sed -n 2p; top -b -n1 | sed -n "2p;/tailvision\|cvi-still/p" | head -4; sleep 2; done'
# checks
ffprobe -v error -show_entries stream=codec_name,profile,width,height,r_frame_rate,avg_frame_rate,nb_frames:format=duration,size -of compact recN.mp4
ffmpeg -v error -i recN.mp4 -f null -
ffmpeg -v error -i rec3.mp4 -enc_time_base 1/90000 -fps_mode passthrough -f null -
# injected glitches and host-side scan
ffmpeg -i rec2.mp4 -vf "lutyuv=y=negval:enable='eq(n\,300)',lutyuv=y='clip(val+60,0,255)':enable='between(n\,600\,601)'" -fps_mode passthrough -enc_time_base 1/90000 -c:v libx264 -crf 18 -pix_fmt yuv420p rec2-injected.mp4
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
