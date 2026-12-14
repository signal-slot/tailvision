# tailvision-am62p rig fixtures

Frames of the farm unit tailvision-am62p (Raspberry Pi Zero W + Raspberry Pi
Camera Module 3 Wide, `imx708_wide`, 4608x2592), looking at the LCD of a
Toradex Verdin AM62P board. The LCD shows the animated Slint "Shader Effects"
demo (a 3x2 grid of cards: Ripple, Glow, Pixelate, Transition, CRT,
Magnifier, a bright "Intensity" slider bar at the bottom, and a bright glare
patch in the upper left). The LCD fills the lower right of the frame, seen
obliquely (its left edge is nearer the camera); the rest of the frame is a
dark desk with cables and LEDs. The camera did not move between frames; the
demo animates, so the frames differ in content (the lit cards differ from
frame to frame, which is what moves the detector's pick around).

**All observations in this file are of the unit's installed Oct 18 binary
(`/usr/local/bin/tailvision`, 5 377 608 bytes, sha256 `fdc5edf6…`, mtime
2026-10-18 01:59, `tailvision 0.1.0`), NOT of main.** The detector results
quoted below say what that old build did, not what main does.

## Files

* `am62p_01.jpg` .. `am62p_05.jpg`: raw `/shot.jpg` bytes exactly as the camera
  sent them (no re-encode; JPEG with Exif, baseline), each verified as
  4608x2592. Fetched on 2026-12-14 with `curl`/urllib from the task host over
  the tailnet (`http://tailvision-am62p.<tailnet>.ts.net/shot.jpg`; no Bearer
  key was needed for /shot.jpg, /debug.jpg or /mcp). Capture times
  (JST = UTC+9):

  | File | Start UTC | Start JST | HTTP | Time | Bytes |
  |---|---|---|---|---|---|
  | `am62p_01.jpg` | 14:17:11 | 23:17:11 | 200 | 7.7 s | 972 348 |
  | `am62p_02.jpg` | 14:18:56 | 23:18:56 | 200 | 8.8 s | 1 098 583 |
  | `am62p_03.jpg` | 14:21:00 | 23:21:00 | 200 | 8.4 s | 1 186 124 |
  | `am62p_04.jpg` | 14:23:22 | 23:23:22 | 200 | 7.1 s | 1 058 056 |
  | `am62p_05.jpg` | 14:26:19 | 23:26:19 | 200 | 8.3 s | 1 195 151 |

* `am62p_baseline_debug.jpg`: `/debug.jpg` of the unmodified Oct 18 detector,
  fetched 14:26:28 UTC (23:26:28 JST) in 72.6 s, HTTP 200, 1 018 714 B,
  4608x2592, scaled down to 1152x648 (the debug image is the lens-corrected
  frame, so its edges are slightly curved). What it draws:
  * **three thin yellow outlined regions with big yellow digits on black
    plates**: **1** (lower left of the LCD, a Transition/CRT-sized block),
    **2** (upper left, the Ripple/Glow block) and **3** (right column, the
    Pixelate/Magnifier block). All three are parts of the LCD, none is the
    whole LCD, and they overlap; the full LCD is not outlined at all;
  * a **thin green quad with red corner dots**, the detector's chosen pick:
    roughly the right-hand column of the LCD, about (718,341) (big red dot,
    top-left), (944,351), and a lower dot near (699,594) in 1152x648 pixels
    (x4 for full size). It does not match the LCD outline either.
* `am62p_rig.json`: not yet; hand-measured corners come from the next item.

Screenshot images returned by the MCP calls were kept in `$TMPDIR` only and
are not committed; their sizes are in the log.

## Unit, binary and lens information

* Unit: Raspberry Pi Zero W; the installed `tailvision` service has main PID
  704, `NRestarts=0`, `ActiveEnterTimestamp=Thu 2026-10-29 09:58:10 JST`.
  Read over `ssh pi@tailvision-am62p -- systemctl show …` and `ls`/`sha256sum`
  of the binary (read-only) at about 14:29 UTC: the same unit as in the
  earlier survey, not restarted. `tailvision --version` prints
  `tailvision 0.1.0`.
* Version text in every screenshot reply: `from a 4608x2592 CSI? frame
  corrected for the Camera Module 3 Wide lens` (the `CSI?` string exists only
  in the old binary). `/shot.jpg` is the raw frame, `/debug.jpg` is the
  lens-corrected frame.
* `list_formats`: `0 : imx708_wide [4608x2592 10-bit RGGB]
  (/base/soc/i2c0mux/i2c@1/imx708@1a)`; modes `SRGGB10_CSI2P` 1536x864
  (120.13 fps, crop (768,432)/3072x1728), 2304x1296 (56.03 fps, full crop),
  4608x2592 (14.35 fps, full crop).
* Lens: the replies only say `corrected for the Camera Module 3 Wide lens`; no
  lambda value is shown over MCP. No `calibrate_camera` was run (it would change
  the unit's state). Reported corners are in lens-corrected-frame pixels.

## Capture log

Start times are taken just before each call; durations are wall time on the
task host (MCP via JSON-RPC over HTTP, `/mcp`, images saved to `$TMPDIR`
only). JST = UTC+9. Every call returned on the first try; no busy/timeout
retry was needed.

| # | Start UTC | Start JST | Call | Duration | Result | Reply text |
|---|---|---|---|---|---|---|
| 1 | 14:17:11 | 23:17:11 | GET /shot.jpg → `am62p_01.jpg` | 7.7 s | HTTP 200, 972 348 B, 4608x2592 | – |
| 2 | 14:17:19 | 23:17:19 | list_formats | 0.8 s | ok | modes above |
| 3 | 14:17:20 | 23:17:20 | take_screenshot screen=2 (**A**) | 36.3 s | ok, 998x1542, 146 389 B | `corners (Auto) TL=(2885,1114) TR=(3766,1112) BR=(3748,2654) BL=(2792,2364); fills 11% of the frame (the screen is small in the frame…); screen 2 of 2 in view (numbered from the left)` |
| 4 | 14:18:56 | 23:18:56 | GET /shot.jpg → `am62p_02.jpg` | 8.8 s | HTTP 200, 1 098 583 B | – |
| 5 | 14:19:05 | 23:19:05 | take_screenshot (no screen, no region) | 26.6 s | ok, 2202x1470, 374 097 B | `corners (Auto) TL=(1793,1123) TR=(3759,1113) BR=(3750,2582) BL=(1601,2098); fills 21% of the frame` |
| 6 | 14:19:31 | 23:19:31 | take_screenshot screen=2 (**B**) | 28.8 s | ok, 1225x623, 75 455 B | `corners (Auto) TL=(1735,1226) TR=(2877,1257) BR=(2834,1878) BL=(1622,1698); fills 5% of the frame (the screen is small…); screen 2 of 3 in view (numbered from the left)` |
| 7 | 14:21:00 | 23:21:00 | GET /shot.jpg → `am62p_03.jpg` | 8.4 s | HTTP 200, 1 186 124 B | – |
| 8 | 14:21:09 | 23:21:09 | take_screenshot screen=1 | 39.1 s | ok, 1298x1070, 234 802 B | `corners (Auto) TL=(1713,1311) TR=(2866,1363) BR=(2795,2430) BL=(1538,2106); fills 10% of the frame (the screen is small…); screen 1 of 2 in view (numbered from the left)` |
| 9 | 14:21:48 | 23:21:48 | take_screenshot screen=2 (**C**) | 34.1 s | ok, 993x1239, 217 696 B | `corners (Auto) TL=(2870,1362) TR=(3772,1404) BR=(3758,2643) BL=(2799,2384); fills 9% of the frame (the screen is small…); screen 2 of 2 in view (numbered from the left)` |
| 10 | 14:23:22 | 23:23:22 | GET /shot.jpg → `am62p_04.jpg` | 7.1 s | HTTP 200, 1 058 056 B | – |
| 11 | 14:23:29 | 23:23:29 | take_screenshot region=[1300,950,4050,2592] (1) | 25.8 s | ok, 2266x1599, 339 680 B | `corners (Auto) TL=(1694,1123) TR=(3768,1112) BR=(3747,2710) BL=(1562,2109); fills 23% of the frame` |
| 12 | 14:23:55 | 23:23:55 | take_screenshot screen=2 (**D**) | 31.2 s | ok, 1197x616, 122 451 B | `corners (Auto) TL=(1753,1116) TR=(2886,1114) BR=(2841,1728) BL=(1650,1607); fills 5% of the frame (the screen is small…); screen 2 of 3 in view (numbered from the left)` |
| 13 | 14:24:26 | 23:24:26 | capture_debug | 83.5 s | ok, 4608x2592, 1 113 061 B JPEG | `corners (Auto) TL=(1712,1311) TR=(2868,1363) BR=(2797,2431) BL=(1541,2112); fills 10% of the frame (the screen is small…); 2 screens in view, outlined in yellow and numbered from the left` |
| 14 | 14:26:19 | 23:26:19 | GET /shot.jpg → `am62p_05.jpg` | 8.3 s | HTTP 200, 1 195 151 B | – |
| 15 | 14:26:28 | 23:26:28 | GET /debug.jpg → `am62p_baseline_debug.jpg` (scaled) | 72.6 s | HTTP 200, 1 018 714 B, 4608x2592 | – (see Files) |
| 16 | 14:27:40 | 23:27:40 | take_screenshot screen=2 (**E**) | 33.1 s | ok, 984x1243, 191 458 B | `corners (Auto) TL=(2866,1362) TR=(3771,1405) BR=(3756,2647) BL=(2808,2382); fills 9% of the frame (the screen is small…); screen 2 of 2 in view (numbered from the left)` |
| 17 | 14:28:13 | 23:28:13 | take_screenshot region=[1300,950,4050,2592] (2) | 30.0 s | ok, 2286x1608, 594 966 B | `corners (Auto) TL=(1690,1121) TR=(3767,1112) BR=(3761,2720) BL=(1557,2113); fills 23% of the frame` |

Pairing each screen=2 call with the nearest raw frame: **A** (14:17:20) ↔
`am62p_01` (14:17:11); **B** (14:19:31) ↔ `am62p_02` (14:18:56); **C**
(14:21:48) ↔ `am62p_03` (14:21:00); **D** (14:23:55) ↔ `am62p_04`
(14:23:22); **E** (14:27:40) ↔ `am62p_05` (14:26:19). The no-argument
screenshot (#5) ↔ `am62p_02`; the region calls ↔ `am62p_04` (#11) and
`am62p_05` (#17).

Quick reading (Oct 18 binary only, not verified against hand-measured truth,
which comes with the next item):

* **Screen numbering is not stable.** The number of screens "in view" is 2 or
  3 from call to call (frames close in time), and `screen=2` returned a
  different region each time: a tall 9-11 % quad on the right third of the LCD
  (A, C, E: x 2790..3770, "2 of 2") or a 5 % quad on the upper left (B, D:
  x 1650..2880, "2 of 3"). These are cards inside the LCD, not the LCD; the
  whole-LCD quad is only returned by the no-argument and region calls. The
  `screen 2 not found: 1 screen(s) in view` error seen in the earlier survey
  (docs/pi-board-check.md) did not occur in this session (0 of 5).
* **Card instead of LCD**: confirmed for `screen=1` too (#8: 10 % quad, lower
  left part; "1 of 2"). capture_debug (#13) says 2 screens and gave a 10 %
  quad; `/debug.jpg` (#15) drew 3 numbered regions, none the whole LCD.
* The 51 % false quad did **not** reappear: the no-argument call (#5) returned
  a plausible 21 % LCD quad.
* The region calls (#11, #17) return the whole LCD with BR=(3747,2710) and
  (3761,2720); BL/TL are sensible, BR y is below the 2592-line frame bottom
  (corners are in lens-corrected pixels). The same holds for the no-argument
  call's other quads only where the LCD itself is below the frame.
* Corner values vary by a few px between calls (the LCD content animates).

## Corner order and convention

(to be written by the next item, am62p-truth)

## How the corners were found

(to be written by the next item, am62p-truth)

## Scoring detection on these fixtures

(to be written by the next item, am62p-check)
