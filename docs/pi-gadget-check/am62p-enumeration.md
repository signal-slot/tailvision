# AM62P enumeration of the tailvision USB gadget — read-only survey

- Date: 2026-12-17, 01:59–02:05 UTC (board clock is UTC)
- Done by: connected plan #534, item `am62p-enum`, over ssh as `torizon`
- Board: `verdin-am62p`, Torizon OS 7.6.1, kernel `6.6.138-7.6.1` aarch64
- Gadget under survey: the HID gadget of the Pi Zero W unit `tailvision-am62p`,
  served by the **installed Oct-18 tailvision binary
  (`fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`, see
  `docs/pi-board-check.md` §1) — not the main tip `b1dd22d`**. This survey made
  no contact with the Pi (no ssh, no lease, no MCP call): everything below is
  what the AM62P side shows, plus expectations decoded from the source of the
  Oct-18 binary where the device was not observable.

## Headline finding: the gadget was NOT on the bus during this survey

The board booted at **01:57:26 UTC** (about 2 minutes before the first ssh;
the journal is volatile and holds only this boot, so the cause of the reboot is
not recorded on the board). Across three polls (01:59, 02:01, 02:03 UTC):

- `lsusb` shows only the xHCI root hub and the two internal Microchip hub
  devices. There is **no `1d6b:0104`** (the VID/PID the tailvision gadget uses)
  and no device with a `tailvision` string.
- `/sys/bus/hid/devices/` is **empty** — no HID device of any kind bound.
- `/proc/bus/input/devices` lists only the three built-in devices (§c below);
  no USB keyboard and no USB touchscreen.
- The kernel log for this boot contains **zero** USB connect or disconnect
  events besides the internal hubs at boot time (`dmesg | grep -cE
  "new (low|full|high|-super)-speed|disconnect"` → 2, both being the boot-time
  "new high-speed" lines of devices 002 and 003).

Context: on 2026-12-13 (`docs/pi-board-check.md` §1) the same gadget was
present on the Pi side with UDC state `configured`, which means a host was
attached and had enumerated it. That host was the AM62P. Something changed
since: the Pi is likely unpowered, the USB cable is unplugged, or the Pi's
tailvision service is not running / its gadget is not bound to the UDC. The
AM62P's own USB device port is idle (`/sys/class/udc/31000000.usb/state` →
`not attached`), so a device-to-device misplug on that port is ruled out; the
Pi would have to sit on the xHCI host side (§b). This cannot be confirmed or
fixed from the AM62P side alone, and the Pi may not be touched in this item.

**Consequence for `gadget-run`:** it must first get the gadget re-attached and
verify `lsusb` shows `1d6b:0104` before anything else. Sections (b)–(e) below
record the absence, and give the code-derived expectations to check against
once the device is back.

---

## (a) Login, identity, sudo

```
$ uname -a
Linux verdin-am62p-08641335 6.6.138-7.6.1 #1-Torizon SMP PREEMPT Fri May  8 07:27:41 UTC 2026 aarch64 GNU/Linux
$ whoami
torizon
$ id
uid=1000(torizon) gid=1000(torizon) groups=1000(torizon),4(adm),20(dialout),27(sudo),29(audio),44(video),46(plugdev),49(gpio),51(i2cdev),52(spidev),54(pwm),100(users),101(input),990(docker)
$ sudo -n true && echo SUDO_NOPASS_OK
SUDO_NOPASS_OK
```

`torizon` is in group **`input` (101)** — that is what allows reading
`/dev/input/event*` without root (§f) — in group `sudo` with a **working
NOPASSWD rule** (unlike the `pi` account on the Pi), and in group `docker`
(read access to the demo container's definition, §g).

## (b) USB enumeration

```
$ lsusb
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 001 Device 002: ID 0424:2744 Microchip Technology, Inc. (formerly SMSC) Hub
Bus 001 Device 003: ID 0424:2740 Microchip Technology, Inc. (formerly SMSC) Hub Controller

$ lsusb -t
/:  Bus 001.Port 001: Dev 001, Class=root_hub, Driver=xhci-hcd/1p, 480M
    |__ Port 001: Dev 002, If 0, Class=Hub, Driver=hub/4p, 480M
        |__ Port 004: Dev 003, If 0, Class=Vendor Specific Class, Driver=[none], 480M

$ ls /sys/bus/usb/devices/
1-0:1.0  1-1  1-1.4  1-1.4:1.0  1-1:1.0  usb1
```

Topology facts: one xHCI controller (`xhci-hcd.4.auto`), its USB2 root hub has
a single port ("USB3 root hub has no ports" in dmesg), leading to the internal
4-port SMSC hub `0424:2744` (`maxchild` 4). Hub port 4 carries the internal
`0424:2740` "Hub Controller"; **hub ports 1–3 are empty**. Any external device
(the Pi) would appear as `1-1.N` on that hub.

Boot-time kernel log (the only USB lines of this boot):

```
[   10.086] usb usb1: New USB device found, idVendor=1d6b, idProduct=0002  (root hub)
[   10.419] usb 1-1: new high-speed USB device number 2 using xhci-hcd
[   10.610] usb 1-1: New USB device found, idVendor=0424, idProduct=2744, Product: USB2744
[   11.569] usb 1-1.4: new high-speed USB device number 3 using xhci-hcd
[   11.711] usb 1-1.4: New USB device found, idVendor=0424, idProduct=2740, Product: Hub Controller
```

The host-side drivers the gadget needs are all registered at boot:
`usbhid: USB HID core driver`, `hid: raw HID events driver (C) Jiri Kosina`.

`lsusb -v` for the gadget is **not applicable** — there is no gadget device to
inspect. Note for later: `/dev/bus/usb/001/*` is `root:root 0664`, and plain
`lsusb -v` as `torizon` prints "Couldn't open device, some information will be
missing"; use `sudo lsusb -v -s 001:00N`, or read the world-readable sysfs
files instead:
`/sys/bus/usb/devices/1-1.N/{idVendor,idProduct,manufacturer,product,serial,bcdDevice,descriptors}`.
Expected identity when present (from the Oct-18 `src/gadget.rs`, same at main):
`idVendor 0x1d6b`, `idProduct 0x0104`, product string `tailvision`
(`PRODUCT_NAME` in `src/main.rs`), serial = the Pi's hostname, two HID
interfaces (`hid.keyboard`, `hid.touch`).

## (c) /proc/bus/input/devices

Complete dump at survey time — three devices, all built-in, **no gadget**:

```
I: Bus=0019 Vendor=0001 Product=0001 Version=0100
N: Name="gpio-keys"
P: Phys=gpio-keys/input0
S: Sysfs=/devices/platform/gpio-keys/input/input0
H: Handlers=kbd event0
B: EV=3
B: KEY=8000 0 0

I: Bus=0018 Vendor=0000 Product=0000 Version=0000
N: Name="tps65219-pwrbutton"
P: Phys=tps65219-pwrbutton/input0
S: Sysfs=/devices/platform/.../tps65219-pwrbutton.2.auto/input/input1
H: Handlers=kbd event1
B: EV=3
B: KEY=10000000000000 0

I: Bus=0018 Vendor=0000 Product=0000 Version=0000
N: Name="ilitek_ts"
P: Phys=
S: Sysfs=/devices/platform/bus@f0000/20010000.i2c/i2c-2/2-0041/input/input2
H: Handlers=event2
B: PROP=2
B: EV=b
B: KEY=400 0 0 0 0 0
B: ABS=260800000000003
```

- `event0` = gpio-keys (kernel buttons), `event1` = power button,
  `event2` = the board's **own I2C touchscreen** `ilitek_ts` (not USB).
- When the gadget enumerates, udev (running, PID 428) will add two new nodes
  (likely `event3`/`event4`, order depends on interface enumeration) whose
  entries read `I: Bus=0003 Vendor=1d6b Product=0104` and whose Sysfs path
  contains the `1-1.N` devpath. **Identify them by that path, not by number
  or by name.**

## (d) HID report descriptors — decoded from source, because the device is absent

There is nothing under `/sys/bus/hid/devices/*/report_descriptor` to dump
(§headline). The descriptors below are the exact constants the installed
Oct-18 binary wrote into the gadget's `hid.touch` / `hid.keyboard` configfs
functions, taken from `src/gadget.rs` at the two Oct-18 source candidates
`41b510c` and `63de719`. Verified with `git diff`: `src/gadget.rs` and
`src/touch.rs` are identical between the two candidates, and both descriptor
constants (`TOUCH_REPORT_DESC`, `KEYBOARD_REPORT_DESC`) plus `TOUCH_MAX` are
byte-identical to main tip `b1dd22d`. **These are code-derived expectations,
not device observations** — `gadget-run` must dump the live descriptors
(`cat /sys/bus/hid/devices/*1D6B:0104*/report_descriptor | hexdump -C`,
world-readable) and check they match.

### Touch digitizer — `hid.touch`, `TOUCH_REPORT_DESC`, 45 bytes

Hex dump (byte order as in the descriptor):

```
05 0D 09 04 A1 01 09 22 A1 02 09 42 15 00 25 01
75 01 95 01 81 02 95 07 81 03 05 01 09 30 26 FF
7F 75 10 95 01 81 02 09 31 81 02 C0 C0
```

Item-by-item decoding (offsets decimal):

| Off | Bytes | Item | Decoded |
|---|---|---|---|
| 0 | `05 0D` | Usage Page (Digitizers) | page 0x0D |
| 2 | `09 04` | Usage | Touch Screen (0x0004) |
| 4 | `A1 01` | Collection (Application) | top-level digitizer |
| 6 | `09 22` | Usage (Finger) | 0x0022 |
| 8 | `A1 02` | Collection (Logical) | |
| 10 | `09 42` | Usage (Tip Switch) | 0x0042 → evdev BTN_TOUCH |
| 12 | `15 00` | Logical Minimum | 0 (signed byte) |
| 14 | `25 01` | Logical Maximum | 1 |
| 16 | `75 01` | Report Size | 1 bit |
| 18 | `95 01` | Report Count | 1 |
| 20 | `81 02` | Input (Data,Var,Abs) | **tip switch, 1 bit** |
| 22 | `95 07` | Report Count | 7 |
| 24 | `81 03` | Input (Const,Var,Abs) | 7-bit padding |
| 26 | `05 01` | Usage Page (Generic Desktop) | page 0x01 |
| 28 | `09 30` | Usage (X) | 0x0030 → evdev ABS_X |
| 30 | `26 FF 7F` | Logical Maximum | **32767** (0x7FFF, 2-byte signed) |
| 33 | `75 10` | Report Size | 16 bits |
| 35 | `95 01` | Report Count | 1 |
| 37 | `81 02` | Input (Data,Var,Abs) | **X, 16 bits, little-endian** |
| 39 | `09 31` | Usage (Y) | 0x0031 → evdev ABS_Y |
| 41 | `81 02` | Input (Data,Var,Abs) | **Y, 16 bits** (size/count/page inherited) |
| 43 | `C0` | End Collection (Logical) | |
| 44 | `C0` | End Collection (Application) | |

Notes:

- **No Report ID items** → implicit report ID 0; the input report is the bare
  5 bytes `TOUCH_REPORT_LEN`: `[tip|pad byte, X lo, X hi, Y lo, Y hi]`.
  `gadget.rs::touch_report()` writes exactly `&[flags, xl, xh, yl, yh]` with
  `flags = 1` down / `0` up, and X/Y clamped via `.min(TOUCH_MAX)`.
- **Logical range of X and Y: 0..32767 on both axes.** Logical Minimum 0 is
  inherited from the Tip Switch item; Logical Maximum 32767 is set once before
  X and applies to Y as well. There are no Physical Min/Max, no Unit Exponent
  items → on Linux the axes get `absinfo` min 0 / max 32767 with fuzz 0, flat 0,
  resolution 0. This matches the code's expectation (`TOUCH_MAX: u16 = 32767`;
  `src/touch.rs::to_digitizer` maps a screenshot fraction `(u, v)` to
  `(round(u·32767), round(v·32767))`, e.g. `(0.5, 1.0) → (16384, 32767)`).
- Deliberately **no "In Range" usage** (code comment): with only Tip Switch +
  absolute X/Y the device is a touchscreen, not a touchpad; consequently
  **no BTN_TOOL_\* bits are expected**, and this is single-touch only: **no
  ABS_MT_\* events**.
- Tap wire behaviour (Oct-18 `gadget.rs`): `tap(x, y, hold)` sends down-report,
  sleeps `hold`, sends up-report with the *same* x/y. `swipe(from, to,
  duration)` sends down, then `duration/16`-ish steps clamped to 4..120
  (positions rounded to u16, ~16 ms apart), then up.

### Keyboard — `hid.keyboard`, `KEYBOARD_REPORT_DESC`, 63 bytes

Hex dump:

```
05 01 09 06 A1 01 05 07 19 E0 29 E7 15 00 25 01
75 01 95 08 81 02 95 01 75 08 81 03 95 05 75 01
05 08 19 01 29 05 91 02 95 01 75 03 91 03 95 06
75 08 15 00 25 65 05 07 19 00 29 65 81 00 C0
```

Item-by-item decoding:

| Off | Bytes | Item | Decoded |
|---|---|---|---|
| 0 | `05 01` | Usage Page (Generic Desktop) | page 0x01 |
| 2 | `09 06` | Usage (Keyboard) | 0x0006 |
| 4 | `A1 01` | Collection (Application) | |
| 6 | `05 07` | Usage Page (Keyboard/Keypad) | page 0x07 |
| 8 | `19 E0` | Usage Minimum | 0xE0 LeftControl |
| 10 | `29 E7` | Usage Maximum | 0xE7 RightGUI |
| 12 | `15 00` | Logical Minimum | 0 |
| 14 | `25 01` | Logical Maximum | 1 |
| 16 | `75 01` | Report Size | 1 bit |
| 18 | `95 08` | Report Count | 8 |
| 20 | `81 02` | Input (Data,Var,Abs) | **modifier byte**: b0 LCtrl, b1 LShift, b2 LAlt, b3 LGUI, b4 RCtrl, b5 RShift, b6 RAlt, b7 RGUI |
| 22 | `95 01` | Report Count | 1 |
| 24 | `75 08` | Report Size | 8 |
| 26 | `81 03` | Input (Const,Var,Abs) | **reserved byte** (always 0) |
| 28 | `95 05` | Report Count | 5 |
| 30 | `75 01` | Report Size | 1 bit |
| 32 | `05 08` | Usage Page (LEDs) | page 0x08 |
| 34 | `19 01` | Usage Minimum | Num Lock |
| 36 | `29 05` | Usage Maximum | Kana (0x05) |
| 38 | `91 02` | Output (Data,Var,Abs) | 5 LED output bits (host→device; tailvision ignores them) |
| 40 | `95 01` | Report Count | 1 |
| 42 | `75 03` | Report Size | 3 |
| 44 | `91 03` | Output (Const) | 3-bit LED padding |
| 46 | `95 06` | Report Count | 6 |
| 48 | `75 08` | Report Size | 8 |
| 50 | `15 00` | Logical Minimum | 0 |
| 52 | `25 65` | Logical Maximum | 0x65 (101) |
| 54 | `05 07` | Usage Page (Keyboard/Keypad) | page 0x07 |
| 56 | `19 00` | Usage Minimum | 0x00 |
| 58 | `29 65` | Usage Maximum | 0x65 |
| 60 | `81 00` | Input (Data,Array) | **6 keycode bytes** (usage array) |
| 62 | `C0` | End Collection | |

Notes:

- Input report is the classic 8-byte boot-protocol layout
  (`KEYBOARD_REPORT_LEN = 8`): `[modifiers, reserved, KC1..KC6]`, no Report ID.
  The Oct-18 `key()`/`type_text()` send `[mod, 0, code, 0, 0, 0]`;
  `type_text` presses each char for ~12 ms then releases (all-zero report),
  12 ms apart. Modifier bits used by the code: `MOD_CTRL 0x01`, `MOD_SHIFT
  0x02`, `MOD_ALT 0x04`, `MOD_GUI 0x08` — consistent with the descriptor.
- The highest usage the code can emit is F12 = 0x45 (`key_name_to_usage`),
  well inside the 0x00..0x65 array range; uppercase/symbols are Shift +
  base usage (e.g. `'Z'` → mod 0x02 + 0x1D).
- On Linux the modifier range maps to `KEY_LEFTCTRL`(29), `KEY_LEFTSHIFT`(42),
  `KEY_LEFTALT`(56), `KEY_LEFTMETA`(125), `KEY_RIGHTCTRL`(97),
  `KEY_RIGHTSHIFT`(54), `KEY_RIGHTALT`(100), `KEY_RIGHTMETA`(126); keycodes
  map through the standard HID→PC-AT table (`'a'` 0x04 → `KEY_A` 30, Enter
  0x28 → `KEY_ENTER` 28, Esc 0x29 → `KEY_ESC` 1, F12 0x45 → `KEY_F12` 86).

### Which descriptor is which

- `hid.touch` = the **touch digitizer** (Touch Screen collection, Tip Switch +
  ABS X/Y, logical 0..32767).
- `hid.keyboard` = the **keyboard** (8-byte boot-style report).

## (e) evdev capabilities

The gadget's event nodes do not exist at survey time, so there is nothing to
dump for them. Two references instead:

1. **Expected for the gadget's touch node** (from the decoded descriptor +
   hid-core conventions; verify live with `timeout 2 evtest /dev/input/eventN`,
   which prints the capability header without grabbing):
   `EV = SYN|KEY|ABS`; KEY: **BTN_TOUCH (330) only** — no BTN_TOOL_FINGER, no
   other keys; ABS: **ABS_X (0) min 0 max 32767, ABS_Y (1) min 0 max 32767**,
   fuzz/flat/resolution 0; no ABS_MT_*; properties: none expected (the design
   avoids BTN_TOOL_FINGER precisely because the device lacks
   INPUT_PROP_DIRECT). Expected for the keyboard node: `EV = SYN|KEY`, the
   standard PC-AT key bits of §d.
2. **Actual, the board's own I2C touchscreen** `ilitek_ts` on `event2`, for
   contrast (`timeout 2 evtest /dev/input/event2`, evtest 1.36, run as
   `torizon`, non-grabbing — full output):

```
Input driver version is 1.0.1
Input device ID: bus 0x18 vendor 0x0 product 0x0 version 0x0
Input device name: "ilitek_ts"
Supported events:
  Event type 0 (EV_SYN)
  Event type 1 (EV_KEY)
    Event code 330 (BTN_TOUCH)
  Event type 3 (EV_ABS)
    Event code 0 (ABS_X)              Min 0  Max 1023
    Event code 1 (ABS_Y)              Min 0  Max 599
    Event code 47 (ABS_MT_SLOT)       Min 0  Max 9
    Event code 53 (ABS_MT_POSITION_X) Min 0  Max 1023
    Event code 54 (ABS_MT_POSITION_Y) Min 0  Max 599
    Event code 57 (ABS_MT_TRACKING_ID) Min 0  Max 65535
Properties:
  Property type 1 (INPUT_PROP_DIRECT)
Testing ... (interrupt to exit)
```

   `ilitek_ts` is protocol-B multitouch in **native panel coordinates
   (0..1023 × 0..599)** — unrelated to the gadget, but a reminder that any
   consumer may rescale; the gadget's own node must show 0..32767 raw.

## (f) Reading /dev/input without root; available tools

Node permissions and group:

```
$ ls -l /dev/input/
crw-rw---- 1 root input 13, 64 event0
crw-rw---- 1 root input 13, 65 event1
crw-rw---- 1 root input 13, 66 event2
$ ls -l /dev/input/by-path/
platform-20010000.i2c-event -> ../event2
platform-2b200000.i2c-platform-tps65219-pwrbutton.2.auto-event -> ../event1
platform-gpio-keys-event -> ../event0
```

`torizon` is in group `input`, so **the login user can open the event nodes
for reading without sudo**. Verified non-grabbing:

```
$ timeout 1 cat /dev/input/event2 >/dev/null; echo rc=$?
rc=124        # opened fine, blocked on read until the timeout, no events
$ timeout 1 cat /dev/input/event0 >/dev/null; echo rc=$?
rc=124
```

(rc 124 = `timeout` killed a blocked-but-successful `cat`; a permission error
would print "Permission denied" and exit 1.)

Tool inventory (as `torizon`):

| Tool | Present | Notes |
|---|---|---|
| `evtest` | ✓ 1.36 | works as `torizon` without sudo (verified above); prints the full capability header; add `--grab` only if exclusivity is ever wanted (not needed, and would block the demo) |
| `hexdump` | ✓ | use `hexdump -C` — `xxd` is **missing** |
| `od` | ✓ | `od -An -tx1` also fine |
| `python3` | ✓ 3.12.13 | for structured decoding (snippet in Notes) |
| `timeout` | ✓ | |
| `fuser` | ✓ | `sudo fuser -v /dev/input/eventN` to see holders |
| `sudo` | ✓ NOPASSWD | |
| `xxd` | ✗ missing | |
| `libinput` | ✗ missing | (tools and library) |
| `lsof` | ✗ missing | use `fuser` |

`/dev/bus/usb/001/*` is `root:root 0664`, so `lsusb -v` needs `sudo` for the
full output; sysfs descriptors need no sudo.

## (g) What consumes touch input; the panel

```
$ sudo fuser -v /dev/input/event0 /dev/input/event1 /dev/input/event2
                     USER        PID ACCESS COMMAND
/dev/input/event1:   root        505 F.... systemd-logind
```

- **No process holds `event0` or `event2`**: the board's touch input is not
  being read by anything right now (`systemd-logind` only watches the power
  button on `event1`).
- The display workload is the Docker container **`slint-fx-demo`** (image
  `slint-fx-am62p:test`, up 2 minutes at survey time, i.e. started with this
  boot), non-privileged, with `HostConfig.Devices` allowing `/dev/dri` and
  `/dev/input` (rwm) and a bind mount `/home/torizon/slint-fx → /app`. Its
  process `/app/shader-effects` (host PID 1237, ~91 % CPU):
  - holds `/dev/dri/card0` and 11 fds on `/dev/dri/renderD128`;
  - has `libgbm`, `libdrm`, `libwayland-server`, `libwayland-client`,
    `libX11-xcb` loaded → a KMS/GBM renderer with an embedded Wayland server;
  - **opens no `/dev/input` device at all** (fd scan of `/proc/1237/fd`).
- Panel: `/sys/class/drm/card0-LVDS-1/status` → `connected`,
  `/sys/class/drm/card0-LVDS-1/modes` → **`1024x600`**. (`card1` has no
  connector.)

**Implication for `gadget-run`:** since nothing on the AM62P reads input
devices, a tap from the gadget will most likely produce **no visible change on
the LCD** — the camera screenshots will not confirm touches. The authoritative
observation is the raw evdev stream on the AM62P (which is what the plan asks
for anyway). Hot-plugged gadget nodes will appear inside the container's
`/dev/input` (directory bind mount + major-13 device allowance), but the demo
opened no input device at startup and is unlikely to notice a new one.

## Notes for gadget-run

1. **Gadget absent as of 2026-12-17 02:03 UTC.** First step is physical: have
   the farm owner check Pi power and the USB cable at the AM62P (the Pi must go
   to a host port behind the internal hub, i.e. appear as `1-1.N`; the AM62P's
   own OTG port is `not attached`). Verify with `lsusb | grep 1d6b:0104` and
   `sudo dmesg | tail` before doing anything else.
2. **Find the event nodes by path, not by name/number:** snapshot
   `cat /proc/bus/input/devices` before and after connection; the gadget's two
   entries are `Bus=0003 Vendor=1d6b Product=0104` with a Sysfs path containing
   the `1-1.N` devpath; `H: Handlers=` gives the `eventN` (and `kbd` for the
   keyboard). Exact `N: Name=` strings (product-string derived) were not
   observable in this survey — read them live.
3. **Read method that works without root** (verified pattern on this board):
   `timeout 30 evtest /dev/input/eventN` (capability header + live events,
   human-readable), or for machine-readable capture
   `timeout 30 cat /dev/input/eventN | hexdump -C` — **`xxd` does not exist,
   use `hexdump -C`**. `input_event` on this 64-bit kernel is **24 bytes**
   (`struct input_event`: sec s64, usec s64, type u16, code u16, value s32).
   Python decoder, run as `timeout 60 python3 -I decode.py /dev/input/eventN`:

   ```python
   import struct, sys
   f = open(sys.argv[1], "rb")
   while True:
       b = f.read(24)
       if len(b) < 24:
           break
       sec, usec, typ, code, val = struct.unpack("<qQHHI", b)
       print(f"{sec}.{usec:06d} type={typ} code={code} value={val}")
   ```

   (`sudo` is NOPASSWD here if anything ever needs it, e.g. `sudo lsusb -v`.)
4. **Expected values to check against** (code-derived, Oct-18 binary; the
   descriptors are identical at main `b1dd22d`): touch node ABS_X/ABS_Y
   **0..32767** (if the live range differs, that is a finding), **BTN_TOUCH
   present**, **no BTN_TOOL_\***, **no ABS_MT_\***, fuzz/flat/resolution 0;
   keyboard node with modifier keys 29/42/56/125/97/54/100/126 and PC-AT
   keycodes. One 5-byte HID report per touch state change: down = tip bit 1,
   up = tip bit 0 with the same X/Y (tap), or intermediate moves ~16 ms apart
   (swipe, 4..120 steps, positions rounded). Keyboard: 8-byte reports,
   `[mod, 0, kc1..kc6]`; `type_text` = press 12 ms + release 12 ms per char,
   so expect paired KEY down/up events with the Shift bit set for
   uppercase/symbols.
5. **Do not expect the LCD to react** (§g) — record evdev values as ground
   truth; camera before/after screenshots will show an unchanged demo.
6. If the touch node shows BTN_TOOL_FINGER or an ABS_MT_* set, or an ABS range
   other than 0..32767, or is missing BTN_TOUCH, dump the live report
   descriptor (`cat /sys/bus/hid/devices/*report_descriptor | hexdump -C`) and
   compare byte-for-byte with §d — a mismatch means the Pi is running a
   different binary than assumed.
7. Long-press is not a separate primitive in the Oct-18 code: it is
   `tap(x, y, hold)` with a long `hold` (down, sleep, up).

## Method / reproduction

All commands were run over `ssh torizon@verdin-am62p` between 01:59 and
02:05 UTC and are read-only (`uname`, `id`, `sudo -n true`, `lsusb`,
`lsusb -t`, `ls` of sysfs dirs, `cat` of sysfs/proc files, `dmesg`,
`journalctl --list-boots`, `fuser`, `ps`, `docker ps`/`docker inspect`,
`evtest` with `timeout`, `timeout 1 cat` of event nodes). Nothing was
installed, loaded, written, stopped or restarted; no grab was started; the
demo UI was not touched; the Pi was not contacted. Source-side checks used
`git show`/`git diff` on commits `41b510c`, `63de719` and `b1dd22d` in the
connected clone.

## Caveats

- The gadget is served by the installed **Oct-18** tailvision binary
  (`fdc5edf6…`), **not** main tip `b1dd22d`. The two HID descriptor constants
  and `TOUCH_MAX` were verified identical between those versions, but other
  behaviour (timing, key tables) may differ; the code review item (#520 owner)
  covers that.
- Sections (d) and the expectations in (e)/(f) are **derived from source, not
  observed from the device**, because the gadget was not enumerated during
  this survey. They must be re-verified live once the device is back.
- The board rebooted at 01:57:26 UTC for a cause not recorded on the board
  (volatile journal); the state of the Pi before that boot is unknown from
  this side.