# tailvision

Eyes and a finger for AI agents on a device's physical screen.

> **Status (2026-10-07):** work in progress. Builds, unit tests and the SD
> image pipeline work; nothing has been verified on real hardware yet
> (camera capture, screen detection on real frames, USB gadget, hotspot).

A Raspberry Pi Zero W (or Zero 2 W, or a LicheeRV Nano W) with a camera module
points at the LCD of a board under
development, and plugs into that board's USB port as a touch screen and a
keyboard (a USB Ethernet link and a serial console can be added for debugging). An AI agent (Claude Code, or anything that
speaks MCP) calls `take_screenshot` and sees what is really on the panel:
rendering glitches, colours, fonts, the state right after boot, things a
host-side screenshot cannot show. Then it calls `tap` and presses what it saw.
Think of a NanoKVM for devices that have no HDMI output: the video comes
through a camera, the input through USB.

[日本語版 README](README.ja.md)

```
AI agent ──(Tailscale / HTTP)──▶ Pi Zero W / LicheeRV Nano W: tailvision ──(CSI)──▶ camera module ──▶ target's LCD
                                       │     └──(USB, one cable)──▶ target: touch + keyboard + power
PC ──(USB, the same cable)──▶ setup: name, Wi-Fi, Tailscale (setup page in Chrome/Edge, or a terminal)
```

## What you get

- One static Rust binary. No Python, no OpenCV, no C libraries.
- MCP over Streamable HTTP at `/mcp`, with a bearer token that exists from the
  first boot. The camera is never open to the network.
- Setup over the USB cable: plugged into a PC, the unit is also a serial
  port, and the setup page (<https://signal-slot.github.io/tailvision/>, Chrome or Edge)
  or any terminal program sets its name, its Wi-Fi and Tailscale. The PC
  stays on its own network the whole time.
- A page at `/` with the same settings, open from the tailnet without any
  password.
- Tailscale built in, so the unit is reachable by name from anywhere.
- The board's green LED shows the state at a glance.

## MCP tools

| Tool              | Returns | Notes                                                                 |
| ----------------- | ------- | --------------------------------------------------------------------- |
| `take_screenshot` | image + text | The LCD only, found in the frame and perspective-corrected, as JPEG; the text gives the size, the corners and how much of the frame the screen fills |
| `capture_debug`   | image + text | The camera frame with every screen found outlined in yellow and numbered from the left, and the outline `take_screenshot` would use in green (big dot = top-left); the text gives the corners of every numbered screen (`screen N: TL=… BL=…`, frame pixels to 0.1 px), for `screen=N` or `manual_corners` |
| `tap`             | text    | Touch a point, in pixels of the last `take_screenshot` image          |
| `swipe`           | text    | Drag between two points of the last screenshot                        |
| `type_text`       | text    | Type ASCII text on the USB keyboard (US layout; `\n` Enter, `\t` Tab, other characters skipped) |
| `calibrate_camera`| image + text | Measure focus/exposure/white balance once and lock them (`lock=false` to undo); on a wide-angle module also the lens distortion |
| `press_key`       | text    | One key with modifiers, e.g. `enter`, `ctrl`+`c`, `f5`                |
| `list_formats`    | text    | Pixel formats and frame sizes of a UVC camera; sensor and modes of a CSI module |
| `record`          | text + image | Film the screen for 1..60 s as an H.264 MP4 and run the glitch finder (CSI camera only); see [Recording](#recording-and-the-glitch-finder) |

The server's MCP instructions tell an agent how to drive a device with
these: screenshot, act, screenshot again; coordinates are pixels of the last
screenshot; what to do when detection is off (dark screens, a screen that
overflows the frame, stickers on the bezel); that keys go through the device's
input method. `take_screenshot` finds the screen on every call (the camera need not be
fixed). Parameters (`capture_debug` takes the same ones, except `raw`):
`raw=true` returns the whole camera frame;
`reuse_detection=true` keeps the previous corners (faster on a fixed rig);
`screen=N` picks one of several screens in view, numbered as `capture_debug`
draws them (1 = leftmost; it looks for every screen, so it is slower);
`region=[x0,y0,x1,y1]` is a rough box, in pixels of the `capture_debug`
frame, inside which the screen is detected;
`manual_corners=[[x,y],...]` (four points, any order, in `capture_debug`
pixels) overrides detection; `output_width`/`output_height`,
`margin_ratio` (-0.5..0.5, default 0), `rotation_degrees` (0, 90, 180 or 270,
default 0), `flip_horizontal`, `flip_vertical`, `min_area_ratio` (default
0.05); and the capture controls `width`/`height` (given together; default the
camera's largest size), `skip_frames` (default 10), `quality` (default 85).

The image comes out the way the camera sees it. The camera may be held at any
angle and may move between calls, and the unit never guesses which way is up:
there is no stored orientation. The agent looks at the picture and, if the
text reads sideways or upside down, calls again with `rotation_degrees`. Tap
and swipe coordinates always refer to the image the agent received, whichever
rotation it had, so that stays consistent.

Detection looks for the LCD-likeliest convex quadrilateral: candidates from
straight edges, bright/dark masks and the extent of bright UI content, scored
by aspect ratio, size, how much of the content they contain and whether a real
brightness step runs along their border. A dark panel on a dark surface with
no visible bezel is the hard case; there the result is the extent of what is
drawn on the screen. Check with `capture_debug` and fall back to
`manual_corners` when it gets it wrong.

Touch coordinates are pixels of the image the agent just received, so the
agent can look, decide and tap without knowing anything about the camera. The
unit maps them through the detected corners onto the device's touch screen
(`frame_coords=true` accepts raw-frame pixels instead, as seen in
`capture_debug`). `tap` takes `x` and `y` (pixels of the last `take_screenshot` image) and holds the finger down for `hold_ms` (default 60, at
most 10000); `hold_ms=800` is a long press. `swipe` takes `x1`,`y1`,`x2`,`y2`
and `duration_ms` (default 300, clamped to 50..10000). `type_text` takes `text` (printable ASCII; `\n` is Enter, `\t` is Tab, other
characters are skipped). `press_key` takes
`key` (a character, or `enter`, `esc`, `tab`, `backspace`, `space`, `up`,
`down`, `left`, `right`, `home`, `end`, `pageup`, `pagedown`, `delete`,
`f1`..`f12`) and `modifiers` (`ctrl`, `shift`, `alt`, `gui`, joined with `+`).
`tap`, `swipe`, `type_text` and `press_key` fail when the USB gadget is not
active (`--no-gadget`, or no USB device controller).

Two camera stacks: a CSI camera module through libcamera (`rpicam-still`,
exposure/white balance/autofocus settle for `--csi-settle-ms`, default 1.5 s),
or a UVC webcam through V4L2 (MJPEG passed through with the Huffman tables
inserted, YUYV encoded on the Pi, the first `skip_frames` frames dropped).
`--camera auto` picks the CSI module when libcamera sees one.

## HTTP endpoints

| Path         | Purpose                                                        |
| ------------ | -------------------------------------------------------------- |
| `/`          | Setup page                                                     |
| `/screen.jpg` | The detected screen, `?ow=800&oh=600&reuse=1`, plus `w`, `h`, `skip`, `q` as for `/shot.jpg` |
| `/debug.jpg`  | The camera frame with the detected outline drawn on, same query as `/screen.jpg` |
| `/shot.jpg`  | Raw frame, `?w=1280&h=720&skip=10&q=85`, for curl and browsers |
| `/mcp`       | MCP (Streamable HTTP)                                          |
| `/record.mp4`, `/recordings/<id>/<file>` | Record and download, see [Recording](#recording-and-the-glitch-finder) |
| `/api/state` (GET), `/api/wifi/join`, `/api/wifi/forget`, `/api/wifi/rescan`, `/api/go-online`, `/api/cancel`, `/api/hostname`, `/api/tailscale/key`, `/api/tailscale/login`, `/api/tailscale/logout`, `/api/key/generate` (POST) | What the setup page itself calls; open from the hotspot and the tailnet only, like the page |
| anything else | From the tailnet, redirects to `/`; from the hotspot, to `http://<hostname>.local/`. Any other client gets 403, or 401 for `/mcp`, `.jpg`, `/record.mp4` and `/recordings/` paths without the access key. On the hotspot the OS connectivity probes land here too, so joining it pops up the "sign in to network" window on the setup page |

Default port 80 (`--bind`).

Every `/api/*` POST must carry `Content-Type: application/json` or the
header `X-Tailvision: 1`, which a cross-site form cannot send; without
either it is refused (415) before anything runs. The POSTs that take a body (`/api/wifi/join`,
`/api/wifi/forget`, `/api/hostname`, `/api/tailscale/key`) read JSON and need
`Content-Type: application/json`; any other content type is refused (415).
The rest take no body. Replies are JSON.

A request whose `Host` header does not name the unit (its hostname, with or
without `.local`, its tailnet name, `localhost`, or one of its own addresses)
is refused with 421, against DNS rebinding. A hotspot client gets the
redirect to the setup page instead when the name is one of the OS
connectivity probes or the path is not one the unit serves.

## Recording and the glitch finder

The `record` MCP tool films the screen for `seconds` (1..60, default 10) as an
H.264 MP4 and runs a glitch finder on it, to catch corruption or flicker that
happens once every few seconds and may last one display frame. It holds the
camera for the whole run (`take_screenshot` and the other camera tools wait).
Options: `seconds`, `fps`, `crop` (record only the detected screen, default
false), `mode` (`auto`, `full` or `fast`, see the table below; boards with one
mode ignore it and say so), `full_exposure` (default true), `analyse`
(default true) and `take_screenshot`'s screen selection (`screen`, `region`,
`reuse_detection`, `manual_corners`, `min_area_ratio`). The reply is a text
report, links to `video.mp4` and `report.json`, and, for up to 3 of the worst
events (sorted by score, worst first; each
with its `frames` and `area_box` in the report), a contact sheet of the frames
before, during and after it (else the four-panel still). It needs a CSI camera
module; a UVC webcam cannot record.

Without `fps` the LicheeRV records at the highest rate the chosen mode
allows: with `mode` `auto` (the default) that is `fast` at 120 fps when the
screen fits its view, otherwise `full` at 56.02 fps (a board with one mode
runs at the highest rate it delivers). Ask for `fps` 30 for the old 30 fps
rate. A request above the mode's limit is clamped and the reply says what the
camera got.

Files go to `--record-dir` (default `<state-dir>/recordings`; keep it on flash
or SD, not tmpfs: a directory in RAM is refused, and so is a recording that
would not fit in the free space or the free memory); the newest 5 recordings are kept, so fetch a recording with
a suspicious event before the sixth one pushes it out.

Example call (the URL form is `/record.mp4?seconds=5&crop=1&reuse=1`; `crop=1` is `"crop": true`, `reuse=1` is `"reuse_detection": true`):

```json
{"method": "tools/call", "params": {"name": "record", "arguments": {"seconds": 5, "crop": true}}}
```

The reply (shape only; the report text, the stills and the figures depend on the run):

```json
{"content": [
  {"type": "text", "text": "<report> download ... MP4 http://<host>/recordings/<id>/video.mp4 , report http://<host>/recordings/<id>/report.json"},
  {"type": "resource_link", "uri": "http://<host>/recordings/<id>/video.mp4", "name": "video.mp4", "mimeType": "video/mp4", "size": <bytes>},
  {"type": "text", "text": "MP4: http://<host>/recordings/<id>/video.mp4"},
  {"type": "text", "text": "event 1 (sheet-1.jpg, http://<host>/recordings/<id>/sheet-1.jpg): ... the frames before, during and after it, each labelled with frame number and time"},
  {"type": "image", "mimeType": "image/jpeg", "data": "<sheet-1.jpg (else glitch-1.jpg: before | glitch | after | difference), up to 3 events, each after its label>"}
]}
```

Stored files are served as `/recordings/<id>/<file>` (`video/mp4` for the
video); there is no flat `/recordings/<name>.mp4`.

| Route | Purpose |
| --- | --- |
| `/record.mp4?seconds=N` | Records, then streams the MP4 (GET only). Query: `seconds`, `fps`, `crop`, `full_exposure`, `analyse`, `screen`, `region=x0,y0,x1,y1`, `mode`, `reuse` or `reuse_detection`, `min_area_ratio`; booleans are `1`/`0` |
| `/recordings/<id>/video.mp4`, `report.json`, `video.json`, `video.scores.csv`, `glitch-<n>.jpg`, `sheet-<n>.jpg` | A stored recording file (`sheet-<n>.jpg`: the contact sheet of event n, frames before, during and after it; `video.json`: the recording's metadata; `video.scores.csv`: per-frame glitch scores, when analysed) |

Both routes follow the access rules below: off the tailnet and hotspot they
need `Authorization: Bearer <key>` (no `?key=`). Example:

```
curl -H "Authorization: Bearer <key>" -o clip.mp4 \
  "http://tailvision/record.mp4?seconds=5&crop=1"
```

The answer is `video/mp4` with the figures in `x-tailvision-` headers (fps,
frames, dropped, duration, glitch events, resolution) and a `link` to
`report.json`. On tailvision-02 a 15 s recording came back as 450 frames,
30.01 fps, 0 dropped, and the file had the same md5 as the one stored on the
unit.

### Modes: resolution against frame rate

Measured on the LicheeRV Nano with the Camera Module 3 Wide (IMX708), always
with `full_exposure` on, so the exposure is the frame period less the sensor's
48 lines (0.64 ms in the wide mode, 0.44 ms in the fast one). The sensor and
the ISP deliver every rate; the encoder limits the picture size. Sources:
`docs/recording-check.md` (tailvision-02 and tailvision-01) and the
imx708-fast-mode measurements in [lichee/README.md](lichee/README.md).

| Mode and `fps` | Recorded size | Rate | Exposure (share of the frame period) | Frames lost by the camera |
| --- | --- | --- | --- | --- |
| `full`, 30 (asked for with `fps` 30) | 2304x1296 | 30.01 fps | 32.7 ms (98 %) | 0 of 450 |
| `full`, 56 | 1920x1072 | 56.02 fps | 17.2 ms (96 %) | at most 1 in each of 15 recordings of 5 to 20 s |
| `fast`, 60 | 1536x864 | 59.99 fps | 16.23 ms (97 %) | 0 of 600 |
| `fast`, 90 | 1392x784 | 90.04 fps | 10.66 ms (96 %) | 0 to 15 of 900 |
| `fast`, 120 | 912x512 | 120.12 fps | 7.88 ms (95 %) | 0 to 49 of 1201 on tailvision-01; 468 of 1797 and 1265 of 3603 with a crop on tailvision-02 |
| Pi Zero W / Zero 2 W (`rpicam-vid`) | not measured | not measured | not measured | not measured: not run on a Pi |

The trade-off: `full` sees the whole frame at up to 56 fps (2304x1296 up to 48 fps,
scaled to 1920x1072 above). `fast` is a crop of the sensor's centre (two
thirds of the width and of the height): it sees less, but 120 fps gives a time
step of 8.33 ms, so a display frame of 16.7 ms covers at least one whole
camera frame, and a one-frame glitch is not diluted into its neighbours. The
encoder's pixel budget shrinks as the rate rises, so at 120 fps the picture is
small (912x512, or a 768x432 `region` crop at full sharpness), and at 120 fps
the camera loses frames (the board is at its limit); a lost frame is
a gap a one-frame glitch can fall into. The report counts them
(`dropped`) and the camera line says so. If the screen leaves the fast view
(384,216 to 1920,1080 of the full frame) `fast` is refused with that reason and
`full` is used, its rate capped at 56.02 fps (which is also what it records
at without `fps`).

`ffprobe` on the files from tailvision-02: `h264`, High profile; 2304x1296,
30.01 fps, 450 frames, 14.995 s; and for tailvision-01 1920x1072 at level 4.2,
56.02 fps, 1120 frames, 19.992 s. `ffmpeg -f null` decodes them without an
error. The packet time stamps strictly increase also at 120 fps (the 88.64 fps
and 77.95 fps averages there are the delivered rate, after the lost frames).

Cost on the unit (tailvision-02, one recording of 15 s): 2 to 6 MB more
memory in use and about 50 MB still available, tailvision 31 to 40 % of the
CPU, `cvi-still` 13 to 15 %; the MP4 goes to the SD card, not to RAM. Stills
are not slower: the median of `/shot.jpg` was 4.74 s before and 4.61 s after
installing (tailvision-02), and 2.46 s against 2.47 s on tailvision-01.

### Reading the report

- **Start-up frame.** Every lit recording on tailvision-01 shows a dip of
  about 58 % at frame 37 (0.07 s at 56 fps) that lasts: the camera's auto
  exposure settling. It is reported, usually as weak (6.4 to 8.0), once as 8.1,
  over the glitch threshold of 8. Treat a lasting dip in the first 40 frames as warm-up.
- **Camera moved.** If the camera or the scene around the screen shifts and
  stays shifted, the reply warns "camera or scene moved at frame N … and
  stayed moved" and `report.json` has a `scene_motion` entry: events after
  that frame can be the move itself. Keep the camera still and record again
  without `reuse_detection`. A shift that returns is left to the events.
- **Dark rooms and noise.** In a dim room auto exposure raises the gain to
  512 under `full_exposure`, and the frame-to-frame noise (13 to 21 % of the
  screen's contrast) is above the threshold: one recording reported a noise
  frame as a glitch (score 9.9), and another missed a real 3.2 s blanking of
  the screen (a 46 % brightness drop within two frames) because its steps were
  smaller than the noise. After `calibrate_camera` a recording with
  `full_exposure` false kept gain 16, still exposed 95 to 98 % of the frame
  period, and the baseline fell from 13.2 to 3.0 (the 15 s file from 47.4 to
  8.7 MB). The score is in % of the screen's contrast; read the baseline
  line before the events.
- **A one-frame glitch.** The finder was checked on real recordings with known
  frames injected afterwards with ffmpeg and the host-side `glitch_scan`:
  frame 300 inverted (one frame) was found as a transient, score 66.1 at
  5.355 s, and frames 600 and 601 brightened by 60 as a flicker, score 37.5 at
  10.710 s, 4.7 to 8.3 times the threshold, while the untouched file had
  nothing above 2.5. That tests the finder, not the camera.
- **The AM62P flicker** (the screen that flickers about every 2 s) has not been
  recorded yet. When tailvision-01 was checked (15 recordings, 4 min 30 s), the
  camera did not see the AM62P's screen, only an unlit TFT, so no period,
  duration or look of that flicker is given here. What carried over: when
  auto detection fails or the box leaves the frame (the reply then warns that
  the whole frame is analysed), give `manual_corners` or a `region`; on the
  dark scene `manual_corners` worked where `capture_debug` found no screen.
  Re-aim the camera first (a person has to do that), find the region with
  a fresh `capture_debug`, then:

```json
{"method": "tools/call", "params": {"name": "record", "arguments": {"seconds": 20, "fps": 56, "mode": "full", "manual_corners": [[1315, 985], [1690, 1070], [1690, 1290], [1285, 1290]]}}}
```

  The corners are those used on the TFT on tailvision-01, an example of the
  form, not the AM62P's screen. A real reply (tailvision-01, 20 s at 56 fps,
  dark room, nothing to report; the figures are the same kind as for an event,
  which adds a line `looks like:` and a still):

```
recorded 20.0 s: 1920x1072 H.264, 1120 frames, 56.0 fps average, 29.2 MB
camera: mode 2304x1296, 56.02 fps (frame period 17.9 ms); exposure 17.2 ms = 96% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 1120 frames, 0 dropped by the camera, 0 encoder errors
glitch analysis of the box 1268,984 460x312 (Manual screen corners):
frames 1120 (dropped 0), 56.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 26.1, p95 26.4, max 26.9
events: none (no frame stood out from its neighbours by 2 or more)
```

### Rolling shutter, refresh banding and real glitches

The sensor reads the frame line by line (the last line 17.3 ms after the first
in the wide mode, 8.0 ms in the fast mode) and the display refreshes line by
line at its own rate. So a camera frame is not one instant: a one-frame change
of the screen can appear as a boundary between old and new content, and where
it lies depends on when the change came. When the two rates differ (56 fps
against a 60 Hz display, a beat of about 4 Hz), bands run across the picture
and drift. Telling them apart:

- Banding is in every frame, lies along the camera's lines and repeats at the
  beat period, so the frame-to-frame differences stay about the same and
  return every few frames (every 14 at 56 fps against 60 Hz). A real glitch
  comes once or irregularly, differs from both neighbours while they agree
  with each other, and follows the screen's own content and edges.
- The finder subtracts a steady drift and gives each event a banding score
  next to its other scores. In the 9 recordings on tailvision-02
  `banding` was none and every event's banding score was 0.00: no banding was
  seen on the saturated lit panels or the tablet's lock screen; the events
  shown from tailvision-01 (the unlit TFT) also score 0.00. The predicted strength per rate is in
  [lichee/README.md](lichee/README.md); it was not measured.
- Judge by the scores, not by eye: scores that return at the beat period are
  banding, a lone score well above the rest is a glitch. A recording of a
  still screen is the baseline. If in doubt, record again at `fast` 60, where
  banding is weakest; a real event is still there.

### Pi Zero W and Zero 2 W

The Pi backend uses `rpicam-vid` with the Pi's hardware H.264 encoder and
answers with the same fields as the LicheeRV (`fps`, `frame_period_us`,
`exposure_us`, `fps_clamped`, `requested_fps`, `max_fps`, `frames`, `dropped`,
`encoder_errors`), plus `backend`, `route`, `encoder` and
`measured_on_a_pi` (always false). The LicheeRV Nano uses `cvi-still` (see
[lichee/README.md](lichee/README.md)). **The Pi path has not been run on a Pi:**
it was tested only with a stand-in `rpicam-vid`, so no rate, exposure or load is
given here. Without `rpicam-vid` the reply says so plainly, and so it does
for a UVC webcam. What a first run on a board should check: the encoder driver
and layout in the log line "recording encoder", the I-period and level,
where `--roi` lands, CPU load and dropped frames at 640x360 on a Zero W and at
1280x720 on a Zero 2 W, whether a 56 fps request really runs at 56 fps, and the
exposure `rpicam-vid` applies.

## First boot

1. Flash the image, plug in the camera and power, switch on. The very first
   boot of a Zero W takes about 7 minutes (partition resize, reboot, then a
   slow cloud-init run); later boots take about a minute.
2. On its first start the unit names itself **`tailvision-xxxx`**, `xxxx`
   being the last four hex digits of its Wi-Fi MAC (print them on the label),
   so several units have distinct mDNS and Tailscale names. The name
   follows the board: move the card to another Zero W and it takes that
   board's digits at the next start. A name you set stays. (On a LicheeRV
   Nano the boot partition is `/boot`, the service log is
   `/var/log/messages` and the LED is the user LED; see
   [lichee/README.md](lichee/README.md).)
3. Plug the unit into a PC with a USB data cable (the port it uses for touch
   and keyboard) and wait about a minute. The PC sees a touch screen, a
   keyboard and a serial port named "tailvision". The PC keeps its own
   network: nothing on it changes.
4. Open the setup page, <https://signal-slot.github.io/tailvision/>, in Chrome or Edge
   on that PC, press **Connect** and pick "tailvision". (Safari, Firefox and
   phones cannot talk to a USB serial port.) Without a browser, open the
   port in any terminal program (`picocom /dev/ttyACM0`, `screen`, PuTTY) and
   press Enter: the same steps as questions and answers. `help` lists the
   single steps (`status`, `wifi`, `name`, `login`).
   - **Name**: the unit's name; change it when you run several units. The
     `.local` name and the Tailscale name follow.
   - **Wi-Fi**: the unit lists the networks it sees; pick one and enter its
     password. The unit joins it (up to a minute) and says whether it
     reaches the Internet.
   - **Your tailnet**: "Add to my tailnet" opens the Tailscale page on the
     PC; sign in and approve the unit. Right after the unit joined a
     network, the link can take up to a minute to arrive.
   - **Done**: the page shows the `claude mcp add` command for the unit.
5. Unplug the unit from the PC and plug it into the device it should look at
   and control.
6. When the Wi-Fi changes (another place, a new password), plug the unit
   into a PC again and repeat the Wi-Fi step.

An unconfigured unit's console asks for no password; a set-up unit locks it
(see The USB setup lock below). It offers these settings only, never a shell, and prints nothing until
something is typed, so a device under test that opens the port sees a quiet
line. `--no-usb-setup` leaves the serial port out. The page is
[web/index.html](web/index.html), published by
`.github/workflows/pages.yml`; it only talks to the unit over USB.

Once the unit is on the tailnet, `http://tailvision-xxxx/` has the same
settings plus the access key and its `claude mcp add` command, "Generate a new
key", and **Tailscale, log out**, which removes the unit from the tailnet so
it can be handed on (set it up over USB again afterwards).

### The USB setup lock

An unconfigured unit has an open setup console and asks for no code. Once a
unit is set up, the cable goes to the device under test, which is the USB host
and must not be able to change the Wi-Fi, the name or the tailnet. So a set-up
unit locks its console, and changing those settings again needs the **setup
code**.

- **The code.** When setup finishes, the console and the setup page show a
  code of 8 characters in two groups, like `ABCD-EFGH`, from an alphabet
  without look-alike characters (no 0/O, 1/I/L). It comes from the operating
  system's secure random source and is kept in the state directory, readable
  by root only. It is never logged and never written to the status file.
  When it is typed, case and the dash do not matter. Wrong codes bring a
  growing delay, and a restart of the service does not reset it, so
  power-cycling the unit does not speed guessing up.
- **Set up** is a persistent flag, set the first time Tailscale is Running.
  It stays set when the key expires, Tailscale stops or needs a login, and
  when the Wi-Fi is lost: those never unlock the console.
- **When the lock starts.** At every start of the service, and when the USB
  cable is unplugged from the host. A person still at the PC right after
  setup can therefore correct a mistake; an unlock lasts until the cable is
  unplugged or the unit restarts. Unplug detection reads the USB device
  controller's state (`/sys/class/udc/*/state`) and the hangup of the serial
  port, and it was proven on the LicheeRV Nano only. It was not run on a
  Raspberry Pi board, so on the Pi the lock starts at a restart of the
  service unless that is proven on a board. There is no open window after
  boot (the device under test could power-cycle the unit over USB), and the
  console is never switched off completely either.
- **What a locked console shows:** the product, the unit's name, the
  version, that the unit is set up and locked, and whether Wi-Fi and
  Tailscale are connected (yes or no). It shows no network name, address,
  tailnet name or `claude mcp add` command, and never a login link.
  Scanning, changing the Wi-Fi or the name, and the Tailscale login are
  refused with a clear "locked" answer, in the JSON protocol and in the text
  commands alike. The code unlocks it (a masked prompt in a terminal).
- **A forgotten code.** Open the unit's own setup page over the tailnet
  (`http://tailvision-xxxx/`): it shows the code, to tailnet clients only,
  like the access key (the hotspot, the LAN and everyone else do not see
  it), and can generate a new one. Without a tailnet, put an empty file named
  `usb-setup` on the boot (FAT) partition and restart the unit: it opens the
  console once, and the service deletes the file. If the delete fails (a
  read-only partition), the file stays and opens the console at every start
  until it is removed by hand. It changes nothing else: the code stays.
- **Log out vs expiry.** **Tailscale, log out** on the tailnet page clears
  the set-up flag and the code, so the unit can be handed on and set up anew
  without a code. A key expiry does not.
- **Existing units.** At the first start of this version, a unit that is
  logged in to Tailscale counts as set up, gets a code (see it on the tailnet
  page) and starts locked. A unit that was never on a tailnet is not locked.
- **No remembering in the browser.** The setup page at
  signal-slot.github.io does not remember the code (no `localStorage`, no
  IndexedDB): that storage is shared with every other project page of the
  organisation, and any of them could read the code. It is typed each time,
  and the field has autocomplete off.
- **Unchanged:** `--usb-console` and the `usb-console` file (a login on the
  port), `--no-usb-setup`, and the opt-in hotspot keep their meaning.

### The setup hotspot (off by default)

Earlier versions were set up from a phone over a Wi-Fi hotspot of the unit.
That is still there with `--hotspot` on the service's command line: a unit
without a network for 60 seconds (`--hotspot-after`) raises
**`tailvision-xxxx-setup`** (WPA2, password **`tailvision-setup`** unless
the unit has its own, see below), serves the setup page at
`http://10.42.0.1/`, and retries the saved networks every 10 minutes
(`--hotspot-retry`). The LED blinks fast while the hotspot is up. A board
with one radio drops the hotspot for about a minute while it joins a
network, and the phone's "sign in to network" window closes with it; that
is why setup moved to the USB cable.

**Upgrade note:** a unit deployed before the hotspot became opt-in that
passes only `--hotspot-after` (without `--hotspot`) no longer raises the
hotspot after upgrading. `--hotspot-after` on its own does nothing: add
`--hotspot` to its arguments (`ExecStart` on the Pi, `TAILVISION_ARGS` on the
LicheeRV Nano) to get it back. `--no-hotspot` still wins over `--hotspot`.

### LED (the green ACT LED on the board)

| LED                      | State                                        |
| ------------------------ | -------------------------------------------- |
| short blip every 2 s     | looking for a network                        |
| fast blink (0.2 s)       | setup hotspot is up                          |
| slow blink (1 s)         | on Wi-Fi, Tailscale not logged in            |
| solid                    | Wi-Fi and Tailscale both up: ready to use    |

### Who can do what

Access is decided by the path a request comes in on, never by a password a
person types.

- From the setup hotspot everything is open: whoever has the hotspot's WPA2
  password is standing next to the unit.
- From the tailnet everything is open too: Tailscale has authenticated the
  peer (`tailscale whois`), and the tailnet's ACL decides who reaches the unit
  at all. `claude mcp add` needs no header there.
- From anywhere else (the Wi-Fi the unit joined, for instance) the setup page
  is refused, and `/mcp`, the `.jpg` endpoints, `/record.mp4` and `/recordings/` need
  `Authorization: Bearer <key>` (`?key=` also works for `/shot.jpg`, the raw
frame, only). The key
  exists from the first start and is shown on the setup page, to tailnet clients only (the hotspot and
  everyone else see no key there), for copying into
  an agent's configuration; it is for agents, not for people. Without it
  those paths answer 401, the setup page 403.
- "The hotspot" means clients on 10.42.0.0/24 (not the unit's own address,
  10.42.0.1) and, while the hotspot is up, a peer on the Wi-Fi interface's
  IPv6 link-local address (a phone that found `tailvision-xxxx.local`).
  "The tailnet" means a source address in Tailscale's ranges
  (100.64.0.0/10, fd7a:115c:a1e0::/48) that `tailscale whois` confirms as a
  peer.
- Units can ship with their own hotspot password: write it to
  `hotspot-password` on the boot (FAT) partition and print it on the label.
  It must be 8 to 63 characters (WPA2); the service refuses to start with a
  shorter one.
- The hotspot's name is `<hostname>-setup` and a Wi-Fi name holds 32 bytes, so
  keep a hostname you set to 26 characters or fewer. The setup page accepts up
  to 63, but a longer one does not fit in the hotspot's Wi-Fi name.

### When a unit never shows up

Put its card into any PC and read `tailvision-status.txt` on the boot (FAT)
partition: Wi-Fi state, hotspot, Tailscale state and the last error, rewritten
whenever something changes. The systemd journal on the root partition is
persistent too (`journalctl -D <mount>/var/log/journal -u tailvision`).
On a LicheeRV Nano there is no journal: the log is `/var/log/messages`
(`logger -t tailvision`), and the boot partition is `/boot`.

Files on the boot partition that the unit reads:

| File                 | Purpose                                                  |
| -------------------- | -------------------------------------------------------- |
| `wifi-country`       | ISO 3166-1 alpha-2 code; needed before Wi-Fi may transmit |
| `hotspot-password`   | per-unit WPA2 password for the setup hotspot             |
| `tailscale-authkey`  | joins the tailnet on boot, then the file is deleted      |
| `usb-ethernet`       | while it exists, the debugging USB Ethernet link is on   |
| `usb-console`        | while it exists, the USB serial port carries a login instead of the setup console |

`tailvision-status.txt` itself is written by the unit (`--status-file`).

## Registering with Claude Code

Copy the command shown on the setup page:

```bash
claude mcp add --transport http tailvision http://tailvision/mcp \
  --header "Authorization: Bearer <key>"
```

or in `.mcp.json`:

```json
{
  "mcpServers": {
    "tailvision": {
      "type": "http",
      "url": "http://tailvision/mcp",
      "headers": { "Authorization": "Bearer <key>" }
    }
  }
}
```

`tailvision` resolves through Tailscale MagicDNS from anywhere, and
`tailvision-xxxx.local` through mDNS on the same LAN.

## Hardware

- Raspberry Pi Zero W (or Zero 2 W). Pi OS Lite 32-bit, Trixie or later.
  Or a Sipeed LicheeRV Nano W with a Camera Module 3 (or 3 Wide), on
  Sipeed's own image: see [lichee/README.md](lichee/README.md) for its image
  build, wiring and differences.
- Raspberry Pi Camera Module 3 (autofocus, good for 10–25 cm) or Module 2 /
  OV5647 (fixed focus), with the 22-pin Zero camera ribbon cable.
  Camera Module 3 Wide (102° horizontal) works too: when libcamera reports
  `imx708_wide` the barrel distortion is undone automatically, for whatever
  part of the sensor the frame shows. The amount starts as an estimate from
  the datasheet's field of view; calibrate_camera measures it from the
  screen's edges, which must come out straight (have the screen large in the
  frame and showing something bright). `--lens-lambda` overrides both and 0
  turns the correction off.
- A micro-B to USB-A cable from the port marked **USB** to the device under
  test (on a LicheeRV Nano the USB-C port, which tailvision switches to
  device mode itself). That one cable carries power, touch and keyboard.
  To keep the unit alive while the target is power-cycled, feed **PWR IN**
  from a separate supply and put a Schottky diode in the VBUS line of the
  target cable so the unit does not back-feed 5 V into it.
- An 8 GB or larger microSD card.
- A document-camera style arm or mount that keeps the camera over the panel.
  [case/](case/) has a printable case for that. It also has a variant for the
  LicheeRV Nano W with Camera Module 3 / 3 Wide, which has not been printed or
  fitted to a board yet
  ([case/README.md](case/README.md#licheerv-nano-w-variant-not-printed-not-fitted)).

With a UVC webcam instead: plug it into the **USB** port through an OTG
cable, power the unit from **PWR IN**, and delete the
`dtoverlay=dwc2,dr_mode=peripheral` line from `config.txt` (the port is then
a host and touch/keyboard are unavailable).

### What the device under test sees

A composite USB device: a single-touch digitizer (absolute, 0..32767 on
both axes, mapped by the target to its own display) and a boot-protocol
keyboard (USB ID 1d6b:0104, the Linux Foundation's multifunction gadget ID,
manufacturer "Signal Slot Inc."; the serial number is the hostname). The
touch report is one finger: a tip bit and 16-bit X and Y, so no multi-touch
or gestures; the keyboard is a standard 6-key-rollover boot keyboard.
Nothing else by default: the unit is not a network adapter for the
target, and there is no network path between the two. Linux, Android, macOS,
Windows and most RTOS USB stacks need no driver for either.

For debugging, a CDC ECM network adapter can be added: create the file
`usb-ethernet` on the boot partition (`USB_ETHERNET=1` in `image.env` does
that), or run with `--usb-ethernet`. The unit then hands the target an
address on 10.42.1.0/24 and NATs it to its Wi-Fi, so the unit can reach the
target (SSH, ADB) at the address the target picked. Delete the file to turn it
off. Windows would need an RNDIS variant (not built).

The unit's serial port (CDC ACM) carries the setup console of
[First boot](#first-boot) by default. The file `usb-console`
(`USB_CONSOLE=1`) or `--usb-console` puts a login on it instead
(`/dev/ttyGS0` on the unit; the login is systemd's
`serial-getty@ttyGS0` on a Pi, the image's inittab on a LicheeRV Nano). Plugged into a PC, or into a
serial-over-tailnet adapter instead of a device under test, it gives a shell
on the unit without the network. Logging in needs an account with a password
(`PASSWORD` in `image.env`). An adapter serves a USB interface n on its port
plus n: the console is interface 2, or 4 with the Ethernet function, so
35932 or 35934 on a serial-over-tailnet adapter.

## Building

Cross-compiles from Linux x86_64 to a static musl binary using the
`rust-lld` shipped with the toolchain; no cross GCC needed (`.cargo/config.toml`
sets the linker). The Raspberry Pi Zero W / Zero 2 W is
`arm-unknown-linux-musleabihf` (ARMv6, runs on both); the LicheeRV Nano W is
`riscv64gc-unknown-linux-musl`.

```bash
rustup target add arm-unknown-linux-musleabihf
cargo build --release --target arm-unknown-linux-musleabihf
# -> target/arm-unknown-linux-musleabihf/release/tailvision
cargo test                                   # no camera needed

rustup target add riscv64gc-unknown-linux-musl
cargo build --release --target riscv64gc-unknown-linux-musl
# -> target/riscv64gc-unknown-linux-musl/release/tailvision
```

(`CARGO_TARGET_DIR` is honoured by the deploy scripts.) The LicheeRV Nano also
needs `cvi-still`, which `lichee/fetch-sdk.sh` and `make -C lichee/cvi-still`
build; see [lichee/README.md](lichee/README.md).

To run on the development machine:
`cargo run -- --bind 127.0.0.1:8080 --state-dir ./state --no-led`.

## Making the SD card image

```bash
deploy/build-image.sh            # -> build/<hostname>.img (tailvision.img by default), about a minute
TV_HOSTNAME=tv-03 deploy/build-image.sh   # one unit with its own hostname
```

Needs `sudo`, `xz`, `curl`, `openssl`, `losetup`, `parted`, `e2fsck` and
`resize2fs`, and `cargo` with the `arm-unknown-linux-musleabihf` target; it
runs `cargo build --release` on every run (incremental, so a binary left from
older sources is never baked in). Settings come from
`deploy/image.env` (or the file named by `IMAGE_ENV`); whatever is missing
there is asked for on the terminal.

`BUILD_DIR` puts the downloads and the image somewhere other than `build/` (a
relative path counts from the repository root, like `CARGO_TARGET_DIR`). The
image is built as `<hostname>.img.part` and renamed only when it is done, so
a failed rebuild leaves the previous image in place. A non-empty `WIFI_PSK`
must be 8-63 printable ASCII characters or exactly 64 hex digits; anything
else stops the script before it builds.

The image's hostname is `TV_HOSTNAME` from the command line, else
`TV_HOSTNAME` in `image.env` (`HOSTNAME` there still works as the older
alias), else `tailvision`; the calling shell's own `HOSTNAME` is ignored. It
must be 1-63 letters, digits and hyphens, not starting or ending with a
hyphen, and it names the output file and is written into the image's
cloud-init files and `dnsmasq-hotspot.conf` (the `.local` name the hotspot
answers for). A unit named `tailvision` renames itself to `tailvision-xxxx`
on first start (see First boot); any other name is kept.

The script downloads the official Raspberry Pi OS Lite image (32-bit, Trixie)
and the Tailscale static binary into `build/`, loop-mounts the image (needs
sudo), installs the binary and the services, and writes cloud-init files for
the hostname and user. It asks for a Wi-Fi network (Enter to skip and set it up over
the USB cable) and a Tailscale auth key (optional). Nothing else is baked in by
default, so the image can be handed to someone else; `deploy/image.env.example`
lists what can be added (your SSH key, a per-unit hotspot password, ...).

No sshd runs on LAN unless the builder put an SSH key in
`image.env` (development units); password login over SSH is never enabled.
Maintenance access on a plain unit is Tailscale SSH, which the tailnet's ACL
controls, and the setup page.

The Pi image keeps `dwc2` unbound until tailvision loads it: besides the
modprobe blacklist file in the root fs it adds `modprobe.blacklist=dwc2` to
`cmdline.txt` (merged into an existing `modprobe.blacklist=`, left alone when
`dwc2` is already listed), because the base image's initramfs does not see the
file. tailvision's own `modprobe dwc2` still works. (Read in the script, not
run on a board.)

Flash with Raspberry Pi Imager ("Use custom", answer No to OS customisation) or:

```bash
sudo dd if=build/tailvision.img of=/dev/sdX bs=4M status=progress conv=fsync
```

The first boot takes several minutes (see First boot above).

To install on an existing Raspberry Pi OS instead:

```bash
deploy/install.sh pi@tailvision    # binary + systemd units; install Tailscale separately
```

`install.sh` copies the binary, the service unit and the dnsmasq, journald
and gadget module files, adds `dtoverlay=dwc2,dr_mode=peripheral` to
`/boot/firmware/config.txt` unless an active (not commented-out) line already
sets it, removes its temporary files from the unit's `/tmp` afterwards, and
enables and restarts the service. The service runs as root with four
capabilities only: `CAP_NET_BIND_SERVICE`, `CAP_DAC_OVERRIDE`, `CAP_NET_ADMIN`
and `CAP_SYS_MODULE` (it runs `modprobe dwc2` itself right before the USB
gadget binds); `/boot/firmware` is writable for it only when present.

For a LicheeRV Nano, `deploy/build-image-lichee.sh` makes
`build/<HOSTNAME>-lichee.img` from Sipeed's official image (no root
needed; it fetches the SDK itself, about 1 GB into `~/.cache/tailvision-lichee`) and `deploy/install-lichee.sh` installs on a running board; see
[lichee/README.md](lichee/README.md).

To try one locally built binary on a board that already runs tailvision,
`deploy/try-lichee.sh root@host` copies just that binary, keeps the previous
one as `/usr/bin/tailvision.orig` (made once, never overwritten), renames the
new one into place, restarts `/etc/init.d/S96tailvision`, waits up to 30 s for
the process and for `http://127.0.0.1/` to answer, and prints both files,
their sha256 and the last 20 log lines. `--restore root@host` puts the kept
original back.

If the card sits in a [microsd-ota](https://github.com/signal-slot/microsd-ota)
bridge, `deploy/update-via-bridge.sh` copies just the binary and units onto
the card over USB while the Pi is powered off, which is far quicker than
re-flashing a rebuilt image (every rebuild changes the ext4 layout, so even a
delta flash moves hundreds of megabytes).

## Options

```
tailvision [--bind [::]:80] [--camera auto|csi|uvc] [--csi-settle-ms 1500]
           [--csi-args="--hflip"] [--csi-hang-limit-s 60] [--lens-lambda L] [--csi-still auto]
           [--no-gadget] [--usb-ethernet] [--usb-ethernet-file <boot>/usb-ethernet]
           [--usb-console] [--usb-console-file <boot>/usb-console] [--no-usb-setup]
           [--device /dev/video0] [--width W --height H] [--skip-frames 10]
           [--quality 85] [--frame-timeout 5] [--state-dir /var/lib/tailvision]
           [--wifi-iface wlan0] [--hotspot-after 60] [--hotspot-retry 600]
           [--hotspot-password ...] [--hotspot-password-file <boot>/hotspot-password]
           [--wifi-country CC] [--wifi-country-file <boot>/wifi-country]
           [--status-file <boot>/tailvision-status.txt] [--record-dir DIR]
           [--hotspot] [--no-hotspot] [--led DIR] [--no-led]
```

`<boot>` is `/boot/firmware`, except on a LicheeRV Nano without that
directory, where it is `/boot`; any other machine (a development host
included) keeps `/boot/firmware` whether it exists or not. `--led` defaults to the first of
`/sys/class/leds/ACT`, `led0`, `led-user` that exists. `--csi-still` is the
still-capture program: `auto` is `rpicam-still` if installed, else
`cvi-still`; or a name or path. A `--csi-args` value that starts with `-`
needs the `=` form (`--csi-args="--hflip --vflip"`); `--csi-args "--hflip"`
is refused as an unknown option. `--lens-lambda` has no default: without it
the estimate for the detected module is used (`calibrate_camera` overrides
it); the value may be negative. `--hotspot-password` overrides the file, and
without either the password is `tailvision-setup`; `--wifi-country`
overrides its file likewise; an empty `--status-file` turns the file off.
`--record-dir` is where `record` keeps its files (default
`<state-dir>/recordings`). `--device` and `--width`/`--height`/`--skip-frames`/`--quality` apply to the
UVC camera and as defaults for the capture controls above.

`RUST_LOG=debug` for more logging. `TAILVISION_DT_MODEL`, when set and
non-empty, replaces the read of `/proc/device-tree/model` for board detection
(to fake a board on a host or in CI); the board and where its model came from
are logged once at start.

An rpicam-still that has not delivered its frame `--csi-hang-limit-s`
(default 60) seconds past its settle time is killed, so a stuck libcamera
cannot hold the camera; the log records its pid, arguments and last stderr
lines. To find out why it hangs, set `LIBCAMERA_LOG_LEVELS=*:DEBUG` in the
service's environment (`systemctl edit tailvision`) so those lines carry
libcamera's own log, or pass `--csi-hang-limit-s 0` to leave a hung one
running: the log names the pid to attach `gdb -p` to.

## Wi-Fi notes

- The hotspot is WPA2 with plain PSK on purpose. With NetworkManager 1.52
  the access point would also offer PSK-SHA256 in the handshake, but the
  Zero W's Wi-Fi firmware writes its own beacon and only advertises PSK;
  every client then rejects the handshake (phones say "wrong password").
  tailvision pins the running access point to WPA-PSK right after it starts.
- The Zero W is 2.4 GHz only. A network that is 5 GHz only is invisible to it.

## Pointing a camera at an LCD

- Framing: every screenshot reports how much of the frame the screen fills.
  With the Camera Module 3 (66° horizontal) a 10-inch panel fills the frame
  at about 18 cm, a 7-inch one at about 12 cm, a 5-inch one at about 9 cm;
  with the Wide (102°) a 10-inch panel fills it at about 10 cm. 30-70% fill
  is plenty, the detector crops the rest.
- Focus, exposure, white balance: calibrate once (see above) rather than
  fighting the automatics on every shot. A shutter time longer than the
  backlight's PWM period (10 ms or more) also removes the flicker bands.
- Moiré: tilt the camera a few degrees or change the capture size.
- Flicker from backlight PWM: lock the exposure, e.g.
  `v4l2-ctl -c exposure_auto=1 -c exposure_absolute=...`.
- Reflections: shade the panel and the camera from room lights.

## Limitations

- Colour is not calibrated: what the camera sees is what you get.
- One finger only, and a US-layout keyboard: no multi-touch or pinch, and
  `type_text` skips anything but ASCII.
- Touch and keyboard need the board to be a USB device: with a UVC webcam in
  the USB port, or `--no-gadget`, `tap`, `swipe`, `type_text` and `press_key`
  fail.
- Calibration (`calibrate_camera`) needs the CSI camera, not a UVC webcam.
- Tailscale login needs a network with internet access.
- The hotspot password is fixed per unit and printed on it (or the default in
  this README), so it protects against passers-by, not against someone who
  holds the unit.

## License

MIT. Copyright (c) 2026 Signal Slot Inc.
