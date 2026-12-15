# USB touch and keyboard gadget: check by emulation (no device)

Status: **draft**. Sections 1-5 and 7 are written from the source. Section 6
(results) is empty until the emulated end-to-end run has happened.

## 1. Scope and disclaimer

This is an **emulation**. The gadget code of `src/gadget.rs` and `src/touch.rs`
is checked on a host: by unit tests (Track A) and in a full-system qemu x86_64
Linux guest where `dummy_hcd` provides a virtual UDC and a virtual host
controller in the same kernel (Track B).

- **Nothing was run on a board.** No Raspberry Pi, no LicheeRV Nano, no
  device under test was used or attached.
- **The real UDCs were not exercised:** the Raspberry Pi Zero's `dwc2`
  (`dwc2` overlay, `dr_mode=peripheral`) and the LicheeRV Nano's SG2002 UDC
  (switched to device mode through `/proc/cviusb/otg_role`). `dummy_udc` is
  a software model; it does not test enumeration timing, cabling, power, or the
  quirks of either controller.
- **Touch and keyboard on a real host are still unverified.** The Linux
  `hid-generic` behaviour in section 3 is what the emulated host sees. Windows,
  macOS, Android and iOS were not tried.

What the emulation can show: the configfs tree `gadget.rs` writes is accepted
by the kernel's libcomposite, the HID descriptors parse, the reports the code
writes to `/dev/hidgN` arrive as the intended input events, and the
rebuild/teardown paths work against real configfs semantics.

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
| USB Ethernet (CDC ECM) | `ecm.usb0` | `--usb-ethernet` / marker file | MAC pair derived from the serial |
| Serial console (CDC ACM) | `acm.gs0` | `--usb-console` / marker file | `/dev/ttyGS0` on the unit |

The gadget is bound by writing the UDC name to `UDC`. On the LicheeRV Nano the
port is first switched to device mode; on a Pi `dwc2` is loaded right before
binding. Another gadget on the same UDC is refused. A second run over a bound
gadget changes nothing; changed options or a stale descriptor go through
unbind, unlink, rewrite, relink, bind. Both are covered by the existing
fake-configfs tests in `src/gadget.rs`, which cannot imitate the real kernel's
refusals; Track B repeats them against real configfs.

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
`touch::to_digitizer` (normalised input clamped to 0..1, times 32767, rounded);
`touch_report` also clamps with `x.min(TOUCH_MAX)`, so no report exceeds the
descriptor's maximum. There is no Contact ID, Contact Count, pressure, or
physical range: this is a single-contact device.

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
keys; right-hand bits are never set). The array holds usages up to `0x65`
(Application); `key_report` writes at most 6 codes and leaves the rest 0.

### 2.3 Report sequences

Each call holds the gadget's lock, so sequences from concurrent MCP calls do
not interleave. Reports go to the `/dev/hidgN` node found through the function's
`dev` file.

| Call | Reports written |
|---|---|
| `tap(x, y, hold)` | down at (x,y); sleep `hold`; up at (x,y) |
| `swipe(from, to, duration)` | down at `from`; `steps` = `duration`/16 ms clamped to 4..120, then for i=1..steps a down report at the rounded linear interpolation (the last one is exactly `to`), each after `duration/steps`; sleep 30 ms; up at `to` |
| `key(mods, code)` | `[mods,0,code,0,0,0,0,0]`; sleep 20 ms; all-zero release |
| `type_text(s)` | for each character `ascii_to_usage` maps: press (with shift if needed); 12 ms; all-zero release; 12 ms. Unmapped characters are skipped and not counted |

Character mapping is the US layout (`ascii_to_usage`): `a`-`z` 0x04-0x1D,
`A`-`Z` the same with shift, `1`-`9` 0x1E-0x26, `0` 0x27, Enter (`\n`) 0x28,
Tab 0x2B, Space 0x2C, punctuation 0x2D-0x38 with shifted variants, and
`! @ # $ % ^ & * ( )` as shifted 0x1E-0x27. Named keys (`key_name_to_usage`):
enter/return, esc/escape, backspace, tab, space, capslock, printscreen,
insert, home, pageup, delete/del, end, pagedown, right, left, down, up
(0x4F-0x52), `f1`..`f12` (0x3A-0x45), or one character. `parse_modifiers`
accepts `ctrl|control`, `shift`, `alt|option`, `gui|meta|super|win|cmd`, joined
by `+`, and rejects other names.

## 3. Expected mapping in the Linux input layer

**These are predictions from reading the kernel's HID source (hid-core,
hid-input, hid-generic) and the descriptors above. They are not observed. Section 6 is
where a run confirms or corrects them.**

Binding: both interfaces bind to `hid-generic`. `hid-multitouch` is not
chosen, because the touch descriptor has no Contact ID / Contact Count and so
is not a multitouch group device. Each function appears as a separate USB
interface, thus a separate HID device and a separate input device.

Touch device (`hid.touch`):

- Axes: `ABS_X` and `ABS_Y`, both min 0, max 32767, fuzz 0, flat 0,
  resolution 0 (the descriptor has no physical range or unit).
- Keys: `EV_KEY` holds only `BTN_TOUCH`, from Tip Switch. No `BTN_TOOL_*`
  codes, no `ABS_MT_*` codes, no pressure.
- Input properties: none (`INPUT_PROP_DIRECT` is not set).
- Event order for a report: `MSC_SCAN` 852034 (0xd0042: usage page 0x0d,
  usage 0x42, Tip Switch) before `BTN_TOUCH`, then `ABS_X`/`ABS_Y` for
  coordinates that changed, then `SYN_REPORT`. A down report gives `BTN_TOUCH`
  value 1 and both axes; the release at the same point gives `BTN_TOUCH` 0
  and no axis events (the kernel drops unchanged values). A swipe gives
  `BTN_TOUCH` 1 once, then only the changed axes per step, then `BTN_TOUCH` 0.

Keyboard device (`hid.keyboard`):

- `EV_KEY` carries the `KEY_*` codes for usages 0x04-0x65 and the modifiers
  `KEY_LEFTCTRL` (29), `KEY_LEFTSHIFT` (42), `KEY_LEFTALT` (56),
  `KEY_LEFTMETA` (125) for the bits 0x01, 0x02, 0x04, 0x08. It also has
  `EV_MSC`/`MSC_SCAN`, `EV_REP` and `EV_LED` (the 5 LED outputs).
- A press report gives, for each usage, `MSC_SCAN` 0x7000X (usage page 7, X the
  usage) then `KEY_x` 1; modifiers come first. The all-zero release gives `KEY_x`
  0 and the modifier releases. For `type_text("A")`: LEFTSHIFT down, `KEY_A`
  down, then both up. Examples: usage 0x04 = `KEY_A` (30), 0x28 = `KEY_ENTER`
  (28), 0x29 = `KEY_ESC`, 0x2A = `KEY_BACKSPACE`, 0x2C = `KEY_SPACE`.
- The kernel's autorepeat is not a gadget concern; the short press times
  here stay below the repeat delay.

## 4. Host tests (Track A)

Tests that exist in this tree:

- `src/gadget.rs` (`mod tests`): `configuration_names_the_functions`,
  `key_mapping` (a few spot checks of `ascii_to_usage` / `key_name_to_usage`),
  `descriptors_have_sane_sizes`, and the fake-configfs tests: fresh tree for
  each option combination (attributes, descriptor bytes, links), missing
  configfs, a foreign gadget holding the UDC, re-run over a bound gadget,
  stale tree rebinding on option changes, stale ACM, serial change,
  descriptor refresh by unlink/relink. The fake does not imitate the real
  configfs refusals listed in its own comment.
- `src/touch.rs` (`mod tests`): the screenshot and frame to screen mappings
  for every rotation and flip, degenerate and out-of-range input, and
  `digitizer_clamps_and_hits_extremes` for `to_digitizer`.

Planned by sibling items, **not present in this tree when this was written**
(describe them from their code once they are merged): `src/gadget/hid_tests.rs`
(parse both descriptors; check the report layout and that the logical max
equals `TOUCH_MAX`; every printable ASCII character; every key name in the
README) and `src/gadget/sequence_tests.rs` (the report sequences of tap, swipe,
key and type_text against plain files).

## 5. Method of the emulated run

The harness lives in `tools/hid-gadget-qemu/`. **It does not exist in this
tree yet**; the details below are placeholders to be replaced by a description
of the files as they are.

Intended method:

1. A Linux x86_64 kernel (`bzImage`) and a minimal initramfs or rootfs, built
   or fetched under `$CONNECTED_DEPS_DIR`, never under `/tmp`. Needed kernel
   options: `CONFIG_USB_GADGET`, `CONFIG_USB_CONFIGFS`,
   `CONFIG_USB_LIBCOMPOSITE`, `CONFIG_USB_F_HID` (`USB_CONFIGFS_F_HID`),
   `CONFIG_USB_DUMMY_HCD`, `CONFIG_USB`, `CONFIG_HID`, `CONFIG_HID_GENERIC`,
   `CONFIG_USB_HID`, `CONFIG_INPUT_EVDEV`, `CONFIG_CONFIGFS_FS`. ECM and ACM
   functions need `CONFIG_USB_F_ECM` and `CONFIG_USB_F_ACM` if the optional
   functions are to be covered.
2. Boot under `qemu-system-x86_64`; load `libcomposite`, `usb_f_hid`,
   `dummy_hcd` (unless built in); mount configfs.
3. Run the env-gated `#[ignore]` end-to-end test in `src/gadget.rs`: it builds
   the real tree under `/sys/kernel/config/usb_gadget`, binds `dummy_udc`,
   drives `tap`, `swipe`, `type_text` and `key`, and repeats setup and teardown.
4. On the host side of `dummy_hcd` read the input devices with `evtest` or
   python-evdev: ABS ranges, coordinates, `BTN_TOUCH` down/up, key codes and
   modifiers; compare with section 3.

No change to `src/main.rs` is part of this; the test calls `gadget.rs`
directly. Any change the run requires is listed in section 6.

## Results of the emulated run

To be filled by the end-to-end run (tools/hid-gadget-qemu/run.sh).

Nothing below has been measured. Every cell is empty on purpose.

Run environment (kernel version, qemu version, commit): _pending_

### ABS ranges (touch device)

| Axis | min | max | fuzz | flat | resolution | Predicted |
|---|---|---|---|---|---|---|
| ABS_X | | | | | | 0 / 32767 / 0 / 0 / 0 |
| ABS_Y | | | | | | 0 / 32767 / 0 / 0 / 0 |

### Tap and swipe coordinates

| Call | Sent (x, y) | Seen ABS_X, ABS_Y | Match |
|---|---|---|---|
| tap | | | |
| swipe start | | | |
| swipe end | | | |
| clamped extremes (0, 32767, above) | | | |

### BTN_TOUCH down/up

| Call | MSC_SCAN before BTN_TOUCH | down | up |
|---|---|---|---|
| tap | | | |
| swipe | | | |

### Typed key codes and modifiers

| Call | Expected KEY_* / modifier | Seen | Match |
|---|---|---|---|
| type_text lower case | | | |
| type_text shifted character | | | |
| key with modifier | | | |
| named keys | | | |

### Rebuild and teardown re-runs

| Case | Result |
|---|---|
| second `setup` over a bound gadget | |
| changed options (ECM / ACM on and off) | |
| stale descriptor refresh | |
| teardown and fresh build | |

## 7. Not covered and roadmap

- Not covered: any real controller (`dwc2`, SG2002), any real host OS other
  than the emulated Linux, cable and power behaviour, enumeration timing,
  hotplug, and the Ethernet and console functions beyond building them.
- Next: an on-board touch and keyboard check, once a unit's USB port is free
  of the console adapter and a device under test is attached. Also on the list
  after this: the `board = ...` log line and `TAILVISION_DT_MODEL` in
  `board.rs`, and the `ttyGS0` handler ending in a login.
