# am62p region fixture

Frame of the camera unit tailvision-am62p (Raspberry Pi + Camera Module 3
Wide, IMX708 wide lens), 4608x2592, looking at the AM62P board's LCD (lower
right of the frame, showing the Slint "Shader Effect" demo with a bright
glare spot top left). Purpose: docs/pi-board-check.md handoff 2, a real frame
where the LCD runs off the bottom edge of the frame.

## Files

* `am62p_region_01.jpg`: raw `/shot.jpg` bytes exactly as the camera sent them
  (no re-encode), 4608x2592, 927517 bytes. Fetched 2026-12-15 14:12:53-14:13:00 UTC.
* `am62p_region_debug.jpg`: `/debug.jpg` (lens-corrected frame with the
  auto-detected outline, fetched 14:13-14:14 UTC) scaled to 1152x648. The
  auto outline (no region) covers the whole desk area, not the LCD.
* `am62p_region.json`: hand-checked corners, the region and the MCP reply.

Fetched with `curl` from the task host over HTTP from
`http://tailvision-am62p.example-tailnet.ts.net/shot.jpg` (no key was needed on the
tailnet name; the short name `tailvision-am62p` did not resolve on the host).
The tailvision build was not readable without root (the version endpoint only
answers with the setup-page notice; the service config is not readable by `pi`).

## MCP reply

`take_screenshot region=[1300,950,4050,2592]` at about 14:12 UTC:

    screen 2325x1781 from a 4608x2592 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(1600,1262) TR=(3618,961) BR=(3870,2725) BL=(1570,2383); fills 26% of the frame; 287247 bytes JPEG

BR y=2725 is below the 2592-px frame, as in 2026-10 (BR=(3764,2836)). The
returned image has a black wedge in its bottom-right corner: the area past the
frame edge is sampled as black. The TL/TR of the auto result disagree with the
hand-checked ones (TL y 1262 vs ~1343; TR y 961 vs ~1131): the glare and the
dark bezel make the top edge ambiguous.

## Lens

`lens::for_model("imx708_wide")` gives `IMX708_WIDE` (f = 2.75 mm / 1.4 um =
1964.3 px, lambda -0.0365 default; the unit may have a calibrated lambda,
which was not readable). `Profile::at(4608, 2592, None)`: Pi frames are
full-sensor (the code passes `frame.crop`, none for this mode), centre
(2304,1296), f_out 1865.6 px. Corrected points were computed with
`Lens::undistort` re-implemented in Python.

## Corners (raw camera px, order TL TR BR BL)

Read off zoomed full-resolution crops with a 100 px grid:

| corner | raw | corrected | uncertainty | in raw frame | in corrected frame |
|---|---|---|---|---|---|
| TL | (1598,1345) | (1630.3,1342.8) | 25 | yes | yes |
| TR | (3640,1125) | (3595.1,1130.8) | 20 | yes | yes |
| BR | (3880,2740) | (3868.5,2729.4) | 80 | **no** (148 px below) | **no** (137 px below) |
| BL | (1590,2455) | (1613.8,2416.4) | 35 | yes | yes |

The LCD's bottom-right corner **is cut off by the frame edge**: the whole
bottom edge on the right half and the corner are below row 2592. BR is
extrapolated from the visible right edge (reaches the frame bottom at x~3855)
and the bottom edge's slope (~+0.12, from the slider and labels). The
extrapolated corrected BR (3868,2729) agrees with the MCP reply's BR
(3870,2725) to 5 px, i.e. the detector's BR is a real extrapolation.
The rig has the same property as in 2026-10 (LCD overflows the bottom edge).

## Only read

The unit was only read: HTTP GET /shot.jpg and /debug.jpg, the MCP
take_screenshot and capture_debug tools, and one ssh `curl` probe of its own
HTTP port (401) and a directory listing. No install, no binary swap or copy,
no restart, no sudo, no tap/type or other input.
