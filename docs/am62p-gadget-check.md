# Gadget check: tailvision's USB touch + keyboard on the Verdin AM62P

- Date: 2026-12-15, 22:58–23:03 JST (13:58–14:03 UTC)
- Repository commit: `b1dd22d` (main tip when the check ran)
- Rig: camera unit `tailvision-am62p` (Raspberry Pi Zero W, observation only:
  MCP calls and read-only ssh as `pi`) watching the LCD of `verdin-am62p`
  (Toradex Verdin AM62P, ssh as `torizon`). See `docs/pi-board-check.md` for the
  earlier survey of the same rig.

**Outcome in one line:** the gadget does **not** enumerate on the AM62P. The
Pi's gadget is bound and in state `configured` at high speed, so some USB host
has enumerated it, but that host is not the AM62P. The AM62P's only USB host
port shows nothing but its onboard hub, and its OTG controller reads
`not attached`. So **no tap, swipe, press_key or type_text call was sent**.
The AM62P could not have seen them, and keys such as `enter`, `ctrl+c` or
`alt+tab` would have gone to an unidentified host. Everything that could be
done without sending input was done: version and hash before and after,
gadget descriptors from the Pi side, the AM62P baseline and input devices, two
reference screenshots, and expected values for the planned calls. Nothing was
changed on either device.

## 1. Pi binary (before and after)

| Item | Start (22:58:47 JST) | End (23:01:37 JST) |
|---|---|---|
| `tailvision --version` | `tailvision 0.1.0` | (same binary, see sha256) |
| `/usr/local/bin/tailvision` | 5 377 608 bytes, mtime Oct 18 01:59 | unchanged |
| sha256 | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` |
| `systemctl show tailvision` | `MainPID=704`, `NRestarts=0`, `ActiveEnterTimestamp=Thu 2026-10-29 09:58:10 JST` | `MainPID=704`, `NRestarts=0`, `ActiveEnterTimestamp=Thu 2026-10-29 09:58:10 JST` |
| UDC `20980000.usb` state | `configured` (`current_speed: high-speed`, `function: tailvision`) | `configured` |

This is the same old 2026-10-18 build that `docs/pi-board-check.md` found. Its
MCP tool schemas (read through the MCP server's tool listing) match `main` for
the four input tools: `tap {x, y, frame_coords?, hold_ms?}`,
`swipe {x1, y1, x2, y2, frame_coords?, duration_ms?}`, `type_text {text}` and
`press_key {key, modifiers?}`.

## 2. Gadget as configured on the Pi (configfs, read as `pi`)

| Item | Value |
|---|---|
| Gadget | `/sys/kernel/config/usb_gadget/tailvision`, `UDC=20980000.usb` |
| VID:PID, bcdDevice, bcdUSB | `0x1d6b:0x0104`, `0x0100`, `0x0200` |
| Strings | manufacturer `Signal Slot Inc.`, product `tailvision`, serial `tailvision-am62p` |
| Config `c.1` | `touch + keyboard`, MaxPower 500, links `hid.keyboard`, `hid.touch` (no ecm/acm) |
| `hid.touch` | protocol 0, subclass 0, report_length 5, dev 239:0 → `/dev/hidg0` |
| `hid.keyboard` | protocol 1, subclass 1, report_length 8, dev 239:1 → `/dev/hidg1` |

Touch report descriptor (45 bytes) on the Pi:

```
05 0d 09 04 a1 01 09 22 a1 02 09 42 15 00 25 01
75 01 95 01 81 02 95 07 81 03 05 01 09 30 26 ff
7f 75 10 95 01 81 02 09 31 81 02 c0 c0
```

Keyboard report descriptor (63 bytes) on the Pi:

```
05 01 09 06 a1 01 05 07 19 e0 29 e7 15 00 25 01
75 01 95 08 81 02 95 01 75 08 81 03 95 05 75 01
05 08 19 01 29 05 91 02 95 01 75 03 91 03 95 06
75 08 15 00 25 65 05 07 19 00 29 65 81 00 c0
```

Both are byte-for-byte equal to `TOUCH_REPORT_DESC` and `KEYBOARD_REPORT_DESC`
in `src/gadget.rs` at `b1dd22d`. The touch descriptor is the tip-switch-only
version without "In Range", so a host would see a touchscreen, not a touchpad.
X/Y use logical 0..32767. The descriptor sets no Physical Min/Max, so the host
reports no resolution.

## 3. AM62P baseline (what has to be restored)

| Item | Value |
|---|---|
| Kernel | `Linux verdin-am62p-08641335 6.6.138-7.6.1 #1-Torizon SMP PREEMPT Fri May 8 07:27:41 UTC 2026 aarch64` |
| OS | `Torizon OS 7.6.1+build.38 (scarthgap)`, variant Docker |
| Uptime at start | 2 min (booted ~13:56 UTC, just before the lease; not by this check) |
| Display stack | **No compositor** (no weston/wayland process). The demo draws straight to KMS. |
| Demo | Docker container `slint-fx-demo`, image `slint-fx-am62p:test`, entrypoint `/app/shader-effects` (PID 1237, under containerd-shim PID 1215), restart policy `unless-stopped`, not privileged, devices `/dev/dri` + `/dev/input`, bind `/home/torizon/slint-fx:/app:ro`, `SLINT_BACKEND=linuxkms-femtovg-wgpu` |
| Other containers | `tailscale` (`tailscale/tailscale`, containerboot + tailscaled) |
| Output | `card0-LVDS-1` connected, enabled, mode `1024x600`; `/dev/fb0` virtual size 1024,600, rotate 0 |
| Running services | avahi-daemon, bluetooth, containerd, dbus, docker, getty@tty1, ModemManager, NetworkManager, serial-getty@ttyS2, systemd-{journald,logind,networkd,resolved,timesyncd,udevd,userdbd}, udisks2, user@1000, usermount, wpa_supplicant (plus the sshd per-connection unit of this session) |
| Screen | Slint "Shader Effects" demo: a 3x2 grid of cards (Ripple, Glow, Pixelate, …) with an "Intensity" slider bar at the bottom |

Reference screenshot, start (`take_screenshot region=[1300,950,4050,2592]`):
`screen 2394x1784 from a 4608x2592 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(1547,1270) TR=(3620,960) BR=(3873,2726) BL=(1505,2377); fills 27% of the frame`.
It shows the whole demo, but see §8: the quad includes the top bezel and the
FPC strip above the panel, and its BR corner lies below the frame.

## 4. Input devices on the AM62P

`/proc/bus/input/devices` lists exactly three devices, none of them tailvision's:

| Node | Name | Bus | Notes |
|---|---|---|---|
| event0 | `gpio-keys` | 0x19 (host) | one key |
| event1 | `tps65219-pwrbutton` | 0x18 (I2C) | power button |
| event2 | `ilitek_ts` | 0x18 (I2C), `platform-20010000.i2c` | the panel's own touchscreen, `INPUT_PROP_DIRECT` |

`evtest` 1.36 is installed. `evtest /dev/input/event2` (the panel's own
touch, for comparison) reports BTN_TOUCH, ABS_X 0..1023, ABS_Y 0..599,
ABS_MT_SLOT 0..9, ABS_MT_POSITION_X 0..1023, ABS_MT_POSITION_Y 0..599 and
ABS_MT_TRACKING_ID 0..65535, all without resolution. `libinput` and
`evemu-describe` are not installed.

USB on the AM62P:

- `lsusb`: `1d6b:0002` root hub, `0424:2744` Microchip USB2744 hub, `0424:2740`
  hub controller. Nothing else.
- `lsusb -t`: the hub sits on xhci-hcd at `31100000.usb` (USB1, host). Hub ports
  1–3 are `not attached`, port 4 is the internal hub controller.
- USB0 (`31000000.usb`, dual-role with a Type-C connector) is a UDC in
  peripheral role: `/sys/class/udc/31000000.usb/state` = `not attached`.
- `dmesg` (via `sudo -n`, read-only): enumeration of the hub and hub
  controller only. No HID device, no `1d6b:0104`, no disconnect.

So there was no tailvision device to record with evtest. The `1d6b:0104`
descriptors, the HID report descriptor (usbhid-dump, `/sys/kernel/debug/hid`)
and the ABS ranges of the gadget's touch device could only be read on the Pi
side (§2).

### Where the Pi is plugged in

The Pi's UDC is `configured` at high speed. The Pi's kernel log shows
enumerations at address 5 and then address 11 (full-speed resets, then
high-speed: a host that resets the bus twice, as a PC BIOS and then the OS
do). The last one is timestamped "Mon Dec 14 17:27" (dmesg -T wall time,
which drifts). The AM62P rebooted at ~13:56 UTC on Dec 15, and the Pi logged
no reset or re-enumeration at that time. So the Pi's cable goes to another
USB host, not to either of the AM62P's ports. `capture_debug` (raw frame
below) shows the AM62P LCD at the lower right and several other boards and
cables. The Pi's own USB cable is not visible, so the host could not be
identified from the camera. Asking the farm (`ask_farm`) gave no record of
where the cable goes.

## 5. Calls: requested, expected, received

None of these were sent. "Expected" is computed from `src/touch.rs`
(`screenshot_to_screen` → u = x/W, v = y/H; `to_digitizer` →
round(u·32767)), with W x H = 2394 x 1784 from the start screenshot, and from
`src/gadget.rs` (`ascii_to_usage`, `key_name_to_usage`). The pixel column
assumes a host that scales the 0..32767 axis onto the 1024x600 LVDS output.
It is ready for the next run.

### Taps (planned)

| Request (screenshot px) | Expected digitizer | Expected AM62P px (1024x600) | Received | Error px |
|---|---|---|---|---|
| TL (2, 2) | (27, 37) | (0.8, 0.7) | not run | – |
| TR (2392, 2) | (32740, 37) | (1023.2, 0.7) | not run | – |
| BR (2392, 1782) | (32740, 32730) | (1023.2, 599.3) | not run | – |
| BL (2, 1782) | (27, 32730) | (0.8, 599.3) | not run | – |
| centre (1197, 892) | (16384, 16384) | (512.0, 300.0) | not run | – |
| 5x5 grid, x at 10/30/50/70/90 % = 239.4, 718.2, 1197, 1675.8, 2154.6 | X = 3277, 9830, 16384, 22937, 29490 | x = 102.4, 307.2, 512.0, 716.8, 921.6 | not run | – |
| (same grid) y at 10/30/50/70/90 % = 178.4, 535.2, 892, 1248.8, 1605.6 | Y = 3277, 9830, 16384, 22937, 29490 | y = 60, 180, 300, 420, 540 | not run | – |

### Swipes (planned)

| Request | Expected stream (from `Gadget::swipe`) | Received |
|---|---|---|
| horizontal (239,892)→(2155,892), 500 ms | down at (3277,16384); steps = clamp(500/16, 4, 120) = 31 moves; 30 ms pause; up at (29490,16384) | not run |
| vertical (1197,178)→(1197,1606), 500 ms | 31 moves, X fixed 16384, Y 3277→29490 | not run |
| diagonal (239,178)→(2155,1606), 1000 ms | 62 moves | not run |

### press_key (planned)

| Key / modifiers | Expected HID usage, modifier byte | Expected evdev | Received |
|---|---|---|---|
| enter, tab, escape, backspace, space | 0x28, 0x2B, 0x29, 0x2A, 0x2C; 0x00 | KEY_ENTER, KEY_TAB, KEY_ESC, KEY_BACKSPACE, KEY_SPACE | not run |
| up, down, left, right | 0x52, 0x51, 0x50, 0x4F | KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT | not run |
| f1, f5, f12 | 0x3A, 0x3E, 0x45 | KEY_F1, KEY_F5, KEY_F12 | not run |
| a, z, 0, 9 | 0x04, 0x1D, 0x27, 0x26 | KEY_A, KEY_Z, KEY_0, KEY_9 | not run |
| c + ctrl, a + shift, tab + alt | 0x06/0x01, 0x04/0x02, 0x2B/0x04 | LEFTCTRL+C, LEFTSHIFT+A, LEFTALT+TAB | not run |
| home, end, pageup, pagedown, delete, insert | 0x4A, 0x4D, 0x4B, 0x4E, 0x4C, 0x49 | KEY_HOME, KEY_END, KEY_PAGEUP, KEY_PAGEDOWN, KEY_DELETE, KEY_INSERT | not run |

### type_text (planned)

| Text | Expected | Received |
|---|---|---|
| ``Hello, World! 0123456789 ~`!@#$%^&*()_+-=[]{}\|;':",./<>?`` | every character mapped (shifted where needed), reply `typed 56 of 56 characters` | not run |
| `"a\tb\nc"` | a, TAB, b, ENTER, c; `typed 5 of 5` | not run |
| `héllo` | `é` skipped: `typed 4 of 5` | not run |
| `日本語` | all skipped: `typed 0 of 3` | not run |
| `emoji 😀` | emoji skipped: `typed 6 of 7` | not run |

## 6. Mapping error

**Not measured.** No event reached the AM62P, so there are no received
coordinates to compare.

## 7. Run / not run

| Step | Status | Reason |
|---|---|---|
| Pi version, sha256, MainPID, UDC state, start and end | run | – |
| Pi gadget descriptors (configfs) | run | read-only as `pi` |
| AM62P baseline (uname, OS, ps, services, docker, KMS mode) | run | – |
| Reference take_screenshot (region) start and end | run | – |
| capture_debug of the rig | run | to look for the Pi's cable (not visible) |
| Find tailvision HID on the AM62P | run, **not found** | gadget not enumerated by the AM62P |
| evtest of the tailvision touch/keyboard | **not run** | no such device; `ilitek_ts` recorded for comparison |
| `lsusb -v` / usbhid-dump of `1d6b:0104` | **not run** | device absent on the AM62P bus |
| taps (corners, centre, 5x5) | **not run** | input would go to an unidentified host, not the AM62P |
| swipes | **not run** | same |
| press_key set | **not run** | same; keys such as `enter`, `ctrl+c`, `alt+tab` could act on that host |
| type_text ASCII / non-ASCII | **not run** | same |
| Fiducial / grid image on the AM62P (step 5) | **not run** | without the gadget it would measure nothing; the screen was left untouched |
| Re-plugging the Pi's USB cable into the AM62P | **not run** | needs a person at the rig; not possible over ssh/MCP |

## 8. Observation for the screen plans (not a gadget fault)

The `region=[1300,950,4050,2592]` screenshot is 2394x1784 (aspect 1.34),
while the panel is 1024x600 (1.71). The image shows the dark top bezel and
the FPC/cable strip above the panel in roughly its top tenth, and the bottom
row of the demo is cut off. BR=(3873,2726) is below the 2592-px frame, as in
the earlier survey. So once the cable is fixed, taps through this
region will land off target vertically even with a correct gadget. A
take_screenshot y of 10 % maps to digitizer 10 % (panel y ≈ 60), where the
image shows about the panel's top edge. Pinning the corners (`manual_corners`
read from capture_debug) before the tap run would separate the gadget's
error from the detection's. This belongs to the screen-detection plans
(#472/#493), not #520. It is recorded here for the next run.

Also: `capture_debug` replaces the cached geometry that taps use (its reply
picked a 5 % quad, "Pixelate"-card "screen 2"). So a take_screenshot must
come after any capture_debug and before the next tap. This is documented
behaviour ("tap coordinates are pixels of the LAST take_screenshot"), noted
only as a procedure step.

## 9. Restore proof

Nothing on the AM62P's display was changed, no container was stopped, and
no file was written on it. `evtest` ran for 2 s and was ended.

- Process list at 14:01:41 UTC, compared with the baseline at 13:58:53 UTC:
  the same processes with the same PIDs: init 1, journald 381, userdbd 417,
  udevd 428, resolved 489, timesyncd 490, ModemManager 501, dbus 502,
  logind 507, udisksd 511, networkd 516, NetworkManager 539, avahi 555,
  usermount 589, containerd 616, wpa_supplicant 680, bluetoothd 685,
  dockerd 696, tailscale shim 859 / containerboot 910 / tailscaled 944, agetty
  1077/1078, demo shim 1215, **`/app/shader-effects` 1237**. The only
  differences are the transient `systemd-userwork` workers (PIDs 484–493 →
  1445–1447) and this session's sshd/ps. No `evtest` remained.
- `docker ps`: `slint-fx-demo slint-fx-am62p:test Up 4 minutes`,
  `tailscale … Up 4 minutes` (same containers, not restarted).
- `lsusb`, `/dev/input` (event0–2), UDC `31000000.usb` `not attached`: unchanged.
- Final `take_screenshot region=[1300,950,4050,2592] output_width=1000`:
  `screen 1000x765 …; corners (Auto) TL=(1601,1262) TR=(3619,962) BR=(3869,2723) BL=(1568,2384); fills 26%`.
  It shows the same Shader Effects screen: the same six cards, the Intensity slider at
  the same position and the Glow card highlighted. Only the animation phase differs. The
  corners are within ~55 px of the start shot's (auto detection jitter).
- Pi: sha256 and MainPID 704 equal before and after (§1). Nothing was written
  on the Pi.

## Handoffs

**No fault found in src/gadget.rs or src/touch.rs.** The gadget could not be
exercised, so nothing was observed to fail. What could be compared matched
`main` (`b1dd22d`): the configfs layout, VID:PID, report lengths and both
report descriptors on the Pi are byte-identical to `src/gadget.rs`, and the
old binary's input tool schemas match `main`. No handoff to #520 is raised. Its
owners should not read this as a hardware pass of tap/swipe/keys.

To finish this check (for whoever schedules the rerun):

1. **Rig (a person):** plug the Pi Zero W's USB data port into a **host** port
   of the Verdin AM62P carrier (USB1 via the USB2744 hub; not the Type-C OTG
   port, which is in peripheral role). Success looks like `lsusb` showing
   `1d6b:0104` and `/proc/bus/input/devices` gaining two `tailvision` entries.
   Also find out which host the Pi is plugged into now. It enumerated the
   gadget as a keyboard, and the check must never type into it.
2. **Screen plans (#472/#493):** the region screenshot includes bezel and cable
   (§8). Pin `manual_corners` for the tap run, or fix the detection first.
3. Then rerun §5 as planned. The expected-value tables are ready.

## Raw frame (capture_debug, 14:00 UTC)

`screen 4608x2592 … corners (Auto) TL=(2754,1475) TR=(3683,1421) BR=(3785,2146) BL=(2794,2094); fills 5% of the frame …; 2 screens in view`.
Screen "1" outlines the glare-covered left part of the LCD, and screen "2"
(green, the default pick) is the Pixelate card. The whole LCD is not one
candidate. This is the instability already reported in `docs/pi-board-check.md`.

## Re-check 2026-12-20 (20:02 UTC): still not enumerated

- Date: 2026-12-20, 20:02–20:06 UTC (2026-12-21 05:02–05:06 JST)
- Repository commit: `5640897` (main tip when the re-check ran)
- Leases: `verdin-am62p` (exclusive ssh as `torizon`) and `tailvision-am62p`
  (MCP and HTTP only; no ssh, no install, no restart, no sudo on the Pi)

**Verdict: the gadget still does not enumerate on the AM62P.** `lsusb` shows
only the root hub and the onboard USB2744 hub, `/proc/bus/input/devices`
lists the same three non-tailvision devices as on 2026-12-15, and the OTG
UDC is still `not attached`. As this item requires, nothing was done to work
around it: **no tap, swipe, press_key or type_text call was sent**, no grid
image was shown, and nothing on the AM62P or the Pi was changed. §5–§7 stay
as they are ("not run", mapping error **not measured**).

### Commands on the AM62P and their output

`date -u; uname -a; uptime`:

```
Sun Dec 20 20:02:00 UTC 2026
Linux verdin-am62p-08641335 6.6.138-7.6.1 #1-Torizon SMP PREEMPT Fri May  8 07:27:41 UTC 2026 aarch64 GNU/Linux
 20:02:06 up  1:06,  1 user,  load average: 1.55, 1.28, 1.21
```

`lsusb`:

```
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 001 Device 002: ID 0424:2744 Microchip Technology, Inc. (formerly SMSC) Hub
Bus 001 Device 003: ID 0424:2740 Microchip Technology, Inc. (formerly SMSC) Hub Controller
```

`lsusb -t`:

```
/:  Bus 001.Port 001: Dev 001, Class=root_hub, Driver=xhci-hcd/1p, 480M
    |__ Port 001: Dev 002, If 0, Class=Hub, Driver=hub/4p, 480M
        |__ Port 004: Dev 003, If 0, Class=Vendor Specific Class, Driver=[none], 480M
```

`cat /proc/bus/input/devices`:

```
I: Bus=0019 Vendor=0001 Product=0001 Version=0100
N: Name="gpio-keys"
P: Phys=gpio-keys/input0
S: Sysfs=/devices/platform/gpio-keys/input/input0
U: Uniq=
H: Handlers=kbd event0 
B: PROP=0
B: EV=3
B: KEY=8000 0 0

I: Bus=0018 Vendor=0000 Product=0000 Version=0000
N: Name="tps65219-pwrbutton"
P: Phys=tps65219-pwrbutton/input0
S: Sysfs=/devices/platform/bus@f0000/bus@f0000:bus@b00000/2b200000.i2c/i2c-0/0-0030/tps65219-pwrbutton.2.auto/input/input1
U: Uniq=
H: Handlers=kbd event1 
B: PROP=0
B: EV=3
B: KEY=10000000000000 0

I: Bus=0018 Vendor=0000 Product=0000 Version=0000
N: Name="ilitek_ts"
P: Phys=
S: Sysfs=/devices/platform/bus@f0000/20010000.i2c/i2c-2/2-0041/input/input2
U: Uniq=
H: Handlers=event2 
B: PROP=2
B: EV=b
B: KEY=400 0 0 0 0 0
B: ABS=260800000000003
```

`ls -l /dev/input/by-id /dev/input/by-path; ls /dev/input` (mode/owner/date columns trimmed):

```
ls: cannot access '/dev/input/by-id': No such file or directory
/dev/input/by-path:
platform-20010000.i2c-event -> ../event2
platform-2b200000.i2c-platform-tps65219-pwrbutton.2.auto-event -> ../event1
platform-gpio-keys-event -> ../event0
---
by-path  event0  event1  event2
```

No `by-id` directory at all: no USB input device exists.

`cat /sys/class/udc/*/state /sys/class/udc/*/current_speed` (the Type-C
OTG port, peripheral role):

```
/sys/class/udc/31000000.usb/state: not attached
/sys/class/udc/31000000.usb/current_speed: UNKNOWN
```

`dmesg | grep -i -E 'hid|usb'` (dmesg was readable as `torizon` this time;
1022 lines since boot): only the bus, the USB2744 hub (`usb 1-1`,
`0424:2744`) and its hub controller (`usb 1-1.4`, `0424:2740`) at 10.3–11.9 s,
plus the `usbhid` / `hid` driver registration. Last lines of the filtered
output:

```
[   10.599751] usb 1-1: new high-speed USB device number 2 using xhci-hcd
[   10.780850] usb 1-1: New USB device found, idVendor=0424, idProduct=2744, bcdDevice= 2.21
[   10.838531] hub 1-1:1.0: USB hub found
[   11.789623] usb 1-1.4: new high-speed USB device number 3 using xhci-hcd
[   11.925869] usb 1-1.4: New USB device found, idVendor=0424, idProduct=2740, bcdDevice= 2.00
[   11.925935] usb 1-1.4: Manufacturer: Microchip Tech
```

`dmesg | grep -i -E 'disconnect|1d6b:0104|tailvision|0104'`: no match. In
66 minutes of uptime no USB device was plugged in or removed.

`docker ps`: `slint-fx-demo slint-fx-am62p:test Up About an hour`,
`tailscale tailscale/tailscale Up About an hour` (the baseline of §3; it was
only read, not touched).

### Where the gadget is attached now (Pi side, HTTP/MCP only)

- `http://tailvision-am62p/…` does not resolve from the machine that ran this
  re-check (curl `HTTP 000`); the tailnet name
  `http://tailvision-am62p.example-tailnet.ts.net/api/state` answers `200`.
- `/api/state` (access key left out here): `"gadget":true`, tailscale
  `Running`, Wi-Fi `connected`, camera `CSI module via libcamera (4608x2592 …)`.
  `gadget: true` only says that tailvision opened `/dev/hidg0` and
  `/dev/hidg1` (`app.gadget.is_some()` in `src/web.rs`). The HTTP API does not
  report the UDC state or which host enumerated it, and reading
  `/sys/class/udc/20980000.usb/state` would need ssh to the Pi, which this
  item does not use. The last reading (§1, 2026-12-15) was `configured` at
  high speed.
- The evidence is the same as on 2026-12-15: the Pi's gadget is up, but the
  AM62P has no USB device on its host port and nothing on its OTG port, so
  the Pi's USB cable goes to some other host, or nowhere. That host would
  receive every key sent, so no input was sent.
- `take_screenshot region=[1300,950,4050,2592] output_width=1000` (20:05 UTC):
  `screen 1000x773 …; corners (Auto) TL=(1822,1035) TR=(3397,1119) BR=(3269,2381) BL=(1675,1998); fills 15% of the frame`.
  It shows the Slint Shader Effects demo (Glow, Pixelate, CRT, Magnifier
  cards and the Intensity slider), so the display is the same demo as in §3.
  The detected quad covers only part of the panel this time (§8 still
  applies).

### Run / not run on this re-check

| Step | Status |
|---|---|
| `lsusb`, `lsusb -t`, `/proc/bus/input/devices`, `/dev/input`, UDC state, `dmesg` on the AM62P | run (read-only) |
| `/api/state` and one `take_screenshot` on the Pi | run (read-only) |
| evtest / HID descriptors / ABS ranges of a tailvision device | **not run**: no such device |
| taps, swipes, press_key, type_text | **not run**: the gadget is not on the AM62P |
| grid image, display change, restore | **not run**: nothing was changed, so there is nothing to restore; `docker ps` shows the demo and tailscale containers still up |

**Still no fault found in src/gadget.rs or src/touch.rs**, and no handoff to
#520: the gadget was not exercised. What unblocks the check is the same rig
step as in "Handoffs" step 1: a person has to plug the Pi Zero W's USB data
port into a host port of the AM62P carrier (USB1 via the USB2744 hub) and
find out which host it is plugged into now.
