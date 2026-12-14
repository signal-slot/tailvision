# Case

A printed case for the unit: Raspberry Pi Zero W (or Zero 2 W) with Camera
Module 3. It is meant to hang lens-down over a panel like a document camera,
held by whatever cheap arm is at hand: the back and the ends are flat so a
phone-holder clamp can grip it lengthwise or a rubber band can hold it. The
only openings are the USB port that powers the unit and the microSD slot.

`case.py` is the model (parameters at the top), `stl/` the printed parts,
`preview.png` a render. A variant for the LicheeRV Nano W is further down;
it has not been printed or fitted yet. Dimensions come from the official Zero and Camera
Module 3 drawings; the script also checks that a mock Pi and camera clear
the walls, tubes and bosses.

![preview](preview.png)

## Parts

| | |
|---|---|
| `stl/body.stl` | Pi on four pegs rising from the floor, openings for the USB port and the microSD, a 6 mm pocket at the camera end where the cable U-turns, flat back |
| `stl/lid.stl` | carries the camera lens-out on four pegs and two clips; snaps into the body, and four posts hold the Pi down on the body's pegs |

`stl/body-header.stl` and `stl/lid-header.stl` are the same case for a Pi with the 2x20 pin header soldered on (Zero WH): 19.8 mm thick instead of 13.7. The Pi sits 1.8 mm higher so the solder tails clear the floor. The lid sits 4.3 mm higher so the header pins clear the camera clip. The lens window is 0.8 mm off centre toward the USB side, so the camera's back connector clears the header. `preview-header.png` is its render. The header stays inside; there is no opening for it.

No screws. Besides the Pi and the camera:

- Raspberry Pi Zero camera cable, 38 mm (the short one sold for the Zero case).

Outer size 75 × 35 × 13.7 mm (19.8 mm with the pin header). The lens housing stands 0.7 mm proud of the lid and the lens tip 4.3 mm, so do not lay the unit lens down on a hard desk. The bottom is flat and closed.

## Printing

No supports. PLA or PETG, 0.2 mm layers, 3 walls. The snap ridges, the camera clips and the pegs are small: 0.4 mm nozzle, no "elephant foot" compensation on the lid's lip.

- `body.stl` open side up, as exported.
- `lid.stl` outer face down, as exported; the four 8.3 mm posts and the clips print upward.
- `body-lichee.stl` and `lid-lichee.stl` the same way. The lid's four posts are 12.2 mm tall and 2.6 mm thick; give them a minimum layer time so the thin tops cool.

## Assembly

1. Press the Pi onto the four pegs, USB port at the opening, microSD slot at the end wall (the card goes in and out through it). Mini HDMI and PWR IN are closed. The camera connector end faces the pocket.
2. Press the camera onto the lid's four pegs, lens through the window, connector edge toward the pocket end of the lid, until the two clips snap over its long edges.
3. Plug the 38 mm cable into the Pi (contacts toward the board), fold it up and back over the Pi edge, plug it into the camera (contacts toward the camera board).
4. Lower the lid, lip inside the walls, and press the long sides until the ridges click into the wall grooves. The posts land on the Pi around its holes. To open, pry a long side up at an end.

## Mounting with cheap parts

- A clip-on flexible-arm phone holder (100-yen shops sell them for a few hundred yen): clamp the base to the desk or shelf and let the phone clamp grip the case end to end (75 mm, within the usual 55–85 mm range).
- A tall wire book stand: lash the case to the top with a rubber band, panel at the bottom.

## LicheeRV Nano W variant (not printed, not fitted)

**This variant has NOT been printed and has NOT been fitted to a real board or camera.** It exists only as a model: every number comes from the published drawings listed below or is marked as an assumption, and the only checks are the mock-ups in `case.py` and manifold3d. Print one and fit a board before relying on it.

![preview](preview-lichee.png)

For a Sipeed LicheeRV Nano W (the Wi-Fi model) with a Camera Module 3 or Camera Module 3 Wide. The concept is the same as the Pi case: a body and a lid, a snap fit, no screws and no supports, a flat back and ends, and the lens window in the lid.

| | |
|---|---|
| `stl/body-lichee.stl` | The board rests on two rails under its long edges, between side ridges, with stops at the USB end. The Nano has no mounting holes for pegs. One opening in the USB end wall takes the USB-C plug (an overmold up to 12 × 6.5 mm) and, below the board, the microSD card. A 3.2 mm hole in the other end lets the Wi-Fi antenna out. |
| `stl/lid-lichee.stl` | Carries the camera lens-out on four pegs and two clips, as the Pi lid does. Snaps into the body. Four posts stop 0.2 mm above the board's corners and keep it on the rails. |

Outer size 40.6 × 34.2 × 18.8 mm. The lens window is 0.98 mm off centre toward the antenna end, at x 17.3 of 40.6. The window is the same 11.6 mm square as on the Pi case, so it fits both cameras: the 10.8 mm housing is the same on both. The housing stands 0.9 mm proud of the lid on the Wide (0.7 on the standard). The lens tip stands 5.6 mm proud on the Wide (4.3 on the standard).

Besides the board and the camera:

- **Camera cable**: Raspberry Pi's camera cable for the Zero, 15-pin to 22-pin, 38 mm. The Nano's camera connector (FPC3) is a 22-pin 0.5 mm connector that takes the cable **from above** (vertical entry). According to `lichee/README.md`, the 22-pin end goes straight in, with the Pi Zero's pin order. Sipeed's schematic lists an "RPi 2lan Camera" configuration for FPC3. Sipeed's own "Raspberry Pi 15-pin to LicheeRV 22-pin" adapter cable is listed as "coming soon" on its wiki, and its size is not published. The model has room for a path of 27.5 to 38.2 mm, so the 38 mm cable fits and longer ones do not.
- **Wi-Fi antenna** with an IPEX4 (MHF4) plug. On the W board, the antenna connector RF1 is the only antenna path; the schematic has no antenna on the board itself. Sipeed's pages do not say whether one comes in the box.

Assembly:

1. Thread the antenna's IPEX4 plug from outside through the hole in the end wall, away from the USB opening. Press it onto RF1 at the board's antenna end, while the board is still out of the body. Then lower the board onto the rails: USB-C at the opening, components up. The antenna stays outside, for example stuck to the flat back with its adhesive.
2. Press the camera onto the lid's four pegs: lens through the window, connector edge toward the antenna end of the lid. Push until the two clips snap over its long edges.
3. Plug the cable's 22-pin end straight down into FPC3, the same way round as on a working bench unit (see `lichee/README.md`). Plug the 15-pin end into the camera, contacts toward the camera board.
4. Fold the lid over. The cable runs from FPC3 toward the antenna end under the camera, U-turns near the end wall and goes back into the camera's connector. Press the long sides until the ridges click.
5. Push the microSD card in through the opening under the USB-C port, contacts first and facing the board. Seated, its end is about 1.7 mm inside the wall's outer face, so take it out with a fingernail or tweezers. That depth is an assumption (see below).

Checks: `python3 case.py` prints the overlap checks for a mock board, camera and cable, and manifold3d's numbers for both solids. `python3 check_stl.py` reloads the written STL files and checks each one: watertight (NoError), one body, positive volume. Results as generated:

| | |
|---|---|
| body-lichee / lid-lichee | NoError, 1 body each; 5887.5 / 3270.6 mm³ |
| body to board parts (underside parts to the floor) | 0.48 mm |
| body to PCB edge | 0.40 mm |
| lid to board parts | 0.56 mm (posts to PCB top 0.20 by design, as on the Pi) |
| lens window to the Wide's housing and barrel | 0.40 mm |
| USB-C plug shell (8.4 × 2.6) and overmold (12 × 6.5) to the body | 0.50 mm |
| microSD card, from seated to fully out, to the body | 0.80 mm |
| cable to body / lid | 1.40 / 0.25 mm |

Sources, cited by each `LI_*` constant in `case.py`:

- Sipeed LicheeRV Nano dimension drawing, board 70405 (DXF/PDF): outline 35.56 × 22.86 mm, corners, USB-C position. <https://dl.sipeed.com/LICHEE/LicheeRV_Nano/04_Mechanical_drawing/LicheeRV_Nano_70405_Dimension.7z>
- Sipeed LicheeRV Nano W 3D model (STEP), read with OpenCascade: PCB thickness 1.0 mm, and position and height of every part used (FPC3 22-pin vertical connector, 4.4 mm tall; USB-C; U10 microSD socket; RF1 IPEX4; Wi-Fi module; buttons; underside parts down to 1.72 mm). <https://dl.sipeed.com/LICHEE/LicheeRV_Nano/06_3D_file/LicheeRV_Nano_W_Step.rar>
- Sipeed specification and schematic (RF1 wired to WL_BT_ANT; FPC3 camera configurations). <https://dl.sipeed.com/LICHEE/LicheeRV_Nano/01_Specification/LicheeRV_Nano_v70405_specification_V1.0_en.pdf>, <https://dl.sipeed.com/LICHEE/LicheeRV_Nano/02_Schematic/LicheeRV_Nano-70418_Schematic.pdf>
- Raspberry Pi Camera Module 3 standard (RP-008153) and Wide mechanical drawings. <https://datasheets.raspberrypi.com/camera/camera-module-3-standard-mechanical-drawing.pdf>, <https://datasheets.raspberrypi.com/camera/camera-module-3-wide-mechanical-drawing.pdf>
- Raspberry Pi PCN 48, Raspberry Pi Zero Camera Cable: the 15-to-22-pin Zero cable's 38 mm variant (the cable length). <https://pip-assets.raspberrypi.com/categories/1267-pcn/documents/RP-010539-PC-1-PCN%2048_%20Zero%20Camera%20Cable%20form%20factor%20and%20manufacturing%20change.pdf>
- Raspberry Pi PCN 36, 15-to-22-pin camera cables (the 200/300/500 mm ones): 16 mm wide, narrowing to 11.5 mm. <https://pip.raspberrypi.com/categories/1267-pcn/documents/RP-009201-PC-1-15%20to%2022%20pin%20camera%20cables%20Rev%202.pdf>
- Raspberry Pi Camera Cable Standard 200mm reference drawing (RP-008146): 15-pin end 16.000 mm wide, contact header 0.309 mm thick. <https://pip-assets.raspberrypi.com/categories/652-raspberry-pi-camera-module-2/documents/RP-008146-DS-1-standard-camera-cable-200mm-reference-drawing.pdf>
- No drawing of the 38 mm Zero cable itself is published: its widths and thickness are taken from the two documents above.

On no drawing; these are assumptions, marked in `case.py`:

- the size of the mated IPEX4 plug (0.3 mm beyond RF1, 1.4 mm tall) and the coax (1.13 mm);
- where the microSD card sits in the U10 socket (0.35 to 1.35 mm below the board, its back end 0.3 mm from the socket's rear). The card itself is the standard 15 × 11 × 1 mm. Sipeed's photos show the socket opening toward the USB end.
- the cable's thickness (0.35 mm), how far each end goes into its connector, and the cable's height inside the camera connector;
- the USB-C overmold (12 × 6.5 mm);
- the USB-C shell's through-hole legs. The STEP model has them 0.9 mm below the board. That would cross the card's path, so the model leaves them out; Sipeed's photos show them soldered flush. Whether a card clears them is a question for the board, not the case.

The board is taken as bare: no pin headers soldered. Headers would need a taller body with room underneath, as in the Pi header variant.

## Changing the model

```
uv venv .venv && . .venv/bin/activate
uv pip install -r requirements.txt  # manifold3d<4: 3.5.5 rebuilds the STLs byte for byte
python3 case.py                      # stl/*.stl, preview.png, preview-header.png, preview-lichee.png (all variants)
python3 check_stl.py                 # reload the LicheeRV STLs and check them with manifold3d
python3 case.py --copy-to ~/shared   # and a fresh copy of each STL there
```

`requirements.txt` pins manifold3d below 4. You do not need to set that up: when `python3 case.py` finds manifold3d 4.x (or none) installed, it creates `case/.venv` (git-ignored) with `python3 -m venv`, runs `pip install -r requirements.txt` there if the venv lacks a manifold3d below 4, and re-executes itself under the venv's Python with the same arguments (including `--copy-to`). It prints one line to stderr saying so, works from any directory, and exits non-zero with a message if the venv or pip step fails (for example without network); it never writes 4.x STLs silently. Set `CASE_NO_VENV=1` to skip this and run with the system manifold3d knowingly.

`case.py` does run under manifold3d 4.x with `CASE_NO_VENV=1` (small shims cover the API it dropped: `FillRule`, `set_circular_segments`, `Manifold.compose`), but 4.x differs from 3.x both in how it merges coplanar faces in Booleans and in how it triangulates single primitives, so the STLs it writes are the same shapes in different triangles (same volumes and clearances, slightly fewer triangles) and do not match the committed files byte for byte. Regenerate committed STLs with manifold3d 3.x only.

Everything is a named constant at the top of `case.py`: wall thickness, clearance, where the lens window sits (`LENS_X`, `LENS_Y`; the middle of the lid by default), the port opening. The checks print a line per overlap when a change collides with the Pi or the camera.
