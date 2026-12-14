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
  deleted from it. `S95tailscaled` starts `tailscaled`, joins the tailnet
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
(`deploy/lichee/`: `S05tailvision-boot`, `S95tailscaled`, `S96tailvision`) onto a board running Sipeed's image, installs Tailscale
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
`S96tailvision` turns its level down when it starts. It also restarts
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
