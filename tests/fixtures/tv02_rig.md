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

### frdm (superseded, see "FRDM re-measurement" below)

The first recording put the edge at the white rim against the thin dark line
(the falling edge, i.e. the OUTER edge of the dark line), included the darker
strip along the right side as "a reflection inside the lit area", and called
the 248 x 183 px quad 4:3. Both points were wrong under the agreed
convention: the corners now in the json are the re-measured ones described in
the next section.

### m5stack, first recording (superseded, see "M5Stack re-measurement" below)

This section describes the first corners (uncertainty 3.5 px per corner;
DERIVED, not seen). They are kept here for the record; the corners now in
the json are the re-measured ones.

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

## M5Stack re-measurement (active area, from the glow of the LCD's black)

### What is measured

The first recording said that the LCD's edges are not visible. They are,
faintly: the LCD's black is lit from behind and the bezel's is not, so the
active area is a rectangle 6-30 grey levels lighter than the glass around
it (left side about 20, right 10-19, bottom 8-30, top about 15). A single
pixel's noise is of that size, which is why it does not show in a crop, but
averaged along a side and over the four frames the step is clean: outside
level, a dip, the step, an overshoot (the camera's sharpening, the same
shape on all four sides), then the inside level. The corners are the
intersections of the lines through that step.

It is the active area and not the UI's extent or the window in the bezel:

* The UI does not reach it on three sides. In LCD pixels of the fitted
  rectangle (read off the rectified picture, so to a pixel or two) the
  title text starts at x = 4 and the charts at x = 10 to 14, the line
  chart ends at x = 301 (19 px, 9 px of the frame, short of the right
  edge), the bar chart's base is at y = 222 and the circle's lowest point
  at y = 227 (13 px, 6 px of the frame, above the bottom edge).
* On the top the title text's first row is on the fitted line: the
  luminance-200 crossing of the text's top lies within about 1 frame px
  of it along the whole title (x = 4..240), and the step itself is seen to the
  right of the title (x = 250..318). Two different features give the same
  line.
* The rectangle is 4:3 without that having been asked of it (below).

The first recording's corners were off by 5 px at the top (TL, TR), 8-9 px
at the right (TR, BR) and 9-10 px at the bottom (BR, BL): its quad was
5 % too small, because the face rectangle it was built from (inner edge of
the light rim, inner edge of the side wall on the right) is not the 54 mm
outline. That is what the circle reaching 6 px past its bottom edge showed.

### Method

`tools/tv02-truth/fit_m5.py` (python3, numpy, Pillow; no arguments; reads
the four fixture JPEGs) does all of it and prints every number below.

    python3 tools/tv02-truth/fit_m5.py

1. Luminance = mean of R, G and B of the raw JPEG. The four frames are
   averaged (the camera and the boards did not move; see "shift" below).
2. Starting from a rectangle picked by eye on a contrast-stretched crop,
   each side is cut into runs of 8 LCD px (3.9 frame px) along it, leaving
   out the stretches where a bright UI shape or the dark ring the camera's
   sharpening draws around it comes within about 10 LCD px of the edge
   (the list `RUNS` in the script: the title text, the line chart's ends,
   the bar chart, the circle, and a bright speck outside the bottom right
   corner). That leaves 16 runs on the left, 24 on the right, 27 on the
   bottom and 8 on the top (x = 250..318 only: the title covers the rest).
3. In each run the profile across the side is sampled bilinearly every
   0.25 LCD px from 14 px outside to 14 px inside, averaged along the run
   and smoothed (Gaussian, sigma 2 LCD px = 1 frame px). The edge point is
   the strongest inward-rising gradient within 5 LCD px of the current
   line, refined by a parabola.
4. The points are mapped to undistorted coordinates (IMX708_WIDE as in
   `src/lens.rs`: f = 982.14 px, centre 1152,648, lambda -0.0365) and a line
   is fitted per side (total least squares, points beyond 2.5 robust sigma
   dropped). Left, right and bottom are free fits. The top's 8 runs span
   only 33 frame px, too short for a direction, so the top line is held to
   pass through the vanishing point a rectangle's top must have under this
   lens (the point of the bottom line orthogonal to the vanishing point of
   the left and right lines); its offset is fitted. The fit without that
   constraint is printed too.
5. Neighbouring lines are intersected, the corners mapped back to raw
   pixels, and steps 2-4 repeated twice from the new rectangle.
6. Shift: the picture sits a little differently from frame to frame. The
   centroid of the UI's white circle (luminance above 200) against the
   mean frame's gives each frame's shift: tv02_01 +0.01, -0.26; tv02_02
   -0.05, -0.11; tv02_03 -0.10, -0.09; tv02_04 +0.12, +0.51 px (dx, dy).
   The FRDM's corners show the same +0.5 px in y on tv02_04. The json holds
   the mean fit plus the frame's shift, rounded to 0.1 px.

### Numbers (all four frames were used)

Fit on the mean of the four frames, raw px:
TL 899.54, 219.88; TR 1055.60, 204.57; BR 1069.42, 320.67; BL 913.85, 336.85.

| side | runs kept | line residual rms | standard error of the line |
| --- | --- | --- | --- |
| left | 16 of 16 | 0.60 px | 0.16 px |
| right | 24 of 24 | 0.59 px | 0.12 px |
| top | 6 of 8 | 0.29 px | 0.14 px |
| bottom | 26 of 27 | 0.70 px | 0.14 px |

Checks:

* 4:3. Side lengths in corrected px: top 158.37, bottom 157.39, left
  120.17, right 119.02. Ratio of the image sides 1.3202; metric aspect
  (the rectangle's, from the homography under this lens) 1.3375, against
  1.3333. The 1 % between the two is the panel's tilt, which a 158 px quad
  gives only roughly; either way the rectangle is 4:3 to about 1 %, which
  is 1.2 px on its height.
* Top line without the rectangle constraint: TL 899.62, 220.51 and
  TR 1055.59, 204.51, so 0.63 px and 0.06 px from the constrained fit.
* Title text: see "What is measured".
* Parts of the data (the same fit, one round from the mean fit; distance
  of each corner from the mean fit, px):

| data | TL | TR | BR | BL |
| --- | --- | --- | --- | --- |
| tv02_01.jpg alone | 2.80 | 0.53 | 0.59 | 0.96 |
| tv02_02.jpg alone | 2.23 | 0.55 | 1.88 | 0.91 |
| tv02_03.jpg alone | 1.73 | 0.40 | 0.69 | 0.37 |
| tv02_04.jpg alone | 1.99 | 0.75 | 1.59 | 0.30 |
| frames 1+2 | 2.43 | 0.61 | 0.81 | 0.45 |
| frames 3+4 | 0.30 | 0.48 | 0.63 | 0.50 |
| frames 1+3 | 1.16 | 0.23 | 0.25 | 0.67 |
| frames 2+4 | 2.03 | 0.45 | 1.53 | 0.23 |

  A single frame is noisy (the step is about one pixel's noise), most at
  TL, which is 120 frame px from the nearest run of the top edge. That is
  the measurement's noise on part of the data, not a movement of the panel:
  the circle's centroid moves 0.5 px at most.
* The detector (`refine::glow_edges`), which looks for the same step with a
  different estimator on single frames and does not use the rectangle
  constraint, lands 0.1-1.3 px from these corners (whole frame; the
  table of `cargo test tv02 -- --nocapture`).

### Uncertainty

`uncertainty_px` = [TL 2.0, TR 1.5, BR 1.5, BL 1.5].

The lines themselves are good to 0.12-0.16 px, so a corner to about 0.3 px
by the fit alone. The stated values are larger because of what the fit
does not show: where in a blurred, sharpened step the panel's last pixel
row is (about 0.5 px); the 1 % of the 4:3 check (0.6 px per edge if it is
an error of these edges); the halves of the data, which differ from the
whole by up to 1.5 px at BR and 2.4 px at TL, so that the whole is trusted
to about half of that there plus the 0.6 px between the two top fits. TL
is the weakest corner, for the reason given above.

Not covered by these numbers: the reading that the lit rectangle is the
active area (see "What is measured" for why it is taken so). If the
window in the bezel were what glows, the true corners would be inside
these by the window's margin on every side. A frame of the screen filled
white would settle that. It cannot be taken any more: the unit is retired.

### Old -> new corners (raw px; delta = new - old)

| frame | corner | old x, y | new x, y | dx, dy | dist |
| --- | --- | --- | --- | --- | --- |
| tv02_01.jpg | TL | 899.4, 214.4 | 899.6, 219.6 | +0.2, +5.2 | 5.2 |
| tv02_01.jpg | TR | 1047.8, 200.2 | 1055.6, 204.3 | +7.8, +4.1 | 8.8 |
| tv02_01.jpg | BR | 1061.9, 312.4 | 1069.4, 320.4 | +7.5, +8.0 | 11.0 |
| tv02_01.jpg | BL | 912.9, 326.9 | 913.9, 336.6 | +1.0, +9.7 | 9.8 |
| tv02_02.jpg | TL | 899.5, 214.7 | 899.5, 219.8 | +0.0, +5.1 | 5.1 |
| tv02_02.jpg | TR | 1048.1, 200.3 | 1055.5, 204.5 | +7.4, +4.2 | 8.5 |
| tv02_02.jpg | BR | 1061.6, 311.5 | 1069.4, 320.6 | +7.8, +9.1 | 12.0 |
| tv02_02.jpg | BL | 912.9, 327.5 | 913.8, 336.7 | +0.9, +9.2 | 9.2 |
| tv02_03.jpg | TL | 899.6, 214.7 | 899.4, 219.8 | -0.2, +5.1 | 5.1 |
| tv02_03.jpg | TR | 1048.1, 200.2 | 1055.5, 204.5 | +7.4, +4.3 | 8.6 |
| tv02_03.jpg | BR | 1061.6, 311.8 | 1069.3, 320.6 | +7.7, +8.8 | 11.7 |
| tv02_03.jpg | BL | 912.9, 327.8 | 913.7, 336.8 | +0.8, +9.0 | 9.0 |
| tv02_04.jpg | TL | 899.7, 215.1 | 899.7, 220.4 | +0.0, +5.3 | 5.3 |
| tv02_04.jpg | TR | 1048.4, 200.8 | 1055.7, 205.1 | +7.3, +4.3 | 8.5 |
| tv02_04.jpg | BR | 1061.8, 312.7 | 1069.5, 321.2 | +7.7, +8.5 | 11.5 |
| tv02_04.jpg | BL | 913.0, 328.1 | 914.0, 337.4 | +1.0, +9.3 | 9.4 |

The old uncertainty was 3.5 px on every corner. Every corner moved by more
than that.

## FRDM re-measurement (active area, inner edge of the dark line)

### Convention

The FRDM panel (Waveshare 2.8inch shield TFT, ST7789, 320x240, active area
57.6 x 43.2 mm, 4:3) is outlined by its ACTIVE AREA. Across each side the
image shows, from outside in: the white frame of the touch glass, a thin dark
line (about 2 px, minimum 145-175 of 255), then the lit grey area. A corner is
the intersection of the lines through the INNER edge of that dark line, i.e.
the rising (dark -> grey) step, on all four sides. The dark line itself is
not part of the panel.

The darker strip: along the side from TR to BR (the right-hand short side in
the image; corners TR and BR) there is a band about 13 px wide (about 3 mm)
inside the dark line, uniformly darker than the rest (about 185 against
195 mean grey), of constant width along the whole side, bounded on its inner
side by a second thin dark line followed by a light line. It is treated as
OUTSIDE the active area (a non-active margin of the module on that side, not a
reflection), and the TR-BR side is put at the inner edge of that second dark
line. The reason is the 4:3 check (metric aspect after undistortion, see
Method):

| TR-BR side placed at | aspect long/short (frames 1-4) |
| --- | --- |
| old corners (outer edge of the first dark line, strip included) | 1.379-1.380 |
| inner edge of the first dark line (strip included) | 1.395-1.400 |
| inner edge of the strip's dark line (strip excluded, **used**) | 1.307-1.312 |
| outer edge of the strip's dark line (strip excluded) | 1.324-1.332 |

Including the strip is 5 % off 4:3, which is the strip's own width (about 12 px
of the long side). Excluding it is within 2 %. The strip's own dark line is a
weak feature (185 -> 175 -> 200 -> 194). Its outer (falling) flank would give
almost exactly 4:3, but it fits badly (line residual 0.6-1.2 px against
0.2-0.4 px). Its inner (rising) flank is the same kind of edge as on the
other three sides, so the convention picks it. The remaining -1.7 % (about
3-4 px on the 227 px long side, or 3 px on the short side) is not resolved by
these frames. That is why the uncertainties below are larger than the fit
precision. **This frame set is ambiguous on that side.** A frame with
content drawn to the panel's edge pixels (or the lit-screen method used for
the M5Stack) would settle it.

### Method

Scripts were kept outside the repository (python3 + numpy + PIL). For every
frame, on the raw JPEG (luminance = mean of R, G and B):

1. For each side of the stored quad, 40 profiles were sampled perpendicular to
   the side, evenly spaced over the middle 76 % of its length. They were
   bilinear, with a 0.1 px step, averaged over 3 px along the side and smoothed
   with a Gaussian of sigma 0.8 px.
2. In each profile the strongest gradient of the expected sign was found in a
   window: dark -> grey (rising inward) at +1.6..+5 px from the old edge for the
   inner edge of the dark line, and at +16..+21 px for the TR-BR side (the
   strip's line). The position was refined to sub-pixel by a parabola through
   the gradient peak.
3. The edge points were mapped to undistorted normalised camera coordinates
   (IMX708_WIDE: f = 982.14 px, centre 1152,648, lambda -0.0365, the model in
   `src/lens.rs`). A straight line was fitted there (total least squares,
   iterative trimming at 2.5 robust sigma), neighbouring lines were
   intersected, and the corners were mapped back to raw pixels.
4. The aspect was checked by back-projection: the two vanishing points give the
   plane's directions (they are orthogonal to 0.02-0.26 deg, a check on the lens
   model), the four corner rays are intersected with that plane, and the
   rectangle's long/short ratio is computed (the panel is tilted about 4 deg
   to the optical axis).
5. Checks: the same procedure with the falling edge (white -> dark) reproduces
   the OLD corners to 0.2 px, so the old values were the outer edge of the dark
   line. Line residuals for the new corners are 0.2-0.4 px per side. Varying
   the number of profiles (30/40/60) and the end trim (8/12/18 %) moves no
   corner by more than 0.23 px. The new corners agree across the four frames
   to 0.4 px in x and 0.6 px in y. The quads were drawn on 10x crops of the
   four corners and checked by eye: the new lines lie on the inner edge of
   the dark line, and the strip lies outside the TR-BR line.

New image side lengths are about 227 / 176 / 226 / 174 px (TL-TR, TR-BR,
BR-BL, BL-TL); metric aspect 1.307-1.312.

### Uncertainty

`uncertainty_px` = [TL 1.5, TR 2.5, BR 2.5, BL 1.5]. The fit itself is good
to about 0.3 px. The larger values cover two things: which flank of a blurred,
sharpened dark line is the pixel boundary (about 1 px), and the unexplained
1.7 % from 4:3. On the TR-BR side they also cover the strip interpretation
(the outer flank of the strip's line is 2.5-3 px further out). If the strip
turns out to be active area after all, TR and BR move about 13 px outward
along the long sides (for frame 1, inner edge of the first dark line:
TR 1059.6,472.5 and BR 1153.0,622.4). Those values are not within the stated
uncertainty.

### Old -> new corners (raw px; delta = new - old)

Every corner moved by more than 0.5 px, so every frdm entry was replaced.

| frame | corner | old x, y | new x, y | dx, dy | dist |
| --- | --- | --- | --- | --- | --- |
| tv02_01.jpg | TL | 850.9, 602.0 | 854.9, 603.2 | +4.0, +1.2 | 4.2 |
| tv02_01.jpg | TR | 1060.4, 468.6 | 1046.5, 480.8 | -13.9, +12.2 | 18.5 |
| tv02_01.jpg | BR | 1157.1, 624.0 | 1139.9, 630.5 | -17.2, +6.5 | 18.4 |
| tv02_01.jpg | BL | 946.9, 754.3 | 948.1, 749.7 | +1.2, -4.6 | 4.8 |
| tv02_02.jpg | TL | 850.9, 602.1 | 854.9, 603.2 | +4.0, +1.1 | 4.1 |
| tv02_02.jpg | TR | 1060.5, 468.5 | 1046.3, 481.0 | -14.2, +12.5 | 18.9 |
| tv02_02.jpg | BR | 1157.2, 624.1 | 1140.1, 630.7 | -17.1, +6.6 | 18.3 |
| tv02_02.jpg | BL | 946.9, 754.6 | 947.7, 750.0 | +0.8, -4.6 | 4.7 |
| tv02_03.jpg | TL | 850.9, 602.1 | 854.6, 603.0 | +3.7, +0.9 | 3.8 |
| tv02_03.jpg | TR | 1060.3, 468.8 | 1047.0, 481.2 | -13.3, +12.4 | 18.2 |
| tv02_03.jpg | BR | 1157.1, 624.0 | 1139.5, 630.7 | -17.6, +6.7 | 18.8 |
| tv02_03.jpg | BL | 946.9, 754.5 | 948.0, 750.0 | +1.1, -4.5 | 4.6 |
| tv02_04.jpg | TL | 850.8, 602.6 | 854.7, 603.8 | +3.9, +1.2 | 4.1 |
| tv02_04.jpg | TR | 1060.5, 469.3 | 1046.9, 481.4 | -13.6, +12.1 | 18.2 |
| tv02_04.jpg | BR | 1157.4, 624.8 | 1139.9, 631.1 | -17.5, +6.3 | 18.6 |
| tv02_04.jpg | BL | 947.0, 755.0 | 948.2, 750.7 | +1.2, -4.3 | 4.5 |

TL and BL move about 4-5 px: the dark line's width plus about 1 px on
each of the two sides through them. TR and BR move about 18 px, mostly the
strip (about 15 px along the long sides) plus the dark line.

## Cross-frame agreement

Largest deviation of any corner coordinate from its four-frame mean:
frdm 0.6 px (re-measured corners, each frame measured separately);
m5stack 0.5 px (re-measured corners: one fit on the mean of the frames,
plus each frame's measured shift, see its section).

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
module. Since the M5Stack's corners were re-measured (1.5-2 px), both
panels are held to 2 px; that paragraph's "ignored" and "today's table"
describe the state when the fixtures were recorded.
