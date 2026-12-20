# qemu-arm smoke of the ARMv6 release binary

> **EMULATION ONLY, not a Pi Zero result.**
> Everything below ran under `qemu-arm-static` user-mode emulation on an x86_64 Ubuntu 24.04 host.
> Nothing ran on a Raspberry Pi Zero W or Zero 2 W, and no device was used. The device-tree
> models are fake files in a scratch directory. No claim about real board behaviour is made.
> Camera, Wi-Fi, NetworkManager, USB gadget and LED hardware are all absent here.

Date: 2026-12-20. Tree: main at `575e900`. Host: Linux 6.8.0 x86_64.

## Setup

```
$ cargo build --release --target arm-unknown-linux-musleabihf
    Finished `release` profile [optimized] target(s) in 7m 45s
$ file target/arm-unknown-linux-musleabihf/release/tailvision
ELF 32-bit LSB executable, ARM, EABI5 version 1 (SYSV), statically linked, stripped
```

qemu: Ubuntu noble-updates `qemu-user-static_1:8.2.2+ds-0ubuntu1.20_amd64.deb` (fetched with
`apt-get download qemu-user-static`, extracted with `dpkg-deb -x` into
`$CONNECTED_DEPS_DIR/qemu-deb/x`).

```
$ $CONNECTED_DEPS_DIR/qemu-deb/x/usr/bin/qemu-arm-static --version | head -1
qemu-arm version 8.2.2 (Debian 1:8.2.2+ds-0ubuntu1.20)
```

Below, `Q` = that qemu-arm-static, `B` = the release binary, `R_W` / `R_2W` = fake roots in
`$TMPDIR` holding only `proc/device-tree/model`, NUL-terminated as on a real board:

```
$ printf 'Raspberry Pi Zero W Rev 1.1\0' > R_W/proc/device-tree/model
$ od -c R_W/proc/device-tree/model | tail -3
0000020   o       W       R   e   v       1   .   1  \0
$ printf 'Raspberry Pi Zero 2 W Rev 1.0\0' > R_2W/proc/device-tree/model
```

`NO_COLOR=1` was set; log lines are shown as printed (timestamps kept, long paths shortened to `$TMPDIR`).

## How the model is read

`src/board.rs` `current()` reads the absolute path `/proc/device-tree/model`
(`std::fs::read`), unless `TAILVISION_DT_MODEL` is set. qemu's `-L` prefixes absolute paths
with the sysroot when the file exists there, so the fake root **was** honoured (see below).
Without `-L` the host's own /proc has no device-tree on this x86 machine, so the board is "Other".

## 1. --help (no -L, so no fake model)

```
$ Q -cpu arm1176 B --help
2026-12-20T23:15:27.646107Z  INFO tailvision::board: board = Other (model "", from device tree)
tailvision: a camera-based KVM for AI agents, served over MCP
...
```

The full help (exit 0) lists, among others, the Pi-relevant options: `--wifi-iface`
(default wlan0), `--hotspot-after` (60), `--hotspot-retry` (600), `--hotspot-password[-file]`
(default /boot/firmware/hotspot-password), `--wifi-country[-file]`, `--status-file`
(/boot/firmware/tailvision-status.txt), `--led`, `--no-led`, `--camera auto|csi|uvc`,
`--csi-settle-ms` (1500), `--csi-still` (auto: rpicam-still, else cvi-still), `--csi-args`,
`--csi-hang-limit-s` (60), `--lens-lambda`, `--no-gadget`, `--usb-ethernet[-file]`,
`--usb-console[-file]`. Note `--help` printed one log line first (the board read, "Other"
since no fake root): the log line goes to stderr, help to stdout.

## 2. Startup on the fake Zero W (-L R_W)

Each run was bounded with `timeout 8` (exit 124 = still running when stopped, i.e. it started
and served).

```
$ timeout 8 Q -cpu arm1176 -L R_W B --bind 127.0.0.1:18080 --state-dir $TMPDIR/st \
    --status-file "" --no-hotspot --no-gadget --no-led
exit 124
INFO tailvision::board: board = RaspberryPi (model "Raspberry Pi Zero W Rev 1.1", from device tree)
INFO tailvision: camera backend=V4l2
INFO tailvision: listening bind=127.0.0.1:18080 device=/dev/video0 state=$TMPDIR/st
INFO tailvision: shutting down
```

## 3. Startup on the fake Zero 2 W (-L R_2W)

```
$ timeout 8 Q -cpu arm1176 -L R_2W B  (same options)
exit 124
INFO tailvision::board: board = RaspberryPi (model "Raspberry Pi Zero 2 W Rev 1.0", from device tree)
INFO tailvision: camera backend=V4l2
INFO tailvision: listening bind=127.0.0.1:18080 device=/dev/video0 state=$TMPDIR/st
INFO tailvision: shutting down
```

## 4. Pi defaults with hotspot, gadget and LED left enabled (Zero W)

Config paths pointed into `$TMPDIR` (files absent).

```
$ timeout 10 Q -cpu arm1176 -L R_W B --bind 127.0.0.1:18081 --state-dir $TMPDIR/st \
    --status-file $TMPDIR/status.txt --hotspot-password-file $TMPDIR/hp \
    --wifi-country-file $TMPDIR/wc --usb-ethernet-file $TMPDIR/ue --usb-console-file $TMPDIR/uc
exit 124
INFO tailvision::board: board = RaspberryPi (model "Raspberry Pi Zero W Rev 1.1", from device tree)
INFO tailvision: camera backend=V4l2
INFO tailvision: no USB device controller: gadget mode off (touch/keyboard unavailable)
INFO tailvision: listening bind=127.0.0.1:18081 device=/dev/video0 state=$TMPDIR/st
INFO tailvision::supervisor: no status LED found
INFO tailvision: shutting down
```

What this shows: the Pi board is detected and the gadget and LED paths are tried and fail
cleanly for lack of hardware (no UDC, no LED under the host's /sys). No log line about
NetworkManager or rpicam-still appeared in these runs; `camera backend=V4l2` was chosen because
`--camera auto` found no CSI module (libcamera/rpicam absent on the host). Which network
manager is picked is by PATH per the `src/board.rs` comment, and was not observable here.

## 5. Pi-only options

`--csi-args` needs the `=` form for a value starting with `--`; the first try failed:

```
$ ... B ... --csi-args "--hflip" ...
exit 2
error: unexpected argument '--hflip' found
```

With the `=` form (exit 124 = started and ran):

```
$ timeout 10 Q -cpu arm1176 -L R_W B --bind 127.0.0.1:18082 --state-dir $TMPDIR/st \
    --status-file $TMPDIR/status.txt --wifi-iface wlan1 --hotspot-after 5 --hotspot-retry 30 \
    --hotspot-password testpass123 --wifi-country JP --camera csi --csi-still rpicam-still \
    --csi-args=--hflip --csi-settle-ms 100 --csi-hang-limit-s 5 --led $TMPDIR/led \
    --usb-ethernet --usb-console
exit 124
INFO tailvision::board: board = RaspberryPi (model "Raspberry Pi Zero W Rev 1.1", from device tree)
INFO tailvision: camera backend=Csi { settle: 100ms, autofocus: false, lock: None, extra_args: ["--hflip"] }
INFO tailvision: no USB device controller: gadget mode off (touch/keyboard unavailable)
INFO tailvision: listening bind=127.0.0.1:18082 device=/dev/video0 state=$TMPDIR/st
INFO tailvision::supervisor: no status LED found
INFO tailvision: shutting down
```

The `--led` target was an empty directory, hence "no status LED found". No hotspot, Wi-Fi
or status-file line appeared in the log within 10 s, and `status.txt` was not created in that
time; the host has no NetworkManager, so these paths were not exercised.

Validation errors:

```
$ Q -cpu arm1176 -L R_W B --hotspot-password short --no-gadget --no-led --state-dir $TMPDIR/st --bind 127.0.0.1:18083
exit 1
INFO tailvision::board: board = RaspberryPi (model "Raspberry Pi Zero W Rev 1.1", from device tree)
Error: hotspot password must be at least 8 characters

$ Q -cpu arm1176 -L R_W B --camera foo --state-dir $TMPDIR/st --bind 127.0.0.1:18083 --no-gadget --no-led
exit 124      # an unknown --camera value is not rejected; it started with "camera backend=V4l2"
```

Without `--state-dir` the default `/var/lib/tailvision` is used and the run fails as an
unprivileged user: `Error: store the generated access key ... create /var/lib/tailvision: Permission denied`.

## Limits

- qemu user mode with `-cpu arm1176` checks only that the ARMv6 binary starts and behaves on an emulated ARM1176; no timing, memory (Pi Zero has 512 MB), Wi-Fi, camera or USB behaviour is tested.
- Not exercised: NetworkManager and hotspot flow, rpicam-still capture, real LED and gadget paths.
