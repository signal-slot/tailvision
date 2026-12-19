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
* `am62p_rig.json`: the hand-measured corners of the LCD's active area in
  all five frames (see "Corner order and convention" and below), in the
  schema of `tv02_rig.json`.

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

## Lens (for the json)

Read from `src/main.rs`, `src/lens.rs` and `src/libcamera.rs`. The unit's
camera is `imx708_wide` (list_formats above), so `lens::for_model` gives
`lens::IMX708_WIDE` ("Camera Module 3 Wide", sensor 4608x2592, f = 2.75 mm /
1.4 um = 1964.3 px, default lambda -0.0365). That matches the replies'
`corrected for the Camera Module 3 Wide lens`. The json has:

* `profile`: `IMX708_WIDE`.
* `lambda`: `null` (the default -0.0365). The service runs without
  `--lens-lambda`, no calibrate_camera was run in this session, and the
  replies do not print lambda. Whether `config.json` holds a measured
  `lens_lambda` is unknown, because it was not read (it holds the access key).
  No measured value is recorded, so the default is used, as in tv02.
* `crop`: `null`. The CSI path (`src/libcamera.rs`) takes the crop from
  rpicam-still's `ScalerCrop` metadata. For the 4608x2592 mode, list_formats
  reports crop (0,0)/4608x2592, which is the whole sensor. For that crop,
  `Profile::at` gives the same lens as for no crop (centre 2304,1296, scale
  1), so `null` is exact. It is also the only value `load_truth` in
  `src/screen/rig_tests.rs` accepts.

The corners in the json are in RAW frame pixels (the JPEG as stored, before
`lens.undistort`). For the scoring item, the same corners in corrected-frame
pixels (`IMX708_WIDE.at(4608, 2592, None).undistort`, lambda -0.0365) are:

| frame | TL | TR | BR | BL |
|---|---|---|---|---|
| `am62p_01` | 1713.9, 1120.3 | 3743.0, 1118.1 | 3754.7, 2724.0 | 1579.9, 2092.6 |
| `am62p_02` | 1714.0, 1120.7 | 3742.4, 1119.0 | 3753.2, 2723.5 | 1580.2, 2092.6 |
| `am62p_03` | 1713.9, 1120.5 | 3741.3, 1119.7 | 3752.3, 2727.1 | 1581.5, 2088.7 |
| `am62p_04` | 1713.8, 1120.5 | 3741.7, 1119.8 | 3752.2, 2722.7 | 1581.3, 2092.3 |
| `am62p_05` | 1715.1, 1121.2 | 3739.1, 1120.0 | 3749.6, 2717.0 | 1581.3, 2092.7 |

## Corner order and convention

`raw` = [TL, TR, BR, BL] in image terms: clockwise on screen (y down),
starting at the corner with the smallest x+y (what `Quad::ordered` does), as
in `tv02_rig.md`. Coordinates follow the same convention: x is the column
index of a pixel centre, so pixel centres have integer x.

Panels:

* `lcd` (every frame): the ACTIVE AREA of the AM62P LCD, the lit part of the
  glass. The app's dark-navy background is lit right up to the edge. Outside
  it is the black bezel (about 5-25 of 255 against 25-150 inside, depending
  on the side). An edge is the steepest point of the lit -> bezel step, i.e.
  about the 50 % point of the blurred step. The edges are soft: the left side
  is out of focus (step about 30 px wide) and the right side about 6 px wide.
  The case and its 3D-printed rim outside the bezel are not part of the panel.
* No other panel. The frame shows no other lit screen: the monitor at the
  top right is off and the boards on the left show only LEDs. So each frame
  has exactly one panel.
* **BR is outside the frame.** The bottom edge of the LCD runs out of the
  frame bottom at about x = 3200-3250 (raw). The right edge reaches y = 2591 at
  about x = 3771. The corner, found by intersecting the two fitted lines, is
  at about (3768, 2738) raw, about 146 px below the frame. Its uncertainty is
  20 px (see below), against 2.5-4 px for the visible corners.

**Known distractor, NOT a panel:** the bright "Pixelate" card (blue rounded
rectangle with "Slint" and pixelated dots, right half of the top row of
cards). It is the "screen 2 of 2" of docs/pi-board-check.md. It is LCD
content and animates (in `am62p_05` the pixelation is coarse). Its rough raw
quad, picked by eye on `am62p_01` (about +-15 px, not fitted):
TL (2860,1375), TR (3688,1410), BR (3688,1855), BL (2850,1765). The other
five cards are similar rounded rectangles. The "Glow" card (top middle) has a
bright cyan outline. Other things on the LCD that might confuse a detector:
the large white glare blob over Ripple/Glow (about raw x 1760-2340,
y 1160-1840, a reflection), a dark reflection of the camera's surroundings in
the right half, and the translucent "Intensity" slider bar across the bottom.

## How the corners were found

Scripts were kept outside the repository (python3 + numpy + Pillow in
`$TMPDIR`) and are not committed. The method is that of `tv02_rig.md`
("FRDM re-measurement"). Each frame was measured separately, on the raw
JPEG, with luminance = mean of R, G and B:

1. A rough quad was picked by eye on 2-3x enlarged, contrast-stretched crops
   (1-99 % percentile stretch, gamma 0.6), checked against column/row
   profiles across each edge: TL (1684,1112), TR (3789,1113), BR (3770,2750,
   off frame), BL (1550,2135). The same start was used for all five frames.
2. For each side, profiles perpendicular to it were sampled: 150 per side
   length, evenly spaced, each averaged over 5 px along the side, bilinear,
   0.25 px step, Gaussian sigma 1.5 px. The sample points lie on the straight
   line in undistorted coordinates, mapped back to raw. In each profile the
   strongest rising gradient going inward (bezel -> lit) was taken, refined
   to sub-pixel with a parabola. The search window was +-45 px around the
   rough line, then +-12 and +-8 px around the previous fit (three passes).
   Profiles that would leave the frame were dropped.
3. Excluded stretches of a side, where LCD text lies within a few px of the
   edge and its rising flank beats the edge: on the bottom side the
   "Transition", "CRT" and "Magnifier" labels (fractions 0.27-0.46,
   0.70-0.77 and 0.92-1.0 from BR to BL). So the bottom side's points come
   from x = 1730-2770 only. The stretch from 2800 to the frame edge runs
   along the "Magnifier" label and the frame bottom, and gives no usable
   points. 3 % is cut at each
   end of the other sides, and 5 % at the BL end of the bottom side. The
   glare blob is 50 px or more inside the top and left edges, so it lies
   outside the final windows and nothing had to be cut for it.
4. The edge points were mapped to undistorted normalised camera coordinates
   with the `src/lens.rs` model (IMX708_WIDE at 4608x2592: f = 1964.3 px,
   centre 2304,1296, lambda -0.0365). A straight line was fitted there by
   total least squares with iterative trimming at 2.5 robust sigma.
   Neighbouring lines were intersected and the corners mapped back to raw
   pixels. For BR this intersection is an extrapolation.
5. The lines and points were drawn back on 2-3x crops of every corner and
   along the bottom edge (frames 01, 03, 05), and all five frames were
   checked as overviews. The lines lie on the lit -> bezel step. The bottom
   line runs just under the "Transition" and "Magnifier" labels, as it must.
   An earlier pass with a +-30 px first window locked onto noise below the
   true bottom edge (about 30 px low at x = 2200). The crops showed it, and
   it was fixed by the better rough line and the wider first window above.

### Corners (raw px)

| frame | TL | TR | BR (off frame) | BL |
|---|---|---|---|---|
| `am62p_01` | 1685.1, 1111.7 | 3787.1, 1112.6 | 3770.2, 2739.3 | 1550.7, 2124.8 |
| `am62p_02` | 1685.3, 1112.2 | 3786.5, 1113.6 | 3768.8, 2738.9 | 1551.0, 2124.8 |
| `am62p_03` | 1685.2, 1112.0 | 3785.4, 1114.3 | 3767.8, 2742.4 | 1552.3, 2120.8 |
| `am62p_04` | 1685.0, 1112.0 | 3785.8, 1114.4 | 3767.9, 2738.1 | 1552.1, 2124.5 |
| `am62p_05` | 1686.4, 1112.7 | 3783.2, 1114.6 | 3765.6, 2732.7 | 1552.1, 2124.9 |

### Line residuals

Perpendicular residuals of the edge points from the fitted line, in
undistorted pixels (normalised coordinates x 1964.3, about raw px here).
Format: points used, RMS / max. No point was trimmed as an outlier in the
final pass.

| frame | top (TL-TR) | right (TR-BR) | bottom (BR-BL, in-frame part) | left (BL-TL) |
|---|---|---|---|---|
| `am62p_01` | 112, 0.89 / 2.04 | 101, 1.07 / 2.89 | 43, 0.85 / 1.73 | 98, 1.04 / 1.98 |
| `am62p_02` | 107, 1.03 / 1.99 | 106, 1.10 / 2.80 | 42, 1.02 / 2.07 | 102, 0.85 / 1.99 |
| `am62p_03` | 114, 0.96 / 1.99 | 95, 1.08 / 2.54 | 43, 0.87 / 1.74 | 108, 0.94 / 2.02 |
| `am62p_04` | 112, 1.01 / 2.19 | 99, 1.12 / 2.41 | 46, 0.89 / 2.02 | 109, 0.98 / 1.99 |
| `am62p_05` | 112, 0.90 / 1.99 | 100, 1.10 / 2.65 | 49, 0.79 / 1.56 | 118, 0.90 / 2.04 |

The residuals (about 1 px RMS) are larger than on tv02 (0.2-0.4 px). The
frame is 4x the pixels, JPEG noise sits on a dim edge, and the defocused
left side gives a wide step.

### Sensitivity (frame 01)

| variation | TL | TR | BR | BL |
|---|---|---|---|---|
| as measured | 1685.1, 1111.7 | 3787.1, 1112.6 | 3770.2, 2739.3 | 1550.7, 2124.8 |
| lambda -0.025 | 1684.7, 1111.4 | 3790.1, 1112.4 | 3771.7, 2745.0 | 1550.1, 2126.9 |
| lambda -0.048 | 1684.8, 1112.4 | 3786.0, 1113.3 | 3768.2, 2730.6 | 1551.7, 2124.1 |
| lambda 0 (no correction) | 1683.8, 1110.6 | 3793.2, 1111.1 | 3779.4, 2764.0 | 1549.4, 2128.6 |
| bottom: left half of in-frame part only | 1684.7, 1111.7 | 3787.5, 1112.6 | 3771.1, 2708.3 | 1550.4, 2130.3 |
| bottom: right part only | 1684.4, 1111.7 | 3787.3, 1112.6 | 3770.6, 2727.4 | 1550.0, 2136.4 |
| right: upper half only | 1684.9, 1111.7 | 3791.5, 1113.0 | 3760.1, 2735.1 | 1550.8, 2125.6 |
| right: lower half only | 1685.0, 1111.9 | 3784.6, 1112.5 | 3771.5, 2739.1 | 1550.8, 2125.0 |
| 100 profiles, 8 % end trim | 1683.8, 1111.5 | 3786.8, 1113.6 | 3770.5, 2736.9 | 1551.8, 2125.9 |
| 200 profiles, 15 % end trim | 1683.4, 1111.2 | 3785.4, 1113.2 | 3771.2, 2738.5 | 1552.2, 2125.2 |
| smoothing sigma 1.0 px | 1684.6, 1112.0 | 3788.2, 1112.8 | 3769.5, 2738.7 | 1551.3, 2125.3 |

The half-side fits differ by a few px, so the right and bottom edges are
slightly curved even after correction. That points to a lambda that is not
exactly right for this lens (the default is not a measurement), or to a
slight bow in the panel. The visible corners barely notice it. The
extrapolated BR does: its y moves by about 30 px between the half-side fits
of the bottom edge and by about 15 px over lambda +-30 %.

### Uncertainty

`uncertainty_px` = [TL 2.5, TR 4, BR 20, BL 4] in every frame.

* TL 2.5: both sides through it are long and well fitted. The spread over
  the variations is under 2 px. The rest covers which point of the soft
  step counts as the edge.
* TR 4: the right edge's half-fits differ by 7 px at TR, and a faint halo
  2-5 px outside the step makes the boundary less sharp than on the left.
* BL 4: the left edge is defocused, and the bottom edge is fitted only from
  x = 1730-2770, with labels cut out. The variations move BL by up to
  about 6 px in y (most by under 2 px).
* BR 20, EXTRAPOLATED, not seen: about 146 px below the frame. The bottom
  line is extrapolated about 1000 px past its last measured point
  (x = 2770) and the right line about 150 px. The half-side fits and the lambda variations move
  it by up to 30 px in y and 10 px in x. The cross-frame spread is 9.7 px in
  y. 20 px covers most of that.

`load_truth` keeps the largest of the four values per panel, so as
`rig_tests.rs` stands, the panel's tolerance would be 20 px. A scorer that
wants to judge the three visible corners at their own tolerance needs
per-corner uncertainty or to skip BR. That is for the plan that owns
`src/screen*`.

## Cross-frame agreement

Largest deviation of any corner from its five-frame mean (x, y in px):
TL 1.0, 0.6; TR 2.4, 1.3; BR 2.5, 5.6; BL 0.9, 3.2. TL, BL and the
in-frame edges agree to about 1-3 px. Frame 05's right edge is about
2-4 px further left than in frames 01-03. That is visible directly in the
row profiles (at y = 1200 the step is at about x = 3791 in frame 01 and
about 3788 in frame 05), so it is in the image, not in the fit. It may be a
small shift of the LCD or the camera between 15:13 and 15:24, or the
animation changing the light near the edge. The BR spread (2732.7-2742.4 in
y) is within its 20 px uncertainty. No frame needed a different procedure.

## Scoring detection on these fixtures

The scoring is not done here. Running the main-tip detector on these frames
and comparing its quads with `am62p_rig.json` (screen numbering, the card
pick, the large default quad, the out-of-frame BR) is the job of
`docs/am62p-rig-check.md`, written by the later item am62p-check.
Remember that the detector works in corrected-frame pixels: map the json
corners with `IMX708_WIDE.at(4608, 2592, None).undistort` (the table under
"Lens (for the json)"), or map the detections back with `distort`. A
committed rig test on these fixtures, like the tv02 tests in
`src/screen/rig_tests.rs`, belongs to the plan that owns `src/screen*`. That
module's `load_truth` reads `tv02_rig.json` by a fixed name, so loading this
file needs a path argument or a second loader there. The json has only the
fields `load_truth` reads.
