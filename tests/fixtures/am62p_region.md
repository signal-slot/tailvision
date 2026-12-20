# am62p region fixture

Frame of the camera unit tailvision-am62p (Raspberry Pi + Camera Module 3
Wide, IMX708 wide lens), 4608x2592, looking at the AM62P board's LCD (lower
right of the frame, showing the Slint "Shader Effects" demo). Purpose:
docs/pi-board-check.md handoff 2, a real frame where the LCD runs off the
bottom edge of the frame.

## Files

* `am62p_region_01.jpg`: raw `/shot.jpg` bytes exactly as the camera sent them
  (no re-encode), 4608x2592, 1192335 bytes. Fetched 2026-12-15 15:33:32-15:33:41 UTC.
* `am62p_region_debug.jpg`: `/debug.jpg` (lens-corrected frame with the
  auto-detected outline, fetched 15:33:41-15:34:51 UTC) scaled to 1152x648.
* `am62p_region.json`: hand-checked corners, the region and the MCP reply.

Fetched with `curl` from the task host over HTTP from
`http://tailvision-am62p.<tailnet>.ts.net/shot.jpg`, over the tailnet with the
access the lease provided (the short name `tailvision-am62p` did not resolve
on the host). The tailvision build was not readable without root.

## MCP reply

`take_screenshot region=[1300,950,4050,2592]` at about 15:35 UTC:

    screen 2295x1582 from a 4608x2592 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(1609,1366) TR=(3612,1135) BR=(3853,2698) BL=(1581,2369); fills 23% of the frame; 342956 bytes JPEG

BR y=2698 is below the 2592-px frame, as in 2026-10 (BR=(3764,2836)). The
returned image has a black wedge in its bottom-right corner: the area past the
frame edge is sampled as black. The other three corners agree with the
hand-checked ones (below, corrected px) to within ~25 px.

## Lens

`lens::for_model("imx708_wide")` gives `IMX708_WIDE` (f = 2.75 mm / 1.4 um =
1964.3 px, lambda -0.0365 default; the unit may have a calibrated lambda,
which was not readable). `Profile::at(4608, 2592, None)`: Pi frames are
full-sensor (the code passes `frame.crop`, none for this mode), centre
(2304,1296), f_out 1865.6 px. Corrected points were computed with
`Lens::undistort` re-implemented in Python.

## Corners (raw camera px, order TL TR BR BL)

Read off 1:1 full-resolution crops (500 px windows around each corner):

| corner | raw | corrected | uncertainty | in raw frame | in corrected frame |
|---|---|---|---|---|---|
| TL | (1590,1365) | (1622.5,1361.9) | 20 | yes | yes |
| TR | (3638,1132) | (3593.0,1137.5) | 20 | yes | yes |
| BR | (3857,2716) | (3843.5,2703.7) | 80 | **no** (124 px below) | **no** (112 px below) |
| BL | (1566,2420) | (1590.9,2382.1) | 30 | yes | yes |

The LCD's bottom-right corner **is cut off by the frame edge**: the right edge
reaches row 2592 at x~3845 and the corner is below it. BR is extrapolated from
the visible right edge and the bottom edge's slope (~+0.13, measured from the
visible left part). The rig has the same property as in 2026-10 (the LCD
overflows the bottom edge); it moved by ~20 px since an earlier capture the
same day, the LCD is not fully inside the frame.

## Only read

The unit was only read: HTTP GET /shot.jpg and /debug.jpg and the MCP
take_screenshot tool. No install, no binary swap or copy, no restart, no
sudo, no tap/type or other input.

## Result (handoff 2 of docs/pi-board-check.md; host test)

`src/screen/region_edge_tests.rs`, tests `am62p_*` (`cargo test screen::region_edge_tests::am62p`,
~8 s in debug), run `detect_in(frame, [1300,950,4050,2592], Some(&lens))` and
`rectify` (default options) on `am62p_region_01.jpg` with `IMX708_WIDE.at(4608, 2592, None)`.

* Corners: TL (1627.6,1363.2), TR (3588.3,1137.0), BR (3859.0,2729.5), BL (1592.7,2368.6)
  against hand-checked (1622.5,1361.9), (3593.0,1137.5), (3843.5,2703.7), (1590.9,2382.1):
  off by 5, 5, 30, 14 px, within the stated uncertainty plus 12 px.
* **Extrapolated, not clamped**: BR lies 137 px below the 2592-px frame (hand-checked: 112), as
  the board's BR=(3853,2698) did. The quad is kept as detected.
* **No black wedge**: about 62k output pixels sample past the frame edge; all take the nearest
  edge pixel; zero pure-black pixels, none along the output borders. A region running past the
  bottom and right edges also gives no black.
* **No fault in the host code**: nothing in src/ changed. The black wedge in the MCP reply is
  therefore from the older binary on the unit (the fix `EDGE_PAD`/edge fill is not deployed
  there); this is not confirmed.
* Host result only. Board behaviour stays unchecked until root on tailvision-am62p allows a
  binary swap (pi-board-check section 6).
