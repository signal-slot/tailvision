# LicheeRV Nano + Camera Module 3

tailvision on a Sipeed LicheeRV Nano (SOPHGO SG2002) with a Raspberry Pi
Camera Module 3 or 3 Wide (Sony IMX708), on Sipeed's official image
(LicheeRV-Nano-Build, kernel 5.10, buildroot, musl).

There is no libcamera on this board. `cvi-still/` is a stand-in for
`rpicam-still` built on the SoC's own ISP. It takes the arguments tailvision
passes and answers the same way: the JPEG goes to stdout and the metadata to
a JSON file. tailvision picks it up by itself with `--csi-still auto` (the
default) when `rpicam-still` is not installed.

Everything else works as on the Pi: setup over the USB cable, Wi-Fi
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
image has root only. The checks differ from the Pi builder's: a non-empty
`WIFI_PSK` must have 8 to 63 characters without `"` or `\` (the 64-hex-digit
raw key the Pi builder takes is refused here), `WIFI_SSID` at most 32 bytes,
and `USB_ETHERNET`, `USB_CONSOLE` and `LICHEE_USB_NETWORK` count as off for
empty, `0`, `false`, `no` and `off`. It builds tailvision (riscv64gc-unknown-linux-musl)
itself when the binary is missing or `src/`, `Cargo.toml` or `Cargo.lock` are newer,
runs `make -C lichee/cvi-still` on every run (make rebuilds only what changed),
and runs `lichee/fetch-sdk.sh` for the downloads. `LICHEE_BUILD_DIR` sets where the image
goes (default `build/` in the repository), `LICHEE_CACHE` moves the cache
(default `~/.cache/tailvision-lichee`), `LICHEE_IMAGE` and `TAILSCALE_VERSION`
pick the base image and the Tailscale release, `IMAGE_ENV` names the settings
file (default `deploy/image.env`) and `CARGO_TARGET_DIR` the cargo target
directory (default `target`). It needs git, curl, xz, make, debugfs, e2fsck, sfdisk, openssl and cargo with the
riscv64gc-unknown-linux-musl target. Everything it downloads (Sipeed's image, the cross compiler,
the SDK headers, Tailscale) is kept in `~/.cache/tailvision-lichee`; the
first run fetches about 1 GB. The image is checked (files owned by root,
`e2fsck`) before it is reported ready, and a failed build removes the
half-built file.

Flash it with `dd` or any image writer. The first boot settles the boot
partition (see below) and takes about a minute. Then plug the unit into a PC
and set it up over the USB cable, as on the Pi (see First boot in the main
README); the old setup hotspot `<hostname>-setup` (password
`HOTSPOT_PASSWORD`, default `tailvision-setup`) is raised only with
`--hotspot` in `TAILVISION_ARGS`; `--no-usb-setup` there turns off the USB
setup console (the serial port on the USB gadget) unless the USB console
login is on. A unit named `tailvision`
renames itself `tailvision-xxxx` on first boot. The Wi-Fi settings
(`WIFI_SSID`/`WIFI_PSK`, `WIFI_COUNTRY`) go into `/etc/wpa_supplicant.conf`.

USB setup lock (see The USB setup lock in the main README): once the unit is
set up, its console is locked and needs the setup code. On the LicheeRV Nano
the lock starts at a service restart and when the USB cable is unplugged from
the host; unplug detection (the UDC state in `/sys/class/udc/*/state` and the
hangup of `/dev/ttyGS0`) was proven on this board. For a forgotten code, use
the tailnet page, or put an empty file `/boot/usb-setup` on the boot partition
(writable on this image) and restart: it opens the console once and the
service deletes it. If the delete fails the file stays and opens the console at
every start until removed by hand.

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
  level right after Sipeed's `S25wifimod` loads it. `S95tailscaled` starts
  `tailscaled`, joins the tailnet with `tailscale up --ssh` and the key in `tailscale-authkey` (retrying every
  15 s), and deletes the key afterwards. tailscaled's own output goes to
  syslog (tag `tailscaled`); the joining loop's output is discarded.
- **USB console**: `USB_CONSOLE=1` (or `--usb-console`) adds a serial login
  on `/dev/ttyGS0` (CDC ACM). The builder rewrites the `acm::respawn` line of
  `/etc/inittab` so the login waits for the port and for
  `/boot/usb-console` (`deploy/lichee/ttyGS0_wait.sh` as
  `/etc/ttyGS0_wait.sh`; the loop is not in the line itself because sysvinit
  ignores a command longer than 127 characters), and installs
  `deploy/lichee/ttyGS0_handler.sh` as `/etc/ttyGS0_handler.sh` (the getty's
  `-l` program; it ends in `exec /bin/login`, so the session always asks for
  the password; `install-lichee.sh` does the same and keeps the stock one as
  `.orig`). Read in the code, not run on a board. root has no password
  unless `PASSWORD` is set, so without it nobody can log in there (the
  builder warns).

## On a running board

    deploy/install-lichee.sh root@licheervnano-xxxx

copies tailvision, `cvi-still`, `imx708.regs` and the init scripts
(`deploy/lichee/`: `S05tailvision-boot`, `S24tailvision-aiclevel`,
`S26tailvision-wifilog`, `S95tailscaled`, `S96tailvision`), the helper
`patch-s25wifimod` (copied to a temporary directory on the board, run there on
`/etc/init.d/S25wifimod` and removed with that directory; not installed) and
`syslogd.default` (as `/etc/default/syslogd`) onto a board running Sipeed's image,
installs Tailscale if it is missing, and restarts tailvision. Files it replaces are first kept as `<file>.orig` (an existing
`.orig` is not overwritten unless `--refresh-orig` is given; init-script backups go
to `/etc/init.d.orig/`, and `.orig` files an older install left in `/etc/init.d` are
moved there so rcS does not run them); `--restore` puts them back. It builds nothing and stops if either binary is missing:
build first with
`cargo build --release --target riscv64gc-unknown-linux-musl` and
`lichee/fetch-sdk.sh && make -C lichee/cvi-still`. Tailscale comes from
`~/.cache/tailvision-lichee` (run `deploy/build-image-lichee.sh` once to
fetch it). It also gives the USB console login the wait for `ttyGS0`.
It does not write the settings (Wi-Fi, hostname, keys); the board keeps its
own. (`deploy/update-via-bridge.sh` is for the Pi's card in a microsd-ota
bridge, not for this board.) On a fresh board with
Sipeed's password, prefix `SSH="sshpass -p root ssh" SCP="sshpass -p root scp"`.

Before replacing the init scripts, the installer keeps the board's previous
ones in `/etc/init.d.orig/` (same name, no suffix), never in `/etc/init.d`:
BusyBox `rcS` runs every `S??*` file there, so a backup such as
`S96tailvision.orig` would start a second tailvision at boot. An existing
backup is not overwritten unless `--refresh-orig` is given. The first run of
this script also moves any `S??*.orig` an earlier install left in
`/etc/init.d` into `/etc/init.d.orig/` (a name already taken there becomes
`<name>.stray`); `/etc/tailvision-orig/` from earlier board trials is not
touched. To put one back, copy it over the installed script under its own name:
`cp -p /etc/init.d.orig/S96tailvision /etc/init.d/S96tailvision`, then
`/etc/init.d/S96tailvision restart`. (`--restore` only restores the binaries and
`imx708.regs`, not the init scripts.)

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
push everything else out of the small syslog within seconds. The level is set
to 1 through `/sys/module/aic8800_fdrv/parameters/aicwf_dbg_level`:
`S24tailvision-aiclevel` runs before Sipeed's `S25wifimod` loads the driver and
polls in the background (every 0.2 s, up to 600 times, about 2 minutes) until
that file exists; `S26tailvision-wifilog` does it right after the driver loads,
and `S96tailvision` again when it starts (retrying once a second for 30 s), as
fallbacks.

`S24`/`S26` alone are not enough: the driver already logs while `insmod` runs.
`deploy/lichee/patch-s25wifimod` therefore adds `aicwf_dbg_level=1` to the
`insmod 3rd/aic8800_fdrv.ko` line of Sipeed's stock `S25wifimod`, so the
driver is quiet from the start of `insmod`. `deploy/install-lichee.sh` and
`deploy/build-image-lichee.sh` call it with level 1 (the image builder also leaves it in the image as `/usr/bin/patch-s25wifimod`, for
re-running on a unit: `patch-s25wifimod /etc/init.d/S25wifimod [level]`; run
by hand without a level it uses `$TAILVISION_AIC_DBG` when that is a number,
else 1);
it is safe to run twice and leaves the file alone if it has no such line.
`deploy/install-lichee.sh` backs the stock `S25wifimod` up outside
`/etc/init.d` (in `/etc/init.d.orig`; the image builder keeps no copy), because `rcS` runs every
`S??*` file there (a `.orig` left in it would run twice).

Measured on tailvision-01 (2026-12-20): with the original scripts a boot logs
798 `AICWFDBG` lines; with `S24` + `S26` it logs about 402, of which about 378
come during `insmod` itself, which is why the module option is needed. With the
module option at level 3 it logs 359, at level 2 also 359, and at level 1 only
10 (the rest are not controllable; `aic_btsdio` lines are not controlled by
`aicwf_dbg_level`). Level 1 is the default because it keeps driver errors;
level 2 turns the error bit off and keeps the noisy info bit. `/var/log` is tmpfs, so each
reboot discards the previous boot's log. `syslogd.default` sets a 1 MiB log
with 3 backups.

`S96tailvision` also restarts tailvision 3 s after it exits, with
`RUST_LOG` set to `info,rmcp=warn` unless `RUST_LOG` is already set in its
environment (tailvision itself falls back to `info` when `RUST_LOG` is unset or
invalid), and sends its output to syslog (tag `tailvision`).

The syslog is BusyBox `syslogd`, kept in RAM (`/var/log` is `/tmp`).
`syslogd.default` is installed as `/etc/default/syslogd` with
`SYSLOGD_ARGS="-s 1024 -b 3"`: it rotates at 1 MiB and keeps 3 backups (at most
about 4 MiB), instead of the default 200 KiB and one backup.

Not matched by the image builder: `deploy/build-image-lichee.sh` installs all
five init scripts (`S05tailvision-boot`, `S24tailvision-aiclevel`,
`S26tailvision-wifilog`, `S95tailscaled`, `S96tailvision`) and patches
Sipeed's `S25wifimod` in the image, but does not install
`syslogd.default`, so a freshly built image keeps the default syslog size;
`deploy/install-lichee.sh` installs both.

(All of this is read in the code, not run on a board.)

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

The sensor runs in its 2x2 binned 2304x1296 mode, RAW10 on two lanes,
30 fps, unless `--mode` picks the other one (see Sensor modes below).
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

### Sensor modes (`--mode`)

Two modes of the IMX708, both binned 2x2, RAW10 on two lanes at 450 MHz.
`--mode` picks one by name or by size (`1536x864`, or `1536:864` as
`rpicam`'s `--mode`), for stills and for video. Without it nothing changes:
the wide mode, as before.

| `--mode` | Frame | Part of the sensor | Line | Shortest frame | Fastest |
|----------|-------|--------------------|------|----------------|---------|
| `wide` (default) | 2304x1296 | all of it (4608x2592) | 7824 clocks at 585.6 MHz, 13.36 us | 1336 lines | 56.02 fps |
| `fast` | 1536x864 | the central 3072x1728: two thirds of the width and of the height, the same scale | 5216 clocks at 566.4 MHz, 9.21 us | 904 lines | 120.12 fps |

The fast mode is a crop, not a smaller picture of the same view: a pixel
covers what it covers in the wide mode, and the frame is pixels 384..1919
by 216..1079 of the wide frame. A position in a still (wide) is that
position less 384,216 in the fast mode; the info record's `origin` says so.
A screen that reaches outside the central two thirds is cut off. `--roi`,
`--analysis` and `--af-window` count in the frame of the mode in use. The
metadata of a still gives the mode as `SensorMode` and its part of the
sensor as `ScalerCrop` (`(768, 432)/3072x1728` in the fast mode), as
libcamera does. No smaller or faster mode is offered: these two are the
ones Raspberry Pi's driver has register settings for.

`imx708.regs` holds one section for each mode (`[mode_2x2binned]`,
`[mode_2x2binned_720p]`); only the one in use has to be there, and the
program checks that it sets the size and line length it reckons with. An
`imx708.regs` from before the fast mode still serves the wide mode.

**Measured** on tailvision-01 (Camera Module 3 Wide), 10 s each with
`--full-exposure`, bit rate 4 Mbit/s, the size left to the program, the
output read from a pipe by a program on the board. The rate is the one
between the frames' time stamps; `lost` are frames missing from the frame
numbers. "To a file" is with the reader writing the video to the SD card
as it comes, "discarded" with the reader throwing everything away (two
runs each). The sensor and the ISP deliver every rate; what limits the
picture is the encoder.

| Mode, `--framerate` | Rate | Frame period | Exposure (`--full-exposure`) | Encoded | Frames, lost (to a file) | Frames, lost (discarded) | With `--analysis` (320x180) | H.264 level |
|---------------------|------|--------------|------------------------------|---------|--------------------------|--------------------------|------------------------------|-------------|
| wide, 30  | 30.009 fps  | 33.32 ms | 32.68 ms | 2304x1296 | 300, 0    | -                | -                                  | 5.0 |
| wide, 56  | 56.022 fps  | 17.85 ms | 17.21 ms | 1920x1072 | 560, 0    | -                | 560, 0 (file)                      | 4.2 |
| fast, 60  | 59.993 fps  | 16.67 ms | 16.23 ms | 1536x864  | 600, 0    | -                | 600, 0 (file)                      | 4.2 |
| fast, 90  | 90.039 fps  | 11.11 ms | 10.66 ms | 1392x784  | 900, 0    | -                | 885, 15 (file); 900, 0 and 899, 1  | 4.2 |
| fast, 100 | 99.989 fps  | 10.00 ms | 9.56 ms  | 1232x688  | 998, 2    | 999, 1; 1000, 0  | -                                  | 4.2 |
| fast, 120 | 120.119 fps | 8.33 ms  | 7.88 ms  | 912x512   | 1180, 21  | 1201, 0; 1194, 7 | 1152, 49 (file); 1196, 5 and 1186, 15 | 4.0 |
| fast, 120, `--roi 0.25,0.25,0.5,0.5` | 120.119 fps | 8.33 ms | 7.88 ms | 768x432, unscaled | 1167, 34 | 1198, 3; 1195, 6 | - | 3.2 |
| fast, 120, `--width 1536 --height 864` | 120.119 fps | 8.33 ms | 7.88 ms | 1536x864 | 1009, 192 | - | - | 5.1 |

A `--framerate` above the mode's fastest is clamped: `--mode 1536x864
--framerate 200` recorded at 120.119 fps with `fps_clamped` true.

`ffprobe` (4.4.4, on the board) reads every one of them as H.264 High at
the size and level above, with the rate from the stream's timing
(56023/1000 for the wide mode at 56 fps, 29997/500 at 60, 240241/2000,
which is twice 120.12, at 120), and counts as many packets as there are
frames. `ffmpeg` decodes the wide mode at 56 fps and the fast mode at 60,
90 and 120 fps without an error, each frame kept; give it the rate
(`-r 120.121`) for the bare 120 fps stream, or its muxer complains about
time stamps it made up itself. The program took about 15 % of the CPU at
60 fps, 36 % at 90 and 47 % at 120 (one reading of `top` each, the
automatic sizes). A still takes as long as before the fast mode existed:
2.63 to 2.90 s with the program installed before (12 runs), 2.62 to 2.87 s
with this one without `--mode` (12 runs, 4 of them with the `imx708.regs`
installed before), all 2304x1296 and about 2.07 MB; a still in the fast
mode (1536x864) took 2.42 to 2.70 s (4 runs). These are whole runs of
`cvi-still --timeout 1000`.

The trade-off is field of view and resolution against frame rate:

- **wide** sees everything, at up to 56 fps. Up to 48 fps the whole
  2304x1296 is encoded, above that 1920x1072.
- **fast at 60 fps** sees the central two thirds at the wide mode's scale,
  1536x864, and matches a 60 Hz display frame for frame.
- **fast at 90 to 120 fps** gives a finer time step, and the encoder takes
  fewer pixels the faster it goes: above 60 fps a frame costs it about
  6 ms whatever its size, and what is left of the frame period pays for
  pixels (about 226 Mpixel/s). At 120 fps that is 0.48 Mpixel: the whole
  fast frame scaled to 912x512, or a `--roi` crop of that many pixels at
  full sharpness (768x432 is a quarter of the fast frame). Crop to the
  screen rather than scale when detail matters. A larger picture loses
  frames: the unscaled 1536x864 at 120 fps lost 192 of 1201.
- 120 fps is at the edge of what the board does: 0 to 4 % of the frames
  are lost from one run to the next (the table), more with `--analysis`
  and more when something else on the board's one core works at the same
  time, such as writing to the SD card. `--output FILE` straight to the
  card lost 2 of 1201 frames without the analysis stream and 48 with it
  (its 7 MB/s go to the card too). Up to 60 fps nothing was lost. The
  lost frames show as gaps in the frame numbers, so a reader knows which
  instants it did not see.

The encoder's driver takes no frame rate above 60 for its rate control
("fr32DstFrameRate = 0x3D, not support"). Above 60 fps the program tells it
60 and a bit rate lower by as much, which gives the bit rate asked for, and
writes into each sequence parameter set the H.264 level the size and the
real rate need (5.1 for 1536x864 at 120 fps), where the encoder wrote a
lower one. The stream's own timing (VUI) carries the real rate.

**Rolling shutter and the display's refresh.** The sensor reads the frame
line by line: the last line 17.3 ms after the first in the wide mode (1296
lines of 13.36 us), 8.0 ms in the fast mode (864 lines of 9.21 us). A
display also changes line by line, at its own rate. So a camera frame is
not one instant of the screen:

- A change of the whole screen (one display frame of 16.7 ms at 60 Hz)
  shows in a camera frame as a boundary between two horizontal parts, old
  above or below new, and where the boundary lies depends on when the
  change came. That is one event seen by a rolling shutter, not a tear on
  the screen.
- With `--full-exposure` no time goes unseen, but an exposure longer than
  the event mixes it with what came before and after. At 30 fps (32.7 ms)
  a one-frame event is at most half of what a camera frame collects, at
  56 to 60 fps it is usually split over two frames, and at 120 fps (7.9 ms)
  at least one camera frame lies wholly inside it and shows it undiluted,
  with the frames before and after it clean. That is what the fast mode is
  for.
- **Banding.** A backlight that is switched (PWM) or a panel that is driven
  in a scan gives a brightness that repeats with the refresh. An exposure
  of a whole number of refresh periods collects the same from every line,
  any other leaves bands across the picture (horizontal in the camera's
  frame, whichever way the screen lies in it). The bands move by the
  difference of the two rates:

| Recording | Exposure against a 60 Hz refresh (16.67 ms) | Bands |
|-----------|----------------------------------------------|-------|
| wide, 30 fps | 1.96 periods | faint; drift at 60 - 2 x 30.011 = 0.02 Hz |
| wide, 56 fps | 1.03 periods | faint; move at 60 - 56.02 = 4 Hz (a cycle every 14 frames) |
| fast, 60 fps | 0.97 periods | faint and nearly still: 60 - 59.994 = 0.006 Hz |
| fast, 90 fps | 0.64 periods | strong; the pattern repeats every 3 frames (2 refreshes), drifting at 0.03 Hz |
| fast, 120 fps | 0.47 periods | strong; alternate frames see alternate halves of a refresh, drifting at 0.06 Hz |

  These follow from the timing; the bands themselves were not measured
  (the screen in front of tailvision-01 showed none in the frames looked at,
  at 56 and 120 fps, and no recording of tailvision-01 or tailvision-02
  reported any, see Video mode: through `record`). A 50 Hz display or mains-driven room light shifts the numbers the
  same way.
- **Telling banding from a glitch.** Banding is in every frame, lies along
  the camera's lines, and repeats with the period above: frame differences
  that return every 2, 3 or 14 frames, or a slow steady drift, are banding.
  A glitch comes once or irregularly, follows the screen's own shape
  (its content, its edges), and at 120 fps lasts about two camera frames
  per display frame. Record a still screen first: what the scores do there
  is the banding baseline of that rate. When in doubt, record again at
  60 fps in the fast mode, where banding is weakest; a real event is still
  there.

### Video (`--codec h264`)

The same program can also record video: H.264 from the SoC's hardware
encoder and, on request, a small luma picture of a part of every frame for a
glitch finder. tailvision's `record` MCP tool and `/record.mp4` route (see
[../README.md](../README.md)) call this mode when the still program is
`cvi-still`. It is selected by `--codec h264`, as with `rpicam-vid`; without
it nothing about stills changes. Run on tailvision-01 and tailvision-02; the
numbers are in Sensor modes and in Video mode: through `record` below.

    cvi-still --codec h264 --output - --timeout 10000 --framerate 56 \
              --roi 0.25,0.25,0.5,0.5 --full-exposure \
              --analysis 576,324,1152,648

| Option | Meaning |
|--------|---------|
| `--timeout MS` | length of the recording, counted from the first frame delivered |
| `--mode wide\|fast` | the sensor mode: `wide` (2304x1296, the default) or `fast` (1536x864, up to 120 fps); see Sensor modes |
| `--framerate F` | the sensor's frame rate; 30 by default, at most 56.02 in the wide mode and 120.12 in the fast one. More is clamped (`fps_clamped` in the info record) |
| `--roi X,Y,W,H` | the part of the mode's frame to record, as fractions 0..1 (as `rpicam-vid`) |
| `--width W --height H` | encoded size, multiples of 16; the crop is scaled to it. Default: the crop as it is, cut to multiples of 16, see the cap below |
| `--bitrate BPS` | 4000000 by default, constant bit rate |
| `--intra N` | frames between IDR frames; one second of frames by default |
| `--full-exposure` | exposure = frame period less the sensor's margin, held there; auto exposure works with the gain alone. Overrides `--shutter` |
| `--shutter`, `--gain`, `--awbgains`, `--hflip`, `--vflip`, `--lens-position` | as for stills (no autofocus search in video) |
| `--analysis X,Y,W,H` | region in pixels of the mode's frame (in the wide mode the still JPEG's coordinates, in the fast mode those less 384,216) sent as luma for every frame |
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
scaled down to fit, and to 1920 wide at most: 1920x1072 for the full frame
at 56 fps. A `--roi` of 0.93 x 0.93 or less of the wide frame is recorded
unscaled at any rate. Above 60 fps (the fast mode) the cap is lower, see
Sensor modes. A size given with `--width`/`--height` is not changed; too
large a one loses frames (a warning says so). The largest size is the frame
itself, the smallest 128x128.

The VPSS damages a picture it scales to more than 1920 wide: columns 1920
to 2047 come out as coloured stripes and the columns after them displaced,
at 30 fps as at 56 (seen at 2048, 2144 and 2256 wide on tailvision-01
while the program still allowed them; the full frame at 56 fps used to be
scaled to 2144x1200 and had it). A picture that is only cropped is good at
any width, and so is the unscaled 2304x1296; the full frame at 56 fps,
now 1920x1072, is clean from edge to edge. So the automatic size stops at 1920, and a `--width` above 1920
that needs scaling is refused.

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

    {"mode":"2304x1296","origin":[0,0],"width":1152,"height":640,"fps":56.023,
     "frame_period_us":17850,"exposure_us":17209,"full_exposure":true,
     "roi":[576,324,1152,640],"analysis":[576,324,1152,648,320,180],
     "max_fps":56.023,"requested_fps":56.000,"fps_clamped":false,
     "exposure_margin_us":641,"frame_lines":1336,"exposure_lines":1288,
     "gain":5.251,"bitrate":4000000,"intra":56}

`mode` is the sensor mode's frame and `origin` the place of its top left
pixel in the wide mode's 2304x1296 frame (`[384,216]` in the fast mode).
`width` and `height` are the encoded size. `roi` is the crop in pixels of
the mode's frame as it was used (cut to the encoder's step), and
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
| frame rate given to the encoder | `--framerate` rounded to an integer, source and destination equal; above 60 fps the driver takes none, so it is told 60 and a bit rate lower by as much (see Sensor modes) |
| stream buffer | 1 MiB |
| VUI | timing info on, fixed frame rate, so a player given the bare H.264 knows the rate |
| level | the encoder's own, raised by the program in each sequence parameter set to what the size and the real rate need where the encoder wrote a lower one: 4.2 covers 1920x1080 at 60 fps, 5.1 covers 1536x864 at 120 fps (measured levels: see Sensor modes) |

The encoder's pixel rate (about 145 Mpixel/s, see Size cap above) bounds
what is recorded at a given rate in the wide mode. 120 fps needs the fast
mode (`--mode fast`), where the cap is lower (see Sensor modes).

**Memory.** The pipeline takes its frame buffers (NV21, 1.5 bytes per
pixel) from the SoC's video buffer pools when it starts:

| Pool | Block | Blocks |
|------|-------|--------|
| VI frames | the mode's frame: 2304x1296 (about 4.5 MB) in the wide mode, 1536x864 (about 2 MB) in the fast one | 4 in video mode (3 for stills) |
| encoder pictures (VPSS channel 0) | the encoded size, e.g. 1920x1072 (about 3.1 MB) | 4 |
| analysis pictures (VPSS channel 1), with `--analysis` | the analysis size (about 0.1 MB at 320x180) | 4 |

That is about 31 MB of pools for the wide mode's full frame at 56 fps, less with `--roi` or a
smaller `--width`/`--height`, plus the encoder's 1 MiB stream buffer and the
4 MB stdout pipe. The program writes each record as it goes and holds no
recording in RAM. For the CPU see above; the encoding itself is in hardware.

**Still capture is unchanged.** Without `--codec h264` the video code does
not run: the pool is the stills' own (3 blocks of the mode's frame,
2304x1296 without `--mode`) and the sensor keeps its 30 fps frame length.

### Video mode: through `record`

Measured through tailvision's `record` tool on tailvision-02 (2026-12-22,
`cvi-still` md5 `9df3379f…`) and tailvision-01 (2026-12-21); the full tables
are in `docs/recording-check.md`. `ffprobe` on the stored files: H.264 High,
2304x1296 at 30.01 fps, 450 frames, 14.995 s for 15 s at the default rate;
1920x1072, level 4.2, 56.02 fps, 1120 frames, 19.992 s for 20 s at 56 fps.

| Recording (tailvision-02, with `--full-exposure`) | Rate | Exposure | Lost | Recorded |
|---|---|---|---|---|
| wide, 30 fps | 30.01 fps | 32.7 ms = 98 % of 33.3 ms | 0 of 450 | 2304x1296 |
| wide, 56 fps, cropped to a screen | 56.02 fps | 17.2 ms = 96 % | 0 of 840 | 384x240 |
| fast, 120 fps, cropped to a screen | 120.12 fps | 7.9 ms = 95 % | 468 of 1797 | 288x192 (delivered 88.64 fps) |
| fast, 120 fps, cropped to a screen | 120.12 fps | 7.9 ms = 95 % | 1265 of 3603 | 304x240 (delivered 77.95 fps) |

Without `--framerate` a recording runs at 30 fps, not at the mode's maximum
(the `record` tool differs: without `fps` it asks for the mode's fastest rate).
At 120 fps the camera lost 26 % and 35 % of the frames in the two crops above;
on tailvision-01 the runs at 120 fps lost 0 to 49 of 1201 (see Sensor
modes). The packet time stamps of the MP4s written from these streams
increase strictly, and ffmpeg decodes them without an error once told the
time base.

**Cost.** While `record` ran 15 s on tailvision-02 the memory in use rose by
2 to 6 MB and about 50 MB stayed available (MemAvailable 49.5 to 53.8 MB);
`cvi-still` used 13 to 15 % of the CPU and tailvision 31 to 40 %. The
screen detection before the recording peaked about 21 MB higher for 4 s, the
same as for a screenshot. The MP4 is written to the SD card. A still took the
same time as before: `/shot.jpg` median 4.74 s before and 4.61 s after
installing on tailvision-02, 2.46 s and 2.47 s on tailvision-01.

**Exposure and the start.** In a dark room auto exposure under
`--full-exposure` raised the gain to 512 and the frame-to-frame noise to 13 to
21 % of the screen's contrast. After `calibrate_camera`, `record` with
`full_exposure` false kept gain 16 and still exposed 95 to 98 % of the frame
period; the noise fell to 3.0 %. Every lit recording on tailvision-01 shows
the auto exposure settling at frame 37 (a lasting dip of 57 to 59 %); at 56 fps
that is 0.07 s.

**Banding.** Not seen: on tailvision-02 the nine recordings had no banding
and every event's banding score was 0.00 (saturated lit panels, a tablet's
lock screen); the recordings of tailvision-01 (an unlit TFT) the same.

### IMX708 modes

| Mode | Resolution | Frame rate | Exposure limit | State |
|------|------------|-----------|----------------|-------|
| 2x2 binned, stills (default) | 2304x1296 | 30 fps (frame of 2494 lines; auto exposure may shorten it) | the frame less 48 lines | implemented |
| 2x2 binned, video (`--framerate`) | 2304x1296 | 1 to 56.02 fps (shortest frame 1336 lines of 7824 clocks at 585.6 MHz, in even lines) | the frame less 48 lines: 17.21 ms at 56 fps, 32.68 ms at 30 fps; at least 4 lines | implemented |
| 2x2 binned, central crop (`--mode fast`) | 1536x864 | 1 to 120.12 fps (shortest frame 904 lines of 5216 clocks at 566.4 MHz) | the frame less 48 lines: 7.88 ms at 120 fps, 16.23 ms at 60 fps | implemented; measured in Sensor modes |
| full resolution (4608x2592) | not implemented | not implemented | not implemented | not implemented |

The trade-off is resolution against frame rate. The wide mode reads
the binned frame on 2 lanes at 450 MHz; its 56 fps is the limit of its
vertical blanking, not of the encoder. The fast mode gives a finer
time step for a glitch and costs field of view (a crop to the central two
thirds); its measured rates and sizes are in Sensor modes above.
`--framerate` above the mode's limit is clamped and reported
(`fps_clamped`).

### Full-frame exposure

A display frame at 60 Hz lasts 16.7 ms. If the exposure is shorter than the
frame period, the gap between exposures is not recorded and an event
shorter than the gap can be missed. `--full-exposure` sets

    exposure = frame period - 48 lines = lines x 13.36 us - 0.64 ms   (wide mode)

and keeps it there (auto exposure then works with the gain alone), so the
unobserved part of each frame is the 0.64 ms the sensor needs before it can
expose a line again (0.44 ms in the fast mode, 48 lines of 9.21 us). Every event of one display frame (16.7 ms) or more
then falls in at least one exposure. The cost: a bright screen can
saturate even at the lowest gain, and motion blurs over the whole period.
The info record gives `exposure_us`, `frame_period_us` and
`exposure_margin_us` to check it.

### Rolling shutter, refresh banding and real glitches

The IMX708 has a rolling shutter: each line is exposed 13.36 us (wide
mode; 9.21 us in the fast one) after the one above it, so a frame is not one instant. An LCD is also refreshed line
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

The numbers in these four sections come from the code and the sensor's
timing, except where they say measured. What was measured on tailvision-01
(rates, sizes, lost frames, levels, still timing) is in Sensor modes above;
what the `record` tool measured on tailvision-01 and tailvision-02 is in
Video mode: through `record`. Banding itself was not seen in any of those
recordings (`banding` none, banding score 0.00 on every reported event).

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
