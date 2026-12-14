#!/usr/bin/env python3
"""Case for a tailvision unit: Raspberry Pi Zero W + Camera Module 3.

Two variants from the same model: a bare Zero W / Zero 2 W, and one with the
2x20 pin header soldered on (Zero WH): a taller body so the solder tails
clear the floor and the header clears the camera and the lid's lip.

A third variant, built by the li_* functions with constants of its own, is
for a Sipeed LicheeRV Nano W with a Camera Module 3 or 3 Wide (NOT printed
or fitted to a board yet). The board has no mounting holes for it: it rests
on two rails under its long edges, between side ridges, and four lid posts
hold it down. The camera's cable is Raspberry Pi's 38 mm 15-to-22-pin one,
into the board's vertical 22-pin connector. One opening in the USB end wall
takes the USB-C plug and the microSD card (under the board); a 3.2 mm hole
in the other end lets the antenna's IPEX4 plug and coax out. Sources are
listed and cited by the LI_* constants.

Two printed parts, no supports, no screws, no glue:
  body   - holds the Pi on four pegs rising from the floor, an opening for
           the USB port (the one that powers the unit), a slot for the
           microSD card in the end wall, and a pocket at the camera end for
           the cable to U-turn; the back is flat.
  lid    - carries the camera (lens out) on pegs and two clips, and snaps
           into the body: ridges on its lip drop into grooves in the long
           walls. Four posts press the Pi onto the body's pegs.

Dimensions come from the official drawings:
  Raspberry Pi Zero mechanical drawing (RP-008365)
  Camera Module 3 standard mechanical drawing (RP-008153)

Run:  python3 case.py           writes stl/{body,lid}.stl, preview.png and the
                                header variant stl/{body,lid}-header.stl,
                                preview-header.png, and the LicheeRV
                                variant stl/{body,lid}-lichee.stl,
                                preview-lichee.png; it prints the checks
                                and, for the LicheeRV parts, manifold3d's
                                status, body count and clearances
      python3 check_stl.py      reloads stl/*-lichee.stl and checks them
      python3 case.py --copy-to ~/shared   also copies the STLs there (a
      fresh file each time, so a synced folder notices the change)
Needs: manifold3d 3.x (requirements.txt pins <4; 3.5.5 reproduces the
committed STLs byte for byte), numpy (pillow for the preview). It also runs
under manifold3d 4.x through the shims below, but 4.x merges coplanar faces
differently (coplanar-face merging and the triangulation of single
primitives), so its STLs are the same shapes in different triangles and do
not match the committed files byte for byte. Started under 4.x (or without
manifold3d), case.py re-runs itself under case/.venv built from
requirements.txt; CASE_NO_VENV=1 skips that and uses the system manifold3d.

Coordinates while modelling: the Pi board's bottom-left corner is (0, 0),
USB ports along y = 0, microSD at x = 0, camera connector at x = 65. z = 0 is
the top of the floor inside the body.
"""
import argparse
import math
import os
import shutil
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
VENV = os.path.join(HERE, ".venv")
REQUIREMENTS = os.path.join(HERE, "requirements.txt")


def _bootstrap_fail(msg):
    sys.exit(f"case.py: {msg}\n  Set CASE_NO_VENV=1 to run with the system manifold3d knowingly "
             "(the STLs will not match the committed ones).")


def _installed_major(py=None):
    """Major version of manifold3d for this interpreter (or py), None if missing."""
    code = ("import importlib.metadata as m\n"
            "try: print(m.version('manifold3d'))\n"
            "except m.PackageNotFoundError: print('')")
    if py is None:
        from importlib import metadata
        try:
            v = metadata.version("manifold3d")
        except metadata.PackageNotFoundError:
            return None
    else:
        v = subprocess.run([py, "-c", code], capture_output=True, text=True).stdout.strip()
    try:
        return int(v.split(".")[0])
    except ValueError:
        return None


def bootstrap():
    """manifold3d 4.x triangulates differently from the pinned 3.x, so the
    committed STLs only reproduce under 3.x. Re-run under case/.venv."""
    if os.environ.get("CASE_NO_VENV"):
        return
    if os.path.realpath(sys.prefix) == os.path.realpath(VENV):
        return
    major = _installed_major()
    if major is not None and major < 4:
        return
    py = os.path.join(VENV, "bin", "python")
    why = "missing" if major is None else f"{major}.x"
    print(f"case.py: system manifold3d is {why}; re-running under {VENV} "
          "(manifold3d<4 from requirements.txt)", file=sys.stderr)
    try:
        if not os.path.exists(py):
            subprocess.run([sys.executable, "-m", "venv", VENV], check=True)
        vmajor = _installed_major(py)
        if vmajor is None or vmajor >= 4:
            subprocess.run([py, "-m", "pip", "install", "-r", REQUIREMENTS], check=True)
            vmajor = _installed_major(py)
            if vmajor is None or vmajor >= 4:
                _bootstrap_fail("pip did not give the venv a manifold3d below 4")
    except (subprocess.CalledProcessError, OSError) as e:
        _bootstrap_fail(f"could not set up {VENV}: {e}")
    os.execv(py, [py, os.path.abspath(__file__)] + sys.argv[1:])


bootstrap()

import numpy as np
from manifold3d import CrossSection, JoinType, Manifold

# manifold3d 3.x and 4.x: 4.0 dropped FillRule, set_circular_segments and
# Manifold.compose. The shims below give both the same 64-segment circles and
# even-odd polygons; 4.x still triangulates differently, in Booleans and in
# single primitives (see Needs).
SEGMENTS = 64
try:
    from manifold3d import FillRule, set_circular_segments   # 3.x
except ImportError:                                          # 4.x
    FillRule = None
    QUALITY = {"quality": SEGMENTS}
else:
    set_circular_segments(SEGMENTS)
    QUALITY = {}


def cylinder(h, r_low, r_high=-1.0):
    return Manifold.cylinder(h, r_low, r_high, **QUALITY)


def offset_round(cs, delta):
    return cs.offset(delta, JoinType.Round, **QUALITY)


def compose(parts):
    if hasattr(Manifold, "compose"):
        return Manifold.compose(parts)
    from manifold3d import OpType
    return Manifold.batch_boolean(parts, OpType.Add)

# ---- parameters (mm) ------------------------------------------------------
PI_L, PI_W, PI_R, PI_T = 65.0, 30.0, 3.0, 1.4
PI_HOLES = [(3.5, 3.5), (61.5, 3.5), (3.5, 26.5), (61.5, 26.5)]
CLR = 0.4           # gap between the Pi outline and the inner wall
PORT_CLR = 1.4      # on the USB/HDMI side: the closed ports' shells stick out past the board edge
WALL = 1.6
FLOOR = 1.2
LID_T = 2.0
POCKET = 6.0        # extra room beyond the Pi's camera end for the cable loop
STANDOFF = 0.6      # floor top -> Pi underside: low pads under the holes keep the
                    # solder joints on the Pi's underside off the floor
H_IN = 8.5          # Pi top -> lid underside: the camera's back connector has to
                    # clear the PWR micro USB shell (2.9 tall), and the two cable
                    # ends want ~3 mm between them for the U-turn
STANDOFF_D = 5.0
PEG_D, PEG_H, PEG_TIP = 2.3, 3.0, 0.6     # pegs through the Pi's 2.75 mm holes; 2.5 printed too fat, 2.0 loose
POST_D, POST_RECESS_D, POST_RECESS_H = 5.0, 3.2, 2.2   # lid posts over the pegs
LIP_T, LIP_H, LIP_CLR = 1.0, 3.0, 0.2
SNAP_PROUD, SNAP_H, SNAP_LEN, SNAP_Z = 0.6, 1.0, 10.0, 1.9   # ridges on the lip, SNAP_Z below the plate
GROOVE_D, GROOVE_H = 0.5, 2.0                           # matching grooves in the long walls

# openings: the USB (OTG) port, which carries power too, and a slot for the
# microSD, which sticks out past the board edge by about 2 mm when it is in
# (so a closed wall at 0.4 mm keeps the card from seating). Mini HDMI (x 12.4)
# and PWR IN (x 54.0) stay closed. Heights relative to Pi top.
USB_X, USB_W, USB_Z = 41.4, 11.0, (-2.0, 5.0)
SD_Y, SD_W, SD_Z = 16.9, 13.0, (-0.4, 2.6)   # card is 11 wide, 1 thick, 0.3..1.3 above the board
SD_OUT = 2.0                                  # how far the seated card protrudes past the board edge

# camera module 3: u across the 25 mm width, v up from the connector edge
CAM_W, CAM_H = 25.0, 23.862
# the drawing measures the holes (2.0, 14.5) and the lens (14.4) from the edge
# away from the connector; v here counts from the connector edge
CAM_HOLES_U, CAM_HOLES_V = (2.0, 23.0), (CAM_H - 14.5, CAM_H - 2.0)
CAM_LENS_U, CAM_LENS_V = 12.5, CAM_H - 14.4
CAM_HOUSING = 10.8          # square sensor housing around the lens
CAM_FRONT = 7.5             # board front -> lens tip (6.98 + adhesive layer)
CAM_HOUSING_H = 3.9         # board front -> housing front
LENS_X = LENS_Y = None      # where the lens window sits; None = the middle of the lid
CAM_BOSS_D, CAM_BOSS_H = 4.2, 1.2
CAM_PEG_D, CAM_PEG_H = 1.4, 2.0           # into the camera's 2.2 mm holes; 1.9 printed too fat
CLIP_T, CLIP_W, CLIP_BARB, CLIP_CLR = 1.0, 6.0, 0.6, 0.4    # clips over the board's long edges; 0.15 printed too tight
WINDOW_CLR = 0.4

# 2x20 pin header (Zero WH, or soldered on): the variant built with header=True
HDR_X, HDR_Y = 32.5, 26.5   # centre of the header, from the Zero drawing
HDR_L, HDR_W = 50.8, 5.08
HDR_TOP = 8.5               # Pi top -> pin tips (2.5 plastic + 6.0 pin)
HDR_TAIL = 2.0              # Pi underside -> solder tails, blobs included
HDR_STANDOFF = 2.4          # tails 0.4 off the floor
HDR_H_IN = 12.8             # the camera clip on the header side hangs over the
                            # header: its hook clears the pin tips by 0.3
HDR_LENS_DY = -0.8          # camera toward the USB side, so its back FPC
                            # connector (below the header tips) clears the header
HEADER = False

# ---- LicheeRV Nano W variant -------------------------------------------------
# Built by the li_* functions below with its own constants; the Pi variants above
# use none of them. Sources (each constant names the one it comes from):
#  [DIM]   Sipeed, LicheeRV_Nano_70405_Dimension.dxf/.pdf, in
#          https://dl.sipeed.com/LICHEE/LicheeRV_Nano/04_Mechanical_drawing/LicheeRV_Nano_70405_Dimension.7z
#  [STEP]  Sipeed, 3D model of the W board, LicheeRV_Nano_W_Step.stp, in
#          https://dl.sipeed.com/LICHEE/LicheeRV_Nano/06_3D_file/LicheeRV_Nano_W_Step.rar
#          (part bounding boxes read with OpenCascade; its frame is the DXF's:
#          board outline x -14.351..21.209, y -11.43..11.43, PCB from z 0 to 1)
#  [SPEC]  Sipeed, https://dl.sipeed.com/LICHEE/LicheeRV_Nano/01_Specification/LicheeRV_Nano_v70405_specification_V1.0_en.pdf
#  [SCH]   Sipeed, https://dl.sipeed.com/LICHEE/LicheeRV_Nano/02_Schematic/LicheeRV_Nano-70418_Schematic.pdf
#  [CAM3W] Raspberry Pi, Camera Module 3 Wide mechanical drawing,
#          https://datasheets.raspberrypi.com/camera/camera-module-3-wide-mechanical-drawing.pdf
#  [CAM3]  Raspberry Pi, Camera Module 3 standard mechanical drawing (RP-008153),
#          https://datasheets.raspberrypi.com/camera/camera-module-3-standard-mechanical-drawing.pdf
#  [PCN48] Raspberry Pi, PCN 48, Raspberry Pi Zero Camera Cable (RP-010539-PC):
#          the 15-to-22-pin Zero camera cable comes in a 38 mm and a 150 mm
#          variant, the 38 mm one unchanged by the PCN,
#          https://pip-assets.raspberrypi.com/categories/1267-pcn/documents/RP-010539-PC-1-PCN%2048_%20Zero%20Camera%20Cable%20form%20factor%20and%20manufacturing%20change.pdf
#  [PCN36] Raspberry Pi, PCN 36, 15 to 22 pin camera cables (RP-009201-PC): the
#          200/300/500 mm Standard-Mini cables, 16 mm wide narrowing to 11.5,
#          https://pip.raspberrypi.com/categories/1267-pcn/documents/RP-009201-PC-1-15%20to%2022%20pin%20camera%20cables%20Rev%202.pdf
#  [CAB200] Raspberry Pi, Camera Cable Standard-Standard 200mm reference drawing
#          (RP-008146): 15-pin width W 16.000, contact header thickness 0.309,
#          https://pip-assets.raspberrypi.com/categories/652-raspberry-pi-camera-module-2/documents/RP-008146-DS-1-standard-camera-cable-200mm-reference-drawing.pdf
#  No mechanical drawing of the 38 mm Zero cable itself is published; its width
#  and thickness below are taken from [PCN36]/[CAB200] for the same 15-pin and
#  22-pin ends, and marked so.
#  [SDA]   SD Association, microSD card format 15 x 11 x 1.0 mm, https://www.sdcard.org/
#  [USBC]  USB-IF, USB Type-C Cable and Connector Specification,
#          https://www.usb.org/usb-type-cr-cable-and-connector-specification
#  "design choice": a clearance, wall or position picked for this case, not a
#  drawing dimension. "assumed": a part size on no drawing read here.
# Case coordinates: the board's corner at the antenna end is (0, 0), so
# X = x_step + 14.351 and Y = y_step + 11.43; USB-C and microSD at X = LI_L.
LI_STEP_X0, LI_STEP_Y0 = -14.351, -11.43   # [DIM] board outline's lower-left corner
LI_L, LI_W = 35.56, 22.86   # [DIM] dimension lines 35.56 x 22.86 ([SPEC]: 35.6 x 22.9 +-0.5)
LI_R = 0.635                # [DIM] outline corners are 0.635 mm arcs
LI_T = 1.0                  # [STEP] PCB solid z 0..1.0 (the [SPEC] "thickness 3.9" is not the PCB)
# Parts, as bounding boxes in the [STEP] frame: (name, x0, x1, y0, y1, z0, z1);
# z 0..1 is the PCB, so z1 > 1 is on top and z0 < 0 below. Every entry comes
# from [STEP] (Sipeed's LicheeRV_Nano_W_Step.stp, URL above).
LI_PARTS = [   # [STEP]
    ("U13 Wi-Fi module", -13.671, -1.671, -5.974, 6.025, 1.0, 2.520),
    ("RF1 IPEX4 antenna socket", -13.842, -11.840, -8.265, -6.264, 1.0, 1.631),
    ("C68-C70", -11.837, -10.045, -8.708, -5.811, 1.0, 1.811),
    ("FPC3 camera connector", 5.812, 8.814, -8.301, 8.301, 1.0, 5.401),   # 22-pin, vertical entry
    ("USB1 USB-C", 14.354, 22.206, -4.471, 4.471, 1.0, 4.262),           # shell only, legs below left out
    ("SW1", 14.769, 19.419, 4.954, 8.254, 1.0, 3.520),
    ("SW2", 14.769, 19.419, -8.254, -4.954, 1.0, 3.520),
    ("U7/U8", 3.297, 4.918, -3.736, 4.308, 1.0, 3.0),
    ("L5/L6", 2.921, 4.937, -6.055, 6.574, 1.0, 2.2),
    ("L1-L4", 10.180, 12.680, -7.985, 7.985, 1.0, 2.2),
    ("U4", 9.928, 12.949, -1.536, 1.485, 1.0, 1.820),
    ("U12 mic", 2.518, 5.469, -8.279, -6.328, 1.0, 1.910),
    ("C49-C52", 2.361, 6.046, 6.857, 8.548, 1.0, 1.811),
    ("LED1", 20.037, 20.857, 5.743, 7.364, 1.0, 1.560),
    ("LED2", 20.037, 20.857, -7.362, -5.742, 1.0, 1.560),
    # underside: one envelope over every part there (deepest: FPC1, the touch
    # connector, 1.721; U10 microSD socket 1.501; SoC, SD NAND, passives less)
    ("underside parts", -13.845, 17.597, -8.743, 8.553, -1.721, 0.0),
]
LI_FPC_X, LI_FPC_TOP = 7.313, 5.401   # [STEP] FPC3 centre x and top: the cable goes in from above
LI_RF_X, LI_RF_Y = -12.841, -7.265    # [STEP] RF1 centre: the only antenna path ([SCH]: RF1 -> WL_BT_ANT)
LI_PLUG_GROW, LI_PLUG_H = 0.3, 1.4    # mated IPEX4 (MHF4) plug: on no drawing read here; assumed
                                      # 0.3 wider than RF1 each way and 1.4 above the board
LI_ANT_CABLE_D = 1.13                 # antenna coax: assumed (the usual 1.13 mm), on no drawing
LI_ANT_HOLE_D = 3.2                   # design choice: hole in the end wall the IPEX4 plug threads through
LI_SD_X0, LI_SD_Y = 7.217, 0.0        # [STEP] U10 socket: rear end x and centre y (y -5.628..5.622)
LI_SD_REAR = 0.3                      # card's back end to socket rear: on no drawing, assumed
LI_CARD_L, LI_CARD_W, LI_CARD_T = 15.0, 11.0, 1.0   # [SDA] microSD card size (not a Sipeed drawing)
LI_CARD_Z = (-1.35, -0.35)            # card below the PCB, inside U10's 1.501 [STEP]: assumed, on no drawing
LI_USB_Y, LI_USB_Z = 0.0, (1.0, 4.262)   # [STEP] USB1 shell: centre y, z range (mouth at x 22.206)
LI_USB_MOUTH = 22.206                 # [STEP] USB1 front, 1.0 past the board edge
LI_PLUG_SHELL = (8.4, 2.6)            # [USBC] plug shell nominal 8.25 x 2.4, plus a design-choice margin
LI_PLUG_OVERMOLD = (12.0, 6.5)        # a typical cable's overmold: assumed, on no drawing
# camera: Camera Module 3 Wide and standard share the board, holes, connector
# and the 10.8 housing (CAM_* above, [CAM3]); the Wide stands taller, so the
# mock uses the Wide's numbers and the case fits both.
LI_CAM_HOUSING_H = 4.07               # [CAM3W] board front -> housing front (standard: 3.875 [CAM3])
LI_CAM_LENS_D = 6.95                  # [CAM3W] lens barrel (standard: 5.75 [CAM3])
LI_CAM_FRONT = 8.3 + 0.52             # [CAM3W] board front -> lens tip 8.3 (standard 6.98), plus
                                      # the same adhesive allowance as CAM_FRONT
LI_CAM_CONN = (19.61, 5.71, 2.75)     # [CAM3]/[CAM3W] back connector: width, depth from the edge, height
# cable: Raspberry Pi Zero Camera Cable, 15 to 22 pin, 38 mm variant [PCN48].
# lichee/README.md: its 22-pin end goes straight into FPC3 with the Pi Zero's
# pin order; [SCH] lists an "RPi 2lan Camera" configuration for FPC3.
LI_CABLE_W, LI_CABLE_W22 = 16.0, 11.5  # 15-pin width 16 ([CAB200] W 16.000, [PCN36]) narrowing to 11.5 toward
                                       # the 22-pin end ([PCN36]); the 38 mm cable has no drawing: assumed the same
LI_CABLE_T = 0.35                      # thickness with stiffener: [CAB200] gives 0.309 at the contact header;
                                       # 0.35 is that rounded up, a design-choice margin
LI_CABLE_LEN = 38.0                    # [PCN48] the Zero Camera Cable's 38 mm variant
LI_CABLE_IN15, LI_CABLE_IN22 = 3.5, 2.5   # cable length inside each connector: assumed, on no drawing
# case: all design choices (clearances, walls, positions), derived from the
# drawing numbers named in each comment
LI_STANDOFF = 2.2            # design choice: floor -> PCB underside; underside parts are 1.721 deep [STEP]
LI_H_IN = 12.4               # design choice: PCB top -> lid underside; a U-turn of the cable (2.8)
                             # between the camera's back connector and a run above FPC3
LI_PORT_CLR = 1.4            # design choice: USB end, USB1 sticks out 1.0 past the board edge [STEP], + CLR
LI_IN_W = 31.0               # design choice: inner width, camera 25 [CAM3] + clips and the lid's lip
LI_RAIL_IN = 1.6             # design choice: rails under the board's long edges reach this far in (bare
                             # castellated pads there; the nearest underside part is at 2.69 [STEP])
LI_RIDGE_DROP = 0.3          # design choice: side ridges and end stops stop this far below the PCB top
LI_POSTS = [(1.6, 1.0), (1.6, LI_W - 1.0), (34.0, 1.0), (34.0, LI_W - 1.0)]  # design choice: lid posts,
                                                                              # clear of the camera and [STEP] parts
LI_POST_D = 2.6              # design choice: lid post diameter
LI_CAM_X0 = 7.84             # design choice: camera's connector edge (it faces the antenna end);
                             # lens at +9.462 (23.862 - 14.4, [CAM3]/[CAM3W])
LI_RUN_Z = 6.3               # design choice: PCB top -> cable run under the camera (FPC3 top is 4.4 [STEP])
LI_SLOT_W = 13.0             # design choice: end opening for microSD (11 [SDA]) and USB-C overmold (12, assumed)

# ---- derived ---------------------------------------------------------------
LENS_X_SET, LENS_Y_SET = LENS_X, LENS_Y


def derive(header):
    """Set the variant's heights and everything computed from the parameters."""
    global HEADER, IN_X0, IN_Y0, IN_L, IN_W, IN_R, OUT_X0, OUT_Y0, OUT_L, OUT_W, OUT_R
    global Z_PI, Z_PT, Z_LID, Z_TOP, LENS_X, LENS_Y, CAM_BOTTOM_X, CAM_CY
    HEADER = header
    standoff, h_in = (HDR_STANDOFF, HDR_H_IN) if header else (STANDOFF, H_IN)
    IN_X0, IN_Y0 = -CLR, -PORT_CLR
    IN_L, IN_W = PI_L + 2 * CLR + POCKET, PI_W + CLR + PORT_CLR
    IN_R = PI_R + 0.2
    OUT_X0, OUT_Y0 = IN_X0 - WALL, IN_Y0 - WALL
    OUT_L, OUT_W, OUT_R = IN_L + 2 * WALL, IN_W + 2 * WALL, IN_R + WALL
    Z_PI = standoff
    Z_PT = Z_PI + PI_T
    Z_LID = Z_PT + h_in
    Z_TOP = Z_LID + LID_T
    LENS_X = OUT_X0 + OUT_L / 2 if LENS_X_SET is None else LENS_X_SET
    LENS_Y = OUT_Y0 + OUT_W / 2 if LENS_Y_SET is None else LENS_Y_SET
    if header:
        LENS_Y += HDR_LENS_DY
    CAM_BOTTOM_X = LENS_X + CAM_LENS_V                 # the connector edge (v = 0), toward the Pi's CSI end
    CAM_CY = LENS_Y - (CAM_LENS_U - CAM_W / 2)         # the camera's centre line


derive(False)


def cam_xy(u, v):
    """Camera board (u, v) -> case (x, y): connector edge faces +x."""
    return CAM_BOTTOM_X - v, CAM_CY + (CAM_W / 2 - u)


def rrect(x0, y0, w, h, r):
    cs = offset_round(CrossSection.square([w - 2 * r, h - 2 * r], center=True), r)
    return cs.translate([x0 + w / 2, y0 + h / 2])


def box(x0, y0, z0, w, h, d):
    return Manifold.cube([w, h, d]).translate([x0, y0, z0])


def cyl(x, y, z0, d, h):
    return cylinder(h, d / 2).translate([x, y, z0])


def poly(points):
    if FillRule is None:
        return CrossSection.even_odd([points])
    return CrossSection([points], FillRule.EvenOdd)


# ---- body ------------------------------------------------------------------
def body():
    outer = rrect(OUT_X0, OUT_Y0, OUT_L, OUT_W, OUT_R)
    inner = rrect(IN_X0, IN_Y0, IN_L, IN_W, IN_R)
    b = outer.extrude(FLOOR + Z_LID).translate([0, 0, -FLOOR])
    b -= inner.extrude(Z_LID + 1).translate([0, 0, 0])
    # pads with pegs that go through the Pi's holes
    for hx, hy in PI_HOLES:
        b += cyl(hx, hy, 0, STANDOFF_D, Z_PI)
        b += cyl(hx, hy, Z_PI, PEG_D, PEG_H - PEG_TIP + 0.01)   # into the tip: no float seam
        b += cylinder(PEG_TIP, PEG_D / 2, PEG_D / 2 - 0.4).translate([hx, hy, Z_PI + PEG_H - PEG_TIP])
    # snap grooves along the inside of the long walls
    z0 = Z_LID - SNAP_Z - GROOVE_H / 2
    b -= box(IN_X0 + IN_R, IN_Y0 - GROOVE_D, z0, IN_L - 2 * IN_R, GROOVE_D + 0.01, GROOVE_H)
    b -= box(IN_X0 + IN_R, IN_Y0 + IN_W - 0.01, z0, IN_L - 2 * IN_R, GROOVE_D + 0.01, GROOVE_H)
    # USB port on the y = 0 wall
    b -= box(USB_X - USB_W / 2, OUT_Y0 - 1, Z_PT + USB_Z[0], USB_W, WALL + PORT_CLR + 2, USB_Z[1] - USB_Z[0])
    # microSD slot through the x = 0 end wall
    b -= box(OUT_X0 - 1, SD_Y - SD_W / 2, Z_PT + SD_Z[0], WALL + CLR + 2, SD_W, SD_Z[1] - SD_Z[0])
    return b


# ---- lid -------------------------------------------------------------------
def window_cs(grow=0.0):
    s = CAM_HOUSING + 2 * (WINDOW_CLR + grow)
    return CrossSection.square([s, s], center=True).translate([LENS_X, LENS_Y])


def lid():
    outer = rrect(OUT_X0, OUT_Y0, OUT_L, OUT_W, OUT_R)
    inner = rrect(IN_X0, IN_Y0, IN_L, IN_W, IN_R)
    l = outer.extrude(LID_T).translate([0, 0, Z_LID])
    lip = offset_round(inner, -LIP_CLR) - offset_round(inner, -LIP_CLR - LIP_T)
    l += lip.extrude(LIP_H).translate([0, 0, Z_LID - LIP_H])
    # snap ridges on the lip's outer faces, lead-in chamfers both ways
    zc = Z_LID - SNAP_Z
    for y0, dirn in [(IN_Y0 + LIP_CLR, -1), (IN_Y0 + IN_W - LIP_CLR, 1)]:
        prof = poly([[0, -SNAP_H / 2 - SNAP_PROUD], [dirn * SNAP_PROUD, -SNAP_H / 2],
                     [dirn * SNAP_PROUD, SNAP_H / 2], [0, SNAP_H / 2 + SNAP_PROUD]])
        for xc in (IN_X0 + IN_L * 0.25, IN_X0 + IN_L * 0.75):
            l += prof.extrude(SNAP_LEN).rotate([90, 0, 90]).translate([xc - SNAP_LEN / 2, y0, zc])
    # posts that press the Pi onto the pegs, recessed for the peg tips
    for hx, hy in PI_HOLES:
        l += cyl(hx, hy, Z_PT + 0.2, POST_D, Z_LID - Z_PT - 0.2)
        l -= cyl(hx, hy, Z_PT - 1, POST_RECESS_D, POST_RECESS_H + 1)
    # camera bosses with pegs, and two clips hooking over the board's long edges
    for u in CAM_HOLES_U:
        for v in CAM_HOLES_V:
            x, y = cam_xy(u, v)
            l += cyl(x, y, Z_LID - CAM_BOSS_H, CAM_BOSS_D, CAM_BOSS_H)
            l += cyl(x, y, Z_LID - CAM_BOSS_H - CAM_PEG_H, CAM_PEG_D, CAM_PEG_H)
    z_back = Z_LID - CAM_BOSS_H - 1.12          # the camera board's back face
    z_bot = z_back - CLIP_CLR - CLIP_BARB - 0.7  # hook tip
    h = Z_LID - z_bot
    yt = z_back - CLIP_CLR - z_bot               # barb's flat, in profile height
    xc = CAM_BOTTOM_X - sum(CAM_HOLES_V) / 2   # midway between the two bosses on each edge
    for u, dirn in [(0.0, -1), (CAM_W, 1)]:     # dirn points toward the board (u = 0 is the +y edge)
        _, ye = cam_xy(u, 0)
        yo = ye - dirn * CLIP_CLR               # clip face just off the board edge
        stem = poly([[0, 0], [-dirn * CLIP_T, 0], [-dirn * CLIP_T, h], [0, h]])
        barb = poly([[0, yt], [dirn * CLIP_BARB, yt], [dirn * CLIP_BARB, yt - 0.4], [0, yt - 0.4 - CLIP_BARB]])
        l += (stem + barb).extrude(CLIP_W).rotate([90, 0, 90]).translate([xc - CLIP_W / 2, yo, z_bot])
    # lens window
    l -= window_cs().extrude(LID_T + 2).translate([0, 0, Z_LID - 1])
    return l


# ---- mock parts for clearance checks ----------------------------------------
def mock_pi():
    """Pi Zero W with its tallest top-side parts, from the Zero drawing."""
    p = rrect(0, 0, PI_L, PI_W, PI_R).extrude(PI_T).translate([0, 0, Z_PI])
    for hx, hy in PI_HOLES:
        p -= cyl(hx, hy, Z_PI - 1, 2.75, PI_T + 2)
    p += box(12.4 - 5.6, -1.0, Z_PT, 11.2, 8.0, 3.2)              # mini HDMI
    for x in (USB_X, 54.0):
        p += box(x - 4.0, -1.0, Z_PT, 8.0, 6.5, 2.9)              # micro USB
    p += box(0, SD_Y - 7, Z_PT, 14.0, 14.0, 1.5)                  # microSD socket
    p += box(-SD_OUT, SD_Y - 5.5, Z_PT + 0.3, SD_OUT + 10.0, 11.0, 1.0)  # seated card, sticking out
    p += box(60.0, 7.0, Z_PT, 5.0, 16.0, 1.6)                     # CSI connector
    p += box(24.0, 8.0, Z_PT, 14.0, 14.0, 1.5)                    # SoC
    if HEADER:
        x0, y0 = HDR_X - HDR_L / 2, HDR_Y - HDR_W / 2
        p += box(x0, y0, Z_PT, HDR_L, HDR_W, HDR_TOP)                 # header and pins
        p += box(x0, y0, Z_PI - HDR_TAIL, HDR_L, HDR_W, HDR_TAIL)     # solder tails
    return p


def mock_camera():
    z_front = Z_LID - CAM_BOSS_H
    x0, y0 = cam_xy(CAM_W, CAM_H)
    cam = box(x0, y0, z_front - 1.12, CAM_H, CAM_W, 1.12)
    for u in CAM_HOLES_U:
        for v in CAM_HOLES_V:
            x, y = cam_xy(u, v)
            cam -= cyl(x, y, z_front - 2, 2.2, 3)
    s = CAM_HOUSING
    cam += box(LENS_X - s / 2, LENS_Y - s / 2, z_front, s, s, CAM_HOUSING_H)
    cam += cyl(LENS_X, LENS_Y, z_front, 5.75, CAM_FRONT)
    cx0, cy0 = cam_xy(CAM_W / 2 + 19.61 / 2, 5.71)
    cam += box(cx0, cy0, z_front - 1.12 - 2.75, 5.71, 19.61, 2.75)  # back FPC connector
    return cam


def check(b, l):
    pi, cam = mock_pi(), mock_camera()
    probs = []
    for name, a, c in [("Pi/body", pi, b), ("Pi/lid", pi, l), ("camera/lid", cam, l),
                       ("camera/body", cam, b), ("camera/Pi", cam, pi)]:
        v = (a ^ c).volume()
        if v > 1e-6:
            probs.append(f"{name} overlap {v:.2f} mm3")
    # the lid tubes must land on bare board: tube footprint vs Pi parts above the board
    posts = compose([cyl(hx, hy, Z_PT, POST_D, 1) for hx, hy in PI_HOLES])
    v = (posts ^ (pi - rrect(0, 0, PI_L, PI_W, PI_R).extrude(PI_T).translate([0, 0, Z_PI]))).volume()
    if v > 1e-6:
        probs.append(f"posts sit on Pi parts, overlap {v:.2f} mm3")
    v = (l ^ b).volume()
    if v > 1e-6:
        probs.append(f"lid/body overlap {v:.2f} mm3 (snap ridges aside this must be 0)")
    return probs, pi, cam


# ---- LicheeRV Nano W variant -------------------------------------------------
class Li:
    """The LicheeRV variant's derived sizes (the Pi's globals stay untouched)."""
    in_x0, in_y0 = -CLR, (LI_W - LI_IN_W) / 2
    in_l, in_w = LI_L + CLR + LI_PORT_CLR, LI_IN_W
    in_r = PI_R + 0.2
    out_x0, out_y0 = in_x0 - WALL, in_y0 - WALL
    out_l, out_w, out_r = in_l + 2 * WALL, in_w + 2 * WALL, in_r + WALL
    z_pi = LI_STANDOFF
    z_pt = z_pi + LI_T
    z_lid = z_pt + LI_H_IN
    z_top = z_lid + LID_T
    z_front = z_lid - CAM_BOSS_H          # camera board's front face
    z_back = z_front - 1.12               # and its back ([CAM3]: 1.12 board)
    cam_cy = LI_W / 2
    lens_x, lens_y = LI_CAM_X0 + CAM_LENS_V, cam_cy
    fpc_x = LI_FPC_X - LI_STEP_X0
    usb_y = LI_USB_Y - LI_STEP_Y0
    usb_zc = z_pi + sum(LI_USB_Z) / 2
    usb_mouth = LI_USB_MOUTH - LI_STEP_X0
    sd_y = LI_SD_Y - LI_STEP_Y0
    rf_x, rf_y = LI_RF_X - LI_STEP_X0, LI_RF_Y - LI_STEP_Y0
    ant_z = z_pt + 0.7                    # antenna coax leaves the plug about here: assumed, on no drawing
    run_z = z_pt + LI_RUN_Z               # cable run under the camera (centre)
    top_z = z_back - 1.0                  # cable in the camera's connector (centre): assumed
    loop_x = 1.0                          # design choice: outermost point of the cable's U-turn


def li_cam_xy(u, v):
    """Camera board (u, v) -> case (x, y): connector edge (v = 0) faces -x."""
    return LI_CAM_X0 + v, Li.cam_cy + (u - CAM_W / 2)


def li_box(name_box):
    """A [STEP] part box -> case Manifold (z relative to the PCB underside)."""
    _, x0, x1, y0, y1, z0, z1 = name_box
    return box(x0 - LI_STEP_X0, y0 - LI_STEP_Y0, Li.z_pi + z0, x1 - x0, y1 - y0, z1 - z0)


def li_body():
    L = Li
    outer = rrect(L.out_x0, L.out_y0, L.out_l, L.out_w, L.out_r)
    inner = rrect(L.in_x0, L.in_y0, L.in_l, L.in_w, L.in_r)
    b = outer.extrude(FLOOR + L.z_lid).translate([0, 0, -FLOOR])
    b -= inner.extrude(L.z_lid + 1)
    # rails under the long edges, ridges beside them, stops at the USB end
    x0, x1 = L.in_x0, L.in_x0 + L.in_l
    y_hi = L.in_y0 + L.in_w
    z_stop = L.z_pt - LI_RIDGE_DROP
    b += box(x0, L.in_y0, 0, x1 - x0, LI_RAIL_IN - L.in_y0, L.z_pi)
    b += box(x0, LI_W - LI_RAIL_IN, 0, x1 - x0, y_hi - (LI_W - LI_RAIL_IN), L.z_pi)
    b += box(x0, L.in_y0, 0, x1 - x0, -CLR - L.in_y0, z_stop)
    b += box(x0, LI_W + CLR, 0, x1 - x0, y_hi - LI_W - CLR, z_stop)
    b += box(LI_L + CLR, L.in_y0, 0, x1 - LI_L - CLR, LI_RAIL_IN - L.in_y0, z_stop)
    b += box(LI_L + CLR, LI_W - LI_RAIL_IN, 0, x1 - LI_L - CLR, y_hi - (LI_W - LI_RAIL_IN), z_stop)
    # snap grooves along the inside of the long walls
    z0 = L.z_lid - SNAP_Z - GROOVE_H / 2
    b -= box(L.in_x0 + L.in_r, L.in_y0 - GROOVE_D, z0, L.in_l - 2 * L.in_r, GROOVE_D + 0.01, GROOVE_H)
    b -= box(L.in_x0 + L.in_r, L.in_y0 + L.in_w - 0.01, z0, L.in_l - 2 * L.in_r, GROOVE_D + 0.01, GROOVE_H)
    # one opening in the USB end wall: the microSD card below the board, the
    # USB-C plug and its overmold above
    zlo = L.z_pi + LI_CARD_Z[0] - 0.8
    zhi = L.usb_zc + LI_PLUG_OVERMOLD[1] / 2 + 0.6
    b -= box(x1 - 1, L.sd_y - LI_SLOT_W / 2, zlo, WALL + 2, LI_SLOT_W, zhi - zlo)
    # antenna: the IPEX4 plug and its coax out through the antenna end wall
    b -= cylinder(WALL + 2, LI_ANT_HOLE_D / 2).rotate([0, 90, 0]).translate([L.out_x0 - 1, L.rf_y, L.ant_z])
    return b


def li_lid():
    L = Li
    outer = rrect(L.out_x0, L.out_y0, L.out_l, L.out_w, L.out_r)
    inner = rrect(L.in_x0, L.in_y0, L.in_l, L.in_w, L.in_r)
    l = outer.extrude(LID_T).translate([0, 0, L.z_lid])
    lip = offset_round(inner, -LIP_CLR) - offset_round(inner, -LIP_CLR - LIP_T)
    l += lip.extrude(LIP_H).translate([0, 0, L.z_lid - LIP_H])
    zc = L.z_lid - SNAP_Z
    for y0, dirn in [(L.in_y0 + LIP_CLR, -1), (L.in_y0 + L.in_w - LIP_CLR, 1)]:
        e = -dirn * 0.05     # reach into the lip, so the ridge fuses with it
        prof = poly([[e, -SNAP_H / 2 - SNAP_PROUD], [0, -SNAP_H / 2 - SNAP_PROUD], [dirn * SNAP_PROUD, -SNAP_H / 2],
                     [dirn * SNAP_PROUD, SNAP_H / 2], [0, SNAP_H / 2 + SNAP_PROUD], [e, SNAP_H / 2 + SNAP_PROUD]])
        for xc in (L.in_x0 + L.in_l * 0.25, L.in_x0 + L.in_l * 0.75):
            l += prof.extrude(SNAP_LEN).rotate([90, 0, 90]).translate([xc - SNAP_LEN / 2, y0, zc])
    # posts that hold the board down on the rails (0.2 above it, like the Pi's)
    for px, py in LI_POSTS:
        l += cyl(px, py, L.z_pt + 0.2, LI_POST_D, L.z_lid - L.z_pt - 0.2)
    # camera bosses with pegs, and two clips over the board's long edges
    for u in CAM_HOLES_U:
        for v in CAM_HOLES_V:
            x, y = li_cam_xy(u, v)
            l += cyl(x, y, L.z_lid - CAM_BOSS_H, CAM_BOSS_D, CAM_BOSS_H)
            l += cyl(x, y, L.z_lid - CAM_BOSS_H - CAM_PEG_H, CAM_PEG_D, CAM_PEG_H)
    z_bot = L.z_back - CLIP_CLR - CLIP_BARB - 0.7
    h = L.z_lid - z_bot
    yt = L.z_back - CLIP_CLR - z_bot
    xc = LI_CAM_X0 + sum(CAM_HOLES_V) / 2
    for u, dirn in [(0.0, 1), (CAM_W, -1)]:     # dirn points toward the board (u = 0 is the -y edge)
        _, ye = li_cam_xy(u, 0)
        yo = ye - dirn * CLIP_CLR
        stem = poly([[0, 0], [-dirn * CLIP_T, 0], [-dirn * CLIP_T, h], [0, h]])
        barb = poly([[0, yt], [dirn * CLIP_BARB, yt], [dirn * CLIP_BARB, yt - 0.4], [0, yt - 0.4 - CLIP_BARB]])
        l += (stem + barb).extrude(CLIP_W).rotate([90, 0, 90]).translate([xc - CLIP_W / 2, yo, z_bot])
    s = CAM_HOUSING + 2 * WINDOW_CLR
    l -= CrossSection.square([s, s], center=True).translate([L.lens_x, L.lens_y]).extrude(LID_T + 2).translate([0, 0, L.z_lid - 1])
    return l


def li_mock_board(with_pcb=True):
    """LicheeRV Nano W from [DIM] and [STEP], with the antenna plug and coax."""
    L = Li
    parts = [li_box(p) for p in LI_PARTS]
    g = LI_PLUG_GROW
    rf = next(p for p in LI_PARTS if p[0].startswith("RF1"))
    parts.append(li_box(("plug", rf[1] - g, rf[2] + g, rf[3] - g, rf[4] + g, LI_T, LI_T + LI_PLUG_H)))
    parts.append(cylinder(L.rf_x - L.out_x0 + 2, LI_ANT_CABLE_D / 2).rotate([0, -90, 0])
                 .translate([L.rf_x, L.rf_y, L.ant_z]))       # coax toward the end wall and out
    p = rrect(0, 0, LI_L, LI_W, LI_R).extrude(LI_T).translate([0, 0, L.z_pi]) if with_pcb else Manifold()
    for q in parts:
        p += q
    return p


def li_mock_card(out=0.0):
    """microSD card seated in U10, or slid `out` mm toward the slot (and past it)."""
    L = Li
    x0 = LI_SD_X0 - LI_STEP_X0 + LI_SD_REAR + out
    return box(x0, L.sd_y - LI_CARD_W / 2, L.z_pi + LI_CARD_Z[0], LI_CARD_L, LI_CARD_W, LI_CARD_Z[1] - LI_CARD_Z[0])


def li_mock_camera():
    L = Li
    x0, y0 = li_cam_xy(0, 0)
    cam = box(x0, y0, L.z_back, CAM_H, CAM_W, 1.12)
    for u in CAM_HOLES_U:
        for v in CAM_HOLES_V:
            x, y = li_cam_xy(u, v)
            cam -= cyl(x, y, L.z_back - 1, 2.2, 3)
    s = CAM_HOUSING
    cam += box(L.lens_x - s / 2, L.lens_y - s / 2, L.z_front, s, s, LI_CAM_HOUSING_H)
    cam += cyl(L.lens_x, L.lens_y, L.z_front, LI_CAM_LENS_D, LI_CAM_FRONT)
    cw, cd, ch = LI_CAM_CONN
    cx0, cy0 = li_cam_xy(CAM_W / 2 - cw / 2, 0)
    cam += box(cx0, cy0, L.z_back - ch, cd, cw, ch)
    return cam


def li_mock_cable():
    """The 38 mm cable: out of the camera's connector toward the antenna end,
    a U-turn, back under the camera and down into FPC3. Returns the cable
    and its length along the path (straight corners, so a little short)."""
    L = Li
    t, w, w22 = LI_CABLE_T, LI_CABLE_W, LI_CABLE_W22
    y0 = L.cam_cy - w / 2
    fpc_top = L.z_pi + LI_FPC_TOP
    top = box(L.loop_x, y0, L.top_z - t / 2, LI_CAM_X0 - L.loop_x, w, t)
    turn = box(L.loop_x, y0, L.run_z - t / 2, t, w, L.top_z - L.run_z)
    run = box(L.loop_x, y0, L.run_z - t / 2, L.fpc_x + t / 2 - L.loop_x, w, t)
    down = box(L.fpc_x - t / 2, L.cam_cy - w22 / 2, fpc_top + 0.01, t, w22, L.run_z - fpc_top)
    length = (LI_CABLE_IN15 + (LI_CAM_X0 - L.loop_x) + (L.top_z - L.run_z)
              + (L.fpc_x - L.loop_x) + (L.run_z - fpc_top) + LI_CABLE_IN22)
    return top + turn + run + down, length


def li_check(b, l):
    L = Li
    board, cam = li_mock_board(), li_mock_camera()
    cable, cable_len = li_mock_cable()
    card = li_mock_card()
    probs = []
    for name, a, c in [("board/body", board, b), ("board/lid", board, l), ("camera/lid", cam, l),
                       ("camera/body", cam, b), ("camera/board", cam, board),
                       ("cable/body", cable, b), ("cable/lid", cable, l), ("cable/board", cable, board),
                       ("cable/camera", cable, cam), ("card/body", card, b), ("lid/body", l, b)]:
        v = (a ^ c).volume()
        if v > 1e-6:
            probs.append(f"{name} overlap {v:.2f} mm3")
    posts = compose([cyl(px, py, L.z_pt, LI_POST_D, 1) for px, py in LI_POSTS])
    v = (posts ^ li_mock_board(with_pcb=False)).volume()
    if v > 1e-6:
        probs.append(f"posts sit on board parts, overlap {v:.2f} mm3")
    # the cable fits if it is no shorter than the shortest path (U-turn right
    # at the camera's edge) and no longer than the longest (out at loop_x)
    shortest = cable_len - 2 * (LI_CAM_X0 - 1.5 - L.loop_x)
    if not shortest <= LI_CABLE_LEN <= cable_len:
        probs.append(f"the {LI_CABLE_LEN:.0f} mm cable does not fit a path of {shortest:.1f}..{cable_len:.1f} mm")
    return probs, board, cam, cable, (shortest, cable_len)


def li_report(b, l):
    """manifold3d's numbers for the two new solids and their clearances."""
    L = Li
    lines = []
    for name, m in [("body-lichee", b), ("lid-lichee", l)]:
        lines.append(f"  {name}: status {m.status().name}, {len(m.decompose())} body, "
                     f"volume {m.volume():.1f} mm3, genus {m.genus()}")
    search = 10.0
    parts = li_mock_board(with_pcb=False)
    pcb = rrect(0, 0, LI_L, LI_W, LI_R).extrude(LI_T).translate([0, 0, L.z_pi])
    band = box(-50, -50, L.z_pi + 0.05, 200, 200, LI_T - 0.1)   # PCB edge level: rails are below it
    housing = (box(L.lens_x - CAM_HOUSING / 2, L.lens_y - CAM_HOUSING / 2, L.z_front, CAM_HOUSING, CAM_HOUSING,
                   LI_CAM_HOUSING_H) + cyl(L.lens_x, L.lens_y, L.z_front, LI_CAM_LENS_D, LI_CAM_FRONT))
    sw, sh = LI_PLUG_SHELL
    ow, oh = LI_PLUG_OVERMOLD
    plug = (box(L.usb_mouth - 6.5, L.usb_y - sw / 2, L.usb_zc - sh / 2, 6.5 + 20, sw, sh)
            + box(L.usb_mouth, L.usb_y - ow / 2, L.usb_zc - oh / 2, 20, ow, oh))
    card_path =Manifold.batch_hull([li_mock_card(), li_mock_card(out=20.0)])
    cable, _ = li_mock_cable()
    gaps = [("body - board parts", b, parts),
            ("body - PCB edge (at PCB level)", b ^ band, pcb),
            ("lid - board parts", l, parts),
            ("lid posts - PCB top (by design)", l, pcb),
            ("lid window - lens housing and barrel", l, housing),
            ("body - USB-C plug shell and overmold", b, plug),
            ("body - microSD card, seated to fully out", b, card_path),
            ("body - camera cable", b, cable), ("lid - camera cable", l, cable)]
    for name, a, c in gaps:
        lines.append(f"  min gap {name}: {a.min_gap(c, search):.2f} mm")
    return lines


# ---- export ----------------------------------------------------------------
def write_stl(path, man):
    mesh = man.to_mesh()
    v = np.asarray(mesh.vert_properties, dtype=np.float32)[:, :3]
    t = np.asarray(mesh.tri_verts, dtype=np.int64)
    a, b, c = v[t[:, 0]], v[t[:, 1]], v[t[:, 2]]
    n = np.cross(b - a, c - a)
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)
    rec = np.zeros(len(t), dtype=[("n", "<f4", 3), ("v", "<f4", (3, 3)), ("attr", "<u2")])
    rec["n"] = n
    rec["v"][:, 0], rec["v"][:, 1], rec["v"][:, 2] = a, b, c
    with open(path, "wb") as f:
        f.write(b"tailvision case".ljust(80, b"\0"))
        f.write(struct.pack("<I", len(t)))
        f.write(rec.tobytes())


def print_ready(man):
    """Translate so the part sits on z = 0."""
    bb = man.bounding_box()
    return man.translate([0, 0, -bb[2]])


def render(man, direction, up, res=0.3, pad=3):
    """Orthographic shaded render of a part, looking along `direction`."""
    from PIL import Image
    d = np.array(direction, float)
    d /= np.linalg.norm(d)
    u = np.cross(np.array(up, float), d)
    u /= np.linalg.norm(u)
    v = np.cross(d, u)
    bb = np.array(man.bounding_box()).reshape(2, 3)
    corners = np.array([[x, y, z] for x in bb[:, 0] for y in bb[:, 1] for z in bb[:, 2]])
    cu, cv, cd = corners @ u, corners @ v, corners @ d
    us = np.arange(cu.min() - pad, cu.max() + pad, res)
    vs = np.arange(cv.max() + pad, cv.min() - pad, -res)
    start, end = cd.min() - 1, cd.max() + 1
    light = np.array([0.3, -0.5, 0.8])
    light /= np.linalg.norm(light)
    img = np.ones((len(vs), len(us), 3))
    dep = np.full((len(vs), len(us)), 1e3)
    for i, vv in enumerate(vs):
        for j, uu in enumerate(us):
            o = uu * u + vv * v + start * d
            e = uu * u + vv * v + end * d
            hits = man.ray_cast(list(o), list(e))
            if hits:
                n = np.array(hits[0].normal)
                t = hits[0].distance
                shade = 0.25 + 0.4 * max(0.0, float(n @ light)) + 0.35 * max(0.0, float(-n @ d))
                img[i, j] = np.array([0.75, 0.82, 0.95]) * shade * (1 - 0.3 * t)
                dep[i, j] = t * (end - start)
    edge = np.zeros(dep.shape, dtype=bool)
    edge[1:, :] |= np.abs(dep[1:, :] - dep[:-1, :]) > 0.6
    edge[:, 1:] |= np.abs(dep[:, 1:] - dep[:, :-1]) > 0.6
    img[edge] = 0.1
    return Image.fromarray((img * 255).astype(np.uint8))


def preview(path, b, l):
    try:
        from PIL import Image
    except ImportError:
        print("pillow missing, no preview", file=sys.stderr)
        return
    tiles = [
        render(b, (-0.5, 0.6, -0.6), (0, 0, 1)),
        render(l, (-0.5, 0.6, 0.6), (0, 0, 1)),
        render(b, (0, 1, 0), (0, 0, 1)),
        render(l, (0, 0, -1), (0, 1, 0)),
        render(b, (0, 0, 1), (0, 1, 0)),
        render(l, (0, 0, 1), (0, 1, 0)),
    ]
    w = max(t.width for t in tiles)
    h = max(t.height for t in tiles)
    sheet = Image.new("RGB", (3 * w, 2 * h), "white")
    for i, t in enumerate(tiles):
        sheet.paste(t, ((i % 3) * w + (w - t.width) // 2, (i // 3) * h + (h - t.height) // 2))
    sheet.save(path)


def copy_fresh(src, dst_dir):
    """Copy as a new file swapped into place, not a rewrite of the old one:
    folder watchers (Syncthing) see the rename, and nothing hard-linked to
    the old copy changes under it."""
    dst = os.path.join(dst_dir, os.path.basename(src))
    tmp = dst + ".tmp"
    shutil.copyfile(src, tmp)
    os.replace(tmp, dst)
    return dst


def main():
    ap = argparse.ArgumentParser(description="Build the case STLs.")
    ap.add_argument("--copy-to", metavar="DIR", action="append", default=[],
                    help="also copy the STLs into DIR (repeatable)")
    args = ap.parse_args()
    if FillRule is None:
        print("note: manifold3d 4.x: the STLs are the same shapes but not byte-identical to the "
              "committed ones; use manifold3d<4 (requirements.txt) to reproduce them", file=sys.stderr)
    here = os.path.dirname(os.path.abspath(__file__))
    out = os.path.join(here, "stl")
    os.makedirs(out, exist_ok=True)
    for header in (False, True):
        derive(header)
        suffix = "-header" if header else ""
        print("with pin header:" if header else "without pin header:")
        b = body()
        l = lid()
        probs, pi, cam = check(b, l)
        for p in probs:
            print("CHECK:", p)
        if not probs:
            print("checks: Pi, camera and posts clear")
        parts = {"body": b, "lid": l.rotate([180, 0, 0])}
        for name, man in parts.items():
            man = print_ready(man)
            path = os.path.join(out, f"{name}{suffix}.stl")
            write_stl(path, man)
            for d in args.copy_to:
                copy_fresh(path, os.path.expanduser(d))
            bb = man.bounding_box()
            print(f"{name + suffix:13s} {bb[3]-bb[0]:5.1f} x {bb[4]-bb[1]:5.1f} x {bb[5]-bb[2]:5.1f} mm, "
                  f"{man.volume()/1000:.1f} cm3, {man.num_tri()} tris, genus {man.genus()}")
        print(f"outer {OUT_L:.1f} x {OUT_W:.1f} x {Z_TOP + FLOOR:.1f} mm "
              f"(lens tip +{Z_LID - CAM_BOSS_H + CAM_FRONT - Z_TOP:.1f}), lens at x={LENS_X:.1f} y={LENS_Y:.1f}")
        preview(os.path.join(here, f"preview{suffix}.png"), b, l)
    print("LicheeRV Nano W:")
    b, l = li_body(), li_lid()
    probs, _, _, _, cable_len = li_check(b, l)
    for p in probs:
        print("CHECK:", p)
    if not probs:
        print("checks: board, camera, cable, card and posts clear")
    for line in li_report(b, l):
        print(line)
    for name, man in {"body": b, "lid": l.rotate([180, 0, 0])}.items():
        man = print_ready(man)
        path = os.path.join(out, f"{name}-lichee.stl")
        write_stl(path, man)
        for d in args.copy_to:
            copy_fresh(path, os.path.expanduser(d))
        bb = man.bounding_box()
        print(f"{name + '-lichee':13s} {bb[3]-bb[0]:5.1f} x {bb[4]-bb[1]:5.1f} x {bb[5]-bb[2]:5.1f} mm, "
              f"{man.volume()/1000:.1f} cm3, {man.num_tri()} tris, genus {man.genus()}")
    print(f"outer {Li.out_l:.1f} x {Li.out_w:.1f} x {Li.z_top + FLOOR:.1f} mm "
          f"(Wide lens tip +{Li.z_front + LI_CAM_FRONT - Li.z_top:.1f}), lens at x={Li.lens_x:.1f} y={Li.lens_y:.1f}, "
          f"cable path {cable_len[0]:.1f}..{cable_len[1]:.1f} mm for the {LI_CABLE_LEN:.0f} mm cable")
    preview(os.path.join(here, "preview-lichee.png"), b, l)
    print("no screws: Pi on pegs under the lid posts, camera on pegs under two clips, lid snaps in")
    for d in args.copy_to:
        print(f"copied to {d}")


if __name__ == "__main__":
    main()
