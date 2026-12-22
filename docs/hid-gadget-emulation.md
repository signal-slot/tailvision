# USB touch and keyboard gadget: check by emulation (no device)

> **This is emulation only. Nothing was run on a board.** The gadget code of
> `src/gadget.rs` and `src/touch.rs` ran in a full-system qemu x86_64 Linux
> guest, where `dummy_hcd` is a software UDC (`dummy_udc.0`) and a software
> USB host controller in the same kernel. **The real UDCs were not
> exercised:** neither the Raspberry Pi's `dwc2` (`dtoverlay=dwc2,
> dr_mode=peripheral`, loaded by `load_udc`) nor the LicheeRV Nano's SG2002
> controller with its `/proc/cviusb/otg_role` switch. No Raspberry Pi, no
> LicheeRV Nano and no device under test was used, leased or attached; no
> claim is made here about either controller, about a real USB cable, power,
> enumeration timing, or any host OS other than the emulated Linux.

## 1. Scope

What the emulation shows: the configfs tree that tailvision's own
`Gadget::setup` writes is accepted by the kernel's libcomposite and f_hid,
both HID report descriptors parse, the reports that `tap`, `swipe`, `key` and
`type_text` write to `/dev/hidgN` arrive on the host side as the intended
evdev events, and the rebuild/teardown paths of `configure` and `teardown`
work against real configfs semantics (including f_hid's refusal to rewrite a
linked function's descriptor).

What it does not show: anything about `dwc2` or the SG2002 UDC, the
`modprobe dwc2` and `otg_role` branches of `load_udc` (not taken: the guest
has a UDC from the start and is not a LicheeRV), the console login on
`ttyGS0`, the Ethernet link beyond the interface appearing, and how Windows,
macOS, Android or iOS treat the device.

## 2. What gadget.rs builds

One gadget named `tailvision` under `/sys/kernel/config/usb_gadget/`, VID
`0x1d6b` / PID `0x0104`, bcdUSB 2.00, bcdDevice 1.00, strings (0x409)
manufacturer "Signal Slot Inc.", product and serial from the caller. One
configuration `c.1` (MaxPower 500) whose name is "touch + keyboard", plus
" + ethernet" and/or " + console" when those are on.

| Function | configfs name | Always? | Notes |
|---|---|---|---|
| Touch screen | `hid.touch` | yes | protocol 0, subclass 0, report_length 5 |
| Keyboard | `hid.keyboard` | yes | protocol 1, subclass 1 (boot keyboard), report_length 8 |
| USB Ethernet (CDC ECM) | `ecm.usb0` | `--usb-ethernet` / marker file | MAC pair derived from the machine id |
| Serial console (CDC ACM) | `acm.gs0` | `--usb-console` / marker file | `/dev/ttyGS0` on the unit |

The gadget is bound by writing the UDC name to `UDC`. On the LicheeRV Nano the
port is first switched to device mode; on a Pi `dwc2` is loaded right before
binding. Another gadget on the same UDC is refused. A second run over a bound
gadget changes nothing; changed options, a changed serial or a stale
descriptor go through unbind, (unlink, rewrite, relink,) bind.

### 2.1 Touch report descriptor (`TOUCH_REPORT_DESC`)

No report ID. Report length 5.

| Bytes | Item |
|---|---|
| `05 0D` | Usage Page (Digitizers) |
| `09 04` | Usage (Touch Screen) |
| `A1 01` | Collection (Application) |
| `09 22` | Usage (Finger) |
| `A1 02` | Collection (Logical) |
| `09 42` | Usage (Tip Switch) |
| `15 00` `25 01` | Logical Min 0, Max 1 |
| `75 01` `95 01` | Report Size 1, Count 1 |
| `81 02` | Input (Data,Var,Abs): bit 0 of byte 0 |
| `95 07` `81 03` | Count 7, Input (Const): padding, bits 1-7 |
| `05 01` | Usage Page (Generic Desktop) |
| `09 30` | Usage (X) |
| `26 FF 7F` | Logical Max 32767 (Min stays 0) |
| `75 10` `95 01` | Size 16, Count 1 |
| `81 02` | Input: X, bytes 1-2, little endian |
| `09 31` `81 02` | Usage (Y), Input: bytes 3-4, little endian |
| `C0` `C0` | End both collections |

Layout: `[flags, xlo, xhi, ylo, yhi]`, `flags` is `1` (finger down) or `0`.
The logical range 0..32767 is `TOUCH_MAX`, which is the range of
`touch::to_digitizer` (normalised input clamped to 0..1, times 32767,
rounded); `touch_report_bytes` also clamps with `x.min(TOUCH_MAX)`, so no
report exceeds the descriptor's maximum. There is no Contact ID, Contact
Count, pressure, or physical range: this is a single-contact device.

### 2.2 Keyboard report descriptor (`KEYBOARD_REPORT_DESC`)

The standard boot-keyboard layout, no report ID, report length 8.

| Bytes | Item |
|---|---|
| `05 01` `09 06` `A1 01` | Generic Desktop, Keyboard, Application collection |
| `05 07` `19 E0` `29 E7` | Usage Page (Keyboard), usages 0xE0..0xE7 (modifiers) |
| `15 00` `25 01` `75 01` `95 08` `81 02` | 8 x 1-bit Input: byte 0, the modifier bits |
| `95 01` `75 08` `81 03` | 1 x 8-bit Input (Const): byte 1, reserved |
| `95 05` `75 01` `05 08` `19 01` `29 05` `91 02` | 5 x 1-bit Output (LEDs: Num, Caps, Scroll, Compose, Kana) |
| `95 01` `75 03` `91 03` | 3 bits Output (Const): LED padding |
| `95 06` `75 08` `15 00` `25 65` `05 07` `19 00` `29 65` `81 00` | 6 x 8-bit Input (Array), usages 0..0x65: bytes 2-7 |
| `C0` | End Collection |

Layout: `[modifiers, 0, k1, k2, k3, k4, k5, k6]`. Modifier bits as the code
defines them: ctrl `0x01`, shift `0x02`, alt `0x04`, gui `0x08` (left-hand
keys; right-hand bits are never set). `key_report_bytes` writes at most 6
codes and leaves the rest 0.

### 2.3 Report sequences

Each call holds the gadget's lock, so sequences from concurrent MCP calls do
not interleave. Reports go to the `/dev/hidgN` node found through the
function's `dev` file.

| Call | Reports written |
|---|---|
| `tap(x, y, hold)` | down at (x,y); sleep `hold`; up at (x,y) |
| `swipe(from, to, duration)` | down at `from`; `steps` = `duration`/16 ms clamped to 4..120, then for i=1..steps a down report at the rounded linear interpolation (the last one is exactly `to`), each after `duration/steps`; sleep 30 ms; up at `to` |
| `key(mods, code)` | `[mods,0,code,0,0,0,0,0]`; sleep 20 ms; all-zero release |
| `type_text(s)` | for each character `ascii_to_usage` maps: press (with shift if needed); 12 ms; all-zero release; 12 ms. Unmapped characters are skipped and not counted |

## 3. Host tests (no guest)

In `src/gadget.rs` and its child modules, all run by plain `cargo test`:

- `mod tests`: configuration names, key-mapping spot checks, descriptor
  sizes, the fake-configfs tests (fresh tree per option combination, missing
  configfs, foreign gadget on the UDC, re-run over a bound gadget, option
  changes, stale ACM, serial change, descriptor refresh by unlink/relink,
  half-built and failed builds) and the HID write timeout.
- `src/gadget/hid_tests.rs`: both descriptors parsed item by item, report
  layouts, clamping above the logical maximum, every printable ASCII
  character against the US layout, every documented key name, modifier names.
- `src/gadget/sequence_tests.rs`: the report sequences of tap, swipe, key and
  type_text written to FIFOs.
- `src/gadget/hidg_node_tests.rs`: the `dev` file parser and the `st_rdev`
  decoding used to find `/dev/hidgN`.
- `src/touch.rs`: the screenshot/frame to screen mappings and
  `to_digitizer`'s clamping and extremes.

The fake configfs cannot imitate the kernel's refusals; section 5 repeats
those paths on the real one.

## 4. Method of the emulated run

### 4.1 Guest

The harness is `tools/hid-gadget-qemu/` (see its `README.md`).

- Kernel: linux **6.12.122** from kernel.org (sha256-pinned in
  `prepare.sh`), `x86_64_defconfig` plus `tools/hid-gadget-qemu/kernel.config`,
  everything built in (no modules): `CONFIGFS_FS`, `USB_GADGET`,
  `USB_LIBCOMPOSITE`, `USB_CONFIGFS`, `USB_CONFIGFS_F_HID`,
  `USB_CONFIGFS_ACM`, `USB_CONFIGFS_ECM`, `USB_DUMMY_HCD` (one UDC,
  `dummy_udc.0`, high speed), and on the host side `USB`, `USB_HID`,
  `HID_GENERIC`, `HID_MULTITOUCH`, `INPUT_EVDEV`, `USB_ACM`,
  `USB_NET_CDCETHER`.
- qemu-system-x86_64 8.2.2 (Ubuntu's `.deb`, unpacked without root into the
  harness sysroot), `-machine q35`, 2 vCPUs, 1 GiB. This run used **KVM**
  (`-accel kvm -cpu host`): `/dev/kvm` was usable by the run user (member of
  the `kvm` group). Where `/dev/kvm` is not usable `run.sh` falls back to
  TCG (`-cpu max`), as the earlier runs of this check did.
- Root file system: the host's `/`, read-only over virtio-9p, so the
  host-built test binary and `python3` run unchanged; python-evdev from
  Ubuntu's `python3-evdev`. Everything lives under
  `$CONNECTED_DEPS_DIR/tailvision-hid-qemu/`, nothing under `/tmp`.

### 4.2 The test

`gadget::e2e_tests::gadget_end_to_end_on_dummy_udc` (`src/gadget/e2e_tests.rs`)
is `#[ignore]` and returns at once unless `TAILVISION_GADGET_E2E=1`, so plain
`cargo test` never touches configfs. In the guest, as root, it:

1. checks that `/sys/class/udc` holds exactly `dummy_udc.0` and that no other
   gadget exists;
2. calls `Gadget::setup("TailVision E2E", "e2e-0001", Extra::default())`:
   tailvision's own `udc_name`/`load_udc`, `configure`, `build` and
   `hidg_node` build the tree and bind it (`board::current()` is not a
   LicheeRV on x86, and the UDC is already there, so no `modprobe`);
3. starts a python-evdev reader (spawned by the test) that finds the two
   input devices by VID:PID `1d6b:0104` and name "Signal Slot Inc. TailVision
   E2E", reports their capabilities, then streams every event;
4. drives `tap`, `swipe`, `type_text` and `key` through the `Gadget` and
   compares the events with expectations written independently of the code
   under test (the US-layout KEY_* table in the test is not derived from
   `ascii_to_usage`);
5. re-runs `setup` with the same options, with ethernet+console on, off
   again, with a changed serial, over a stale descriptor, then `unbind` +
   `teardown`, a fresh build with ethernet+console, and `teardown` again,
   checking configfs, the host side and that the gadget still works after
   each step.

### 4.3 Reproduce

Needs network access to the Ubuntu archive and cdn.kernel.org for the first
step. On a fresh machine `prepare.sh` takes about 20 minutes (8 cores; most
of it the kernel build).

```sh
export CONNECTED_DEPS_DIR=...                 # any directory not under /tmp
tools/hid-gadget-qemu/prepare.sh              # once; fetches and builds the guest
tools/hid-gadget-qemu/run.sh                  # no arguments: the e2e flow (runs e2e.sh)
tools/hid-gadget-qemu/e2e.sh [--log FILE]     # the same, directly; PASS/FAIL per check, exit 0 if all pass
```

`run.sh` with no arguments runs `e2e.sh`; with arguments it behaves as
before and runs that command in the guest as root. `e2e.sh` runs
`cargo test --no-run --message-format=json` itself, takes the executable of
the `tailvision` bin test target from cargo's JSON, and runs
`TAILVISION_GADGET_E2E=1 run.sh <binary> --ignored --exact
gadget::e2e_tests::gadget_end_to_end_on_dummy_udc --nocapture`. It exits 0
only if the test passed and printed no `FAIL:` line. The test takes about
2.5 minutes under KVM (147 s inside the guest, 164 s for `run.sh` end to
end; the reader is restarted after every re-enumeration).

## 5. Results of the emulated run

Re-run on 2026-12-21 on commit `231c123` (tip of `main`) plus this change:
the same observations as the earlier runs on `3fb8537` and `ccade30`
(sections 5.1-5.4, 5.6 and 5.7 match those runs line for line), now with the
per-character `type_text` checks of section 5.5 included. Kernel 6.12.122,
qemu 8.2.2, KVM.
`e2e.sh`: **162 PASS, 0 FAIL**, `e2e.sh: PASS (162 checks)`, exit 0. The
guest test finished in 146.9 s; `run.sh` end to end in 164 s. The earlier
runs counted 63 checks because the 97 per-character `type_text` checks, the
LeftShift mapping check and the summary check of section 5.5 were added to
the test afterwards (63 + 97 + 1 + 1 = 162).

### 5.1 Binding and the input devices

| Item | Observed | Predicted |
|---|---|---|
| configfs tree built by `Gadget::setup`, bound to | `dummy_udc.0`; `/dev/hidg0` (touch), `/dev/hidg1` (keyboard) | same |
| `report_desc` read back | byte-identical to `TOUCH_REPORT_DESC` / `KEYBOARD_REPORT_DESC` | accepted |
| Host-side driver | `hid-generic` for both interfaces (`1-1:1.0` touch, `1-1:1.1` keyboard) | `hid-generic` (no Contact ID, so not hid-multitouch) |
| Input device name, bus, id | "Signal Slot Inc. TailVision E2E", BUS_USB (3), `1d6b:0104` | same |
| Touch: event types | EV_SYN, EV_KEY, EV_ABS, EV_MSC | same |
| Touch: EV_KEY | `BTN_TOUCH` (330) only; no `BTN_TOOL_FINGER` | same |
| Touch: input properties | none (no `INPUT_PROP_DIRECT`) | none |
| Keyboard: event types (python-evdev) | EV_SYN, EV_KEY, EV_MSC, EV_LED (EV_REP is not in python-evdev's capability list) | EV_KEY, EV_MSC, EV_LED, EV_REP |
| Keyboard: EV_KEY | 105 codes, including `KEY_LEFTCTRL`/`LEFTSHIFT`/`LEFTALT`/`LEFTMETA` and `KEY_A`..`KEY_Z` | same |

With only the tip switch and no `BTN_TOOL_FINGER`, udev and libinput treat
the device as a touchscreen, as the descriptor's comment intends; that is the
accepted form of "is a touchscreen" here.

### 5.2 ABS ranges (touch device)

| Axis | value | min | max | fuzz | flat | resolution | Predicted |
|---|---|---|---|---|---|---|---|
| ABS_X | 0 | 0 | 32767 | 0 | 0 | 0 | 0 / 32767 / 0 / 0 / 0 |
| ABS_Y | 0 | 0 | 32767 | 0 | 0 | 0 | 0 / 32767 / 0 / 0 / 0 |

### 5.3 Taps

`tap(x, y, 50 ms)`. "Down"/"up" is the position (tracked from the initial
absinfo value through the ABS events, since evdev drops unchanged values) in
the frame carrying `BTN_TOUCH` 1 / 0. Every down and up frame had `MSC_SCAN`
852034 (`0xd0042`, Digitizers / Tip Switch) before `BTN_TOUCH`.

| Call | Sent (x, y) | Down frame | Up frame | Match |
|---|---|---|---|---|
| centre `to_digitizer(0.5,0.5)` | (16384, 16384) | MSC_SCAN, BTN_TOUCH 1, ABS_X 16384, ABS_Y 16384 | MSC_SCAN, BTN_TOUCH 0 | yes |
| max `to_digitizer(1,1)` | (32767, 32767) | BTN_TOUCH 1, ABS_X 32767, ABS_Y 32767 | BTN_TOUCH 0 at (32767, 32767) | yes |
| min `to_digitizer(0,0)` | (0, 0) | BTN_TOUCH 1, ABS_X 0, ABS_Y 0 | BTN_TOUCH 0 at (0, 0) | yes |
| clamped `to_digitizer(-0.5,1.5)` | (0, 32767) | BTN_TOUCH 1, ABS_Y 32767 (X unchanged at 0) | BTN_TOUCH 0 at (0, 32767) | yes |
| `to_digitizer(0.25,0.75)` | (8192, 24575) | BTN_TOUCH 1, ABS_X 8192, ABS_Y 24575 | BTN_TOUCH 0 at (8192, 24575) | yes |
| raw, above the logical max | (40000, 65535) | BTN_TOUCH 1, ABS_X 32767, ABS_Y 32767 (clamped by `touch_report_bytes`) | BTN_TOUCH 0 at (32767, 32767) | yes |
| raw, near the minimum | (1, 2) | BTN_TOUCH 1, ABS_X 1, ABS_Y 2 | BTN_TOUCH 0 at (1, 2) | yes |

The values arrive exactly as sent: no off-by-one at 0, 32767 or the centre
between `to_digitizer`, the report and evdev. (Scaling the 0..32767 axis to
display pixels is the host's business and is not part of this check.)

### 5.4 Swipe

`swipe(to_digitizer(0.1,0.2), to_digitizer(0.9,0.6), 200 ms)`, i.e. (3277,
6553) to (29490, 19660), 12 steps.

| Frame | Position | BTN_TOUCH |
|---|---|---|
| 0 | (3277, 6553) | 1 (with MSC_SCAN first) |
| 1-12 | (5461, 7645), (7646, 8738), (9830, 9830), (12015, 10922), (14199, 12014), (16384, 13107), (18568, 14199), (20752, 15291), (22937, 16383), (25121, 17476), (27306, 18568), (29490, 19660) | - |
| 13 | (29490, 19660) | 0 |

`BTN_TOUCH` 1 once at the start point, 12 intermediate positions strictly
increasing on both axes, the last one exactly the end point, `BTN_TOUCH` 0
once, there.

### 5.5 Typed text

`type_text` of all 95 printable ASCII characters (`' '..='~'`) plus `\t` and
`\n`: returned 97, and evdev delivered 194 key frames, each exactly the
expected one: `KEY_x` 1 then `KEY_x` 0 for the 50 unshifted characters
(letters `KEY_A`..`KEY_Z`, digits `KEY_1`..`KEY_0` = 2..11, `KEY_SPACE` 57,
`KEY_MINUS` 12, `KEY_EQUAL` 13, `KEY_LEFTBRACE` 26, `KEY_RIGHTBRACE` 27,
`KEY_BACKSLASH` 43, `KEY_SEMICOLON` 39, `KEY_APOSTROPHE` 40, `KEY_GRAVE` 41,
`KEY_COMMA` 51, `KEY_DOT` 52, `KEY_SLASH` 53, `KEY_TAB` 15, `KEY_ENTER` 28),
and `KEY_LEFTSHIFT` 1 + `KEY_x` 1, then `KEY_LEFTSHIFT` 0 + `KEY_x` 0, for the
47 shifted ones (`A`-`Z`, `!@#$%^&*()`, `_+{}|:"~<>?`). No autorepeat events.

Result rows (emulated; checks in `src/gadget/e2e_tests.rs`):

| Check | Observed | Result |
|---|---|---|
| `type_text` with one string of all 95 printable ASCII characters + `\t` + `\n` | 97 characters typed, 194 key frames, equal to the expected frames; `KEY_LEFTSHIFT` around the 47 shifted characters | PASS |
| `type_text` per character, 97 calls (95 printable + `\t` + `\n`), each typed by its own call and read back on its own | 97/97 correct: each call typed 1 character and gave the `KEY_*` code and the `MSC_SCAN` 0x0700xx keyboard-page usage (seen as 0x7xxxx, e.g. `' '` 458796 = 0x7002c, `KEY_LEFTSHIFT` 458977 = 0x700e1) from `hid-input.c`'s `hid_keyboard[]` (US layout), with `KEY_LEFTSHIFT` exactly where US needs shift (47 of the 97), pressed and released, no autorepeat | PASS |

The expectations come from the test's own US table and its copy of
`hid_keyboard[]`, not from `ascii_to_usage`; the per-character checks compare
the whole delivered `(MSC_SCAN, code, value)` frames, so the keyboard-page
usage is checked too, not only the `KEY_*` code.

### 5.6 Named keys and modifiers

`key(mods, code)` with `key_name_to_usage` / `parse_modifiers`; each gave one
press frame and one release frame with exactly these codes.

| Name | KEY code | | Name | KEY code |
|---|---|---|---|---|
| enter | 28 `KEY_ENTER` | | home | 102 `KEY_HOME` |
| esc | 1 `KEY_ESC` | | end | 107 `KEY_END` |
| tab | 15 `KEY_TAB` | | pageup | 104 `KEY_PAGEUP` |
| backspace | 14 `KEY_BACKSPACE` | | pagedown | 109 `KEY_PAGEDOWN` |
| space | 57 `KEY_SPACE` | | insert | 110 `KEY_INSERT` |
| up | 103 `KEY_UP` | | delete | 111 `KEY_DELETE` |
| down | 108 `KEY_DOWN` | | f1 | 59 `KEY_F1` |
| left | 105 `KEY_LEFT` | | f12 | 88 `KEY_F12` |
| right | 106 `KEY_RIGHT` | | | |

(`capslock` and `printscreen` were left out on purpose: Caps Lock makes the
guest's console send an LED output report, and SysRq is a console hotkey.)

| Modifiers | Key | Modifier byte | Seen (press, release) |
|---|---|---|---|
| `parse_modifiers("ctrl+shift")` | `c` | `0x03` | `KEY_LEFTCTRL` 29, `KEY_LEFTSHIFT` 42, `KEY_C` 46 down; all up |
| `parse_modifiers("alt")` | `tab` | `0x04` | `KEY_LEFTALT` 56, `KEY_TAB` 15 down; all up |
| `parse_modifiers("gui")` | `r` | `0x08` | `KEY_LEFTMETA` 125, `KEY_R` 19 down; all up |
| `parse_modifiers("ctrl+alt+shift+gui")` | `f5` | `0x0f` | four modifiers down, then `KEY_F5` 63 down; four up, then `KEY_F5` up (see note) |

Note on the last row: the one USB report arrives in evdev as **two** frames,
the four modifiers, `SYN_REPORT`, then the key. This is the input core, not
the gadget: it sizes a device's event buffer from its capabilities
(`input_estimate_events_per_packet` leaves keys 7 events, about 9 values in
all), and a report with four modifiers and a
key makes 10 (`MSC_SCAN` + `KEY` each), so it flushes with an extra
`SYN_REPORT`. The modifiers still come first, so the key is seen with them
held. The test compares presses and releases as a whole for that reason.

### 5.7 Rebuild and teardown on real configfs

| Case | Result |
|---|---|
| `setup` again, same options | Ok; still bound to `dummy_udc.0`, same `/dev/hidg0`/`hidg1`, the input devices kept their sysfs paths and the reader opened before kept receiving (tap and Enter checked): no re-enumeration |
| `setup` with ethernet + console on | Ok; unbound, `ecm.usb0` and `acm.gs0` linked, configuration "touch + keyboard + ethernet + console", rebound; old input devices went away (ENODEV), host got `ttyACM*` and a `cdc_ether` interface, gadget got `/dev/ttyGS0`; tap and Enter work on the new devices |
| `setup` with both off again | Ok; links removed, configuration "touch + keyboard", re-enumerated, `ttyACM*` and the `cdc_ether` interface gone; tap and Enter work |
| `setup` with a changed serial | Ok; rebound, the host's USB device serial went from `e2e-0001` to `e2e-0002`; tap and Enter work |
| stale descriptor (tree left bound with X/Y logical max 4095) | writing `report_desc` of the linked function was refused with `EBUSY`, as the code's comment says; with the old descriptor the host showed ABS_X max 4095; `setup` unbound, unlinked, rewrote, relinked and rebound, after which ABS_X max was 32767 and tap and Enter work |
| `unbind` + `teardown` | Ok; no `tailvision` (nor anything else) left under `/sys/kernel/config/usb_gadget`, both input devices and `/dev/hidg*` gone. (`/sys/class/udc/dummy_udc.0/state` still read "configured" afterwards: that file is not reset by dummy_udc on unbind and was not used.) |
| fresh build with ethernet + console after teardown | Ok; built, bound, enumerated; tap and Enter work |
| `unbind` + `teardown` with ethernet + console | Ok; nothing left in configfs, `/dev/hidg*`, `ttyACM*` and the `cdc_ether` interface gone |

### 5.8 Faults found

None in `src/gadget.rs` or `src/touch.rs`. The kernel accepted both
descriptors, the ranges, coordinates, `BTN_TOUCH` and key codes are as
predicted, and every rebuild and teardown path worked on real configfs. No
code outside the test changed.

Observations for later work (not faults of the gadget code):

- The touch device has no `INPUT_PROP_DIRECT`. Linux userspace classifies it
  as a touchscreen from `BTN_TOUCH` + absolute X/Y without `BTN_TOOL_FINGER`;
  hosts that insist on the property were not tried.
- From the kernel source, not exercised by this run: usbhid only polls an
  input device's interrupt endpoint while something has it open, so on a
  host where nothing opens the touch device, a second report would wait for
  `REPORT_TIMEOUT` (2 s) and fail. The test always kept both devices open.

## 6. Not covered and roadmap

- Not covered: any real controller (`dwc2`, SG2002 and its `otg_role`
  switch), any real host OS other than the emulated Linux, cable and power
  behaviour, enumeration timing, hotplug, the console login on `ttyGS0`, and
  the Ethernet link beyond its interface appearing.
- Next: a real on-board touch and keyboard check, once a unit's USB port is
  free of the console adapter and a device under test is attached to it.
  Also on the list after this: the `board = ...` log line and
  `TAILVISION_DT_MODEL` in `board.rs`, and the `ttyGS0` handler ending in a
  login.

### 6.1 EAGAIN backoff in `send_within`

This fault was found by reading the source (`src/gadget.rs` and the
kernel's `dwc2` and `f_hid`), not by any run. A suspended `dwc2` returns
`-EAGAIN` from `ep_queue`, while `f_hid` reports the node writable at once.
A write/poll loop with no sleep would then busy-spin at full CPU until the
deadline (`REPORT_TIMEOUT`, 2 s per report).

`send_within` (through `write_report` in `src/gadget.rs`) now sleeps after
each `EAGAIN` before it polls for POLLOUT and writes again: 1, 2, 4, 8, 16,
then 20 ms each time (`EAGAIN_BACKOFF_MIN` = 1 ms, doubled up to
`EAGAIN_BACKOFF_MAX` = 20 ms). The sleep is clipped to the time left before
the deadline, and a successful write resets it to 1 ms. Over the 2 s
deadline that is roughly 100 write attempts instead of a spin. A first
`EAGAIN` adds about 1 ms of latency; writes that succeed at once are
unchanged.

Host unit tests in `src/gadget/sequence_tests.rs` cover it. They drive
`write_report` with a fake write and a POLLOUT wait that returns at once:
`transient_eagain_delivers_the_report_once`, `no_eagain_means_no_backoff`,
`endless_eagain_is_bounded_not_a_busy_spin` and
`backoff_never_sleeps_past_the_deadline`.

`dummy_udc` in the qemu emulation does not produce this condition, so the
emulated run of sections 4 and 5 never took the backoff path. As
everywhere in this document, this is emulation and host tests only: nothing
was run on a board, and the real UDCs (the Pi's `dwc2`, the SG2002's) were
not exercised. Whether a suspended `dwc2` on a board behaves as its source
reads, and what the SG2002's UDC does when suspended, is for the on-board
check.
