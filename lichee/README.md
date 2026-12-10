# LicheeRV Nano + Camera Module 3

tailvision on a Sipeed LicheeRV Nano (SOPHGO SG2002) with a Raspberry Pi
Camera Module 3 or 3 Wide (Sony IMX708), on Sipeed's official image
(LicheeRV-Nano-Build, kernel 5.10, buildroot, musl).

There is no libcamera on this board. `cvi-still/` is a stand-in for
`rpicam-still` built on the SoC's own ISP. It takes the arguments tailvision
passes and answers the same way: the JPEG goes to stdout and the metadata to
a JSON file. tailvision picks it up by itself with `--csi-still auto` (the
default) when `rpicam-still` is not installed.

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

    make -C lichee/cvi-still SDK=<LicheeRV-Nano-Build checkout> \
        SYSROOT=<dir whose lib/ holds the board's /mnt/system/usr/lib>
    make -C lichee/cvi-still install DESTDIR=<board root>

The defaults look under `~/.cache/tailvision-lichee/`. Only the SDK's headers
are needed (`middleware/v2/include`, `osdrv/interdrv/v2/include`). The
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
