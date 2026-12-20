# tailvision

Eyes and a finger for AI agents on a device's physical screen.

> **Status (2026-10-07):** work in progress. Builds, unit tests and the SD
> image pipeline work; nothing has been verified on real hardware yet
> (camera capture, screen detection on real frames, USB gadget, hotspot).

A Raspberry Pi Zero W (or Zero 2 W, or a LicheeRV Nano W) with a camera module
points at the LCD of a board under
development, and plugs into that board's USB port as a touch screen, a
keyboard and a network adapter. An AI agent (Claude Code, or anything that
speaks MCP) calls `take_screenshot` and sees what is really on the panel:
rendering glitches, colours, fonts, the state right after boot, things a
host-side screenshot cannot show. Then it calls `tap` and presses what it saw.
Think of a NanoKVM for devices that have no HDMI output: the video comes
through a camera, the input through USB.

[日本語版 README](README.ja.md)

```
AI agent ──(Tailscale / HTTP)──▶ Pi Zero W / LicheeRV Nano W: tailvision ──(CSI)──▶ camera module ──▶ target's LCD
                                       │     └──(USB, one cable)──▶ target: touch + keyboard + power
phone / PC ──(Wi-Fi or setup hotspot)──▶ setup page http://tailvision-xxxx.local/
```

## What you get

- One static Rust binary. No Python, no OpenCV, no C libraries.
- MCP over Streamable HTTP at `/mcp`, with a bearer token that exists from the
  first boot. The camera is never open to the network.
- A setup page at `/` for Wi-Fi, hostname and Tailscale, open from the
  hotspot and from the tailnet without any password.
  When the unit cannot find a network it raises its own WPA2 hotspot so the
  page can be reached from a phone.
- Tailscale built in, so the unit is reachable by name from anywhere.
- The board's green LED shows the state at a glance.

## MCP tools

| Tool              | Returns | Notes                                                                 |
| ----------------- | ------- | --------------------------------------------------------------------- |
| `take_screenshot` | image   | The LCD only, found in the frame and perspective-corrected, as JPEG   |
| `capture_debug`   | image   | The camera frame with every screen found outlined in yellow and numbered from the left, and the outline `take_screenshot` would use in green (big dot = top-left) |
| `tap`             | text    | Touch a point, in pixels of the last `take_screenshot` image          |
| `swipe`           | text    | Drag between two points of the last screenshot                        |
| `type_text`       | text    | Type ASCII text on the USB keyboard (US layout; `\n` Enter, `\t` Tab, other characters skipped) |
| `calibrate_camera`| image   | Measure focus/exposure/white balance once and lock them (`lock=false` to undo); on a wide-angle module also the lens distortion |
| `press_key`       | text    | One key with modifiers, e.g. `enter`, `ctrl`+`c`, `f5`                |
| `list_formats`    | text    | Pixel formats and frame sizes of a UVC camera; sensor and modes of a CSI module |
| `record`          | text    | Film the screen for 1-60 s as H.264 MP4 (download URL in the reply) and report abrupt or one-frame glitches; see Recording |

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
| `/record.mp4` | `?seconds=N` (1-60) records H.264 MP4, same options as the `record` tool; finished files at `/recordings/<name>.mp4` |
| `/mcp`       | MCP (Streamable HTTP)                                          |
| `/api/state` (GET), `/api/wifi/join`, `/api/wifi/forget`, `/api/wifi/rescan`, `/api/go-online`, `/api/cancel`, `/api/hostname`, `/api/tailscale/key`, `/api/tailscale/login`, `/api/tailscale/logout`, `/api/key/generate` (POST) | What the setup page itself calls; open from the hotspot and the tailnet only, like the page |
| anything else | From the tailnet, redirects to `/`; from the hotspot, to `http://<hostname>.local/`. Any other client gets 403, or 401 for `/mcp` and `.jpg` paths without the access key. On the hotspot the OS connectivity probes land here too, so joining it pops up the "sign in to network" window on the setup page |

Default port 80 (`--bind`).

The `/api/*` POSTs that take a body (`/api/wifi/join`, `/api/wifi/forget`,
`/api/hostname`, `/api/tailscale/key`) read JSON and need
`Content-Type: application/json`; any other content type is refused (415).
The rest take no body. Replies are JSON.

## Recording and the glitch finder

> Draft: parameter names follow the planned design (the `record` code had not
> landed when this was written); cells marked "measured in verify-02" are
> filled in after the on-device measurements.

For screen corruption or flicker that shows up once every few seconds and may
last a single display frame (about 16 ms at 60 Hz), a still is the wrong tool.
`record` films the screen for a few seconds, encodes H.264 in hardware, writes
the MP4 to disk as it goes (never the whole video in RAM), and compares
consecutive frames inside the screen to say where something happened, so the
agent does not have to watch the video.

**Tool `record`.** Parameters: `seconds` (1..60), `fps` (where the sensor
allows it; otherwise the closest mode and the reply says what was used),
`crop` (crop the video to the detected screen; default off: the whole camera
frame), and `screen`, `region`, `reuse_detection` with the same meaning as for
`take_screenshot` (they also pick the area the glitch finder watches), plus
the detection options of `take_screenshot` (`manual_corners`,
`min_area_ratio`, ...). The reply is small: a download URL, not the video.
Example call and reply (illustrative):

```json
{"name": "record", "arguments": {"seconds": 15, "fps": 60, "reuse_detection": true}}
```

```
recorded 15.0 s, 900 frames, 1280x720 @ 60 fps, H.264, 4.1 MB
video: /recordings/20260101-120000.mp4
frame-to-frame change inside the screen: median 0.8, p99 3.1 (0-255 scale)
glitches (2):
  #1 frame 412  t=6.867 s  score 41.7  one-frame: differs from both neighbours
  #2 frame 655  t=10.917 s score 12.4  brightness step, 2 frames
[stills: before / glitch / after for #1 and #2]
```

**Endpoint `GET /record.mp4?seconds=N`** returns `video/mp4` (H.264) with the
same options as query parameters (`seconds`, `fps`, `crop=1`, `screen`,
`region=x0,y0,x1,y1`, `reuse=1`). The finished files stay under
`/recordings/<name>.mp4` (same access key rules as the `.jpg` paths) so the
reply of the tool can point at them; old ones are deleted to keep the disk
free.

**Reading the glitch report.** Every consecutive frame pair gets a score (how
much the screen content changed). The reply gives the baseline (median and
high percentile of the normal change) and lists the frames that stand out
against it, with all their scores; nothing is hidden, so judge the numbers
yourself.

| Pattern in the scores | Probably |
| --- | --- |
| One frame differs from both neighbours (a spike up, then back to the baseline) | One-frame corruption: a glitch |
| Whole-screen brightness steps up or down and back | Backlight or brightness flicker |
| A region of the screen displaced, or split with a seam | Torn or shifted content (tearing, a bad scan-out) |
| A steady rise over several frames, then a new stable picture | UI animation or a page change, not corruption |
| A steady, small, regular score on every frame | Motion on the screen (video, spinner), or banding (below) |

For each of the worst frames the reply includes cropped stills (before /
glitch / after), so the agent can look at what actually changed.

**Camera settings that don't miss a one-frame event.**

- Full-frame exposure: the exposure is set to about the frame interval
  (e.g. 16.6 ms at 60 fps), so there are no gaps between exposures in which a
  16 ms event could fall unseen. The cost is brightness: a bright screen may
  saturate, so lower the gain or the screen brightness if it does.
- The highest frame rate comes from the binned or cropped sensor modes, which
  trade resolution (and sometimes field of view) for fps. Hardware encoding
  keeps CPU and memory use low on both boards. Below 60 fps the camera can
  miss a one-frame event or sample it only partly (it shows as a weaker
  score, not nothing).

| Board / sensor mode | Resolution | fps | Field of view | Notes |
| --- | --- | --- | --- | --- |
| LicheeRV Nano, IMX708 Wide, full | measured in verify-02 | measured in verify-02 | measured in verify-02 | |
| LicheeRV Nano, IMX708 Wide, binned | measured in verify-02 | measured in verify-02 | measured in verify-02 | |
| LicheeRV Nano, IMX708 Wide, cropped | measured in verify-02 | measured in verify-02 | measured in verify-02 | |
| Pi Zero (2) W, IMX708 Wide, binned / cropped | measured in verify-02 | measured in verify-02 | measured in verify-02 | not run on a Pi yet |

**Rolling shutter and refresh aliasing (banding).** The sensor reads out line
by line and the LCD refreshes (and its backlight pulses) at its own rate.
When the camera's exposure and the LCD's refresh are not locked, a dark or
bright band drifts steadily across the screen at the beat frequency. Tell it
from a real glitch: a band has a regular period and moves steadily from frame
to frame; it is present in every frame, not in one; and at full-frame
exposure it only shows as a mild gradient, since the long exposure averages
many refreshes. A glitch is irregular, local in time, and its position or
content does not follow the beat. If the report shows a small regular score on
every frame, suspect banding first, and try another `fps` or a longer
exposure.

**Boards.** The LicheeRV Nano encodes with the SG2002's CVI VENC hardware
H.264 encoder, through `cvi-still`. The Pi Zero W / Zero 2 W uses
`rpicam-vid` with the Pi's hardware H.264 encoder; that path has not been run
on a Pi yet. A board or camera that cannot record (for example a UVC webcam
without a usable mode) says so in the tool reply instead of failing silently.
Taking stills (`take_screenshot`, `/shot.jpg`) is unchanged.

## First boot

1. Flash the image, plug in the camera and power, switch on. The very first
   boot of a Zero W takes about 7 minutes (partition resize, reboot, then a
   slow cloud-init run); later boots take about a minute.
2. On its first start the unit names itself **`tailvision-xxxx`**, `xxxx`
   being the last four hex digits of its Wi-Fi MAC (print them on the label),
   so several units have distinct mDNS, hotspot and Tailscale names. The name
   follows the board: move the card to another Zero W and it takes that
   board's digits at the next start. A name set on the setup page stays. About two
   minutes after power-on (`--hotspot-after`, 60 s after the tailvision
   service starts, checked every 10 s) it raises its own Wi-Fi network
   **`tailvision-xxxx-setup`** (WPA2, password **`tailvision-setup`** unless
   the unit shipped with its own, see below). The LED blinks fast while the
   hotspot is up. (On a LicheeRV Nano the boot partition is `/boot`, the
   service log is `/var/log/messages` and the LED is the user LED; see
   [lichee/README.md](lichee/README.md).)
3. Join it from a phone or laptop. The "sign in to network" window that
   phones and laptops show for a network without Internet access opens the
   setup page; if it does not appear, open `http://tailvision-xxxx/`
   (or `http://tailvision-xxxx.local/`, or `http://10.42.0.1/`). Being on the hotspot counts as physical access,
   so the page needs no key there.
4. On the page:
   - **Wi-Fi**: pick a network, enter the password, Join. The Zero W has one
     radio, so the hotspot goes away for about a minute: the unit joins the
     network, checks that it can reach the Internet and asks Tailscale for a
     login link, then the hotspot **comes back** and the result is shown at
     the top of the page: the network works (or why not), the Tailscale link
     to approve, and the access key to note down. Approve the link from any
     device on the Internet, press **Go online**, and the unit switches over
     for good; the LED turns solid once it is on Tailscale. If Tailscale is
     not up two minutes later the hotspot returns with a note. (Alternatively
     move your phone to that network and
     reopen `http://tailvision-xxxx.local/`. If the hotspot is back within two
     minutes the password was wrong.
   - **Hostname**: rename when you run several units. The `.local` name, the
     Tailscale name and the hotspot name all follow.
   - **Tailscale**: "Get a login link" shows a URL to approve the node from any
     device. An auth key works too.
   - **Tailscale, log out**: shown once the unit is logged in. Removes the
     unit from the tailnet so it can be re-provisioned or handed on; after
     that it is reachable only on the hotspot.
   - **Access key**: shown on the page together with the exact `claude mcp add`
     command. "Generate a new key" rotates it.
5. Carried out of Wi-Fi range, the unit raises the hotspot again after 60
   seconds (`--hotspot-after`) and retries the saved networks every 10
   minutes (`--hotspot-retry`). The 60 seconds count only time the supervisor
   saw the unit offline: after a stretch it did not watch (a join or "Go
   online" in progress, NetworkManager not answering) the count starts again,
   so the hotspot does not appear the instant such a stretch ends.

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
  is refused, and `/mcp` and the `.jpg` endpoints need
  `Authorization: Bearer <key>` (`?key=` also works for `/shot.jpg`, the raw
frame, only). The key
  exists from the first start and is shown on the setup page, to tailnet clients only (the hotspot and
  everyone else see no key there), for copying into
  an agent's configuration; it is for agents, not for people. Without it
  `/mcp` and the `.jpg` endpoints answer 401, the setup page 403.
- "The hotspot" means clients on 10.42.0.0/24 (not the unit's own address,
  10.42.0.1) and, while the hotspot is up, a peer on the Wi-Fi interface's
  IPv6 link-local address (a phone that found `tailvision-xxxx.local`).
  "The tailnet" means a source address in Tailscale's ranges
  (100.64.0.0/10, fd7a:115c:a1e0::/48) that `tailscale whois` confirms as a
  peer.
- Units can ship with their own hotspot password: write it to
  `hotspot-password` on the boot (FAT) partition and print it on the label.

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
| `usb-console`        | while it exists, the USB serial console is on            |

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

The unit's own console can be added the same way: the file `usb-console`
(`USB_CONSOLE=1`) or `--usb-console` adds a CDC ACM serial port with a login
on it (`/dev/ttyGS0` on the unit; the login is systemd's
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
`cargo run -- --bind 127.0.0.1:8080 --state-dir ./state --no-hotspot --no-led`.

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
the hostname and user. It asks for a Wi-Fi network (Enter to skip and rely on
the hotspot) and a Tailscale auth key (optional). Nothing else is baked in by
default, so the image can be handed to someone else; `deploy/image.env.example`
lists what can be added (your SSH key, a per-unit hotspot password, ...).

No sshd runs on LAN unless the builder put an SSH key in
`image.env` (development units); password login over SSH is never enabled.
Maintenance access on a plain unit is Tailscale SSH, which the tailnet's ACL
controls, and the setup page.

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
enables and restarts the service. The unit runs with `CAP_NET_ADMIN` among its
few capabilities, and `/boot/firmware` is writable for it only when present.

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
           [--csi-args "--hflip"] [--csi-hang-limit-s 60] [--lens-lambda L] [--csi-still auto]
           [--no-gadget] [--usb-ethernet] [--usb-ethernet-file <boot>/usb-ethernet]
           [--usb-console] [--usb-console-file <boot>/usb-console]
           [--device /dev/video0] [--width W --height H] [--skip-frames 10]
           [--quality 85] [--frame-timeout 5] [--state-dir /var/lib/tailvision]
           [--wifi-iface wlan0] [--hotspot-after 60] [--hotspot-retry 600]
           [--hotspot-password ...] [--hotspot-password-file <boot>/hotspot-password]
           [--wifi-country CC] [--wifi-country-file <boot>/wifi-country]
           [--status-file <boot>/tailvision-status.txt]
           [--no-hotspot] [--led DIR] [--no-led]
```

`<boot>` is `/boot/firmware` where that directory exists (Raspberry Pi OS),
`/boot` otherwise (LicheeRV Nano). `--led` defaults to the first of
`/sys/class/leds/ACT`, `led0`, `led-user` that exists. `--csi-still` is the
still-capture program: `auto` is `rpicam-still` if installed, else
`cvi-still`; or a name or path. `--lens-lambda` has no default: without it
the estimate for the detected module is used (`calibrate_camera` overrides
it); the value may be negative. `--hotspot-password` overrides the file, and
without either the password is `tailvision-setup`; `--wifi-country`
overrides its file likewise; an empty `--status-file` turns the file off.
`--device` and `--width`/`--height`/`--skip-frames`/`--quality` apply to the
UVC camera and as defaults for the capture controls above.

`RUST_LOG=debug` for more logging.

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
