# LicheeRV Nano + Camera Module 3

tailvision on a Sipeed LicheeRV Nano (SOPHGO SG2002) with a Raspberry Pi
Camera Module 3 or 3 Wide (Sony IMX708), on Sipeed's official image
(LicheeRV-Nano-Build, kernel 5.10, buildroot, musl).

There is no libcamera on this board. `cvi-still/` is a stand-in for
`rpicam-still` built on the SoC's own ISP. It takes the arguments tailvision
passes and answers the same way: the JPEG goes to stdout and the metadata to
a JSON file. tailvision picks it up by itself with `--csi-still auto` (the
default) when `rpicam-still` is not installed.

Everything else works as on the Pi: the setup hotspot and page, Wi-Fi
provisioning, Tailscale, the status LED, the USB touch screen and keyboard
(and the debugging USB Ethernet link). The network side runs on the image's
wpa_supplicant, hostapd, dnsmasq and udhcpc, as there is no NetworkManager.

## SD card image

    deploy/build-image-lichee.sh     # -> build/<HOSTNAME>-lichee.img

It starts from Sipeed's official image and adds tailvision, `cvi-still`, the
IMX708 settings and Tailscale. It edits the image file with `debugfs`, so it
needs no root and no loop mount. Settings come from `deploy/image.env`, as
for the Pi image, with one difference: this script reads the hostname from
`HOSTNAME` only. `TV_HOSTNAME`, which `deploy/build-image.sh` uses, is not
read here. `HOSTNAME` is taken from `image.env`; the calling shell's own
`HOSTNAME` counts only when it is exported (and `image.env` overrides it), and
the default is `tailvision`. The settings are `HOSTNAME`, `WIFI_SSID`/`WIFI_PSK`, `WIFI_COUNTRY`,
`TAILSCALE_AUTHKEY`, `HOTSPOT_PASSWORD`, `USB_ETHERNET`, `USB_CONSOLE`,
`SSH_PUBKEY_FILE`, `PASSWORD`; `USERNAME` and `TIMEZONE` do not apply, the
image has root only). It builds tailvision (riscv64gc-unknown-linux-musl)
and `cvi-still` itself when they are missing or the sources are newer, and
runs `lichee/fetch-sdk.sh` for the downloads. `LICHEE_BUILD_DIR` sets where the image
goes (default `build/` in the repository), `LICHEE_CACHE` moves the cache
(default `~/.cache/tailvision-lichee`), `LICHEE_IMAGE` and `TAILSCALE_VERSION`
pick the base image and the Tailscale release, `IMAGE_ENV` names the settings
file (default `deploy/image.env`) and `CARGO_TARGET_DIR` the cargo target
directory (default `target`). It needs git, curl, xz, debugfs, e2fsck, sfdisk and openssl. Everything it downloads (Sipeed's image, the cross compiler,
the SDK headers, Tailscale) is kept in `~/.cache/tailvision-lichee`; the
first run fetches about 1 GB. The image is checked (files owned by root,
`e2fsck`) before it is reported ready, and a failed build removes the
half-built file.

Flash it with `dd` or any image writer. The first boot settles the boot
partition (see below) and takes about a minute; without a Wi-Fi network the
setup hotspot `<hostname>-setup` comes up 60 s after tailvision starts
(`--hotspot-after`), as on the Pi, at http://10.42.0.1/ (password
`HOTSPOT_PASSWORD`, default `tailvision-setup`). A unit named `tailvision`
renames itself `tailvision-xxxx` on first boot. The Wi-Fi settings
(`WIFI_SSID`/`WIFI_PSK`, `WIFI_COUNTRY`) go into `/etc/wpa_supplicant.conf`.

Changes to Sipeed's image:

- **root**: Sipeed ships the password `root` with SSH and FTP open on every
  network. The image locks root's password (or sets `PASSWORD`), allows
  SSH only with the key from `SSH_PUBKEY_FILE`, and does not start sshd at
  all without one (`S50sshd` is removed). vsftpd (`S70vsftpd`) is removed. Tailscale SSH (`tailscale up --ssh`)
  remains, under the tailnet's ACL.
- **USB**: Sipeed's USB networking gadget (RNDIS/NCM, `usb.dev` on the boot
  partition) is turned off, because it holds the port that tailvision's
  touch screen and keyboard need (the builder removes `usb.dev`, `usb.rndis`
and `usb.ncm` from the boot partition). `LICHEE_USB_NETWORK=1` keeps it, for a
  bench unit reached over USB; tailvision then runs without touch and
  keyboard.
- **Boot partition**: the builder cannot write FAT without root, so the
  files meant for it (`hostname`, `wifi-country`, `hotspot-password`,
  `tailscale-authkey`, and `usb-ethernet` / `usb-console` when `USB_ETHERNET` /
  `USB_CONSOLE` are set) wait in `/etc/tailvision/boot/` and
  `S05tailvision-boot` copies them there on the first boot, before Sipeed's
  scripts read them. The names in `/etc/tailvision/boot.remove` (the
  USB gadget files, a `usb-ethernet`/`usb-console` that is not wanted) are
  deleted from it. `S26tailvision-wifilog` lowers the Wi-Fi driver's debug
  level right after Sipeed's `S25wifimod` loads it. `S95tailscaled` starts `tailscaled`, joins the tailnet
  with `tailscale up --ssh` and the key in `tailscale-authkey` (retrying every
  15 s), and deletes the key afterwards.
- **USB console**: `USB_CONSOLE=1` (or `--usb-console`) adds a serial login
  on `/dev/ttyGS0` (CDC ACM). The builder rewrites the `acm::respawn` line of
  `/etc/inittab` so the login waits for the port. root has no password
  unless `PASSWORD` is set, so without it nobody can log in there (the
  builder warns).

## On a running board

    deploy/install-lichee.sh root@licheervnano-xxxx

copies tailvision, `cvi-still`, `imx708.regs` and the init scripts
(`deploy/lichee/`: `S05tailvision-boot`, `S26tailvision-wifilog`, `S95tailscaled`, `S96tailvision`) onto a board running Sipeed's image, installs Tailscale
if it is missing, and restarts tailvision. It builds nothing and stops if either binary is missing:
build first with
`cargo build --release --target riscv64gc-unknown-linux-musl` and
`lichee/fetch-sdk.sh && make -C lichee/cvi-still`. Tailscale comes from
`~/.cache/tailvision-lichee` (run `deploy/build-image-lichee.sh` once to
fetch it). It also gives the USB console login the wait for `ttyGS0`.
It does not write the settings (Wi-Fi, hostname, keys); the board keeps its
own. (`deploy/update-via-bridge.sh` is for the Pi's card in a microsd-ota
bridge, not for this board.) On a fresh board with
Sipeed's password, prefix `SSH="sshpass -p root ssh" SCP="sshpass -p root scp"`.

Measured reliability of this build on a board (soak, restarts, reboots, logs, open defects): [docs/lichee-reliability.md](../docs/lichee-reliability.md).

## Differences from the Pi

| What                | Raspberry Pi                          | LicheeRV Nano                                   |
|---------------------|---------------------------------------|-------------------------------------------------|
| Boot partition      | `/boot/firmware`                      | `/boot`                                         |
| Service             | systemd (`journalctl -u tailvision`)  | `/etc/init.d/S96tailvision`, log in `/var/log/messages` |
| Extra arguments     | the unit file                         | `TAILVISION_ARGS` in `/etc/default/tailvision`  |
| Network             | NetworkManager                        | wpa_supplicant, hostapd, dnsmasq, udhcpc, driven by tailvision (BusyBox init) |
| Camera arguments    | `--csi-still auto` finds `rpicam-still` | `--csi-still auto` finds `cvi-still`; `--csi-args` go to it |
| Status LED          | ACT (green)                           | `led-user`, blinked in software (no `timer` trigger) |
| Camera program      | `rpicam-still`                        | `cvi-still`                                     |
| USB port            | `dtoverlay=dwc2`                      | switched to device mode through `/proc/cviusb/otg_role` |
| USB console login   | systemd `serial-getty@ttyGS0`         | the inittab's `acm::respawn` getty                |

The Wi-Fi driver (AIC8800) logs debug lines many times a second, which would
push everything else out of the small syslog within seconds;
`S26tailvision-wifilog` turns its level down at boot, right after the driver
loads, and `S96tailvision` does it again when it starts, as a fallback. It also restarts
tailvision 3 s after it exits, with `RUST_LOG=info`, and sends its output to
syslog (tag `tailvision`).

Speed, with the C906 at 1 GHz: a still takes about 3 s (1 s to the first
frame, then the 1.5 s settle time), and `/screen.jpg` about 8 s with screen
detection (decode 0.9 s, detection 1.8 s, rectify and encode 2.2 s). With
`reuse_detection` detection is skipped.

## Wiring

The Pi Zero camera cable (22-pin to the camera's 15-pin connector) goes
straight into the board's 22-pin CSI connector (FPC3). Its pins match the
Pi Zero's:

| Signal         | Pi Zero 22-pin | LicheeRV Nano            |
|----------------|----------------|--------------------------|
| clock          | 8/9            | MIPI RX2                 |
| data 0         | 2/3            | MIPI RX4                 |
| data 1         | 5/6            | MIPI RX3                 |
| power enable   | 17             | CAM_IO0 (sensor reset)   |
| I2C            | 20/21          | I2C4, 1.8 V              |

So the MIPI lanes are clock, D0, D1 = 2, 4, 3, which is `cvi-still`'s
default (`--lanes`). The camera module has its own 24 MHz oscillator and a
level shifter on its I2C lines, so no MCLK and no external level shifting
are needed.

## cvi-still

It takes `--list-cameras`, `--output`, `--timeout`, `--quality`, `--hflip`,
`--vflip`, `--metadata` and the options below; `--i2c-bus N` (default 4),
`--lanes C,D0,D1`, `--pn-swap` and `--regs FILE` are specific to this board.
See `cvi-still.c` for the full list.

One mode: the sensor's 2x2 binned 2304x1296, RAW10 on two lanes, 30 fps.
The ISP runs auto exposure and white balance. The output is a
hardware-encoded JPEG.

- `--shutter`, `--gain` and `--awbgains` lock exposure and white balance.
- `--lens-position` sets the DW9807 lens driver directly.
- `--autofocus-on-capture` runs a contrast search: a coarse sweep, then a
  fine one around the best position.
- `--width` and `--height` are accepted and ignored.
- `--mclk N` gives the module the SoC's camera clock N, for modules without
  their own oscillator.
- With `CVI_STILL_DEBUG=1`, a failed `--list-cameras` lists the addresses
  that answer on the camera's I2C bus.

The first frame arrives after about 1 s. The settle time (`--timeout`) counts
from that frame, as rpicam-still's does from the camera's start, because AE
needs frames to work on. A capture therefore takes about 1.1 s plus the
settle time.

Build (cross, on a PC):

    lichee/fetch-sdk.sh            # compiler, SDK headers, board libraries
    make -C lichee/cvi-still
    make -C lichee/cvi-still install DESTDIR=<board root>

`fetch-sdk.sh` puts everything under `~/.cache/tailvision-lichee/`, where the
Makefile looks by default; `SDK=` and `SYSROOT=` point it elsewhere. Only the
SDK's headers are needed (`middleware/v2/include`, `osdrv/interdrv/v2/include`). The
program links against the board's own shared libraries (libsys, libisp,
libae, libawb, libvenc, ...) and finds them in `/mnt/system/usr/lib` through
its rpath.

Two things about the SG2002's drivers:

- If a process dies while the video pipeline streams, the VI driver is left
  stuck, and the process hangs in `vb_qbuf` until a reboot. `cvi-still`
  therefore treats SIGTERM and SIGINT as "stop at the next frame". It
  ignores SIGPIPE, so a reader that goes away only causes a write error.
  tailvision sends SIGTERM to a hung capture and waits 3 s before SIGKILL.
- The SDK's libraries print to stdout. `cvi-still` points fd 1 at stderr
  and writes the JPEG to the original stdout.

### Video (`--codec h264`)

For tailvision's `record`, the same program records video: H.264 from the
SoC's hardware encoder and, on request, a small luma picture of a part of
every frame for the glitch finder. It is selected by `--codec h264`, as
with `rpicam-vid`; without it nothing about stills changes.

    cvi-still --codec h264 --output - --timeout 10000 --framerate 56 \
              --roi 0.25,0.25,0.5,0.5 --full-exposure \
              --analysis 576,324,1152,648

| Option | Meaning |
|--------|---------|
| `--timeout MS` | length of the recording, counted from the first frame delivered |
| `--framerate F` | the sensor's frame rate; 30 by default, at most 56.02 in this mode. More is clamped (`fps_clamped` in the info record) |
| `--roi X,Y,W,H` | the part of the 2304x1296 frame to record, as fractions 0..1 (as `rpicam-vid`) |
| `--width W --height H` | encoded size, multiples of 16; the crop is scaled to it. Default: the crop as it is, cut to multiples of 16, see the cap below |
| `--bitrate BPS` | 4000000 by default, constant bit rate |
| `--intra N` | frames between IDR frames; one second of frames by default |
| `--full-exposure` | exposure = frame period less the sensor's margin, held there; auto exposure works with the gain alone. Overrides `--shutter` |
| `--shutter`, `--gain`, `--awbgains`, `--hflip`, `--vflip`, `--lens-position` | as for stills (no autofocus search in video) |
| `--analysis X,Y,W,H` | region in pixels of the 2304x1296 frame (the still JPEG's coordinates) sent as luma for every frame |
| `--analysis-max W,H` | the analysis region is scaled down to fit this, shape kept; 320,240 by default |

The pipeline is VI -> VPSS -> VENC. One VPSS group takes the ISP's frames;
its channel 0 crops (`--roi`) and scales the picture for the encoder, its
channel 1 crops and scales the analysis region. Both scalers are hardware.
The program takes the frames of both channels itself and hands channel 0 to
the encoder, so every record carries the frame counter and time stamp of the
frame it came from.

**Frame rate.** The mode is the same 2x2 binned 2304x1296 as for stills, with
less vertical blanking: a line is 7824 pixel clocks at 585.6 MHz (13.36 us)
and the shortest frame is 1336 lines, which is 56.02 fps. The frame length
is an even number of lines, so `--framerate 30` gives 30.011 fps and
`--framerate 56` gives 56.023. The VI passes nothing on for its first 30
frames and three more are dropped because the ISP's first ones are black,
so the first record comes about 1.4 s after the program starts at 30 fps
and 0.9 s at 56 fps. Auto exposure and white balance are still settling in the
first frames delivered (about 15 frames from a bright start), unless
`--shutter`, `--gain` and `--awbgains` fix them.

**Size cap.** The encoder keeps up with about 150 Mpixel/s. Measured on a
board: 2304x1296 at 50 fps and 2176x1216 at 56 fps lose no frame,
2304x1296 at 53 fps loses some. So when the default size times the frame
rate is above 145 Mpixel/s (the full frame above 48 fps), the picture is
scaled down to fit, to 2144x1200 for the full frame at 56 fps; a `--roi` of
0.93 x 0.93 or less of the frame is recorded unscaled at any rate. A size
given with `--width`/`--height` is not changed; too large a one loses frames
(a warning says so). The largest size is the frame itself, the smallest
128x128.

**Exposure.** The sensor exposes each line for the exposure time and then
needs 48 lines (0.64 ms) before the next exposure of that line can start.
With `--full-exposure` the exposure is the frame period less exactly those
48 lines (17.21 of 17.85 ms at 56 fps, 32.68 of 33.32 ms at 30 fps), so of
anything the screen shows, at most 0.64 ms per frame goes unseen and an
event of one display frame (16.7 ms at 60 Hz) cannot fall between two
exposures. Without it auto exposure may choose a short exposure on a bright
screen and leave most of the frame period unobserved. The price: with the
exposure fixed long, a bright screen can saturate even at the lowest gain
(1.12), and motion blurs over the whole frame period. The info record
reports the exposure and the frame period the sensor really has.

**Output.** A sequence of records on stdout (or in `--output FILE`), each a
24-byte header followed by a payload. All numbers are little endian.

| Offset | Size | Field |
|--------|------|-------|
| 0  | 4 | ASCII `TVR1` |
| 4  | 1 | type |
| 5  | 3 | zero |
| 8  | 4 | frame number: the VI's frame counter, so a lost frame shows as a gap |
| 12 | 4 | payload length in bytes |
| 16 | 8 | time stamp of the VI frame in microseconds (monotonic clock) |

| Type | Payload |
|------|---------|
| 1 | one H.264 access unit, Annex B (start codes); SPS and PPS come with every IDR frame. High profile, no B frames |
| 2 | analysis frame: u16 width, u16 height, then width x height luma bytes, rows top to bottom, no padding |
| 3 | info, JSON, once before the first frame (frame number and time stamp 0) |
| 4 | end, JSON, the last record (frame number and time stamp 0) |

A type 1 and a type 2 record with the same frame number come from the same
frame; the analysis record usually comes first. The info record:

    {"mode":"2304x1296","width":1152,"height":640,"fps":56.023,
     "frame_period_us":17850,"exposure_us":17209,"full_exposure":true,
     "roi":[576,324,1152,640],"analysis":[576,324,1152,648,320,180],
     "max_fps":56.023,"requested_fps":56.000,"fps_clamped":false,
     "exposure_margin_us":641,"frame_lines":1336,"exposure_lines":1288,
     "gain":5.251,"bitrate":4000000,"intra":56}

`width` and `height` are the encoded size. `roi` is the crop in pixels of
the 2304x1296 frame as it was used (cut to the encoder's step), and
`analysis` is the region in the same pixels followed by the size of the
analysis frames, or `null` without `--analysis`. `exposure_us` and `gain`
are what the sensor has at the first frame. The end record:

    {"frames":560,"dropped":0,"encoder_errors":0,"elapsed_ms":9996,
     "analysis_frames":560,"stopped":false}

`frames` counts the frames given to the encoder, `dropped` the frames the
camera made in between that were not recorded, `elapsed_ms` runs from the
first frame to the last plus one frame period, and `stopped` tells a
recording ended by a signal. A stream without an end record is incomplete.

Nothing is buffered in the program: each record is written as soon as it
exists. The stdout pipe is enlarged to 4 MB (about a second of records) to
ride out a reader that is busy for a moment; a reader slower than that makes
the camera lose frames, which the frame numbers show. The analysis frames
are most of the data (320x214 at 56 fps: 3.8 MB/s, against 0.5 MB/s of
H.264). The program takes 12-14 % of the CPU at 30 fps and about 32 % at
56 fps; the record loop runs at a real-time priority, below the ISP thread.

SIGTERM and SIGINT end a recording at the next frame: the end record is
written, the pipeline torn down and the exit status is 0. If the reader
takes nothing for a second after the signal, the rest of the output is
given up and the pipeline is still torn down (status 1). Any other error
goes to stderr with a non-zero status.

### Video mode: VENC settings and memory

Read from `venc_h264_start()` and `video_vb_config()`; these are what the
code asks for, not measurements.

| VENC setting | Value |
|--------------|-------|
| codec | `PT_H264`, one channel, frame by frame, single core |
| profile | High (`u32Profile = 2`); no B frames |
| rate control | constant bit rate (`H264CBR`), `--bitrate` (4000000 by default, at least 100 kbit/s), statistics over 2 s |
| GOP | normal P: an IDR, then P frames; `--intra` frames between IDRs (one second of frames by default); I/P QP delta 2 |
| frame rate given to the encoder | `--framerate` rounded to an integer, source and destination equal |
| stream buffer | 1 MiB |
| VUI | timing info on, fixed frame rate, so a player given the bare H.264 knows the rate |
| level | **not set by the program**: the code never chooses an H.264 level. What a decoder needs follows from size and rate: level 4.2 covers 1920x1080 at 60 fps, 5.1 covers 120 fps at that size. Whether the encoder writes a level that says so has not been checked |

The encoder's pixel rate (about 145 Mpixel/s, see Size cap above) bounds
what is recorded at a given rate. 120 fps is not reachable with the one
implemented sensor mode (see the mode table).

**Memory.** The pipeline takes its frame buffers (NV21, 1.5 bytes per
pixel) from the SoC's video buffer pools when it starts:

| Pool | Block | Blocks |
|------|-------|--------|
| VI frames | 2304x1296 (about 4.5 MB) | 4 in video mode (3 for stills) |
| encoder pictures (VPSS channel 0) | the encoded size, e.g. 2144x1200 (about 3.9 MB) | 4 |
| analysis pictures (VPSS channel 1), with `--analysis` | the analysis size (about 0.1 MB at 320x180) | 4 |

That is about 35 MB of pools for the full frame, less with `--roi` or a
smaller `--width`/`--height`, plus the encoder's 1 MiB stream buffer and the
4 MB stdout pipe. The program writes each record as it goes and holds no
recording in RAM. For the CPU see above; the encoding itself is in hardware.

**Still capture is unchanged.** Without `--codec h264` the video code does
not run: the pool is the stills' own (3 blocks of 2304x1296) and the sensor
keeps its 30 fps frame length.

### IMX708 modes

| Mode | Resolution | Frame rate | Exposure limit | State |
|------|------------|-----------|----------------|-------|
| 2x2 binned, stills (default) | 2304x1296 | 30 fps (frame of 2494 lines; auto exposure may shorten it) | the frame less 48 lines | implemented |
| 2x2 binned, video (`--framerate`) | 2304x1296 | 1 to 56.02 fps (shortest frame 1336 lines of 7824 clocks at 585.6 MHz, in even lines) | the frame less 48 lines: 17.21 ms at 56 fps, 32.68 ms at 30 fps; at least 4 lines | implemented |
| faster binned or cropped mode | planned (imx708-fast-mode) | planned (imx708-fast-mode) | planned (imx708-fast-mode) | not implemented |
| full resolution (4608x2592) | not implemented | not implemented | not implemented | not implemented |

The trade-off is resolution against frame rate. The implemented mode reads
the binned frame on 2 lanes at 450 MHz; its 56 fps is the limit of its
vertical blanking, not of the encoder. A faster mode would give a finer
time step for a glitch and would cost resolution (fewer lines) or field of
view (a crop). Nothing is claimed about it until imx708-fast-mode lands.
`--framerate` above the mode's limit is clamped and reported
(`fps_clamped`).

### Full-frame exposure

A display frame at 60 Hz lasts 16.7 ms. If the exposure is shorter than the
frame period, the gap between exposures is not recorded and an event
shorter than the gap can be missed. `--full-exposure` sets

    exposure = frame period - 48 lines = lines x 13.36 us - 0.64 ms

and keeps it there (auto exposure then works with the gain alone), so the
unobserved part of each frame is the 0.64 ms the sensor needs before it can
expose a line again. Every event of one display frame (16.7 ms) or more
then falls in at least one exposure. The cost: a bright screen can
saturate even at the lowest gain, and motion blurs over the whole period.
The info record gives `exposure_us`, `frame_period_us` and
`exposure_margin_us` to check it.

### Rolling shutter, refresh banding and real glitches

The IMX708 has a rolling shutter: each line is exposed 13.36 us after the
one above it, so a frame is not one instant. An LCD is also refreshed line
by line at its own rate. When the two differ (56 fps against 60 Hz), each
camera frame catches a different phase of the display's refresh, and a
bright band or a brightness step can cross the picture and drift through the
recording. Short exposures show it most; `--full-exposure` averages over
nearly a whole refresh and weakens it, but does not remove it unless the
exposure is a whole number of refreshes.

Telling steady banding from a real glitch:

- Banding is steady and periodic: it is in every frame, its position moves
  by a constant step from frame to frame (the beat of the two rates, about
  4 Hz for 56 against 60), so frame-to-frame differences stay about the same
  size and repeat at the beat period.
- A glitch is rare and not periodic: one frame (or a few) differs from both
  neighbours by much more than the usual difference, content is torn or
  shifted in it, or the whole screen's brightness steps and comes back.
- Judge by the scores, not by eye: scores that recur at the beat period are
  banding, a lone score well above the rest is a glitch. A recording of a
  still screen gives the banding baseline.

None of this has been measured on a board here: the numbers in these
sections come from the code and the sensor's timing. Measurements on
tailvision-01 and tailvision-02 follow in the items verify-01 and
verify-02.

### Licence

`cvi-still/imx708.regs` holds the IMX708's start-up register settings. They
come unchanged from Raspberry Pi's Linux driver (`drivers/media/i2c/imx708.c`),
so the file is GPL-2.0. Sony's datasheet is under NDA, and that driver is the
only public source for these settings.

`cvi-still` does not contain them. It reads the file at run time, from
`/usr/share/cvi-still/imx708.regs` or from the path given with `--regs`. The
file is installed and distributed beside the program (`make install`).
Everything else here is MIT, like tailvision, with an SPDX line in each file.

The program links against SOPHGO's closed ISP libraries. Keeping the GPL-2.0
settings out of the binary is meant to keep those libraries apart from GPL
code. Whether that separation is enough has not been checked by anyone with
legal standing.
