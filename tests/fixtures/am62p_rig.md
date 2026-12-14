# tailvision-am62p rig fixtures

Frames of the farm unit tailvision-am62p (Raspberry Pi Zero W Rev 1.1 +
Raspberry Pi Camera Module 3 Wide, `imx708_wide`, 4608x2592), looking at the
LCD of a Toradex Verdin AM62P board. The LCD shows the animated Slint "Shader
Effects" demo: a 3x2 grid of cards (Ripple, Glow, Pixelate in the top row,
Transition, CRT, Magnifier in the bottom row), an "Intensity" slider across
the bottom and a large bright glare blob over the Ripple/Glow cards. The LCD
fills the lower right of the frame and is seen obliquely (its left edge is
nearer the camera, its bottom edge runs out of the frame at the lower right);
the rest of the frame is a busy desk with boards, cables and LEDs. The camera
did not move between frames; the demo animates, so the card contents differ
from frame to frame.

**All observations in this file are of the unit's installed Oct 18 binary,
NOT of main.** `/usr/local/bin/tailvision` is 5 377 608 bytes, mtime
2026-10-18 01:59 JST, sha256
`fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`; the
service runs it as `/usr/local/bin/tailvision --device /dev/video0` (main PID
704, `NRestarts=0`, active since 2026-10-29 09:58:10 JST: not restarted since
docs/pi-board-check.md). The detector results quoted below say what that old
build did, not what main does.

## Files

* `am62p_01.jpg` .. `am62p_05.jpg`: raw `/shot.jpg` bytes exactly as the
  camera sent them (no re-encode; baseline JPEG with a one-entry Exif block),
  each checked as 4608x2592 (`file`). Taken on 2026-12-14 (UTC), about
  2.5 minutes apart:

  | File | Start UTC | Start JST (12-15) | HTTP | Wall time (curl on unit) | Bytes |
  |---|---|---|---|---|---|
  | `am62p_01.jpg` | 15:13:33 | 00:13:33 | 200 `image/jpeg` | 8.8 s (6.4 s) | 857 597 |
  | `am62p_02.jpg` | 15:16:03 | 00:16:03 | 200 `image/jpeg` | 8.4 s (6.1 s) | 871 442 |
  | `am62p_03.jpg` | 15:18:36 | 00:18:36 | 200 `image/jpeg` | 9.8 s (7.2 s) | 879 792 |
  | `am62p_04.jpg` | 15:21:03 | 00:21:03 | 200 `image/jpeg` | 9.5 s (6.3 s) | 885 437 |
  | `am62p_05.jpg` | 15:24:03 | 00:24:03 | 200 `image/jpeg` | 9.1 s (6.9 s) | 913 179 |

* `am62p_baseline_debug.jpg`: `/debug.jpg` of the unmodified Oct 18 detector,
  fetched 15:24:12 UTC (00:24:12 JST) in 61.4 s (59.3 s on the unit), HTTP
  200, 946 783 bytes, 4608x2592, scaled down to 1152x648 (Lanczos3, JPEG
  quality 85). The debug image is the lens-corrected frame, so its edges are
  slightly curved. What it draws:
  * **one thin yellow outline, numbered 1** (a yellow digit on a black plate
    in the middle of the LCD): it follows the LCD's lit area, i.e. this is the
    whole AM62P LCD, not a card. Its bottom edge slopes down to the right and
    leaves the frame before the LCD's bottom-right corner, so that corner is
    below the frame. No second yellow outline is drawn.
  * **a thin green quad with red corner dots, the default pick**: a false quad
    over the desk, cables and LCD covering most of the frame. Read off the
    1152x648 image (x4 for full size): big red dot (TL) at about (225,2), then
    (1130,201), (988,645), (86,573), i.e. roughly (900,8), (4520,804),
    (3952,2580), (344,2292) at full size; by the shoelace formula on those
    eye-read dots about 64 % of the frame.
* `am62p_rig.json`: not yet; the hand-measured corners come with the next item.

The frames were fetched over HTTP from the unit itself: `ssh
pi@tailvision-am62p -- curl …` against the unit's own tailnet address (on the
tailnet interface `/shot.jpg`, `/debug.jpg` and `/mcp` answered without a
Bearer key; via `127.0.0.1` they answer 401). The host running the task cannot
resolve the name `tailvision-am62p`, and only ssh to the unit is forwarded to
it. The bytes are therefore the camera's, streamed over ssh unchanged. MCP
calls were JSON-RPC (`initialize`, `notifications/initialized`, `tools/call`)
sent the same way. Images returned by the MCP calls were kept in `$TMPDIR` only
and are not committed; their sizes are in the log. Nothing was installed,
restarted or written on the unit; no tap/swipe/type/press_key or
calibrate_camera was sent, and the AM62P board was not touched.

## Unit, binary and lens information

* Unit: `Raspberry Pi Zero W Rev 1.1` (`/proc/device-tree/model`);
  `/var/lib/tailvision/config.json` exists (not read: it holds the access
  key); `/etc/default/tailvision` does not exist.
* MCP `serverInfo`: `{"name": "tailvision", "version": "0.1.0"}`, protocol
  `2025-03-26`.
* Version text in every screenshot reply: `from a 4608x2592 CSI? frame
  corrected for the Camera Module 3 Wide lens`. `CSI?` is the FourCC
  `CSI ` (trailing space printed as `?`, see `src/capture.rs`), the CSI
  module path. `/shot.jpg` is the raw frame; `/debug.jpg` and capture_debug
  are the lens-corrected frame.
* `list_formats`: `0 : imx708_wide [4608x2592 10-bit RGGB]
  (/base/soc/i2c0mux/i2c@1/imx708@1a)`; modes `SRGGB10_CSI2P` 1536x864
  (120.13 fps, crop (768,432)/3072x1728), 2304x1296 (56.03 fps, crop
  (0,0)/4608x2592), 4608x2592 (14.35 fps, crop (0,0)/4608x2592).
* Lens: the replies only say `corrected for the Camera Module 3 Wide lens`;
  no lambda is shown over MCP and no `--lens-lambda` is on the command line,
  and no `calibrate_camera` was run (it would change the unit's state). So
  the profile is `IMX708_WIDE`; whether config.json holds a measured
  `lens_lambda` is not known. All corners in the replies are in
  lens-corrected-frame pixels, not in raw `/shot.jpg` pixels.

## Capture log

Start times are taken on the task host just before each call; durations are
wall time on the task host, including about 2 s of ssh setup. JST = UTC+9
(so the JST times are on 2026-12-15). Every call returned on the first try
with HTTP 200; no busy/timeout retry was needed (the error replies below are
JSON-RPC errors from the tool, not busy/timeouts, and were not retried).

| # | Start UTC | Start JST | Call | Duration | Result | Reply text |
|---|---|---|---|---|---|---|
| 1 | 15:13:33 | 00:13:33 | GET /shot.jpg → `am62p_01.jpg` | 8.8 s | HTTP 200, 857 597 B, 4608x2592 | – |
| 2 | 15:13:41 | 00:13:41 | list_formats | 2.2 s | ok | modes above |
| 3 | 15:13:44 | 00:13:44 | take_screenshot screen=2 (**A**) | 16.2 s | JSON-RPC error -32603 | `screen 2 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` |
| 4 | 15:14:00 | 00:14:00 | take_screenshot (no screen/region) | 48.4 s | ok, 4062x2420, 717 372 B JPEG | `screen 4062x2420 from a 4608x2592 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(461,86) TR=(4512,182) BR=(4454,2582) BL=(394,2506); fills 82% of the frame; 717372 bytes JPEG` |
| 5 | 15:16:03 | 00:16:03 | GET /shot.jpg → `am62p_02.jpg` | 8.4 s | HTTP 200, 871 442 B, 4608x2592 | – |
| 6 | 15:16:12 | 00:16:12 | take_screenshot screen=2 (**B**) | 17.6 s | JSON-RPC error -32603 | `screen 2 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` |
| 7 | 15:16:29 | 00:16:29 | take_screenshot screen=1 | 26.9 s | ok, 2307x1633, 240 207 B JPEG | `screen 2307x1633 from a 4608x2592 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(1681,1108) TR=(3797,1105) BR=(3770,2737) BL=(1546,2123); fills 24% of the frame; 240207 bytes JPEG; screen 1 of 1 in view (numbered from the left)` |
| 8 | 15:18:36 | 00:18:36 | GET /shot.jpg → `am62p_03.jpg` | 9.8 s | HTTP 200, 879 792 B, 4608x2592 | – |
| 9 | 15:18:46 | 00:18:46 | take_screenshot screen=2 (**C**) | 15.9 s | JSON-RPC error -32603 | `screen 2 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` |
| 10 | 15:19:02 | 00:19:02 | take_screenshot region=[1300,950,4050,2592] (1) | 31.1 s | ok, 2310x1637, 246 414 B JPEG | `screen 2310x1637 from a 4608x2592 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(1682,1111) TR=(3801,1110) BR=(3773,2747) BL=(1548,2127); fills 24% of the frame; 246414 bytes JPEG` |
| 11 | 15:21:03 | 00:21:03 | GET /shot.jpg → `am62p_04.jpg` | 9.5 s | HTTP 200, 885 437 B, 4608x2592 | – |
| 12 | 15:21:12 | 00:21:12 | take_screenshot screen=2 (**D**) | 16.4 s | JSON-RPC error -32603 | `screen 2 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` |
| 13 | 15:21:29 | 00:21:29 | capture_debug | 63.7 s | ok, 4608x2592, 909 554 B JPEG | `screen 4608x2592 from a 4608x2592 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(442,96) TR=(4598,182) BR=(4570,2582) BL=(384,2515); fills 84% of the frame; 909554 bytes JPEG` |
| 14 | 15:24:03 | 00:24:03 | GET /shot.jpg → `am62p_05.jpg` | 9.1 s | HTTP 200, 913 179 B, 4608x2592 | – |
| 15 | 15:24:12 | 00:24:12 | GET /debug.jpg → `am62p_baseline_debug.jpg` (scaled) | 61.4 s | HTTP 200, 946 783 B, 4608x2592 | – (see Files) |
| 16 | 15:25:13 | 00:25:13 | take_screenshot screen=2 (**E**) | 16.4 s | JSON-RPC error -32603 | `screen 2 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` |
| 17 | 15:25:29 | 00:25:29 | take_screenshot region=[1300,950,4050,2592] (2) | 29.5 s | ok, 2309x1638, 222 093 B JPEG | `screen 2309x1638 from a 4608x2592 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(1682,1111) TR=(3807,1110) BR=(3771,2748) BL=(1547,2127); fills 24% of the frame; 222093 bytes JPEG` |

The capture_debug image (#13, not committed) draws the same single yellow
outline numbered 1 around the LCD as `/debug.jpg`, and its green pick is a
near-full-frame quad (corner dots close to the four frame corners, 84 %).

Pairing each screen=2 call with the nearest raw frame: **A** (15:13:44) ↔
`am62p_01` (15:13:33); **B** (15:16:12) ↔ `am62p_02` (15:16:03); **C**
(15:18:46) ↔ `am62p_03` (15:18:36); **D** (15:21:12) ↔ `am62p_04`
(15:21:03); **E** (15:25:13) ↔ `am62p_05` (15:24:03). The no-argument
screenshot (#4) ↔ `am62p_01`; screen=1 (#7) ↔ `am62p_02`; the region calls
↔ `am62p_03` (#10) and `am62p_05` (#17); capture_debug (#13) ↔ `am62p_04`;
`/debug.jpg` (#15) ↔ `am62p_05`.

Quick reading (Oct 18 binary only, not yet checked against hand-measured
corners, which come with the next item):

* **Screen numbering**: in this session the unit saw exactly one screen every
  time, and `screen=2` failed 5 of 5 with `screen 2 not found: 1 screen(s) in
  view`. The "2 of 2" bright-card answer from docs/pi-board-check.md did not
  occur. So the same rig gives either answer depending on the moment (the demo
  animates), which is the instability itself.
* **Card instead of LCD**: not seen this time. The one screen found (screen=1,
  the yellow "1" in both debug images) is the whole LCD, 24 % fill.
* **False quad with no screen/region**: seen, and larger than in the earlier
  survey: 82 % (#4) and 84 % (#13) over desk and cables, about 64 % in
  `/debug.jpg` (#15), against 51 % in docs/pi-board-check.md. The default
  pick is not the one numbered screen.
* **Out-of-frame corner**: seen. Every whole-LCD answer (#7, #10, #17) has
  BR y = 2737..2748, below the 2592-line frame (the earlier survey had
  BR=(3764,2836)). The LCD's bottom-right really is cut off by the frame
  edge (visible in the raw frames), so whether an extrapolated corner is
  wrong is for the next item to decide against the measured truth.
* Corner values of the LCD agree within about 10 px between calls.

## Corner order and convention

(to be written by the next item, am62p-truth)

## How the corners were found

(to be written by the next item, am62p-truth)

## Scoring detection on these fixtures

(to be written by the next item, am62p-check)
