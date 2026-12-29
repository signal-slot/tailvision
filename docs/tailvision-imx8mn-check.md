# tailvision-imx8mn: first look through the camera (observation only)

Date: 2026-12-29, 05:10–05:30 UTC. Unit: tailvision-imx8mn (LicheeRV Nano W, SG2002, Camera Module 3 Wide),
running the SD image built from main on 2026-12-27. Repository commit of this note's tools and reader:
`613a7618f589` (main tip when the item started). Plan #620, item imx8mn-look.

**Only observation ran on this unit.** Nothing was installed, configured, calibrated, recorded or
touched, and no input was sent: no `calibrate_camera`, no `tap`, `swipe`, `type_text` or `press_key`,
no `record`, no ssh, no restart, no `manual_corners` (it pins corners on the unit), no `/api/*` call.
The unit's access key was not read, printed or copied. The i.MX 8M Nano EVK and its power, serial and
KVM resources were not used; neither were tailvision-01, tailvision-02, tailvision-am62p or
rt1170-01-tailvision.

What ran, and from where:

| What | From | Count |
|---|---|---|
| MCP `capture_debug` | the leased unit's MCP server, called from the task machine | 2 |
| MCP `list_formats` | same | 3 (1 for step 2, 2 as "is it still up" probes after dropped calls) |
| MCP `take_screenshot` | same | 15 (6 answered with an image, 6 with an error, 3 lost their transport) |
| `GET /` | `curl` on the task machine, by the unit's tailnet name and tailnet address from the lease's resource description | 2 |
| `GET /shot.jpg` | same | 7 (2 probes cut off by a 15 s limit, 5 complete frames) |
| `measure_frames_in_env_dir` | host (task machine), on the 5 frames | 1 |

The tailnet name and address are the ones the lease's resource description gives; they are not
repeated in this note. "Time" below is wall time on the task machine from just before the call was
sent to when its reply was stored (it includes the forwarding to the unit). For calls that answered
with an error there is no stored reply, so only an upper bound is given: the time until the next
call was sent.

Stills are in `docs/tailvision-imx8mn-check/`. They are the JPEG files exactly as the MCP replies
delivered them (all under 2 MB, all committed):

| File | From | Pixels | Bytes | sha256 |
|---|---|---|---|---|
| `debug.jpg` | step 1, `capture_debug` | 2304×1296 | 768914 | `98d06a9bc254feecd7d850e330516aa003f12b7e976c99fc0cc9ae33da252aa9` |
| `raw.jpg` | step 1, `capture_debug raw=true` | 2304×1296 | 764217 | `a9a83e9d8ecf1105699df0dfaac214ceda1b40f1a9975e750c780cd8d2ea478f` |
| `screenshot-auto.jpg` | step 3, `take_screenshot` | 662×779 | 158502 | `425c12613a394e8bba84ed1188118ee1560e130edf14cce4745e332f85e5719d` |
| `screen-1-of-2.jpg` | step 3, `screen=1` (2nd try) | 125×86 | 4520 | `11b1d544882d57391e1270eb5a4a0d83d821dbc8405e56bfa99ab851ac3ccaca` |
| `screen-2-of-2.jpg` | step 3, `screen=2` (4th try) | 96×85 | 3710 | `93cf85b150b044f83690ae13ab5fb1ba6b0bedbd6fd144be6a78b8722033c976` |
| `screenshot-auto-2.jpg` | step 4, `take_screenshot output_width=800` | 800×535 | 217115 | `05602cf00fcb6399d66bcf0f9594e6bdeda5e8ccfd46994e9f10c93f1b3ac976` |
| `screenshot-region.jpg` | step 4, `region=[470,350,1310,1120]` | 742×739 | 119079 | `86e44f21f246274a5ad8e6b161bf68998a00925b0048b4c8c1eb8697b6171622` |
| `screenshot-region-rot90.jpg` | step 4, `region=[440,340,1310,1120] rotation_degrees=90` | 775×604 | 119128 | `3a9ca6c78b5fb067da37066e759077f179cf2b06910546781be71e709338f348` |

## What the camera sees

The camera looks down at a desk from above and to the side. In the 2304×1296 frame:

* **A round display** (a circular lit panel in a round black bezel) left of the middle of the frame,
  about 18% of the frame. It showed a DJ-deck style UI the whole time: the labels `DECK`,
  `BEAT SYNC` and `MASTER` around the rim, a large `97.00` with `0.00%` next to it, a countdown
  `-00:49`, a white and blue waveform across the middle with a red needle, a beat bar marked
  `-4 0 4 8 12 16`, and a small album-art picture. The picture did not change between 05:10 and
  05:30 (the countdown stayed at `-00:49`).
* **A small black key pad with lit keys** (a stream-deck style pad, six keys with play, pause,
  skip and arrow symbols) in the top-left corner, partly behind cables.
* Cables, a wooden desk, and a floor with a chair and strong window light on the right.

No rectangular LCD and no board that can be recognised as the i.MX 8M Nano EVK is in the frame.
Whether the round display is driven by the EVK cannot be told from the pictures; it is the only
large lit display the camera sees, so it is treated as "the EVK panel" below.

## 1. capture_debug

| Call | Time | Reply |
|---|---|---|
| `capture_debug` (no arguments) | reply stored 05:10:47 UTC; the start was not stamped, so no elapsed time | `screen 2304x1296 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(416.4,343.0) TR=(1050.3,381.4) BR=(718.8,1086.2) BL=(193.5,906.4); fills 13% of the frame (the screen is small in the frame: move the camera closer or zoom); 768914 bytes JPEG; screen 1: TL=(351.3,283.6) TR=(423.4,228.8) BR=(467.1,279.2) BL=(399.8,335.0)` |
| `capture_debug raw=true` | 05:10:59.9 → 05:12:08.2 UTC, **68.3 s** | `screen 2304x1296 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(416.5,343.6) TR=(1051.3,379.5) BR=(718.2,1085.4) BL=(192.8,906.3); fills 13% of the frame (the screen is small in the frame: move the camera closer or zoom); 764217 bytes JPEG; 2 screens in view, outlined in yellow and numbered from the left: pass screen=N to take_screenshot for one of them; screen 1: TL=(352.4,282.9) TR=(423.1,229.1) BR=(462.2,273.8) BL=(394.5,328.6); screen 2: TL=(476.4,205.6) TR=(537.7,161.8) BR=(568.5,199.5) BL=(509.4,244.4)` |

Both stills are the lens-corrected frame with the outlines drawn on (`raw=true` made no visible
difference to `capture_debug`: `raw.jpg` also carries the green outline and the yellow numbers).

* The **green outline** (what `take_screenshot` would use) is wrong in both: its right side runs
  along the bright waveform through the middle of the round display, and its left side lies on the
  cables and the desk left of the display. It covers the left half of the display plus desk.
* The **yellow "screens"** are keys of the key pad: one in `debug.jpg`, two in `raw.jpg`. The round
  display is never one of them.

## 2. list_formats

Called 05:12:18 UTC, answered in under 3.5 s. Reply, verbatim:

```
Available cameras
-----------------
0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)
    Modes: 'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]
```

One camera, the IMX708 wide, with one mode: 2304×1296, the full sensor binned 2×2. The same reply
came back at 05:18:23 and 05:20:43 UTC.

## 3. take_screenshot with no region, then per screen

| # | Call | Start (UTC) | Time | Reply (verbatim) | What it showed |
|---|---|---|---|---|---|
| 1 | `take_screenshot` | 05:12:21.4 | **16.2 s** | `screen 662x779 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(390.5,341.7) TR=(1051.0,381.2) BR=(716.6,1084.3) BL=(161.6,896.2); fills 14% of the frame (the screen is small in the frame: move the camera closer or zoom); 158502 bytes JPEG` | `screenshot-auto.jpg`: the left half of the round display (`DECK`, the album art, `97`, half the waveform), with bezel, cables and desk on the left. Wrong area. |
| 2 | `screen=1` | 05:12:40.6 | < 9.9 s | error: `no screen-like quadrilateral found; add light, put something bright on the screens, or pass manual_corners` | nothing |
| 3 | `screen=2` | 05:12:50.5 | < 11.4 s | error: `screen 2 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` | nothing |
| 4 | `screen=1` | 05:13:01.9 | **11.3 s** | `screen 125x86 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(336.4,264.7) TR=(429.7,197.8) BR=(482.7,258.1) BL=(384.9,336.0); fills 0% of the frame (the screen is small in the frame: move the camera closer or zoom); 4520 bytes JPEG; screen 1 of 2 in view (numbered from the left)` | `screen-1-of-2.jpg`: one key of the key pad (an up arrow) |
| 5 | `screen=2` | 05:13:14.7 | < 12.5 s | error: `screen 2 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` | nothing |
| 6 | `screen=2` | 05:13:27.1 | < 12.6 s | error: `no screen-like quadrilateral found; add light, put something bright on the screens, or pass manual_corners` | nothing |
| 7 | `screen=2` | 05:13:39.7 | **10.0 s** | `screen 96x85 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(338.6,264.6) TR=(415.8,206.7) BR=(466.4,268.8) BL=(392.6,330.4); fills 0% of the frame (the screen is small in the frame: move the camera closer or zoom); 3710 bytes JPEG; screen 2 of 2 in view (numbered from the left)` | `screen-2-of-2.jpg`: the same up-arrow key as in row 4, now numbered 2 |
| 8 | `screen=3` | 05:13:52.0 | < 10.3 s | error: `no screen-like quadrilateral found; add light, put something bright on the screens, or pass manual_corners` | nothing |
| 9 | `screen=3` | 05:14:02.3 | not measured | error: `screen 3 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` | nothing |

The screen count is **not stable**: with the camera and the scene unchanged, M was 0, 1 or 2 from
one call to the next (rows 2–9, and 1 against 2 in the two `capture_debug` replies). The largest M
seen was 2. The same key was "screen 1 of 2" in row 4 and "screen 2 of 2" in row 7, so the numbers
do not stay on the same object either. Every numbered screen was a key of the key pad; `screen=N`
never returned the round display.

## 4. Where the panel is, its rotation, and take_screenshot with a region

Coordinates are pixels of the 2304×1296 `capture_debug` frame (lens-corrected), origin top-left,
the system `region=[x0,y0,x1,y1]` and `manual_corners` use (the tool schema: "A rough box
[x0, y0, x1, y1] around the wanted screen, in pixels of the capture_debug frame"; `detect_in` in
`src/screen.rs` clamps the box to the frame and detects inside it). Read off `raw.jpg` by eye,
good to about ±15 px:

| | x0 | y0 | x1 | y1 |
|---|---|---|---|---|
| lit round panel (active area), bounding box | 500 | 380 | 1280 | 1090 |
| black bezel, outer bounding box | 363 | 288 | 1382 | 1227 |

The panel's centre is near (890, 735). It is a circle seen at an angle, so it is a slightly
flattened ellipse in the frame, about 780 px wide and 710 px high: about 18% of the frame.

**Rotation.** The UI's text runs from the lower left to the upper right at about 70° above the
frame's horizontal (`-00:49`, `BEAT SYNC`, `MASTER`), so the content is turned about 70°
counter-clockwise in the frame. `rotation_degrees=90` is the nearest setting and makes the text
readable left to right; about 20° of clockwise tilt stays (see `screenshot-region-rot90.jpg`).
None of 0, 180 or 270 is right.

Calls with a region:

| # | Call | Start (UTC) | Time | Reply (verbatim) | What it showed |
|---|---|---|---|---|---|
| 10–12 | `region=[330,260,1410,1250]` (a box around the whole bezel), three times | about 05:14:15, 05:16:18.6, 05:18:39.4 | no reply; each was given up after about 124 s | `MCP server "tailvision-imx8mn" transport dropped mid-call; response for tool "take_screenshot" was lost` | nothing. After each drop the client reconnected by itself and `list_formats` answered at once, so the unit stayed up. Whether the unit was still computing or the forwarding cut the call at about two minutes cannot be told from outside. |
| 13 | `take_screenshot output_width=800` (no region, to see that plain calls still work) | 05:20:53.4 | **43.2 s** | `screen 800x535 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(739.2,6.0) TR=(2252.5,27.4) BR=(2244.9,1262.9) BL=(148.3,1278.4); fills 76% of the frame; 217115 bytes JPEG` | `screenshot-auto-2.jpg`: almost the whole camera frame (desk, floor, chair, the round display at the left), warped. Wrong area, and a different wrong area than row 1. |
| 14 | `region=[470,350,1310,1120]` (a box a little larger than the lit panel) | 05:21:39.4 | **21.4 s** | `screen 742x739 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(566.2,364.0) TR=(1308.2,350.0) BR=(1308.2,1083.2) BL=(585.5,1102.5); fills 18% of the frame; 119079 bytes JPEG` | `screenshot-region.jpg`: the round display, nearly all of it. About 70 px of its left edge is cut off (the quad starts at x≈566, the panel at x≈500) and a strip of bezel and floor is added on the right. Text reads bottom to top. Usable. |
| 15 | `region=[440,340,1310,1120] rotation_degrees=90` | 05:22:05.7 | **18.1 s** | `screen 775x604 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(793.5,340.0) TR=(1308.2,340.0) BR=(1308.2,1114.6) BL=(707.3,1049.3); fills 14% of the frame (the screen is small in the frame: move the camera closer or zoom); 119128 bytes JPEG` | `screenshot-region-rot90.jpg`: text upright and readable (`-00:49`, `BEAT SYNC`, `MASTER`, `97.00`, `0.00%`), but only the right two thirds of the display: a box 30 px wider on the left gave a quad whose left side moved 200 px to the right. |

Comparison with automatic detection (step 3): without a region the chosen outline was the left
half of the display plus desk (13–14% fill) and, once, nearly the whole frame (76%). With a region
a little larger than the lit panel the result is on the display, but its corners are two corners of
the box itself (the right side sits exactly on x1=1308.2, the region's edge after clamping) and the
other two move by hundreds of pixels for a 30 px change of the box. A round panel has no four
corners to find, so every quad here is an approximation; the region only keeps it near the display.

## 5. λ measurement

**The frames could be fetched; no λ could be measured from them.**

Fetching. From the task machine the short host name does not resolve (`curl http://tailvision-imx8mn/shot.jpg`:
`Could not resolve host: tailvision-imx8mn`, no HTTP status). The unit's tailnet name and tailnet
address, both given in the lease's resource description, are reachable from the task machine, and
`GET /shot.jpg` on either answers **HTTP 200 without any key** (README, HTTP endpoints: it is
"any other client", one from neither the tailnet nor the hotspot, that gets 401 on `.jpg` paths
without the access key). No access key was needed, read or sent. Five
frames, `curl -m 120`, 86–124 s from start to start, into `$TMPDIR/lens-frames` (not committed):

| File | Start (UTC) | HTTP | Time | Pixels | Bytes | sha256 |
|---|---|---|---|---|---|---|
| `imx8mn_01.jpg` | 05:23:27 | 200 | 68.7 s | 2304×1296 | 844553 | `56f837644575d1101c3e62d65eb49671b34d490d8980e61a0fbdbd82b5b00ff0` |
| `imx8mn_02.jpg` | 05:25:31 | 200 | 35.6 s | 2304×1296 | 843809 | `aa8eaf11e0f5624ef7289c94f23055762de408b1b0dc1655543e26816632edf6` |
| `imx8mn_03.jpg` | 05:27:01 | 200 | 36.9 s | 2304×1296 | 840248 | `3689548c62686bf2f6b4a2f29dbcc8f0619ce29ee92197bee514c3cdda4b8578` |
| `imx8mn_04.jpg` | 05:28:33 | 200 | 30.8 s | 2304×1296 | 837459 | `447eff93a3e4973b632e40aa7c4f7e3fd374aac0ed5ca2aa1942a1f02be302df` |
| `imx8mn_05.jpg` | 05:29:59 | 200 | 47.0 s | 2304×1296 | 1406667 | `096676f2fcbad6e264f117a7fb16b638cd25e1ad8ab924d92fb76ba4ed0c55c2` |

All are `image/jpeg`, baseline, uncorrected (the barrel distortion is visible at the frame edges)
and without overlay. Two earlier probes at 05:22:41 (15 s limit) also answered 200 and were cut off
before the body ended; they were not kept.

Measuring. On the host, at commit `613a7618f589`:

```
TAILVISION_LENS_FRAMES=$TMPDIR/lens-frames cargo test --release --bin tailvision measure_frames_in_env_dir -- --ignored --nocapture
```

The test ran (`test result: ok. 1 passed`) and printed, for every frame and both starting values,
an error instead of a λ. The message is the same each time; only the RMS differs:

```
start old -0.0365: error: λ 0.1050 is at the edge of the search range [-0.3, 0.1] (11.39 px RMS), so it is the limit of the scan, not a measurement; the lens is outside what can be fitted or the screen edges are not straight (UI, bezel, wrong quad)
```

| Frame | start old -0.0365 | start current -0.02 |
|---|---|---|
| `imx8mn_01.jpg` | error, λ 0.1050 at the edge of the range, 11.39 px RMS | error, λ 0.1050 at the edge, 9.22 px RMS |
| `imx8mn_02.jpg` | error, same, 11.24 px RMS | error, same, 9.15 px RMS |
| `imx8mn_03.jpg` | error, same, 14.05 px RMS | error, same, 9.25 px RMS |
| `imx8mn_04.jpg` | error, same, 8.87 px RMS | error, same, 8.94 px RMS |
| `imx8mn_05.jpg` | error, same, 11.93 px RMS | error, same, 9.12 px RMS |

So there is **no fourth unit's λ**, and nothing to compare with `IMX708_WIDE.lambda = -0.02`
(`src/lens.rs`) or with the units in `docs/lens-lambda.md`. The 0.1050 is the scan's limit, as the
message says, not a lens value, and the RMS figures belong to that limit, not to a fit. The reason
is the scene, not the fetch: the measurement straightens the four edges of a rectangular screen,
and this camera sees a round display. The quad it works from is one of the wrong outlines of
steps 1 and 3 (the log says `single pick is none of 1 outlined screens; taking the best` or
`... none of 2 ...`), whose "edges" are the waveform, cables and the bezel's arc. To get a λ for
this unit it has to look at a rectangular, bright screen that is large in the frame; that means
moving the camera or the target, which this item does not do.

## 6. Setup page over the tailnet

`GET /` at 05:22:41 UTC from the task machine:

| Target | Result |
|---|---|
| the unit's tailnet name | **HTTP 200** |
| the unit's tailnet address | **HTTP 200** |
| the short host name `tailvision-imx8mn` | no status: `Could not resolve host` (05:20:49 UTC) |

Only the status code was read; the body was discarded.

## For the resource description

tailvision-imx8mn, looked through on 2026-12-29 (docs/tailvision-imx8mn-check.md), observation
only. The camera gives one mode, 2304×1296. It sees a **round** display showing a DJ-deck UI, left
of the frame's middle: lit panel about x 500–1280, y 380–1090 in frame coordinates (about 18% of
the frame), bezel about x 363–1382, y 288–1227. No rectangular EVK LCD is in view. The content is
turned about 70° counter-clockwise; pass `rotation_degrees=90` (text then reads upright, tilted
about 20° clockwise). Automatic detection does not find the display: with no arguments it returns
half of it plus desk, or nearly the whole frame. The screen count M changes between calls (0, 1
or 2, at most 2 seen) and every numbered screen is a key of a key pad in the top-left corner, so do
not use `screen=N`. Pass `take_screenshot region=[470,350,1310,1120] rotation_degrees=90`; it
returns the display in about 20 s, but the quad is approximate and may cut one side, so look at
each result. Do not pass a box around the whole bezel (`[330,260,1410,1250]` lost its reply three
times after about two minutes). A plain call takes 10–70 s. USB-cable state: unknown, no reply
showed it and no input was sent. The setup page and `/shot.jpg` answer 200 over the tailnet
without a key. No lens λ could be measured (round panel). `calibrate_camera` was never run on it.

## Handoff to plan #472

Automatic detection picked the wrong area on this unit every time. Description only; no code was
changed and no fix is proposed here.

Stills (all 2304×1296 unless noted, in `docs/tailvision-imx8mn-check/`): `debug.jpg` and `raw.jpg`
(the lens-corrected frame with the outlines), `screenshot-auto.jpg` and `screenshot-auto-2.jpg`
(what plain `take_screenshot` returned), `screen-1-of-2.jpg` and `screen-2-of-2.jpg` (what
`screen=N` returned), `screenshot-region.jpg` and `screenshot-region-rot90.jpg` (with a region).
The five uncorrected `/shot.jpg` frames of step 5 are not committed (not asked for; sha256 above).

| | Expected | Detected |
|---|---|---|
| Area | the round lit panel, bounding box x 500–1280, y 380–1090, centre near (890, 735) | see the rows below |
| Corners, plain call (`debug.jpg`, `raw.jpg`, `screenshot-auto.jpg`) | (500,380) (1280,380) (1280,1090) (500,1090) as a bounding square | TL=(416.4,343.0) TR=(1050.3,381.4) BR=(718.8,1086.2) BL=(193.5,906.4); 13%. And TL=(390.5,341.7) TR=(1051.0,381.2) BR=(716.6,1084.3) BL=(161.6,896.2); 14% |
| Corners, plain call 8 minutes later (`screenshot-auto-2.jpg`) | same | TL=(739.2,6.0) TR=(2252.5,27.4) BR=(2244.9,1262.9) BL=(148.3,1278.4); 76% |
| Fill | about 18% | 13%, 14%, 76% |
| Numbered screens | one, the display | 0, 1 or 2, each a key about 90×70 px (0% fill) near (400,270) and (520,200); never the display |
| With `region=[470,350,1310,1120]` | the bounding square | TL=(566.2,364.0) TR=(1308.2,350.0) BR=(1308.2,1083.2) BL=(585.5,1102.5); 18% |
| With `region=[440,340,1310,1120]` | the bounding square | TL=(793.5,340.0) TR=(1308.2,340.0) BR=(1308.2,1114.6) BL=(707.3,1049.3); 14% |
| With `region=[330,260,1410,1250]` | the bounding square | no reply, three times, each after about 124 s |

What likely confused detection:

* **The panel is round.** There is no quadrilateral to find: no straight sides and no corners. The
  detector still returns four-sided outlines, built from whatever straight things are near.
* **A strong straight line inside the panel.** The white waveform crosses the whole display as a
  bright, nearly straight bar. The plain outline's right side lies on it in `debug.jpg`, `raw.jpg`
  and `screenshot-auto.jpg`.
* **Straight dark cables next to the bezel.** The outline's left and bottom sides follow the cables
  on the desk left of the display.
* **Dark content.** The UI is mostly dark with thin bright elements, so there is no lit rectangle;
  the mirror-like panel also reflects the room (a red reflection at its upper left).
* **Small real rectangles elsewhere.** The lit keys of the key pad are the only true bright
  quadrilaterals in view, so the multi-screen pass numbers them, and loses and finds them again
  from frame to frame (they are about 0.2% of the frame each and partly behind cables).
* **Bright background.** The floor on the right is lit by a window and is brighter than the
  display; the 76% outline is the desk and floor as one bright area.
* **Fill.** At about 18% the display is below the 30–70% the tool's own text asks for.

Three more things #472 may want, none of them about the choice of area:

* The result is not repeatable on a still scene: M was 0, 1, 2 and the plain outline was 13% or
  76% with nothing moving.
* A region around the whole bezel (1080×990 px) never answered within about 124 s, while regions
  of 840×770 and 870×780 px answered in 21 s and 18 s. Only the client side was seen; whether the
  unit was still working is not known.
* With a region, two corners of the result were corners of the region box itself (x = 1308.2,
  the box's right side after clamping), so the box, not the picture, set that side.

## Gate

Nothing under `src/`, `tests/`, `deploy/`, `lichee/` or `web/` changed; the gate confirms it.
Run on the task machine at `613a7618f589` plus this note:

| Command | Result |
|---|---|
| `cargo fmt --check` | PASS (exit 0) |
| `cargo clippy --all-targets -- -D warnings` | PASS (exit 0) |
| `cargo test` | PASS (exit 0): 5096 passed, 0 failed, 24 ignored over 94 result lines |
| `cargo build --release --target arm-unknown-linux-musleabihf` | PASS (exit 0, 1m45s) |
| `cargo build --release --target riscv64gc-unknown-linux-musl` | PASS (exit 0, 1m44s) |

These are host results. The device results are the tool replies in steps 1–6.
