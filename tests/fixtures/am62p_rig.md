# tailvision-am62p rig fixtures

Frames of the farm unit tailvision-am62p (Raspberry Pi Zero W + Raspberry Pi
Camera Module 3 Wide, `imx708_wide`, 4608x2592), 4608x2592, looking at the
LCD of a Toradex Verdin AM62P board. The LCD shows the animated Slint
"Shader Effects" demo (a 3x2 grid of cards: Ripple, Glow, Pixelate,
Transition, CRT, Magnifier, a bright "Intensity" slider bar at the bottom, and
a large bright glare spot in the upper left). The LCD fills the lower right
of the frame, seen obliquely (its left edge is nearer the camera); the rest of
the frame is a dark desk with cables, a pink case and LEDs. The camera did not
move between frames; the demo animates, so the frames differ in content.

**All observations in this file are of the unit's installed Oct 18 binary
(`/usr/local/bin/tailvision`, 5 377 608 bytes, sha256 `fdc5edf6…`, mtime
2026-10-18 01:59, `tailvision 0.1.0`), NOT of main.** The detector results
quoted below say what that old build did, not what main does.

## Files

* `am62p_01.jpg` .. `am62p_05.jpg`: raw `/shot.jpg` bytes exactly as the camera
  sent them (no re-encode; JPEG with Exif, baseline), each verified as
  4608x2592. Fetched on 2026-12-14 with `curl` from the task host over the
  tailnet (`http://tailvision-am62p.example-tailnet.ts.net/shot.jpg`; no Bearer key
  was needed for /shot.jpg, /debug.jpg or /mcp). Capture times (JST = UTC+9):

  | File | Start UTC | Start JST | HTTP | Time | Bytes |
  |---|---|---|---|---|---|
  | `am62p_01.jpg` | 13:15:16 | 22:15:16 | 200 | 9.1 s | 1 025 550 |
  | `am62p_02.jpg` | 13:16:44 | 22:16:44 | 200 | 6.9 s | 918 522 |
  | `am62p_03.jpg` | 13:18:33 | 22:18:33 | 200 | 7.0 s | 1 038 381 |
  | `am62p_04.jpg` | 13:20:04 | 22:20:04 | 200 | 7.7 s | 979 487 |
  | `am62p_05.jpg` | 13:21:53 | 22:21:53 | 200 | 6.9 s | 930 521 |

* `am62p_baseline_debug.jpg`: `/debug.jpg` of the unmodified Oct 18 detector,
  fetched 13:22:00 UTC (22:22:00 JST) in 56.3 s, HTTP 200, 942 048 B,
  4608x2592 JFIF, scaled down to 1152x648 (the debug image is the
  lens-corrected frame, so its edges are slightly curved). What it draws:
  * a **thin yellow outline around the whole LCD** with a big yellow digit
    **1** on a black plate in the middle of the LCD (this is the only numbered
    screen: "1 screen in view");
  * a **thin green quad with red corner dots** that is the detector's chosen
    pick (the one the no-argument take_screenshot uses) and is a **false quad**:
    its corners are about (105,538), (777,82), (1143,171), (917,640) in
    1152x648 pixels (x4 for full size), a huge sliver spanning the desk, the
    cables and the right half of the LCD. The big red dot is its top-left
    (the lower-left one at ~(105,538)). It is not the LCD.
  The yellow outline is the correct LCD; the green pick is not.
* `am62p_rig.json`: not yet; hand-measured corners come from the next item.

Screenshot images returned by the MCP calls were kept in `$TMPDIR` only and
are not committed; their sizes are in the log.

## Unit, binary and lens information

* Unit: Raspberry Pi Zero W Rev 1.1, kernel 6.18.50+rpt-rpi-v6; the installed
  `tailvision` service has main PID 704, `NRestarts=0`,
  `ActiveEnterTimestamp=Thu 2026-10-29 09:58:10 JST`. Read over
  `ssh pi@tailvision-am62p -- systemctl show …` (read-only) at 13:15:21 UTC and
  13:24:09 UTC: identical both times, so the service was not restarted.
  `tailvision --version` prints `tailvision 0.1.0`.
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

Start times are `date -u` just before each call; durations are wall time of the
call as measured on the task host (MCP via JSON-RPC over HTTP, `/mcp`, with
the images saved to `$TMPDIR` only). JST = UTC+9. Every call returned on the
first try; no busy/timeout retry was needed. "Error" is the MCP error
`-32603` text.

| # | Start UTC | Start JST | Call | Duration | Result | Reply text |
|---|---|---|---|---|---|---|
| 1 | 13:15:16 | 22:15:16 | GET /shot.jpg → `am62p_01.jpg` | 9.1 s | HTTP 200, 1 025 550 B, 4608x2592 | – |
| 2 | 13:15:25 | 22:15:25 | list_formats | 0.8 s | ok | modes above |
| 3 | 13:15:26 | 22:15:26 | take_screenshot screen=2 (**A**) | 17.8 s | **error** | `screen 2 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` |
| 4 | 13:16:44 | 22:16:44 | GET /shot.jpg → `am62p_02.jpg` | 6.9 s | HTTP 200, 918 522 B | – |
| 5 | 13:16:51 | 22:16:51 | take_screenshot (no screen, no region) | 25.3 s | ok, 2072x1282, 228 441 B JPEG | `corners (Auto) TL=(1705,1088) TR=(3497,1302) BR=(3614,2578) BL=(1597,2106); fills 18% of the frame` |
| 6 | 13:17:16 | 22:17:16 | take_screenshot screen=2 (**B**) | 17.4 s | **error** | same "screen 2 not found: 1 screen(s) in view" |
| 7 | 13:18:33 | 22:18:33 | GET /shot.jpg → `am62p_03.jpg` | 7.0 s | HTTP 200, 1 038 381 B | – |
| 8 | 13:18:40 | 22:18:40 | take_screenshot screen=1 | 23.7 s | ok, 2263x1598, 277 759 B | `corners (Auto) TL=(1689,1078) TR=(3785,1123) BR=(3706,2719) BL=(1537,2075); fills 23% of the frame; screen 1 of 1 in view (numbered from the left)` |
| 9 | 13:19:04 | 22:19:04 | take_screenshot screen=2 (**C**) | 14.6 s | **error** | same |
| 10 | 13:20:04 | 22:20:04 | GET /shot.jpg → `am62p_04.jpg` | 7.7 s | HTTP 200, 979 487 B | – |
| 11 | 13:20:11 | 22:20:11 | take_screenshot region=[1300,950,4050,2592] (1) | 29.8 s | ok, 2544x1684, 277 414 B | `corners (Auto) TL=(1689,1080) TR=(4055,1132) BR=(3971,2813) BL=(1534,2087); fills 27% of the frame` |
| 12 | 13:20:41 | 22:20:41 | take_screenshot screen=2 (**D**) | 14.7 s | **error** | same |
| 13 | 13:20:56 | 22:20:56 | capture_debug | 56.9 s | ok, 4608x2592, 923 138 B JPEG | `corners (Auto) TL=(1689,1078) TR=(3788,1124) BR=(3707,2728) BL=(1531,2077); fills 24% of the frame` (reply says the screen is 4608x2592; the outlines are in the image) |
| 14 | 13:21:53 | 22:21:53 | GET /shot.jpg → `am62p_05.jpg` | 6.9 s | HTTP 200, 930 521 B | – |
| 15 | 13:22:00 | 22:22:00 | GET /debug.jpg → `am62p_baseline_debug.jpg` (scaled) | 56.3 s | HTTP 200, 942 048 B, 4608x2592 | – (see Files) |
| 16 | 13:22:56 | 22:22:56 | take_screenshot screen=2 (**E**) | 14.9 s | **error** | same |
| 17 | 13:23:11 | 22:23:11 | take_screenshot region=[1300,950,4050,2592] (2) | 28.4 s | ok, 2300x1629, 259 447 B | `corners (Auto) TL=(1685,1112) TR=(3793,1110) BR=(3766,2739) BL=(1550,2124); fills 24% of the frame` |

Pairing each screen=2 call with the nearest raw frame: **A** (13:15:26) ↔
`am62p_01` (13:15:16); **B** (13:17:16) ↔ `am62p_02` (13:16:44); **C**
(13:19:04) ↔ `am62p_03` (13:18:33); **D** (13:20:41) ↔ `am62p_04` (13:20:04);
**E** (13:22:56) ↔ `am62p_05` (13:21:53). The no-argument screenshot (#5) ↔
`am62p_02`; the region calls ↔ `am62p_04` (#11) and `am62p_05` (#17).

Quick reading (Oct 18 binary only, not verified against the hand-measured
truth, which comes with the next item):

* screen=2 failed in **5 of 5** calls with `screen 2 not found: 1 screen(s) in
  view`; screen=1 returned `1 of 1`. (An earlier survey of the same unit, in
  docs/pi-board-check.md, saw `2 of 2` for screen=2 with a bright card inside
  the LCD; that mode did not occur in this session. The numbering is
  evidently not stable between sessions.)
* /debug.jpg and capture_debug drew **one** numbered screen (the LCD, 24 %)
  plus a separate large green pick.
* The no-argument take_screenshot (#5) returned a 18 % quad whose TR
  (3497,1302) is not the LCD's TR (~3790,1124): its right edge is cut in
  from the LCD (compare screen=1 / region, TR~3785-3793). The debug image's
  green quad is a much larger false one; the reply for the no-argument call
  does not say which pick it used.
* The region call returned the LCD, but BR=(3971,2813) in call #11 and
  (3766,2739) in call #17: both below the 2592-line frame bottom;
  corner values vary by up to ~200 px in BR/TR between calls. screen=1 and
  capture_debug also give BR y = 2719 / 2728 (> 2592).
* Corner values vary by a few px between calls; the LCD content animates.

## Corner order and convention

(to be written by the next item, am62p-truth)

## How the corners were found

(to be written by the next item, am62p-truth)

## Scoring detection on these fixtures

(to be written by the next item, am62p-check)
