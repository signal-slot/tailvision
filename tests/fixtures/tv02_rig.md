# tailvision-02 rig fixtures

Frames of the farm unit tailvision-02 (LicheeRV Nano W + Raspberry Pi Camera
Module 3 Wide, IMX708 wide lens), 2304x1296, looking at two small screens that
each fill about 1-2 % of the frame:

* `m5stack`: the LCD of an M5Stack Core Basic (320x240, 40.8 x 30.6 mm, 4:3),
  showing a dark UI (title bar, yellow line chart, bar chart, circle).
* `frdm`: the Arduino-shield TFT on an FRDM-MCXA153, a 4:3 panel showing a
  blank lit (grey) screen. Its long side is vertical on the board, so in the
  frame it is rotated about 55 degrees.

The camera did not move between frames; the plastic box and the boards are
fixed. The M5Stack's UI is static (the four frames show the same picture).

## Files

* `tv02_01.jpg` .. `tv02_04.jpg`: raw `/shot.jpg` bytes exactly as the camera
  sent them (no re-encode), 2304x1296, 0.70-0.72 MB each. Taken on 2026-12-13
  (UTC) at 04:15, 04:18, 04:21 and 04:23, about three minutes apart.
* `tv02_baseline_debug.jpg`: `/debug.jpg` of the unmodified detector at
  04:24, scaled down to 1152x648 (the debug image is the lens-corrected frame,
  so its top and bottom edges are curved). It numbers four screens from the
  left, none of them a panel: 1 = the white device/box area at the left, 2 =
  a desk/cable area at the bottom left, 3 = the upper half of the plastic box
  (with the M5Stack inside), 4 = the lower half of the box (with the FRDM
  board inside; this is the one the outline is drawn on, green with the
  big red top-left dot). Neither panel has an outline of its own.
* `tv02_rig.json`: the hand-checked corners (below).

The frames were fetched over HTTP from the unit itself (`curl` on the unit,
Bearer key of its own config; the host running the task cannot resolve the
name `tailvision-02`), so the bytes are the camera's.

## Lens

Read from `src/main.rs`/`src/lens.rs` and the unit: the camera model contains
`imx708_wide`, so `lens::IMX708_WIDE` ("Camera Module 3 Wide", sensor 4608x2592,
f = 2.75 mm / 1.4 um) is applied. The unit's log says
`correcting lens distortion lens="Camera Module 3 Wide" lambda=-0.0365`; its
`/var/lib/tailvision/config.json` holds only `mcp_key` (no measured
`lens_lambda`), `/etc/default/tailvision` does not exist, and tailvision runs
with no arguments (no `--lens-lambda`). So: profile `IMX708_WIDE`, lambda =
the default -0.0365 (`null` in the json), `ScalerCrop` none (the LicheeRV
backend gives no crop). The json corners are in RAW frame pixels (the JPEG
as stored), before `lens.undistort`.

## Corner order and convention

`raw` = [TL, TR, BR, BL] in image terms: clockwise on screen (y down), starting
at the corner with the smallest x+y (what `Quad::ordered` does). For the
rotated FRDM panel TL is therefore its left-most/upper corner, not its
"logical" top-left. Coordinates are pixel-edge coordinates in the sense
x = column index of the pixel centre (i.e. a pixel centre has integer x).

## How the corners were found

Scripts were kept outside the repository. For each panel: a rough quad was
picked by eye on 3-8x enlarged crops with contrast stretch and gamma lift;
then for each side 25 profiles perpendicular to it (excluding 15 % at each
end) were sampled bilinearly (0.25 px step, Gaussian sigma 1 px), the
position of the strongest gradient of the right sign was taken in each, the
line was fitted (total least squares with outlier trimming) and the corners
are the intersections of neighbouring lines. Every corner was then drawn on
the crop and checked by eye. Each frame was measured separately.

### frdm (uncertainty 1.0 px per corner)

The edge is the lit grey area against the light rim of the touch glass
(the sign-matched gradient, inner edge of the rim); line-fit residuals were
0.1-0.16 px on all four sides in every frame, and the shape is 4:3 after the
oblique view (side lengths 248 and 183 px, ratio 1.36). A darker diagonal
strip on the right side of the grey area is a reflection inside the lit area
and is included. Corner positions agree across the four frames within
0.2 px in x and 0.6 px in y (frame 4 is about 0.5 px lower than the others;
noise or a tiny camera shift; inside the uncertainty).

### m5stack (uncertainty 3.5 px per corner; DERIVED, not seen)

The LCD edges are NOT visible: the camera is overexposed against the white
wall (black bezel about 100-140 of 255, glow of the backlit black UI about
140-170), the backlight bleed fades smoothly across the glass and there is no
step at the LCD boundary on the top, left or right. The corners are therefore
constructed, and the construction was checked against what is visible:

1. The front face (54 x 54 mm rounded square) was fitted by the same
   line-fit procedure on the inner edge of its light rim (residuals
   0.1-0.6 px, 1.8 px on the bottom side in frame 2; the right side was fitted
   at the inner edge of the dark side wall visible there). The face corners
   agree across frames within 0.7 px.
2. The LCD (40.8 x 30.6 mm, 320x240) is placed inside the face: centred
   horizontally (6.6 mm bezel each side), and vertically placed by the UI,
   whose title bar touches the top row and the charts touch the bottom
   (UI extent 109 px high against 113 px expected for the LCD): the LCD is
   shifted up by 0.033 of the face height (1.8 mm) relative to centred.
   Mapping is bilinear in the face quad.
3. Checks: (a) the title bar starts exactly at the predicted left edge (to
   about 1 px); (b) the face width / LCD width measured (201/153 px) equals
   54/40.8 mm to 1 %; (c) the UI fits inside the quad to within 2-3 px on all
   sides (the title bar pokes out about 2 px at the top, the circle about 4 px
   at the bottom right); (d) the lit/dark transition below the UI lies a few
   px under the predicted bottom edge.
   The vertical position (top and bottom edges) is the weakest part: it assumes
   that the UI is flush with the LCD top and bottom rows, hence +-3.5 px
   total. The horizontal position assumes the LCD is centred in the face.

A detector that finds the LCD by its own edges should be judged against
these with that uncertainty in mind; the face rectangle (the "bezel"
outline the current detector returns) has about 2.4x the area and its corners are 10-30 px away
from these corners.

## Cross-frame agreement

Largest deviation of any corner coordinate from its four-frame mean:
m5stack 0.7 px, frdm 0.6 px. No frame needed a different correction.

## Scoring detection on these fixtures

`src/screen/rig_tests.rs` loads the four frames and this truth, maps the
corners to corrected-frame coordinates with `IMX708_WIDE` (lambda -0.0365, no
crop), runs `detect_all` with the default `min_area_ratio` (0.05) and no
region, matches each detection to a panel (centroid within one panel side,
area within 4x) and prints a table: fixture, panel, max corner error in px at
2304x1296 (over the four cyclic corner orderings), unmatched (false)
candidates, detections.

    cargo test tv02 -- --include-ignored --nocapture

`tv02_finds_exactly_the_two_panels` and `tv02_corners_within_2px` are
`#[ignore]`d until the detector meets them (two panels, no other candidates,
every corner within 2 px); `tv02_truth_parses_and_is_sane` and
`tv02_matching_helpers` run in plain `cargo test`. Today's table: both panels
"missed", 3-4 false candidates per frame. Reusable helpers (`load_truth`,
`score_frame`, `match_screens`, `corner_error`) are `pub(super)` in that
module. The M5Stack's top and bottom edges are only good to 3.5 px (see
above), so 2 px there is a planner decision.
