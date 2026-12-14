# tailvision-am62p rig fixtures

Frames of the farm unit tailvision-am62p (Raspberry Pi Zero W + Raspberry Pi
Camera Module 3 Wide, `imx708_wide`, 4608x2592), 4608x2592, looking at the
LCD of a Toradex Verdin AM62P board. The LCD shows the animated Slint
"Shader Effects" demo (a 3x2 grid of cards: Ripple, Glow, Pixelate,
Transition, CRT, Magnifier; a glowing Glow card, a bright "Intensity" slider
bar at the bottom, a bright glare spot in the left half). The LCD sits at the
lower right of the frame, seen obliquely (its left edge is nearer the
camera); the rest of the frame is a dark desk with cables and LEDs. The camera
did not move between frames; the demo animates (Glow pulse, Pixelate cells,
Transition noise, Magnifier ring), so the frames differ in content.

**All observations in this file are of the unit's installed Oct 18 binary
(`/usr/local/bin/tailvision`, 5 377 608 bytes, sha256 `fdc5edf6…`, mtime
2026-10-18 01:59, `tailvision 0.1.0`), NOT of main.** The detector results
quoted below say what that old build did, not what main does.

## Files

* `am62p_01.jpg` .. `am62p_05.jpg`: raw `/shot.jpg` bytes exactly as the camera
  sent them (no re-encode; JPEG with Exif, baseline), each verified as 4608x2592.
  Fetched on 2026-12-14 (UTC) with `curl` from the task host over the tailnet
  (`http://tailvision-am62p.example-tailnet.ts.net/shot.jpg`, no Bearer key was
  needed for /shot.jpg and /debug.jpg). Capture times (UTC / JST, JST = UTC+9):

  | File | Start UTC | Start JST | HTTP | Time | Bytes |
  |---|---|---|---|---|---|
  | `am62p_01.jpg` | 12:14:58 | 21:14:58 | 200 | 6.8 s | 1 094 729 |
  | `am62p_02.jpg` | 12:15:51 | 21:15:51 | 200 | 8.2 s | 974 073 |
  | `am62p_03.jpg` | 12:17:09 | 21:17:09 | 200 | 8.3 s | 1 006 681 |
  | `am62p_04.jpg` | 12:18:38 | 21:18:38 | 200 | 8.6 s | 1 378 258 |
  | `am62p_05.jpg` | 12:21:12 | 21:21:12 | 200 | 7.5 s | 924 818 |

  (A sixth, unsaved warm-up fetch at 12:14:46 UTC returned 200, 1 128 623 bytes in 7.0 s.)
* `am62p_baseline_debug.jpg`: `/debug.jpg` of the unmodified Oct 18 detector,
  fetched 12:21:19 UTC (21:21:19 JST) in 63.3 s, HTTP 200, 1 065 089 bytes,
  4608x2592 JFIF, scaled down to 1152x648 (the debug image is the
  lens-corrected frame, so its edges are slightly curved). It draws two
  screens, numbered from the left with big yellow digits on black plates:
  **1** = a yellow thin outline around the left ~2/3 of the LCD (from the left
  edge to about the Pixelate column; its right edge is the vertical line
  at x~1238/2000 of the full-size picture), **2** = a green outline around the
  right ~1/3 of the LCD (the Pixelate/Magnifier column; this is the quad
  take_screenshot uses for screen=2) with red corner dots; the big red dot is
  its top-left, at the point where the two outlines meet. The two outlines
  together cover the LCD; neither is "the whole LCD", and the tall green quad
  starts below the demo's title bar. No false desk/cable quad was drawn this
  time. (The earlier survey in `docs/pi-board-check.md` saw ONE outline
  "1" plus a green 51 % quad: the numbering is not stable between runs.)
* `am62p_rig.json`: not yet; hand-measured corners come from the next item.

Screenshot images returned by the MCP calls were kept in `$TMPDIR` only and
are not committed; their sizes are in the log.

## Unit, binary and lens information

* Unit: Raspberry Pi Zero W Rev 1.1, Raspbian 13, kernel 6.18.50+rpt-rpi-v6;
  the installed `tailvision` service has main PID 704, `NRestarts=0`,
  `ActiveEnterTimestamp=Thu 2026-10-29 09:58:10 JST`. Read at 12:14:46 UTC and
  again at 12:23:37 UTC over `ssh pi@tailvision-am62p -- systemctl show …`
  (read-only): identical both times, so the service was not restarted.
* Version text in every screenshot reply: `from a 4608x2592 CSI? frame
  corrected for the Camera Module 3 Wide lens` (the `CSI?` string exists only
  in the old binary). `/shot.jpg` is the raw frame, `/debug.jpg` is the
  lens-corrected frame.
* `list_formats`: `0 : imx708_wide [4608x2592 10-bit RGGB]
  (/base/soc/i2c0mux/i2c@1/imx708@1a)`; modes `SRGGB10_CSI2P` 1536x864
  (120.13 fps, crop (768,432)/3072x1728), 2304x1296 (56.03 fps, full crop),
  4608x2592 (14.35 fps, full crop).
* Lens: the replies only say `corrected for the Camera Module 3 Wide lens`; no
  lambda value is shown over MCP. The old binary does not print it. (tv02's
  same sensor uses the default lambda -0.0365 in main's `lens::IMX708_WIDE`;
  whether the Oct 18 binary used the same value is not visible.) No
  `calibrate_camera` was run (it would change the unit's state). The
  corners reported below are in lens-corrected-frame pixel coordinates.

## Capture log

All times are the start (`date -u` just before the call, or the curl's own
timestamp); the end of each MCP call is the time its result image was written
on the task host, so MCP durations are ±2 s. JST = UTC+9. Every MCP call
returned a result on the first try; no busy/timeout retry was needed.
`screen N of 2` is the reply's own wording. All corners are `(Auto)`.

| # | Start UTC | Start JST | Call | Duration | Result | Reply text |
|---|---|---|---|---|---|---|
| 1 | 12:14:58 | 21:14:58 | GET /shot.jpg → `am62p_01.jpg` | 6.8 s | HTTP 200, 1 094 729 B, 4608x2592 | – |
| 2 | 12:15:08 | 21:15:08 | list_formats | <1 s | ok | `Available cameras … 0 : imx708_wide [4608x2592 10-bit RGGB] …` (modes above) |
| 3 | 12:15:10 | 21:15:10 | take_screenshot screen=2 (**A**) | ~38 s | ok, 986x1532, 129 027 B | `corners (Auto) TL=(2882,1110) TR=(3755,1125) BR=(3694,2657) BL=(2758,2347); fills 11% of the frame (the screen is small in the frame: move the camera closer or zoom); screen 2 of 2 in view (numbered from the left)` |
| 4 | 12:15:51 | 21:15:51 | GET /shot.jpg → `am62p_02.jpg` | 8.2 s | HTTP 200, 974 073 B | – |
| 5 | 12:16:00 | 21:16:00 | take_screenshot (no screen, no region) | ~23 s | ok, 978x1239, 207 770 B | `corners (Auto) TL=(2857,1356) TR=(3753,1420) BR=(3702,2658) BL=(2770,2362); fills 9% of the frame (the screen is small in the frame: move the camera closer or zoom)` (no "screen N of M" part) |
| 6 | 12:16:25 | 21:16:25 | take_screenshot screen=2 (**B**) | ~39 s | ok, 984x1534, 139 242 B | `corners (Auto) TL=(2880,1109) TR=(3756,1125) BR=(3694,2658) BL=(2760,2349); fills 11% …; screen 2 of 2 in view (numbered from the left)` |
| 7 | 12:17:09 | 21:17:09 | GET /shot.jpg → `am62p_03.jpg` | 8.3 s | HTTP 200, 1 006 681 B | – |
| 8 | 12:17:17 | 21:17:17 | take_screenshot screen=1 | ~36 s | ok, 1277x1056, 150 278 B | `corners (Auto) TL=(1716,1276) TR=(2856,1356) BR=(2749,2407) BL=(1519,2062); fills 9% …; screen 1 of 2 in view (numbered from the left)` |
| 9 | 12:17:54 | 21:17:54 | take_screenshot screen=2 (**C**) | ~42 s | ok, 985x1535, 115 317 B | `corners (Auto) TL=(2878,1109) TR=(3753,1125) BR=(3693,2659) BL=(2759,2347); fills 11% …; screen 2 of 2 in view` |
| 10 | 12:18:38 | 21:18:38 | GET /shot.jpg → `am62p_04.jpg` | 8.6 s | HTTP 200, 1 378 258 B | – |
| 11 | 12:18:47 | 21:18:47 | take_screenshot region=[1300,950,4050,2592] (1) | ~29 s | ok, 2244x1586, 321 083 B | `corners (Auto) TL=(1696,1090) TR=(3758,1130) BR=(3695,2715) BL=(1547,2067); fills 23% of the frame` |
| 12 | 12:19:18 | 21:19:18 | take_screenshot screen=2 (**D**) | ~35 s | ok, 886x1346, 138 776 B | `corners (Auto) TL=(2877,1250) TR=(3656,1292) BR=(3600,2637) BL=(2757,2364); fills 8% …; screen 2 of 2 in view` |
| 13 | 12:19:55 | 21:19:55 | capture_debug | ~74 s | ok, 4608x2592, 1 067 951 B | `corners (Auto) TL=(2857,1357) TR=(3750,1419) BR=(3701,2642) BL=(2762,2370); fills 9% …; 2 screens in view, outlined in yellow and numbered from the left: pass screen=N to take_screenshot for one of them` |
| 14 | 12:21:12 | 21:21:12 | GET /shot.jpg → `am62p_05.jpg` | 7.5 s | HTTP 200, 924 818 B | – |
| 15 | 12:21:19 | 21:21:19 | GET /debug.jpg → `am62p_baseline_debug.jpg` (scaled) | 63.3 s | HTTP 200, 1 065 089 B, 4608x2592 | – (two outlines, see Files) |
| 16 | 12:22:23 | 21:22:23 | take_screenshot screen=2 (**E**) | ~36 s | ok, 978x1232, 206 934 B | `corners (Auto) TL=(2857,1357) TR=(3753,1420) BR=(3704,2651) BL=(2768,2366); fills 9% …; screen 2 of 2 in view` |
| 17 | 12:23:00 | 21:23:00 | take_screenshot region=[1300,950,4050,2592] (2) | ~30 s | ok, 2267x1597, 526 508 B | `corners (Auto) TL=(1691,1088) TR=(3765,1129) BR=(3711,2726) BL=(1539,2074); fills 23% of the frame` |

Pairing each screen=2 call with the nearest raw frame: **A** (12:15:10) ↔
`am62p_01` (12:14:58) / `am62p_02` (12:15:51); **B** (12:16:25) ↔ `am62p_02`;
**C** (12:17:54) ↔ `am62p_03`; **D** (12:19:18) ↔ `am62p_04`; **E**
(12:22:23) ↔ `am62p_05`. The no-argument screenshot (#5) ↔ `am62p_02`; region
calls ↔ `am62p_04` (#11) and `am62p_05` (#17).

Quick reading (Oct 18 binary only, not verified against truth):

* screen=2 returned `2 of 2` in all 5 calls; `screen 2 not found` did **not**
  recur in this session. screen=1 returned `1 of 2`.
* This time capture_debug drew 2 screens (1 = left part of the LCD, 2 = the
  right ~1/3 column), consistent with the screenshot numbering; the 14
  minutes-old survey saw only one.
* screen=2 is the right-hand column of the LCD (about 8-11 % fill), not the
  whole LCD. Its BR is y≈2650, inside the frame.
* The no-argument pick was the same right-hand column (9 %), not the 51 %
  false quad from the survey.
* The region call returned the whole LCD (23 % fill) with BR y=2715 / 2726
  (the survey saw 2836) — still below the 2592-line frame bottom.
* Corner values vary by a few px between calls and, for region, by ~10 px in
  BR; the LCD content animated between calls.

## Corner order and convention

(to be written by the next item, am62p-truth)

## How the corners were found

(to be written by the next item, am62p-truth)

## Scoring detection on these fixtures

(to be written by the next item, am62p-check)
