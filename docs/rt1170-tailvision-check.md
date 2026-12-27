# rt1170-01-tailvision: access, observation tools, corners, timing

Item `a-board` of plan #615. Board session: 2026-12-27, 18:27-18:31 UTC,
through the unit's MCP server only. Repository tip:
`549dba3a7fa923abc019b3a125f32075309d302b` (main). This change adds this file
and three stills in `docs/rt1170-tailvision-check/`. It changes no source,
test or constant.

## Summary

- **Access: MCP only, so nothing was installed.** The lease gives one access
  entry, `{"kind":"mcp","url":"http://rt1170-01-tailvision/mcp","observe":["take_screenshot","capture_debug","list_formats"]}`,
  with the capabilities `camera`, `display-observation` and `mcp`. It has no
  ssh and no flash, and no IP address. From the task machine the host name
  does not resolve: `ssh -o BatchMode=yes root@rt1170-01-tailvision` fails
  with `Could not resolve hostname rt1170-01-tailvision: Temporary failure in
  name resolution` (exit 255), and `curl http://rt1170-01-tailvision/shot.jpg`
  fails with `Could not resolve host`. The resource description also says "do
  not install builds on it or change its configuration". So no build went
  onto the unit, no `/usr/bin/tailvision.orig` was made, S96tailvision was not
  restarted, and no `/shot.jpg` frame was fetched over ssh. **The planner can
  re-run the install, the clips and the ssh frames once the resource is
  registered with ssh and flash and its name resolves from the task machine.**
- **The running binary has no `record` tool, so there are no clips.** It lists
  `tap, swipe, type_text, press_key, take_screenshot, capture_debug,
  calibrate_camera, list_formats`.
- All three read-only tools worked: `list_formats`, `capture_debug` and
  `take_screenshot` (auto detection, region, `screen=1`, `raw`, rotation).
- **The camera or the board has moved since 17:22 UTC the same day.** The
  panel is now at TL (1119,459) TR (1398,407) BR (1582,910) BL (1206,971),
  6 % of the frame (found with a region, or with `screen=1`). An earlier
  session of this item at 17:22 read TL (1035,368) TR (1318,371) BR (1332,852)
  BL (974,838). The region in the resource description
  (`[960,450,1400,1060]`) cuts the panel off on the right.
- **Whole-frame detection picks a wrong outline, on the unit and on main.**
  The unit returns a quadrilateral of 18 % of the frame, from the top edge of
  the frame to below the bezel. On the host, main's `screen::detect` at
  λ -0.02 returns the same wrong outline on raw frames of this view (see
  "Detection at λ -0.02"). So at -0.02 detection does **not** find the panel
  here without a region.
- **λ: no value.** `measure_frames_in_env_dir` ran on three raw frames and
  fails on each, because the outline it measures is that wrong one: only one
  of its sides lies on an edge of the panel.
- **capture_debug timing (running binary, no region):** 20.7, 21.9 and
  28.4 s per call, measured on the client; median 21.9 s.

## What ran on the board

Every call went through the unit's MCP server, in this order. There was no
tap, swipe, type_text or press_key. `calibrate_camera` was not called, neither
lock nor unlock. No config was written. rt1170-01 itself was not touched: no
flash, no power cycle, no input. The lease was given back right after #11.

| # | Tool and parameters | Reply (key fields) |
|---|---|---|
| 1 | `list_formats` | `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)`, mode `'SRGGB10' : 2304x1296 [30.00 fps - (0, 0)/4608x2592 crop]` |
| 2 | `capture_debug quality=60` | corners (Auto) TL=(754,187) TR=(1229,0) BR=(1642,926) BL=(1166,1133); fills 18 %; 96300 B JPEG. Wrong: the green outline is far larger than the panel. The yellow outline (screen 1) is the lit panel. Still: `capture_debug_auto.jpg` |
| 3 | `capture_debug quality=60 region=[1050,340,1650,1040]` | corners (Auto) TL=(1119,459) TR=(1398,407) BR=(1582,910) BL=(1206,971); fills 6 % ("the screen is small in the frame"); 82497 B. The whole panel, edges on the lit area. Still: `capture_debug_region.jpg` |
| 4 | `take_screenshot region=[1050,340,1650,1040] rotation_degrees=270 output_width=800` | `screen 1126x800`, corners TL=(1119,458) TR=(1408,407) BR=(1579,911) BL=(1206,971), 6 %, 75448 B. Text reads upright: Slint Printer home with the Print, Scan, Copy and USB tiles and "Printing Queue". Still: `take_screenshot_region_rot270.jpg` |
| 5 | `take_screenshot screen=1 output_width=800` | `screen 800x1124`, corners (Auto) TL=(1114,447) TR=(1407,406) BR=(1578,909) BL=(1205,970); 6 %; `screen 1 of 1 in view`. Text runs top to bottom (no rotation passed) |
| 6 | `take_screenshot raw=true quality=95` | `raw 2304x1296 CSI? frame, 559462 bytes JPEG, 0 frames skipped`. λ frame `raw1.jpg` |
| 7-9 | `capture_debug quality=60` x3 (timing, below) | auto corners TL=(744,187..192) TR=(1229..1234,0) BR=(1637..1642,926..931) BL=(1152..1157,1138..1142), 18 %. Wrong in the same way as #2 |
| 10-11 | `take_screenshot raw=true quality=95` x2 | `raw 2304x1296`, 579136 and 575631 bytes. λ frames `raw2.jpg`, `raw3.jpg` |

Notes:

- With `rotation_degrees=270`, `output_width=800` gave an image 1126 wide and
  800 high, so on this binary the width applies before the rotation. Whether
  main does the same was not checked on the unit.
- Every `capture_debug` frame shows a black rectangle with a vertical yellow
  bar in the middle of the panel. No `take_screenshot` image shows it, not
  even the raw frames taken seconds later. `docs/glitch-tuning-2/rt1170.md`
  saw the same on 2026-12-24.
- In the `capture_debug` frames (lens-corrected) the panel's corners lie a few
  pixels from where they are in the raw frames; corners for `region` and
  `manual_corners` are in `capture_debug` pixels.

## Observation tools: running binary vs main

| Tool | Running binary | Main (549dba3) |
|---|---|---|
| take_screenshot | works (auto, region, screen=N, raw, rotation) | present |
| capture_debug | works; no-region detection picks a wrong outline here, region is right | present |
| list_formats | works | present |
| calibrate_camera | listed, not called (the item forbids it) | present |
| record | **absent** | present (tool `record` in `src/main.rs`) |
| tap / swipe / type_text / press_key | listed, not called (USB is not connected to the RT1170, and no input is allowed) | present |

Main's tools could not be checked on the unit because main was not installed.

## Corners (capture_debug pixels, 2304x1296 lens-corrected frame)

| Detection | TL | TR | BR | BL | Fill | Whole panel? |
|---|---|---|---|---|---|---|
| No region (#2) | 754,187 | 1229,0 | 1642,926 | 1166,1133 | 18 % | No: a much larger outline that touches the top of the frame |
| region=[1050,340,1650,1040] (#3) | 1119,459 | 1398,407 | 1582,910 | 1206,971 | 6 % | Yes |
| screen=1 (#5) | 1114,447 | 1407,406 | 1578,909 | 1205,970 | 6 % | Yes |

Settings that work for users of this camera as it stands now:
`region=[1050,340,1650,1040]` with `rotation_degrees=270`. The rig moved
between 17:22 and 18:27 UTC on the same day, so re-check with `capture_debug`
before relying on them.

## Stills

Three images of this session are in `docs/rt1170-tailvision-check/`, as the
MCP server returned them:

| File | What | Bytes | sha256 |
|---|---|---|---|
| `capture_debug_auto.jpg` | #2, no region | 96300 | `390eb8f6b87b9986b8c325bb011e8d829a672f6fb0d8f90e7d574c0be0976870` |
| `capture_debug_region.jpg` | #3, region | 82497 | `3d38601aef6d8b7f9d0133bc443d9829738d91b7389a18052f7c71a1ddacaa3f` |
| `take_screenshot_region_rot270.jpg` | #4, rectified panel, upright | 75448 | `2b6c564b4a90953724cafa9c5caab0b73e2be2f464a11c5e598b5282d3e003c5` |

The three raw frames are not in the repository (1.7 MB together). Their
sha256: `raw1.jpg` `a4bba4f4def2c9593f0a0de7a89d22fdba32a0da94447b1958befeecb0719533`,
`raw2.jpg` `27a461592fb43b853ae30c8ee9d5477205ee19bc3abc255d647e1fbce2652a15`,
`raw3.jpg` `f824f7a8396f56d1a14f102e9a3f852bcdf9d81fdc3735b99a33aad201f73d11`.

## Clips

None. The running binary has no `record` tool, and installing one needs ssh
or flash, which the resource does not offer. There are no MP4s, no
`report.json` and no clip checksums.

## λ measurement (host, three MCP raw frames)

The item asked for 5-10 `/shot.jpg` frames fetched over ssh. That was not
possible. On main, `take_screenshot raw=true` and `/shot.jpg` both return
`camera.shoot` output; the frames here came from the old binary, whose raw
path is assumed to be the same. On the host, at 549dba3:

```
TAILVISION_LENS_FRAMES=$TMPDIR/frames cargo test --release --bin tailvision measure_frames_in_env_dir -- --ignored --nocapture
```

Verdict lines for `raw1.jpg` (candidate lines omitted; `raw2.jpg` and
`raw3.jpg` differ by at most 2 px in the `kept` quad and give `single pick
sides [0, 9, 0, 0]` / `[0, 13, 0, 0]` and `[0, 8, 0, 0]` / `[0, 12, 0, 0]`):

```
raw1.jpg: 2304x1296
  kept 0.993 sides [100, 100, 100, 100] [(231, 93), (293, 84), (328, 189), (250, 202)]
  single pick sides [0, 8, 0, 0]
  start old -0.0365: error: found clear edge points on only 1 of the screen's sides; show something bright on the device and keep the whole screen in view
  kept 0.992 sides [100, 100, 100, 100] [(231, 92), (294, 83), (330, 190), (251, 203)]
  single pick sides [0, 11, 0, 0]
  start current -0.02: error: found clear edge points on only 1 of the screen's sides; show something bright on the device and keep the whole screen in view
test lens::tests::measure_frames_in_env_dir ... ok
```

**No λ for this unit.** All six runs (three frames, two starting values) end
in the same error. How to read the lines (`src/screen.rs`,
`find_screen_quad`; read only):

- `single pick` is the detector's choice, the best-scoring candidate. Here it
  is the large wrong outline (candidate line `ui score=0.87 ... area=0.18`),
  and only 8-13 % of one of its sides is backed by edges.
- `kept` is the one screen the edge pass outlines: the panel, with all four
  sides 100 % backed. Its quad is in the detector's 480-pixel-wide working
  frame; times 4.8 it is about (1109,442) (1411,398) (1584,912) (1205,974).
- The detector drops its pick for an outlined screen only when there are two
  or more outlined screens and the pick is none of them, or when the pick
  cuts through one (15-80 % of it inside). Here there is one outlined screen
  and the pick was kept, so the detector counts it as inside the pick.

`lens::measure` then looks for edge points along the sides of that large
outline and finds them on one side only. The error text ("show something bright ...") is therefore not
about the panel's size as such; the fit never got the panel. As it stands,
this rig cannot give a third unit's λ to compare with `IMX708_WIDE.lambda =
-0.02`. For that, the detector would have to return the panel on this view,
or the panel would have to be large in the frame (docs/lens-lambda.md, which
was only read). The constant was not changed.

## Detection at λ -0.02

- **Host, main: the panel is not found without a region.** To see what
  `screen::detect` returns, I added one `println!` of
  `crate::screen::detect(&frame, MIN_SCREEN_AREA, Some(&lens))` to the test
  on the host, ran it, and removed it again (it is not part of this change).
  At λ -0.02, in pixels of the corrected frame:

  | Frame | TL | TR | BR | BL |
  |---|---|---|---|---|
  | `raw1.jpg` | 734,182 | 1229,0 | 1651,931 | 1157,1147 |
  | `raw2.jpg` | 730,187 | 1224,0 | 1651,931 | 1157,1147 |
  | `raw3.jpg` | 734,187 | 1224,0 | 1651,926 | 1162,1147 |

  At -0.0365 the result is the same outline within 15 px. This is the wrong
  outline the unit returns in #2 and #7-9 (TL 744-754,187-192 TR 1229-1234,0
  BR 1637-1642,926-931 BL 1152-1166,1133-1142). So main at -0.02 and the
  unit's old binary agree, and both are wrong on this view.
- **Unit, running binary:** its λ is unknown. With a region or with
  `screen=1` it finds the panel (#3-#5). Main's region and `screen=N` paths
  were not run on these frames; the `kept` line shows that main's edge pass
  outlines the panel, within a few pixels of what `screen=1` returns on the
  unit.
- **Handoff:** a lit portrait panel at 6 % of a dark frame, with a larger
  dark quadrilateral scoring higher as `ui`, is a case where whole-frame
  detection fails. `src/screen*` is held by plan #472, so nothing was changed.
  The three raw frames are the evidence; their checksums are under "Stills".
  They can be taken again from this unit with `take_screenshot raw=true
  quality=95`.

## capture_debug timing (baseline for d-timing)

Running binary, `capture_debug quality=60`, no region and no screen number.
That is the double-detection path of candidate 5 in docs/debug-peak-memory.md.
Each call was measured on the client: from a `date +%s%3N` run alone just
before the call to the arrival of the result (the millisecond stamp in the
name of the file the agent harness saved the image to). Each figure includes
agent and network overhead, so treat them as upper bounds.

| Call | Start (ms) | Result (ms) | Wall time |
|---|---|---|---|
| #7 | 1798396156845 | 1798396177566 | 20.72 s |
| #8 | 1798396179613 | 1798396201535 | 21.92 s |
| #9 | 1798396203049 | 1798396231487 | 28.44 s |

Median 21.92 s. The cause of the slower #9 is unknown (the unit, the network
or the harness). The 17:22 session measured 19.25, 29.70 and 17.88 s the same
way. These figures belong to the old binary. A before/after comparison of the
detect-once fix needs main installed (before) and the fix installed (after).

## Binary left installed

The binary left installed is the one that was running at the start: old, no
`record` tool. Its version and sha256 are unknown, because nothing reachable
reports them. It was never replaced, so there was nothing to put back, and no
`/usr/bin/tailvision.orig` was created.

For the record, the tip builds: `cargo build --release --target
riscv64gc-unknown-linux-musl` at 549dba3 gives a binary with sha256
`3b74b34b105761c40dbbf0d95927aa7f17d4b4f4c6660247e1bcc7d3cf7b48f9`. It was
built on the host and not installed.

## Note for plan #597 a-analysis

#597 asked for a "fixture recorded on a unit with a record tool". **This doc
cannot supply it, because no clips were recorded.** rt1170-01-tailvision still
runs a binary without `record`, and its resource offers only MCP (no ssh, no
flash), so main could not be installed. There are no clip paths or checksums.
The stills above only show the current view. Once recording is possible, use
`region=[1050,340,1650,1040]` or
`manual_corners=[[1119,459],[1398,407],[1582,910],[1206,971]]`, after
checking with `capture_debug` that the rig has not moved again. Until then,
clips have to come from tailvision-01/02 (the tv02 clips #597 waits for), or
from this unit after it is registered with ssh/flash and main is installed.
