# rt1170-01-tailvision: access, observation tools, corners, timing

Item `a-board` of plan #615. Date: 2026-12-27, 11:36-11:48 UTC.
Repository tip: `549dba3a7fa923abc019b3a125f32075309d302b` (main).
No `src/` or `tests/` file and no constant was changed.

## Summary

- **Access: MCP only.** The lease gives one access entry,
  `{"kind":"mcp","url":"http://rt1170-01-tailvision/mcp"}`, with the
  capabilities `camera`, `display-observation` and `mcp`. It offers no ssh and
  no flash. From the task machine the host name does not resolve:
  `ssh root@rt1170-01-tailvision` gives `Could not resolve hostname
  rt1170-01-tailvision: Temporary failure in name resolution` and
  `curl http://rt1170-01-tailvision/shot.jpg` exits 6 (could not resolve
  host). The lease details contain no IP address. The resource description
  also says "do not install builds on it or change its configuration".
- **So nothing was installed.** No cross build was installed, no
  `/usr/bin/tailvision.orig` was made, S96tailvision was not restarted, and no
  raw `/shot.jpg` frames were fetched over ssh. The binary that was running
  at the start is still running at the end (it was never replaced). Its
  version and sha256 are unknown: nothing reachable reports them. For the
  record, the tip builds: `cargo build --release --target
  riscv64gc-unknown-linux-musl` at 549dba3 gives sha256
  `3b74b34b105761c40dbbf0d95927aa7f17d4b4f4c6660247e1bcc7d3cf7b48f9`
  (built on the host, not installed).
- **No record tool, so no clips.** The running server lists
  `tap, swipe, type_text, press_key, take_screenshot, capture_debug,
  calibrate_camera, list_formats`. There is no `record`, which main has
  (`src/main.rs`, tool `record`). No MP4 could be recorded.
- All three read-only tools worked: `list_formats`, `capture_debug` and
  `take_screenshot` (auto, region, `reuse_detection`, `screen=1`, `raw`,
  rotation).
- **Corners have moved again.** Whole-frame auto-detection picks a wrong,
  larger outline around the board. With a region, or with `screen=1`, the
  lit panel is found exactly: TL (1035,371) TR (1318,371) BR (1332,852)
  BL (974,838), 5 % of the frame.
- **λ: no value.** `measure_frames_in_env_dir` on the one raw frame I could
  get (MCP `take_screenshot raw=true`, the same `camera.shoot` path as
  `/shot.jpg`) found the panel at λ -0.02. It could not fit λ, because the
  panel is too small in the frame to give edge points.
- **capture_debug timing (old binary, no region):** 16.4-17.2 s per call
  client side, median 17.0 s.

The planner can re-run the install, the clips and the ssh `/shot.jpg` frames
once the resource is registered with ssh and flash, and its host name
resolves from the task machine.

## What ran on the board

All calls went through the unit's MCP server, in this order. No tap, swipe,
type_text or press_key. No `calibrate_camera` (neither lock nor unlock). No
config write. rt1170-01 itself was not touched (no flash, no power cycle, no
input).

| # | Tool and parameters | Reply (key fields) |
|---|---|---|
| 1 | `list_formats` | `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)`, mode `'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]` |
| 2 | `capture_debug` (defaults) | corners (Auto) TL=(1008,0) TR=(1474,34) BR=(1392,941) BL=(931,902); fills 14 %; 149465 B JPEG. Wrong: green outline from the top edge of the frame down to below the bezel. Yellow outline (screen 1) = the lit panel. Still: `capture_debug_auto.jpg` |
| 3 | `capture_debug region=[900,300,1420,920]` | corners (Auto) TL=(1035,371) TR=(1318,371) BR=(1332,852) BL=(975,838); fills 5 %; 134198 B. Whole panel, edges on the lit area. Still: `capture_debug_region.jpg` |
| 4 | `take_screenshot region=[900,300,1420,920] rotation_degrees=90 output_width=800` | `screen 1075x800`, corners (Auto) as #3 (BL 974,838), 5 %, 67271 B. Image upside down: 90 is the wrong way for this mount |
| 5 | `take_screenshot reuse_detection=true rotation_degrees=270 output_width=800` | `screen 1075x800`, corners (Cached), same quad, 67638 B. Text reads upright (Slint Printer home: Print, Scan, Copy, USB tiles, "Printing Queue"). Still: `take_screenshot_region_rot270.jpg` |
| 6 | `take_screenshot raw=true quality=70` | `raw 2304x1296 CSI? frame, 94578 bytes JPEG, 0 frames skipped`. Still: `take_screenshot_raw.jpg` |
| 7 | `take_screenshot screen=1 output_width=800` | `screen 800x1079`, corners (Auto) TL=(1031,362) TR=(1317,368) BR=(1331,851) BL=(973,836); 5 %; `screen 1 of 1 in view` |
| 8-12 | `capture_debug quality=60` x5 (timing, below) | auto corners vary between calls: TL=(1008..1013,0) TR=(1478..1488,38) BR=(1392..1402,946..950) BL=(922,902), 14-15 %, and once an axis-aligned box TL=(941,24) TR=(1382,24) BR=(1382,926) BL=(941,926), 13 %. All wrong (larger than the panel) |
| 13 | `capture_debug quality=60 region=[900,300,1420,920]` (timing) | same panel quad as #3 (BL 974,838), 5 % |

Notes:

- With `rotation_degrees`, `output_width=800` gave an image 1075 wide and
  800 high. The width seems to apply before the rotation. Main may behave
  differently; not checked on the unit.
- Every `capture_debug` frame shows a black rectangle with a vertical yellow
  bar in the middle of the panel. The `take_screenshot` images (including the
  raw frame #6, taken seconds apart) never show it. `docs/glitch-tuning-2/rt1170.md`
  saw the same on 2026-12-24.
- The 2026-12-22 region `[960,450,1400,1060]` and the corners from
  2026-12-24 no longer fit: the panel now spans about x 974-1332 and
  y 362-852.

## Observation tools: old binary vs main

| Tool | Running binary | Main (549dba3) |
|---|---|---|
| take_screenshot | works (auto, region, cached, screen=N, raw, rotation) | present |
| capture_debug | works; auto picks a wrong outline here, region is correct | present |
| list_formats | works | present |
| calibrate_camera | listed, not called (forbidden by the item) | present |
| record | **absent** | present |
| tap / swipe / type_text / press_key | listed, not called (USB not connected to the RT1170; no input allowed) | present |

The new binary's tools could not be checked: it was not installed.

## Corners (capture_debug, 2304x1296 lens-corrected frame)

| Detection | TL | TR | BR | BL | Fill | Whole panel? |
|---|---|---|---|---|---|---|
| No region (#2) | 1008,0 | 1474,34 | 1392,941 | 931,902 | 14 % | No: outline runs from the top of the frame to below the bezel |
| region=[900,300,1420,920] (#3) | 1035,371 | 1318,371 | 1332,852 | 975,838 | 5 % | Yes |
| screen=1 (#7) | 1031,362 | 1317,368 | 1331,851 | 973,836 | 5 % | Yes |

Suggested settings for users of this camera today:
`region=[900,300,1420,920]` with `rotation_degrees=270`.

## Clips

None. The running binary has no `record` tool, and installing one needs ssh
or flash, which the resource does not offer. There are no MP4s, no
`report.json` and no clip checksums. Stills committed instead, in
`docs/rt1170-tailvision-check/`:

| File | What | Bytes | sha256 |
|---|---|---|---|
| `capture_debug_auto.jpg` | #2, no region | 149465 | `fb6280b7ec67dc7f29935b0ef85b76ef76127fd43d717f721999ee90260e4b41` |
| `capture_debug_region.jpg` | #3, region | 134198 | `cdec86d52c448c02055fa22075204c61ca613cc16944ecc465da5ae7f8956e01` |
| `take_screenshot_raw.jpg` | #6, raw frame (not lens corrected) | 94578 | `3c0e2e1787af61ed9a2faebaa5bc9fddd5609a6e94ab1b473bfa43bd88aa8283` |
| `take_screenshot_region_rot270.jpg` | #5, rectified panel, upright | 67638 | `687bd9522c8b1f2ab98044c0dc0b26917519f771919d8bde27ce1398a2e1a6a2` |

## λ measurement (host, one MCP raw frame)

The item asked for 5-10 `/shot.jpg` frames fetched over ssh. That was not
possible (no ssh, host name does not resolve). On main, `take_screenshot
raw=true` and `/shot.jpg` both return `camera.shoot` output, so the raw frame
#6 is the same kind of frame (at quality 70). It came from the old binary,
whose raw path is assumed to be the same. I ran the test on that one frame
only, as a supplementary data point:

```
TAILVISION_LENS_FRAMES=$TMPDIR/frames cargo test --release --bin tailvision measure_frames_in_env_dir -- --ignored --nocapture
```

Verdict lines (detector candidate lines omitted):

```
raw_mcp_q70.jpg: 2304x1296
  kept 0.996 sides [100, 100, 100, 100] [(214, 75), (274, 77), (277, 177), (202, 174)]
  single pick sides [0, 0, 0, 0]
  start old -0.0365: error: found clear edge points on only 0 of the screen's sides; show something bright on the device and keep the whole screen in view
  kept 0.998 sides [100, 100, 100, 100] [(214, 73), (274, 75), (278, 178), (201, 175)]
  single pick sides [0, 0, 0, 0]
  start current -0.02: error: found clear edge points on only 1 of the screen's sides; show something bright on the device and keep the whole screen in view
test lens::tests::measure_frames_in_env_dir ... ok
```

**No λ for this unit.** At both starting values the detector keeps the
panel quad (all four sides 100 % backed), but the edge-point fit finds too
few clear points: 0 and 1 of 4 sides. The panel fills about 5 % of the frame
and sits near the centre, where the lens bends lines least. This rig cannot
give a third unit's λ against `IMX708_WIDE.lambda = -0.02` as it stands. It
would need the panel larger in the frame and towards the edges (see
docs/lens-lambda.md, read only). The constant was not changed.

## Detection at λ -0.02

- On the host, main at λ -0.02 (the run above): screen detection on raw
  frame #6 keeps the panel quad (score 0.998, four sides backed) at both
  -0.0365 and -0.02.
- On the unit: only the old binary could be checked. Its λ is unknown, and
  `calibrate_camera` was not run. It finds the panel with a region or
  `screen=1` (quad above). Without a region it outlines a larger wrong quad.
  That was already so on 2026-12-22. Main's -0.02 could not be checked on the
  unit because nothing was installed.

## capture_debug timing (baseline for d-timing)

Old binary, `capture_debug quality=60`, no region and no screen number (the
double-detection path of docs/debug-peak-memory.md candidate 5). Measured
client side from a `date +%s%3N` taken just before each call to the arrival
time of the result (the millisecond stamp the agent harness puts in the
result file's name). So each figure includes some agent and network
overhead, probably well under 1 s; treat them as upper bounds.

| Call | Start (ms) | Result (ms) | Wall time |
|---|---|---|---|
| 1 | 1798371523270 | 1798371540423 | 17.15 s |
| 2 | 1798371546250 | 1798371563156 | 16.91 s |
| 3 | 1798371566141 | 1798371582580 | 16.44 s |
| 4 | 1798371589182 | 1798371606393 | 17.21 s |
| 5 | 1798371609511 | 1798371626539 | 17.03 s |

Median 17.03 s, mean 16.95 s. For comparison, with
`region=[900,300,1420,920]` (one call) it took 18.25 s, and the first
`capture_debug` (quality 85) took about 18.8 s. The region call is no faster,
so on this binary detection is not the main cost of a `capture_debug` call.
These figures belong to the old binary. A before/after comparison of the
detect-once fix needs main installed (before) and the fix installed (after).

## Binary left installed

The one that was running at the start (old, no `record` tool, version and
sha256 unknown). It was never replaced, so the restore rule did not apply.
No `/usr/bin/tailvision.orig` was created.

## Note for plan #597 a-analysis

#597 asked for a "fixture recorded on a unit with a record tool". **This doc
cannot supply it: no clips were recorded.** rt1170-01-tailvision still runs a
binary without `record`, and its resource offers only MCP (no ssh, no flash),
so main could not be installed. There are no clip paths or checksums. The
stills above (`docs/rt1170-tailvision-check/*.jpg`) only show the current
view. The panel quad to use once recording is possible is
`manual_corners=[[1035,371],[1318,371],[1332,852],[974,838]]`, or
`region=[900,300,1420,920]`. Clips have to come from tailvision-01/02 (the
tv02 clips that #597 waits for), or from this unit after it is registered with
ssh/flash and main is installed.
