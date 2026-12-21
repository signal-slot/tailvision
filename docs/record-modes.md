# Recording modes per board: resolution, fps, exposure

Source for the per-board mode table in the READMEs. Every number carries
its source in brackets. "Not measured" means no run on a device recorded it.

Sources, short names:

- **lichee-readme**: `lichee/README.md`, section "Sensor modes (`--mode`)"
  (a table measured on tailvision-01, 10 s per row, `--full-exposure`) and
  the "Exposure" paragraph.
- **cvi.rs**: `src/record/cvi.rs` (`FAST`, `FRAME`).
- **rpicam.rs**: `src/record/rpicam.rs` (`MAX_FPS`, `DEFAULT_FPS`,
  `pixel_budget`); **rpicam_vid.rs**: `src/rpicam_vid.rs` (`VidOptions`).
- **caps**: `src/record_caps.rs` (`LICHEE_IMX708`, `PI_IMX708`).
- **modes.rs**: `src/sensor_modes.rs`.
- **exposure.rs**: `src/exposure_plan.rs`.
- **check-01**: `docs/recording-check.md` (verify-01, tailvision-01, the
  recordings table and "Full MCP replies").

The frame period is 1000 / fps. The "full-frame exposure" column is the
longest exposure that leaves no gap between exposures (see "Why full-frame
exposure"); the unseen time is the difference.

## LicheeRV Nano (SG2002, cvi-still, VENC H.264)

`cvi-still` offers two modes, both 2x2 binned, RAW10 on two lanes at
450 MHz (lichee-readme). "No smaller or faster mode is offered"
(lichee-readme). The 4608x2592 full-resolution mode appears in the `caps`
table (14 fps) but is not offered by cvi-still; see "Disagreements".

| Mode | Sensor frame | Binned / cropped; field of view | Max fps | Frame period at max | Full-frame exposure at max (period less 48 lines) | Measured fps (source) |
|------|--------------|---------------------------------|---------|---------------------|---------------------------------------------------|-----------------------|
| `wide` (default) | 2304x1296 | 2x2 binned, not cropped: all of 4608x2592, nothing lost (lichee-readme; cvi.rs `FRAME`) | 56.02 (lichee-readme; cvi.rs `full_max_fps` 56.02) | 17.85 ms (lichee-readme) | 17.21 ms (lichee-readme) | 56.022 fps at the `--framerate 56` run, 560 frames, 0 lost (lichee-readme); recorded 56.0 fps average through `record`, 839 frames, 1 dropped (check-01, try B, tailvision-01) |
| `fast` | 1536x864 | 2x2 binned and cropped to the central 3072x1728 of the sensor: two thirds of the width and of the height, the same scale; origin 384,216 in the wide frame (lichee-readme; cvi.rs `FAST`). A screen that reaches outside is cut off | 120.12 (lichee-readme; cvi.rs `max_fps`) | 8.33 ms (lichee-readme) | 7.88 ms (lichee-readme) | 120.119 fps, 1180 frames, 21 lost in 10 s, encoded 912x512 (lichee-readme). Not measured through the MCP `record` tool: check-01 try F fell back to wide because the screen was outside the fast field of view |

Measured rows by fps (lichee-readme, tailvision-01, bit rate 4 Mbit/s, size
left to the program). The frame period and exposure are the values the
program reports; the encoded size is what the encoder could keep up with.

| Mode, `--framerate` | Measured rate | Frame period | Exposure with `--full-exposure` | Encoded | Frames, lost (to a file) | H.264 level |
|---------------------|---------------|--------------|----------------------------------|---------|--------------------------|-------------|
| wide, 30 | 30.009 fps | 33.32 ms | 32.68 ms | 2304x1296 | 300, 0 | 5.0 |
| wide, 56 | 56.022 fps | 17.85 ms | 17.21 ms | 1920x1072 | 560, 0 | 4.2 |
| fast, 60 | 59.993 fps | 16.67 ms | 16.23 ms | 1536x864 | 600, 0 | 4.2 |
| fast, 90 | 90.039 fps | 11.11 ms | 10.66 ms | 1392x784 | 900, 0 | 4.2 |
| fast, 100 | 99.989 fps | 10.00 ms | 9.56 ms | 1232x688 | 998, 2 | 4.2 |
| fast, 120 | 120.119 fps | 8.33 ms | 7.88 ms | 912x512 | 1180, 21 (two runs discarded: 1201, 0 and 1194, 7) | 4.0 |
| fast, 120, `--roi 0.25,0.25,0.5,0.5` | 120.119 fps | 8.33 ms | 7.88 ms | 768x432, unscaled | 1167, 34 | 3.2 |
| fast, 120, `--width 1536 --height 864` | 120.119 fps | 8.33 ms | 7.88 ms | 1536x864 | 1009, 192 | 5.1 |

Other rates (wide at 48 or 50 fps, fast at 75 and so on) are not in the
measured table: not measured. A `--framerate` above the mode's maximum is
clamped (`--mode 1536x864 --framerate 200` recorded at 120.119 fps,
`fps_clamped` true, lichee-readme).

Exposure rule (lichee-readme, "Exposure"): the sensor needs 48 lines
(0.64 ms in the wide mode) after each exposure before the next can start, so
`--full-exposure` sets the exposure to the frame period less those 48 lines.
In the fast mode the same 48 lines are 0.44 ms (8.33 - 7.88 ms, from the
table). `exposure.rs` does the same arithmetic for the plan: exposure =
interval - overhead, gain scaled down to keep brightness, capped at 16x and
warned about (`MAX_GAIN`, `full_frame`).

## Raspberry Pi Zero W / Zero 2 W (rpicam-vid, Pi hardware H.264)

None of the Pi figures were measured on a Pi: `caps` and `modes.rs` both say
"not measured", and rpicam.rs says its limits are "not measured on a Pi".
The max fps below is the libcamera IMX708 mode list as copied into those
files.

| Mode | Sensor frame | Binned / cropped; field of view | Max fps (source) | Frame period at max | Full-frame exposure | Used by `record`? | Measured fps |
|------|--------------|---------------------------------|------------------|---------------------|---------------------|-------------------|--------------|
| 4608x2592 full | 4608x2592 | none; full array (modes.rs `Binning::None`; caps `Fov::Full`) | 14 (caps; modes.rs) | 71.4 ms | 71.4 ms asked with `--shutter` = 1e6 / fps (rpicam_vid.rs); libcamera may shorten it (rpicam.rs) | no: rpicam.rs caps fps at `MAX_FPS` 56 and caps say "likely beyond the hardware encoder on a Zero" | not measured |
| 2304x1296 binned | 2304x1296 | 2x2 binned, full field of view (caps `Fov::Binned`; modes.rs `crop: None`) | 56 (caps; modes.rs; rpicam.rs `MAX_FPS`) | 17.86 ms | 17.86 ms asked (same rule) | yes: the fastest mode that keeps the whole view; `DEFAULT_FPS` 30 when none is asked (rpicam.rs) | not measured |
| 1536x864 crop+binned | 1536x864 | 2x2 binned and cropped to (768,432) 3072x1728 of the array: central two thirds, narrower view (modes.rs `crop`; caps `Fov::Cropped`) | 120 (caps; modes.rs) | 8.33 ms | 8.33 ms asked (same rule); `rpicam_vid.rs` test notes 120 fps rounds the shutter down to fit the interval | no: rpicam.rs does not use it, "would move the screen box"; the option exists as `--mode 1536:864:10:P` (rpicam_vid.rs) | not measured |

Size actually recorded on the Pi: the analysis route is limited by a pixel
budget of 640x360x30 per second on a single core (Zero W) and 1280x720x30 on
more cores (Zero 2 W); the size shrinks as fps rises, width a multiple of 64
(rpicam.rs `pixel_budget`, `output_size`). The budget itself is "an
estimate ..., not measured". The default frame of `--roi`/`--analysis` is
1280x720 (rpicam.rs `FRAME`).

### Disagreements between the sources

These are for the docs item to resolve, not hidden:

- `caps` lists the LicheeRV modes as wide (56) and a 4608x2592 mode at 14 fps,
  and has no fast mode; cvi.rs and lichee-readme offer wide and fast only, with
  no 4608x2592. Table above follows lichee-readme and cvi.rs, because those
  describe what the program takes and carry measurements.
- `modes.rs` gives line times of 7.16 us (wide, LicheeRV), 6.5 us (fast) and
  readouts of 9.3 and 5.6 ms (`measured: true` only for the wide mode, derived
  from a 2494-line frame length). lichee-readme gives 13.36 us and 9.21 us per
  line and 17.3 and 8.0 ms readout (1296 lines x 13.36 us; 864 x 9.21 us).
  Use lichee-readme: it is what the driver was read for and measured.
- `modes.rs` says "Only the LicheeRV 2304x1296 mode was measured"; lichee-readme
  has measured rows for the fast mode as well (later work).

## The trade-off: resolution against fps

From lichee-readme (LicheeRV, measured on tailvision-01):

- **wide** sees everything, at up to 56 fps. Up to 48 fps the whole
  2304x1296 is encoded; above that 1920x1072 (the encoder and memory limit,
  about 145 Mpixel/s for the default size).
- **fast at 60 fps** sees the central two thirds at the wide mode's scale
  and matches a 60 Hz display frame for frame.
- **fast at 90 to 120 fps** gives a finer time step, but the encoder takes
  fewer pixels the faster it goes (above 60 fps a frame costs it about 6 ms;
  about 226 Mpixel/s for the rest). At 120 fps that is 0.48 Mpixel: the
  whole fast frame scaled to 912x512, or a `--roi` crop of that many pixels
  at full sharpness. A larger picture lost frames (1536x864 at 120 fps lost
  192 of 1201).
- 120 fps is at the edge of the board: 0 to 4 % of the frames were lost from
  one run to the next, more with `--analysis` or an SD-card write at the
  same time. Up to 60 fps nothing was lost.

On the Pi, nothing of this is measured. The code only records that the faster
mode crops the view, that it is not used, and that the Zero's CSI and encoder
may not sustain 120 fps (caps; rpicam.rs).

A faster mode that crops can lose the screen: check-01 try F asked for
`mode=fast`, and the screen (box 1268,984 460x312 of the full frame) reached
outside the fast field of view (384,216 to 1920,1080), so `record` used the wide
mode at 56.02 fps and said so in its reply.

## Why full-frame exposure catches a 16 ms event

A camera that exposes for 4 ms of every 17.9 ms frame sees only part of the
time; a display event that starts and ends between two exposures leaves no
trace. With the exposure equal to the frame period less the sensor's
unavoidable reset (48 lines, 0.64 ms in the wide mode at 56 fps, lichee-readme),
at most that reset goes unseen per frame, so an event of one display frame
(16.7 ms at 60 Hz) cannot fall between two exposures (lichee-readme;
exposure.rs `ExposurePlan::gap_us` and `coverage`). The Pi path asks for
`--shutter` of the whole frame interval and lets auto exposure move only the
gain (rpicam_vid.rs `full_frame_exposure`).

Two limits stay (lichee-readme): an exposure longer than the event mixes it
with what comes before and after, so at 30 fps (32.7 ms) a one-frame event
is at most half of what a camera frame collects, at 56 to 60 fps it is
usually split over two frames, and at 120 fps (7.9 ms) at least one camera
frame lies wholly inside it. And with the exposure fixed long a bright screen
can saturate even at the lowest gain (1.12), and motion blurs over the
whole frame period.

## Rolling shutter and refresh banding

The sensor reads line by line: the last line 17.3 ms after the first in the
wide mode (1296 lines of 13.36 us), 8.0 ms in the fast mode (864 lines of
9.21 us) (lichee-readme). A display also changes line by line at its own
rate, so a camera frame is not one instant of the screen. A change of the
whole screen shows as a boundary between two horizontal parts, old above or
below new, and that is one event seen by a rolling shutter, not a tear on the
screen (lichee-readme).

Banding is the beat between the camera's frame rate and the panel's
refresh (lichee-readme; the model is `src/banding.rs`, measured from row
profiles by `src/refresh_measure.rs`). Predicted for a 60 Hz panel
(lichee-readme; these follow from the timing, "the bands themselves were
not measured here"):

| Recording | Exposure against a 60 Hz refresh (16.67 ms) | Bands |
|-----------|----------------------------------------------|-------|
| wide, 30 fps | 1.96 periods | faint; drift at 60 - 2 x 30.011 = 0.02 Hz |
| wide, 56 fps | 1.03 periods | faint; move at 60 - 56.02 = 4 Hz (a cycle every 14 frames) |
| fast, 60 fps | 0.97 periods | faint and nearly still: 60 - 59.994 = 0.006 Hz |
| fast, 90 fps | 0.64 periods | strong; repeats every 3 frames, drifting at 0.03 Hz |
| fast, 120 fps | 0.47 periods | strong; alternate frames see alternate halves of a refresh, drifting at 0.06 Hz |

The Pi rows are not tabulated: not measured; the same arithmetic applies
with the Pi's rates (56, 120 fps).

Banding against a real glitch (lichee-readme, "Telling banding from a
glitch"):

- Banding is in every frame, lies along the camera's lines, and repeats with
  the beat period: frame differences that return every 2, 3 or 14 frames, or
  a slow steady drift. It is a steady or slowly drifting band.
- A glitch comes once or irregularly, follows the screen's own shape (its
  content, its edges), and differs from both neighbours; at 120 fps it lasts
  about two camera frames per display frame.
- Record a still screen first: the scores there are the banding baseline of
  that rate. In doubt, record again at 60 fps in the fast mode, where
  banding is weakest; a real event is still there.
- The glitch finder reports scores and a baseline rather than hiding
  them (`docs/glitch-tuning.md`; `tests/banding_vs_glitch.rs` checks banding
  is not reported as a glitch).

A 50 Hz display or mains-driven room light shifts the numbers the same way
(lichee-readme). rpicam-vid can be given `--flicker-period` (10000 us for
50 Hz lighting, 8333 us for 60 Hz) (rpicam_vid.rs); that is room light, not
the panel's refresh.
