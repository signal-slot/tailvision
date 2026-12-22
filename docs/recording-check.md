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

**Verdict: no AM62P flicker was found, because no lit AM62P screen was in the camera's view.** Between 10:13 and 10:27 UTC on 2026-12-22 (unit clock), the room was dark. In the requested region `[1080,280,1600,790]` the camera saw only sensor gain noise: auto exposure asked for gain 512x, and the recording capped it at 16x. Just right of the box there is a faint, steady green glow. That glow is not a lit LCD, and its brightness does not pulse. The camera was not moved, and the AM62P was not touched or logged into. The wired record path worked end to end over MCP and over HTTP, in fast mode (120 fps asked) and in full mode (56 and 10 fps). Every MP4 is valid H.264 of the requested length. The glitch finder reported only `weak` events, all of them `animation`/noise class, with scores of 2.2–6.5 against a baseline p95 of 25.8–33.2. **Since no event was found, no flicker period, duration in frames, affected area or appearance can be given for the AM62P.**

![overview](recording-check/am62p/overview-10fps-frame100.jpg)

*Frame 100 of the 10 fps full-mode recording (raw frame, scaled to 640x360; the yellow box is the requested region, drawn approximately because the region is in lens-corrected coordinates). The room is dark. There is no lit screen in or near the box. The green glow is right of it.*

## Binaries and commit

- Source: `main` at 92fa2a9 (the task clone has no `connected/integration` ref; this tip contains record-wire). Build: `cargo build --release --target riscv64gc-unknown-linux-musl` (4 min 45 s). Then `lichee/fetch-sdk.sh` with `LICHEE_CACHE` in the machine's dependency cache, and `make -C lichee/cvi-still`.
- Installed with `deploy/install-lichee.sh root@tailvision-01` ("Stopping tailvision: OK / Starting tailvision: OK"). The existing `.orig` files were kept. An interrupted earlier run of this item had already put byte-identical binaries in place at 10:01, and the rebuild reproduced the same md5.

| file | md5 | size |
|---|---|---|
| /usr/bin/tailvision (installed) | 87058db81caee016fc0abd551d9c6a27 | 6208200 |
| /usr/bin/cvi-still (installed) | 9df3379f3196089cb42195781c8aa267 | 284864 |
| /usr/bin/tailvision.orig (kept) | 9c9afa0a88e71cf17d54ac9cd89e4d4e | 6482488 |
| /usr/bin/cvi-still.orig (kept) | cf46f057f72db016e7493096b309ca43 | 197464 |

- The unit has `/dev/cvi_vc_enc0`, and `/proc/device-tree/model` reads `LicheeRv Nano`. Recordings are written to `/var/lib/tailvision/recordings` on the SD root (107.8 GB free). MemAvailable was 57.8 MB before and 54.1 MB after. tailvision (pid 986) was still running at 10:27.

## take_screenshot after install

- `region=[1080,280,1600,790]`: `no screen found in the region; make it a little larger than the screen, or pass manual_corners`. That is expected, because there is no lit panel to detect.
- `manual_corners=[[1080,280],[1600,280],[1600,790],[1080,790]]`: OK at 10:17 and again at 10:27, after all recordings: `screen 800x785 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Manual) ...; fills 9% of the frame`.
- capture_debug with the same corners: OK.

## Recordings

| # | route | args | mode / video | frames / dropped / fps | analysed box | baseline median / p95 / max | events (all `weak`) | id |
|---|---|---|---|---|---|---|---|---|
| 1 | MCP `record` | 15 s, `region`, `mode=fast`, `fps=120` | fast 1536x864 @120.12, MP4 912x512, exposure 7.9 ms (95 %) | 1168 / 634 / 77.9 | whole fast frame 0,0 1536x864 (region detection failed) | 25.8 / 30.5 / 32.2 | 5, worst 3.8 | 20261222-101748-447 |
| 2 | MCP `record` | 20 s, `manual_corners` = region, `mode=full`, `fps=56` | full 2304x1296 @56.02, MP4 1920x1072, exposure 17.2 ms (96 %) | 1120 / 0 / 56.0 | 1048,234 598x590 | 27.0 / 27.4 / 27.6 | 3, worst 2.8 | 20261222-101820-136 |
| 3 | GET `/record.mp4?seconds=15&region=1080,280,1600,790&fps=120` | auto → fast | MP4 912x512 | 1315 / 486 / 87.7 | whole fast frame (region detection failed) | 26.9 / 33.2 / 34.6 | 5, worst 6.5 | 20261222-101915-968 |
| 4 | GET `/record.mp4?seconds=15&region=1080,280,1600,790&fps=56` | full | MP4 1920x1072 | 840 / 0 / 56.0 | whole frame (region detection failed) | 26.9 / 27.3 / 27.9 | 2, worst 2.4 | 20261222-101948-981 |
| 5 | MCP `record` (second try, longer exposure) | 20 s, `manual_corners`, `mode=full`, `fps=10` | full, MP4 2304x1296, exposure 99.3 ms (99 %) | 200 / 0 / 10.0 | 1048,234 598x590 | 25.3 / 25.8 / 25.9 | 1, 2.5 | 20261222-102026-977 |

The HTTP route was called with curl on the unit's loopback, with the unit's own key, so the key never left the unit. Both calls returned `200 OK` after about 33.7 s. The body was byte-identical (md5) to the stored `recordings/<id>/video.mp4`. Headers of #3:

```
HTTP/1.1 200 OK
content-type: video/mp4
content-length: 5602156
content-disposition: attachment; filename="record-20261222-101915-968.mp4"
x-tailvision-fps: 87.706
x-tailvision-frames: 1315
x-tailvision-dropped: 486
x-tailvision-duration: 14.993
x-tailvision-glitch-events: 5
x-tailvision-resolution: 912x512
link: </recordings/20261222-101915-968/report.json>; rel="describedby"
x-tailvision-recording: 20261222-101915-968
x-tailvision-glitches: 5 events, worst score 6.5
```

#4 had the same headers with `x-tailvision-fps: 56.022`, `frames: 840`, `dropped: 0`, `duration: 14.994`, `resolution: 1920x1072` and `glitches: 2 events, worst score 2.4`.

The fastest mode available was fast at 120 fps nominal. Only 77.9–87.7 fps were delivered, because the camera dropped 30–40 % of the frames in the dark, high-gain scene (gaps of up to 75 ms between frames in the MP4). Full mode delivered a steady 56.0 fps with no drops.

## Event list (every event reported; none is a glitch)

`frame` is cvi-still's sensor sequence number, not the MP4 frame index. In #2 the analysis stream starts at seq 33 (`video.scores.csv`), so with no drops the MP4 index is seq − 33. For example, frame 1141 at t = 19.778 s is MP4 frame 1108. In fast mode the sequence also counts the dropped frames.

| rec | frame | t (s) | kind | score | d_prev / d_next / d_skip | brightness % | baseline p95 | class / area |
|---|---|---|---|---|---|---|---|---|
| 1 | 433 | 3.330 | transient | 3.8 | 31.4 / 30.3 / 31.1 | +0.3 | 30.5 | animation, 44 %, bbox 2,0 318x180 |
| 1 | 1527 | 12.438 | transient | 3.5 | 29.7 / 29.5 / 31.2 | +0.0 | 30.5 | animation, 47 % |
| 1 | 725 | 5.761 | transient | 3.4 | 29.9 / 30.0 / 31.9 | +0.3 | 30.5 | animation, 23 % |
| 1 | 695 | 5.511 | transient | 3.4 | 30.4 / 31.3 / 30.9 | −0.0 | 30.5 | animation, 57 % |
| 1 | 454 | 3.505 | transient | 3.3 | 29.5 / 30.1 / 30.9 | −0.4 | 30.5 | animation, 24 % |
| 2 | 1141 | 19.778 | transient | 2.8 | 27.2 / 27.4 / 31.6 | −0.1 | 27.4 | animation, 99 %, bbox 0,0 244x240 |
| 2 | 915 | 15.744 | transient | 2.5 | 27.0 / 27.4 / 31.6 | +0.2 | 27.4 | animation, 100 % |
| 2 | 164 | 2.338 | transient | 2.2 | 27.0 / 27.1 / 31.4 | −0.1 | 27.4 | animation, 100 % |
| 3 | 944 | 7.584 | transient | 6.5 | 32.6 / 33.5 / 34.3 | −0.3 | 33.2 | animation, 100 % |
| 3 | 1176 | 9.516 | transient | 6.5 | 33.6 / 33.7 / 34.1 | −0.4 | 33.2 | animation, 100 % |
| 3 | 1028 | 8.283 | transient | 5.7 | 33.9 / 31.9 / 34.8 | −0.7 | 33.2 | animation, 100 % |
| 3 | 822 | 6.568 | transient | 5.5 | 34.4 / 32.1 / 34.2 | −0.2 | 33.2 | animation, 100 % |
| 3 | 1011 | 8.142 | transient | 5.5 | 32.1 / 32.2 / 34.2 | −0.8 | 33.2 | animation, 100 % |
| 4 | 218 | 3.302 | flicker | 2.4 | 2.6 / 2.8 / 0.2 | −2.5 | 27.3 | other, 95 %, bbox 0,12 320x64, 1 frame |
| 4 | 758 | 12.941 | transient | 2.2 | 26.2 / 26.9 / 31.1 | −0.4 | 27.3 | animation, 100 % |
| 5 | 64 | 3.100 | transient | 2.5 | 25.1 / 25.3 / 29.7 | +0.0 | 25.8 | animation, 100 % |

- **Period:** none. The finder reported `period: null`, and the events above are spread at random (#1: 3.3, 3.5, 5.5, 5.8, 12.4 s). They do not recur every ~2 s.
- **Duration in frames:** every event is 1 frame, and all of them are noise, not flicker.
- **Affected area:** 23–100 % of the box with no shape. The `scores` for brightness, blank, band, tear, shift and local are all 0.00, except `local 0.01` once.
- **What it looks like:** the stills show uniform sensor noise in all three frames (before, event, after). The difference panel is noise too. There is no brightness dip, black frame, band or tear. The one `flicker` (#4, frame 218) is a −2.5 % brightness step that returns. It is 10x below the threshold of 8, sits at baseline-level differences, and its still shows the same noise. It is an AE/gain fluctuation, not screen content.

### Beyond the finder: per-frame brightness of the box and of the glow

Measured offline with `ffmpeg ... crop,signalstats` on the decoded MP4s. The crop was the box `900,233 433x425` (the region scaled to the 1920x1072 video, approximate) and the glow `1290,375 250x210`. No code was changed.

- Glow, #2: mean luma 98.6, sd 0.63 over 1120 frames, no frame beyond 4 sd. It is steady.
- Box, #2: mean 94.9, sd 0.57, one frame beyond 4 sd (index 22, −2.3 levels, start of the recording). After a 1 s detrend, the autocorrelation peaks at lag 2.02 s (0.27). The other 56 fps recording (#4) peaks at 1.84 s (0.12). Folded at those lags, the amplitude is 0.56 and 0.30 luma levels peak to peak (about 0.3–0.6 % of the mean), against a noise sd of 0.30–0.35. The per-cycle minima fall at irregular frames. The two recordings do not agree, so this is **not** evidence of a ~2 s flicker. If a 2 s brightness modulation exists in this dark scene at all, it is below ~0.6 % and lost in the noise.

### Stills

Each image is `before | event frame | after | difference`, as the reply returned it, re-encoded at 640 px wide:

![rec 1 frame 433](recording-check/am62p/fast120-mcp-ev1-f433.jpg)

*#1 (fast, MCP), frame 433, transient 3.8: noise only.*

![rec 2 frame 1141](recording-check/am62p/full56-mcp-ev1-f1141.jpg)

*#2 (full 56 fps, MCP), frame 1141, transient 2.8: noise only.*

![rec 3 frame 944](recording-check/am62p/fast120-http-ev1-f944.jpg)

*#3 (fast, HTTP), frame 944, transient 6.5: noise only.*

![rec 4 frame 218](recording-check/am62p/full56-http-ev1-f218.jpg)

*#4 (full 56 fps, HTTP), frame 218, flicker 2.4: a −2.5 % gain step, no screen content.*

![rec 5 frame 64](recording-check/am62p/full10-mcp-ev1-f64.jpg)

*#5 (full 10 fps, 99 ms exposure, MCP), frame 64, transient 2.5: the desk edge is faintly visible at the bottom; no lit screen.*

### MCP replies (exact text; images shown as `[image/jpeg]`)

#2, full mode 56 fps:

```
recorded 20.0 s: 1920x1072 H.264, 1120 frames, 56.0 fps average, 25.5 MB
camera: mode 2304x1296, 56.02 fps (frame period 17.9 ms); full-frame plan: exposure 17.2 ms of 17.9 ms frame (96% coverage, 0.6 ms gap); gain capped at 16x; exposure 17.2 ms = 96% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 1120 frames, 0 dropped by the camera, 0 encoder errors
glitch analysis of the box 1048,234 598x590 (Manual screen corners):
frames 1120 (dropped 0), 56.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 27.0, p95 27.4, max 27.6
events (score >= 8 = glitch; below = weak, likely animation or noise):
1. frame 1141 t=19.778s transient score 2.8 d_prev 27.2 d_next 27.4 d_skip 31.6 brightness -0.1 rows 0% (weak)
   looks like: animation: weak change like the normal frame-to-frame change (animation or noise; looks like other): baseline, not a glitch [area 99% bbox 0,0 244x240; scores brightness 0.00 blank 0.00 band 0.00 tear 0.00 shift 0.00 local 0.00 banding 0.00 animation 1.00]
2. frame 915 t=15.744s transient score 2.5 d_prev 27.0 d_next 27.4 d_skip 31.6 brightness +0.2 rows 0% (weak)
   looks like: animation: weak change like the normal frame-to-frame change (animation or noise; looks like other): baseline, not a glitch [area 100% bbox 0,0 244x240; scores brightness 0.00 blank 0.00 band 0.00 tear 0.00 shift 0.00 local 0.00 banding 0.00 animation 1.00]
3. frame 164 t=2.338s transient score 2.2 d_prev 27.0 d_next 27.1 d_skip 31.4 brightness -0.1 rows 1% (weak)
   looks like: animation: weak change like the normal frame-to-frame change (animation or noise; looks like other): baseline, not a glitch [area 100% bbox 0,0 244x240; scores brightness 0.00 blank 0.00 band 0.00 tear 0.00 shift 0.00 local 0.00 banding 0.00 animation 1.00]
hint: a glitch differs from both neighbours (d_prev, d_next high) while they agree (d_skip low); animation changes steadily (d_prev ~ d_next ~ d_skip, near the baseline). Flicker scores are brightness steps in % of the mean brightness. Banding drifts steadily every frame and is factored out; a real glitch shows in one or two frames only.
warning: exposure: the image will be darker: matching the current brightness needs gain 511.9x, above the cap 16x (gain units: 1.0 = 1x, as cvi-still/rpicam-vid take them; a register value such as ~304 is not 1x-based); gain capped at 16x, add light or use a lower fps
files: 20261222-101820-136/video.mp4, 20261222-101820-136/report.json, 20261222-101820-136/video.json, 20261222-101820-136/video.scores.csv, 20261222-101820-136/glitch-1.jpg, 20261222-101820-136/glitch-2.jpg, 20261222-101820-136/glitch-3.jpg (each glitch-N.jpg: before | glitch | after | difference, N as in the event list)
download (HTTP GET with the same Authorization: Bearer <key> as /mcp, off the tailnet): MP4 http://tailvision-01/recordings/20261222-101820-136/video.mp4 , report http://tailvision-01/recordings/20261222-101820-136/report.json
[resource_link video.mp4] http://tailvision-01/recordings/20261222-101820-136/video.mp4
MP4: http://tailvision-01/recordings/20261222-101820-136/video.mp4
event 1 (glitch-1.jpg): Transient at frame 1141, 19.78 s, score 2.8: before | glitch | after | difference
[image/jpeg]
event 2 (glitch-2.jpg): Transient at frame 915, 15.74 s, score 2.5: before | glitch | after | difference
[image/jpeg]
event 3 (glitch-3.jpg): Transient at frame 164, 2.34 s, score 2.2: before | glitch | after | difference
[image/jpeg]
```

#1, fast mode 120 fps (the header and warning lines; its five event lines are in the table above):

```
recorded 15.0 s: 912x512 H.264, 1168 frames, 77.9 fps average, 5.0 MB
camera: mode 1536x864, 120.12 fps (frame period 8.3 ms); full-frame plan: exposure 7.9 ms of 8.3 ms frame (95% coverage, 0.4 ms gap); gain capped at 16x; exposure 7.9 ms = 95% of the frame period: no gap between exposures that a one-frame event could fall into
mode fast 1536x864 (fast as asked): a crop of the sensor, up to 120.12 fps
recorder: 1168 frames, 634 dropped by the camera, 0 encoder errors
glitch analysis of the box 0,0 1536x864:
frames 1168 (dropped 634), 77.8 fps measured
baseline frame-to-frame difference (% of screen contrast): median 25.8, p95 30.5, max 32.2
...
warning: screen not found (no screen found in the region; make it a little larger than the screen, or pass manual_corners); the whole frame was analysed
warning: exposure: the image will be darker: matching the current brightness needs gain 512.0x, above the cap 16x (gain units: 1.0 = 1x, as cvi-still/rpicam-vid take them; a register value such as ~304 is not 1x-based); gain capped at 16x, add light or use a lower fps
```

#5, full mode 10 fps (the camera line):

```
camera: mode 2304x1296, 10.00 fps (frame period 100.0 ms); full-frame plan: exposure 99.3 ms of 100.0 ms frame (99% coverage, 0.6 ms gap); exposure shortened from 99350 us to 99349 us; gain raised from 511.98x to 511.99x to keep the brightness; gain capped at 16x; exposure 99.3 ms = 99% of the frame period: no gap between exposures that a one-frame event could fall into
```

## ffprobe / ffmpeg

The task machine had ffmpeg 6.1.1 (installed with apt for this check). The MP4s were copied off the unit with scp. The MP4s are not committed.

```
$ ffprobe -v error -show_entries stream=codec_name,width,height,avg_frame_rate,nb_frames:format=duration -of compact=p=0 video.mp4
# 1  20261222-101748-447 (MCP, fast, 15 s)
codec_name=h264|width=912|height=512|avg_frame_rate=105120000/1350149|nb_frames=1168
duration=15.001656
# 2  20261222-101820-136 (MCP, full 56 fps, 20 s)
codec_name=h264|width=1920|height=1072|avg_frame_rate=33600000/599759|nb_frames=1120
duration=19.991967
# 3  20261222-101915-968 (HTTP, fps=120, 15 s)
codec_name=h264|width=912|height=512|avg_frame_rate=118350000/1349401|nb_frames=1315
duration=14.993344
# 4  20261222-101948-981 (HTTP, fps=56, 15 s)
codec_name=h264|width=1920|height=1072|avg_frame_rate=12600000/224911|nb_frames=840
duration=14.994067
# 5  20261222-102026-977 (MCP, full 10 fps, 20 s)
codec_name=h264|width=2304|height=1296|avg_frame_rate=3600000/359971|nb_frames=200
duration=19.998389

$ ffmpeg -v error -i video.mp4 -f null -
# 2, 4, 5: no output, exit 0
# 1: [null @ ...] Application provided invalid, non monotonically increasing dts to muxer in stream 0: 1498 >= 1498   (exit 0)
# 3: [null @ ...] ... 503 >= 503 ; ... 1510 >= 1510   (exit 0)
```

All five are h264, and each duration is within 0.01 s of the requested 15 or 20 s. The two fast-mode warnings do not come from the MP4. Its packet dts (timescale 1/90000) strictly increase: 0 non-increasing in 1168 and 1315 packets, with frame gaps from 8.1 ms to 74.9 ms (camera drops). The null muxer's output time base follows the average rate (about 1/78–1/88 s), so two 8.1 ms frames can round onto one tick. Every frame decodes.
