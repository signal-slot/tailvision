# rt1170-01-tailvision: access, observation tools, corners, timing

Item `a-board` of plan #615. Date: 2026-12-27, 13:20-13:23 UTC (board
session), host work afterwards. Repository tip: `549dba3a7fa923abc019b3a125f32075309d302b`
(main). No `src/` or `tests/` file and no constant was changed.

An earlier attempt at this item (11:36-11:48 UTC the same day) got the
same results. Its pull request was closed only because of a `cargo fmt --check`
failure that was already on main. Every board figure below comes from the
13:20 session.

## Summary

- **Access: MCP only.** The lease gives one access entry,
  `{"kind":"mcp","url":"http://rt1170-01-tailvision/mcp","observe":["take_screenshot","capture_debug","list_formats"]}`,
  with the capabilities `camera`, `display-observation` and `mcp`. It offers
  no ssh and no flash. From the task machine the host name does not resolve:
  `ssh -o BatchMode=yes root@rt1170-01-tailvision true` gives `Could not
  resolve hostname rt1170-01-tailvision: Temporary failure in name
  resolution` (exit 255), and `curl http://rt1170-01-tailvision/shot.jpg`
  exits 6 (could not resolve host). The lease details contain no IP address.
  The resource description also says "do not install builds on it or change
  its configuration".
- **So nothing was installed.** No cross build went onto the unit, no
  `/usr/bin/tailvision.orig` was made, S96tailvision was not restarted, and no
  raw `/shot.jpg` frames were fetched over ssh. The binary that was running
  at the start is still running at the end, because it was never replaced.
  Its version and sha256 are unknown: nothing reachable reports them. For the
  record, the tip builds: `cargo build --release --target
  riscv64gc-unknown-linux-musl` at 549dba3 gives sha256
  `3b74b34b105761c40dbbf0d95927aa7f17d4b4f4c6660247e1bcc7d3cf7b48f9`. It was
  built on the host and not installed. Two separate builds gave the same hash.
- **No record tool, so no clips.** The running server lists
  `tap, swipe, type_text, press_key, take_screenshot, capture_debug,
  calibrate_camera, list_formats`. There is no `record`, which main has
  (tool `record` in `src/main.rs`). No MP4 could be recorded.
- All three read-only tools worked: `list_formats`, `capture_debug` and
  `take_screenshot`, the last with auto detection, a region, `screen=1`,
  `raw` and rotation.
- **The corners differ from the ones the resource description gives.**
  Whole-frame auto-detection picks a larger, wrong outline around the board.
  With a region, or with `screen=1`, the lit panel is found exactly: TL
  (1037,368) TR (1318,372) BR (1332,852) BL (974,838), 5 % of the frame. That
  is within a few pixels of the 11:40 run, so the camera has not moved since
  then.
- **λ: no value.** `measure_frames_in_env_dir` ran on one raw frame. I got it
  with MCP `take_screenshot raw=true`, which uses the same `camera.shoot`
  path as `/shot.jpg`. The test found the panel at λ -0.02 but could not fit
  λ: the panel is too small in the frame to give edge points.
- **capture_debug timing (old binary, no region):** 17.5-18.3 s per call,
  measured on the client. Median 17.86 s.

The planner can re-run the install, the clips and the ssh `/shot.jpg` frames
once the resource is registered with ssh and flash and its host name resolves
from the task machine.

## What ran on the board

Every call went through the unit's MCP server, in this order. There was no
tap, swipe, type_text or press_key. `calibrate_camera` was not called, neither
lock nor unlock. No config was written. rt1170-01 itself was not touched: no
flash, no power cycle, no input.

| # | Tool and parameters | Reply (key fields) |
|---|---|---|
| 1 | `list_formats` | `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)`, mode `'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]` |
| 2 | `capture_debug quality=60` | corners (Auto) TL=(1013,0) TR=(1488,38) BR=(1402,950) BL=(926,907); fills 15 %; 83015 B JPEG. Wrong: the green outline runs from the top edge of the frame to below the bezel. The yellow outline (screen 1) is the lit panel. Still: `capture_debug_auto.jpg` |
| 3 | `capture_debug quality=60 region=[900,300,1420,920]` | corners (Auto) TL=(1037,368) TR=(1318,372) BR=(1332,852) BL=(974,838); fills 5 %; 73157 B. The whole panel, with its edges on the lit area. Still: `capture_debug_region.jpg` |
| 4 | `take_screenshot region=[900,300,1420,920] rotation_degrees=270 output_width=800` | `screen 1070x800`, the same corners as #3, 5 %, 65989 B. The text reads upright: Slint Printer home with the Print, Scan, Copy and USB tiles and "Printing Queue". Still: `take_screenshot_region_rot270.jpg` |
| 5 | `take_screenshot screen=1 output_width=800` | `screen 800x1075`, corners (Auto) TL=(1031,362) TR=(1318,370) BR=(1331,851) BL=(973,836); 5 %; `screen 1 of 1 in view` |
| 6 | `take_screenshot raw=true quality=95` | `raw 2304x1296 CSI? frame, 474854 bytes JPEG, 0 frames skipped`. Used for λ (below); not committed, sha256 `95b05439bbc3c434743c31a60c4ce1872434b4a10aa2d8719c0d793597f90758` |
| 7-9 | `capture_debug quality=60` x3 (timing, below) | auto corners TL=(1008..1013,0) TR=(1478..1483,34..38) BR=(1387..1392,946..950) BL=(922..926,898..907), 14 %. All wrong in the same way as #2 |

Notes:

- With `rotation_degrees=270`, `output_width=800` gave an image 1070 wide and
  800 high, so the width seems to apply before the rotation. Main may behave
  differently; that was not checked on the unit.
- Every `capture_debug` frame shows a black rectangle with a vertical yellow
  bar in the middle of the panel. The `take_screenshot` images never show it,
  not even the raw frame #6, which was taken seconds apart from them.
  `docs/glitch-tuning-2/rt1170.md` saw the same thing on 2026-12-24.
- The 2026-12-22 region `[960,450,1400,1060]` from the resource description
  and the 2026-12-24 corners no longer fit. The panel now spans about
  x 973-1332 and y 362-852.

## Observation tools: old binary vs main

| Tool | Running binary | Main (549dba3) |
|---|---|---|
| take_screenshot | works (auto, region, screen=N, raw, rotation) | present |
| capture_debug | works; auto detection picks a wrong outline here, region is correct | present |
| list_formats | works | present |
| calibrate_camera | listed, not called (the item forbids it) | present |
| record | **absent** | present |
| tap / swipe / type_text / press_key | listed, not called (USB is not connected to the RT1170, and no input is allowed) | present |

The new binary's tools could not be checked because it was not installed.

## Corners (capture_debug, 2304x1296 lens-corrected frame)

| Detection | TL | TR | BR | BL | Fill | Whole panel? |
|---|---|---|---|---|---|---|
| No region (#2) | 1013,0 | 1488,38 | 1402,950 | 926,907 | 15 % | No: the outline runs from the top of the frame to below the bezel |
| region=[900,300,1420,920] (#3) | 1037,368 | 1318,372 | 1332,852 | 974,838 | 5 % | Yes |
| screen=1 (#5) | 1031,362 | 1318,370 | 1331,851 | 973,836 | 5 % | Yes |

Suggested settings for users of this camera today:
`region=[900,300,1420,920]` with `rotation_degrees=270`.

## Clips

None. The running binary has no `record` tool, and installing one needs ssh
or flash, which the resource does not offer. There are no MP4s, no
`report.json` and no clip checksums. Three stills are committed instead, in
`docs/rt1170-tailvision-check/`:

| File | What | Bytes | sha256 |
|---|---|---|---|
| `capture_debug_auto.jpg` | #2, no region | 83015 | `5041edf9e491a5a49c3a36ef1e04638a367e731e2098f99489953aebf969dd56` |
| `capture_debug_region.jpg` | #3, region | 73157 | `c7b7e33b54bbf8768b6a5b03488c00a173b05f7255caed9a751442d05fb1b2c3` |
| `take_screenshot_region_rot270.jpg` | #4, rectified panel, upright | 65989 | `46b229621396fe74e7133770b69e88b501cd258974eefecabcc8831a3a183b4f` |

## λ measurement (host, one MCP raw frame)

The item asked for 5-10 `/shot.jpg` frames fetched over ssh. That was not
possible: there is no ssh and the host name does not resolve. On main,
`take_screenshot raw=true` and `/shot.jpg` both return `camera.shoot` output,
so raw frame #6 is the same kind of frame. It came from the old binary, whose
raw path is assumed to be the same. I ran the test on that one frame as a
supplementary data point:

```
TAILVISION_LENS_FRAMES=$TMPDIR/frames cargo test --release --bin tailvision measure_frames_in_env_dir -- --ignored --nocapture
```

Verdict lines (detector candidate lines omitted):

```
raw_mcp_q95.jpg: 2304x1296
  kept 0.996 sides [100, 100, 100, 100] [(214, 75), (274, 77), (277, 177), (202, 174)]
  single pick sides [0, 0, 0, 0]
  start old -0.0365: error: found clear edge points on only 1 of the screen's sides; show something bright on the device and keep the whole screen in view
  kept 0.998 sides [100, 100, 100, 100] [(214, 73), (275, 75), (278, 178), (201, 174)]
  single pick sides [0, 0, 0, 0]
  start current -0.02: error: found clear edge points on only 1 of the screen's sides; show something bright on the device and keep the whole screen in view
test lens::tests::measure_frames_in_env_dir ... ok
```

**No λ for this unit.** At both starting values the detector keeps the panel
quad, with all four sides 100 % backed. The edge-point fit, though, finds
clear points on only 1 of the 4 sides. The panel fills about 5 % of the frame
and sits near the centre, where the lens bends lines least. As it stands,
this rig cannot give a third unit's λ to compare with `IMX708_WIDE.lambda =
-0.02`. For that, the panel would have to be larger in the frame and nearer
the edges (see docs/lens-lambda.md, which was only read). The constant was
not changed.

## Detection at λ -0.02

- On the host, main at λ -0.02 (the run above): screen detection on raw
  frame #6 keeps the panel quad (score 0.998, four sides backed), both at
  -0.0365 and at -0.02.
- On the unit, only the old binary could be checked. Its λ is unknown, and
  `calibrate_camera` was not run. It finds the panel with a region or with
  `screen=1` (quads above). Without a region it outlines a larger, wrong quad.
  The resource description already said so on 2026-12-22. Main's -0.02 could
  not be checked on the unit because nothing was installed.

## capture_debug timing (baseline for d-timing)

Old binary, `capture_debug quality=60`, with no region and no screen number.
That is the double-detection path of candidate 5 in docs/debug-peak-memory.md.
Each call was measured on the client: from a `date +%s%3N` taken just before
the call (its own tool call, run alone) to the arrival of the result (the
millisecond stamp the agent harness puts in the result file's name). Each
figure therefore includes some agent and network overhead, probably well
under 1 s. Treat them as upper bounds.

| Call | Start (ms) | Result (ms) | Wall time |
|---|---|---|---|
| #2 | 1798377621330 | 1798377639575 | 18.25 s |
| #7 | 1798377697206 | 1798377714779 | 17.57 s |
| #8 | 1798377716092 | 1798377733633 | 17.54 s |
| #9 | 1798377734913 | 1798377753055 | 18.14 s |

Median 17.86 s, mean 17.88 s. The 11:40 run of the same calls gave a median
of 17.03 s over five calls, and one call with `region=[900,300,1420,920]` took
18.25 s, no faster. So on this binary detection is not the main cost of a
`capture_debug` call. These figures belong to the old binary. A before/after
comparison of the detect-once fix needs main installed (before) and the fix
installed (after).

## Binary left installed

The binary left installed is the one that was running at the start: old, no
`record` tool, version and sha256 unknown. It was never replaced, so the
restore rule did not apply, and no `/usr/bin/tailvision.orig` was created.

## Note for plan #597 a-analysis

#597 asked for a "fixture recorded on a unit with a record tool". **This doc
cannot supply it, because no clips were recorded.** rt1170-01-tailvision still
runs a binary without `record`. Its resource offers only MCP (no ssh, no
flash), so main could not be installed, and there are no clip paths or
checksums. The stills above (`docs/rt1170-tailvision-check/*.jpg`) only show
the current view. Once recording is possible, use the panel quad
`manual_corners=[[1037,368],[1318,372],[1332,852],[974,838]]` or
`region=[900,300,1420,920]`. Until then, clips have to come from
tailvision-01/02 (the tv02 clips #597 waits for), or from this unit after it
is registered with ssh/flash and main is installed.
