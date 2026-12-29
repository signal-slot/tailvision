# tailvision-frdm-mcxn947: first look through the camera (observation only)

Date: 2026-12-29, 14:32–14:35 UTC. Unit: tailvision-frdm-mcxn947 (formerly tailvision-02; LicheeRV Nano W,
SG2002, Camera Module 3 Wide). Repository commit when the item started: `f76cbd91551d`. Plan #631,
item mcxn947-look.

**Only observation ran on this unit.** Nothing was installed, configured, calibrated, recorded or
touched, and no input was sent: no `calibrate_camera`, no `tap`, `swipe`, `type_text` or `press_key`,
no `record`, no ssh, no restart, no `manual_corners`, no `/api/*` call. The unit's access key was not
read, printed or copied. frdm-mcxn957-2, frdm-mcxa153 and their console and power resources were not
leased or touched; neither were tailvision-01, tailvision-imx8mn, tailvision-am62p, rt1170-01-tailvision
or m5stack-core-basic.

What ran, and from where:

| What | From | Count |
|---|---|---|
| MCP `capture_debug` | the leased unit's MCP server, called from the task machine | 2 (no arguments; `raw=true`) |
| MCP `list_formats` | same | 1 |
| MCP `take_screenshot` | same | 7 (6 answered with an image, 1 error) |
| `curl` to the unit (`GET /`, `GET /shot.jpg`) | task machine | 6 attempts, **all failed before any request left**: `Could not resolve host` (curl status 000) |
| `measure_frames_in_env_dir` | host | **not run** (no uncorrected frames, see step 5) |

"Time" below is an **upper bound**: wall time on the task machine from just before a call was sent to
just before the next command was sent. It includes my own turn-around between calls (a few seconds),
so the real call is shorter. Start times are UTC.

Stills are in `docs/tailvision-frdm-mcxn947-check/`, the JPEG files exactly as the MCP replies delivered
them (all under 2 MB, all committed):

| File | From | Pixels | Bytes | sha256 |
|---|---|---|---|---|
| `debug.jpg` | step 1, `capture_debug` | 2304×1296 | 1664836 | `0ae8e1224259d735768a2358f151d8ec7bd3dc622efc8aa4b0db23c613b6c0ed` |
| `raw.jpg` | step 1, `capture_debug raw=true` | 2304×1296 | 1671980 | `c3bdf0d7c34ccab721c7d8c5a115bdfcfa71f4c654b65d88b3b2790073290f4b` |
| `screenshot-auto.jpg` | step 3, `take_screenshot` | 672×1043 | 326861 | `2fad58703cf435e8b2e52eb65cd6c7f02a9ee41ac25360ab57727007a93e6410` |
| `screen-1-of-1.jpg` | step 3, `screen=1` | 407×485 | 13999 | `961372b24f52e8c5d7bf97bf92686b8cace21e8a12789096bd4c9e5f171d43fd` |
| `screenshot-region-lcd.jpg` | step 4, `region=[560,380,1150,1000]` | 405×484 | 17556 | `bbc5b6bb4ff53781c385dccaa594848642f27f4ea06e5de07eac1779b0ac0c48` |
| `screenshot-region-lcd-rot90.jpg` | step 4, same region, `rotation_degrees=90` | 485×406 | 14925 | `ffe148cbe34ca7091cee1097047b9b132a2a4bab694e7da8a3c25138ed361eae` |
| `screenshot-region-shield.jpg` | step 4, `region=[1380,470,2030,990]` | 192×260 | 30619 | `1cb97ad2448432c6b3b6a1a70e770b15d68918f658f38eeebfbfa64fde085fe2` |

## What the camera sees

The frame (2304×1296, lens-corrected) is **very dark and very noisy** (heavy grain, a red cast, a
moiré-like green grid at the left edge): the exposure is high and the room is dark.

* **The MCXN947 LCD module**, one clearly bright quadrilateral left of the middle: portrait, tilted,
  about x 620–1090, y 430–945 in the 2304×1296 frame (corners TL≈(773,433) TR≈(1088,467)
  BR≈(1037,942) BL≈(622,906) from the `raw=true` outline). It is **blown out to pure white**: the
  only structure is a few slightly different white blocks (two lighter cards at the top, a tall pill
  and a small round pill at the upper right, a greyish patch at the lower left). The Slint
  home-automation demo of 2026-12-28 cannot be read; no text is legible. A board with a header and
  pins is below it (about y 860–990).
* **The Waveshare shield on the MCXA153** is **not visible**: at about x 1380–2030, y 470–990 there
  is only sensor noise and a red-brown cast; no outline, no lit pixels, no board edge.
* Red-lit clutter (cables, a lamp glint) above the LCD, up to the top of the frame.

## 1. capture_debug

| Call | Start | Time | Reply (verbatim) |
|---|---|---|---|
| `capture_debug` (no arguments) | 14:32:06 | ≤ 27 s | `screen 2304x1296 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(628.9,8.5) TR=(1440.0,14.4) BR=(1425.6,1060.8) BL=(614.4,1051.2); fills 28% of the frame; 1664836 bytes JPEG; screen 1: TL=(785.1,440.0) TR=(1090.9,471.2) BR=(1042.0,934.1) BL=(637.1,900.8)` |
| `capture_debug raw=true` | 14:32:33 | ≤ 24 s | `screen 2304x1296 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(773.4,433.4) TR=(1088.5,467.1) BR=(1036.5,941.7) BL=(621.6,905.8); fills 6% of the frame (the screen is small in the frame: move the camera closer or zoom); 1671980 bytes JPEG; screen 1: TL=(771.3,430.5) TR=(1090.2,464.2) BR=(1038.8,944.2) BL=(619.3,909.3)` |

Both stills are the lens-corrected frame with the outlines drawn on; `raw=true` is not a raw frame
(`raw.jpg` still has the outlines and is lens-corrected). Did it make a difference? **Not to the
picture type, but the chosen (green) outline differed between the two calls**: in `debug.jpg` it is a
large upright box x 535–1440, y 8–1061 (28%) that holds the LCD and the clutter above it, in
`raw.jpg` it is the LCD itself (6%). So the plain automatic choice is not stable on this
scene. The yellow "screen 1" (the numbered one) was the LCD both times and stayed within about 3 px.

## 2. list_formats

Called 14:32:57, answered within 1.5 s. Reply, verbatim:

```
Available cameras
-----------------
0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)
    Modes: 'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]
```

One camera (IMX708 wide), one mode, 2304×1296.

## 3. take_screenshot with no region, then per screen

| # | Call | Start | Time | Reply (verbatim) | What it showed |
|---|---|---|---|---|---|
| 1 | `take_screenshot` | 14:32:59 | ≤ 12 s | `screen 672x1043 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(628.9,8.5) TR=(1296.0,14.4) BR=(1286.4,1056.0) BL=(614.4,1051.2); fills 23% of the frame; 326861 bytes JPEG` | `screenshot-auto.jpg`: wrong area. A tall box that holds the white LCD in its lower left third, the red clutter above it and the header below. Not an LCD crop. |
| 2 | `screen=1` | 14:33:11 | ≤ 8 s | `screen 407x485 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(785.3,439.1) TR=(1090.8,471.7) BR=(1041.7,934.2) BL=(636.6,900.8); fills 6% of the frame (the screen is small in the frame: move the camera closer or zoom); 13999 bytes JPEG; screen 1 of 1 in view (numbered from the left)` | `screen-1-of-1.jpg`: the MCXN947 LCD, whole, but overexposed white; only faint blocks, no text. |
| 3 | `screen=2` | 14:33:19 | ≤ 9 s | error: `screen 2 not found: 1 screen(s) in view, numbered 1..1 from the left (see capture_debug)` | nothing |

No call dropped, so no retries were needed. The last screen is "screen 1 of 1". The count is 1 here;
the shield is not counted (it is dark). `screen=1` is the MCXN947 LCD; the fill is 6%, below the
30–70% the tool's own text asks for.

## 4. Region and rotation per screen, and detection

Coordinates are pixels of the 2304×1296 `capture_debug` frame, read off `raw.jpg` by eye
(±15 px). `raw.jpg` is shown at 2000 px wide; every coordinate below is multiplied back to 2304.

| Screen | Box (a little larger than the panel) | Panel |
|---|---|---|
| A: MCXN947 NXP LCD module | `region=[560,380,1150,1000]` | about x 620–1090, y 430–945 |
| B: MCXA153 Waveshare 2.8" shield | `region=[1380,470,2030,990]` (the box from the resource description; kept because nothing in the frame replaces it) | not visible |

| # | Call | Start | Time | Reply (verbatim) | Result |
|---|---|---|---|---|---|
| 4 | `region=[560,380,1150,1000]` | 14:33:28 | ≤ 9 s | `screen 405x484 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(785.4,441.3) TR=(1094.0,471.6) BR=(1042.2,936.8) BL=(638.2,902.8); fills 6% of the frame (the screen is small in the frame: move the camera closer or zoom); 17556 bytes JPEG` | `screenshot-region-lcd.jpg`: the whole LCD, tightly cropped, same quad as `screen=1`. Whole. Upright **cannot be judged**: the content is blown out. |
| 5 | same, `rotation_degrees=90` | 14:33:37 | ≤ 9 s | `screen 485x406 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(785.8,441.5) TR=(1093.3,471.6) BR=(1042.3,936.7) BL=(637.8,902.8); fills 6% of the frame (the screen is small in the frame: move the camera closer or zoom); 14925 bytes JPEG` | `screenshot-region-lcd-rot90.jpg`: same quad, rotated to landscape; the pills of the UI now run along the bottom. Whole. No text to read. |
| 6 | `region=[1380,470,2030,990]` | 14:33:46 | ≤ 11 s | `screen 192x260 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(1388.1,470.0) TR=(1580.4,470.0) BR=(1577.7,730.0) BL=(1385.4,728.6); fills 2% of the frame (the screen is small in the frame: move the camera closer or zoom); 30619 bytes JPEG` | `screenshot-region-shield.jpg`: sensor noise and a red-brown cast; no shield. A 192×260 quad inside the box, a false detection. |

**Rotation.** The LCD is portrait in the frame (taller than wide, about 470×515 px but tilted about
7–8° and in perspective). In 2026-12-28 the content read rotated; today the white-out makes it
unreadable, so **no rotation could be confirmed**. A rotation of 0 returns it portrait as the camera
sees it; 90 gives landscape. The resource description's "content reading rotated" should be kept and
re-checked once the exposure is sane (the lit content of this note's frame is blown out).

**Does whole-frame detection find the two screens?**

* **MCXN947 LCD: yes, but not reliably in a plain call.** `capture_debug` and `screen=1` numbered it
  both times (as screen 1 of 1). The *plain* `take_screenshot` / the green outline picked it in
  `raw.jpg` (6%) but picked a 23–28% tall box that includes clutter in `debug.jpg` and
  `screenshot-auto.jpg`. So `screen=1` or a region is the safe way.
* **MCXA153 shield: no.** It is dark, and nothing of it can be seen in the frame, so it is neither
  outlined nor numbered; the screen count is 1, not 2. (The description's 2026-12-28 state was the
  same: dark.) The region call returns a noise patch that is a false quad.

Misses and false detections:

1. Shield not found (dark and not visible; screen count 1).
2. Plain call (no region, no screen) returned a 23% box (`screenshot-auto.jpg`) and `capture_debug`
   outlined a 28% box (`debug.jpg`) with the LCD plus red clutter: wrong area, twice; once right.
3. Shield region returned a 2% noise quad (`screenshot-region-shield.jpg`): false detection.
4. No bezels or keys were counted as screens.

## 5. λ measurement

**Not measured. The unit's HTTP side could not be reached from the task machine, so no uncorrected
frames were fetched.** The lease gives the MCP server only. The resource description names the unit by
its short host name and does not contain a tailnet name or address, and the task machine has no
`tailscale` and cannot resolve the short name: `curl http://tailvision-frdm-mcxn947/shot.jpg`,
five times, `Could not resolve host`, curl status 000, no request left the machine. `getent hosts`
for the short name and for the unit's older names also gave nothing. The MCP reply path works because
connected forwards it. The MCP's `capture_debug raw=true` is lens-corrected (step 1), so it is not
valid input for the λ fit (the fit needs the uncorrected frame). I did not try to find an address
elsewhere, read the access key, or go through another unit. `measure_frames_in_env_dir` was not run;
there is no λ for this unit to set against `IMX708_WIDE.lambda = -0.02` (`src/lens.rs`) or the other
units in `docs/lens-lambda.md`.

Also, the scene would be a poor fit for a λ right now: the only rectangular screen is blown out to
white (a good bright edge, though) and is 6% of the frame (small), so a later try should first get
the screen larger in the frame.

## 6. Setup page over the tailnet

**No HTTP status could be obtained.** `GET /` from the task machine: `curl -m 20 http://tailvision-frdm-mcxn947/`
returned status code 000 in under a millisecond (`Could not resolve host`), 14:33:57 UTC. There is no
tailnet route from the task machine to give a 200 or any other status. The status over the tailnet
remains **unknown**.

## For the resource description

tailvision-frdm-mcxn947, looked through on 2026-12-29 (docs/tailvision-frdm-mcxn947-check.md),
observation only. One camera mode, 2304×1296. The frame is dark and grainy (high exposure, red cast).
**Screen A, the FRDM-MCXN947 NXP LCD:** panel about x 620–1090, y 430–945, portrait and tilted about
7° (6% of the frame, small). `screen=1` returns it whole ("screen 1 of 1"); so does
`region=[560,380,1150,1000]`; corners about TL=(785,440) TR=(1091,471) BR=(1042,934) BL=(637,901).
It was lit but **blown out to pure white**: no text legible, only faint blocks (two cards, two pills
at the upper right), so the earlier Slint demo could not be read and the rotation (0, or 90 if the
earlier "content rotated" holds) could not be confirmed this time. A plain `take_screenshot` returned
a 23% box with clutter around it. **Screen B, the Waveshare 2.8" shield on the MCXA153:** not visible;
the area x 1380–2030, y 470–990 shows only sensor noise, and it is not counted (screen count is 1,
not 2); a region call there returns a false noise quad, so do not rely on `region` for it until it
shows something bright. The setup page and `/shot.jpg` could not be reached from this machine (no
tailnet name or address in the description). No lens λ was measured. `calibrate_camera` was never run.

## Handoff to plan #472

#472's blocked item **m5-lit-truth** names **resource:tailvision-02** aimed at the M5Stack. That
unit is now **tailvision-frdm-mcxn947**, aimed at the **MCXN947** (its NXP LCD) and the **MCXA153**
(its Waveshare shield), not at the M5Stack, and the M5Stack is not in its view. So the item cannot
be run on this unit as written; it needs another resource name, or the camera aimed at the M5Stack
again. Description only; no code was changed.

Detection misses found in step 4 (details above; stills in `docs/tailvision-frdm-mcxn947-check/`):

| Miss | Where | Stills |
|---|---|---|
| MCXA153 shield not detected, not numbered (dark, not visible); count 1 of 1 | step 3, step 4 | `debug.jpg`, `raw.jpg` |
| Plain call picks a 23–28% box with the LCD plus clutter; the same scene gave the right 6% outline on the next call | step 1, 3 | `debug.jpg`, `screenshot-auto.jpg`, `raw.jpg` |
| A region where the shield should be returns a 2% noise quad (false detection) | step 4 | `screenshot-region-shield.jpg` |
| The LCD, found right, is blown out to white: content unreadable, rotation not decidable | step 3, 4 | `screen-1-of-1.jpg`, `screenshot-region-lcd*.jpg` |

No bezel, key or board was counted as a screen. The scene may differ from 2026-12-28 (a lit LCD with
a Slint demo and a dark shield), so check `capture_debug` before relying on these numbers.

## Gate

Nothing under `src/`, `tests/`, `deploy/`, `lichee/` or `web/` changed. Host results are in the
final report of the item.
